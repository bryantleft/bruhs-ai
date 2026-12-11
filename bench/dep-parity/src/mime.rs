//! Parity: `bruhs_models::mime` against `mail-builder` 0.4.4
//! (`default-features = false`), built the way
//! `crates/bruhs-core/src/mail/compose/mime.rs` (`prepare`, `address`) builds it.
//!
//! mail-builder picks its own multipart boundary (time and hash based), so the
//! call-site categories read the boundary from its output (the closing
//! `--boundary--` line) and hand the same one to ours. A separate category
//! sets the boundary explicitly through `MimePart` to cover other lengths.

use crate::common::{Rng, Tally};
use bruhs_models::mime::{Attachment, Mailbox, Message};
use mail_builder::{
    headers::{address::Address, content_type::ContentType},
    mime::{BodyPart, MimePart},
    MessageBuilder,
};
use std::io::{self, Write};

type Person = (Option<String>, String);

#[derive(Clone, Debug)]
struct Owned {
    from: Person,
    id: String,
    date: i64,
    subject: String,
    body: String,
    to: Vec<Person>,
    cc: Vec<Person>,
    bcc: Vec<Person>,
    reply: Option<(String, Vec<String>)>,
    attachments: Vec<(String, String, Vec<u8>)>,
}

fn base() -> Owned {
    Owned {
        from: (Some("Sender Name".into()), "sender@example.com".into()),
        id: "bruhs.0123456789abcdef@bruhs.ai".into(),
        date: 1_700_000_000,
        subject: "Hello".into(),
        body: "Hi there\n".into(),
        to: vec![(None, "to@example.com".into())],
        cc: Vec::new(),
        bcc: Vec::new(),
        reply: None,
        attachments: Vec::new(),
    }
}

/// Same as `address` in the call site.
fn address(person: &Person) -> Address<'_> {
    match &person.0 {
        None => Address::from(person.1.as_str()),
        Some(name) => Address::from((name.as_str(), person.1.as_str())),
    }
}

/// Headers in call-site order; the body is added by the caller.
fn their_headers(m: &Owned) -> MessageBuilder<'_> {
    let mut message = MessageBuilder::new()
        .from(address(&m.from))
        .message_id(m.id.clone())
        .date(m.date)
        .subject(m.subject.as_str());
    message = message.text_body(m.body.as_str());
    message
}

fn their_recipients<'a>(mut message: MessageBuilder<'a>, m: &'a Owned) -> MessageBuilder<'a> {
    if !m.to.is_empty() {
        message = message.to(m.to.iter().map(address).collect::<Vec<_>>());
    }
    if !m.cc.is_empty() {
        message = message.cc(m.cc.iter().map(address).collect::<Vec<_>>());
    }
    if !m.bcc.is_empty() {
        message = message.bcc(m.bcc.iter().map(address).collect::<Vec<_>>());
    }
    if let Some((anchor, references)) = &m.reply {
        message = message
            .in_reply_to(anchor.clone())
            .references(references.clone());
    }
    message
}

/// Exactly the call-site builder sequence.
fn theirs(m: &Owned) -> Vec<u8> {
    let mut message = their_recipients(their_headers(m), m);
    for (content_type, name, bytes) in &m.attachments {
        message = message.attachment(content_type.as_str(), name.as_str(), bytes.as_slice());
    }
    let mut out = Vec::new();
    message.write_to(&mut out).expect("vec write");
    out
}

/// The same multipart structure mail-builder's `write_body` makes for text
/// plus attachments, with a boundary we choose. Needs at least one attachment.
fn their_builder_with_boundary<'a>(m: &'a Owned, boundary: &'a str) -> MessageBuilder<'a> {
    let mut message = their_recipients(their_headers(m), m);
    message.text_body = None;
    let mut parts = vec![MimePart::new(
        "text/plain",
        BodyPart::Text(m.body.as_str().into()),
    )];
    for (content_type, name, bytes) in &m.attachments {
        parts.push(
            MimePart::new(
                content_type.as_str(),
                BodyPart::Binary(bytes.as_slice().into()),
            )
            .attachment(name.as_str()),
        );
    }
    message.body(MimePart::new(
        ContentType::new("multipart/mixed").attribute("boundary", boundary),
        parts,
    ))
}

