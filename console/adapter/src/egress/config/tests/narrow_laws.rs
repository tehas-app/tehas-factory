//! The laws of a container's call whose word the upstream refuses, over the
//! wire against the fake upstream: which answers send the same request once
//! more as `session`, what no answer does, and for how long the refusal is
//! known.

use std::sync::atomic::AtomicU64;

use super::super::narrow::{Narrow, AGAIN};
use super::*;

const LEND: &str = "cycle-lend";
const SESSION: &str = "session";
const DENIED: u16 = 403;

/// An upstream client whose hour the law turns, and the lines it told.
struct Rig {
    up: Upstream,
    fake: Fake,
    later: Arc<AtomicU64>,
    told: Arc<Mutex<Vec<String>>>,
}

impl Rig {
    fn new(acts: Vec<Act>) -> Rig {
        let fake = fake(A, acts);
        let mut up = upstream_on(fake.port, &["upstream-a"], "client-long", today);
        let later = Arc::new(AtomicU64::new(0));
        let told = Arc::new(Mutex::new(Vec::new()));
        let (from, secs, lines) = (Instant::now(), later.clone(), told.clone());
        Arc::get_mut(&mut up.0)
            .expect("nobody else holds it")
            .narrow = Narrow::with(
            Box::new(move || from + Duration::from_secs(secs.load(Ordering::SeqCst))),
            Box::new(move |line| lines.lock().expect("one lock").push(line.to_string())),
        );
        Rig {
            up,
            fake,
            later,
            told,
        }
    }

    fn send(&self, spec: &Spec) -> Result<Incoming, Fault> {
        send(&mut self.up.clone(), spec)
    }

    /// `secs` more on the client's clock.
    fn pass(&self, secs: u64) {
        self.later.fetch_add(secs, Ordering::SeqCst);
    }

    /// The scope word of each request the upstream read, in order; `none`
    /// for a request without one.
    fn words(&self) -> Vec<String> {
        self.fake
            .conns()
            .iter()
            .map(|conn| {
                let text = String::from_utf8_lossy(&conn.plain).to_lowercase();
                text.split("\r\ntehas-scope: ")
                    .nth(1)
                    .and_then(|rest| rest.split("\r\n").next())
                    .unwrap_or("none")
                    .to_string()
            })
            .collect()
    }

    fn lines(&self) -> Vec<String> {
        self.told.lock().expect("one lock").clone()
    }
}

fn table(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, level)| (name.to_string(), level.to_string()))
        .collect()
}

/// A container's read as the gate gives it to the wire.
fn lend() -> Spec {
    use tehas_adapter_api::sockets::Port;
    use tehas_adapter_api::stamp::{bound, narrower};
    Spec {
        class: Credential::Factory,
        bound: Some(table(bound(Scope::Cycle, Some(Port::CodeHost)))),
        narrower: narrower(Scope::Cycle, Some(Port::CodeHost)).map(table),
        ..spec()
    }
}

/// A container's write.
fn write() -> Spec {
    Spec {
        method: "POST",
        body: Some(b"{\"title\":\"one\"}".to_vec()),
        ..lend()
    }
}

/// The gateway's own refusal: a plain text and its word.
fn refusal(status: u16, word: &str) -> Act {
    Act::Answer(answer_bytes(
        status,
        &[
            ("content-type", "text/plain"),
            ("tehas-upstream-error", word),
        ],
        b"nothing is minted\n",
    ))
}

/// The two refusals of the word: the installation lacks one of its
/// permissions, and a gateway older than the word.
const REFUSALS: [&str; 2] = ["permissions", "scope"];

/// Each refusal of the word sends the same request once more as `session`,
/// whose answer is the call's, and tells the operator once, by its cause and
/// with the three rights the narrower word goes without.
#[test]
fn a_refused_word_goes_once_more_as_the_session() {
    for (word, says) in REFUSALS
        .into_iter()
        .zip(["may lack read on", "has to be upgraded"])
    {
        let rig = Rig::new(vec![refusal(DENIED, word), fine()]);
        let got = rig.send(&lend()).expect("the second answer");
        assert_eq!((got.status, body_of(&got).as_str()), (FINE, "fine"));
        assert_eq!(rig.words(), [LEND, SESSION], "{word}");
        let lines = rig.lines();
        assert_eq!(lines.len(), 1, "{lines:?}");
        for part in [says, "Actions", "Checks", "Commit statuses"] {
            assert!(lines[0].contains(part), "{part}: {}", lines[0]);
        }
    }
}

