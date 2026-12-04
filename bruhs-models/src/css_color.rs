//! CSS color strings to RGBA.
//!
//! Replaces `csscolorparser` 0.9.2 (default features `named-colors` + `std`)
//! for the desktop appearance editor, which only needs [`parse`] and
//! [`Color::to_rgba8`]. For every input, [`parse`] accepts exactly what that
//! crate's `parse` accepts and produces the same `f32` channels (same
//! formulas, constants and operation order), so `to_rgba8` matches byte for
//! byte. `bench/dep-parity` checks this against the original.
//!
//! Accepted forms:
//! - `transparent`, the 148 CSS named colors (ASCII case-insensitive);
//! - hex with 3, 4, 6 or 8 digits, with or without a leading `#`;
//! - `rgb[a]()`, `hsl[a]()`, `hwb[a]()`, `hsv[a]()`, `lab()`, `lch()`,
//!   `oklab()`, `oklch()` and `color(<space> …)` for `srgb`, `srgb-linear`,
//!   `display-p3`, `display-p3-linear`, `a98-rgb`, `prophoto-rgb`,
//!   `rec2020`, `xyz-d50`, `xyz-d65` and `xyz`, with comma or space
//!   separators, an optional alpha after `,`, `/` or a space, `none`,
//!   percentages and `deg`/`grad`/`rad`/`turn` hue units;
//! - relative colors (`rgb(from <color> r g b / alpha)`), whose channels may
//!   be numbers, `none`, percentages, channel keywords or `calc()` with
//!   `+ - * /`, unary signs and parentheses.
//!
//! Preserved quirks of the original:
//! - Channels are not clamped except where it clamped them: absolute `rgb()`
//!   clamps r, g, b and every absolute alpha to `0..=1`; relative `hsl()`
//!   clamps saturation and lightness; lab/oklab lightness and lch/oklch
//!   lightness and chroma are clamped. Everything else (absolute `hsl()`,
//!   `hwb()`, `hsv()`, relative `rgb()` and relative alpha, `color()`) can
//!   leave `0..=1`; [`Color::to_rgba8`] saturates and maps NaN to 0.
//! - Hex without `#` wins over named colors (`"add"` is `#aadddd`).
//! - A bare number in `hsl()`/`hwb()`/`hsv()` saturation-like channels is on
//!   the 0..100 scale, a percentage on 0..1; oklab/oklch lightness ignores
//!   the `%` sign (`50%` and `0.5` are equal) and `color()` ignores it for
//!   every channel.
//! - Numbers follow Rust's `f32` parsing (`+1`, `1.`, `.5`, `1e5` accepted;
//!   `inf`, `NaN` and overflow to infinity rejected), except inside `calc()`,
//!   whose own lexer reads digits, one dot and an optional exponent, so a
//!   literal that overflows is infinite there and only the final result must
//!   be finite (`calc(1 / 1e50)` is `0`).
//! - Channel keywords in relative colors are not checked for finiteness, so
//!   an origin with NaN channels can yield NaN channels.
//! - At most 32 relative colors nest inside each other (`from` origins), and
//!   a `calc()` operand sits at most 65 levels deep (each parenthesis, unary
//!   sign or tighter-binding right operand adds one).

use std::fmt;

/// An RGBA color with straight (non-premultiplied) channels nominally in
/// `0..=1`. Parsed channels can fall outside that range (or be NaN) for the
/// forms the original left unclamped.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    /// Red.
    pub r: f32,
    /// Green.
    pub g: f32,
    /// Blue.
    pub b: f32,
    /// Alpha.
    pub a: f32,
}

impl Color {
    /// Channels as bytes: `channel * 255 + 0.5`, truncated and saturated to
    /// `0..=255`, with NaN becoming 0.
    #[must_use]
    pub fn to_rgba8(&self) -> [u8; 4] {
        [self.r, self.g, self.b, self.a].map(unit_to_byte)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Rust's float-to-int `as` saturates and maps NaN to 0, which is exactly the documented rounding"
)]
fn unit_to_byte(v: f32) -> u8 {
    (v * 255.0 + 0.5) as u8
}

/// Why a string is not a CSS color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseColorError {
    /// Starts with `#` but is not 3, 4, 6 or 8 hex digits.
    InvalidHex,
    /// Looks like `name(...)` with a function name that is not a color.
    UnknownFunction,
    /// A known color function with arguments it cannot use.
    InvalidArguments,
    /// Not a color keyword, hex value or function.
    Unrecognized,
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidHex => "invalid hex color",
            Self::UnknownFunction => "unknown color function",
            Self::InvalidArguments => "invalid color function arguments",
            Self::Unrecognized => "unrecognized color",
        })
    }
}

impl std::error::Error for ParseColorError {}

/// Parses a CSS color string (surrounding whitespace is ignored).
///
/// # Errors
///
/// Returns [`ParseColorError`] when `s` is not a color this parser accepts.
pub fn parse(s: &str) -> Result<Color, ParseColorError> {
    parse_nested(s, 0).map_err(|failure| match failure {
        Failure::Hex => ParseColorError::InvalidHex,
        Failure::Function => ParseColorError::UnknownFunction,
        Failure::Arguments(_) => ParseColorError::InvalidArguments,
        Failure::Unknown => ParseColorError::Unrecognized,
    })
}

// ---------------------------------------------------------------------------
// Grammar
// ---------------------------------------------------------------------------

/// Deepest relative-color origin nesting (levels `0..=MAX_NESTING`).
const MAX_NESTING: usize = 32;
/// Deepest `calc()` operand nesting (levels `0..=MAX_CALC_DEPTH`).
const MAX_CALC_DEPTH: usize = 65;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    Rgb,
    Hsl,
    Hwb,
    Hsv,
    Lab,
    Lch,
    Oklab,
    Oklch,
    Color,
}

const FAMILIES: [(&str, Family); 13] = [
    ("rgb", Family::Rgb),
    ("rgba", Family::Rgb),
    ("hsl", Family::Hsl),
    ("hsla", Family::Hsl),
    ("hwb", Family::Hwb),
    ("hwba", Family::Hwb),
    ("hsv", Family::Hsv),
    ("hsva", Family::Hsv),
    ("lab", Family::Lab),
    ("lch", Family::Lch),
    ("oklab", Family::Oklab),
    ("oklch", Family::Oklch),
    ("color", Family::Color),
];

impl Family {
    /// Which of the three channels is a hue angle, if any.
    fn hue_channel(self) -> Option<usize> {
        match self {
            Self::Hsl | Self::Hwb | Self::Hsv => Some(0),
            Self::Lch | Self::Oklch => Some(2),
            Self::Rgb | Self::Lab | Self::Oklab | Self::Color => None,
        }
    }
}

/// The color spaces `color()` understands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Space {
    Srgb,
    SrgbLinear,
    A98Rgb,
    DisplayP3,
    DisplayP3Linear,
    ProphotoRgb,
    Rec2020,
    XyzD50,
    XyzD65,
}

const SPACES: [(&str, Space); 10] = [
    ("srgb", Space::Srgb),
    ("srgb-linear", Space::SrgbLinear),
    ("a98-rgb", Space::A98Rgb),
    ("display-p3", Space::DisplayP3),
    ("display-p3-linear", Space::DisplayP3Linear),
    ("prophoto-rgb", Space::ProphotoRgb),
    ("rec2020", Space::Rec2020),
    ("xyz-d50", Space::XyzD50),
    ("xyz-d65", Space::XyzD65),
    ("xyz", Space::XyzD65),
];

