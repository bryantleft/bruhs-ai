use super::*;

fn ok(text: &str) -> Table {
    parse(text).unwrap_or_else(|e| panic!("{text:?} should parse: {e}"))
}

fn rejects(text: &str) {
    assert!(parse(text).is_err(), "{text:?} should not parse");
}

fn table(pairs: &[(&str, Value)]) -> Value {
    Value::Table(
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect(),
    )
}

fn s(text: &str) -> Value {
    Value::String(text.to_owned())
}

#[test]
fn reads_the_spec_example() {
    let doc = ok(r#"
# This is a TOML document
title = "TOML Example"

[owner]
name = "Tom Preston-Werner"
dob = 1979-05-27T07:32:00-08:00

[database]
enabled = true
ports = [ 8000, 8001, 8002 ]
data = [ ["delta", "phi"], [2.5] ]
temp_targets = { cpu = 79.5, case = 72.0 }

[servers]

[servers.alpha]
ip = "10.0.0.1"
role = "frontend"

[[products]]
name = "Hammer"

[[products]]
"#);
    assert_eq!(doc["title"], s("TOML Example"));
    let Value::Table(owner) = &doc["owner"] else {
        panic!("owner is a table")
    };
    assert_eq!(
        owner["dob"],
        Value::Datetime(Datetime {
            date: Some(Date {
                year: 1979,
                month: 5,
                day: 27
            }),
            time: Some(Time {
                hour: 7,
                minute: 32,
                second: 0,
                nanosecond: 0
            }),
            offset: Some(Offset::Custom { minutes: -480 }),
        })
    );
    assert_eq!(
        doc["database"],
        table(&[
            ("enabled", Value::Boolean(true)),
            (
                "ports",
                Value::Array(vec![
                    Value::Integer(8000),
                    Value::Integer(8001),
                    Value::Integer(8002)
                ])
            ),
            (
                "data",
                Value::Array(vec![
                    Value::Array(vec![s("delta"), s("phi")]),
                    Value::Array(vec![Value::Float(2.5)]),
                ])
            ),
            (
                "temp_targets",
                table(&[("cpu", Value::Float(79.5)), ("case", Value::Float(72.0))])
            ),
        ])
    );
    assert_eq!(
        doc["servers"],
        table(&[(
            "alpha",
            table(&[("ip", s("10.0.0.1")), ("role", s("frontend"))])
        )])
    );
    assert_eq!(
        doc["products"],
        Value::Array(vec![table(&[("name", s("Hammer"))]), table(&[])])
    );
}

#[test]
fn reads_strings() {
    let doc = ok(concat!(
        "a = \"tab\\t \\u00E9 \\U0001F600 \\\"q\\\"\"\n",
        "b = 'C:\\path'\n",
        "c = \"\"\"\nline one\r\nline two \\\n    joined\"\"\"\n",
        "d = '''\nraw \\n ''two'' quotes'''''\n",
        "e = \"\"\"\"\"quoted\"\"\"\"\"\n",
    ));
    assert_eq!(doc["a"], s("tab\t \u{e9} \u{1F600} \"q\""));
    assert_eq!(doc["b"], s("C:\\path"));
    assert_eq!(doc["c"], s("line one\nline two joined"));
    assert_eq!(doc["d"], s("raw \\n ''two'' quotes''"));
    assert_eq!(doc["e"], s("\"\"quoted\"\""));
}

#[test]
fn reads_numbers_and_times() {
    let doc = ok(concat!(
        "a = +1_000\nb = -0\nc = 0xDEAD_beef\nd = 0o755\ne = 0b1101\n",
        "f = 6.626e-34\ng = -inf\nh = nan\ni = 1e06\nj = -1e400\n",
        "k = 1979-05-27\nl = 07:32:00.999999999123\nm = 1979-05-27 00:32:00Z\n",
        "n = -9223372036854775808\n",
    ));
    assert_eq!(doc["a"], Value::Integer(1000));
    assert_eq!(doc["b"], Value::Integer(0));
    assert_eq!(doc["c"], Value::Integer(0xDEAD_BEEF));
    assert_eq!(doc["d"], Value::Integer(0o755));
    assert_eq!(doc["e"], Value::Integer(13));
    assert_eq!(doc["f"], Value::Float(6.626e-34));
    assert_eq!(doc["g"], Value::Float(f64::NEG_INFINITY));
    assert!(matches!(doc["h"], Value::Float(f) if f.is_nan() && f.is_sign_positive()));
    assert_eq!(doc["i"], Value::Float(1e6));
    assert_eq!(doc["j"], Value::Float(f64::NEG_INFINITY));
    assert_eq!(
        doc["l"],
        Value::Datetime(Datetime {
            date: None,
            time: Some(Time {
                hour: 7,
                minute: 32,
                second: 0,
                nanosecond: 999_999_999
            }),
            offset: None,
        })
    );
    assert_eq!(doc["n"], Value::Integer(i64::MIN));
}

#[test]
fn builds_tables_from_headers_and_dotted_keys() {
    let doc = ok("a.b.c = 1\na.d = 2\n[x.y]\nz = 3\n[x]\nw = 4\n[[t]]\n[t.u]\nv = 5\n");
    assert_eq!(
        doc["a"],
        table(&[
            ("b", table(&[("c", Value::Integer(1))])),
            ("d", Value::Integer(2))
        ])
    );
    assert_eq!(
        doc["x"],
        table(&[
            ("y", table(&[("z", Value::Integer(3))])),
            ("w", Value::Integer(4))
        ])
    );
    assert_eq!(
        doc["t"],
        Value::Array(vec![table(&[("u", table(&[("v", Value::Integer(5))]))])])
    );
}

#[test]
fn rejects_redefinitions() {
    rejects("a = 1\na = 2");
    rejects("[a]\n[a]");
    rejects("[a]\nb = 1\n[a.b]");
    rejects("a.b = 1\n[a]");
    rejects("a.b = 1\n[a.b]");
    rejects("[a.b.c]\n[a]\nb.c = 1");
    rejects("[a]\n[[a]]");
    rejects("a = [1]\n[[a]]");
    rejects("a = {b = 1}\na.c = 2");
    rejects("a = {b = 1, b = 2}");
    rejects("a = {b = {}, b.c = 1}");
}

#[test]
fn rejects_malformed_values() {
    for text in [
        "a = 01",
        "a = 1__0",
        "a = _1",
        "a = 1.",
        "a = .1",
        "a = 1e",
        "a = 0x",
        "a = +0x1",
        "a = 9223372036854775808",
        "a = 1e400",
        "a = 1979-02-29",
        "a = 1979-13-01",
        "a = 24:00:00Z",
        "a = \"\\x41\"",
        "a = \"\\uD800\"",
        "a = \"a\nb\"",
        "a = 'a\u{7f}'",
        "a = [1,,2]",
        "a = [,]",
        "a = {b = 1,}",
        "a = {\nb = 1}",
        "a = tru",
        "a = 1 b = 2",
        "a = \"\"\"x\"\"\"\"\"\"",
        "[a] b = 1",
        "a = 1\r",
        "# bad \u{7f}\n",
    ] {
        rejects(text);
    }
}

#[test]
fn limits_nesting() {
    let deep = |n: usize| format!("a = {}{}", "[".repeat(n), "]".repeat(n));
    assert!(parse(&deep(79)).is_ok());
    rejects(&deep(80));
    let long_key = |n: usize| format!("{} = 1", vec!["k"; n].join("."));
    assert!(parse(&long_key(79)).is_ok());
    rejects(&long_key(80));
}

#[test]
fn reports_where_it_failed() {
    let error = parse("a = 1\nb = \"é\" x").unwrap_err();
    assert_eq!((error.line(), error.column()), (2, 9));
    assert!(error
        .to_string()
        .starts_with("TOML parse error at line 2, column 9"));
}

#[test]
fn accepts_a_byte_order_mark_and_crlf() {
    assert_eq!(ok("\u{feff}a = 1\r\n# c\r\n")["a"], Value::Integer(1));
}
