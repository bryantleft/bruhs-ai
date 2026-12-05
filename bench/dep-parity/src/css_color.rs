//! Parity: `bruhs_models::css_color` against `csscolorparser` 0.9.2.
//!
//! Every case compares accept/reject and, when both accept, `to_rgba8()`
//! (counted in each category). The raw `f32` channels of accepted colors are
//! compared bit for bit (NaN equals NaN) in the separate "raw f32 channels"
//! category.

use crate::common::{Rng, Tally};
use bruhs_models::css_color as ours;

struct Run {
    raw: Tally,
}

impl Run {
    fn check(&mut self, t: &mut Tally, s: &str) {
        let theirs = csscolorparser::parse(s);
        let mine = ours::parse(s);
        match (theirs, mine) {
            (Ok(a), Ok(b)) => {
                let (ta, tb) = (a.to_rgba8(), b.to_rgba8());
                t.check(ta == tb, || format!("{s:?}: original {ta:?}, ours {tb:?}"));
                let fa = [a.r, a.g, a.b, a.a];
                let fb = [b.r, b.g, b.b, b.a];
                let same = fa
                    .iter()
                    .zip(fb)
                    .all(|(x, y)| x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()));
                self.raw
                    .check(same, || format!("{s:?}: original {fa:?}, ours {fb:?}"));
            }
            (Err(_), Err(_)) => t.check(true, String::new),
            (a, b) => t.check(false, || {
                format!(
                    "{s:?}: original {}, ours {}",
                    a.map_or_else(|e| format!("Err({e})"), |c| format!("{:?}", c.to_rgba8())),
                    b.map_or_else(|e| format!("Err({e})"), |c| format!("{:?}", c.to_rgba8())),
                )
            }),
        }
    }
}

const NAMES: [&str; 148] = [
    "aliceblue",
    "antiquewhite",
    "aqua",
    "aquamarine",
    "azure",
    "beige",
    "bisque",
    "black",
    "blanchedalmond",
    "blue",
    "blueviolet",
    "brown",
    "burlywood",
    "cadetblue",
    "chartreuse",
    "chocolate",
    "coral",
    "cornflowerblue",
    "cornsilk",
    "crimson",
    "cyan",
    "darkblue",
    "darkcyan",
    "darkgoldenrod",
    "darkgray",
    "darkgreen",
    "darkgrey",
    "darkkhaki",
    "darkmagenta",
    "darkolivegreen",
    "darkorange",
    "darkorchid",
    "darkred",
    "darksalmon",
    "darkseagreen",
    "darkslateblue",
    "darkslategray",
    "darkslategrey",
    "darkturquoise",
    "darkviolet",
    "deeppink",
    "deepskyblue",
    "dimgray",
    "dimgrey",
    "dodgerblue",
    "firebrick",
    "floralwhite",
    "forestgreen",
    "fuchsia",
    "gainsboro",
    "ghostwhite",
    "gold",
    "goldenrod",
    "gray",
    "green",
    "greenyellow",
    "grey",
    "honeydew",
    "hotpink",
    "indianred",
    "indigo",
    "ivory",
    "khaki",
    "lavender",
    "lavenderblush",
    "lawngreen",
    "lemonchiffon",
    "lightblue",
    "lightcoral",
    "lightcyan",
    "lightgoldenrodyellow",
    "lightgray",
    "lightgreen",
    "lightgrey",
    "lightpink",
    "lightsalmon",
    "lightseagreen",
    "lightskyblue",
    "lightslategray",
    "lightslategrey",
    "lightsteelblue",
    "lightyellow",
    "lime",
    "limegreen",
    "linen",
    "magenta",
    "maroon",
    "mediumaquamarine",
    "mediumblue",
    "mediumorchid",
    "mediumpurple",
    "mediumseagreen",
    "mediumslateblue",
    "mediumspringgreen",
    "mediumturquoise",
    "mediumvioletred",
    "midnightblue",
    "mintcream",
    "mistyrose",
    "moccasin",
    "navajowhite",
    "navy",
    "oldlace",
    "olive",
    "olivedrab",
    "orange",
    "orangered",
    "orchid",
    "palegoldenrod",
    "palegreen",
    "paleturquoise",
    "palevioletred",
    "papayawhip",
    "peachpuff",
    "peru",
    "pink",
    "plum",
    "powderblue",
    "purple",
    "rebeccapurple",
    "red",
    "rosybrown",
    "royalblue",
    "saddlebrown",
    "salmon",
    "sandybrown",
    "seagreen",
    "seashell",
    "sienna",
    "silver",
    "skyblue",
    "slateblue",
    "slategray",
    "slategrey",
    "snow",
    "springgreen",
    "steelblue",
    "tan",
    "teal",
    "thistle",
    "tomato",
    "turquoise",
    "violet",
    "wheat",
    "white",
    "whitesmoke",
    "yellow",
    "yellowgreen",
];