fn lookup<T: Copy>(table: &[(&str, T)], name: &str) -> Option<T> {
    table
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|&(_, value)| value)
}

/// Internal failure; `Arguments` remembers the family so a relative color
/// can be tried next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    Hex,
    Function,
    Unknown,
    Arguments(Family),
}

fn parse_nested(s: &str, depth: usize) -> Result<Color, Failure> {
    if depth > MAX_NESTING {
        return Err(Failure::Unknown);
    }
    let s = s.trim();
    match parse_absolute(s) {
        Err(Failure::Arguments(family)) => {
            parse_relative(s, family, depth).ok_or(Failure::Arguments(family))
        }
        other => other,
    }
}

/// `name(args)` split at the first `(`, with the final `)` removed.
fn split_function(s: &str) -> Option<(&str, &str)> {
    let open = s.find('(')?;
    let body = s.strip_suffix(')')?;
    Some((&body[..open], &body[open + 1..]))
}

fn parse_absolute(s: &str) -> Result<Color, Failure> {
    if s.eq_ignore_ascii_case("transparent") {
        return Ok(Color {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 0.0,
        });
    }
    if let Some(digits) = s.strip_prefix('#') {
        return parse_hex(digits).ok_or(Failure::Hex);
    }
    if let Some(color) = parse_hex(s).or_else(|| named(s)) {
        return Ok(color);
    }

    let (name, args) = split_function(s).ok_or(Failure::Unknown)?;
    let family = lookup(&FAMILIES, name.trim_end()).ok_or(Failure::Function)?;
    let fail = Failure::Arguments(family);
    if !args.is_ascii() {
        return Err(fail);
    }

    let mut cur = Cursor { rest: args };
    cur.skip_space();
    let space = if family == Family::Color {
        read_space(&mut cur).ok_or(fail)?
    } else {
        Space::Srgb
    };
    let tokens = read_channels(&mut cur, Cursor::comma_or_space).ok_or(fail)?;

    let spaced = cur.skip_space();
    let alpha = if cur.at_end() {
        1.0
    } else {
        let delimited = cur.comma_or_slash() || spaced;
        let token = cur.value();
        cur.skip_space();
        match (delimited, token, cur.at_end()) {
            (true, Some(token), true) => plain_value(token).ok_or(fail)?.0.clamp(0.0, 1.0),
            _ => return Err(fail),
        }
    };

    let hue = family.hue_channel();
    let mut channels = [(0.0, false); 3];
    for (i, (slot, token)) in channels.iter_mut().zip(tokens).enumerate() {
        *slot = if hue == Some(i) {
            (parse_angle(token).ok_or(fail)?, false)
        } else {
            plain_value(token).ok_or(fail)?
        };
    }

    let mut color = assemble(family, space, scale(family, channels), alpha);
    if family == Family::Rgb {
        color.r = color.r.clamp(0.0, 1.0);
        color.g = color.g.clamp(0.0, 1.0);
        color.b = color.b.clamp(0.0, 1.0);
    }
    Ok(color)
}

/// `<family>(from <origin> c1 c2 c3 [/ alpha])`; `None` keeps the absolute
/// parse's failure.
fn parse_relative(s: &str, family: Family, depth: usize) -> Option<Color> {
    let (name, args) = split_function(s)?;
    if !name.is_ascii() || !args.is_ascii() {
        return None;
    }

    let mut cur = Cursor { rest: args };
    cur.skip_space();
    let keyword = cur.value()?;
    cur.skip_space().then_some(())?;
    let origin = cur.value()?;
    cur.skip_space().then_some(())?;
    if !keyword.eq_ignore_ascii_case("from") {
        return None;
    }
    let space = if family == Family::Color {
        read_space(&mut cur)?
    } else {
        Space::Srgb
    };
    let tokens = read_channels(&mut cur, Cursor::skip_space)?;
    let origin = parse_nested(origin, depth + 1).ok()?;

    cur.skip_space();
    let alpha_token = if cur.at_end() {
        "alpha"
    } else {
        let slash = cur.slash();
        let token = cur.value();
        cur.skip_space();
        match (slash, token, cur.at_end()) {
            (true, Some(token), true) => token,
            _ => return None,
        }
    };

    let vars = Vars::of(family, space, origin);
    let hue = family.hue_channel();
    let mut channels = [(0.0, false); 3];
    for (i, (slot, token)) in channels.iter_mut().zip(tokens).enumerate() {
        *slot = if hue == Some(i) {
            (calc_angle(token, &vars)?, false)
        } else {
            calc_value(token, &vars)?
        };
    }
    let alpha = calc_value(alpha_token, &vars)?.0;

    let mut values = scale(family, channels);
    if family == Family::Hsl {
        values[1] = values[1].clamp(0.0, 1.0);
        values[2] = values[2].clamp(0.0, 1.0);
    }
    Some(assemble(family, space, values, alpha))
}

/// The `color()` space keyword and the whitespace after it.
fn read_space(cur: &mut Cursor<'_>) -> Option<Space> {
    let space = lookup(&SPACES, cur.value()?)?;
    cur.skip_space();
    Some(space)
}

/// Three channel tokens joined by `separator`.
fn read_channels<'a>(
    cur: &mut Cursor<'a>,
    separator: fn(&mut Cursor<'a>) -> bool,
) -> Option<[&'a str; 3]> {
    let first = cur.value()?;
    separator(cur).then_some(())?;
    let second = cur.value()?;
    separator(cur).then_some(())?;
    let third = cur.value()?;
    Some([first, second, third])
}

/// Converts parsed channels (value, was-a-percentage) to the scale each
/// family's constructor expects.
fn scale(family: Family, channels: [(f32, bool); 3]) -> [f32; 3] {
    let [(x, xp), (y, yp), (z, zp)] = channels;
    let per = |v: f32, pct: bool, full: f32| if pct { v } else { v / full };
    match family {
        Family::Rgb => [per(x, xp, 255.0), per(y, yp, 255.0), per(z, zp, 255.0)],
        Family::Hsl | Family::Hwb | Family::Hsv => [x, per(y, yp, 100.0), per(z, zp, 100.0)],
        Family::Lab => [
            if xp { x * 100.0 } else { x },
            if yp { remap_unit(y, -125.0, 125.0) } else { y },
            if zp { remap_unit(z, -125.0, 125.0) } else { z },
        ],
        Family::Lch => [
            if xp { x * 100.0 } else { x },
            if yp { y * 150.0 } else { y },
            z,
        ],
        Family::Oklab => [
            x,
            if yp { remap_unit(y, -0.4, 0.4) } else { y },
            if zp { remap_unit(z, -0.4, 0.4) } else { z },
        ],
        Family::Oklch => [x, if yp { y * 0.4 } else { y }, z],
        Family::Color => [x, y, z],
    }
}

/// Maps `t` from `-1..=1` to `lo..=hi`.
fn remap_unit(t: f32, lo: f32, hi: f32) -> f32 {
    let (from_lo, from_hi) = (-1.0_f32, 1.0_f32);
    (t - from_lo) * ((hi - lo) / (from_hi - from_lo)) + lo
}

