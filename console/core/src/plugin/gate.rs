//! What a gate makes of its plugin's run
//! (docs/specs/2026-11-25-plugins-operator-floating.md, part 1.2; decisions
//! 30 and 32): no answer is never `allow`. An operator that is down, that
//! stopped during the run or answered late, a run that never started, passed
//! a limit or failed, and an answer that is not a gate answer of this api
//! all hold the act, whatever the grant's policy. Only an answer that came
//! back allows, and only when it says `allow`.

use crate::text::disarm;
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
                Some(format!("plugin {plugin} refused: {}", disarm(why.as_str())))
            }
            Gated::Unavailable(no) => Some(format!("plugin {plugin} unavailable: {}", no.reason())),
        }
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
    if bytes.len() > ANSWER_MAX {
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
