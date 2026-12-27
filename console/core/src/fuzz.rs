//! The fuzz surface (#3352): the bodies the cargo-fuzz targets of the
//! workspace in ../../fuzz drive and the fixed-corpus tests at the foot of
//! this module run, one per reader on the plugin path this build reaches:
//! the origins of 10.1's vetting and the admin `frame:` words, the reader
//! of a gate answer, and the page and JavaScript readers of vetting. Each
//! body holds the property of its reader, so the target, the corpus and
//! the law have one owner. The surface also covers the core's served end
//! of a run's socket, and the core's day of model tokens. The default-off
//! `fuzzing` feature names this module for the fuzz workspace, and `test`
//! for the corpora: a build for shipping leaves it out.

use serde_json::Value;

use crate::plugin::gate::{gated, Gated, NoAnswer, Reply};
#[cfg(feature = "parsers")]
use crate::plugin::page::{self, Budget, ERRORS_KEPT, MOST_ELEMENTS};

/// The most bytes of a gate answer that are read: the cap `gate` holds
/// its reader to (part 1.2).
const ANSWER_MAX: usize = 4096;

/// The rules `origin_fault` names, which the target must never widen.
const FAULTS: [&str; 10] = [
    "not https",
    "a path",
    "a query",
    "a fragment",
    "user information",
    "an IP literal",
    "no host",
    "a port",
    "a trailing dot",
    "not a lowercase A-label",
];

/// The body of the `origins` target: `origin_fault` over the bytes as
/// text, and the same bytes as the URL of an admin `frame:` word. What
/// `origin_fault` lets through is an exact https origin, every refusal
/// is one of its own rules, and what `frame_page` lets through is a
/// browser origin of a name, never an address.
pub fn origins(bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    let fault = tehas_plugin_manifest::manifest::origin_fault(&text);
    match fault {
        Some(fault) => assert!(FAULTS.contains(&fault), "unknown fault {fault:?}"),
        None => {
            let host = text
                .strip_prefix("https://")
                .expect("an accepted origin is https");
            assert!(
                !host.is_empty() && !host.contains(['/', '?', '#', '@', ':']),
                "{host:?} is no host"
            );
            assert!(!host.ends_with('.'), "{host:?} ends in a dot");
            for label in host.split('.') {
                assert!(!label.is_empty() && label.len() <= 63, "{label:?}");
                assert!(
                    label.starts_with(|c: char| c.is_ascii_lowercase())
                        && label.ends_with(|c: char| c.is_ascii_alphanumeric())
                        && label
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
                    "{label:?} is no A-label"
                );
            }
        }
    }
    assert_eq!(
        tehas_plugin_manifest::manifest::origin_fault(&text).is_some(),
        fault.is_some(),
        "the same text read twice answered twice"
    );

    // The same bytes as a `frame:` URL of a fixed id and domain: what
    // reads is an origin as a browser writes it, printable ASCII with no
    // character an attribute could end at, and never the machine's own.
    let word = format!("frame:ab={text}");
    if let Ok(page) = tehas_plugin_manifest::grant::frame_page(&word, "tehas.test") {
        assert!(page.origin.starts_with("https://"), "{}", page.origin);
        assert!(
            page.origin
                .bytes()
                .all(|b| b.is_ascii_graphic() && b != b'\\' && !b"\"'<>`".contains(&b)),
            "{}",
            page.origin
        );
        let host = page.origin["https://".len()..].split(':').next();
        let host = host.unwrap_or_default().trim_end_matches('.');
        assert!(
            host != "localhost" && !host.ends_with(".localhost"),
            "{}",
            page.origin
        );
    }
}

/// The body of the `gate_answer` target: the reader of a gate answer. No
/// answer holds the act less firmly than no answer, and nothing allows
/// unless the bytes are exactly an allow answer of this api (part 1.2).
pub fn gate_answer(bytes: &[u8]) {
    for no in NoAnswer::ALL {
        assert!(
            gated(Reply::NoAnswer(no)).holds(),
            "no answer allowed: {no:?}"
        );
    }
    let gate = gated(Reply::Returned(bytes));
    if gate == Gated::Allow {
        assert!(
            is_answer(bytes, "allow"),
            "allowed by no allow: {:?}",
            String::from_utf8_lossy(bytes)
        );
    }
    if gate.refused() {
        assert!(
            is_answer(bytes, "refuse"),
            "refused by no refusal: {:?}",
            String::from_utf8_lossy(bytes)
        );
    }
    if !matches!(gate, Gated::Allow) {
        assert!(gate.holds(), "an act went free without an allow");
    }
}

/// The oracle of an answer of this api: a closed object of `api` 1, the
/// word `answer`, and a `why` that is a one-line text of at most 140
/// characters, which a refusal must have and an allow may have. The
/// words `crate::plugin::gate` reads, written beside its reader.
fn is_answer(bytes: &[u8], want: &str) -> bool {
    let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(bytes) else {
        return false;
    };
    let why = match o.get("why") {
        None => want == "allow",
        Some(Value::String(w)) => crate::text::one_line(w, 140),
        Some(_) => false,
    };
    bytes.len() <= ANSWER_MAX
        && o.keys()
            .all(|k| ["api", "answer", "why"].contains(&k.as_str()))
        && o.get("api").and_then(Value::as_u64) == Some(1)
        && o.get("api").is_some_and(|a| !a.is_f64())
        && o.get("answer") == Some(&Value::String(want.to_string()))
        && why
}

