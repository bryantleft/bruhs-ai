//! MIME writer for the one message shape the mail composer sends: a plain
//! text body, optional attachments, sender and recipient lists, and optional
//! reply headers.
//!
//! Replaces `mail-builder` 0.4.4 (`default-features = false`). For the inputs
//! [`Message`] can express, [`Message::write_to`] writes the same bytes that
//! `MessageBuilder` wrote for the same calls, given the multipart boundary
//! that `mail-builder` would have generated. The boundary is the only
//! non-deterministic part of that crate, so callers supply it here.
//!
//! Quirks kept on purpose, so prepared messages stay byte-identical:
//! - Address lists add the running column reported by each address (not just
//!   the width it wrote) to their own column, and count `", "` as one column.
//! - Quoted words (names, parameter values) report 19 extra columns for
//!   `us-ascii` Q words and 14 for `utf-8` ones; CR and LF are dropped from
//!   plain quoted strings, and a header value only needs encoding when it has
//!   a byte of 127 or more, ends in a space or tab, or is over 77 bytes.
//! - Subject `B` words are cut by a 76-column budget that ignores the tab
//!   that starts each continuation line; `Q` words wrap once the column
//!   reaches 72, only between characters.
//! - The body picks 7bit, quoted-printable or base64 from line lengths
//!   counted with their line break, trailing spaces before a line break and
//!   bytes of 127 or more, then whichever encoding is estimated shorter.
//! - The quoted-printable body encoder remembers the previous byte only for
//!   bytes it writes literally, so in `"\r\n\n"` the second LF stays bare.
//! - Base64 bodies wrap at 76 columns and end with CRLF unless empty.
//! - A `text/*` attachment is encoded like a body without line-break
//!   normalisation; any other attachment is base64.
//! - `Bcc` is written as a header, and `MIME-Version: 1.0` is appended.
//! - Dates use the proleptic Gregorian calendar in UTC with `+0000`; outside
//!   the year range 0–9999 the fields print as the arithmetic gives them.

use std::io::{self, Write};

/// An address with an optional display name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mailbox<'a> {
    /// Display name; `None` writes the bare `<address>`.
    pub name: Option<&'a str>,
    /// The address, written verbatim between angle brackets.
    pub address: &'a str,
}

/// A file attached to a [`Message`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Attachment<'a> {
    /// Content type, written verbatim; `text/*` selects text encoding.
    pub content_type: &'a str,
    /// File name for the `Content-Disposition` header.
    pub file_name: &'a str,
    /// File contents.
    pub bytes: &'a [u8],
}

/// A plain-text message with optional recipients, reply headers and
/// attachments.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message<'a> {
    /// The `From` mailbox.
    pub from: Mailbox<'a>,
    /// Message-ID without angle brackets.
    pub message_id: &'a str,
    /// Date as Unix seconds (UTC).
    pub date: i64,
    /// Subject text.
    pub subject: &'a str,
    /// Plain-text body.
    pub text_body: &'a str,
    /// `To` recipients; the header is omitted when empty.
    pub to: Vec<Mailbox<'a>>,
    /// `Cc` recipients; the header is omitted when empty.
    pub cc: Vec<Mailbox<'a>>,
    /// `Bcc` recipients; the header is omitted when empty.
    pub bcc: Vec<Mailbox<'a>>,
    /// In-Reply-To and References, written only together, as the call site does.
    pub reply: Option<(&'a str, &'a [String])>,
    /// Attachments; any make the message `multipart/mixed`.
    pub attachments: Vec<Attachment<'a>>,
}