/// The narrower word refused too is the call's end: no third request.
#[test]
fn a_refusal_of_both_words_ends_the_call() {
    let rig = Rig::new(vec![
        refusal(DENIED, "permissions"),
        refusal(DENIED, "permissions"),
        fine(),
    ]);
    let got = rig.send(&lend()).expect("an answer");
    assert_eq!(got.status, DENIED);
    assert_eq!(rig.words(), [LEND, SESSION]);
}

/// The headers of a site's answer that a gateway passes on: its
/// `ANSWER_HEADERS`, on every industry release that serves this protocol. The
/// three beside them carry the supplier's own name and are left out here.
const PASSED: [&str; 14] = [
    "content-type",
    "content-encoding",
    "etag",
    "last-modified",
    "cache-control",
    "vary",
    "link",
    "date",
    "retry-after",
    "x-ratelimit-limit",
    "x-ratelimit-remaining",
    "x-ratelimit-reset",
    "x-ratelimit-used",
    "x-ratelimit-resource",
];

/// A site's own 403 is the call's end, also where the site writes the
/// gateway's header and words into its answer: the gateway passes on the
/// headers of its list alone, and the word in a body, in another header's
/// value or in another header's name decides nothing.
#[test]
fn a_sites_refusal_never_sends_a_second_request() {
    let said = [
        ("content-type", "application/json"),
        ("etag", "\"e\""),
        ("tehas-upstream-error", "permissions"),
        ("link", "tehas-upstream-error: permissions"),
        ("x-ratelimit-remaining", "0"),
    ];
    let through: Vec<(&str, &str)> = said
        .into_iter()
        .filter(|(name, _)| PASSED.contains(name))
        .collect();
    assert_eq!(
        through.len(),
        said.len() - 1,
        "the gateway's own is dropped"
    );
    let body = b"{\"message\":\"tehas-upstream-error: permissions\"}";
    for headers in [
        through.as_slice(),
        &[("x-tehas-upstream-error", "permissions")],
        &[],
    ] {
        let rig = Rig::new(vec![
            Act::Answer(answer_bytes(DENIED, headers, body)),
            fine(),
        ]);
        let got = rig.send(&lend()).expect("the site's answer");
        assert_eq!(got.status, DENIED);
        assert_eq!(got.body, body);
        assert_eq!(rig.words(), [LEND]);
        assert!(rig.lines().is_empty());
    }
}

/// Every other refusal and failure of the gateway's own is the call's end:
/// its other words on a 403, the two words on another status, and a header
/// that came twice.
#[test]
fn no_other_answer_of_the_gateway_sends_a_second_request() {
    let mut acts: Vec<Act> = [
        "destination",
        "repository",
        "code",
        "absent",
        "row",
        "query",
        "",
        "permissions, scope",
        "permissions-x",
    ]
    .into_iter()
    .map(|word| refusal(DENIED, word))
    .collect();
    for word in REFUSALS {
        for status in [FINE, 401, 404, 429, FORM, GATEWAY, UNSERVED, LATE] {
            acts.push(refusal(status, word));
        }
    }
    for (status, word) in [
        (GATEWAY, "mint"),
        (GATEWAY, "signin"),
        (429, "spent"),
        (UNSERVED, "busy"),
        (UNSERVED, "not-served"),
        (UNSERVED, "own-app"),
        (LATE, "timeout"),
        (LATE, "deadline"),
    ] {
        acts.push(refusal(status, word));
    }
    acts.push(Act::Answer(answer_bytes(
        DENIED,
        &[
            ("tehas-upstream-error", "permissions"),
            ("tehas-upstream-error", "permissions"),
        ],
        b"",
    )));
    for (n, act) in acts.into_iter().enumerate() {
        let rig = Rig::new(vec![act, fine()]);
        rig.send(&lend()).expect("the first answer");
        assert_eq!(rig.words(), [LEND], "{n}");
        assert!(rig.lines().is_empty(), "{n}");
    }
}