fn assemble(family: Family, space: Space, [x, y, z]: [f32; 3], alpha: f32) -> Color {
    match family {
        Family::Rgb => Color {
            r: x,
            g: y,
            b: z,
            a: alpha,
        },
        Family::Hsl => with_alpha(hsl_to_rgb(x, y, z), alpha),
        Family::Hwb => with_alpha(hwb_to_rgb(x, y, z), alpha),
        Family::Hsv => with_alpha(hsv_to_rgb(x, y, z), alpha),
        Family::Lab => from_linear(lab_to_linear(x.clamp(0.0, 100.0), y, z), alpha),
        Family::Lch => {
            let [l, a, b] = polar_to_rect(x.clamp(0.0, 100.0), y.max(0.0), z.to_radians());
            from_linear(lab_to_linear(l, a, b), alpha)
        }
        Family::Oklab => from_linear(oklab_to_linear(x.clamp(0.0, 1.0), y, z), alpha),
        Family::Oklch => {
            let [l, a, b] = polar_to_rect(x.clamp(0.0, 1.0), y.max(0.0), z.to_radians());
            from_linear(oklab_to_linear(l, a, b), alpha)
        }
        Family::Color => from_space(space, [x, y, z], alpha),
    }
}

// ---------------------------------------------------------------------------
// Tokens
// ---------------------------------------------------------------------------

fn is_separator(b: u8) -> bool {
    b.is_ascii_whitespace() || b == b',' || b == b'/'
}

/// Reads an ASCII argument list.
struct Cursor<'a> {
    rest: &'a str,
}

impl<'a> Cursor<'a> {
    fn at_end(&self) -> bool {
        self.rest.is_empty()
    }

    /// The next argument: everything up to a separator outside parentheses.
    /// `None` (consuming nothing) at the end or on a separator.
    fn value(&mut self) -> Option<&'a str> {
        let bytes = self.rest.as_bytes();
        if bytes.first().is_none_or(|&b| is_separator(b)) {
            return None;
        }
        let mut nesting = 0_usize;
        let mut end = bytes.len();
        for (i, &b) in bytes.iter().enumerate() {
            match b {
                b'(' => nesting += 1,
                b')' => nesting = nesting.saturating_sub(1),
                _ if nesting == 0 && is_separator(b) => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        let (value, rest) = self.rest.split_at(end);
        self.rest = rest;
        Some(value)
    }

    /// Skips ASCII whitespace; true if there was any.
    fn skip_space(&mut self) -> bool {
        let before = self.rest.len();
        self.rest = self
            .rest
            .trim_start_matches(|c: char| c.is_ascii_whitespace());
        self.rest.len() != before
    }

    /// Skips whitespace containing at most one `delim`-matching byte;
    /// returns whether that byte was found, and with `or_space`, true for
    /// whitespace alone too.
    fn delimiter(&mut self, delim: impl Fn(u8) -> bool, or_space: bool) -> bool {
        let mut found = false;
        let mut taken = 0;
        for &b in self.rest.as_bytes() {
            if b.is_ascii_whitespace() {
                taken += 1;
            } else if !found && delim(b) {
                found = true;
                taken += 1;
            } else {
                break;
            }
        }
        self.rest = &self.rest[taken..];
        found || (or_space && taken > 0)
    }

    fn comma_or_space(&mut self) -> bool {
        self.delimiter(|b| b == b',', true)
    }

    fn comma_or_slash(&mut self) -> bool {
        self.delimiter(|b| b == b',' || b == b'/', false)
    }

    fn slash(&mut self) -> bool {
        self.delimiter(|b| b == b'/', false)
    }
}

fn finite(s: &str) -> Option<f32> {
    s.parse::<f32>().ok().filter(|v| v.is_finite())
}

/// `none`, a number, or a percentage (divided by 100, flagged).
fn plain_value(s: &str) -> Option<(f32, bool)> {
    if s.eq_ignore_ascii_case("none") {
        return Some((0.0, false));
    }
    match s.strip_suffix('%') {
        Some(number) => finite(number).map(|v| (v / 100.0, true)),
        None => finite(s).map(|v| (v, false)),
    }
}

fn strip_suffix_ignore_case<'a>(s: &'a str, suffix: &str) -> Option<&'a str> {
    let cut = s.len().checked_sub(suffix.len())?;
    let tail = s.get(cut..)?;
    tail.eq_ignore_ascii_case(suffix).then(|| &s[..cut])
}

/// A hue in degrees: `none`, a number, or a number with an angle unit.
fn parse_angle(s: &str) -> Option<f32> {
    if s.eq_ignore_ascii_case("none") {
        return Some(0.0);
    }
    if let Some(n) = strip_suffix_ignore_case(s, "deg") {
        return finite(n);
    }
    if let Some(n) = strip_suffix_ignore_case(s, "grad") {
        return finite(n).map(|v| v * 360.0 / 400.0);
    }
    if let Some(n) = strip_suffix_ignore_case(s, "rad") {
        return finite(n).map(f32::to_degrees);
    }
    if let Some(n) = strip_suffix_ignore_case(s, "turn") {
        return finite(n).map(|v| v * 360.0);
    }
    finite(s)
}

// ---------------------------------------------------------------------------
// Relative-color channels and calc()
// ---------------------------------------------------------------------------

/// The origin color's channel keywords for one family.
struct Vars {
    names: [&'static str; 4],
    values: [f32; 4],
}

impl Vars {
    fn of(family: Family, space: Space, c: Color) -> Self {
        let deg = |[l, ch, h, a]: [f32; 4]| [l, ch, h.to_degrees(), a];
        let (names, values) = match family {
            Family::Rgb => (
                ["r", "g", "b", "alpha"],
                [c.r * 255.0, c.g * 255.0, c.b * 255.0, c.a],
            ),
            Family::Hsl => (["h", "s", "l", "alpha"], percent_sl(to_hsla(c))),
            Family::Hwb => (["h", "w", "b", "alpha"], percent_sl(to_hwba(c))),
            Family::Hsv => (["h", "s", "v", "alpha"], percent_sl(to_hsva(c))),
            Family::Lab => (["l", "a", "b", "alpha"], to_laba(c)),
            Family::Lch => (["l", "c", "h", "alpha"], deg(to_lcha(c))),
            Family::Oklab => (["l", "a", "b", "alpha"], to_oklaba(c)),
            Family::Oklch => (["l", "c", "h", "alpha"], deg(to_oklcha(c))),
            Family::Color => {
                let names = match space {
                    Space::XyzD50 | Space::XyzD65 => ["x", "y", "z", "alpha"],
                    _ => ["r", "g", "b", "alpha"],
                };
                (names, to_space(space, c))
            }
        };
        Self { names, values }
    }