/// The body of the `page_js` target: the page reader of vetting and the
/// JavaScript reader of `dist/`. Both finish on any bytes, and a page
/// read holds no more than its budget allows. The readers are behind the
/// `parsers` feature, so the body is too.
#[cfg(feature = "parsers")]
pub fn page_js(bytes: &[u8]) {
    let text = String::from_utf8_lossy(bytes);
    // Parts: at most one per element, one wide, large or deep line, the
    // kept errors, and one count of the rest.
    const MOST_PARTS: usize = MOST_ELEMENTS + ERRORS_KEPT + 2;
    let parts = page::parts_within(&text, true, &Budget::default());
    assert!(
        parts.len() <= MOST_PARTS,
        "{} parts from one page",
        parts.len()
    );
    let _ = page::parts_within(&text, false, &Budget::default());
    // On a stack the deepest text of this length fits: the reader is a pure
    // function that parses where it is called, here the fuzzer's process.
    crate::stack::on(crate::stack::of_code(text.len()), || {
        let _ = crate::plugin::dist::js::read(&text);
        let _ = crate::plugin::dist::js::read_view(&text);
    })
    .expect("the JavaScript reader ends well");
}

/// The stream of a served door with nothing behind it: reads come from
/// the fuzzed bytes and writes are kept for the body to read back.
#[derive(Default)]
struct Sink {
    input: std::io::Cursor<Vec<u8>>,
    output: Vec<u8>,
}

impl std::io::Read for Sink {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        std::io::Read::read(&mut self.input, to)
    }
}