const FUNCS: [&str; 13] = [
    "rgb", "rgba", "hsl", "hsla", "hwb", "hwba", "hsv", "hsva", "lab", "lch", "oklab", "oklch",
    "color",
];

const SPACES: [&str; 10] = [
    "srgb",
    "srgb-linear",
    "a98-rgb",
    "display-p3",
    "display-p3-linear",
    "prophoto-rgb",
    "rec2020",
    "xyz-d50",
    "xyz-d65",
    "xyz",
];

const KEYWORDS: [&str; 14] = [
    "r", "g", "b", "alpha", "h", "s", "l", "w", "v", "a", "c", "x", "y", "z",
];

fn random_case(rng: &mut Rng, s: &str) -> String {
    match rng.below(4) {
        0 => s.to_string(),
        1 => s.to_ascii_uppercase(),
        _ => s
            .chars()
            .map(|c| {
                if rng.chance(50) {
                    c.to_ascii_uppercase()
                } else {
                    c
                }
            })
            .collect(),
    }
}

fn ws(rng: &mut Rng) -> &'static str {
    rng.pick(&[
        "", "", "", " ", "  ", "\t", "\n", "\r\n", "\x0c", "\x0b", "\u{a0}", "\u{3000}", " \t ",
    ])
}

fn int(rng: &mut Rng) -> String {
    match rng.below(4) {
        0 => rng.range(0, 255).to_string(),
        1 => rng.range(0, 100).to_string(),
        2 => rng.range(-400, 400).to_string(),
        _ => rng.range(-100_000, 100_000).to_string(),
    }
}

fn number(rng: &mut Rng) -> String {
    match rng.below(16) {
        0..=3 => int(rng),
        4..=6 => format!("{}.{}", rng.range(-300, 300), rng.range(0, 99_999)),
        7 => format!("{:.*}", rng.below(9), rng.unit() * 2.0 - 0.5),
        8 => format!("{}.{}", *rng.pick(&["", "-", "+"]), rng.range(0, 999)),
        9 => format!("{}.", rng.range(-50, 300)),
        10 => format!(
            "{}{}{}{}",
            rng.pick(&["1", "2.5", ".5", "-3", "+7", "0", "9.99"]),
            rng.pick(&["e", "E"]),
            rng.pick(&["", "+", "-"]),
            rng.range(0, 50)
        ),
        11 => format!("{}", rng.unit() as f32),
        12 => format!(
            "{}",
            (rng.unit() * 2.0 - 1.0) * 10f64.powi(rng.range(-40, 40) as i32)
        ),
        13 => rng
            .pick(&[
                "0", "-0", "+0", "0.0", "-0.0", "1", "100", "255", "360", "1e2", "1e39", "-1e39",
                "3.4e38", "3.5e38", "1e-46", "1e-30", "inf", "-inf", "+inf", "NaN", "nan",
                "infinity", "Infinity", "none", "NONE", "None", ".", "", "-", "+", "1e", "1e+",
                "--1", "1..2", "1.2.3", "0x10", "1_0", "e5", ".e1", "1.e1", "00012", "1 2",
            ])
            .to_string(),
        _ => format!("{}", rng.range(-2, 2) as f64 + rng.unit()),
    }
}

fn suffix(rng: &mut Rng, angle: bool) -> &'static str {
    if angle {
        rng.pick(&[
            "", "", "", "deg", "DEG", "Deg", "grad", "rad", "RAD", "turn", "Turn", "%", "", "rads",
            "de", "g",
        ])
    } else {
        rng.pick(&["", "", "", "", "%", "%", "%%", "px", "deg", "e", " %"])
    }
}

fn arg(rng: &mut Rng, angle: bool) -> String {
    if rng.chance(4) {
        return random_case(rng, "none");
    }
    let n = number(rng);
    format!("{n}{}", suffix(rng, angle))
}

fn sep(rng: &mut Rng) -> &'static str {
    rng.pick(&[
        " ", " ", " ", ",", ",", ", ", " ,", " , ", "  ", "\t", "\n", ",,", "/", " / ", "", ", ,",
    ])
}

fn alpha_sep(rng: &mut Rng) -> &'static str {
    rng.pick(&[
        " / ", "/", " /", "/ ", ",", ", ", " ", " ", "//", " , ", ",/", "",
    ])
}

fn func_name(rng: &mut Rng) -> String {
    if rng.chance(4) {
        return rng
            .pick(&[
                "rgbx", "hs", "colour", "lab2", "", "hwb a", "okla", "calc", "from", "r",
            ])
            .to_string();
    }
    let f = *rng.pick(&FUNCS);
    random_case(rng, f)
}

