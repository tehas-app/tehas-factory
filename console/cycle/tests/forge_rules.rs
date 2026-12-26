//! forge.sock's rules (tehas-forge-supervise's `rules`) held equal to the
//! relay's (src/relay.rs) while the relay stands: the plan over seeded
//! fields, and the scope over seeded sequences of writes. Where the relay
//! takes a field the forge's typed call cannot carry (a project, a number
//! of an open, a comment's title, a number that is no number), the relay
//! refuses it, and so nothing is looser.

use tehas_cycle::relay::{self, Ask, Fields, Scope};
use tehas_forge_supervise::args::Call;
use tehas_forge_supervise::rules::{self, Op, State, Why, Write, MAX_WRITES};
use tehas_ports::{self as p, BlueprintNo};

const REPO: &str = "acme/widget";

/// A marker's opening word and its colon, built so that no line of this
/// file spells a marker.
const TAG: &str = concat!("te", "has", ":");

/// A made-up secret of the environment, which the mask reads once.
const SECRET: &str = "first-half-4417\nsecond-half-9026";

/// No text of a planned write reads as a marker or a used approval mark, and
/// none holds the secret: the checks read what is posted.
fn holds_nothing(write: &Write) {
    let texts = match write {
        Write::Open { title, body } => vec![title, body],
        Write::Edit { title, body, .. } => title.iter().chain(body).collect(),
        Write::Comment { body, .. } => vec![body],
    };
    for text in texts {
        assert!(!tehas_core::text::has_marker(text), "{text:?}");
        let mark = tehas_core::approval::used_mark_of(text.trim_start());
        assert_eq!(mark, None, "{text:?}");
        assert!(!text.contains("4417"), "{text:?}");
    }
}

/// A small seeded generator: the same sequence on every run.
struct Seeded(u64);

impl Seeded {
    fn new(seed: u64) -> Seeded {
        Seeded(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn pick<'a, T>(&mut self, of: &'a [T]) -> &'a T {
        &of[self.below(of.len())]
    }
}

/// A seeded text, built of pieces that near each check: a marker, a used
/// approval mark, a mention, a token, characters the mask drops.
fn text(seed: &mut Seeded) -> String {
    let mark = tehas_core::approval::used_mark_text("2501240001");
    let pieces: Vec<String> = vec![
        "<!--".into(),
        " ".into(),
        "\u{a0}".into(),
        "\u{200b}".into(),
        "\u{2060}".into(),
        TAG.into(),
        TAG.to_uppercase(),
        "x".into(),
        "-->".into(),
        "@alice".into(),
        "@ ".into(),
        "\n".into(),
        format!("ghp_{}", "A".repeat(36)),
        "GH_TOKEN=abc".into(),
        mark,
        "Note: ".into(),
        "<!".into(),
        "--".into(),
        "Tehas used this approval comment, id ".into(),
        SECRET.into(),
        SECRET.replace('\n', "\r\n"),
        "plain words".into(),
        String::new(),
    ];
    let n = seed.below(6);
    (0..n).map(|_| seed.pick(&pieces).clone()).collect()
}

fn maybe(seed: &mut Seeded) -> Option<String> {
    (seed.below(4) != 0).then(|| text(seed))
}

/// Seeded fields of a request, every field of the relay's. Half of them
/// are of the shape the forge's call carries, so both sides of the walk
/// are wide.
fn fields(seed: &mut Seeded) -> Fields {
    let op = seed
        .pick(&["open", "edit", "comment", "close", ""])
        .to_string();
    let shaped = seed.below(2) == 0;
    let no = if shaped {
        (op != "open").then(|| seed.pick(&["3", "12", "4"]).to_string())
    } else {
        seed.pick(&[
            None,
            Some("3"),
            Some("0"),
            Some("#3"),
            Some(""),
            Some("99999999999999999999"),
            Some("000000000000000000000"),
        ])
        .map(String::from)
    };
    let project = if shaped {
        seed.pick(&[None, Some(REPO), Some("ACME/Widget")])
            .map(String::from)
    } else {
        seed.pick(&[None, Some(REPO), Some("other/widget")])
            .map(String::from)
    };
    let title = match (shaped, op.as_str()) {
        (true, "open") => Some(text(seed)),
        (true, "comment") => None,
        _ => maybe(seed),
    };
    let body = match (shaped, op.as_str()) {
        (true, "open" | "comment") => Some(text(seed)),
        _ => maybe(seed),
    };
    Fields {
        op,
        no,
        title,
        body,
        project,
    }
}

/// The relay's number, as the port's number type reads one.
fn number(no: &Option<String>) -> Option<BlueprintNo> {
    let n = no.as_deref()?;
    if !(1..=20).contains(&n.len()) || !n.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    n.parse().ok().and_then(BlueprintNo::new)
}