fn theirs_with_boundary(m: &Owned, boundary: &str) -> Vec<u8> {
    let mut out = Vec::new();
    their_builder_with_boundary(m, boundary)
        .write_to(&mut out)
        .expect("vec write");
    out
}

fn our_message(m: &Owned) -> Message<'_> {
    fn mailbox(p: &Person) -> Mailbox<'_> {
        Mailbox {
            name: p.0.as_deref(),
            address: p.1.as_str(),
        }
    }
    Message {
        from: mailbox(&m.from),
        message_id: &m.id,
        date: m.date,
        subject: &m.subject,
        text_body: &m.body,
        to: m.to.iter().map(mailbox).collect(),
        cc: m.cc.iter().map(mailbox).collect(),
        bcc: m.bcc.iter().map(mailbox).collect(),
        reply: m
            .reply
            .as_ref()
            .map(|(anchor, references)| (anchor.as_str(), references.as_slice())),
        attachments: m
            .attachments
            .iter()
            .map(|(content_type, file_name, bytes)| Attachment {
                content_type,
                file_name,
                bytes,
            })
            .collect(),
    }
}

fn ours(m: &Owned, boundary: &str) -> Vec<u8> {
    let mut out = Vec::new();
    our_message(m)
        .write_to(&mut out, boundary)
        .expect("vec write");
    out
}

/// The boundary from the closing `\r\n--boundary--\r\n` line.
fn boundary_of(out: &[u8]) -> String {
    let Some(body) = out.strip_suffix(b"--\r\n") else {
        return String::new();
    };
    let Some(start) = body.windows(4).rposition(|w| w == b"\r\n--") else {
        return String::new();
    };
    String::from_utf8_lossy(&body[start + 4..]).into_owned()
}

fn show(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).escape_debug().to_string()
}

fn describe(input: &Owned, theirs: &[u8], ours: &[u8]) -> String {
    let at = theirs
        .iter()
        .zip(ours)
        .position(|(a, b)| a != b)
        .unwrap_or(theirs.len().min(ours.len()));
    let from = at.saturating_sub(60);
    let window = |v: &[u8]| show(&v[from.min(v.len())..(at + 60).min(v.len())]);
    let mut input = format!("{input:?}");
    if input.len() > 600 {
        input = input.chars().take(600).collect();
        input.push('…');
    }
    format!(
        "first difference at byte {at} (lengths {} vs {}): original «{}», ours «{}»; input {input}",
        theirs.len(),
        ours.len(),
        window(theirs),
        window(ours)
    )
}

fn compare(tally: &mut Tally, m: &Owned) {
    let original = theirs(m);
    let boundary = boundary_of(&original);
    let mine = ours(m, &boundary);
    tally.check(original == mine, || describe(m, &original, &mine));
}

// ---------------------------------------------------------------- generators

const WORDS: &[&str] = &[
    "hello", "world", "Re:", "Fwd:", "meeting", "a", "the", "Q3", "report", "lunch", "tomorrow",
    "OK", "x", "re", "update", "invoice", "#42", "[bruhs]", "(draft)", "FYI", "Mr.", "O'Brien",
];
const SPECIAL: &[&str] = &[
    "\"",
    "\\",
    ",",
    "=",
    "?",
    "_",
    "\t",
    " ",
    "  ",
    ":",
    ";",
    "<",
    ">",
    "@",
    "(",
    ")",
    "=?",
    "?=",
    "=?utf-8?Q?x?=",
    "=3D",
    "--",
    ".",
    "'",
    "!",
];
const NON_ASCII: &[&str] = &[
    "é",
    "ñ",
    "ü",
    "ß",
    "안녕하세요",
    "日本語",
    "Привет",
    "שלום",
    "Γειά",
    "ハロー",
    "中文",
    "ÿ",
    "\u{7f}",
    "\u{80}",
    "\u{a0}",
    "€",
    "‐",
    "\u{200b}",
    "Ω",
];
const EMOJI: &[&str] = &["😀", "👍🏽", "🎉", "👨‍👩‍👧", "🇺🇸", "🦀"];
const CONTROL: &[&str] = &["\r", "\n", "\r\n", "\0", "\x1b", "\x0c", "\x0b", "\x01"];

