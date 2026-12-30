//! What a gate makes of its plugin's run
//! (docs/specs/2026-11-25-plugins-operator-floating.md, part 1.2; decisions
//! 30 and 32): no answer is never `allow`. An operator that is down, that
//! stopped during the run or answered late, a run that never started, passed
//! a limit or failed, and an answer that is not a gate answer of this api
//! all hold the act, whatever the grant's policy. Only an answer that came
//! back allows, and only when it says `allow`.

use crate::text::{disarm, masked_seen};
use tehas_ports::events::{GateAnswer, Verdict, Why};

/// The most bytes of a run's answer that are read. A whole answer, its why
/// of 140 characters each written as a six byte escape, is under 1 KiB.
const ANSWER_MAX: usize = 4096;

/// Why a gate got no answer from its plugin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoAnswer {
    /// The operator is not running, or would not take the ask.
    Down,
    /// The operator stopped while the run was asked.
    Crashed,
    /// No answer came in the gate's time.
    Late,
    /// Every run slot was taken, so the run did not start.
    Busy,
    /// The run passed its memory, time or fuel limit.
    Trapped,
    /// The run failed on its own: its code trapped or threw, or it did not
    /// link.
    Failed,
    /// The run returned something that is not a gate answer of this api.
    Garbage,
}

impl NoAnswer {
    /// Every way of no answer.
    pub const ALL: [NoAnswer; 7] = [
        NoAnswer::Down,
        NoAnswer::Crashed,
        NoAnswer::Late,
        NoAnswer::Busy,
        NoAnswer::Trapped,
        NoAnswer::Failed,
        NoAnswer::Garbage,
    ];

    /// The reason, for a person.
    pub fn reason(self) -> &'static str {
        match self {
            NoAnswer::Down => "the plugin operator is not running",
            NoAnswer::Crashed => "the plugin operator stopped during the run",
            NoAnswer::Late => "no answer in the gate's time",
            NoAnswer::Busy => "every run slot of the plugin operator is taken",
            NoAnswer::Trapped => "the run passed a limit",
            NoAnswer::Failed => "the run failed",
            NoAnswer::Garbage => "the run's answer is not a gate answer",
        }
    }
}

/// How asking the operator for a gate's answer ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply<'a> {
    /// The run returned these bytes.
    Returned(&'a [u8]),
    /// No answer came.
    NoAnswer(NoAnswer),
}

/// What the gate does with the act.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Gated {
    /// The plugin answered `allow`: the act goes on.
    Allow,
    /// The plugin answered `refuse`: the act is held, for its why.
    Refused(Why),
    /// No answer came: the act is held.
    Unavailable(NoAnswer),
}

impl Gated {
    /// Whether the act is held: for a refusal and for every way of no
    /// answer. The grant's `pass` policy must not read this, or a crash or
    /// a timeout would pass; it reads `refused` alone (part 1.2).
    pub fn holds(&self) -> bool {
        !matches!(self, Gated::Allow)
    }

    /// Whether the plugin's answer came back and refused. This is the only
    /// input the grant's `pass` policy may read: it applies to an answer
    /// that came back, never to no answer, which always holds (part 1.2).
    pub fn refused(&self) -> bool {
        matches!(self, Gated::Refused(_))
    }

    /// The `held[].text` of an act `plugin` holds, None for an allow. It
    /// starts as part 1.2 says, "plugin <name> unavailable", and says why.
    pub fn text(&self, plugin: &str) -> Option<String> {
        match self {
            Gated::Allow => None,
            Gated::Refused(why) => {
                Some(format!("plugin {plugin} refused: {}", shown(why.as_str())))
            }
            Gated::Unavailable(no) => Some(format!("plugin {plugin} unavailable: {}", no.reason())),
        }
    }
}

/// The reason as it is shown. A separator that [`disarm`] takes away parts one
/// value for the mask, and is the edge by which it knows another. So the mask
/// reads the text with the separators and without, and where it hides something
/// in either, nothing of the text is shown.
fn shown(why: &str) -> String {
    let joined = disarm(why);
    if masked_seen(why) == why && masked_seen(&joined) == joined {
        joined.into_owned()
    } else {
        "***".to_string()
    }
}

