//! comments.json: the comments a retry is given, made from the approval record
//! and never fetched again, in the format of trail-openers/pi-rukas#2020. The
//! dispatcher chose them at the tick (console/dispatch/src/apply/start.rs):
//! allowed accounts that may write, up to the tick, not edited after it, not
//! the bot's. This takes from the record only what fits that shape, and only
//! for the start that may carry it: a comments retry's comments, the task of
//! a refresh.

use regex::Regex;
use serde_json::{json, Map, Value};
use std::sync::LazyLock;

/// Each item's text, in characters, and the whole blob, in bytes.
pub const CUT_ITEM: usize = 4000;
pub const BLOB_MAX: usize = 64 * 1024;
pub const FILE: &str = "comments.json";

static AT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[0-9T:.Z-]+\z").unwrap());
static BY: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z0-9-]+(\[bot\])?\z").unwrap());
/// A record written before #1492 names a comment `pr-comment:<id>`.
static OLD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^pr-comment:([0-9]{1,20})\z").unwrap());

/// The blob, and what it holds.
#[derive(Debug, PartialEq)]
pub struct Blob {
    pub text: String,
    pub bytes: usize,
    pub sha256: String,
    pub count: usize,
    pub dropped: usize,
}

fn is(v: &Value, re: &Regex) -> bool {
    v.as_str().is_some_and(|s| re.is_match(s))
}

fn cut(text: &str) -> String {
    text.replace('\r', "").chars().take(CUT_ITEM).collect()
}

/// One entry of the record as an item of the blob, or None when it is of no
/// shape this start may be given.
fn item(e: &Value, how: &str, issue: u64, repo: &str) -> Option<Value> {
    let (by, at, text) = (e.get("by")?, e.get("at")?, e.get("text")?.as_str()?);
    let source = e.get("source")?.as_str()?;
    let mut m = Map::new();
    if source == "refresh" {
        // The dispatcher's own words, on a refresh only.
        if how != "refresh" || !is(at, &AT) {
            return None;
        }
        m.insert("source".into(), json!("refresh"));
        m.insert("id".into(), json!(0));
        m.insert("by".into(), json!("tehas"));
        m.insert("at".into(), at.clone());
        m.insert(
            "url".into(),
            json!(format!("https://github.com/{repo}/issues/{issue}")),
        );
        m.insert("text".into(), json!(cut(text)));
        return Some(Value::Object(m));
    }
    if !is(by, &BY) || !is(at, &AT) {
        return None;
    }
    if let Some(c) = OLD.captures(source) {
        let id: u64 = c[1].parse().ok()?;
        if !matches!(how, "answer" | "reply") {
            return None;
        }
        // GitHub keeps a pull request's conversation comment as an issue
        // comment, and the old record names no pull request.
        m.insert("source".into(), json!("issue-comment"));
        m.insert("id".into(), json!(id));
        m.insert("by".into(), by.clone());
        m.insert("at".into(), at.clone());
        m.insert(
            "url".into(),
            json!(tehas_core::forge::issue_comment_url(repo, id)),
        );
        m.insert("text".into(), json!(cut(text)));
        return Some(Value::Object(m));
    }
    // The shape of #1492, written for a comments retry alone.
    let on_pr = match source {
        "issue-comment" => false,
        "pr-comment" | "review" | "review-comment" => true,
        _ => return None,
    };
    if !matches!(how, "answer" | "reply") {
        return None;
    }
    let id = e.get("id").filter(|i| i.is_u64())?;
    let url = e.get("url").filter(|u| u.is_string())?;
    m.insert("source".into(), json!(source));
    m.insert("id".into(), id.clone());
    if on_pr {
        m.insert("pr".into(), e.get("pr").filter(|p| p.is_u64())?.clone());
    }
    if source == "review-comment" {
        if let Some(p) = e.get("path").filter(|p| p.is_string()) {
            m.insert("path".into(), p.clone());
        }
        if let Some(l) = e.get("line").filter(|l| l.is_u64()) {
            m.insert("line".into(), l.clone());
        }
    }
    m.insert("by".into(), by.clone());
    m.insert("at".into(), at.clone());
    m.insert("url".into(), url.clone());
    m.insert("text".into(), json!(cut(text)));
    Some(Value::Object(m))
}