fn space_name(rng: &mut Rng) -> String {
    if rng.chance(5) {
        return rng
            .pick(&["lab", "p3", "srgb-lin", "xyz-d55", "rgb", "", "display_p3"])
            .to_string();
    }
    let s = *rng.pick(&SPACES);
    random_case(rng, s)
}

fn absolute(rng: &mut Rng) -> String {
    let name = func_name(rng);
    let is_color = name.eq_ignore_ascii_case("color");
    let hue_at = match name.to_ascii_lowercase().as_str() {
        "hsl" | "hsla" | "hwb" | "hwba" | "hsv" | "hsva" => Some(0),
        "lch" | "oklch" => Some(2),
        _ => None,
    };
    let mut s = format!("{name}{}(", if rng.chance(10) { ws(rng) } else { "" });
    s.push_str(ws(rng));
    if is_color || rng.chance(2) {
        s.push_str(&space_name(rng));
        s.push_str(if rng.chance(90) { " " } else { sep(rng) });
    }
    let count = match rng.below(20) {
        0 => 2,
        1 => 5,
        2..=8 => 4,
        _ => 3,
    };
    for i in 0..count {
        if i > 0 {
            s.push_str(if i == 3 { alpha_sep(rng) } else { sep(rng) });
        }
        s.push_str(&arg(rng, hue_at == Some(i)));
    }
    s.push_str(ws(rng));
    s.push(')');
    if rng.chance(3) {
        s.push(')');
    }
    format!("{}{s}{}", ws(rng), ws(rng))
}