impl std::io::Write for Sink {
    fn write(&mut self, from: &[u8]) -> std::io::Result<usize> {
        self.output.extend_from_slice(from);
        Ok(from.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A small answer of each call's own shape, for the served door to write
/// back: the body checks what the door does with answers, not their size.
fn answer_of(request: &crate::plugin::channel::Request) -> crate::plugin::channel::Reply {
    use crate::plugin::channel::{Answer, ChatAnswer, Entry, Kind, Reply, Request};
    const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
    let answer = match request {
        Request::Head => Answer::Text(SHA.to_string()),
        Request::Diff { .. } => Answer::Text("one line of diff".to_string()),
        Request::Show { .. } => Answer::Bytes(vec![0u8; 3]),
        Request::Tree { .. } => Answer::Tree(vec![Entry {
            path: "a.md".to_string(),
            kind: Kind::Blob,
            sha: SHA.to_string(),
        }]),
        Request::Blob { .. } => Answer::Bytes(vec![1u8; 4]),
        Request::IsAncestor { .. } => Answer::Yes(true),
        Request::DefaultBranch => Answer::Text("main".to_string()),
        Request::Status => Answer::Changes(Vec::new()),
        Request::Log { .. } => Answer::Commits(Vec::new()),
        Request::Files { .. } => Answer::Paths(vec!["a.md".to_string()]),
        Request::Chat(chat) => Answer::Chat(ChatAnswer {
            text: "hi".to_string(),
            tokens: chat.max_tokens.min(5),
        }),
    };
    Reply::Answer(answer)
}

/// The body of the `door_serve` target: the core's served end of a run's
/// socket. The first byte of the fuzzed bytes chooses the run's grants,
/// and the rest is the stream. Nothing reaches the responder that the
/// grants do not cover, every reply that came back decodes, the day book
/// keeps each plugin's day within its cap, and the door ends whole or
/// with a named fault: it never panics on bytes a peer could send.
pub fn door_serve(bytes: &[u8]) {
    use crate::home::Home;
    use crate::plugin::channel::{
        read_frame, serve_granted_on, Allowed, Broken, Call, Limits, Reply, ServeDriver, Ticker,
    };
    use crate::testdir::TestDir;
    let (selector, rest) = match bytes.split_first() {
        Some((first, rest)) => (*first, rest),
        None => (0, [].as_slice()),
    };
    let allowed = match selector & 3 {
        0 => Allowed {
            git: false,
            tokens: None,
        },
        1 => Allowed {
            git: true,
            tokens: None,
        },
        2 => Allowed {
            git: false,
            tokens: Some(1000),
        },
        _ => Allowed {
            git: true,
            tokens: Some(1000),
        },
    };
    let dir = TestDir::new("door");
    let home = Home::new(dir.path().to_path_buf());
    std::fs::create_dir_all(home.state_dir()).expect("a state directory for the day book");
    let day = crate::plugin::day::DayBook::open(&home);
    let mut sink = Sink {
        input: std::io::Cursor::new(rest.to_vec()),
        output: Vec::new(),
    };
    let mut seen: Vec<Call> = Vec::new();
    let ended = serve_granted_on(
        &mut sink,
        &allowed,
        "calc",
        &day,
        &Limits::RUN,
        ServeDriver::new(Ticker::new(std::time::Instant::now, |_| {}), |_| None),
        |request| {
            seen.push(request.call());
            answer_of(request)
        },
    );
    for call in &seen {
        match call {
            Call::Chat => assert!(
                allowed.tokens.is_some(),
                "a chat reached the responder with no model grant"
            ),
            other => assert!(
                allowed.git,
                "{other:?} reached the responder with no git grant"
            ),
        }
    }
    let grant = allowed.tokens.unwrap_or(0) as u64;
    assert!(
        day.spent_today("calc", crate::moment()) <= 50 * grant,
        "the day of calc passed its cap"
    );
    if let Err(broken) = &ended {
        assert!(
            matches!(broken, Broken::Io(_) | Broken::Bad(_)),
            "the door ended with an unnamed fault: {broken:?}"
        );
    }
    let mut out = std::io::Cursor::new(sink.output.clone());
    while let Ok(frame) = read_frame(&mut out) {
        Reply::decode(frame.call, &frame.body).expect("every reply the door wrote decodes");
    }
}

/// The body of the `day_book` target: the core's day of model tokens,
/// driven as a run's door would drive it. Two bytes make one operation:
/// a reserve, a settle of a held call, a step of the clock, a reopen of
/// the book. The day of a plugin never passes its cap of 50 grants, and
/// a reopened book never reads past it.
pub fn day_book(bytes: &[u8]) {
    use crate::home::Home;
    use crate::plugin::day::DayBook;
    use crate::testdir::TestDir;
    const GRANT: u32 = 4;
    const CAP: u64 = 50 * GRANT as u64;
    let dir = TestDir::new("daybook");
    let home = Home::new(dir.path().to_path_buf());
    std::fs::create_dir_all(home.state_dir()).expect("a state directory for the day book");
    let start = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_797_033_600);
    let mut now = start;
    let mut day = DayBook::open_at(&home, now);
    let mut held: Vec<(u64, u64)> = Vec::new();
    let mut key: u64 = 1;
    for pair in bytes.chunks(2) {
        let op = pair.first().copied().unwrap_or(0);
        let value = pair.get(1).copied().unwrap_or(0) as u64;
        match op % 4 {
            0 => {
                let asked = value + 1;
                if day.reserve("calc", GRANT, key, asked, now).is_ok() {
                    held.push((key, asked));
                }
                key = key.wrapping_add(1);
            }
            1 => {
                if let Some(at) = held
                    .iter()
                    .position(|(at, _)| at % 256 == value % 256)
                    .or_else(|| (!held.is_empty()).then_some(0))
                {
                    let (held_key, asked) = held.swap_remove(at);
                    let used = value.min(asked);
                    day.settle("calc", held_key, used, now);
                }
            }
            2 => {
                now = start + std::time::Duration::from_secs(value * 3600);
            }
            _ => {
                day = DayBook::open_at(&home, now);
                let again = day.spent_today("calc", now);
                assert!(
                    again <= CAP,
                    "a reopened book reads a day of {again} past its cap"
                );
            }
        }
        assert!(
            day.spent_today("calc", now) <= CAP,
            "the day of calc passed its cap"
        );
    }
}

#[cfg(test)]
mod corpora {
    //! The fixed corpora of #3352, run as ordinary tests in CI: every
    //! file under `fuzz/corpora/<target>/` goes through the same fuzz
    //! body the cargo-fuzz target of the fuzz workspace drives, so a
    //! crash or a reader that allows what the spec refuses fails the
    //! gate without a campaign. The long nightly runs are the fuzz
    //! workspace's; this is the floor.

    use super::{gate_answer, origins};
    use std::path::PathBuf;

    /// The files of one corpus, in name order.
    fn corpus(target: &str) -> Vec<PathBuf> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("fuzz")
            .join("corpora")
            .join(target);
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap_or_else(|why| panic!("the corpus of {target} must be checked in: {why}"))
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|path| path.is_file())
            .collect();
        files.sort();
        assert!(
            !files.is_empty(),
            "the corpus of {target} holds nothing to run"
        );
        files
    }

    fn run(target: &str, body: impl Fn(&[u8])) {
        for file in corpus(target) {
            let bytes = std::fs::read(&file)
                .unwrap_or_else(|why| panic!("{} does not read: {why}", file.display()));
            body(&bytes);
        }
    }

    #[test]
    fn the_origins_corpus_reads_only_whole_origins() {
        run("origins", origins);
    }

    #[test]
    fn the_gate_answer_corpus_allows_nothing_but_an_allow() {
        run("gate_answer", gate_answer);
    }

    #[cfg(feature = "parsers")]
    #[test]
    fn the_page_and_js_corpus_reads_and_never_runs_long() {
        run("page_js", super::page_js);
    }

    #[test]
    fn the_door_serve_corpus_refuses_what_the_grants_do_not_cover() {
        run("door_serve", super::door_serve);
    }

    #[test]
    fn the_day_book_corpus_keeps_each_day_within_its_cap() {
        run("day_book", super::day_book);
    }
}
