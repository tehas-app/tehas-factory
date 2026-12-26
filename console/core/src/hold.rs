//! The one report type of `live/dispatch.json`: the keys of the file and the
//! words its `why` takes. The dispatcher's poll writes the file through
//! [`Report`]; the health page, the analytics sampler and the poll's own read
//! of the last report name its fields by the constants here, so a key or a
//! word is added in one place.
//!
//! The words each name one reason a poll starts nothing, and the `hold` says
//! it in a line. A report with no hold has no why, and `written` writes the
//! empty string for it: every reader of the file asks `jq -r .why` and a key
//! that is missing would answer null where an empty word is expected.
//!
//! The time is the poll's, not the report's: [`KEY_TIME`] is named here
//! because a reader looks the field up, and `written` writes it only when
//! the poll stamps one, so the fixtures of the dispatcher stay byte-for-byte
//! the same for two polls that decide the same thing.

use crate::loose;
use serde::{Deserialize, Deserializer, Serialize};

/// `why`: the one word of the hold, empty when nothing holds.
pub const KEY_WHY: &str = "why";
/// `hold`: the line that says the reason in full.
pub const KEY_HOLD: &str = "hold";
/// `count`: the cycles running when the poll decided.
pub const KEY_COUNT: &str = "count";
/// `room`: how many more containers the slice's ceilings fit.
pub const KEY_ROOM: &str = "room";
/// `committed`: the bytes the slice's children have been promised.
pub const KEY_COMMITTED: &str = "committed";
/// `max`: the slice's memory max in bytes.
pub const KEY_MAX: &str = "max";
/// `reserve`: what one cycle's container is given, as the setting writes it.
pub const KEY_RESERVE: &str = "reserve";
/// `free`: the slots the poll found free of its own ceiling.
pub const KEY_FREE: &str = "free";
/// `awaitRoom`: room left under the cap on unreviewed work.
pub const KEY_AWAIT_ROOM: &str = "awaitRoom";
/// `limitRoom`: room left under the limit of `tehas limit`.
pub const KEY_LIMIT_ROOM: &str = "limitRoom";
/// `refreshRoom`: slots free in the refresh lane.
pub const KEY_REFRESH_ROOM: &str = "refreshRoom";
/// `maxCycles`: TEHAS_MAX_CYCLES as the poll read it.
pub const KEY_MAX_CYCLES: &str = "maxCycles";
/// `sliceContainers`: TEHAS_SLICE_CONTAINERS as the poll read it.
pub const KEY_SLICE_CONTAINERS: &str = "sliceContainers";
/// `ceilingBytes`: one container's memory ceiling in bytes, the slice's
/// memory over TEHAS_SLICE_CONTAINERS in whole MiB; left out when the slice
/// could not be used.
pub const KEY_CEILING_BYTES: &str = "ceilingBytes";
/// `endpoint`: which model endpoint the subagent provider is on. The mesh
/// read (`tehas-mesh-feed`) asks only that endpoint for the factory's draw.
pub const KEY_ENDPOINT: &str = "endpoint";
/// `time`: the poll's own stamp, added when the file is written.
pub const KEY_TIME: &str = "time";
/// `held`: the ready issues the poll held one by one, left out when none.
pub const KEY_HELD: &str = "held";

/// `held[].why` of an issue held because its last cycle parked and its body
/// has not changed since.
pub const HELD_PARKED: &str = "parked";

/// `held[].why` of an issue a plugin's gate holds for want of an answer
/// from the door (`plugin::gate`).
pub const HELD_GATE: &str = "gate";

/// `held[].why` of an issue where a comment that would have answered or
/// released it does not count, since its account is not the one on record.
pub const HELD_ACCOUNT: &str = "account";

/// `held[].why` of an issue that waits for a ticket this factory cannot see.
pub const HELD_UNSEEN: &str = "unseen-ticket";

/// The `text` and the `clear` of a hold of [`HELD_UNSEEN`]: how many such
/// tickets, never which, for nothing more is known of them. None for none.
pub fn unseen(tickets: u64) -> Option<(String, &'static str)> {
    match tickets {
        0 => None,
        1 => Some((
            "it waits for a ticket that this factory cannot see".to_string(),
            "somebody who can see it closes it or takes the link away",
        )),
        n => Some((
            format!("it waits for {n} tickets that this factory cannot see"),
            "somebody who can see them closes them or takes the links away",
        )),
    }
}