    fn get(&self, name: &str) -> Option<f32> {
        lookup(
            &[
                (self.names[0], self.values[0]),
                (self.names[1], self.values[1]),
                (self.names[2], self.values[2]),
                (self.names[3], self.values[3]),
            ],
            name,
        )
    }
}

fn percent_sl([h, x, y, a]: [f32; 4]) -> [f32; 4] {
    [h, x * 100.0, y * 100.0, a]
}

/// A relative channel: a percentage (flagged) or a [`calc_scalar`].
fn calc_value(s: &str, vars: &Vars) -> Option<(f32, bool)> {
    match s.strip_suffix('%') {
        Some(number) => finite(number).map(|v| (v / 100.0, true)),
        None => calc_scalar(s, vars).map(|v| (v, false)),
    }
}

/// A relative hue: an angle, else a [`calc_scalar`].
fn calc_angle(s: &str, vars: &Vars) -> Option<f32> {
    parse_angle(s).or_else(|| calc_scalar(s, vars))
}

/// `none`, a number, a channel keyword or `calc(<expr>)`.
fn calc_scalar(s: &str, vars: &Vars) -> Option<f32> {
    if s.eq_ignore_ascii_case("none") {
        return Some(0.0);
    }
    if let Ok(v) = s.parse::<f32>() {
        return v.is_finite().then_some(v);
    }
    if let Some(v) = vars.get(s) {
        return Some(v);
    }
    let head = s.get(..5)?;
    if !head.eq_ignore_ascii_case("calc(") {
        return None;
    }
    let body = s[5..].strip_suffix(')')?;
    let mut eval = Evaluator {
        tokens: Lexer {
            input: body.as_bytes(),
            pos: 0,
        }
        .peekable(),
        vars,
    };
    let v = eval.expr(0, 0)?;
    if eval.tokens.peek().is_some() {
        return None;
    }
    v.is_finite().then_some(v)
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token<'a> {
    Num(f32),
    Name(&'a str),
    Op(u8),
    Open,
    Close,
    Junk,
}

struct Lexer<'a> {
    input: &'a [u8],
    pos: usize,
}

impl Lexer<'_> {
    fn run(&mut self, accept: impl Fn(u8) -> bool) {
        while self.input.get(self.pos).is_some_and(|&b| accept(b)) {
            self.pos += 1;
        }
    }
}

impl<'a> Iterator for Lexer<'a> {
    type Item = Token<'a>;

    fn next(&mut self) -> Option<Token<'a>> {
        self.run(|b| b.is_ascii_whitespace());
        let start = self.pos;
        let first = *self.input.get(start)?;
        self.pos += 1;
        Some(match first {
            b'+' | b'-' | b'*' | b'/' => Token::Op(first),
            b'(' => Token::Open,
            b')' => Token::Close,
            b'0'..=b'9' | b'.' => {
                // Digits with at most one dot, then an exponent only when it
                // has at least one digit.
                let mut dot = first == b'.';
                while let Some(&b) = self.input.get(self.pos) {
                    if b.is_ascii_digit() || (b == b'.' && !dot) {
                        dot |= b == b'.';
                        self.pos += 1;
                    } else {
                        break;
                    }
                }
                if matches!(self.input.get(self.pos), Some(b'e' | b'E')) {
                    let mut end = self.pos + 1;
                    if matches!(self.input.get(end), Some(b'+' | b'-')) {
                        end += 1;
                    }
                    if self.input.get(end).is_some_and(u8::is_ascii_digit) {
                        self.pos = end;
                        self.run(|b| b.is_ascii_digit());
                    }
                }
                std::str::from_utf8(&self.input[start..self.pos])
                    .ok()
                    .and_then(|text| text.parse::<f32>().ok())
                    .map_or(Token::Junk, Token::Num)
            }
            b if b.is_ascii_alphabetic() => {
                self.run(|b| b.is_ascii_alphabetic());
                std::str::from_utf8(&self.input[start..self.pos]).map_or(Token::Junk, Token::Name)
            }
            _ => Token::Junk,
        })
    }
}

/// Precedence climbing over `calc()` tokens: unary signs bind tightest,
/// then `* /`, then `+ -`, all left-associative.
struct Evaluator<'a, 'v> {
    tokens: std::iter::Peekable<Lexer<'a>>,
    vars: &'v Vars,
}

impl Evaluator<'_, '_> {
    const UNARY: u8 = 5;

    /// (left, right) binding power of a binary operator.
    fn binding(op: u8) -> (u8, u8) {
        if op == b'+' || op == b'-' {
            (1, 2)
        } else {
            (3, 4)
        }
    }

    fn expr(&mut self, min_power: u8, depth: usize) -> Option<f32> {
        if depth > MAX_CALC_DEPTH {
            return None;
        }
        let mut lhs = match self.tokens.next()? {
            Token::Num(v) => v,
            Token::Name(name) => self.vars.get(name)?,
            Token::Op(b'-') => -self.expr(Self::UNARY, depth + 1)?,
            Token::Op(b'+') => self.expr(Self::UNARY, depth + 1)?,
            Token::Open => {
                let inner = self.expr(0, depth + 1)?;
                (self.tokens.next() == Some(Token::Close)).then_some(inner)?
            }
            _ => return None,
        };
        while let Some(&Token::Op(op)) = self.tokens.peek() {
            let (left, right) = Self::binding(op);
            if left < min_power {
                break;
            }
            self.tokens.next();
            let rhs = self.expr(right, depth + 1)?;
            lhs = match op {
                b'+' => lhs + rhs,
                b'-' => lhs - rhs,
                b'*' => lhs * rhs,
                _ => lhs / rhs,
            };
        }
        Some(lhs)
    }
}

// ---------------------------------------------------------------------------
// Hex and named colors
// ---------------------------------------------------------------------------

fn from_bytes(r: u8, g: u8, b: u8, a: u8) -> Color {
    let unit = |v: u8| f32::from(v) / 255.0;
    Color {
        r: unit(r),
        g: unit(g),
        b: unit(b),
        a: unit(a),
    }
}