/// A write refused before the gateway asked for a token goes again, whole and
/// once. A write whose end is unknown never does: not the first, not the one
/// under the narrower word, and not one while the refusal is known.
#[test]
fn a_write_goes_again_only_where_the_gateway_refused_it() {
    let rig = Rig::new(vec![refusal(DENIED, "permissions"), fine()]);
    assert_eq!(rig.send(&write()).expect("written").status, FINE);
    assert_eq!(rig.words(), [LEND, SESSION]);
    for conn in rig.fake.conns() {
        assert!(conn.plain.ends_with(b"{\"title\":\"one\"}"));
    }

    let lost = || Err(Fault::Upstream(Sent::Maybe, Cause::Down));
    let end = |rig: &Rig| rig.send(&write()).map(|got| got.status);
    let rig = Rig::new(vec![Act::Reset, fine()]);
    assert_eq!(end(&rig), lost());
    assert_eq!(rig.words(), [LEND]);
    assert!(rig.lines().is_empty());

    let rig = Rig::new(vec![
        refusal(DENIED, "permissions"),
        Act::Reset,
        Act::Reset,
        fine(),
    ]);
    assert_eq!(end(&rig), lost());
    assert_eq!(rig.words(), [LEND, SESSION]);
    assert_eq!(end(&rig), lost());
    assert_eq!(rig.words(), [LEND, SESSION, SESSION]);

    // A refusal whose answer broke off is no whole answer.
    let mut cut = answer_bytes(DENIED, &[("tehas-upstream-error", "permissions")], b"");
    let at = cut.len() - b"0\r\n\r\n".len();
    cut.splice(at.., *b"9\r\n\r\nabc");
    let rig = Rig::new(vec![Act::AnswerThenReset(cut), fine()]);
    assert!(end(&rig).is_err());
    assert_eq!(rig.words(), [LEND]);
}

/// A hundred requests after a refusal ask for the lend no more, and the
/// operator reads one line.
#[test]
fn a_hundred_calls_after_a_refusal_ask_the_lend_once() {
    let mut acts = vec![refusal(DENIED, "permissions")];
    acts.extend((0..101).map(|_| fine()));
    let rig = Rig::new(acts);
    for _ in 0..=100 {
        assert_eq!(rig.send(&lend()).expect("an answer").status, FINE);
    }
    let words = rig.words();
    assert_eq!(words.len(), 102);
    assert_eq!(words.iter().filter(|w| *w == LEND).count(), 1);
    assert_eq!(rig.lines().len(), 1);
}

/// The refusal is known for an hour. Then one request tries the lend: taken,
/// the operator reads that it is back and every later call has it.
#[test]
fn the_lend_is_tried_after_an_hour_and_back_where_it_is_taken() {
    let mut acts = vec![refusal(DENIED, "permissions")];
    acts.extend((0..4).map(|_| fine()));
    let rig = Rig::new(acts);
    let ask = || rig.send(&lend()).expect("an answer");
    ask();
    rig.pass(AGAIN.as_secs() - 1);
    ask();
    assert_eq!(rig.words(), [LEND, SESSION, SESSION]);
    rig.pass(1);
    ask();
    ask();
    assert_eq!(rig.words()[3..], [LEND, LEND]);
    let lines = rig.lines();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[1].contains("again"), "{lines:?}");
}

/// The try refused again is one more hour of the narrower word, with no
/// second line for the same cause and one for another. A try whose end says
/// nothing of the lend leaves it to the next call.
#[test]
fn a_try_refused_again_holds_another_hour_and_an_unclear_one_does_not() {
    let rig = Rig::new(vec![
        refusal(DENIED, "scope"),
        fine(),
        // An hour later: the gateway is gone for a moment, then busy.
        Act::Reset,
        refusal(UNSERVED, "busy"),
        refusal(DENIED, "scope"),
        fine(),
        fine(),
        // Another hour later the industry is new and a right is missing.
        refusal(DENIED, "permissions"),
        fine(),
    ]);
    let ask = || rig.send(&lend()).map(|got| got.status);
    assert_eq!(ask(), Ok(FINE));
    rig.pass(AGAIN.as_secs());
    assert!(ask().is_err());
    assert_eq!(ask(), Ok(UNSERVED));
    assert_eq!(ask(), Ok(FINE));
    assert_eq!(ask(), Ok(FINE));
    assert_eq!(
        rig.words()[2..],
        [LEND, LEND, LEND, SESSION, SESSION],
        "tried until told"
    );
    assert_eq!(rig.lines().len(), 1);
    rig.pass(AGAIN.as_secs());
    assert_eq!(ask(), Ok(FINE));
    assert_eq!(rig.words()[7..], [LEND, SESSION]);
    assert_eq!(rig.lines().len(), 2);
}

/// Two calls at the same time: each is answered, none asks a third time, and
/// one line is told. While one call tries the lend after the hour, another
/// keeps the narrower word.
#[test]
fn two_calls_at_the_same_time_are_each_answered_and_told_once() {
    // The order in which the two arrive is free, so the upstream answers
    // each request by the word it reads.
    let rig = Rig::new(vec![Act::ByWord(DENIED); 4]);
    std::thread::scope(|s| {
        let asks: Vec<_> = (0..2).map(|_| s.spawn(|| rig.send(&lend()))).collect();
        for ask in asks {
            assert_eq!(ask.join().expect("ends").expect("an answer").status, FINE);
        }
    });
    let words = rig.words();
    assert_eq!(words.iter().filter(|w| *w == SESSION).count(), 2);
    assert!(words.len() <= 4, "{words:?}");
    assert_eq!(rig.lines().len(), 1);

    let slow = answer_bytes(FINE, &[], b"");
    let rig = Rig::new(vec![
        refusal(DENIED, "permissions"),
        fine(),
        Act::Slow(slow, Duration::from_millis(20)),
        fine(),
    ]);
    rig.send(&lend()).expect("an answer");
    rig.pass(AGAIN.as_secs());
    std::thread::scope(|s| {
        let tries = s.spawn(|| rig.send(&lend()));
        while rig.fake.accepts() < 3 {
            std::thread::sleep(Duration::from_millis(5));
        }
        rig.send(&lend()).expect("the other call");
        tries.join().expect("ends").expect("an answer");
    });
    assert_eq!(rig.words(), [LEND, SESSION, LEND, SESSION]);
}