/// What a person does to release a park's hold: the `clear` of a hold of
/// [`HELD_PARKED`].
pub const HELD_PARKED_CLEAR: &str =
    "edit the body, or reply to the park comment with the word of one of its retries";
/// The `clear` of a park's hold that offered no retry.
pub const HELD_PARKED_EDIT: &str = "edit the body, or split the issue with `tehas:plan`";
/// The most characters `held[].text` keeps: it quotes a park's reason.
pub const HELD_TEXT_MAX: usize = 200;

/// One ready issue the poll held on its own, whatever room there was. It is
/// written as the file holds it: issue, why, text, clear.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Held {
    pub issue: u64,
    /// One word for the reason, such as [`HELD_PARKED`].
    pub why: &'static str,
    /// The reason for a person, one line.
    pub text: String,
    /// What a person does to release it.
    pub clear: String,
}

impl Held {
    /// An entry of the file back, None for one that is not the four keys of
    /// their types: a reader drops it rather than guess.
    pub fn parse<'de, D: Deserializer<'de>>(entry: D) -> Option<(u64, String, String, String)> {
        let e: Entry = loose::object(entry).ok()?;
        (e.issue > 0).then_some((e.issue, e.why, e.text, e.clear))
    }
}

/// A held entry as the file holds it: the four keys, each of its type. A
/// key of another type, or one that is missing, is no entry; other keys are
/// not read.
#[derive(Deserialize)]
struct Entry {
    issue: u64,
    why: String,
    text: String,
    clear: String,
}

/// The reason a poll starts nothing, as `why` writes it. A word is stable
/// once the manual names it: a person reads it in `tehas status` and in the
/// health file, and a grep of a host's history is worth the extra arm here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// The slice could not be read or used: nothing is known about room.
    Slice,
    /// The slice's use, or the open pull requests, could not be read.
    Unreadable,
    /// No model endpoint answered.
    Resources,
    /// The disk is below the floor, or its free space could not be read.
    Disk,
    /// The limit of `tehas limit` holds.
    Limit,
    /// The branch's check is red at its head commit.
    Red,
    /// The branch's check finished and none of its runs says it passed.
    UnknownGate,
    /// Every slot of the ceiling is taken by a running cycle.
    Count,
    /// The cap on unreviewed work holds.
    Awaiting,
    /// The slice has no room for another container.
    Room,
    /// The slice is under memory pressure.
    Pressure,
    /// The containers' ceilings fill the slice, so no more fit.
    Full,
    /// The refresh lane keeps the room the slice would otherwise give.
    Lane,
}

impl Why {
    /// The thirteen words, in the order of the reasons a poll meets them.
    pub const ALL: [Why; 13] = [
        Why::Slice,
        Why::Unreadable,
        Why::Resources,
        Why::Disk,
        Why::Limit,
        Why::Red,
        Why::UnknownGate,
        Why::Count,
        Why::Awaiting,
        Why::Room,
        Why::Pressure,
        Why::Full,
        Why::Lane,
    ];

    /// The word `why` holds.
    pub fn as_str(self) -> &'static str {
        match self {
            Why::Slice => "slice",
            Why::Unreadable => "unreadable",
            Why::Resources => "resources",
            Why::Disk => "disk",
            Why::Limit => "limit",
            Why::Red => "red",
            Why::UnknownGate => "unknown-gate",
            Why::Count => "count",
            Why::Awaiting => "awaiting",
            Why::Room => "room",
            Why::Pressure => "pressure",
            Why::Full => "full",
            Why::Lane => "lane",
        }
    }

    /// The word back, or None for anything that is not one of them: a word a
    /// reader does not know is no reason, and the reader keeps its own copy
    /// of what a report of the future might say.
    pub fn parse(word: &str) -> Option<Why> {
        Why::ALL.into_iter().find(|w| w.as_str() == word)
    }
}