fn hex_digit(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// 3, 4, 6 or 8 hex digits (no `#`).
fn parse_hex(s: &str) -> Option<Color> {
    let mut digits = [0_u8; 8];
    let n = s.len();
    if !matches!(n, 3 | 4 | 6 | 8) {
        return None;
    }
    for (slot, &b) in digits.iter_mut().zip(s.as_bytes()) {
        *slot = hex_digit(b)?;
    }
    let short = |i: usize| digits[i] * 17;
    let long = |i: usize| digits[2 * i] * 16 + digits[2 * i + 1];
    Some(match n {
        3 => from_bytes(short(0), short(1), short(2), 255),
        4 => from_bytes(short(0), short(1), short(2), short(3)),
        6 => from_bytes(long(0), long(1), long(2), 255),
        _ => from_bytes(long(0), long(1), long(2), long(3)),
    })
}

fn named(s: &str) -> Option<Color> {
    lookup(&NAMED_COLORS, s).map(|[r, g, b]| from_bytes(r, g, b, 255))
}

/// The CSS Color 4 named colors.
const NAMED_COLORS: [(&str, [u8; 3]); 148] = [
    ("aliceblue", [240, 248, 255]),
    ("antiquewhite", [250, 235, 215]),
    ("aqua", [0, 255, 255]),
    ("aquamarine", [127, 255, 212]),
    ("azure", [240, 255, 255]),
    ("beige", [245, 245, 220]),
    ("bisque", [255, 228, 196]),
    ("black", [0, 0, 0]),
    ("blanchedalmond", [255, 235, 205]),
    ("blue", [0, 0, 255]),
    ("blueviolet", [138, 43, 226]),
    ("brown", [165, 42, 42]),
    ("burlywood", [222, 184, 135]),
    ("cadetblue", [95, 158, 160]),
    ("chartreuse", [127, 255, 0]),
    ("chocolate", [210, 105, 30]),
    ("coral", [255, 127, 80]),
    ("cornflowerblue", [100, 149, 237]),
    ("cornsilk", [255, 248, 220]),
    ("crimson", [220, 20, 60]),
    ("cyan", [0, 255, 255]),
    ("darkblue", [0, 0, 139]),
    ("darkcyan", [0, 139, 139]),
    ("darkgoldenrod", [184, 134, 11]),
    ("darkgray", [169, 169, 169]),
    ("darkgreen", [0, 100, 0]),
    ("darkgrey", [169, 169, 169]),
    ("darkkhaki", [189, 183, 107]),
    ("darkmagenta", [139, 0, 139]),
    ("darkolivegreen", [85, 107, 47]),
    ("darkorange", [255, 140, 0]),
    ("darkorchid", [153, 50, 204]),
    ("darkred", [139, 0, 0]),
    ("darksalmon", [233, 150, 122]),
    ("darkseagreen", [143, 188, 143]),
    ("darkslateblue", [72, 61, 139]),
    ("darkslategray", [47, 79, 79]),
    ("darkslategrey", [47, 79, 79]),
    ("darkturquoise", [0, 206, 209]),
    ("darkviolet", [148, 0, 211]),
    ("deeppink", [255, 20, 147]),
    ("deepskyblue", [0, 191, 255]),
    ("dimgray", [105, 105, 105]),
    ("dimgrey", [105, 105, 105]),
    ("dodgerblue", [30, 144, 255]),
    ("firebrick", [178, 34, 34]),
    ("floralwhite", [255, 250, 240]),
    ("forestgreen", [34, 139, 34]),
    ("fuchsia", [255, 0, 255]),
    ("gainsboro", [220, 220, 220]),
    ("ghostwhite", [248, 248, 255]),
    ("gold", [255, 215, 0]),
    ("goldenrod", [218, 165, 32]),
    ("gray", [128, 128, 128]),
    ("green", [0, 128, 0]),
    ("greenyellow", [173, 255, 47]),
    ("grey", [128, 128, 128]),
    ("honeydew", [240, 255, 240]),
    ("hotpink", [255, 105, 180]),
    ("indianred", [205, 92, 92]),
    ("indigo", [75, 0, 130]),
    ("ivory", [255, 255, 240]),
    ("khaki", [240, 230, 140]),
    ("lavender", [230, 230, 250]),
    ("lavenderblush", [255, 240, 245]),
    ("lawngreen", [124, 252, 0]),
    ("lemonchiffon", [255, 250, 205]),
    ("lightblue", [173, 216, 230]),
    ("lightcoral", [240, 128, 128]),
    ("lightcyan", [224, 255, 255]),
    ("lightgoldenrodyellow", [250, 250, 210]),
    ("lightgray", [211, 211, 211]),
    ("lightgreen", [144, 238, 144]),
    ("lightgrey", [211, 211, 211]),
    ("lightpink", [255, 182, 193]),
    ("lightsalmon", [255, 160, 122]),
    ("lightseagreen", [32, 178, 170]),
    ("lightskyblue", [135, 206, 250]),
    ("lightslategray", [119, 136, 153]),
    ("lightslategrey", [119, 136, 153]),
    ("lightsteelblue", [176, 196, 222]),
    ("lightyellow", [255, 255, 224]),
    ("lime", [0, 255, 0]),
    ("limegreen", [50, 205, 50]),
    ("linen", [250, 240, 230]),
    ("magenta", [255, 0, 255]),
    ("maroon", [128, 0, 0]),
    ("mediumaquamarine", [102, 205, 170]),
    ("mediumblue", [0, 0, 205]),
    ("mediumorchid", [186, 85, 211]),
    ("mediumpurple", [147, 112, 219]),
    ("mediumseagreen", [60, 179, 113]),
    ("mediumslateblue", [123, 104, 238]),
    ("mediumspringgreen", [0, 250, 154]),
    ("mediumturquoise", [72, 209, 204]),
    ("mediumvioletred", [199, 21, 133]),
    ("midnightblue", [25, 25, 112]),
    ("mintcream", [245, 255, 250]),
    ("mistyrose", [255, 228, 225]),
    ("moccasin", [255, 228, 181]),
    ("navajowhite", [255, 222, 173]),
    ("navy", [0, 0, 128]),
    ("oldlace", [253, 245, 230]),
    ("olive", [128, 128, 0]),
    ("olivedrab", [107, 142, 35]),
    ("orange", [255, 165, 0]),
    ("orangered", [255, 69, 0]),
    ("orchid", [218, 112, 214]),
    ("palegoldenrod", [238, 232, 170]),
    ("palegreen", [152, 251, 152]),
    ("paleturquoise", [175, 238, 238]),
    ("palevioletred", [219, 112, 147]),
    ("papayawhip", [255, 239, 213]),
    ("peachpuff", [255, 218, 185]),
    ("peru", [205, 133, 63]),
    ("pink", [255, 192, 203]),
    ("plum", [221, 160, 221]),
    ("powderblue", [176, 224, 230]),
    ("purple", [128, 0, 128]),
    ("rebeccapurple", [102, 51, 153]),
    ("red", [255, 0, 0]),
    ("rosybrown", [188, 143, 143]),
    ("royalblue", [65, 105, 225]),
    ("saddlebrown", [139, 69, 19]),
    ("salmon", [250, 128, 114]),
    ("sandybrown", [244, 164, 96]),
    ("seagreen", [46, 139, 87]),
    ("seashell", [255, 245, 238]),
    ("sienna", [160, 82, 45]),
    ("silver", [192, 192, 192]),
    ("skyblue", [135, 206, 235]),
    ("slateblue", [106, 90, 205]),
    ("slategray", [112, 128, 144]),
    ("slategrey", [112, 128, 144]),
    ("snow", [255, 250, 250]),
    ("springgreen", [0, 255, 127]),
    ("steelblue", [70, 130, 180]),
    ("tan", [210, 180, 140]),
    ("teal", [0, 128, 128]),
    ("thistle", [216, 191, 216]),
    ("tomato", [255, 99, 71]),
    ("turquoise", [64, 224, 208]),
    ("violet", [238, 130, 238]),
    ("wheat", [245, 222, 179]),
    ("white", [255, 255, 255]),
    ("whitesmoke", [245, 245, 245]),
    ("yellow", [255, 255, 0]),
    ("yellowgreen", [154, 205, 50]),
];

// ---------------------------------------------------------------------------
// Colorimetry (CSS Color 4 sample code constants, as f32)
// ---------------------------------------------------------------------------

type Mat3 = [[f32; 3]; 3];

fn mul3(m: &Mat3, v: [f32; 3]) -> [f32; 3] {
    m.map(|row| row[0] * v[0] + row[1] * v[1] + row[2] * v[2])
}

fn with_alpha([r, g, b]: [f32; 3], a: f32) -> Color {
    Color { r, g, b, a }
}

fn polar_to_rect(l: f32, c: f32, h: f32) -> [f32; 3] {
    [l, c * h.cos(), c * h.sin()]
}

fn rect_to_polar([l, a, b, alpha]: [f32; 4]) -> [f32; 4] {
    [l, (a * a + b * b).sqrt(), b.atan2(a), alpha]
}

/// sRGB transfer function, mirrored around zero.
fn srgb_decode(v: f32) -> f32 {
    let a = v.abs();
    if a <= 0.04045 {
        v / 12.92
    } else {
        v.signum() * ((a + 0.055) / 1.055).powf(2.4)
    }
}

fn srgb_encode(v: f32) -> f32 {
    let a = v.abs();
    if a > 0.0031308 {
        v.signum() * (1.055 * a.powf(1.0 / 2.4) - 0.055)
    } else {
        12.92 * v
    }
}

fn from_linear(rgb: [f32; 3], a: f32) -> Color {
    with_alpha(rgb.map(srgb_encode), a)
}

fn to_linear(c: Color) -> [f32; 3] {
    [c.r, c.g, c.b].map(srgb_decode)
}

// HSL / HWB / HSV -----------------------------------------------------------

/// Degrees wrapped into `[0, 360)`; NaN becomes 0, while an infinity's
/// remainder (NaN) passes through.
fn wrap_degrees(h: f32) -> f32 {
    if h.is_nan() {
        return 0.0;
    }
    let h = h % 360.0;
    if h < 0.0 {
        let h = h + 360.0;
        if h < 360.0 {
            h
        } else {
            0.0
        }
    } else {
        h
    }
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [f32; 3] {
    let h = wrap_degrees(h);
    let a = s * l.min(1.0 - l);
    [0.0_f32, 8.0, 4.0].map(|n| {
        let k = (n + h / 30.0) % 12.0;
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

fn hwb_to_rgb(h: f32, w: f32, b: f32) -> [f32; 3] {
    if w + b >= 1.0 {
        let gray = w / (w + b);
        return [gray; 3];
    }
    let f = 1.0 - w - b;
    hsl_to_rgb(h, 1.0, 0.5).map(|v| v * f + w)
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [f32; 3] {
    let h = wrap_degrees(h);
    [5.0_f32, 3.0, 1.0].map(|n| {
        let k = (n + h / 60.0) % 6.0;
        v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)
    })
}

/// Max, min and hue (degrees, `[0, 360)`) of channels clamped to `0..=1`.
fn hue_parts(c: Color) -> (f32, f32, f32) {
    let r = c.r.clamp(0.0, 1.0);
    let g = c.g.clamp(0.0, 1.0);
    let b = c.b.clamp(0.0, 1.0);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let d = max - min;
    let hue = if d == 0.0 {
        0.0
    } else {
        let sector = if max == r {
            (g - b) / d + if g < b { 6.0 } else { 0.0 }
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        let h = sector * 60.0;
        if h >= 360.0 {
            h - 360.0
        } else {
            h
        }
    };
    (max, min, hue)
}

fn to_hsla(c: Color) -> [f32; 4] {
    let (max, min, hue) = hue_parts(c);
    let l = (max + min) / 2.0;
    let d = max - min;
    let alpha = c.a.clamp(0.0, 1.0);
    if d == 0.0 {
        return [0.0, 0.0, l.clamp(0.0, 1.0), alpha];
    }
    let denom = l.min(1.0 - l);
    let s = if denom == 0.0 { 0.0 } else { (max - l) / denom };
    [hue, s.clamp(0.0, 1.0), l.clamp(0.0, 1.0), alpha]
}

fn to_hwba(c: Color) -> [f32; 4] {
    let (max, min, hue) = hue_parts(c);
    [
        hue,
        min.clamp(0.0, 1.0),
        (1.0 - max).clamp(0.0, 1.0),
        c.a.clamp(0.0, 1.0),
    ]
}

fn to_hsva(c: Color) -> [f32; 4] {
    let (max, min, hue) = hue_parts(c);
    let s = if max == 0.0 { 0.0 } else { (max - min) / max };
    [
        hue,
        s.clamp(0.0, 1.0),
        max.clamp(0.0, 1.0),
        c.a.clamp(0.0, 1.0),
    ]
}

// Oklab -----------------------------------------------------------------------

const OKLAB_TO_LMS: Mat3 = [
    [1.0, 0.39633778, 0.21580376],
    [1.0, -0.105561346, -0.06385417],
    [1.0, -0.08948418, -1.2914855],
];
const LMS_TO_LINEAR: Mat3 = [
    [4.0767417, -3.3077116, 0.23096994],
    [-1.268438, 2.6097574, -0.34131938],
    [-0.0041960864, -0.7034186, 1.7076147],
];
const LINEAR_TO_LMS: Mat3 = [
    [0.41222146, 0.53633255, 0.051445995],
    [0.2119035, 0.6806995, 0.10739696],
    [0.08830246, 0.28171885, 0.6299787],
];
const LMS_TO_OKLAB: Mat3 = [
    [0.21045426, 0.7936178, -0.004072047],
    [1.9779985, -2.4285922, 0.4505937],
    [0.025904037, 0.78277177, -0.80867577],
];

fn oklab_to_linear(l: f32, a: f32, b: f32) -> [f32; 3] {
    mul3(
        &LMS_TO_LINEAR,
        mul3(&OKLAB_TO_LMS, [l, a, b]).map(|v| v.powi(3)),
    )
}

fn to_oklaba(c: Color) -> [f32; 4] {
    let [l, a, b] = mul3(
        &LMS_TO_OKLAB,
        mul3(&LINEAR_TO_LMS, to_linear(c)).map(f32::cbrt),
    );
    [l, a, b, c.a.clamp(0.0, 1.0)]
}

fn to_oklcha(c: Color) -> [f32; 4] {
    rect_to_polar(to_oklaba(c))
}

// CIE XYZ and Lab -------------------------------------------------------------

const LINEAR_TO_XYZ_D50: Mat3 = [
    [0.4360747, 0.3850649, 0.1430804],
    [0.2225045, 0.7168786, 0.0606169],
    [0.0139322, 0.0971045, 0.7141733],
];
const XYZ_D50_TO_LINEAR: Mat3 = [
    [3.133856, -1.6168667, -0.4906146],
    [-0.9787684, 1.9161415, 0.033454],
    [0.0719453, -0.2289914, 1.4052427],
];
const LINEAR_TO_XYZ_D65: Mat3 = [
    [0.4124564, 0.3575761, 0.1804375],
    [0.2126729, 0.7151522, 0.072175],
    [0.0193339, 0.119192, 0.9503041],
];
const XYZ_D65_TO_LINEAR: Mat3 = [
    [3.2404542, -1.5371385, -0.4985314],
    [-0.969266, 1.8760108, 0.041556],
    [0.0556434, -0.2040259, 1.0572252],
];

/// D50 reference white.
const D50_WHITE: [f32; 3] = [0.96422, 1.0, 0.82521];
const LAB_DELTA: f32 = 6.0 / 29.0;
const LAB_DELTA2: f32 = LAB_DELTA * LAB_DELTA;
const LAB_DELTA3: f32 = LAB_DELTA2 * LAB_DELTA;

fn lab_to_linear(l: f32, a: f32, b: f32) -> [f32; 3] {
    let fy = (l + 16.0) / 116.0;
    let f = [fy + a / 500.0, fy, fy - b / 200.0];
    let mut xyz = [0.0; 3];
    for ((out, t), white) in xyz.iter_mut().zip(f).zip(D50_WHITE) {
        let cubed = if t > LAB_DELTA {
            t * t * t
        } else {
            (t - 16.0 / 116.0) * 3.0 * LAB_DELTA2
        };
        *out = white * cubed;
    }
    mul3(&XYZ_D50_TO_LINEAR, xyz)
}

fn to_laba(c: Color) -> [f32; 4] {
    let xyz = mul3(&LINEAR_TO_XYZ_D50, to_linear(c));
    let mut f = [0.0_f32; 3];
    for ((out, v), white) in f.iter_mut().zip(xyz).zip(D50_WHITE) {
        let t = v / white;
        *out = if t > LAB_DELTA3 {
            t.cbrt()
        } else {
            (t / (3.0 * LAB_DELTA2)) + (4.0 / 29.0)
        };
    }
    let [fx, fy, fz] = f;
    [
        116.0 * fy - 16.0,
        500.0 * (fx - fy),
        200.0 * (fy - fz),
        c.a.clamp(0.0, 1.0),
    ]
}

fn to_lcha(c: Color) -> [f32; 4] {
    rect_to_polar(to_laba(c))
}

// color() spaces ----------------------------------------------------------------

const A98_GAMMA: f32 = 563.0 / 256.0;
const A98_TO_SRGB: Mat3 = [
    [1.3983557, -0.39835575, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, -0.04292899, 1.0429289],
];
const SRGB_TO_A98: Mat3 = [
    [0.7151256, 0.28487438, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.041161947, 0.95883805],
];

const P3_TO_SRGB: Mat3 = [
    [1.2249402, -0.22494018, 0.0],
    [-0.042056955, 1.0420569, 0.0],
    [-0.019637555, -0.07863604, 1.0982736],
];
const SRGB_TO_P3: Mat3 = [
    [0.82246196, 0.17753804, 0.0],
    [0.0331942, 0.9668058, 0.0],
    [0.01708263, 0.07239744, 0.9105199],
];

const SRGB_TO_REC2020: Mat3 = [
    [0.6274039, 0.32928303, 0.043313067],
    [0.06909729, 0.9195404, 0.011362315],
    [0.01639144, 0.088013306, 0.89559525],
];
const REC2020_TO_SRGB: Mat3 = [
    [1.660491, -0.5876411, -0.07284986],
    [-0.12455048, 1.1328999, -0.008349422],
    [-0.018150764, -0.1005789, 1.1187297],
];
const REC2020_ALPHA: f32 = 1.0992968;
const REC2020_BETA: f32 = 0.01805397;

/// Rational sRGB <-> XYZ D65 matrices used on the ProPhoto path.
const EXACT_SRGB_TO_XYZ_D65: Mat3 = [
    [506752.0 / 1228815.0, 87881.0 / 245763.0, 12673.0 / 70218.0],
    [87098.0 / 409605.0, 175762.0 / 245763.0, 12673.0 / 175545.0],
    [7918.0 / 409605.0, 87881.0 / 737289.0, 1001167.0 / 1053270.0],
];
const EXACT_XYZ_D65_TO_SRGB: Mat3 = [
    [12831.0 / 3959.0, -329.0 / 214.0, -1974.0 / 3959.0],
    [
        -851781.0 / 878810.0,
        1648619.0 / 878810.0,
        36519.0 / 878810.0,
    ],
    [705.0 / 12673.0, -2585.0 / 12673.0, 705.0 / 667.0],
];
/// Bradford chromatic adaptation.
const D65_TO_D50: Mat3 = [
    [1.0479298, 0.02294687, -0.050192267],
    [0.02962781, 0.9904344, -0.017073799],
    [-0.00924304, 0.015055192, 0.75187427],
];
const D50_TO_D65: Mat3 = [
    [0.9554734, -0.023098538, 0.06325931],
    [-0.028369706, 1.0099955, 0.021041399],
    [0.012314002, -0.020507697, 1.3303659],
];
const PROPHOTO_TO_XYZ_D50: Mat3 = [
    [0.7977666, 0.1351813, 0.031347733],
    [0.28807482, 0.7118352, 8.993694e-5],
    [0.0, 0.0, 0.8251046],
];
const XYZ_D50_TO_PROPHOTO: Mat3 = [
    [1.3457869, -0.25557208, -0.051101863],
    [-0.5446307, 1.5082477, 0.020527447],
    [0.0, 0.0, 1.2119676],
];

fn a98_decode(v: f32) -> f32 {
    v.abs().powf(A98_GAMMA).copysign(v)
}

fn a98_encode(v: f32) -> f32 {
    v.abs().powf(1.0 / A98_GAMMA).copysign(v)
}

fn rec2020_decode(v: f32) -> f32 {
    let a = v.abs();
    let linear = if a < 4.5 * REC2020_BETA {
        a / 4.5
    } else {
        ((a + REC2020_ALPHA - 1.0) / REC2020_ALPHA).powf(1.0 / 0.45)
    };
    linear.copysign(v)
}

fn rec2020_encode(v: f32) -> f32 {
    let a = v.abs();
    let encoded = if a < REC2020_BETA {
        4.5 * a
    } else {
        REC2020_ALPHA * a.powf(0.45) - (REC2020_ALPHA - 1.0)
    };
    encoded.copysign(v)
}

fn prophoto_decode(v: f32) -> f32 {
    let a = v.abs();
    if a <= 16.0 / 512.0 {
        v / 16.0
    } else {
        v.signum() * a.powf(1.8)
    }
}

fn prophoto_encode(v: f32) -> f32 {
    let a = v.abs();
    if a >= 1.0 / 512.0 {
        v.signum() * a.powf(1.0 / 1.8)
    } else {
        16.0 * v
    }
}

/// `color(<space> x y z / alpha)` to sRGB.
fn from_space(space: Space, v: [f32; 3], alpha: f32) -> Color {
    let linear = match space {
        Space::Srgb => return with_alpha(v, alpha),
        Space::SrgbLinear => v,
        Space::A98Rgb => mul3(&A98_TO_SRGB, v.map(a98_decode)),
        Space::DisplayP3 => mul3(&P3_TO_SRGB, v.map(srgb_decode)),
        Space::DisplayP3Linear => mul3(&P3_TO_SRGB, v),
        Space::ProphotoRgb => {
            let d50 = mul3(&PROPHOTO_TO_XYZ_D50, v.map(prophoto_decode));
            mul3(&EXACT_XYZ_D65_TO_SRGB, mul3(&D50_TO_D65, d50))
        }
        Space::Rec2020 => mul3(&REC2020_TO_SRGB, v.map(rec2020_decode)),
        Space::XyzD50 => mul3(&XYZ_D50_TO_LINEAR, v),
        Space::XyzD65 => mul3(&XYZ_D65_TO_LINEAR, v),
    };
    from_linear(linear, alpha)
}

/// sRGB to `[x, y, z, alpha]` in `space` (alpha unclamped).
fn to_space(space: Space, c: Color) -> [f32; 4] {
    let [x, y, z] = match space {
        Space::Srgb => [c.r, c.g, c.b],
        Space::SrgbLinear => to_linear(c),
        Space::A98Rgb => mul3(&SRGB_TO_A98, to_linear(c)).map(a98_encode),
        Space::DisplayP3 => mul3(&SRGB_TO_P3, to_linear(c)).map(srgb_encode),
        Space::DisplayP3Linear => mul3(&SRGB_TO_P3, to_linear(c)),
        Space::ProphotoRgb => {
            let d65 = mul3(&EXACT_SRGB_TO_XYZ_D65, to_linear(c));
            mul3(&XYZ_D50_TO_PROPHOTO, mul3(&D65_TO_D50, d65)).map(prophoto_encode)
        }
        Space::Rec2020 => mul3(&SRGB_TO_REC2020, to_linear(c)).map(rec2020_encode),
        Space::XyzD50 => mul3(&LINEAR_TO_XYZ_D50, to_linear(c)),
        Space::XyzD65 => mul3(&LINEAR_TO_XYZ_D65, to_linear(c)),
    };
    [x, y, z, c.a]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgba(s: &str) -> [u8; 4] {
        parse(s).unwrap_or_else(|e| panic!("{s:?}: {e}")).to_rgba8()
    }

    #[test]
    fn keywords_and_hex() {
        assert_eq!(rgba("transparent"), [0, 0, 0, 0]);
        assert_eq!(rgba("  RebeccaPurple\n"), [102, 51, 153, 255]);
        assert_eq!(rgba("lightgoldenrodyellow"), [250, 250, 210, 255]);
        assert_eq!(rgba("#ff0"), [255, 255, 0, 255]);
        assert_eq!(rgba("#F0E8"), [255, 0, 238, 136]);
        assert_eq!(rgba("#12345678"), [0x12, 0x34, 0x56, 0x78]);
        assert_eq!(rgba("add"), [0xaa, 0xdd, 0xdd, 255]);
        assert_eq!(rgba("bada55"), [0xba, 0xda, 0x55, 255]);
        assert_eq!(parse("#12345"), Err(ParseColorError::InvalidHex));
        assert_eq!(parse("#"), Err(ParseColorError::InvalidHex));
        assert_eq!(parse("#red"), Err(ParseColorError::InvalidHex));
        assert_eq!(parse(""), Err(ParseColorError::Unrecognized));
        assert_eq!(parse("redd"), Err(ParseColorError::Unrecognized));
        assert_eq!(NAMED_COLORS.len(), 148);
    }

    #[test]
    fn functional_rgb_and_hues() {
        assert_eq!(rgba("rgb(255, 0, 0)"), [255, 0, 0, 255]);
        assert_eq!(rgba("RGBA (0 128 255 / 50%)"), [0, 128, 255, 128]);
        assert_eq!(rgba("rgb(300 -5 1e2 2)"), [255, 0, 100, 255]);
        assert_eq!(rgba("rgb(100%,50%,0%,.25)"), [255, 128, 0, 64]);
        assert_eq!(rgba("rgb(none none none / none)"), [0, 0, 0, 0]);
        assert_eq!(rgba("hsl(360deg,100%,50%)"), [255, 0, 0, 255]);
        assert_eq!(rgba("hsl(120 100 25)"), [0, 128, 0, 255]);
        assert_eq!(rgba("hsl(0.5turn 100% 50%)"), [0, 255, 255, 255]);
        assert_eq!(rgba("hsl(-400grad 100% 50%)"), [255, 0, 0, 255]);
        assert_eq!(rgba("hwb(0 0% 0%)"), [255, 0, 0, 255]);
        assert_eq!(rgba("hwb(0 60% 60%)"), [128, 128, 128, 255]);
        assert_eq!(rgba("hsv(240 100% 100%)"), [0, 0, 255, 255]);
        for bad in [
            "rgb(1 2)",
            "rgb(1,,2,3)",
            "rgb(1 2 3 4 5)",
            "rgb(inf 0 0)",
            "rgb(1x 0 0)",
        ] {
            assert_eq!(parse(bad), Err(ParseColorError::InvalidArguments), "{bad}");
        }
        assert_eq!(parse("rgbx(1 2 3)"), Err(ParseColorError::UnknownFunction));
    }

    #[test]
    fn lab_family_and_color_spaces() {
        assert_eq!(rgba("lab(50 0 0)"), [119, 119, 119, 255]);
        assert_eq!(rgba("lab(100% 0 0)"), [255, 255, 255, 255]);
        assert_eq!(rgba("lch(0 0 0)"), [0, 0, 0, 255]);
        assert_eq!(rgba("oklab(1 0 0)"), [255, 255, 255, 255]);
        assert_eq!(rgba("oklch(62.8% 0.2577 29.23)"), [255, 0, 0, 255]);
        assert_eq!(rgba("color(srgb 1 0.5 0)"), [255, 128, 0, 255]);
        assert_eq!(rgba("color(srgb-linear 1 0 0)"), [255, 0, 0, 255]);
        for space in [
            "srgb",
            "srgb-linear",
            "a98-rgb",
            "display-p3",
            "display-p3-linear",
            "prophoto-rgb",
            "rec2020",
        ] {
            assert_eq!(
                rgba(&format!("color({space} 1 1 1)")),
                [255, 255, 255, 255],
                "{space}"
            );
            assert_eq!(
                rgba(&format!("color({space} 0 0 0 / 0.5)")),
                [0, 0, 0, 128],
                "{space}"
            );
        }
        assert_eq!(rgba("color(xyz 0.9505 1 1.089)"), [255, 255, 255, 255]);
        assert_eq!(rgba("color(xyz-d50 0.9642 1 0.8252)"), [255, 255, 255, 255]);
        assert_eq!(
            parse("color(lab 1 2 3)"),
            Err(ParseColorError::InvalidArguments)
        );
    }

    #[test]
    fn relative_colors_and_calc() {
        assert_eq!(rgba("rgb(from red r g b)"), [255, 0, 0, 255]);
        assert_eq!(rgba("rgb(from red b r g / 50%)"), [0, 255, 0, 128]);
        assert_eq!(
            rgba("rgb(from #102030 calc(r * 2) calc((g + 2) / 2 - -1) none)"),
            [32, 18, 0, 255]
        );
        assert_eq!(rgba("hsl(from red calc(h + 120) s l)"), [0, 255, 0, 255]);
        assert_eq!(
            rgba("color(from red srgb calc(1 / 1e50) g b / alpha)"),
            [0, 0, 0, 255]
        );
        assert_eq!(
            rgba("rgb(from rgb(from blue b g r) r g b / calc(alpha / 4))"),
            [255, 0, 0, 64]
        );
        assert_eq!(rgba("rgb(from red calc(-2 * -3e1) 0 0)"), [60, 0, 0, 255]);
        for bad in [
            "rgb(from red r g)",
            "rgb(from red r,g,b)",
            "rgb(from red x g b)",
            "rgb(from red calc(1 +) g b)",
            "rgb(from red calc(1e39 - 1e39) g b)",
            "rgb(form red r g b)",
            "rgb(from nope r g b)",
        ] {
            assert_eq!(parse(bad), Err(ParseColorError::InvalidArguments), "{bad}");
        }
    }

    #[test]
    fn nesting_limits() {
        let nest = |levels: usize| {
            let mut s = String::from("red");
            for _ in 0..levels {
                s = format!("rgb(from {s} r g b)");
            }
            s
        };
        assert!(parse(&nest(32)).is_ok());
        assert!(parse(&nest(33)).is_err());

        let parens = |levels: usize| {
            format!(
                "rgb(from red calc({}1{}) g b)",
                "(".repeat(levels),
                ")".repeat(levels)
            )
        };
        assert!(parse(&parens(65)).is_ok());
        assert!(parse(&parens(66)).is_err());
    }

    #[test]
    fn to_rgba8_saturates() {
        let c = Color {
            r: -3.0,
            g: 7.0,
            b: f32::NAN,
            a: 0.5,
        };
        assert_eq!(c.to_rgba8(), [0, 255, 0, 128]);
    }
}
