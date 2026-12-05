//! A TOML 1.0 reader: text to a tree of tables and values.
//!
//! It accepts and rejects exactly what `toml` 0.8 (`toml_edit` 0.22) does
//! when it parses a document into a `toml::Table`, and builds the same
//! values. That covers every valid TOML 1.0 document plus `toml_edit`'s few
//! documented liberties, which are kept so a file that loaded before still
//! loads:
//!
//! - a float that overflows to negative infinity (`-1e400`) is accepted,
//!   while one that overflows to positive infinity is an error;
//! - a header-made table can be extended by dotted keys from a parent
//!   section when the dotted path goes through it to a new table
//!   (`[a.b.c]`, then `[a]` with `b.d.e = 1`), and dotted keys can step into
//!   the last table of an array of tables the same way;
//! - nesting arrays and inline tables 80 deep, or a key of 80 or more
//!   parts, is an error.
//!
//! One difference is deliberate: `toml` hands date-times through serde as a
//! table keyed `$__toml_private_datetime`, so it misreads a real nested
//! table with that key (an error, or a date-time). This reads it as a table.
//!
//! `bench/native-parity` checks this against `toml` 0.8.23 over the official
//! toml-test suites and generated documents. Writing TOML is not supported.

use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::fmt;

#[cfg(test)]
mod tests;

/// A table: keys in sorted order, as `toml::Table` keeps them.
pub type Table = BTreeMap<String, Value>;

/// One TOML value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Datetime(Datetime),
    Array(Vec<Value>),
    Table(Table),
}

/// An offset date-time, local date-time, local date or local time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Datetime {
    pub date: Option<Date>,
    pub time: Option<Time>,
    pub offset: Option<Offset>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Time {
    pub hour: u8,
    pub minute: u8,
    /// 0 to 60 (a leap second).
    pub second: u8,
    /// Fraction digits past the ninth are dropped.
    pub nanosecond: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offset {
    /// `Z`: UTC.
    Z,
    /// Minutes east of UTC.
    Custom { minutes: i16 },
}

/// Why a document did not parse, and where (1-based line and column, in
/// characters).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error {
    message: &'static str,
    line: usize,
    column: usize,
}

impl Error {
    pub fn message(&self) -> &'static str {
        self.message
    }

    pub fn line(&self) -> usize {
        self.line
    }

    pub fn column(&self) -> usize {
        self.column
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "TOML parse error at line {}, column {}: {}",
            self.line, self.column, self.message
        )
    }
}

impl std::error::Error for Error {}

/// Parses a whole document into its root table.
pub fn parse(text: &str) -> Result<Table, Error> {
    Parser {
        text,
        bytes: text.as_bytes(),
        pos: 0,
        depth: 0,
    }
    .document()
}

/// Nesting of arrays and inline tables, and parts in one key, must stay
/// below this (`toml_edit`'s recursion limit).
const MAX_DEPTH: usize = 80;

/// A table while the document is read: whether a header defined it, and
/// whether dotted keys made it.
#[derive(Default)]
struct Tree {
    entries: BTreeMap<String, Node>,
    /// Made on the way to a header or by dotted keys, not defined itself.
    implicit: bool,
    /// Made by dotted keys.
    dotted: bool,
}

enum Node {
    Value(Value),
    Table(Tree),
    /// An array of tables (`[[header]]`).
    Array(Vec<Tree>),
}

impl Tree {
    fn into_table(self) -> Table {
        self.entries
            .into_iter()
            .map(|(key, node)| (key, node.into_value()))
            .collect()
    }
}

impl Node {
    fn into_value(self) -> Value {
        match self {
            Node::Value(value) => value,
            Node::Table(tree) => Value::Table(tree.into_table()),
            Node::Array(trees) => Value::Array(
                trees
                    .into_iter()
                    .map(|tree| Value::Table(tree.into_table()))
                    .collect(),
            ),
        }
    }
}

const DUPLICATE_KEY: &str = "duplicate key";