fn calc_expr(rng: &mut Rng, depth: u32, keys: &[&'static str]) -> String {
    let atom = |rng: &mut Rng| -> String {
        match rng.below(10) {
            0..=3 => number(rng),
            4..=6 => {
                let k = keyword(rng, keys);
                random_case(rng, k)
            }
            7 => rng
                .pick(&[".", "1e", "%", "x", "none", "1.5.2", "2e+", "pi"])
                .to_string(),
            _ => int(rng),
        }
    };
    if depth == 0 || rng.chance(30) {
        return atom(rng);
    }
    let sp = |rng: &mut Rng| *rng.pick(&["", "", " ", "  ", "\t"]);
    match rng.below(10) {
        0 => format!("-{}", calc_expr(rng, depth - 1, keys)),
        1 => format!("+{}", calc_expr(rng, depth - 1, keys)),
        2 | 3 => format!(
            "({}{}{})",
            sp(rng),
            calc_expr(rng, depth - 1, keys),
            sp(rng)
        ),
        _ => {
            let op = *rng.pick(&["+", "-", "*", "/", "+", "-", "*", "/", "", "%", "**"]);
            format!(
                "{}{}{op}{}{}",
                calc_expr(rng, depth - 1, keys),
                sp(rng),
                sp(rng),
                calc_expr(rng, depth - 1, keys)
            )
        }
    }
}

/// Usually one of the family's own channel keywords, sometimes any.
fn keyword(rng: &mut Rng, keys: &[&'static str]) -> &'static str {
    if rng.chance(80) {
        rng.pick(keys)
    } else {
        rng.pick(&KEYWORDS)
    }
}

/// The channel keywords of a (lowercased) function name and color space.
fn family_keys(name: &str, space: &str) -> &'static [&'static str] {
    match name {
        "rgb" | "rgba" => &["r", "g", "b", "alpha"],
        "hsl" | "hsla" => &["h", "s", "l", "alpha"],
        "hwb" | "hwba" => &["h", "w", "b", "alpha"],
        "hsv" | "hsva" => &["h", "s", "v", "alpha"],
        "lab" | "oklab" => &["l", "a", "b", "alpha"],
        "lch" | "oklch" => &["l", "c", "h", "alpha"],
        _ if space.starts_with("xyz") => &["x", "y", "z", "alpha"],
        _ => &["r", "g", "b", "alpha"],
    }
}

fn rel_channel(rng: &mut Rng, angle: bool, keys: &[&'static str]) -> String {
    match rng.below(10) {
        0..=2 => {
            let k = keyword(rng, keys);
            random_case(rng, k)
        }
        3..=4 => arg(rng, angle),
        5 => random_case(rng, "none"),
        _ => {
            let call = random_case(rng, "calc");
            let d = rng.range(0, 4) as u32;
            let inner = calc_expr(rng, d, keys);
            let close = if rng.chance(95) { ")" } else { "" };
            format!("{call}({inner}{close}")
        }
    }
}

fn simple_color(rng: &mut Rng) -> String {
    match rng.below(5) {
        0 => rng.pick(&NAMES).to_string(),
        1 => format!("#{:06x}", rng.next() & 0xff_ffff),
        2 => format!("#{:08x}", rng.next() & 0xffff_ffff),
        3 => "transparent".to_string(),
        _ => absolute(rng),
    }
}

fn relative(rng: &mut Rng, depth: u32) -> String {
    let name = func_name(rng);
    let is_color = name.eq_ignore_ascii_case("color");
    let hue_at = match name.to_ascii_lowercase().as_str() {
        "hsl" | "hsla" | "hwb" | "hwba" | "hsv" | "hsva" => Some(0),
        "lch" | "oklch" => Some(2),
        _ => None,
    };
    let origin = if depth > 0 && rng.chance(25) {
        relative(rng, depth - 1)
    } else {
        simple_color(rng)
    };
    let from = if rng.chance(95) {
        random_case(rng, "from")
    } else {
        rng.pick(&["form", "fro", "", "from,"]).to_string()
    };
    let gap = |rng: &mut Rng| -> &'static str {
        if rng.chance(92) {
            rng.pick(&[" ", " ", "  ", "\t"])
        } else {
            rng.pick(&[",", ", ", "/", ""])
        }
    };
    let mut s = format!("{name}({}{from}{}{origin}{}", ws(rng), gap(rng), gap(rng));
    let mut space = String::new();
    if is_color || rng.chance(2) {
        space = space_name(rng);
        s.push_str(&space);
        s.push_str(gap(rng));
    }
    let keys = family_keys(&name.to_ascii_lowercase(), &space.to_ascii_lowercase());
    let count = match rng.below(20) {
        0 => 2,
        1 => 4,
        _ => 3,
    };
    for i in 0..count {
        if i > 0 {
            s.push_str(gap(rng));
        }
        s.push_str(&rel_channel(rng, hue_at == Some(i), keys));
    }
    if rng.chance(50) {
        s.push_str(alpha_sep(rng));
        s.push_str(&rel_channel(rng, false, keys));
    }
    s.push_str(ws(rng));
    s.push(')');
    s
}

fn mutate(rng: &mut Rng, s: &str) -> String {
    const CHARS: &[char] = &[
        '(', ')', '/', ',', '%', ' ', '-', '+', '.', 'e', '#', '0', '1', '5', '9', 'a', 'f', 'n',
        'x', 'z', '\t', '*', 'g', 'r', 'b', 'd', 'é', '\u{a0}', '\u{3000}', 'K',
    ];
    let mut chars: Vec<char> = s.chars().collect();
    for _ in 0..rng.range(1, 3) {
        let len = chars.len();
        match rng.below(4) {
            0 => {
                let at = rng.below(len + 1);
                chars.insert(at, *rng.pick(CHARS));
            }
            1 if len > 0 => {
                chars.remove(rng.below(len));
            }
            2 if len > 0 => {
                let at = rng.below(len);
                chars[at] = *rng.pick(CHARS);
            }
            _ if len > 1 => {
                let a = rng.below(len);
                let b = (a + 1 + rng.below(4)).min(len);
                let piece: Vec<char> = chars[a..b].to_vec();
                let at = rng.below(chars.len() + 1);
                for (k, c) in piece.into_iter().enumerate() {
                    chars.insert(at + k, c);
                }
            }
            _ => {}
        }
    }
    chars.into_iter().collect()
}

fn named(run: &mut Run, rng: &mut Rng) -> Tally {
    let mut t = Tally::new("named colors + transparent");
    for name in NAMES.iter().copied().chain(["transparent"]) {
        let upper = name.to_ascii_uppercase();
        let fixed = [
            name.to_string(),
            upper.clone(),
            format!(" {name} "),
            format!("\t{upper}\n"),
            format!("\u{a0}{name}\u{3000}"),
            format!("\x0b{name}\x0c"),
            format!("#{name}"),
            format!("{name}x"),
            format!("{name} x"),
            name[..name.len() - 1].to_string(),
            format!("{name}()"),
            format!("{name}(0 0 0)"),
            name.replace('e', "é"),
            name.replace('k', "\u{212a}"),
            name.replace('s', "\u{17f}"),
        ];
        for s in &fixed {
            run.check(&mut t, s);
        }
        for _ in 0..30 {
            let s = random_case(rng, name);
            let s = format!("{}{s}{}", ws(rng), ws(rng));
            run.check(&mut t, &s);
        }
    }
    t
}

fn hex(run: &mut Run, rng: &mut Rng) -> Tally {
    let mut t = Tally::new("hex");
    const DIGITS: &[u8] = b"0123456789abcdefABCDEF";
    const JUNK: &[u8] = b"gGxz #-+.%\t()";
    for len in 0..=10 {
        for _ in 0..4000 {
            let mut s: Vec<u8> = (0..len).map(|_| *rng.pick(DIGITS)).collect();
            if rng.chance(20) && len > 0 {
                let at = rng.below(len);
                s[at] = *rng.pick(JUNK);
            }
            let body = String::from_utf8(s).expect("hex digits and junk are ASCII");
            let prefix = *rng.pick(&["#", "#", "", "##", " #", "# "]);
            let s = format!("{}{prefix}{body}{}", ws(rng), ws(rng));
            run.check(&mut t, &s);
        }
    }
    for s in [
        "#",
        "",
        " ",
        "#fff",
        "#FFF",
        "fff",
        "#ffff",
        "#fffff",
        "#fffffff",
        "#fffffffff",
        "0x123",
        "#ééé",
        "éé",
        "#12345g",
        "123",
        "1234",
        "123456",
        "12345678",
        "bad",
        "dead",
        "beef",
        "cafe",
        "face",
        "fade",
        "decade",
        "facade",
        "#\u{ff10}12",
    ] {
        run.check(&mut t, s);
    }
    t
}

fn absolute_funcs(run: &mut Run, rng: &mut Rng) -> Tally {
    let mut t = Tally::new("absolute functions");
    for _ in 0..220_000 {
        let s = absolute(rng);
        run.check(&mut t, &s);
    }
    t
}

fn absolute_valid(run: &mut Run, rng: &mut Rng) -> Tally {
    // Mostly well-formed calls, so most cases exercise the conversions.
    let mut t = Tally::new("absolute well-formed");
    for _ in 0..150_000 {
        let f = *rng.pick(&FUNCS);
        let hue_at = match f {
            "hsl" | "hsla" | "hwb" | "hwba" | "hsv" | "hsva" => Some(0),
            "lch" | "oklch" => Some(2),
            _ => None,
        };
        let mut s = format!("{f}(");
        if f == "color" {
            s.push_str(rng.pick(&SPACES));
            s.push(' ');
        }
        let comma = rng.chance(40);
        for i in 0..3 {
            if i > 0 {
                s.push_str(if comma { ", " } else { " " });
            }
            let v = match rng.below(6) {
                0 => format!("{}%", rng.range(-20, 120)),
                1 => format!("{:.3}", rng.unit() * 1.4 - 0.2),
                2 => format!("{}", rng.range(-50, 400)),
                3 => format!("{:.4}", (rng.unit() - 0.5) * 300.0),
                4 => format!("{}e{}", rng.range(-9, 9), rng.range(-3, 3)),
                _ => format!("{:.6}", rng.unit()),
            };
            let unit = if hue_at == Some(i) {
                *rng.pick(&["", "deg", "grad", "rad", "turn"])
            } else {
                ""
            };
            s.push_str(&v);
            s.push_str(unit);
        }
        if rng.chance(50) {
            s.push_str(if comma { ", " } else { " / " });
            if rng.chance(50) {
                s.push_str(&format!("{}%", rng.range(-10, 110)));
            } else {
                s.push_str(&format!("{:.3}", rng.unit() * 1.2 - 0.1));
            }
        }
        s.push(')');
        run.check(&mut t, &s);
    }
    t
}

fn relative_colors(run: &mut Run, rng: &mut Rng) -> Tally {
    let mut t = Tally::new("relative colors + calc()");
    for _ in 0..200_000 {
        let s = relative(rng, 3);
        run.check(&mut t, &s);
    }
    t
}

fn relative_valid(run: &mut Run, rng: &mut Rng) -> Tally {
    // Well-formed relative colors with their own family's keywords.
    let mut t = Tally::new("relative well-formed");
    let families: [(&str, [&str; 3]); 13] = [
        ("rgb", ["r", "g", "b"]),
        ("rgba", ["r", "g", "b"]),
        ("hsl", ["h", "s", "l"]),
        ("hwb", ["h", "w", "b"]),
        ("hsv", ["h", "s", "v"]),
        ("lab", ["l", "a", "b"]),
        ("lch", ["l", "c", "h"]),
        ("oklab", ["l", "a", "b"]),
        ("oklch", ["l", "c", "h"]),
        ("color", ["r", "g", "b"]),
        ("color", ["x", "y", "z"]),
        ("color", ["r", "g", "b"]),
        ("color", ["r", "g", "b"]),
    ];
    for _ in 0..120_000 {
        let (f, keys) = *rng.pick(&families);
        let origin = simple_color(rng);
        let mut s = format!("{f}(from {origin} ");
        if f == "color" {
            let space = if keys[0] == "x" {
                *rng.pick(&["xyz", "xyz-d50", "xyz-d65"])
            } else {
                *rng.pick(&SPACES[..7])
            };
            s.push_str(space);
            s.push(' ');
        }
        for (i, k) in keys.iter().enumerate() {
            if i > 0 {
                s.push(' ');
            }
            let v = match rng.below(5) {
                0 | 1 => k.to_string(),
                2 => format!(
                    "calc({k} {} {})",
                    rng.pick(&["+", "-", "*", "/"]),
                    rng.range(1, 9)
                ),
                3 => format!(
                    "calc(({k} + {}) * {:.2})",
                    rng.range(-50, 50),
                    rng.unit() * 2.0
                ),
                _ => format!("{}", rng.range(0, 100)),
            };
            s.push_str(&v);
        }
        if rng.chance(40) {
            s.push_str(rng.pick(&[" / alpha", " / calc(alpha / 2)", " / 50%", " / 0.3", " / 2"]));
        }
        s.push(')');
        run.check(&mut t, &s);
    }
    t
}

fn calc_focus(run: &mut Run, rng: &mut Rng) -> Tally {
    let mut t = Tally::new("calc() expressions");
    for _ in 0..120_000 {
        let f = *rng.pick(&["rgb", "hsl", "lab", "oklch", "color"]);
        let space = if f == "color" { "srgb " } else { "" };
        let keys = family_keys(f, "srgb");
        let d = rng.range(1, 6) as u32;
        let e1 = calc_expr(rng, d, keys);
        let e2 = calc_expr(rng, 2, keys);
        let call = random_case(rng, "calc");
        let s = format!("{f}(from red {space}{call}({e1}) {call}({e2}) none)");
        run.check(&mut t, &s);
    }
    t
}

fn limits(run: &mut Run) -> Tally {
    let mut t = Tally::new("depth limits");
    for levels in 0..40 {
        let mut s = "red".to_string();
        for i in 0..levels {
            s = match i % 4 {
                0 => format!("rgb(from {s} r g b)"),
                1 => format!("hsl(from {s} h s l / alpha)"),
                2 => format!("color(from {s} srgb r g b)"),
                _ => format!("oklch(from {s} l c h)"),
            };
        }
        run.check(&mut t, &s);
    }
    for n in 55..75 {
        for (open, close) in [
            ("(", ")"),
            ("-", ""),
            ("+", ""),
            ("-(", ")"),
            ("1+", ""),
            ("2*", ""),
        ] {
            let inner = format!("{}1{}", open.repeat(n), close.repeat(n));
            for f in ["rgb(from red calc({}) g b)", "hsl(from red calc({}) s l)"] {
                let s = f.replace("{}", &inner);
                run.check(&mut t, &s);
            }
        }
        let chain = vec!["1"; n].join(" * ");
        run.check(&mut t, &format!("rgb(from red calc({chain}) g b)"));
        let right = (0..n).fold("1".to_string(), |acc, _| format!("1 - {acc} * 1"));
        run.check(&mut t, &format!("rgb(from red calc({right}) g b)"));
    }
    t
}

fn edge_cases(run: &mut Run) -> Tally {
    let mut t = Tally::new("hand-picked edge cases");
    let cases = [
        "rgb(255,0,0)",
        "rgb(255 0 0)",
        "rgb(255, 0, 0, 0.5)",
        "rgb(255 0 0 / 50%)",
        "rgb(255 0 0 0.5)",
        "rgb(255,0,0 / 0.5)",
        "rgb(255 0 0,0.5)",
        "rgb(255 0 0 /)",
        "rgb(255 0 0 / 0.5 )",
        "rgb( 255 0 0 )",
        "rgb (255 0 0)",
        "RGB(255 0 0)",
        "rgb(255 0 0))",
        "rgb((255) 0 0)",
        "rgb(255 0 0",
        "rgb255 0 0)",
        "rgb()",
        "rgb(,255,0,0)",
        "rgb(255,,0,0)",
        "rgb(255 , 0 , 0)",
        "rgb(255/0/0)",
        "rgb(255 0 0 / 1 / 1)",
        "rgb(1e2 1E2 1e+2)",
        "rgb(+1 .5 5.)",
        "rgb(-0 -0 -0)",
        "rgb(none 0 0)",
        "rgb(255 0 0 / none)",
        "rgb(50% 50% 50% / 50%)",
        "rgb(inf 0 0)",
        "rgb(nan 0 0)",
        "rgb(1e39 0 0)",
        "rgba(0 0 0 / 2)",
        "rgba(0 0 0 / -1)",
        "hsl(120 50 50)",
        "hsl(120deg 50% 50%)",
        "hsl(1.5rad 50% 50%)",
        "hsl(0.25turn 50% 50%)",
        "hsl(100grad 50% 50%)",
        "hsl(1e38turn 50% 50%)",
        "hsl(-1e38 50% 50%)",
        "hsl(3e38rad 50% 50%)",
        "hsl(none 50% 50%)",
        "hsl(120 150% 50%)",
        "hsl(120 -50% 50%)",
        "hsl(120 50% 150%)",
        "hsl(-120 50% 50%)",
        "hsl(720 50% 50%)",
        "hsl(-360 50% 50%)",
        "hsl(-1e-40 50% 50%)",
        "hsl(120 50% 50% 50%)",
        "hwb(120 30% 40%)",
        "hwb(120 70% 70%)",
        "hwb(120 0 0)",
        "hwb(120 -50 0)",
        "hwb(120 0% 0% / 0)",
        "hsv(120 50% 50%)",
        "hsv(120 150 50)",
        "lab(50 20 -30)",
        "lab(50% 20% -30%)",
        "lab(150 0 0)",
        "lab(-10 0 0)",
        "lab(50 1e38 0)",
        "lab(50 -1e38 1e38)",
        "lch(50 30 120)",
        "lch(50% 50% 120deg)",
        "lch(50 -30 120)",
        "lch(50 30 1e38)",
        "oklab(0.5 0.1 -0.1)",
        "oklab(50% 50% -50%)",
        "oklab(2 0 0)",
        "oklch(0.7 0.1 200)",
        "oklch(70% 50% 200deg)",
        "oklch(0.7 1e38 1)",
        "color(srgb 0.5 0.5 0.5)",
        "color(srgb 50% 50% 50%)",
        "color(srgb 2 -1 0.5)",
        "color(display-p3 1 0 0)",
        "color(display-p3-linear 1 0 0)",
        "color(a98-rgb 1 0 0)",
        "color(a98-rgb -0.5 0 0)",
        "color(prophoto-rgb 1 0 0)",
        "color(prophoto-rgb -1 0.01 0)",
        "color(rec2020 1 0 0)",
        "color(rec2020 -0.5 0.05 0.01)",
        "color(xyz 0.5 0.5 0.5)",
        "color(xyz-d50 0.5 0.5 0.5)",
        "color(xyz-d65 1e38 1e38 1e38)",
        "color(srgb-linear 0.5 0.5 0.5)",
        "color(SRGB 1 0 0)",
        "color( srgb 1 0 0 )",
        "color(srgb,1,0,0)",
        "color(srgb 1,0,0)",
        "color(1 0 0)",
        "color(srgb)",
        "color()",
        "color(lab 1 2 3)",
        "rgb(from red r g b)",
        "rgb(from red r g b / alpha)",
        "rgb(from red r g b/alpha)",
        "rgb(from red r g b /)",
        "rgb(from red r g b / alpha / alpha)",
        "rgb(from red r,g,b)",
        "rgb(FROM red R G B)",
        "rgb(from red r g)",
        "rgb(from  red  r  g  b)",
        "rgb(from rgb(0,0,255) b g r)",
        "rgb(from rgb(from red g r b) r g b)",
        "rgb(from transparent r g b)",
        "rgb(from #0000 r g b / alpha)",
        "rgb(from red 50% g b)",
        "rgb(from red none g b)",
        "rgb(from red calc(r / 2) g b)",
        "rgb(from red calc(r/2) calc(g + 10) calc(b - -5))",
        "rgb(from red calc( (r + g) * 0.5 ) g b)",
        "rgb(from red calc(r g b)",
        "rgb(from red calc() g b)",
        "rgb(from red calc(1e39 / 1e39) g b)",
        "rgb(from red calc(1 / 1e39) g b)",
        "rgb(from red calc(1 / 0) g b)",
        "rgb(from red calc(0 / 0) g b)",
        "rgb(from red CALC(R) g b)",
        "rgb(from red calc(alpha) g b)",
        "rgb(from red calc(.) g b)",
        "rgb(from red calc(1.5.5) g b)",
        "rgb(from red calc(1e) g b)",
        "rgb(from red calc(1e+) g b)",
        "rgb(from red calc(1ee2) g b)",
        "rgb(from red calc(--1) g b)",
        "rgb(from red calc(-+-1) g b)",
        "rgb(from red calc(1--1) g b)",
        "rgb(from red calc(*1) g b)",
        "rgb(from red calc((1) g b)",
        "rgb(from red calc(1)) g b)",
        "rgb(from red calc(1)(2) g b)",
        "rgb(from red calc(inf) g b)",
        "rgb(from red calc(nan) g b)",
        "rgb(from red inf g b)",
        "rgb(from red infinity g b)",
        "rgb(from red 1e39 g b)",
        "hsl(from red h s l)",
        "hsl(from red calc(h + 30) s l)",
        "hsl(from red 30deg s l)",
        "hsl(from red 0.5turn s l)",
        "hsl(from red h 150 l)",
        "hsl(from red h -50% l)",
        "hsl(from red calc(h * 1e38) s l)",
        "hsl(from red h% s l)",
        "hwb(from red h w b)",
        "hwb(from gray h w b)",
        "hsv(from red h s v)",
        "lab(from red l a b)",
        "lab(from red l 50% -50%)",
        "lch(from red l c h)",
        "lch(from red l c calc(h + 180))",
        "oklab(from red l a b)",
        "oklch(from red l c h)",
        "oklch(from red 50% c h)",
        "color(from red srgb r g b)",
        "color(from red display-p3 r g b)",
        "color(from red xyz x y z)",
        "color(from red xyz-d50 x y z)",
        "color(from red rec2020 r g b)",
        "color(from red prophoto-rgb r g b)",
        "color(from red a98-rgb r g b)",
        "color(from red srgb-linear r g b)",
        "color(from red display-p3-linear r g b)",
        "color(from red r g b)",
        "color(from red lab l a b)",
        "color(from red xyz r g b)",
        "lab(from lab(50 1e38 0) l a b)",
        "rgb(from lab(50 1e38 -1e38) r g b)",
        "hsl(from lab(50 1e38 -1e38) h s l)",
        "oklch(from lab(50 1e38 -1e38) l c h)",
        "rgb(from color(srgb 2 -1 0.5) r g b)",
        "hsl(from color(srgb 2 -1 0.5) h s l)",
        "hwb(from color(srgb 2 -1 0.5) h w b)",
        "hsv(from color(srgb 0.5 0.5 0.5) h s v)",
        "rgb(from red r g b) ",
        " rgb(from red r g b)",
        "rgb(from\tred\tr\tg\tb)",
        "rgb(from red r g b\u{a0})",
        "rgb(from red r g b é)",
        "rgb\u{3000}(255 0 0)",
        "rgb\u{3000}(from red r g b)",
        "rgb(255 0 0)\u{3000}",
        "\u{feff}rgb(255 0 0)",
        "rgb(from red r g b)\u{85}",
        "rgb(from (red) r g b)",
        "rgb(from red) r g b)",
        "()",
        "(",
        ")",
        "rgb",
        "rgb(",
        "rgb)",
        "rgb()()",
        "(rgb)",
        "rgb(()",
        "from",
        "calc(1)",
        "none",
        "inherit",
        "currentcolor",
        "#ffffff ",
        " #fff",
        "# fff",
        "#f f f",
    ];
    for s in cases {
        run.check(&mut t, s);
    }
    t
}

fn mutations(run: &mut Run, rng: &mut Rng) -> Tally {
    let mut t = Tally::new("mutated valid strings");
    for _ in 0..150_000 {
        let base = match rng.below(5) {
            0 => simple_color(rng),
            1 => relative(rng, 1),
            2 => absolute(rng),
            _ => {
                let f = *rng.pick(&FUNCS);
                format!("{f}(from red calc(r * 0.5 + 1e1) 20% none / alpha)")
            }
        };
        let s = mutate(rng, &base);
        run.check(&mut t, &s);
    }
    t
}

fn random_ascii(run: &mut Run, rng: &mut Rng) -> Tally {
    let mut t = Tally::new("random short strings");
    const BIASED: &[u8] = b"rgbhslwvacxyzfomnte0123456789.,/%()#-+ e*";
    for _ in 0..100_000 {
        let len = rng.below(14);
        let biased = rng.chance(50);
        let s: String = (0..len)
            .map(|_| {
                if biased {
                    char::from(*rng.pick(BIASED))
                } else {
                    char::from(rng.range(0x09, 0x7e) as u8)
                }
            })
            .collect();
        run.check(&mut t, &s);
    }
    t
}

pub fn run() -> Vec<Tally> {
    let mut rng = Rng(0x00c5_5c01_0b2a_0902);
    let mut run = Run {
        raw: Tally::new("raw f32 channels (bitwise)"),
    };
    let mut out = vec![
        edge_cases(&mut run),
        named(&mut run, &mut rng),
        hex(&mut run, &mut rng),
        absolute_valid(&mut run, &mut rng),
        absolute_funcs(&mut run, &mut rng),
        relative_valid(&mut run, &mut rng),
        relative_colors(&mut run, &mut rng),
        calc_focus(&mut run, &mut rng),
        limits(&mut run),
        mutations(&mut run, &mut rng),
        random_ascii(&mut run, &mut rng),
    ];
    out.push(run.raw);
    out
}