/// Weights (percent-ish) for each fragment pool.
#[derive(Clone, Copy)]
struct Mix {
    words: u64,
    special: u64,
    non_ascii: u64,
    emoji: u64,
    control: u64,
    space: u64,
}

const ASCII: Mix = Mix {
    words: 80,
    special: 0,
    non_ascii: 0,
    emoji: 0,
    control: 0,
    space: 20,
};

fn fragment(rng: &mut Rng, mix: Mix) -> &'static str {
    let total = mix.words + mix.special + mix.non_ascii + mix.emoji + mix.control + mix.space;
    let mut roll = rng.next() % total.max(1);
    for (weight, pool) in [
        (mix.words, WORDS),
        (mix.special, SPECIAL),
        (mix.non_ascii, NON_ASCII),
        (mix.emoji, EMOJI),
        (mix.control, CONTROL),
        (mix.space, &[" "][..]),
    ] {
        if roll < weight {
            return rng.pick(pool);
        }
        roll -= weight;
    }
    "x"
}

fn text(rng: &mut Rng, target: usize, mix: Mix) -> String {
    let mut out = String::new();
    while out.len() < target {
        out.push_str(fragment(rng, mix));
    }
    out
}

fn random_mix(rng: &mut Rng) -> Mix {
    Mix {
        words: rng.range(0, 100) as u64,
        special: rng.range(0, 40) as u64,
        non_ascii: if rng.chance(50) {
            rng.range(0, 60) as u64
        } else {
            0
        },
        emoji: if rng.chance(20) {
            rng.range(0, 30) as u64
        } else {
            0
        },
        control: if rng.chance(10) {
            rng.range(0, 10) as u64
        } else {
            0
        },
        space: rng.range(0, 40) as u64,
    }
}

fn text_in(rng: &mut Rng, lo: i64, hi: i64, mix: Mix) -> String {
    let target = rng.range(lo, hi) as usize;
    text(rng, target, mix)
}

fn token_in(rng: &mut Rng, lo: i64, hi: i64, alphabet: &[u8]) -> String {
    let len = rng.range(lo, hi) as usize;
    token(rng, len, alphabet)
}

fn token(rng: &mut Rng, len: usize, alphabet: &[u8]) -> String {
    (0..len.max(1))
        .map(|_| char::from(*rng.pick(alphabet)))
        .collect()
}

const LOCAL: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789._+-";
const DOMAIN: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789-.";
const HEX: &[u8] = b"0123456789abcdef";

fn email(rng: &mut Rng) -> String {
    let total = rng.range(3, 100) as usize;
    let local = rng.range(1, (total as i64 - 2).max(1)) as usize;
    let domain = total.saturating_sub(local + 1).max(1);
    format!(
        "{}@{}",
        token(rng, local, LOCAL),
        token(rng, domain, DOMAIN)
    )
}

fn name(rng: &mut Rng) -> Option<String> {
    match rng.below(12) {
        0..=2 => None,
        3 => Some(String::new()),
        4 => Some(text_in(rng, 1, 20, ASCII)),
        5 => Some(format!("{}, {}", rng.pick(WORDS), rng.pick(WORDS))),
        6 => Some(text_in(
            rng,
            1,
            30,
            Mix {
                words: 50,
                special: 50,
                ..ASCII
            },
        )),
        7 => Some(text_in(rng, 60, 200, ASCII)),
        8 => Some(text_in(
            rng,
            1,
            40,
            Mix {
                non_ascii: 60,
                ..ASCII
            },
        )),
        9 => Some(text_in(
            rng,
            1,
            40,
            Mix {
                emoji: 40,
                non_ascii: 20,
                ..ASCII
            },
        )),
        10 => {
            let mut n = text_in(rng, 1, 30, ASCII);
            n.push_str(rng.pick(&[" ", "\t", "  "]));
            Some(n)
        }
        _ => {
            let mix = random_mix(rng);
            Some(text_in(rng, 0, 120, mix))
        }
    }
}

fn people(rng: &mut Rng, max: usize) -> Vec<Person> {
    let count = rng.below(max + 1);
    (0..count).map(|_| (name(rng), email(rng))).collect()
}