/// What a gate does on `reply`.
pub fn gated(reply: Reply<'_>) -> Gated {
    let answer = match reply {
        Reply::NoAnswer(no) => return Gated::Unavailable(no),
        Reply::Returned(bytes) => match read(bytes) {
            Some(answer) => answer,
            None => return Gated::Unavailable(NoAnswer::Garbage),
        },
    };
    match (answer.answer, answer.why) {
        (Verdict::Allow, _) => Gated::Allow,
        (Verdict::Refuse, Some(why)) => Gated::Refused(why),
        // A refusal with no why does not read; a word a later api adds
        // is one this copy cannot read.
        _ => Gated::Unavailable(NoAnswer::Garbage),
    }
}

/// `bytes` as a gate answer of this api, by `api/gate-answer.schema.json`.
fn read(bytes: &[u8]) -> Option<GateAnswer> {
    // The derived reader takes a struct's values as a bare list too, and the
    // schema wants an object.
    if bytes.len() > ANSWER_MAX || bytes.trim_ascii_start().first() != Some(&b'{') {
        return None;
    }
    serde_json::from_slice(bytes).ok()
}

/// The issues a gate holds for want of an answer, kept where the hold is
/// decided. A holder that decides to hold an act records the issue the act
/// stands on with [`Held::hold`]: each held issue stands once, in the
/// order first held, and [`Held::issues`] reads them for the crash loop
/// alert to quote. [`crash_loop`] is the one renderer of that alert; the
/// tracker renders nothing itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Held {
    issues: Vec<u64>,
}

impl Held {
    /// Record that a gate holds an act of the issue. An issue already held
    /// stands where it was first held: a second hold records nothing.
    pub fn hold(&mut self, issue: u64) {
        if !self.issues.contains(&issue) {
            self.issues.push(issue);
        }
    }

    /// The held issues, in the order first held: what [`crash_loop`]
    /// quotes.
    pub fn issues(&self) -> &[u64] {
        &self.issues
    }
}

/// One issue the gate holds, as the kept book writes it: the plugin whose
/// answer is wanted and the text the report's held book carries.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HeldEntry {
    pub issue: u64,
    pub plugin: String,
    pub text: String,
    /// The person's mark: a lifted entry stands in the book but names no
    /// hold, until the lift has carried its start and is spent.
    #[serde(default)]
    pub lifted: bool,
}

/// The kept book of the gate: `state/gate-held.json`, `{"held": [...]}`
/// with the entries in the tracker's order — each held issue once, where
/// it was first held.
pub fn book_bytes(entries: &[HeldEntry]) -> Vec<u8> {
    #[derive(serde::Serialize)]
    struct Book<'a> {
        held: &'a [HeldEntry],
    }
    let mut bytes = serde_json::to_vec(&Book { held: entries }).expect("entries always serialize");
    bytes.push(b'\n');
    bytes
}

/// The kept book's bytes back: the tracker rebuilt for the health step and
/// the entries for the report. Anything that does not read — torn bytes, a
/// foreign shape, an entry that is not the fields of their types (the lift
/// mark may stand absent, as every book written before it landed does), or
/// an entry of no real issue — reads as nothing held. A lifted entry stands
/// in the entries but names no hold.
pub fn read_book(bytes: &[u8]) -> (Held, Vec<HeldEntry>) {
    #[derive(serde::Deserialize)]
    struct Entry {
        issue: u64,
        plugin: String,
        text: String,
        #[serde(default)]
        lifted: bool,
    }
    #[derive(serde::Deserialize)]
    struct Book {
        held: Vec<Entry>,
    }
    let Ok(book) = serde_json::from_slice::<Book>(bytes) else {
        return (Held::default(), Vec::new());
    };
    let mut held = Held::default();
    let mut entries: Vec<HeldEntry> = Vec::new();
    for e in book.held {
        if e.issue == 0 || entries.iter().any(|x| x.issue == e.issue) {
            continue;
        }
        if !e.lifted {
            held.hold(e.issue);
        }
        entries.push(HeldEntry {
            issue: e.issue,
            plugin: e.plugin,
            text: e.text,
            lifted: e.lifted,
        });
    }
    (held, entries)
}

/// Record that a gate holds an act of the issue in the kept book: the
/// tracker and the entries together, so a re-asked hold records nothing a
/// second time and the first plugin to name the issue keeps naming it.
pub fn keep(held: &mut Held, entries: &mut Vec<HeldEntry>, issue: u64, plugin: &str, text: &str) {
    if held.issues().contains(&issue) || entries.iter().any(|e| e.issue == issue) {
        return;
    }
    held.hold(issue);
    entries.push(HeldEntry {
        issue,
        plugin: plugin.to_string(),
        text: text.to_string(),
        lifted: false,
    });
}