/// Walks `path` down from `table`, making missing tables (implicit; dotted
/// when `dotted`). An array of tables leads to its last table. Dotted keys
/// may not reopen a table a header or an inline table defined.
fn descend<'t>(
    mut table: &'t mut Tree,
    path: &[String],
    dotted: bool,
) -> Result<&'t mut Tree, &'static str> {
    for key in path {
        let node = table.entries.entry(key.clone()).or_insert_with(|| {
            Node::Table(Tree {
                implicit: true,
                dotted,
                ..Tree::default()
            })
        });
        table = match node {
            Node::Value(_) => return Err("a key extends a value that is not a table"),
            Node::Array(tables) => tables.last_mut().ok_or(DUPLICATE_KEY)?,
            Node::Table(child) => {
                if dotted && !child.implicit {
                    return Err(DUPLICATE_KEY);
                }
                child
            }
        };
    }
    Ok(table)
}

/// Sets `path.key = value` inside `table` (a section or an inline table).
fn insert(
    table: &mut Tree,
    path: &[String],
    key: String,
    value: Value,
) -> Result<(), &'static str> {
    let target = descend(table, path, true)?;
    // A plain key in a dotted-key table, or a dotted key ending in a table a
    // header made, mixes the two ways of defining tables.
    if target.dotted == path.is_empty() {
        return Err(DUPLICATE_KEY);
    }
    match target.entries.entry(key) {
        Entry::Vacant(slot) => {
            slot.insert(Node::Value(value));
            Ok(())
        }
        Entry::Occupied(_) => Err(DUPLICATE_KEY),
    }
}

/// The table a section's keys go into: the one its header names (the last
/// of an array of tables).
fn section<'t>(mut table: &'t mut Tree, path: &[String]) -> Result<&'t mut Tree, &'static str> {
    for key in path {
        table = match table.entries.get_mut(key) {
            Some(Node::Table(child)) => child,
            Some(Node::Array(tables)) => tables.last_mut().ok_or(DUPLICATE_KEY)?,
            _ => return Err(DUPLICATE_KEY),
        };
    }
    Ok(table)
}

/// Opens a `[header]` or `[[header]]` section.
fn open_section(root: &mut Tree, path: &[String], array: bool) -> Result<(), &'static str> {
    let Some((last, parents)) = path.split_last() else {
        return Err("a header needs a key");
    };
    let parent = descend(root, parents, false)?;
    match parent.entries.entry(last.clone()) {
        Entry::Vacant(slot) => {
            slot.insert(if array {
                Node::Array(vec![Tree::default()])
            } else {
                Node::Table(Tree::default())
            });
        }
        Entry::Occupied(mut slot) => match (slot.get_mut(), array) {
            (Node::Array(tables), true) => tables.push(Tree::default()),
            (Node::Table(table), false) if table.implicit && !table.dotted => {
                table.implicit = false;
            }
            _ => return Err("duplicate table"),
        },
    }
    Ok(())
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

fn is_ws(byte: u8) -> bool {
    byte == b' ' || byte == b'\t'
}

/// Comment text: tab, printable ASCII, and anything non-ASCII.
fn is_comment_char(byte: u8) -> bool {
    byte == b'\t' || (0x20..=0x7e).contains(&byte) || byte >= 0x80
}

/// Basic-string text without escapes: everything but controls (tab is
/// allowed), DEL, `"` and `\`.
fn is_basic_char(byte: u8) -> bool {
    is_comment_char(byte) && byte != b'"' && byte != b'\\'
}

/// Literal-string text: everything but controls (tab is allowed), DEL and `'`.
fn is_literal_char(byte: u8) -> bool {
    is_comment_char(byte) && byte != b'\''
}