fn subject(rng: &mut Rng) -> String {
    match rng.below(12) {
        0 => String::new(),
        1 => text_in(rng, 1, 40, ASCII),
        2 => text_in(rng, 200, 320, ASCII),
        3 => token_in(rng, 70, 300, LOCAL),
        4 => text_in(
            rng,
            1,
            120,
            Mix {
                special: 40,
                ..ASCII
            },
        ),
        5 => {
            // Mostly ASCII with a little non-ASCII: the Q path.
            let mut s = text_in(rng, 20, 300, ASCII);
            s.push_str(rng.pick(NON_ASCII));
            s.push_str(&text_in(rng, 0, 60, ASCII));
            s
        }
        6 => text_in(
            rng,
            1,
            300,
            Mix {
                words: 5,
                non_ascii: 90,
                ..ASCII
            },
        ),
        7 => text_in(rng, 1, 200, Mix { emoji: 60, ..ASCII }),
        8 => {
            let mut s = text_in(rng, 1, 90, ASCII);
            s.push_str(rng.pick(&[" ", "\t", " \t"]));
            s
        }
        9 => rng.pick(NON_ASCII).repeat(rng.range(1, 150) as usize),
        _ => {
            let mix = random_mix(rng);
            text_in(rng, 0, 320, mix)
        }
    }
}

fn line(rng: &mut Rng) -> String {
    let len = match rng.below(6) {
        0 => rng.range(0, 10),
        1 => rng.range(74, 80),
        2 => rng.range(100, 200),
        _ => rng.range(0, 70),
    } as usize;
    let mix = if rng.chance(60) {
        ASCII
    } else {
        random_mix(rng)
    };
    let mut l = if rng.chance(15) {
        token(rng, len, LOCAL)
    } else {
        let mut s = text(rng, len, mix);
        if rng.chance(50) {
            // Trim to the exact target length on a char boundary.
            while s.len() > len {
                s.pop();
            }
        }
        s
    };
    if rng.chance(15) {
        l.push_str(rng.pick(&[" ", "\t", "  ", " \t", "= ", "="]));
    }
    l
}

fn body(rng: &mut Rng) -> String {
    match rng.below(10) {
        0 => String::new(),
        1 => {
            // Binary-ish control characters.
            (0..rng.below(200))
                .map(|_| char::from(rng.range(0, 127) as u8))
                .collect()
        }
        _ => {
            let mut out = String::new();
            let breaks = ["\n", "\r\n", "\r", "\n\n", "\r\n\n", "\r\r\n", "\n\r"];
            for _ in 0..rng.below(30) {
                out.push_str(&line(rng));
                let ending = if rng.chance(70) {
                    if rng.chance(60) {
                        "\n"
                    } else {
                        rng.pick(&breaks)
                    }
                } else {
                    *rng.pick(&breaks)
                };
                out.push_str(ending);
            }
            if rng.chance(30) {
                out.push_str(&line(rng));
            }
            out
        }
    }
}

fn message_id(rng: &mut Rng) -> String {
    match rng.below(5) {
        0 => format!(
            "CA{}@mail.gmail.com",
            token_in(
                rng,
                20,
                60,
                b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+_=-"
            )
        ),
        1 => format!(
            "{}-{}-{}@{}",
            token(rng, 8, HEX),
            token(rng, 4, HEX),
            token(rng, 12, HEX),
            token_in(rng, 3, 40, DOMAIN)
        ),
        2 => format!("bruhs.{}@bruhs.ai", token(rng, 64, HEX)),
        3 => format!(
            "{}@{}",
            token_in(rng, 1, 6, LOCAL),
            token_in(rng, 1, 6, DOMAIN)
        ),
        _ => format!(
            "{}@{}",
            token_in(rng, 1, 90, LOCAL),
            token_in(rng, 1, 40, DOMAIN)
        ),
    }
}

fn date(rng: &mut Rng) -> i64 {
    match rng.below(10) {
        0 => *rng.pick(&[
            0,
            1,
            59,
            86_399,
            86_400,
            951_782_400,
            253_402_300_799,
            253_402_300_800 - 86_400,
        ]),
        1 => rng.range(0, 4_102_444_800),
        _ => rng.range(0, 253_402_300_799),
    }
}