impl Message<'_> {
    /// Writes the message to `out`. `boundary` separates the parts and is
    /// used only when there are attachments. Errors from `out` are returned
    /// as they occur; output is passed on in pieces of at most a few KiB.
    pub fn write_to(&self, out: impl Write, boundary: &str) -> io::Result<()> {
        let mut sink = Sink::new(out);
        self.write_headers(&mut sink)?;
        if self.attachments.is_empty() {
            write_text_part(&mut sink, self.text_body)?;
        } else {
            sink.put(b"Content-Type: ")?;
            write_parameters(
                &mut sink,
                "multipart/mixed",
                Some(("boundary", boundary)),
                14,
            )?;
            sink.put(b"\r\n")?;
            delimiter(&mut sink, boundary)?;
            write_text_part(&mut sink, self.text_body)?;
            for attachment in &self.attachments {
                delimiter(&mut sink, boundary)?;
                write_attachment_part(&mut sink, attachment)?;
            }
            sink.put(b"\r\n--")?;
            sink.put(boundary.as_bytes())?;
            sink.put(b"--\r\n")?;
        }
        sink.drain()
    }

    fn write_headers<W: Write>(&self, sink: &mut Sink<W>) -> io::Result<()> {
        sink.put(b"From: ")?;
        write_mailbox(sink, &self.from, 6)?;
        sink.put(b"\r\n")?;
        sink.put(b"Message-ID: <")?;
        sink.put(self.message_id.as_bytes())?;
        sink.put(b">\r\nDate: ")?;
        sink.put(rfc822_date(self.date).as_bytes())?;
        sink.put(b"\r\nSubject: ")?;
        write_unstructured(sink, self.subject, 9)?;
        for (name, list) in [("To", &self.to), ("Cc", &self.cc), ("Bcc", &self.bcc)] {
            if !list.is_empty() {
                sink.put(name.as_bytes())?;
                sink.put(b": ")?;
                write_mailbox_list(sink, list, name.len() + 2)?;
            }
        }
        if let Some((anchor, references)) = self.reply {
            sink.put(b"In-Reply-To: <")?;
            sink.put(anchor.as_bytes())?;
            sink.put(b">\r\nReferences: ")?;
            write_id_list(sink, references, 12)?;
        }
        sink.put(b"MIME-Version: 1.0\r\n")
    }
}

/// Buffers small writes and passes them to the writer in larger pieces.
struct Sink<W> {
    inner: W,
    buffer: Vec<u8>,
}

impl<W: Write> Sink<W> {
    const FLUSH_AT: usize = 4096;

    fn new(inner: W) -> Self {
        Self {
            inner,
            buffer: Vec::with_capacity(Self::FLUSH_AT + 128),
        }
    }

    fn put(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.buffer.extend_from_slice(bytes);
        if self.buffer.len() >= Self::FLUSH_AT {
            self.drain()?;
        }
        Ok(())
    }

    fn byte(&mut self, byte: u8) -> io::Result<()> {
        self.put(&[byte])
    }

    fn drain(&mut self) -> io::Result<()> {
        if !self.buffer.is_empty() {
            self.inner.write_all(&self.buffer)?;
            self.buffer.clear();
        }
        Ok(())
    }
}

fn delimiter<W: Write>(sink: &mut Sink<W>, boundary: &str) -> io::Result<()> {
    sink.put(b"\r\n--")?;
    sink.put(boundary.as_bytes())?;
    sink.put(b"\r\n")
}

fn write_text_part<W: Write>(sink: &mut Sink<W>, body: &str) -> io::Result<()> {
    sink.put(b"Content-Type: ")?;
    write_parameters(sink, "text/plain", Some(("charset", "utf-8")), 14)?;
    write_encoded_content(sink, body.as_bytes(), Context::Body)
}

fn write_attachment_part<W: Write>(sink: &mut Sink<W>, file: &Attachment<'_>) -> io::Result<()> {
    sink.put(b"Content-Type: ")?;
    write_parameters(sink, file.content_type, None, 14)?;
    sink.put(b"Content-Disposition: ")?;
    write_parameters(sink, "attachment", Some(("filename", file.file_name)), 21)?;
    if file.content_type.starts_with("text/") {
        write_encoded_content(sink, file.bytes, Context::Attachment)
    } else {
        sink.put(b"Content-Transfer-Encoding: base64\r\n\r\n")?;
        write_base64_lines(sink, file.bytes)
    }
}

