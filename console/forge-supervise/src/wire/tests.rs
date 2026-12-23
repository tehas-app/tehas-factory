use std::io::{self, Read};

use tehas_adapter_api::frame::{Body, Item, Kind};
use tehas_adapter_api::sockets::Port;

use super::*;
use crate::fuzz::Seeded;

/// The frame of a body's entries as given, a key twice included.
fn frame_of(entries: Vec<(String, Item)>) -> Vec<u8> {
    let bytes = Body::map(entries).encoded();
    let mut out = (bytes.len() as u32).to_be_bytes().to_vec();
    out.extend_from_slice(&bytes);
    out
}

fn text(s: &str) -> Item {
    Item::Text(s.to_string())
}

/// The keys a frame's maps are drawn from: the three, the supervisor's
/// own, their case variants and words no frame knows.
const KEYS: [&str; 16] = [
    "port", "method", "args", "scope", "person", "token", "bot", "handle", "request", "until",
    "deadline", "Port", "METHOD", "Args", "port ", "unknown",
];

fn value_of(key: &str, seed: &mut Seeded) -> Item {
    match key {
        "port" => text("code-host"),
        "method" => text("change"),
        _ => seed.item(3),
    }
}

/// 1. A map of any keys is admitted iff its keys are exactly port,
///    method and args, each once.
#[test]
fn a_frame_is_admitted_iff_it_holds_exactly_the_three_members() {
    let mut seed = Seeded::new(1);
    let (mut admitted, mut refused) = (0, 0);
    for _ in 0..5000 {
        // A third the three in any order, a third the three and one
        // more anywhere, a third any keys at all.
        let mut keys: Vec<&str> = (0..seed.below(6)).map(|_| *seed.pick(&KEYS)).collect();
        if seed.below(3) > 0 {
            keys = vec!["port", "method", "args"];
            for i in (1..3).rev() {
                keys.swap(i, seed.below(i + 1));
            }
            if seed.below(2) == 0 {
                keys.insert(seed.below(4), *seed.pick(&KEYS));
            }
        }
        let entries: Vec<(String, Item)> = keys
            .iter()
            .map(|k| (k.to_string(), value_of(k, &mut seed)))
            .collect();
        let want = keys.len() == 3 && MEMBERS.iter().all(|m| keys.contains(m));
        let got = decode(&frame_of(entries));
        assert_eq!(got.is_ok(), want, "{keys:?} gave {got:?}");
        if want {
            admitted += 1;
        } else {
            refused += 1;
        }
    }
    assert!(admitted > 500 && refused > 500, "{admitted} {refused}");
}

/// A map nested `depth` deep around `inner`.
fn nest(inner: Item, depth: usize, seed: &mut Seeded) -> Item {
    (0..depth).fold(inner, |item, _| {
        if seed.below(2) == 0 {
            Item::List(vec![seed.item(1), item])
        } else {
            Item::Map(vec![
                ("a".to_string(), seed.item(1)),
                ("b".to_string(), item),
            ])
        }
    })
}

/// 2. A key twice, at any depth of the arguments or at the top, is
///    refused, whatever the reader's word for it.
#[test]
fn a_key_twice_at_any_depth_is_refused() {
    let mut seed = Seeded::new(2);
    for _ in 0..2000 {
        let key = seed.pick(&["x", "port", "token", "a"]).to_string();
        let twice = Item::Map(vec![(key.clone(), seed.item(1)), (key, seed.item(1))]);
        let depth = seed.below(20);
        let args = nest(twice, depth, &mut seed);
        let bytes = frame_of(vec![
            ("port".to_string(), text("code-host")),
            ("method".to_string(), text("change")),
            ("args".to_string(), args.clone()),
        ]);
        assert!(
            decode(&bytes).is_err(),
            "a key twice at depth {depth} was admitted"
        );
        let fine = nest(
            Item::Map(vec![("x".to_string(), Item::Null)]),
            depth,
            &mut seed,
        );
        let bytes = frame_of(vec![
            ("port".to_string(), text("code-host")),
            ("method".to_string(), text("change")),
            ("args".to_string(), fine),
        ]);
        assert!(
            decode(&bytes).is_ok(),
            "the same frame without the twin was refused"
        );
    }
    for top in ["port", "method", "args"] {
        let mut entries = vec![
            ("port".to_string(), text("code-host")),
            ("method".to_string(), text("change")),
            ("args".to_string(), Item::Null),
        ];
        entries.push((top.to_string(), entries[0].1.clone()));
        assert!(decode(&frame_of(entries)).is_err(), "{top} twice");
    }
}

/// A reader that gives a head and counts what is read past it.
struct Counted {
    head: [u8; 4],
    at: usize,
    past: usize,
}

impl Read for Counted {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.at < 4 {
            let n = buf.len().min(4 - self.at);
            buf[..n].copy_from_slice(&self.head[self.at..self.at + n]);
            self.at += n;
            return Ok(n);
        }
        self.past += buf.len();
        buf.fill(0xa0);
        Ok(buf.len())
    }
}