fn is_bare_key_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_'
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_at(&self, ahead: usize) -> Option<u8> {
        self.bytes.get(self.pos + ahead).copied()
    }

    fn rest(&self) -> &[u8] {
        self.bytes.get(self.pos..).unwrap_or_default()
    }

    fn error_at(&self, pos: usize, message: &'static str) -> Error {
        let before = self.text.get(..pos).unwrap_or(self.text);
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        Error {
            message,
            line: before.matches('\n').count() + 1,
            column: before.get(line_start..).map_or(0, |s| s.chars().count()) + 1,
        }
    }

    fn error(&self, message: &'static str) -> Error {
        self.error_at(self.pos, message)
    }

    fn expect(&mut self, byte: u8, message: &'static str) -> Result<(), Error> {
        if self.peek() == Some(byte) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.error(message))
        }
    }

    fn document(mut self) -> Result<Table, Error> {
        if self.rest().starts_with("\u{feff}".as_bytes()) {
            self.pos += 3;
        }
        let mut root = Tree::default();
        let mut current: Vec<String> = Vec::new();
        loop {
            self.ws();
            match self.peek() {
                None => break,
                Some(b'#') => {
                    self.comment();
                    self.line_ending()?;
                }
                Some(b'\n' | b'\r') => self.newline()?,
                Some(b'[') => {
                    let start = self.pos;
                    let array = self.rest().starts_with(b"[[");
                    self.pos += if array { 2 } else { 1 };
                    let path = self.key()?;
                    if array {
                        if !self.rest().starts_with(b"]]") {
                            return Err(self.error("expected `]]`"));
                        }
                        self.pos += 2;
                    } else {
                        self.expect(b']', "expected `]`")?;
                    }
                    self.line_trailing()?;
                    open_section(&mut root, &path, array).map_err(|m| self.error_at(start, m))?;
                    current = path;
                }
                Some(_) => {
                    let start = self.pos;
                    let (path, key, value) = self.keyval()?;
                    self.line_trailing()?;
                    section(&mut root, &current)
                        .and_then(|table| insert(table, &path, key, value))
                        .map_err(|m| self.error_at(start, m))?;
                }
            }
        }
        Ok(root.into_table())
    }

    /// `key = value`, splitting the key into its table path and last part.
    fn keyval(&mut self) -> Result<(Vec<String>, String, Value), Error> {
        let mut path = self.key()?;
        self.expect(b'=', "expected `=` after a key")?;
        self.ws();
        let value = self.value()?;
        let key = path.pop().ok_or_else(|| self.error("expected a key"))?;
        Ok((path, key, value))
    }

    fn ws(&mut self) {
        while self.peek().is_some_and(is_ws) {
            self.pos += 1;
        }
    }

    fn comment(&mut self) {
        self.pos += 1;
        while self.peek().is_some_and(is_comment_char) {
            self.pos += 1;
        }
    }

    /// `\n` or `\r\n`.
    fn newline(&mut self) -> Result<(), Error> {
        match self.peek() {
            Some(b'\n') => self.pos += 1,
            Some(b'\r') if self.peek_at(1) == Some(b'\n') => self.pos += 2,
            _ => return Err(self.error("expected a newline")),
        }
        Ok(())
    }

    /// A newline or the end of the document.
    fn line_ending(&mut self) -> Result<(), Error> {
        if self.peek().is_none() {
            return Ok(());
        }
        self.newline()
    }

    /// Spaces, a comment, then the end of the line.
    fn line_trailing(&mut self) -> Result<(), Error> {
        self.ws();
        if self.peek() == Some(b'#') {
            self.comment();
        }
        self.line_ending()
    }

    /// Spaces, newlines and whole comment lines (inside arrays).
    fn ws_comment_newline(&mut self) -> Result<(), Error> {
        loop {
            self.ws();
            match self.peek() {
                Some(b'#') => {
                    self.comment();
                    self.newline()?;
                }
                Some(b'\n' | b'\r') => self.newline()?,
                _ => return Ok(()),
            }
        }
    }

    /// A simple or dotted key, with the spaces around its parts.
    fn key(&mut self) -> Result<Vec<String>, Error> {
        let mut path = Vec::new();
        loop {
            self.ws();
            path.push(self.simple_key()?);
            self.ws();
            if self.peek() != Some(b'.') {
                break;
            }
            self.pos += 1;
        }
        if path.len() >= MAX_DEPTH {
            return Err(self.error("a key has too many parts"));
        }
        Ok(path)
    }

    fn simple_key(&mut self) -> Result<String, Error> {
        match self.peek() {
            Some(b'"') => self.basic_string(),
            Some(b'\'') => self.literal_string(),
            _ => {
                let start = self.pos;
                while self.peek().is_some_and(is_bare_key_char) {
                    self.pos += 1;
                }
                if self.pos == start {
                    return Err(self.error("expected a key"));
                }
                Ok(self.slice(start).to_owned())
            }
        }
    }

    /// Text from `start` to here; both ends sit on ASCII bytes or the ends of
    /// the input, so they are character boundaries.
    fn slice(&self, start: usize) -> &str {
        self.text.get(start..self.pos).unwrap_or_default()
    }

    fn value(&mut self) -> Result<Value, Error> {
        match self.peek() {
            Some(b'"' | b'\'') => self.string().map(Value::String),
            Some(b'[') => self.nested(Self::array),
            Some(b'{') => self.nested(Self::inline_table),
            Some(b'+' | b'-' | b'0'..=b'9') => self.number_or_datetime(),
            Some(b't') => self.word("true", Value::Boolean(true)),
            Some(b'f') => self.word("false", Value::Boolean(false)),
            Some(b'i') => self.word("inf", Value::Float(f64::INFINITY)),
            Some(b'n') => self.word("nan", Value::Float(f64::NAN.copysign(1.0))),
            _ => Err(self.error("expected a value")),
        }
    }

    fn word(&mut self, word: &str, value: Value) -> Result<Value, Error> {
        if self.rest().starts_with(word.as_bytes()) {
            self.pos += word.len();
            Ok(value)
        } else {
            Err(self.error("expected a value"))
        }
    }

    fn nested(&mut self, parse: fn(&mut Self) -> Result<Value, Error>) -> Result<Value, Error> {
        self.depth += 1;
        if self.depth >= MAX_DEPTH {
            return Err(self.error("arrays and inline tables nest too deep"));
        }
        let value = parse(self);
        self.depth -= 1;
        value
    }

    fn array(&mut self) -> Result<Value, Error> {
        self.pos += 1;
        let mut items = Vec::new();
        loop {
            self.ws_comment_newline()?;
            if self.peek() == Some(b']') {
                self.pos += 1;
                break;
            }
            items.push(self.value()?);
            self.ws_comment_newline()?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(self.error("expected `,` or `]` in an array")),
            }
        }
        Ok(Value::Array(items))
    }

    fn inline_table(&mut self) -> Result<Value, Error> {
        self.pos += 1;
        let mut table = Tree::default();
        self.ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Value::Table(table.into_table()));
        }
        loop {
            let start = self.pos;
            let (path, key, value) = self.keyval()?;
            self.ws();
            insert(&mut table, &path, key, value).map_err(|m| self.error_at(start, m))?;
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Value::Table(table.into_table()));
                }
                _ => return Err(self.error("expected `,` or `}` in an inline table")),
            }
        }
    }

    fn string(&mut self) -> Result<String, Error> {
        let rest = self.rest();
        if rest.starts_with(b"\"\"\"") {
            self.multiline_basic_string()
        } else if rest.starts_with(b"\"") {
            self.basic_string()
        } else if rest.starts_with(b"'''") {
            self.multiline_literal_string()
        } else {
            self.literal_string()
        }
    }

    /// Copies a run of plain text, if one starts here.
    fn take_run(&mut self, out: &mut String, plain: fn(u8) -> bool) -> bool {
        let start = self.pos;
        while self.peek().is_some_and(plain) {
            self.pos += 1;
        }
        out.push_str(self.slice(start));
        self.pos > start
    }

    fn basic_string(&mut self) -> Result<String, Error> {
        self.pos += 1;
        let mut out = String::new();
        loop {
            if self.take_run(&mut out, is_basic_char) {
                continue;
            }
            match self.peek() {
                Some(b'"') => {
                    self.pos += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.pos += 1;
                    out.push(self.escape()?);
                }
                _ => return Err(self.error("invalid character in a string")),
            }
        }
    }

    /// The character after a `\`.
    fn escape(&mut self) -> Result<char, Error> {
        let escaped = match self.peek() {
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'\\') => '\\',
            Some(b'"') => '"',
            Some(b'u') => return self.unicode_escape(4),
            Some(b'U') => return self.unicode_escape(8),
            _ => return Err(self.error("invalid escape sequence")),
        };
        self.pos += 1;
        Ok(escaped)
    }

    fn unicode_escape(&mut self, digits: usize) -> Result<char, Error> {
        self.pos += 1;
        let mut code: u32 = 0;
        for _ in 0..digits {
            let digit = self
                .peek()
                .and_then(|byte| char::from(byte).to_digit(16))
                .ok_or_else(|| self.error("expected hex digits in a unicode escape"))?;
            code = code * 16 + digit;
            self.pos += 1;
        }
        char::from_u32(code).ok_or_else(|| self.error("a unicode escape is not a scalar value"))
    }

    /// After the opening quotes of a multi-line string: a newline right
    /// there is dropped.
    fn skip_first_newline(&mut self) {
        if self.peek() == Some(b'\n') {
            self.pos += 1;
        } else if self.rest().starts_with(b"\r\n") {
            self.pos += 2;
        }
    }

    /// At a run of `quote`s inside a multi-line string: fewer than three are
    /// text; three to five close the string, keeping up to two as text.
    /// Returns whether the string closed.
    fn quote_run(&mut self, out: &mut String, quote: u8) -> bool {
        let run = self.rest().iter().take_while(|&&b| b == quote).count();
        let text = if run < 3 { run } else { (run - 3).min(2) };
        for _ in 0..text {
            out.push(char::from(quote));
        }
        self.pos += text;
        if run < 3 {
            return false;
        }
        self.pos += 3;
        true
    }

    fn multiline_basic_string(&mut self) -> Result<String, Error> {
        self.pos += 3;
        self.skip_first_newline();
        let mut out = String::new();
        loop {
            if self.take_run(&mut out, is_basic_char) {
                continue;
            }
            match self.peek() {
                Some(b'"') => {
                    if self.quote_run(&mut out, b'"') {
                        return Ok(out);
                    }
                }
                Some(b'\\') => {
                    self.pos += 1;
                    if !self.line_ending_backslash()? {
                        out.push(self.escape()?);
                    }
                }
                Some(b'\n' | b'\r') => {
                    self.newline()?;
                    out.push('\n');
                }
                _ => return Err(self.error("invalid character in a string")),
            }
        }
    }

    /// After a `\` in a multi-line basic string: spaces then a newline trim
    /// all whitespace and newlines that follow. Returns whether it did.
    fn line_ending_backslash(&mut self) -> Result<bool, Error> {
        let start = self.pos;
        self.ws();
        match self.peek() {
            Some(b'\n') => {}
            Some(b'\r') if self.peek_at(1) == Some(b'\n') => {}
            _ => {
                self.pos = start;
                return Ok(false);
            }
        }
        loop {
            self.ws();
            match self.peek() {
                Some(b'\n') => self.pos += 1,
                Some(b'\r') if self.peek_at(1) == Some(b'\n') => self.pos += 2,
                _ => return Ok(true),
            }
        }
    }

    fn literal_string(&mut self) -> Result<String, Error> {
        self.pos += 1;
        let mut out = String::new();
        self.take_run(&mut out, is_literal_char);
        self.expect(b'\'', "invalid character in a string")?;
        Ok(out)
    }

    fn multiline_literal_string(&mut self) -> Result<String, Error> {
        self.pos += 3;
        self.skip_first_newline();
        let mut out = String::new();
        loop {
            if self.take_run(&mut out, is_literal_char) {
                continue;
            }
            match self.peek() {
                Some(b'\'') => {
                    if self.quote_run(&mut out, b'\'') {
                        return Ok(out);
                    }
                }
                Some(b'\n' | b'\r') => {
                    self.newline()?;
                    out.push('\n');
                }
                _ => return Err(self.error("invalid character in a string")),
            }
        }
    }

    /// A value starting with a sign or digit: a date or time, else a float,
    /// else an integer, as `toml_edit` tries them.
    fn number_or_datetime(&mut self) -> Result<Value, Error> {
        let start = self.pos;
        if let Some(datetime) = self.datetime()? {
            return Ok(Value::Datetime(datetime));
        }
        self.pos = start;
        if let Some(float) = self.float()? {
            return Ok(Value::Float(float));
        }
        self.pos = start;
        self.integer().map(Value::Integer)
    }

    /// Exactly `count` ASCII digits as a number, or `None` (nothing taken).
    fn digits(&mut self, count: usize) -> Option<u16> {
        let digits = self.bytes.get(self.pos..self.pos + count)?;
        let mut value: u16 = 0;
        for &byte in digits {
            if !byte.is_ascii_digit() {
                return None;
            }
            value = value * 10 + u16::from(byte - b'0');
        }
        self.pos += count;
        Some(value)
    }

    /// Two digits within `range`; anything else is an error.
    fn two_digits_in(&mut self, range: std::ops::RangeInclusive<u8>) -> Result<u8, Error> {
        let start = self.pos;
        self.digits(2)
            .and_then(|value| u8::try_from(value).ok())
            .filter(|value| range.contains(value))
            .ok_or_else(|| self.error_at(start, "a date or time field is out of range"))
    }

    fn datetime(&mut self) -> Result<Option<Datetime>, Error> {
        let start = self.pos;
        if let Some(year) = self.digits(4).filter(|_| self.peek() == Some(b'-')) {
            self.pos += 1;
            let month = self.two_digits_in(1..=12)?;
            self.expect(b'-', "expected `-` in a date")?;
            let day_start = self.pos;
            let day = self.two_digits_in(1..=31)?;
            let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
            let days = match month {
                2 if leap => 29,
                2 => 28,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            };
            if day > days {
                return Err(self.error_at(day_start, "the day is past the end of the month"));
            }
            let date = Some(Date { year, month, day });
            let after_date = self.pos;
            if matches!(self.peek(), Some(b'T' | b't' | b' ')) {
                self.pos += 1;
                if let Some(time) = self.time()? {
                    let offset = self.offset()?;
                    return Ok(Some(Datetime {
                        date,
                        time: Some(time),
                        offset,
                    }));
                }
            }
            self.pos = after_date;
            return Ok(Some(Datetime {
                date,
                time: None,
                offset: None,
            }));
        }
        self.pos = start;
        Ok(self.time()?.map(|time| Datetime {
            date: None,
            time: Some(time),
            offset: None,
        }))
    }

    /// `HH:MM:SS[.fraction]`; `None` (nothing taken) unless it starts with
    /// a valid hour and a colon.
    fn time(&mut self) -> Result<Option<Time>, Error> {
        let start = self.pos;
        let hour = self
            .digits(2)
            .and_then(|value| u8::try_from(value).ok())
            .filter(|hour| *hour <= 23);
        let Some(hour) = hour.filter(|_| self.peek() == Some(b':')) else {
            self.pos = start;
            return Ok(None);
        };
        self.pos += 1;
        let minute = self.two_digits_in(0..=59)?;
        self.expect(b':', "expected `:` in a time")?;
        let second = self.two_digits_in(0..=60)?;
        let mut nanosecond: u32 = 0;
        if self.peek() == Some(b'.') && self.peek_at(1).is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
            let mut taken = 0;
            while let Some(byte) = self.peek().filter(u8::is_ascii_digit) {
                if taken < 9 {
                    nanosecond = nanosecond * 10 + u32::from(byte - b'0');
                    taken += 1;
                }
                self.pos += 1;
            }
            for _ in taken..9 {
                nanosecond *= 10;
            }
        }
        Ok(Some(Time {
            hour,
            minute,
            second,
            nanosecond,
        }))
    }

    fn offset(&mut self) -> Result<Option<Offset>, Error> {
        let sign = match self.peek() {
            Some(b'Z' | b'z') => {
                self.pos += 1;
                return Ok(Some(Offset::Z));
            }
            Some(b'+') => 1,
            Some(b'-') => -1,
            _ => return Ok(None),
        };
        self.pos += 1;
        let hours = self.two_digits_in(0..=23)?;
        self.expect(b':', "expected `:` in a time offset")?;
        let minutes = self.two_digits_in(0..=59)?;
        Ok(Some(Offset::Custom {
            minutes: sign * (i16::from(hours) * 60 + i16::from(minutes)),
        }))
    }

    /// One digit (`digit` says which bytes count), then digits each
    /// optionally preceded by one underscore. `false` if no digit is here.
    fn digit_run(&mut self, digit: fn(&u8) -> bool) -> Result<bool, Error> {
        if !self.peek().is_some_and(|b| digit(&b)) {
            return Ok(false);
        }
        self.pos += 1;
        loop {
            match self.peek() {
                Some(b) if digit(&b) => self.pos += 1,
                Some(b'_') => {
                    self.pos += 1;
                    if !self.peek().is_some_and(|b| digit(&b)) {
                        return Err(self.error("expected a digit after `_`"));
                    }
                    self.pos += 1;
                }
                _ => return Ok(true),
            }
        }
    }

    /// A decimal integer's text: a sign, then `0` or a digit run not
    /// starting with `0`. `false` (nothing taken) if there is none.
    fn decimal(&mut self) -> Result<bool, Error> {
        let start = self.pos;
        if matches!(self.peek(), Some(b'+' | b'-')) {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.digit_run(u8::is_ascii_digit)?;
            }
            _ => {
                self.pos = start;
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// The text from `start` to here without underscores.
    fn digits_since(&self, start: usize) -> String {
        self.slice(start).replace('_', "")
    }

    fn float(&mut self) -> Result<Option<f64>, Error> {
        let start = self.pos;
        if self.decimal()? {
            let mut is_float = false;
            if self.peek() == Some(b'.') {
                self.pos += 1;
                if !self.digit_run(u8::is_ascii_digit)? {
                    return Err(self.error("expected digits after `.`"));
                }
                is_float = true;
            }
            if matches!(self.peek(), Some(b'e' | b'E')) {
                self.pos += 1;
                if matches!(self.peek(), Some(b'+' | b'-')) {
                    self.pos += 1;
                }
                if !self.digit_run(u8::is_ascii_digit)? {
                    return Err(self.error("expected digits in an exponent"));
                }
                is_float = true;
            }
            if is_float {
                let value: f64 = self
                    .digits_since(start)
                    .parse()
                    .map_err(|_| self.error_at(start, "invalid float"))?;
                if value.is_infinite() && value.is_sign_positive() {
                    return Err(self.error_at(start, "a float is too large"));
                }
                return Ok(Some(value));
            }
        }
        self.pos = start;
        let negative = match self.peek() {
            Some(b'+') => {
                self.pos += 1;
                false
            }
            Some(b'-') => {
                self.pos += 1;
                true
            }
            _ => false,
        };
        let special = if self.rest().starts_with(b"inf") {
            f64::INFINITY
        } else if self.rest().starts_with(b"nan") {
            f64::NAN.copysign(1.0)
        } else {
            self.pos = start;
            return Ok(None);
        };
        self.pos += 3;
        Ok(Some(if negative { -special } else { special }))
    }

    fn integer(&mut self) -> Result<i64, Error> {
        let start = self.pos;
        let radix = match self.rest().get(..2) {
            Some(b"0x") => 16,
            Some(b"0o") => 8,
            Some(b"0b") => 2,
            _ => {
                if !self.decimal()? {
                    return Err(self.error("expected a value"));
                }
                return self
                    .digits_since(start)
                    .parse()
                    .map_err(|_| self.error_at(start, "an integer is out of range"));
            }
        };
        self.pos += 2;
        let digits_start = self.pos;
        let digit: fn(&u8) -> bool = match radix {
            16 => u8::is_ascii_hexdigit,
            8 => |b| (b'0'..=b'7').contains(b),
            _ => |b| *b == b'0' || *b == b'1',
        };
        if !self.digit_run(digit)? {
            return Err(self.error("expected digits after the prefix"));
        }
        i64::from_str_radix(&self.digits_since(digits_start), radix)
            .map_err(|_| self.error_at(start, "an integer is out of range"))
    }
}