fn file_name(rng: &mut Rng) -> String {
    match rng.below(7) {
        0 => format!(
            "{}.{}",
            token_in(rng, 1, 12, LOCAL),
            rng.pick(&["pdf", "txt", "png"])
        ),
        1 => format!("{} {}.docx", rng.pick(WORDS), rng.pick(WORDS)),
        2 => format!("say \"{}\".txt", rng.pick(WORDS)),
        3 => format!(
            "{}.txt",
            text_in(
                rng,
                1,
                30,
                Mix {
                    non_ascii: 60,
                    ..ASCII
                }
            )
        ),
        4 => format!("{}.bin", token_in(rng, 20, 120, LOCAL)),
        5 => String::new(),
        _ => {
            let mix = random_mix(rng);
            text_in(rng, 0, 80, mix)
        }
    }
}

fn attachment(rng: &mut Rng) -> (String, String, Vec<u8>) {
    let content_type = match rng.below(10) {
        0 | 1 => "text/plain",
        2 => *rng.pick(&[
            "text/html",
            "text/csv",
            "image/png",
            "application/pdf",
            "text",
        ]),
        _ => "application/octet-stream",
    };
    let len = rng.below(401);
    let bytes = if content_type.starts_with("text/") && rng.chance(70) {
        let mut b = body(rng).into_bytes();
        b.truncate(len.max(b.len().min(400)));
        b
    } else if rng.chance(10) {
        text(rng, len, ASCII).into_bytes()
    } else {
        rng.bytes(len)
    };
    (content_type.to_string(), file_name(rng), bytes)
}

fn random_message(rng: &mut Rng) -> Owned {
    let reply = if rng.chance(40) {
        let count = match rng.below(4) {
            0 => 0,
            1 => rng.below(5),
            2 => rng.below(30),
            _ => rng.below(101),
        };
        let references: Vec<String> = (0..count).map(|_| message_id(rng)).collect();
        Some((message_id(rng), references))
    } else {
        None
    };
    let attachments = if rng.chance(50) {
        Vec::new()
    } else {
        (0..rng.range(1, 5)).map(|_| attachment(rng)).collect()
    };
    Owned {
        from: (name(rng), email(rng)),
        id: message_id(rng),
        date: date(rng),
        subject: subject(rng),
        body: body(rng),
        to: people(rng, 6),
        cc: people(rng, 6),
        bcc: people(rng, 6),
        reply,
        attachments,
    }
}

// --------------------------------------------------------------- categories