/// The person lifts the gate's hold of the issue: the entry stands in the
/// book marked lifted, so it names no hold, until the start the lift
/// carried is written and the lift is spent. True when a standing unlifted
/// entry of the issue was marked; false when nothing stood to lift.
pub fn lift(entries: &mut [HeldEntry], issue: u64) -> bool {
    match entries.iter_mut().find(|e| e.issue == issue && !e.lifted) {
        Some(e) => {
            e.lifted = true;
            true
        }
        None => false,
    }
}

/// Spend the lift that carried a start: the lifted entry of the issue goes,
/// so a later no-answer may book the issue again. True when an entry stood
/// lifted and went; false when none stood.
pub fn spend_lifted(entries: &mut Vec<HeldEntry>, issue: u64) -> bool {
    let before = entries.len();
    entries.retain(|e| !(e.lifted && e.issue == issue));
    entries.len() != before
}

/// The kept book of an instance home, read. No file, or none that reads,
/// is nothing held.
pub fn read_book_file(home: &std::path::Path) -> (Held, Vec<HeldEntry>) {
    let file = crate::home::Home::new(home).state(crate::home::State::GateHeld);
    match std::fs::read(&file) {
        Ok(bytes) => read_book(&bytes),
        Err(_) => (Held::default(), Vec::new()),
    }
}

/// The kept book of an instance home, written whole: made at the file's
/// own temp name and renamed into it, so a poll that dies mid-write leaves
/// the book that stood, never half of the new one.
pub fn write_book(home: &std::path::Path, entries: &[HeldEntry]) -> std::io::Result<()> {
    let file = crate::home::Home::new(home).state(crate::home::State::GateHeld);
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::file::write_atomic(
        &file,
        &book_bytes(entries),
        0o644,
        &crate::file::Temp::Unique,
    )
}

