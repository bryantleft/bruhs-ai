//! Parity: `bruhs_models::ordered_map::OrderedMap` against `indexmap`
//! 2.14.2's `IndexMap` for the operations the app uses (insert, get,
//! shift_remove, swap_indices, retain, clear, keys/iter order, equality,
//! Debug) and serde_json round trips, including repeated keys.

use crate::common::{Rng, Tally};
use bruhs_models::ordered_map::OrderedMap;
use indexmap::IndexMap;

type Theirs = IndexMap<String, u32>;
type Ours = OrderedMap<String, u32>;

fn entries_theirs(map: &Theirs) -> Vec<(String, u32)> {
    map.iter().map(|(k, v)| (k.clone(), *v)).collect()
}

fn entries_ours(map: &Ours) -> Vec<(String, u32)> {
    map.iter().map(|(k, v)| (k.clone(), *v)).collect()
}

fn key(rng: &mut Rng) -> String {
    const KEYS: &[&str] = &["A", "B", "PATH", "HOME", "TOKEN", "x", "é", "", "a b", "Z9"];
    if rng.chance(85) {
        rng.pick(KEYS).to_string()
    } else {
        format!("K{}", rng.below(40))
    }
}

fn operations(rng: &mut Rng, t: &mut Tally) {
    let mut theirs = Theirs::new();
    let mut ours = Ours::new();
    for step in 0..60 {
        let k = key(rng);
        let v = rng.next() as u32 % 1000;
        let label = format!("step {step} on {:?}", entries_theirs(&theirs));
        match rng.below(8) {
            0..=2 => t.eq(&label, theirs.insert(k.clone(), v), ours.insert(k, v)),
            3 => t.eq(
                &label,
                theirs.shift_remove(&k),
                ours.shift_remove(k.as_str()),
            ),
            4 if !theirs.is_empty() => {
                let a = rng.below(theirs.len());
                let b = rng.below(theirs.len());
                theirs.swap_indices(a, b);
                ours.swap_indices(a, b);
            }
            5 => {
                let limit = rng.next() as u32 % 1000;
                theirs.retain(|_, v| *v < limit);
                ours.retain(|_, v| *v < limit);
            }
            6 => t.eq(
                &label,
                theirs.get(&k).copied(),
                ours.get(k.as_str()).copied(),
            ),
            _ if rng.chance(10) => {
                theirs.clear();
                ours.clear();
            }
            _ => t.eq(
                &label,
                theirs.contains_key(&k),
                ours.contains_key(k.as_str()),
            ),
        }
        t.eq(&label, entries_theirs(&theirs), entries_ours(&ours));
        t.eq(&label, theirs.len(), ours.len());
        t.eq(
            &label,
            theirs.keys().cloned().collect::<Vec<_>>(),
            ours.keys().cloned().collect::<Vec<_>>(),
        );
        t.eq(&label, format!("{theirs:?}"), format!("{ours:?}"));
    }
}

fn json(rng: &mut Rng, t: &mut Tally) {
    let n = rng.below(8);
    let mut text = String::from("{");
    for i in 0..n {
        if i > 0 {
            text.push(',');
        }
        let k = key(rng);
        text.push_str(&serde_json::to_string(&k).unwrap());
        text.push(':');
        if rng.chance(3) {
            text.push_str("\"bad\"");
        } else {
            text.push_str(&(rng.next() % 1000).to_string());
        }
    }
    text.push('}');
    if rng.chance(3) {
        text = rng
            .pick(&["[]", "null", "{", "{\"a\":1,}", "\"s\"", "{\"a\":1}x"])
            .to_string();
    }
    let theirs = serde_json::from_str::<Theirs>(&text);
    let ours = serde_json::from_str::<Ours>(&text);
    t.eq(&text, theirs.is_ok(), ours.is_ok());
    if let (Ok(theirs), Ok(ours)) = (theirs, ours) {
        t.eq(&text, entries_theirs(&theirs), entries_ours(&ours));
        t.eq(
            &text,
            serde_json::to_string(&theirs).unwrap(),
            serde_json::to_string(&ours).unwrap(),
        );
        t.eq(
            &text,
            serde_json::to_string_pretty(&theirs).unwrap(),
            serde_json::to_string_pretty(&ours).unwrap(),
        );
    }
}

fn equality(rng: &mut Rng, t: &mut Tally) {
    let build = |rng: &mut Rng| {
        let entries: Vec<(String, u32)> = (0..rng.below(5))
            .map(|_| (key(rng), rng.next() as u32 % 3))
            .collect();
        entries
    };
    let a = build(rng);
    let mut b = if rng.chance(50) {
        a.clone()
    } else {
        build(rng)
    };
    if rng.chance(50) {
        b.reverse();
    }
    let ta: Theirs = a.iter().cloned().collect();
    let tb: Theirs = b.iter().cloned().collect();
    let oa: Ours = a.iter().cloned().collect();
    let ob: Ours = b.iter().cloned().collect();
    t.eq((&a, &b), ta == tb, oa == ob);
    t.eq(
        (&a, &b),
        ta.as_slice() == tb.as_slice(),
        oa.as_slice() == ob.as_slice(),
    );
}

pub fn run() -> Vec<Tally> {
    let mut rng = Rng(0x1d3);
    let mut ops = Tally::new("indexmap: operations");
    let mut serde = Tally::new("indexmap: serde_json");
    let mut eq = Tally::new("indexmap: equality");
    for _ in 0..4_000 {
        operations(&mut rng, &mut ops);
    }
    for _ in 0..40_000 {
        json(&mut rng, &mut serde);
    }
    for _ in 0..40_000 {
        equality(&mut rng, &mut eq);
    }
    vec![ops, serde, eq]
}