/// Where bytes are being encoded; each place has its own encoding rules.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Context {
    /// Inside a header (RFC 2047 encoded words).
    Header,
    /// The text body, whose line breaks are normalised to CRLF.
    Body,
    /// A `text/*` attachment, whose bytes are kept as they are.
    Attachment,
}

/// Content-transfer encoding picked for some bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Encoding {
    Plain,
    Quoted { ascii: bool },
    Base64,
}

/// True when `rest` starts with a line break (LF or CRLF).
fn starts_line_break(rest: &[u8]) -> bool {
    matches!(rest, [b'\n', ..] | [b'\r', b'\n', ..])
}

/// True for bytes that start a UTF-8 sequence (not continuation bytes).
fn starts_char(byte: u8) -> bool {
    !(0x80..0xC0).contains(&byte)
}

/// Picks an encoding: none unless something requires it, then
/// quoted-printable if its estimated size is below base64's.
fn choose_encoding(input: &[u8], context: Context) -> Encoding {
    let header = context == Context::Header;
    let body = context == Context::Body;
    let base64_size = (input.len() * 4 / 3 + 3) & !3;
    let mut quoted_size = if header { 0 } else { input.len() / 76 };
    let mut ascii = true;
    let mut required = false;
    let mut line = 0usize;
    let mut previous = 0u8;
    for (index, &byte) in input.iter().enumerate() {
        line += 1;
        let rest = &input[index + 1..];
        let trailing_blank =
            matches!(byte, b' ' | b'\t') && ((body && starts_line_break(rest)) || rest.is_empty());
        if byte >= 0x7F || trailing_blank {
            quoted_size += 3;
            required = true;
            ascii &= byte < 0x7F;
        } else if byte == b'='
            || (!body && byte == b'\r')
            || (header && matches!(byte, b'\t' | b'\r' | b'\n' | b'?'))
        {
            quoted_size += 3;
        } else if byte == b'\n' {
            required |= line > 77;
            if body {
                quoted_size += if previous == b'\r' { 1 } else { 2 };
            } else {
                required |= previous != b'\r';
                quoted_size += 3;
            }
            line = 0;
        } else {
            quoted_size += 1;
        }
        previous = byte;
    }
    required |= line > 77;
    if !required {
        Encoding::Plain
    } else if quoted_size < base64_size {
        Encoding::Quoted { ascii }
    } else {
        Encoding::Base64
    }
}

/// Writes the Content-Transfer-Encoding header, a blank line and `input`.
fn write_encoded_content<W: Write>(
    sink: &mut Sink<W>,
    input: &[u8],
    context: Context,
) -> io::Result<()> {
    let body = context == Context::Body;
    match choose_encoding(input, context) {
        Encoding::Base64 => {
            sink.put(b"Content-Transfer-Encoding: base64\r\n\r\n")?;
            write_base64_lines(sink, input)
        }
        Encoding::Quoted { .. } => {
            sink.put(b"Content-Transfer-Encoding: quoted-printable\r\n\r\n")?;
            write_quoted_printable(sink, input, body)
        }
        Encoding::Plain => {
            sink.put(b"Content-Transfer-Encoding: 7bit\r\n\r\n")?;
            if !body {
                return sink.put(input);
            }
            let mut previous = 0u8;
            for &byte in input {
                if byte == b'\n' && previous != b'\r' {
                    sink.byte(b'\r')?;
                }
                sink.byte(byte)?;
                previous = byte;
            }
            Ok(())
        }
    }
}

const HEX: &[u8; 16] = b"0123456789ABCDEF";

fn put_hex_escape<W: Write>(sink: &mut Sink<W>, byte: u8) -> io::Result<()> {
    sink.put(&[
        b'=',
        HEX[usize::from(byte >> 4)],
        HEX[usize::from(byte & 0x0F)],
    ])
}