/// The blob of an approval record, or None when it gives nothing. Items are
/// oldest first; past `BLOB_MAX` the oldest are dropped and counted.
pub fn blob(record: &Value, issue: u64, repo: &str) -> Option<Blob> {
    let how = record.get("how").and_then(Value::as_str).unwrap_or("");
    let mut items: Vec<Value> = Vec::new();
    for e in record
        .get("retry_context")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(i) = item(e, how, issue, repo) else {
            continue;
        };
        if i["source"] == "refresh" && items.iter().any(|x| x["source"] == "refresh") {
            continue;
        }
        items.push(i);
    }
    if items.is_empty() {
        return None;
    }
    items.sort_by(|a, b| a["at"].as_str().cmp(&b["at"].as_str()));
    let until = record.get("at").cloned().unwrap_or(Value::Null);
    let mut dropped = 0;
    loop {
        let mut v = json!({"version": 1, "issue": issue, "until": until, "items": items});
        if dropped > 0 {
            v["dropped"] = json!(dropped);
        }
        let text = v.to_string();
        if text.len() <= BLOB_MAX || items.is_empty() {
            if items.is_empty() {
                return None;
            }
            let sha256 = tehas_core::sum::sha256_hex(text.as_bytes());
            return Some(Blob {
                bytes: text.len(),
                sha256,
                count: items.len(),
                dropped,
                text,
            });
        }
        items.remove(0);
        dropped += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The runner's `parseItem` (pi-rukas v0.16.0,
    /// extension/src/work-driver-issue-comments.ts): an item it would drop
    /// without a word fails here instead.
    mod runner {
        use regex::Regex;
        use serde_json::Value;
        use std::sync::LazyLock;

        static ISO: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(\.[0-9]+)?Z\z")
                .unwrap()
        });
        static LOGIN: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,38}(\[bot\])?\z").unwrap());
        static URL: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^https://[A-Za-z0-9._~%/?&=+:#-]{1,300}\z").unwrap());
        static FILE_PATH: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"^[^`\p{Cc}]{1,300}\z").unwrap());

        const COMMON: [&str; 6] = ["source", "id", "by", "at", "url", "text"];

        /// The keys beyond the common six, required and optional.
        fn spec(source: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
            Some(match source {
                "issue-comment" => (&[], &[]),
                "pr-comment" | "review" => (&["pr"], &[]),
                "review-comment" => (&["pr", "path"], &["line"]),
                "fixer" | "refresh" => (&[], &["pr"]),
                _ => return None,
            })
        }

        /// The items of a blob's text that the runner drops, each as JSON.
        /// A blob it rejects whole, as `readBlob` does, gives one entry that
        /// says so.
        pub fn drops(blob: &str, issue: u64) -> Vec<String> {
            let v: Value = serde_json::from_str(blob).unwrap();
            if v["version"] != 1 || !v["items"].is_array() {
                return vec!["the whole blob: bad-blob".into()];
            }
            if !v["until"].as_str().is_some_and(|s| ISO.is_match(s)) {
                return vec!["the whole blob: bad-blob".into()];
            }
            if v["issue"] != issue {
                return vec!["the whole blob: issue-mismatch".into()];
            }
            let pos_int = |v: &Value| v.as_u64().is_some_and(|n| n > 0 && n < 1 << 53);
            let is = |v: Option<&Value>, re: &Regex| {
                v.and_then(Value::as_str).is_some_and(|s| re.is_match(s))
            };
            let keeps = |item: &Value| {
                let Some(o) = item.as_object() else {
                    return false;
                };
                let Some((need, may)) = o.get("source").and_then(Value::as_str).and_then(spec)
                else {
                    return false;
                };
                let allowed =
                    |k: &str| COMMON.contains(&k) || need.contains(&k) || may.contains(&k);
                if o.keys().any(|k| !allowed(k)) {
                    return false;
                }
                if COMMON.iter().chain(need).any(|k| !o.contains_key(*k)) {
                    return false;
                }
                pos_int(&o["id"])
                    && o["text"].is_string()
                    && is(o.get("by"), &LOGIN)
                    && is(o.get("at"), &ISO)
                    && is(o.get("url"), &URL)
                    && o.get("pr").is_none_or(pos_int)
                    && o.get("path").is_none_or(|p| is(Some(p), &FILE_PATH))
                    && o.get("line").is_none_or(pos_int)
            };
            v["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|i| !keeps(i))
                .map(Value::to_string)
                .collect()
        }
    }

    fn said(source: &str, id: u64, at: &str, text: &str) -> Value {
        json!({"source": source, "id": id, "by": "alice", "at": at,
            "url": format!("https://github.com/acme/widget/issues/42#issuecomment-{id}"), "text": text})
    }

    const ISSUE: u64 = 42;

    fn of(how: &str, ctx: Value) -> Option<Blob> {
        blob(
            &json!({"how": how, "at": "2026-11-04T10:12:00Z", "retry_context": ctx}),
            ISSUE,
            "acme/widget",
        )
    }

    /// The blob's items, when the runner keeps each one.
    fn items(b: &Blob) -> Vec<Value> {
        let dropped = runner::drops(&b.text, ISSUE);
        assert!(dropped.is_empty(), "the runner drops {dropped:?}");
        let v: Value = serde_json::from_str(&b.text).unwrap();
        v["items"].as_array().unwrap().clone()
    }

    #[test]
    fn a_comments_retry_gives_each_source_oldest_first_in_the_format_of_the_runner() {
        let mut inline = said("review-comment", 126, "2026-11-03T09:03:00Z", "line");
        inline["pr"] = json!(57);
        inline["path"] = json!("src/x.rs");
        inline["line"] = json!(88);
        let mut review = said("review", 125, "2026-11-03T09:02:00Z", "rev");
        review["pr"] = json!(57);
        let mut talk = said("pr-comment", 124, "2026-11-03T09:01:00Z", "talk\r\nmore");
        talk["pr"] = json!(57);
        let b = of(
            "reply",
            json!([
                inline,
                said("issue-comment", 123, "2026-11-03T09:00:00Z", "one"),
                review,
                talk
            ]),
        )
        .unwrap();
        let v: Value = serde_json::from_str(&b.text).unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!(v["issue"], 42);
        assert_eq!(v["until"], "2026-11-04T10:12:00Z");
        assert!(v.get("dropped").is_none());
        let got = items(&b);
        assert_eq!(
            got[0],
            json!({"source": "issue-comment", "id": 123, "by": "alice", "at": "2026-11-03T09:00:00Z",
                "url": "https://github.com/acme/widget/issues/42#issuecomment-123", "text": "one"})
        );
        assert_eq!(got[1]["text"], "talk\nmore");
        assert_eq!(got[1]["pr"], 57);
        assert_eq!(got[2]["source"], "review");
        assert_eq!(
            got[3],
            json!({"source": "review-comment", "id": 126, "pr": 57, "path": "src/x.rs", "line": 88,
                "by": "alice", "at": "2026-11-03T09:03:00Z",
                "url": "https://github.com/acme/widget/issues/42#issuecomment-126", "text": "line"})
        );
        assert_eq!((b.count, b.dropped, b.bytes), (4, 0, b.text.len()));
        assert_eq!(b.sha256.len(), 64);
        assert_eq!(b.text, "{\"issue\":42,\"items\":[{\"at\":\"2026-11-03T09:00:00Z\",\"by\":\"alice\",\"id\":123,\"source\":\"issue-comment\",\"text\":\"one\",\"url\":\"https://github.com/acme/widget/issues/42#issuecomment-123\"},{\"at\":\"2026-11-03T09:01:00Z\",\"by\":\"alice\",\"id\":124,\"pr\":57,\"source\":\"pr-comment\",\"text\":\"talk\\nmore\",\"url\":\"https://github.com/acme/widget/issues/42#issuecomment-124\"},{\"at\":\"2026-11-03T09:02:00Z\",\"by\":\"alice\",\"id\":125,\"pr\":57,\"source\":\"review\",\"text\":\"rev\",\"url\":\"https://github.com/acme/widget/issues/42#issuecomment-125\"},{\"at\":\"2026-11-03T09:03:00Z\",\"by\":\"alice\",\"id\":126,\"line\":88,\"path\":\"src/x.rs\",\"pr\":57,\"source\":\"review-comment\",\"text\":\"line\",\"url\":\"https://github.com/acme/widget/issues/42#issuecomment-126\"}],\"until\":\"2026-11-04T10:12:00Z\",\"version\":1}");
    }

    #[test]
    fn comments_go_only_with_a_comments_retry() {
        let ctx = json!([said("issue-comment", 1, "2026-11-03T09:00:00Z", "x")]);
        for how in ["approved", "refresh", "millwright", "outage-retry"] {
            assert_eq!(of(how, ctx.clone()), None, "{how}");
        }
    }

    #[test]
    fn an_item_of_another_shape_is_left_out() {
        let mut no_pr = said("review", 2, "2026-11-03T09:00:00Z", "x");
        no_pr["pr"] = json!("57");
        for bad in [
            said("issue-comment", 1, "now", "x"),
            json!({"source": "issue-comment", "id": "1", "by": "alice", "at": "2026", "url": "https://github.com/acme/widget/issues/42#issuecomment-1", "text": "x"}),
            json!({"source": "issue-comment", "id": 1, "by": "a b", "at": "2026", "url": "https://github.com/acme/widget/issues/42#issuecomment-1", "text": "x"}),
            json!({"source": "issue-comment", "id": 1, "by": "alice", "at": "2026", "text": "x"}),
            json!({"source": "other", "id": 1, "by": "alice", "at": "2026", "url": "https://github.com/acme/widget/issues/42#issuecomment-1", "text": "x"}),
            no_pr,
        ] {
            assert_eq!(of("reply", json!([bad])), None, "{bad}");
        }
    }

    #[test]
    fn a_refresh_task_goes_only_with_a_refresh() {
        let task = json!({"source": "refresh", "by": "tehas", "at": "2026-11-03T09:00:00Z", "text": "Merge it."});
        let b = of("refresh", json!([task])).unwrap();
        let v: Value = serde_json::from_str(&b.text).unwrap();
        assert_eq!(v["items"][0]["source"], "refresh");
        assert_eq!(v["items"][0]["text"], "Merge it.");
        assert_eq!(b.text, "{\"issue\":42,\"items\":[{\"at\":\"2026-11-03T09:00:00Z\",\"by\":\"tehas\",\"id\":0,\"source\":\"refresh\",\"text\":\"Merge it.\",\"url\":\"https://github.com/acme/widget/issues/42\"}],\"until\":\"2026-11-04T10:12:00Z\",\"version\":1}");
        assert_eq!(of("approved", json!([task])), None);
    }

    /// The refresh note has id 0, and the runner wants a positive id. Its fix
    /// is the runner's, trail-openers/pi-rukas#2724: until it lands a refresh
    /// cycle does not see the note. This test says so; it does not hide it.
    #[test]
    fn the_runner_drops_the_refresh_note_until_pi_rukas_2724() {
        let task = json!({"source": "refresh", "by": "tehas", "at": "2026-11-03T09:00:00Z", "text": "Merge it."});
        let b = of("refresh", json!([task])).unwrap();
        let v: Value = serde_json::from_str(&b.text).unwrap();
        assert_eq!(v["items"][0]["id"], 0);
        assert_eq!(runner::drops(&b.text, ISSUE), [v["items"][0].to_string()]);
    }

    /// A record with no `at` gives `until` null, and the runner rejects the
    /// whole blob. The mirror says so, so `items` fails on such a blob.
    #[test]
    fn the_mirror_rejects_a_blob_the_runner_rejects_whole() {
        let ctx = json!([said("issue-comment", 1, "2026-11-03T09:00:00Z", "x")]);
        let no_at = blob(
            &json!({"how": "reply", "retry_context": ctx}),
            ISSUE,
            "acme/widget",
        );
        let b = no_at.unwrap();
        assert_eq!(runner::drops(&b.text, ISSUE), ["the whole blob: bad-blob"]);
        let b = of("reply", ctx).unwrap();
        assert_eq!(
            runner::drops(&b.text, ISSUE + 1),
            ["the whole blob: issue-mismatch"]
        );
        assert!(runner::drops(&b.text, ISSUE).is_empty());
    }

    #[test]
    fn a_record_of_before_gives_its_pull_request_comments_as_issue_comments() {
        let old = json!({"source": "pr-comment:7", "by": "alice", "at": "2026-11-03T09:00:00Z", "text": "x"});
        let b = of("reply", json!([old])).unwrap();
        assert_eq!(
            items(&b)[0],
            json!({"source": "issue-comment", "id": 7, "by": "alice", "at": "2026-11-03T09:00:00Z",
                "url": tehas_core::forge::issue_comment_url("acme/widget", 7), "text": "x"})
        );
        assert_eq!(b.text, "{\"issue\":42,\"items\":[{\"at\":\"2026-11-03T09:00:00Z\",\"by\":\"alice\",\"id\":7,\"source\":\"issue-comment\",\"text\":\"x\",\"url\":\"https://api.github.com/repos/acme/widget/issues/comments/7\"}],\"until\":\"2026-11-04T10:12:00Z\",\"version\":1}");
    }

    #[test]
    fn each_item_is_cut_and_past_the_cap_the_oldest_are_dropped_and_counted() {
        let long = "\u{e4}".repeat(5000);
        let ctx: Vec<Value> = (0..40)
            .map(|i| {
                said(
                    "issue-comment",
                    i,
                    &format!("2026-11-03T09:{i:02}:00Z"),
                    &long,
                )
            })
            .collect();
        let b = of("reply", json!(ctx)).unwrap();
        assert!(b.bytes <= BLOB_MAX);
        let v: Value = serde_json::from_str(&b.text).unwrap();
        let got = items(&b);
        assert_eq!(got[0]["text"].as_str().unwrap().chars().count(), CUT_ITEM);
        assert_eq!(b.count + b.dropped, 40);
        assert!(b.dropped > 0);
        assert_eq!(v["dropped"], b.dropped);
        assert_eq!(got.last().unwrap()["id"], 39);
        assert_eq!(got[0]["id"], b.dropped);
        assert_eq!(
            (b.bytes, b.count, b.dropped, b.sha256.as_str()),
            (
                65286,
                8,
                32,
                "44ec9e4b0af2e09b618f211ead31d65f446cd11bbd2233efea28e3a76553382c"
            )
        );
    }

    #[test]
    fn a_record_that_gives_nothing_has_no_blob() {
        assert_eq!(of("reply", json!([])), None);
        assert_eq!(of("reply", Value::Null), None);
    }
}