/// The report of one poll: what held it, and the numbers it decided by. The
/// fields the poll may not know are Options, and `written` leaves them out
/// rather than write a null, so a reader asks whether a key is there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    /// The reason nothing starts; None when cycles may start.
    pub why: Option<Why>,
    /// The line of that reason, empty when nothing holds.
    pub hold: String,
    /// The cycles running when the poll decided.
    pub count: i64,
    /// The containers the slice's ceilings fit, from its memory.
    pub room: u64,
    /// The bytes the slice's children have been promised.
    pub committed: u64,
    /// The slice's memory max in bytes.
    pub max: u64,
    /// What one cycle's container is given, as the setting writes it.
    pub reserve: String,
    /// The slots free of the poll's own ceiling.
    pub free: i64,
    /// Room left under the cap on unreviewed work; `written` writes null.
    pub await_room: Option<i64>,
    /// Room left under the limit; left out when the limit did not answer.
    pub limit_room: Option<i64>,
    /// Slots free in the refresh lane; left out when the lane is not used.
    pub refresh_room: Option<i64>,
    /// The endpoint the subagent provider is on; left out when none answered.
    pub endpoint: Option<String>,
    /// The ready issues held one by one; left out of the file when none.
    pub held: Vec<Held>,
    /// TEHAS_MAX_CYCLES; left out when the poll did not say.
    pub max_cycles: Option<i64>,
    /// TEHAS_SLICE_CONTAINERS; left out when the poll did not say.
    pub slice_containers: Option<u64>,
    /// One container's ceiling in MiB, written in bytes; left out when the
    /// slice was not usable.
    pub ceiling_mb: Option<u64>,
}

impl Report {
    /// The report as the file holds it: every key of a poll that got this
    /// far, the optional ones only when the poll knew them, and the poll's
    /// own `time` when it stamps one.
    pub fn written<'a>(&'a self, time: Option<&'a str>) -> Written<'a> {
        Written {
            why: self.why.map_or("", |w| w.as_str()),
            hold: &self.hold,
            count: self.count,
            room: self.room,
            committed: self.committed,
            max: self.max,
            reserve: &self.reserve,
            free: self.free,
            await_room: self.await_room,
            limit_room: self.limit_room,
            refresh_room: self.refresh_room,
            endpoint: self.endpoint.as_deref(),
            time,
            held: &self.held,
            max_cycles: self.max_cycles,
            slice_containers: self.slice_containers,
            ceiling_bytes: self.ceiling_mb.map(crate::slice::bytes_of_mib),
        }
    }
}

/// A [`Report`] as `live/dispatch.json` holds it, under the `KEY_` names.
/// `awaitRoom` is null when the poll did not know it; the other keys a poll
/// may not know are left out.
#[derive(Debug, Serialize)]
pub struct Written<'a> {
    why: &'static str,
    hold: &'a str,
    count: i64,
    room: u64,
    committed: u64,
    max: u64,
    reserve: &'a str,
    free: i64,
    #[serde(rename = "awaitRoom")]
    await_room: Option<i64>,
    #[serde(rename = "limitRoom", skip_serializing_if = "Option::is_none")]
    limit_room: Option<i64>,
    #[serde(rename = "refreshRoom", skip_serializing_if = "Option::is_none")]
    refresh_room: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    endpoint: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    time: Option<&'a str>,
    #[serde(skip_serializing_if = "none_held")]
    held: &'a [Held],
    #[serde(rename = "maxCycles", skip_serializing_if = "Option::is_none")]
    max_cycles: Option<i64>,
    #[serde(rename = "sliceContainers", skip_serializing_if = "Option::is_none")]
    slice_containers: Option<u64>,
    #[serde(rename = "ceilingBytes", skip_serializing_if = "Option::is_none")]
    ceiling_bytes: Option<u64>,
}