/// 3. A length past the bound, or of nothing, is refused before a byte
///    of the body is read; a byte past the map is refused.
#[test]
fn a_length_is_judged_before_the_body_and_a_trailing_byte_is_refused() {
    let mut seed = Seeded::new(3);
    let max = FORGE_MAX as u32;
    let mut lens = vec![0, max + 1, max + 2, u32::MAX];
    lens.extend((0..200).map(|_| max + 1 + seed.u32() % (u32::MAX - max)));
    for len in lens {
        let mut r = Counted {
            head: len.to_be_bytes(),
            at: 0,
            past: 0,
        };
        assert_eq!(read_ask(&mut r), Err(Refused::Length), "{len}");
        assert_eq!(r.past, 0, "{len}: the body was read");
    }
    let good = encode(&Ask {
        port: Port::CodeHost,
        method: "change".to_string(),
        args: Item::Null,
    });
    assert!(decode(&good).is_ok());
    for _ in 0..200 {
        let mut more = good.clone();
        more.extend(seed.bytes(8).iter().chain([0u8].iter()));
        assert_eq!(decode(&more), Err(Refused::Trailing));
        // The same bytes counted inside the length: past the map.
        let mut inside = more.clone();
        let len = (inside.len() - 4) as u32;
        inside[..4].copy_from_slice(&len.to_be_bytes());
        assert!(decode(&inside).is_err());
        let cut = &good[..4 + seed.below(good.len() - 4)];
        assert_eq!(decode(cut), Err(Refused::Truncated));
    }
}

/// Every port a frame may name.
const PORTS: [Port; 9] = [
    Port::Tickets,
    Port::TicketWrites,
    Port::Blueprints,
    Port::BlueprintWrites,
    Port::CodeHost,
    Port::CodeHostWrites,
    Port::Identity,
    Port::Runs,
    Port::Site,
];

/// 4. What is encoded decodes to itself.
#[test]
fn an_ask_round_trips() {
    let mut seed = Seeded::new(4);
    for _ in 0..3000 {
        let ask = Ask {
            port: *seed.pick(&PORTS),
            method: seed
                .pick(&["change", "merge-as", "x", "é", "list-runs"])
                .to_string(),
            args: seed.item(4),
        };
        assert_eq!(decode(&encode(&ask)), Ok(ask.clone()));
        let mut stream: &[u8] = &encode(&ask);
        assert_eq!(read_ask(&mut stream), Ok(ask));
    }
}

#[test]
fn a_port_or_method_that_does_not_read_is_refused() {
    let frame = |port: Item, method: Item| {
        frame_of(vec![
            ("port".to_string(), port),
            ("method".to_string(), method),
            ("args".to_string(), Item::Null),
        ])
    };
    assert_eq!(
        decode(&frame(text("nowhere"), text("change"))),
        Err(Refused::Port)
    );
    assert_eq!(
        decode(&frame(Item::Int(1), text("change"))),
        Err(Refused::Port)
    );
    assert_eq!(
        decode(&frame(text("code-host"), text(""))),
        Err(Refused::Method)
    );
    assert_eq!(
        decode(&frame(text("code-host"), Item::Int(3))),
        Err(Refused::Method)
    );
    let long = "m".repeat(METHOD_MAX + 1);
    assert_eq!(
        decode(&frame(text("code-host"), text(&long))),
        Err(Refused::Method)
    );
    assert_eq!(decode(&frame_of(vec![])), Err(Refused::Members));
    let list = Body::item(Item::List(vec![])).encoded();
    let mut bytes = (list.len() as u32).to_be_bytes().to_vec();
    bytes.extend(list);
    assert_eq!(decode(&bytes), Err(Refused::Members));
}

#[test]
fn the_supervisors_own_members_fit_beside_the_most_a_container_sends() {
    const { assert!(FORGE_MAX + OWN_MAX <= tehas_adapter_api::frame::MAX_FRAME) };
    assert!(admits_len(FORGE_MAX as u32));
    assert!(!admits_len(FORGE_MAX as u32 + 1));
    assert!(!admits_len(0));
}

#[test]
fn a_reply_says_a_chunk_an_answer_or_an_outcome() {
    let decoded = |bytes: Vec<u8>| {
        let (body, _) = Body::read(&bytes[4..], 0, 0).expect("a body");
        body
    };
    let chunk = decoded(reply(&Reply::Chunk(vec![1, 2])));
    assert_eq!(chunk.get("chunk"), Some(Item::Bytes(vec![1, 2])));
    let answer = decoded(reply(&Reply::Answer(Item::Int(7))));
    assert_eq!(answer.get("ok"), Some(Item::Int(7)));
    let outcome = decoded(reply(&Reply::Outcome(
        tehas_ports::Outcome::Forbidden,
        None,
    )));
    assert_eq!(outcome.text("outcome"), Some("forbidden"));
    assert!(passes(Kind::End, false));
    assert!(!passes(Kind::Callback, true));
    assert!(!passes(Kind::Chunk, false));
}

/// A forbidden write says which of the cycle's rules forbade it, in one
/// word of a closed set: the outcome's words stay the host's, and the cause
/// is the one member more.
#[test]
fn a_forbidden_reply_names_its_rule_in_one_word_of_a_closed_set() {
    let decoded = |bytes: Vec<u8>| {
        let (body, _) = Body::read(&bytes[4..], 0, 0).expect("a body");
        body
    };
    let words: Vec<&str> = Cause::ALL.iter().map(|c| c.word()).collect();
    assert_eq!(words, ["spent", "comment-scope", "edit-scope"]);
    for cause in Cause::ALL {
        assert_eq!(Cause::of(cause.word()), Some(cause));
        let body = decoded(reply(&Reply::Outcome(
            tehas_ports::Outcome::Forbidden,
            Some(cause),
        )));
        assert_eq!(body.text("outcome"), Some("forbidden"));
        assert_eq!(body.text(RULE), Some(cause.word()));
        let Item::Map(entries) = body.item_of() else {
            panic!("a map");
        };
        let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(keys, ["outcome", RULE]);
    }
    assert_eq!(Cause::of("anything else"), None);
    // With no cause, no member: the host's own end words alone.
    let plain = decoded(reply(&Reply::Outcome(
        tehas_ports::Outcome::Forbidden,
        None,
    )));
    assert_eq!(plain.get(RULE), None);
    assert_eq!(plain.get("cause"), None);
}