fn hand_picked() -> Tally {
    let mut tally = Tally::new("mime: hand-picked edge cases (call-site shape)");
    let mut cases: Vec<Owned> = Vec::new();
    let with = |f: &dyn Fn(&mut Owned)| {
        let mut m = base();
        f(&mut m);
        m
    };
    // Bodies around every encoding threshold.
    for b in [
        "",
        "\n",
        "\r",
        "\r\n",
        "\r\n\n",
        "\n\r",
        "a \n",
        "a\t\r\n",
        "a ",
        "a\t",
        "=",
        "a=b\n",
        "é",
        "\u{7f}",
        "\0",
        "x\r\n\n",
        "\r=\n",
        "trailing  \n  \n",
    ] {
        cases.push(with(&|m| m.body = b.to_string()));
    }
    for n in [74usize, 75, 76, 77, 78, 79, 152, 153, 154] {
        for end in ["", "\n", "\r\n", " \n", "=\n", "é\n", "\r"] {
            cases.push(with(&|m| m.body = format!("{}{end}", "x".repeat(n))));
            cases.push(with(&|m| m.body = format!("{}{end}y", "a b".repeat(n / 3))));
        }
    }
    // Subjects.
    for s in [
        String::new(),
        " ".into(),
        "\t".into(),
        "a ".into(),
        "=?utf-8?Q?x?=".into(),
        "a\nb".into(),
        "a\r\nb".into(),
        "x".repeat(66),
        "x".repeat(67),
        "x".repeat(68),
        "x".repeat(77),
        "x".repeat(78),
        "x".repeat(300),
        format!("{} {}", "x".repeat(70), "y".repeat(20)),
        format!("{} é", "x".repeat(70)),
        "é".repeat(100),
        "🎉".repeat(40),
        format!("{}é", "_".repeat(80)),
        format!("é{}", "?".repeat(80)),
        "word ".repeat(60),
    ] {
        cases.push(with(&|m| m.subject = s.clone()));
    }
    // Names and addresses around folding thresholds.
    for n in [
        None,
        Some(String::new()),
        Some("a\"b\\c".into()),
        Some("Doe, John".into()),
        Some("x".repeat(77)),
        Some("x".repeat(78)),
        Some("x".repeat(40)),
        Some("line\r\nbreak".into()),
        Some("Antoine de Saint-Exupéry".into()),
        Some("👨‍👩‍👧".into()),
        Some("trailing ".into()),
    ] {
        for addr_len in [3usize, 30, 50, 60, 100] {
            let address = format!("{}@x.io", "a".repeat(addr_len.saturating_sub(5).max(1)));
            cases.push(with(&|m| m.from = (n.clone(), address.clone())));
            cases.push(with(&|m| {
                m.to = vec![(n.clone(), address.clone()); 6];
                m.cc = vec![(None, address.clone())];
                m.bcc = vec![(n.clone(), "b@x".into()), (None, address.clone())];
            }));
        }
    }
    cases.push(with(&|m| {
        m.to.clear();
    }));
    // References.
    for (count, len) in [
        (0usize, 10usize),
        (1, 10),
        (2, 60),
        (100, 120),
        (100, 5),
        (50, 62),
    ] {
        cases.push(with(&|m| {
            let ids: Vec<String> = (0..count)
                .map(|i| format!("{}{i}@example.com", "r".repeat(len)))
                .collect();
            m.reply = Some(("anchor@example.com".into(), ids));
        }));
    }
    // Attachments.
    for (ct, name, bytes) in [
        ("application/octet-stream", "f.bin", Vec::new()),
        ("application/octet-stream", "f.bin", vec![7u8; 57]),
        ("application/octet-stream", "f.bin", vec![7u8; 58]),
        ("application/octet-stream", "f.bin", vec![7u8; 114]),
        ("text/plain", "a.txt", b"a\nb".to_vec()),
        ("text/plain", "a.txt", Vec::new()),
        ("text/plain", "a.txt", vec![b'x'; 100]),
        ("text/plain", "a.txt", b"x\r\ny \r\n".to_vec()),
        ("text/plain", "a.txt", "é".as_bytes().to_vec()),
        ("text/plain", "a.txt", vec![0xFF, 0xFE, 0]),
        ("image/png", "x".repeat(31).leak(), vec![1, 2, 3]),
        ("image/png", "x".repeat(32).leak(), vec![1, 2, 3]),
        ("image/png", "x".repeat(33).leak(), vec![1, 2, 3]),
        ("image/png", "my \"quoted\" file.png", vec![1]),
        ("image/png", "résumé.pdf", vec![1]),
        ("image/png", "", vec![1]),
    ] {
        cases.push(with(&|m| {
            m.attachments = vec![(ct.to_string(), name.to_string(), bytes.clone())]
        }));
    }
    // Dates.
    for d in [0i64, 1, 86_399, 86_400, 951_782_400, 253_402_300_799] {
        cases.push(with(&|m| m.date = d));
    }
    for m in &cases {
        compare(&mut tally, m);
    }
    tally
}

fn random_messages() -> Tally {
    let mut tally = Tally::new("mime: random messages (call-site shape)");
    let mut rng = Rng(0x6d69_6d65_0001);
    for _ in 0..40_000 {
        let m = random_message(&mut rng);
        compare(&mut tally, &m);
    }
    tally
}

fn explicit_boundaries() -> Tally {
    let mut tally = Tally::new("mime: explicit boundaries of other lengths");
    let mut rng = Rng(0x6d69_6d65_0002);
    let alphabets: [&[u8]; 3] = [
        b"0123456789abcdef_",
        b"=_.-ABCxyz0189",
        b" !#$%&'()*+,-./:;<=>?@[]^_`{|}~\"\\az",
    ];
    for _ in 0..8_000 {
        let mut m = random_message(&mut rng);
        if m.attachments.is_empty() {
            m.attachments.push(attachment(&mut rng));
        }
        let boundary = if rng.chance(5) {
            text_in(
                &mut rng,
                1,
                30,
                Mix {
                    non_ascii: 50,
                    ..ASCII
                },
            )
        } else {
            let alphabet = *rng.pick(&alphabets);
            token_in(&mut rng, 1, 90, alphabet)
        };
        let original = theirs_with_boundary(&m, &boundary);
        let mine = ours(&m, &boundary);
        tally.check(original == mine, || {
            format!("boundary {boundary:?}: {}", describe(&m, &original, &mine))
        });
    }
    tally
}