/// The alert of the operator's crash loop, for the factory's owners: core
/// runs on, and it names each issue a gate holds for want of an answer,
/// once, in the order first held. The renderer keeps that order: it names
/// an issue where it first stands and never re-sorts what it reads, the
/// way [`Held`] keeps it.
pub fn crash_loop(held: &[u64]) -> String {
    let mut issues: Vec<u64> = Vec::new();
    for issue in held {
        if !issues.contains(issue) {
            issues.push(*issue);
        }
    }
    let held = if issues.is_empty() {
        "No gate holds an issue.".to_string()
    } else {
        let issues: Vec<String> = issues.iter().map(|n| format!("#{n}")).collect();
        format!("Gates hold {} until it is back.", issues.join(", "))
    };
    format!(
        "The plugin operator keeps crashing and is not restarted again. \
         Plugins are unavailable and core runs on. {held}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};

    const PLUGIN: &str = "guard";

    fn returned(json: &str) -> Gated {
        gated(Reply::Returned(json.as_bytes()))
    }

    fn garbage() -> Gated {
        Gated::Unavailable(NoAnswer::Garbage)
    }

    /// Every variant is in `ALL`: a variant added without it does not
    /// compile here.
    #[test]
    fn every_way_of_no_answer_is_listed() {
        for no in NoAnswer::ALL {
            match no {
                NoAnswer::Down
                | NoAnswer::Crashed
                | NoAnswer::Late
                | NoAnswer::Busy
                | NoAnswer::Trapped
                | NoAnswer::Failed
                | NoAnswer::Garbage => {}
            }
        }
        let mut reasons: Vec<&str> = NoAnswer::ALL.iter().map(|n| n.reason()).collect();
        reasons.sort_unstable();
        reasons.dedup();
        assert_eq!(reasons.len(), NoAnswer::ALL.len(), "two ways read alike");
    }

    /// A gate answer is an object. The same values as a bare list, which a
    /// struct's reader takes too, are no answer: the act is held.
    #[test]
    fn a_list_of_the_answers_values_is_no_answer() {
        for list in [
            "[1,\"allow\"]",
            "[1\n,\"allow\"]",
            " [1,\"allow\",\"fine\"]",
        ] {
            assert_eq!(returned(list), garbage(), "{list:?}");
        }
        assert_eq!(returned("[1,\"refuse\",\"no\"]"), garbage());
        let spaced = " \t\r\n{\"api\":1,\"answer\":\"allow\"}";
        assert_eq!(returned(spaced), Gated::Allow, "an object after spaces");
    }

    /// The law of part 1.2: no answer, in any of its ways, holds, and the
    /// held text names the plugin as unavailable and says why.
    #[test]
    fn no_answer_in_any_way_holds() {
        for no in NoAnswer::ALL {
            let gate = gated(Reply::NoAnswer(no));
            assert_eq!(gate, Gated::Unavailable(no), "{no:?}");
            assert!(gate.holds(), "{no:?}");
            assert!(!gate.refused(), "no answer is no refusal: {no:?}");
            assert_eq!(
                gate.text(PLUGIN).as_deref(),
                Some(format!("plugin guard unavailable: {}", no.reason()).as_str()),
                "{no:?}"
            );
        }
    }

    #[test]
    fn an_allow_that_came_back_allows_and_holds_nothing() {
        for v in [
            json!({"api": 1, "answer": "allow"}),
            json!({"api": 1, "answer": "allow", "why": "on time"}),
        ] {
            let gate = returned(&v.to_string());
            assert_eq!(gate, Gated::Allow, "{v}");
            assert!(!gate.holds());
            assert!(!gate.refused());
            assert_eq!(gate.text(PLUGIN), None);
        }
        assert_eq!(
            gated(Reply::Returned(b" {\"answer\":\"allow\",\"api\":1}\n")),
            Gated::Allow
        );
    }

    #[test]
    fn a_refusal_holds_and_says_why() {
        let gate = returned(r#"{"api":1,"answer":"refuse","why":"the disk is full"}"#);
        assert_eq!(gate, Gated::Refused(Why::new("the disk is full").unwrap()));
        assert!(gate.holds());
        assert!(gate.refused());
        assert_eq!(
            gate.text(PLUGIN).as_deref(),
            Some("plugin guard refused: the disk is full")
        );
    }

    /// A refusal's why is the plugin's own text: a marker of any kind in
    /// it is broken, as in every text a host writes of foreign words.
    #[test]
    fn a_refusals_why_is_disarmed() {
        for kind in crate::text::tables::kinds() {
            let why = format!("{} -->", crate::text::tables::opener(kind));
            let answer = json!({"api": 1, "answer": "refuse", "why": why});
            let text = returned(&answer.to_string()).text(PLUGIN).expect("held");
            assert!(!crate::text::has_marker(&text), "{text}");
            assert!(text.starts_with("plugin guard refused: "), "{text}");
        }
    }

    /// A refusal's why is masked before it is disarmed, and one with a hidden value is
    /// not shown.
    #[test]
    fn a_refusals_why_is_masked() {
        let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
        let why = format!("no start with {token} in the file");
        let answer = json!({"api": 1, "answer": "refuse", "why": why});
        let text = returned(&answer.to_string()).text(PLUGIN).expect("held");
        assert!(!text.contains(&token[4..20]), "{text}");
        assert_eq!(text, "plugin guard refused: ***");
        // A separator of lines that disarm takes away keeps no value from the
        // mask, wherever it stands between the letters.
        for c in ['\u{2028}', '\u{2029}'] {
            for at in 1..token.len() {
                let (a, b) = token.split_at(at);
                let why = format!("no start with {a}{c}{b} in the file");
                let answer = json!({"api": 1, "answer": "refuse", "why": why});
                let text = returned(&answer.to_string()).text(PLUGIN).expect("held");
                let joined: String = text.chars().filter(|x| *x != c).collect();
                assert!(!joined.contains(&token[4..20]), "{c:?} at {at}: {text}");
            }
            // Both kinds in one text: nothing of it.
            let (a, b) = token.split_at(16);
            let why = format!("{a}{c}{b}{c}SIGNING_KEY=madeUp0123456789value");
            let answer = json!({"api": 1, "answer": "refuse", "why": why});
            let text = returned(&answer.to_string()).text(PLUGIN).expect("held");
            assert_eq!(text, "plugin guard refused: ***");
            // Nor does it take the edge away by which a setting is known.
            for name in ["SIGNING_KEY", "DB_CREDENTIAL"] {
                let why = format!("it read{c}{name}=madeUp0123456789value{c}and more");
                let answer = json!({"api": 1, "answer": "refuse", "why": why});
                let text = returned(&answer.to_string()).text(PLUGIN).expect("held");
                assert!(!text.contains("madeUp0123"), "{c:?} {name}: {text}");
            }
        }
    }

    /// What the run returns that is not a gate answer of this api holds:
    /// the schema's object is closed, a refusal says why, and a word or a
    /// version this copy does not know does not read.
    #[test]
    fn an_answer_that_is_not_a_gate_answer_holds() {
        let long = "x".repeat(141);
        let values = [
            json!(null),
            json!(true),
            json!(1),
            json!("allow"),
            json!(["allow"]),
            json!({}),
            json!({"answer": "allow"}),
            json!({"api": 1}),
            json!({"api": 2, "answer": "allow"}),
            json!({"api": 0, "answer": "allow"}),
            json!({"api": 1.0, "answer": "allow"}),
            json!({"api": "1", "answer": "allow"}),
            json!({"api": -1, "answer": "allow"}),
            json!({"api": 1, "answer": "Allow"}),
            json!({"api": 1, "answer": "ALLOW"}),
            json!({"api": 1, "answer": "pass"}),
            json!({"api": 1, "answer": "maybe"}),
            json!({"api": 1, "answer": true}),
            json!({"api": 1, "answer": null}),
            json!({"api": 1, "answer": ["allow"]}),
            json!({"api": 1, "answer": "refuse"}),
            json!({"api": 1, "answer": "refuse", "why": ""}),
            json!({"api": 1, "answer": "refuse", "why": long}),
            json!({"api": 1, "answer": "allow", "why": ""}),
            json!({"api": 1, "answer": "allow", "why": long}),
            json!({"api": 1, "answer": "allow", "why": "a\nb"}),
            json!({"api": 1, "answer": "allow", "why": 7}),
            json!({"api": 1, "answer": "allow", "why": null}),
            json!({"api": 1, "answer": "refuse", "why": null}),
            json!({"api": 1, "answer": "allow", "later": true}),
            json!({"api": 1, "answer": "allow", "Answer": "refuse"}),
            json!({"api": 1, "answer": "allow", "data": {"answer": "allow"}}),
        ];
        for v in values {
            assert_eq!(returned(&v.to_string()), garbage(), "{v}");
        }
    }

    #[test]
    fn bytes_that_are_not_one_json_object_hold() {
        let deep = format!("{}{}", "[".repeat(10_000), "]".repeat(10_000));
        let raw: [&[u8]; 14] = [
            b"",
            b" ",
            b"allow",
            b"{",
            b"{\"api\":1,\"answer\":\"allow\"",
            b"{\"api\":1,\"answer\":\"allow\"}{}",
            b"{\"api\":1,\"answer\":\"allow\"} x",
            b"{\"api\":1,\"answer\":\"allow\"}\0",
            b"\xef\xbb\xbf{\"api\":1,\"answer\":\"allow\"}",
            b"{\"api\":1,\"answer\":\"allow\",}",
            b"{'api':1,'answer':'allow'}",
            b"{\"api\":1,\"answer\":\"all\xffow\"}",
            b"{\"api\":1,\"answer\":\"refuse\",\"answer\":\"allow\",\"why\":\"x\"}",
            deep.as_bytes(),
        ];
        for bytes in raw {
            assert_eq!(
                gated(Reply::Returned(bytes)),
                garbage(),
                "{:?}",
                String::from_utf8_lossy(bytes)
            );
        }
    }

    /// An answer is read up to `ANSWER_MAX` bytes and no further, whatever
    /// it says.
    #[test]
    fn an_answer_past_its_bytes_holds() {
        let answer = br#"{"api":1,"answer":"allow"}"#;
        let pad = |len: usize| {
            let mut bytes = answer.to_vec();
            bytes.resize(len, b' ');
            bytes
        };
        assert_eq!(gated(Reply::Returned(&pad(ANSWER_MAX))), Gated::Allow);
        assert_eq!(gated(Reply::Returned(&pad(ANSWER_MAX + 1))), garbage());
        let refusal = json!({"api": 1, "answer": "refuse", "why": "\u{1f600}".repeat(140)});
        let bytes = refusal.to_string();
        assert!(bytes.len() < ANSWER_MAX, "a whole answer fits");
        assert!(matches!(
            gated(Reply::Returned(bytes.as_bytes())),
            Gated::Refused(_)
        ));
    }

    /// The oracle of an allow, written apart from the reader: a closed
    /// object of `api` 1, `answer` "allow" and at most a short why.
    fn is_allow(bytes: &[u8]) -> bool {
        let Ok(Value::Object(o)) = serde_json::from_slice::<Value>(bytes) else {
            return false;
        };
        let why = match o.get("why") {
            None => true,
            Some(Value::String(w)) => crate::text::one_line(w, 140),
            Some(_) => false,
        };
        bytes.len() <= ANSWER_MAX
            && o.keys()
                .all(|k| ["api", "answer", "why"].contains(&k.as_str()))
            && o.get("api").and_then(Value::as_u64) == Some(1)
            && o.get("api").is_some_and(|a| !a.is_f64())
            && o.get("answer") == Some(&json!("allow"))
            && why
    }

    /// Bytes mutated from an allow and a refusal, a byte at a time: each
    /// allows only when the oracle says it is an allow, and every other
    /// holds.
    #[test]
    fn a_mutated_answer_allows_only_when_it_is_an_allow() {
        let seeds: [&[u8]; 2] = [
            br#"{"api":1,"answer":"allow","why":"ok"}"#,
            br#"{"api":1,"answer":"refuse","why":"no"}"#,
        ];
        let alphabet = b"{}[]\":,1 0allowrefusewhyapinul\\\x00\xff-.e";
        let mut seed: u64 = 0x9e37_79b9_7f4a_7c15;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut allowed = 0;
        for _ in 0..20_000 {
            let mut bytes = seeds[(next() % 2) as usize].to_vec();
            for _ in 0..(1 + next() % 3) {
                let at = (next() as usize) % (bytes.len() + 1);
                let byte = alphabet[(next() as usize) % alphabet.len()];
                match next() % 3 {
                    0 if at < bytes.len() => bytes[at] = byte,
                    1 if at < bytes.len() => {
                        bytes.remove(at);
                    }
                    _ => bytes.insert(at, byte),
                }
            }
            let gate = gated(Reply::Returned(&bytes));
            assert_eq!(
                gate == Gated::Allow,
                is_allow(&bytes),
                "{:?}: {gate:?}",
                String::from_utf8_lossy(&bytes)
            );
            allowed += usize::from(gate == Gated::Allow);
        }
        assert!(allowed > 0, "no mutant was an allow: the law tests nothing");
    }

    /// The tracker records a held issue once, in the order first held, and
    /// `crash_loop` quotes what it reads.
    #[test]
    fn a_held_issue_stands_once_in_the_order_first_held() {
        let mut held = Held::default();
        for issue in [40u64, 12, 40, 3, 12] {
            held.hold(issue);
        }
        assert_eq!(held.issues(), &[40, 12, 3]);
        let alert = crash_loop(held.issues());
        assert!(alert.contains("Gates hold #40, #12, #3 until"), "{alert}");
    }

    /// A tracker nothing holds names no issue.
    #[test]
    fn a_tracker_nothing_holds_names_no_issue() {
        let held = Held::default();
        assert!(held.issues().is_empty());
        assert!(crash_loop(held.issues()).ends_with("No gate holds an issue."));
    }

    /// The kept book of the gate: the poll keeps each held issue once, in
    /// the order first held, with the plugin and text that named it where
    /// it was first held; the bytes the writer leaves read back as the
    /// same tracker and the same entries.
    #[test]
    fn the_gate_book_keeps_each_held_issue_once_in_order() {
        let mut held = Held::default();
        let mut entries: Vec<HeldEntry> = Vec::new();
        for (issue, plugin, text) in [
            (
                40u64,
                "guard",
                "plugin guard unavailable: the plugin operator is not running",
            ),
            (
                12,
                "other",
                "plugin other unavailable: no answer in the gate's time",
            ),
            (
                40,
                "latecomer",
                "plugin latecomer refused: too late to name",
            ),
            (
                3,
                "guard",
                "plugin guard unavailable: the plugin operator is not running",
            ),
        ] {
            keep(&mut held, &mut entries, issue, plugin, text);
        }
        assert_eq!(
            held.issues(),
            &[40, 12, 3],
            "each issue once, in the order first held"
        );
        assert_eq!(
            entries.iter().map(|e| e.issue).collect::<Vec<_>>(),
            vec![40, 12, 3],
            "the book's order is the tracker's"
        );
        assert_eq!(
            entries[0].plugin, "guard",
            "the name of the first hold stands"
        );
        assert_eq!(entries[0].text, entries[2].text, "the first text stands");
        let bytes = book_bytes(&entries);
        let (again, back) = read_book(&bytes);
        assert_eq!(again, held, "the book reads back as the same tracker");
        assert_eq!(back, entries, "the book reads back as the same entries");
    }

    /// A book that does not read reads as nothing held: a torn file, a
    /// foreign shape and an entry of no issue all answer the empty
    /// tracker, so a broken book never raises an alert of issues nobody
    /// holds and never loses one the poll will re-book.
    #[test]
    fn a_book_that_does_not_read_reads_as_nothing_held() {
        let torn = "{\"held\": [{\"issue\": 40";
        let shapes: [&[u8]; 6] = [
            b"",
            b"not a book",
            b"[]",
            b"{}",
            br#"{"held": 42}"#,
            torn.as_bytes(),
        ];
        for bytes in shapes {
            let (held, entries) = read_book(bytes);
            assert!(
                held.issues().is_empty(),
                "{bytes:?}: the tracker reads held"
            );
            assert!(entries.is_empty(), "{bytes:?}: entries read of no book");
        }
        // An entry must name a real issue: one of number 0 is no entry.
        let (held, entries) = read_book(br#"{"held": [{"issue": 0, "plugin": "p", "text": "t"}]}"#);
        assert!(
            held.issues().is_empty() && entries.is_empty(),
            "issue 0 is no hold"
        );
    }

    /// The person's lift marks the book: the tracker reads no hold of a
    /// lifted issue, the entry still stands in the book, a re-asked hold
    /// books nothing over it, and once the lift is spent the issue can be
    /// held again.
    #[test]
    fn the_persons_lift_marks_the_entry_and_silences_the_hold() {
        let mut held = Held::default();
        let mut entries = Vec::new();
        keep(
            &mut held,
            &mut entries,
            7,
            "guard",
            "plugin guard unavailable: the plugin operator is not running",
        );
        assert!(lift(&mut entries, 7), "the lift marks the standing entry");
        assert!(!lift(&mut entries, 7), "a second lift marks nothing");
        let bytes = book_bytes(&entries);
        let (again, back) = read_book(&bytes);
        assert!(
            !again.issues().contains(&7),
            "the lifted entry names no hold for the alert to quote"
        );
        assert_eq!(back.len(), 1, "the lifted entry still stands in the book");
        assert!(back[0].lifted, "the book keeps the lift's mark");
        // A re-asked hold of a lifted issue books nothing new.
        let mut reasked = Held::default();
        let mut back = back;
        keep(
            &mut reasked,
            &mut back,
            7,
            "guard",
            "plugin guard unavailable: the plugin operator is not running",
        );
        assert_eq!(back.len(), 1, "the lift is not booked over");
        assert!(back[0].lifted, "its mark stands");
        // Once spent, the issue can be held again.
        assert!(spend_lifted(&mut back, 7), "the carried lift is spent");
        assert!(back.is_empty(), "the spent lift leaves nothing");
        keep(
            &mut reasked,
            &mut back,
            7,
            "guard",
            "plugin guard unavailable: the plugin operator is not running",
        );
        assert_eq!(reasked.issues(), &[7], "a fresh hold books after the spend");
    }

    /// Spending the lift of one issue takes that entry alone: the lift of
    /// another issue still stands, and so does a hold nobody lifted.
    #[test]
    fn spending_a_lift_leaves_every_other_entry() {
        let mut held = Held::default();
        let mut entries = Vec::new();
        for issue in [7, 8, 9] {
            keep(&mut held, &mut entries, issue, "guard", "no answer");
        }
        assert!(lift(&mut entries, 7) && lift(&mut entries, 8));
        assert!(!spend_lifted(&mut entries, 9), "a standing hold is no lift");
        assert!(spend_lifted(&mut entries, 7));
        let left: Vec<_> = entries.iter().map(|e| (e.issue, e.lifted)).collect();
        assert_eq!(left, [(8, true), (9, false)]);
    }

    #[test]
    fn the_crash_loop_alert_names_each_held_issue_once_in_order() {
        let alert = crash_loop(&[40, 12, 40, 3]);
        assert!(alert.contains("Gates hold #40, #12, #3 until"), "{alert}");
        assert!(alert.contains("core runs on"), "{alert}");
        assert!(alert.starts_with("The plugin operator keeps crashing"));
        let none = crash_loop(&[]);
        assert!(none.ends_with("No gate holds an issue."), "{none}");
        assert!(!none.contains('#'), "{none}");
    }
}