/// Quoted-printable with soft breaks before column 76. In a body, LF becomes
/// CRLF unless the last literally written byte was CR; elsewhere CR and LF
/// are escaped.
fn write_quoted_printable<W: Write>(
    sink: &mut Sink<W>,
    input: &[u8],
    body: bool,
) -> io::Result<()> {
    let mut column = 0usize;
    let mut previous_literal = 0u8;
    for (index, &byte) in input.iter().enumerate() {
        let rest = &input[index + 1..];
        let blank_at_end =
            matches!(byte, b' ' | b'\t') && (rest.is_empty() || (body && starts_line_break(rest)));
        let escape = byte == b'='
            || byte >= 0x7F
            || blank_at_end
            || (!body && matches!(byte, b'\r' | b'\n'));
        if escape {
            if column + 3 > 76 {
                sink.put(b"=\r\n")?;
                column = 0;
            }
            put_hex_escape(sink, byte)?;
            column += 3;
        } else if byte == b'\n' {
            sink.put(if previous_literal == b'\r' {
                b"\n"
            } else {
                b"\r\n"
            })?;
            column = 0;
        } else {
            previous_literal = byte;
            if column + 1 > 76 {
                sink.put(b"=\r\n")?;
                column = 0;
            }
            sink.byte(byte)?;
            column += 1;
        }
    }
    Ok(())
}