/// Whether the poll held no issue one by one: then `held` is left out.
fn none_held(held: &&[Held]) -> bool {
    held.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn every_word_is_a_distinct_lowercase_word() {
        let words: Vec<&str> = Why::ALL.iter().map(|w| w.as_str()).collect();
        assert_eq!(words.len(), Why::ALL.len());
        let mut sorted = words.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), words.len(), "{words:?}");
        for w in words {
            assert!(!w.is_empty() && w.len() <= 40, "{w}");
            assert!(
                w.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'),
                "{w}"
            );
        }
    }

    #[test]
    fn parse_inverts_as_str() {
        for w in Why::ALL {
            assert_eq!(Why::parse(w.as_str()), Some(w), "{w:?}");
        }
        for not in [
            "",
            "Slice",
            "unknown_gate",
            "unknow-gate",
            "lane ",
            " lane",
            "resource",
            "limit-ed",
        ] {
            assert_eq!(Why::parse(not), None, "{not:?}");
        }
    }

    #[test]
    fn the_words_the_readers_name_are_there() {
        // `resources` is the word the status page reads to tell a hold of the
        // models from any other; `endpoint` is the key the mesh read asks
        // about. Both are named by a reader outside the dispatcher, so a
        // rename that dropped either would be a silent break.
        assert_eq!(Why::parse("resources"), Some(Why::Resources));
        assert_eq!(Why::Resources.as_str(), "resources");
        assert_eq!(KEY_ENDPOINT, "endpoint");
        assert_eq!(KEY_WHY, "why");
        assert_eq!(KEY_TIME, "time");
    }

    /// The bytes of live/dispatch.json as the poll writes them: the report,
    /// stamped with the poll's time when it has one.
    fn written(r: &Report, time: Option<&str>) -> String {
        json!(r.written(time)).to_string()
    }

    fn full() -> Report {
        Report {
            why: Some(Why::Lane),
            hold: "holding: the \"refresh\" lane\tkeeps its room".into(),
            count: -1,
            room: 3,
            committed: 1024,
            max: u64::MAX,
            reserve: "2g".into(),
            free: 0,
            await_room: Some(-2),
            limit_room: Some(0),
            refresh_room: Some(1),
            endpoint: Some("backup".into()),
            held: vec![
                Held {
                    issue: 7,
                    why: HELD_PARKED,
                    text: "parked on `gate`".into(),
                    clear: HELD_PARKED_CLEAR.into(),
                },
                Held {
                    issue: 9,
                    why: HELD_PARKED,
                    text: "\u{e9}t\u{e9}".into(),
                    clear: "split it".into(),
                },
            ],
            ..Report::default()
        }
    }

    #[test]
    fn the_file_keeps_its_bytes() {
        assert_eq!(
            written(&Report::default(), None),
            "{\"awaitRoom\":null,\"committed\":0,\"count\":0,\"free\":0,\"hold\":\"\",\"max\":0,\"reserve\":\"\",\"room\":0,\"why\":\"\"}"
        );
        assert_eq!(
            written(&Report::default(), Some("2026-12-01T10:00:00Z")),
            "{\"awaitRoom\":null,\"committed\":0,\"count\":0,\"free\":0,\"hold\":\"\",\"max\":0,\"reserve\":\"\",\"room\":0,\"time\":\"2026-12-01T10:00:00Z\",\"why\":\"\"}"
        );
        assert_eq!(written(&full(), None), "{\"awaitRoom\":-2,\"committed\":1024,\"count\":-1,\"endpoint\":\"backup\",\"free\":0,\"held\":[{\"clear\":\"edit the body, or reply to the park comment with the word of one of its retries\",\"issue\":7,\"text\":\"parked on `gate`\",\"why\":\"parked\"},{\"clear\":\"split it\",\"issue\":9,\"text\":\"été\",\"why\":\"parked\"}],\"hold\":\"holding: the \\\"refresh\\\" lane\\tkeeps its room\",\"limitRoom\":0,\"max\":18446744073709551615,\"refreshRoom\":1,\"reserve\":\"2g\",\"room\":3,\"why\":\"lane\"}");
        assert_eq!(written(&full(), Some("2026-12-01T10:00:00Z")), "{\"awaitRoom\":-2,\"committed\":1024,\"count\":-1,\"endpoint\":\"backup\",\"free\":0,\"held\":[{\"clear\":\"edit the body, or reply to the park comment with the word of one of its retries\",\"issue\":7,\"text\":\"parked on `gate`\",\"why\":\"parked\"},{\"clear\":\"split it\",\"issue\":9,\"text\":\"été\",\"why\":\"parked\"}],\"hold\":\"holding: the \\\"refresh\\\" lane\\tkeeps its room\",\"limitRoom\":0,\"max\":18446744073709551615,\"refreshRoom\":1,\"reserve\":\"2g\",\"room\":3,\"time\":\"2026-12-01T10:00:00Z\",\"why\":\"lane\"}");
    }

    #[test]
    fn a_held_entry_is_read_only_of_its_four_keys() {
        // A held entry as the reader of the answer takes it: the issue, or None.
        let entry = |v: &serde_json::Value| Held::parse(v).map(|h| h.0);
        let ok = json!({"issue": 7, "why": "parked", "text": "t", "clear": "c", "more": [1]});
        assert_eq!(entry(&ok), Some(7));
        for bad in [
            json!(null),
            json!([7, "parked", "t", "c"]),
            json!({"issue": 7.0, "why": "parked", "text": "t", "clear": "c"}),
            json!({"issue": -1, "why": "parked", "text": "t", "clear": "c"}),
            json!({"issue": "7", "why": "parked", "text": "t", "clear": "c"}),
            json!({"issue": 7, "why": null, "text": "t", "clear": "c"}),
            json!({"issue": 7, "text": "t", "clear": "c"}),
            json!({"issue": 0, "why": "parked", "text": "t", "clear": "c"}),
            json!({"issue": true, "why": "parked", "text": "t", "clear": "c"}),
            json!({"issue": 7, "why": "parked", "text": "t", "clear": null}),
            json!({"issue": 7, "why": "parked", "text": ["t"], "clear": "c"}),
            json!("7"),
        ] {
            assert_eq!(entry(&bad), None, "{bad}");
        }
    }

    #[test]
    fn a_report_with_no_why_writes_the_empty_word() {
        let v = json!(Report::default().written(None));
        assert_eq!(v[KEY_WHY], json!(""));
        assert_eq!(v[KEY_HOLD], json!(""));
        assert_eq!(v[KEY_AWAIT_ROOM], json!(null));
        // Keys the poll did not know are not in the file at all.
        for k in [
            KEY_LIMIT_ROOM,
            KEY_REFRESH_ROOM,
            KEY_ENDPOINT,
            KEY_TIME,
            KEY_HELD,
            KEY_MAX_CYCLES,
            KEY_SLICE_CONTAINERS,
            KEY_CEILING_BYTES,
        ] {
            assert!(v.get(k).is_none(), "{k}");
        }
    }

    #[test]
    fn a_full_report_writes_every_key() {
        let r = Report {
            why: Some(Why::Count),
            hold: "holding: 2 cycles are running (limit 2)".into(),
            count: 2,
            room: 3,
            committed: 1024,
            max: 2048,
            reserve: "2g".into(),
            free: 0,
            await_room: Some(1),
            limit_room: Some(0),
            refresh_room: Some(1),
            endpoint: Some("backup".into()),
            held: vec![Held {
                issue: 7,
                why: HELD_PARKED,
                text: "its last cycle parked on `gate` and the body has not changed since".into(),
                clear: "edit the body, or reply to the park comment with the word of one of its retries".into(),
            }],
            max_cycles: Some(2),
            slice_containers: Some(4),
            ceiling_mb: Some(6144),
        };
        let v = json!(r.written(None));
        assert_eq!(v[KEY_MAX_CYCLES], json!(2));
        assert_eq!(v[KEY_SLICE_CONTAINERS], json!(4));
        assert_eq!(v[KEY_CEILING_BYTES], json!(6144_u64 * 1024 * 1024));
        assert_eq!(v[KEY_WHY], json!("count"));
        assert_eq!(v[KEY_COUNT], json!(2));
        assert_eq!(v[KEY_ROOM], json!(3));
        assert_eq!(v[KEY_COMMITTED], json!(1024));
        assert_eq!(v[KEY_MAX], json!(2048));
        assert_eq!(v[KEY_RESERVE], json!("2g"));
        assert_eq!(v[KEY_FREE], json!(0));
        assert_eq!(v[KEY_AWAIT_ROOM], json!(1));
        assert_eq!(v[KEY_LIMIT_ROOM], json!(0));
        assert_eq!(v[KEY_REFRESH_ROOM], json!(1));
        assert_eq!(v[KEY_ENDPOINT], json!("backup"));
        assert_eq!(
            v[KEY_HELD],
            json!([{"issue": 7, "why": "parked",
                "text": "its last cycle parked on `gate` and the body has not changed since",
                "clear": "edit the body, or reply to the park comment with the word of one of its retries"}])
        );
        assert_eq!(Held::parse(&v[KEY_HELD][0]).map(|h| h.0), Some(7));
        for bad in [
            json!({}),
            json!({"issue": 0, "why": "", "text": "", "clear": ""}),
            json!({"issue": 3, "why": "parked", "text": 1, "clear": ""}),
        ] {
            assert_eq!(Held::parse(&bad), None, "{bad}");
        }
    }
}