/// The forge's call of the same write, where its types can carry the
/// fields; None where they cannot.
fn call(f: &Fields) -> Option<(&'static str, Call)> {
    if f.project
        .as_deref()
        .is_some_and(|p| !p.eq_ignore_ascii_case(REPO))
    {
        return None;
    }
    match (f.op.as_str(), number(&f.no), &f.no) {
        ("open", _, None) => {
            let new = p::NewBlueprint {
                title: f.title.clone()?,
                body: p::Body::Text(f.body.clone()?),
                markers: vec![],
            };
            let args = tehas_adapter_api::typed::encode(&(new,)).ok()?;
            Some(("open-blueprint", Call::Args(args)))
        }
        ("comment", Some(no), _) if f.title.is_none() => {
            let body = f.body.clone()?;
            let args =
                tehas_adapter_api::typed::encode(&(no, body, Vec::<p::Marker>::new())).ok()?;
            Some(("comment", Call::Args(args)))
        }
        ("edit", Some(no), _) => Some((
            "edit",
            Call::EditAt {
                no,
                title: f.title.clone(),
                body: f.body.clone(),
            },
        )),
        _ => None,
    }
}

/// A relay refusal read as the rules' word for it; None for a refusal
/// the rules have none of.
fn why(line: &str) -> Option<Why> {
    if line == relay::MARKER {
        return Some(Why::Marker);
    }
    let words = [
        ("reads as a used approval mark", Why::UsedMark),
        ("needs a title or a body for edit", Why::NoText),
        ("issue writes for this cycle, its limit", Why::Spent),
        ("comments only on this cycle's issue", Why::CommentScope),
        ("edits only issues this cycle created", Why::EditScope),
    ];
    words
        .iter()
        .find(|(w, _)| line.contains(w))
        .map(|(_, why)| *why)
}

/// The relay's ask as the rules' write.
fn write(ask: Ask) -> Write {
    match ask {
        Ask::Open { title, body } => Write::Open { title, body },
        Ask::Edit { no, title, body } => Write::Edit { no, title, body },
        Ask::Comment { no, body } => Write::Comment { no, body },
    }
}

#[test]
fn the_rules_plan_as_the_relay_plans_over_seeded_fields() {
    std::env::set_var("MADEUP_SECRET", SECRET);
    let mut seed = Seeded::new(5);
    let (mut both, mut relay_alone) = (0, 0);
    for _ in 0..20_000 {
        let f = fields(&mut seed);
        let theirs = relay::plan(&f, REPO);
        match call(&f) {
            Some((method, call)) => {
                both += 1;
                let ours = rules::plan_blueprint(method, &call);
                match (theirs, ours) {
                    (Ok(ask), Ok(planned)) => {
                        assert_eq!(write(ask), planned, "{f:?}");
                        holds_nothing(&planned);
                    }
                    (Err(line), Err(w)) => assert_eq!(why(&line), Some(w), "{f:?}"),
                    (theirs, ours) => panic!("{f:?}: the relay {theirs:?}, the rules {ours:?}"),
                }
            }
            // A field the forge's call cannot carry: the relay refuses it.
            None => {
                relay_alone += 1;
                assert!(theirs.is_err(), "{f:?}: {theirs:?}");
            }
        }
    }
    // Both sides of the walk are wide.
    assert!(both > 3_000 && relay_alone > 3_000, "{both} {relay_alone}");
}

/// The op of a relay ask, as the scope reads it.
fn op(ask: &Ask) -> Op {
    match ask {
        Ask::Open { .. } => Op::Open,
        Ask::Edit { no, .. } => Op::Edit(no.get()),
        Ask::Comment { no, .. } => Op::Comment(no.get()),
    }
}

#[test]
fn the_rules_permit_as_the_relay_permits_over_seeded_sequences() {
    let mut seed = Seeded::new(7);
    let mut refused = 0;
    for _ in 0..200 {
        let own = 3;
        let mut theirs = Scope::new(own);
        let mut ours = State::new(own);
        let mut next = 100;
        for _ in 0..80 {
            let mut numbers = vec![own, 4, 99];
            numbers.extend(theirs.created.iter().copied());
            let n = *seed.pick(&numbers);
            let no = BlueprintNo::new(n).expect("a number");
            let ask = match seed.below(3) {
                0 => Ask::Open {
                    title: "t".into(),
                    body: "b".into(),
                },
                1 => Ask::Edit {
                    no,
                    title: Some("x".into()),
                    body: None,
                },
                _ => Ask::Comment {
                    no,
                    body: "x".into(),
                },
            };
            let a = theirs.permits_seam(&ask);
            let b = ours.permits(op(&ask));
            match (&a, b) {
                (Ok(()), Ok(())) => {
                    theirs.run += 1;
                    ours.run += 1;
                    if matches!(ask, Ask::Open { .. }) {
                        theirs.created.insert(next);
                        ours.created.insert(next);
                        next += 1;
                    }
                }
                (Err(line), Err(w)) => {
                    refused += 1;
                    assert_eq!(why(line), Some(w), "{ask:?}");
                }
                _ => panic!("{ask:?}: the relay {a:?}, the rules {b:?}"),
            }
            assert_eq!(theirs.run, ours.run);
            assert_eq!(theirs.created, ours.created);
            assert!(ours.run <= MAX_WRITES);
        }
    }
    assert!(refused > 1_000, "{refused}");
}