/// RFC 2047 `Q` encoding of one byte; returns the columns written.
fn write_q_byte<W: Write>(sink: &mut Sink<W>, byte: u8) -> io::Result<usize> {
    match byte {
        b'=' | b'?' | b'_' | b'\t' | b'\r' | b'\n' | 0x7F..=0xFF => {
            put_hex_escape(sink, byte)?;
            Ok(3)
        }
        b' ' => {
            sink.byte(b'_')?;
            Ok(1)
        }
        _ => {
            sink.byte(byte)?;
            Ok(1)
        }
    }
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard padded base64 of up to three bytes.
fn base64_quad(group: &[u8]) -> [u8; 4] {
    let first = group.first().copied().unwrap_or(0);
    let second = group.get(1).copied().unwrap_or(0);
    let third = group.get(2).copied().unwrap_or(0);
    let digit = |value: u8| BASE64[usize::from(value & 0x3F)];
    [
        digit(first >> 2),
        digit((first << 4) | (second >> 4)),
        if group.len() > 1 {
            digit((second << 2) | (third >> 6))
        } else {
            b'='
        },
        if group.len() > 2 { digit(third) } else { b'=' },
    ]
}

/// Unbroken base64; returns the number of characters written.
fn write_base64_inline<W: Write>(sink: &mut Sink<W>, input: &[u8]) -> io::Result<usize> {
    for group in input.chunks(3) {
        sink.put(&base64_quad(group))?;
    }
    Ok(input.len().div_ceil(3) * 4)
}

/// Base64 in lines of 76 characters, each ending in CRLF; nothing for empty
/// input.
fn write_base64_lines<W: Write>(sink: &mut Sink<W>, input: &[u8]) -> io::Result<()> {
    for line in input.chunks(57) {
        write_base64_inline(sink, line)?;
        sink.put(b"\r\n")?;
    }
    Ok(())
}

/// Writes a quoted string or RFC 2047 encoded word for a display name or
/// parameter value, returning the column count the folding rules use.
fn write_quoted_word<W: Write>(sink: &mut Sink<W>, value: &str) -> io::Result<usize> {
    let bytes = value.as_bytes();
    match choose_encoding(bytes, Context::Header) {
        Encoding::Base64 => {
            sink.put(b"\"=?utf-8?B?")?;
            let written = write_base64_inline(sink, bytes)?;
            sink.put(b"?=\"")?;
            Ok(written + 14)
        }
        Encoding::Quoted { ascii } => {
            sink.put(if ascii {
                b"\"=?us-ascii?Q?".as_slice()
            } else {
                b"\"=?utf-8?Q?".as_slice()
            })?;
            let mut written = if ascii { 19 } else { 14 };
            for &byte in bytes {
                written += write_q_byte(sink, byte)?;
            }
            sink.put(b"?=\"")?;
            Ok(written)
        }
        Encoding::Plain => {
            sink.byte(b'"')?;
            let mut written = 2;
            for &byte in bytes {
                match byte {
                    b'\r' | b'\n' => continue,
                    b'\\' | b'"' => {
                        sink.put(&[b'\\', byte])?;
                        written += 2;
                    }
                    _ => {
                        sink.byte(byte)?;
                        written += 1;
                    }
                }
            }
            sink.byte(b'"')?;
            Ok(written)
        }
    }
}

/// Writes `value` and an optional `key="value"` parameter, folding before
/// the parameter when it would reach column 76, then CRLF.
fn write_parameters<W: Write>(
    sink: &mut Sink<W>,
    value: &str,
    parameter: Option<(&str, &str)>,
    column: usize,
) -> io::Result<()> {
    sink.put(value.as_bytes())?;
    if let Some((key, parameter)) = parameter {
        sink.put(b"; ")?;
        if column + value.len() + 2 + key.len() + parameter.len() + 3 >= 76 {
            sink.put(b"\r\n\t")?;
        }
        sink.put(key.as_bytes())?;
        sink.byte(b'=')?;
        write_quoted_word(sink, parameter)?;
    }
    sink.put(b"\r\n")
}

/// Writes one mailbox starting at `column`; returns `column` as advanced by
/// the name plus the width of `<address>`.
fn write_mailbox<W: Write>(
    sink: &mut Sink<W>,
    mailbox: &Mailbox<'_>,
    mut column: usize,
) -> io::Result<usize> {
    if let Some(name) = mailbox.name {
        column += write_quoted_word(sink, name)?;
        if column + mailbox.address.len() + 2 >= 76 {
            sink.put(b"\r\n\t")?;
            column = 1;
        } else {
            sink.byte(b' ')?;
            column += 1;
        }
    }
    sink.byte(b'<')?;
    sink.put(mailbox.address.as_bytes())?;
    sink.byte(b'>')?;
    Ok(column + mailbox.address.len() + 2)
}

/// Writes a comma-separated mailbox list and CRLF. Each mailbox's returned
/// column is added to the running column, as in `mail-builder`.
fn write_mailbox_list<W: Write>(
    sink: &mut Sink<W>,
    list: &[Mailbox<'_>],
    mut column: usize,
) -> io::Result<()> {
    for (index, mailbox) in list.iter().enumerate() {
        let estimate = mailbox.address.len() + mailbox.name.map_or(0, |name| name.len() + 3) + 2;
        if column + estimate >= 76 {
            sink.put(b"\r\n\t")?;
            column = 1;
        }
        column += write_mailbox(sink, mailbox, column)?;
        if index + 1 < list.len() {
            sink.put(b", ")?;
            column += 1;
        }
    }
    sink.put(b"\r\n")
}

/// Writes `<id>` values separated by spaces, folding before an id that would
/// reach column 76, then CRLF.
fn write_id_list<W: Write>(
    sink: &mut Sink<W>,
    ids: &[String],
    mut column: usize,
) -> io::Result<()> {
    for (index, id) in ids.iter().enumerate() {
        if index > 0 {
            if column + id.len() + 2 >= 76 {
                sink.put(b"\r\n\t")?;
                column = 1;
            } else {
                sink.byte(b' ')?;
                column += 1;
            }
        }
        sink.byte(b'<')?;
        sink.put(id.as_bytes())?;
        sink.byte(b'>')?;
        column += id.len() + 2;
    }
    // The column starts after the header name, so it is never zero and the
    // header always ends, even for an empty list.
    sink.put(b"\r\n")
}

/// Writes an unstructured header value (the subject) and its final CRLF:
/// as is, folded at whitespace past column 76, when no encoding is needed;
/// otherwise as `Q` or `B` encoded words, one per line.
fn write_unstructured<W: Write>(
    sink: &mut Sink<W>,
    text: &str,
    mut column: usize,
) -> io::Result<()> {
    let bytes = text.as_bytes();
    if column >= 76 {
        sink.put(b"\r\n")?;
        column = 0;
    }
    match choose_encoding(bytes, Context::Header) {
        Encoding::Base64 => {
            let mut start = 0;
            let mut scan = 0;
            loop {
                let found = bytes
                    .iter()
                    .enumerate()
                    .skip(scan)
                    .find(|&(index, &byte)| {
                        starts_char(byte) && column + 13 + (index - start).div_ceil(3) * 4 > 76
                    })
                    .map(|(index, _)| index);
                let end = match found {
                    Some(index) => {
                        scan = index + 1;
                        index
                    }
                    None if start < bytes.len() => {
                        scan = bytes.len();
                        bytes.len()
                    }
                    None => break,
                };
                if column == 0 {
                    sink.byte(b'\t')?;
                } else {
                    column = 0;
                }
                sink.put(b"=?utf-8?B?")?;
                write_base64_inline(sink, &bytes[start..end])?;
                sink.put(b"?=\r\n")?;
                start = end;
            }
            Ok(())
        }
        Encoding::Quoted { ascii } => {
            let prefix = if ascii {
                b"=?us-ascii?Q?".as_slice()
            } else {
                b"=?utf-8?Q?".as_slice()
            };
            sink.put(prefix)?;
            column += prefix.len();
            for (index, &byte) in bytes.iter().enumerate() {
                if column >= 72 && (index == 0 || starts_char(byte)) {
                    sink.put(b"?=\r\n\t")?;
                    sink.put(prefix)?;
                    column = 1 + prefix.len();
                }
                column += write_q_byte(sink, byte)?;
            }
            sink.put(b"?=\r\n")
        }
        Encoding::Plain => {
            for (index, &byte) in bytes.iter().enumerate() {
                if column >= 76 && byte.is_ascii_whitespace() && index + 1 < bytes.len() {
                    sink.put(b"\r\n\t")?;
                    column = 1;
                }
                sink.byte(byte)?;
                column += 1;
            }
            sink.put(b"\r\n")
        }
    }
}

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

fn name_at(names: &[&'static str], index: i64) -> &'static str {
    usize::try_from(index)
        .ok()
        .and_then(|index| names.get(index))
        .copied()
        .unwrap_or("")
}

/// RFC 822 date in UTC, e.g. `Thu, 1 Jan 1970 00:00:00 +0000`.
///
/// Days and time of day come from truncating division, as in `mail-builder`
/// (so negative timestamps print negative time fields); the weekday uses
/// floored division, which equals its float floor for |seconds| below 2^52.
fn rfc822_date(seconds: i64) -> String {
    // Howard Hinnant's civil_from_days, on days since 0000-03-01.
    let shifted = seconds / 86_400 + 719_468;
    let time = seconds % 86_400;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let weekday = (seconds.div_euclid(86_400) + 4).rem_euclid(7);
    format!(
        "{}, {day} {} {year:04} {:02}:{:02}:{:02} +0000",
        name_at(&WEEKDAYS, weekday),
        name_at(&MONTHS, month - 1),
        time / 3600,
        (time / 60) % 60,
        time % 60,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mailbox<'a>(name: Option<&'a str>, address: &'a str) -> Mailbox<'a> {
        Mailbox { name, address }
    }

    fn message<'a>() -> Message<'a> {
        Message {
            from: mailbox(Some("Ann"), "ann@example.com"),
            message_id: "id@example.com",
            date: 0,
            subject: "Hi",
            text_body: "Hello\n",
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            reply: None,
            attachments: Vec::new(),
        }
    }

    fn render(message: &Message<'_>, boundary: &str) -> String {
        let mut out = Vec::new();
        message.write_to(&mut out, boundary).unwrap();
        String::from_utf8(out).unwrap()
    }

    fn with_sink(write: impl FnOnce(&mut Sink<&mut Vec<u8>>)) -> String {
        let mut out = Vec::new();
        let mut sink = Sink::new(&mut out);
        write(&mut sink);
        sink.drain().unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn simple_message() {
        assert_eq!(
            render(&message(), "unused"),
            "From: \"Ann\" <ann@example.com>\r\n\
             Message-ID: <id@example.com>\r\n\
             Date: Thu, 1 Jan 1970 00:00:00 +0000\r\n\
             Subject: Hi\r\n\
             MIME-Version: 1.0\r\n\
             Content-Type: text/plain; charset=\"utf-8\"\r\n\
             Content-Transfer-Encoding: 7bit\r\n\r\n\
             Hello\r\n"
        );
    }

    #[test]
    fn multipart_with_recipients_and_reply() {
        let references = vec!["a@x".to_string(), "b@x".to_string()];
        let message = Message {
            from: mailbox(None, "me@x"),
            subject: "",
            text_body: "",
            to: vec![mailbox(None, "to@x")],
            bcc: vec![mailbox(Some("B"), "b@x"), mailbox(None, "c@x")],
            reply: Some(("b@x", &references)),
            attachments: vec![Attachment {
                content_type: "application/octet-stream",
                file_name: "f.bin",
                bytes: b"Test",
            }],
            ..message()
        };
        assert_eq!(
            render(&message, "B1"),
            "From: <me@x>\r\n\
             Message-ID: <id@example.com>\r\n\
             Date: Thu, 1 Jan 1970 00:00:00 +0000\r\n\
             Subject: \r\n\
             To: <to@x>\r\n\
             Bcc: \"B\" <b@x>, <c@x>\r\n\
             In-Reply-To: <b@x>\r\n\
             References: <a@x> <b@x>\r\n\
             MIME-Version: 1.0\r\n\
             Content-Type: multipart/mixed; boundary=\"B1\"\r\n\r\n\
             \r\n--B1\r\n\
             Content-Type: text/plain; charset=\"utf-8\"\r\n\
             Content-Transfer-Encoding: 7bit\r\n\r\n\
             \r\n--B1\r\n\
             Content-Type: application/octet-stream\r\n\
             Content-Disposition: attachment; filename=\"f.bin\"\r\n\
             Content-Transfer-Encoding: base64\r\n\r\n\
             VGVzdA==\r\n\
             \r\n--B1--\r\n"
        );
    }

    #[test]
    fn dates() {
        assert_eq!(rfc822_date(0), "Thu, 1 Jan 1970 00:00:00 +0000");
        assert_eq!(
            rfc822_date(253_402_300_799),
            "Fri, 31 Dec 9999 23:59:59 +0000"
        );
        assert_eq!(rfc822_date(951_782_400), "Tue, 29 Feb 2000 00:00:00 +0000");
        assert_eq!(
            rfc822_date(1_700_000_000),
            "Tue, 14 Nov 2023 22:13:20 +0000"
        );
        // Truncating division: one second before the epoch.
        assert_eq!(rfc822_date(-1), "Wed, 1 Jan 1970 00:00:-1 +0000");
    }

    #[test]
    fn base64_lines_wrap_at_76() {
        assert_eq!(with_sink(|s| write_base64_lines(s, b"").unwrap()), "");
        assert_eq!(
            with_sink(|s| write_base64_lines(s, b"ro").unwrap()),
            "cm8=\r\n"
        );
        let text = with_sink(|s| write_base64_lines(s, &[b' '; 100]).unwrap());
        let lines: Vec<&str> = text.split("\r\n").collect();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0].len(), 76);
        assert_eq!(lines[1], format!("{}IA==", "ICAg".repeat(14)));
        assert_eq!(lines[2], "");
        let exact = with_sink(|s| write_base64_lines(s, &[0; 57]).unwrap());
        assert_eq!(exact, format!("{}\r\n", "A".repeat(76)));
    }

    #[test]
    fn encoding_choice() {
        assert_eq!(choose_encoding(b"plain\n", Context::Body), Encoding::Plain);
        assert_eq!(
            choose_encoding(b"trailing \nx", Context::Body),
            Encoding::Quoted { ascii: true }
        );
        assert_eq!(
            choose_encoding("é".as_bytes(), Context::Body),
            Encoding::Base64
        );
        // 77 bytes plus LF is one line of 78 counted bytes.
        let long = format!("{}\n", "a".repeat(77));
        assert_eq!(
            choose_encoding(long.as_bytes(), Context::Body),
            Encoding::Quoted { ascii: true }
        );
        let fits = format!("{}\n", "a".repeat(76));
        assert_eq!(
            choose_encoding(fits.as_bytes(), Context::Body),
            Encoding::Plain
        );
        // Headers ignore line breaks; attachments need CRLF.
        assert_eq!(choose_encoding(b"a\nb", Context::Header), Encoding::Plain);
        assert_eq!(
            choose_encoding(b"a\nbcdefgh", Context::Attachment),
            Encoding::Quoted { ascii: true }
        );
    }

    #[test]
    fn quoted_printable_body_rules() {
        let body = |input: &[u8]| with_sink(|s| write_quoted_printable(s, input, true).unwrap());
        assert_eq!(body(b"a = b"), "a =3D b");
        assert_eq!(
            body(b"hello   \nworld   \r\n   "),
            "hello  =20\r\nworld  =20\r\n  =20"
        );
        // The previous byte is only tracked for literal bytes.
        assert_eq!(body(b"x\r\n\n"), "x\r\n\n");
        assert_eq!(
            body(&[b'a'; 100]),
            format!("{}=\r\n{}", "a".repeat(76), "a".repeat(24))
        );
        let attachment =
            |input: &[u8]| with_sink(|s| write_quoted_printable(s, input, false).unwrap());
        assert_eq!(attachment(b"a\r\nb "), "a=0D=0Ab=20");
    }

    #[test]
    fn quoted_words() {
        let word = |value: &str| {
            let mut width = 0;
            let text = with_sink(|s| width = write_quoted_word(s, value).unwrap());
            (text, width)
        };
        assert_eq!(
            word("A \"B\" \\C"),
            ("\"A \\\"B\\\" \\\\C\"".to_string(), 13)
        );
        assert_eq!(word("a\r\nb"), ("\"ab\"".to_string(), 4));
        assert_eq!(word("é"), ("\"=?utf-8?B?w6k=?=\"".to_string(), 18));
        // A trailing space needs encoding; Q is shorter here than B.
        assert_eq!(
            word("abcdef "),
            ("\"=?us-ascii?Q?abcdef_?=\"".to_string(), 26)
        );
        assert_eq!(word("ab "), ("\"=?utf-8?B?YWIg?=\"".to_string(), 18));
    }

    #[test]
    fn subject_encodings() {
        let subject = |value: &str| with_sink(|s| write_unstructured(s, value, 9).unwrap());
        assert_eq!(subject(""), "\r\n");
        assert_eq!(subject("a=b?"), "a=b?\r\n");
        let quoted = subject(&format!("{} é", "x".repeat(70)));
        assert_eq!(
            quoted,
            format!(
                "=?utf-8?Q?{}?=\r\n\t=?utf-8?Q?{}_=C3=A9?=\r\n",
                "x".repeat(53),
                "x".repeat(17)
            )
        );
        let encoded = subject(&"é".repeat(30));
        for line in encoded.split("\r\n").filter(|line| !line.is_empty()) {
            assert!(line.trim_start().starts_with("=?utf-8?B?"), "{line}");
            assert!(line.len() <= 76, "{line}");
        }
    }

    #[test]
    fn mailbox_list_folds() {
        let long = "x".repeat(40);
        let list = [
            mailbox(Some("First Person"), "first@example.com"),
            mailbox(None, &long),
        ];
        let text = with_sink(|s| write_mailbox_list(s, &list, 4).unwrap());
        assert_eq!(
            text,
            format!("\"First Person\" <first@example.com>, \r\n\t<{long}>\r\n")
        );
    }

    #[test]
    fn writer_errors_propagate() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("full"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        assert!(message().write_to(Full, "b").is_err());
    }
}