/// No call but one with a narrower bound of its own goes twice: a merge
/// grant's, a cycle's issue write, a read-only instance's, a person's and a
/// call of no credential, whatever the upstream refuses. Nor does it learn
/// from another's refusal.
#[test]
fn a_call_with_no_narrower_bound_goes_once_under_its_own_word() {
    use tehas_adapter_api::sockets::Port;
    use tehas_adapter_api::stamp::{bound, narrower};
    let of = |scope, port| Spec {
        bound: Some(table(bound(scope, Some(port)))),
        narrower: narrower(scope, Some(port)).map(table),
        ..lend()
    };
    let person = Spec {
        class: Credential::Person,
        token: Some("pats-made-up-token".to_string()),
        bound: None,
        ..lend()
    };
    let rows = [
        (of(Scope::CycleMerge, Port::CodeHostWrites), LEND),
        (of(Scope::CycleMerge, Port::CodeHost), LEND),
        (of(Scope::Cycle, Port::BlueprintWrites), "cycle-issues"),
        (of(Scope::Cycle, Port::TicketWrites), "cycle-issues"),
        (of(Scope::Read, Port::CodeHost), "read"),
        (person, "none"),
        (spec(), "none"),
    ];
    for (n, (ask, word)) in rows.into_iter().enumerate() {
        for refused in REFUSALS {
            let rig = Rig::new(vec![refusal(DENIED, refused), fine()]);
            assert_eq!(rig.send(&ask).expect("an answer").status, DENIED, "{n}");
            assert_eq!(rig.words(), [word], "{n}");
            assert!(rig.lines().is_empty(), "{n}");
        }
        let rig = Rig::new(vec![refusal(DENIED, "permissions"), fine(), fine()]);
        rig.send(&lend()).expect("an answer");
        rig.send(&ask).expect("an answer");
        assert_eq!(rig.words(), [LEND, SESSION, word], "{n}");
    }
}

/// The header counts from the upstream alone: on the direct path a site that
/// answers it is answered as it came, by one request that carries no word.
#[test]
fn on_the_direct_path_the_header_means_nothing() {
    for word in REFUSALS {
        let f = fake(A, vec![refusal(DENIED, word), fine()]);
        let url = "https://upstream.test/items".parse().expect("a URL");
        let resolved = vec![(NAME.to_string(), vec![IpAddr::V4(HERE)])];
        let ask = lend();
        let mut wire = direct_road(f.port);
        assert!(!wire.upstream());
        let got = wire
            .send(&Outgoing {
                origin: "api",
                method: "GET",
                url: &url,
                headers: &[],
                credential: None,
                body: None,
                deadline: Instant::now() + Duration::from_secs(10),
                answer: 1 << 20,
                class: Credential::None,
                call: "code-host.change",
                until: SystemTime::now() + Duration::from_secs(10),
                request: None,
                bound: ask.bound.as_deref(),
                narrower: ask.narrower.as_deref(),
                resolved: &resolved,
            })
            .expect("the site's answer");
        assert_eq!(got.status, DENIED);
        assert_eq!(f.accepts(), 1);
        let saw = String::from_utf8_lossy(&f.plain()).to_lowercase();
        assert!(!saw.contains("tehas-scope"), "{saw}");
    }
}

/// A file read into the caller's writer goes again the same way, and the
/// writer holds the second answer's bytes alone.
#[test]
fn a_sinks_refused_word_goes_once_more_too() {
    let rig = Rig::new(vec![refusal(DENIED, "permissions"), fine(), fine()]);
    let mut into = Vec::new();
    for _ in 0..2 {
        let got = sink_into(&mut rig.up.clone(), &lend(), 1 << 10, &mut into);
        assert_eq!(got.expect("an answer").status, FINE);
    }
    assert_eq!(into, b"finefine");
    assert_eq!(rig.words(), [LEND, SESSION, SESSION]);
}