fn dates_outside_range() -> Tally {
    let mut tally = Tally::new("mime: dates outside the call-site range (exact for |t| < 2^52; full i64 range apart from the weekday)");
    let mut rng = Rng(0x6d69_6d65_0003);
    let mut m = base();
    let mut inputs: Vec<i64> = vec![
        -1,
        -59,
        -60,
        -86_399,
        -86_400,
        -86_401,
        -62_167_219_200,
        -62_167_219_201,
        253_402_300_800,
    ];
    for _ in 0..20_000 {
        inputs.push(rng.range(-(1 << 52), 1 << 52));
    }
    for _ in 0..5_000 {
        inputs.push(rng.range(-1_000_000_000_000, 0));
    }
    for d in inputs {
        m.date = d;
        compare(&mut tally, &m);
    }
    // Beyond 2^52 seconds mail-builder's weekday (floor of t as f64 / 86400.0)
    // can round across a day boundary; ours divides exactly. Nothing near the
    // call site's range (0..=253_402_300_799) reaches it, so the probe below
    // is recorded, not counted.
    let mut probes = vec![
        i64::MIN,
        i64::MIN + 1,
        -(1 << 60),
        1 << 60,
        i64::MAX - 1,
        i64::MAX,
    ];
    for _ in 0..20_000 {
        probes.push(rng.next() as i64);
    }
    let total = probes.len();
    let mut drift = 0;
    for d in probes {
        m.date = d;
        let (original, mine) = (theirs(&m), ours(&m, ""));
        if original != mine {
            drift += 1;
        }
        // Anything beyond the three weekday letters after "Date: " counts.
        let weekday = original
            .windows(6)
            .position(|w| w == b"Date: ")
            .map_or(0..0, |at| at + 6..at + 9);
        let elsewhere = original.len() != mine.len()
            || original
                .iter()
                .zip(&mine)
                .enumerate()
                .any(|(i, (a, b))| a != b && !weekday.contains(&i));
        tally.check(!elsewhere, || describe(&m, &original, &mine));
    }
    tally.notes.push(format!(
        "not counted: {drift} of {total} timestamps across the full i64 range (|t| mostly far above 2^52) \
         differ, only in the weekday, where mail-builder's float floor rounds; \
         unreachable, as the call site passes only 0..=253_402_300_799"
    ));
    tally
}

/// Fails once more than `limit` bytes have been written, like the call site's
/// `BoundedMime`.
struct Bounded {
    written: usize,
    limit: usize,
}

impl Write for Bounded {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.written + bytes.len() > self.limit {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "limit"));
        }
        self.written += bytes.len();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn bounded_writer() -> Tally {
    let mut tally = Tally::new("mime: size-bounded writer succeeds/fails alike");
    let mut rng = Rng(0x6d69_6d65_0004);
    let boundary = "0123456789abcdef_fedcba9876543210_0123456789abcdef";
    for _ in 0..5_000 {
        let m = random_message(&mut rng);
        let builder = || {
            if m.attachments.is_empty() {
                their_recipients(their_headers(&m), &m)
            } else {
                their_builder_with_boundary(&m, boundary)
            }
        };
        let mut full = Vec::new();
        builder().write_to(&mut full).expect("vec write");
        let size = full.len();
        let limit = match rng.below(4) {
            0 => size,
            1 => size - 1,
            2 => rng.below(size + 1),
            _ => size + rng.below(10),
        };
        let theirs_ok = builder().write_to(Bounded { written: 0, limit }).is_ok();
        let ours_ok = our_message(&m)
            .write_to(Bounded { written: 0, limit }, boundary)
            .is_ok();
        tally.check(theirs_ok == ours_ok && ours_ok == (size <= limit), || {
            format!("limit {limit}, size {size}: original ok {theirs_ok}, ours ok {ours_ok}")
        });
    }
    tally
}

pub fn run() -> Vec<Tally> {
    vec![
        hand_picked(),
        random_messages(),
        explicit_boundaries(),
        dates_outside_range(),
        bounded_writer(),
    ]
}
