//! comments.json: the comments a retry is given, made from the approval record
//! and never fetched again, in the format of trail-openers/pi-rukas#2020. The
//! dispatcher chose them at the tick (console/dispatch/src/apply/start.rs):
//! allowed accounts that may write, up to the tick, not edited after it, not
//! the bot's. This takes from the record only what fits that shape, and only
//! for the start that may carry it: a comments retry's comments, the task of
//! a refresh. One exception to the title rule: the refresh note carries
//! id 0, which the runner drops until pi-rukas#2724 lands.

use regex::Regex;
use serde::Serialize;
use serde_json::{json, Value};
use std::sync::LazyLock;
use tehas_ports::WebLink;

/// Each item's text, in characters, and the whole blob, in bytes.
pub const CUT_ITEM: usize = 4000;
pub const BLOB_MAX: usize = 64 * 1024;
pub const FILE: &str = "comments.json";

/// The checks of the runner's `parseItem`, as they are on the line tehas
/// follows (pi-rukas release 0.15,
/// extension/src/work-driver-issue-comments.ts). An item that fails there
/// is left out here, not written for the runner to drop without a word. The
/// tests keep an independent mirror of the runner.
static AT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(\.[0-9]+)?Z\z").unwrap()
});
// The runner's login keeps a dot and an underscore after the first
// character, so this does too.
static BY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,38}(\[bot\])?\z").unwrap());
static URL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^https://[A-Za-z0-9._~%/?&=+:#-]{1,300}\z").unwrap());
// Format characters (bidi, zero-width) reach the runner as text, so tehas
// leaves those items out too. The runner's own rule stops at the backtick
// and the control characters. Characters that show as nothing go further:
// combining marks and variation selectors (Mn), the Hangul fillers U+115F
// and U+3164, the line and paragraph separators, and the no-break space. A
// plain space stays legal, as git paths hold them.
static PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[^`\p{Cc}\p{Cf}\p{Mn}\u{A0}\u{2028}\u{2029}\u{115F}\u{3164}]{1,300}\z").unwrap()
});
// The text keeps its words but not characters that show as nothing: the
// bidi controls and tag characters go, and with them the zero-width joiner,
// so a joiner sequence reaches the runner as its parts.
static CF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\p{Cf}").unwrap());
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

fn is(v: Option<&str>, re: &Regex) -> bool {
    v.is_some_and(|s| re.is_match(s))
}

/// The runner's positive id: a whole number that fits a safe integer.
fn pos(n: u64) -> bool {
    n > 0 && n < 1 << 53
}

fn cut(text: &str) -> String {
    CF.replace_all(text, "")
        .replace('\r', "")
        .chars()
        .take(CUT_ITEM)
        .collect()
}

/// One entry of the record's `retry_context`, as this reads it: each field
/// that is text or a whole number, and None of one of another shape. `by`,
/// `at`, `text` and `source` were there; an entry without them is read as no
/// entry at all.
struct Told<'a> {
    source: &'a str,
    by: Option<&'a str>,
    at: Option<&'a str>,
    text: &'a str,
    id: Option<u64>,
    url: Option<&'a str>,
    pr: Option<u64>,
    path: Option<&'a str>,
    line: Option<u64>,
}

/// One item of the blob, in the format of the runner. serde_json's map sorts
/// its keys, and the blob was printed so, so the fields are in that order.
#[derive(Debug, PartialEq, Serialize)]
#[cfg_attr(test, derive(serde::Deserialize), serde(deny_unknown_fields))]
struct Item {
    at: String,
    by: String,
    id: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    line: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pr: Option<u64>,
    source: String,
    text: String,
    url: String,
}

/// One entry of the record as an item of the blob, or None when it is of no
/// shape this start may be given. `link` is the site's own link for the
/// issue, where a handle read it; None leaves the note the link it always
/// built.
fn item(e: &Told, how: &str, issue: u64, repo: &str, link: Option<&WebLink>) -> Option<Item> {
    let (by, at, text, source) = (e.by, e.at, e.text, e.source);
    if source == "refresh" {
        // The dispatcher's own words, on a refresh only.
        if how != "refresh" || !is(at, &AT) {
            return None;
        }
        let url = match link {
            Some(l) => l.as_str().to_string(),
            None => format!("https://github.com/{repo}/issues/{issue}"),
        };
        if !URL.is_match(&url) {
            return None;
        }
        return Some(Item {
            at: at?.to_string(),
            by: "tehas".to_string(),
            id: 0,
            line: None,
            path: None,
            pr: None,
            source: "refresh".to_string(),
            text: cut(text),
            url,
        });
    }
    if !is(by, &BY) || !is(at, &AT) {
        return None;
    }
    let (by, at) = (by?.to_string(), at?.to_string());
    if let Some(c) = OLD.captures(source) {
        let id: u64 = c[1].parse().ok()?;
        if !pos(id) || !matches!(how, "answer" | "reply") {
            return None;
        }
        // GitHub keeps a pull request's conversation comment as an issue
        // comment, and the old record names no pull request.
        let url = tehas_core::forge::issue_comment_url(repo, id);
        if !URL.is_match(&url) {
            return None;
        }
        return Some(Item {
            at,
            by,
            id,
            line: None,
            path: None,
            pr: None,
            source: "issue-comment".to_string(),
            text: cut(text),
            url,
        });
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
    let id = e.id?;
    if !pos(id) || !is(e.url, &URL) {
        return None;
    }
    let url = e.url?.to_string();
    let pr = if on_pr {
        let pr = e.pr?;
        if !pos(pr) {
            return None;
        }
        Some(pr)
    } else {
        None
    };
    let inline = source == "review-comment";
    let path = e.path.filter(|_| inline);
    if !path.is_none_or(|p| PATH.is_match(p)) {
        return None;
    }
    let line = e.line.filter(|_| inline);
    if !line.is_none_or(pos) {
        return None;
    }
    Some(Item {
        at,
        by,
        id,
        line,
        path: path.map(String::from),
        pr,
        source: source.to_string(),
        text: cut(text),
        url,
    })
}

/// The blob of an approval record, or None when it gives nothing. Items are
/// oldest first; past `BLOB_MAX` the oldest are dropped and counted.
/// `link` is the site's own link for the issue, where a handle read it.
pub fn blob(record: &Value, issue: u64, repo: &str, link: Option<&WebLink>) -> Option<Blob> {
    let how = record.get("how").and_then(Value::as_str).unwrap_or("");
    let mut items: Vec<Item> = Vec::new();
    for e in record
        .get("retry_context")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (Some(by), Some(at), Some(text), Some(source)) = (
            e.get("by"),
            e.get("at"),
            e.get("text").and_then(Value::as_str),
            e.get("source").and_then(Value::as_str),
        ) else {
            continue;
        };
        let told = Told {
            source,
            by: by.as_str(),
            at: at.as_str(),
            text,
            id: e.get("id").and_then(Value::as_u64),
            url: e.get("url").and_then(Value::as_str),
            pr: e.get("pr").and_then(Value::as_u64),
            path: e.get("path").and_then(Value::as_str),
            line: e.get("line").and_then(Value::as_u64),
        };
        let Some(i) = item(&told, how, issue, repo, link) else {
            continue;
        };
        if i.source == "refresh" && items.iter().any(|x| x.source == "refresh") {
            continue;
        }
        items.push(i);
    }
    if items.is_empty() {
        return None;
    }
    items.sort_by(|a, b| a.at.cmp(&b.at));
    // The runner wants an ISO `until` or rejects the whole blob, so a record
    // that cannot give one gets no file rather than one that is dropped.
    let until = record
        .get("at")
        .and_then(Value::as_str)
        .filter(|s| AT.is_match(s))?;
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

    /// The runner's `parseItem` (pi-rukas release 0.15,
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
            // Deliberately stricter than the runner on one point: a JSON
            // float that holds a safe integer (7.0) passes the runner's JS
            // check and not `as_u64`. The mirror drops what tehas never
            // writes; an item of that shape cannot reach the blob.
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

    /// An entry of a record's `retry_context`, as the dispatcher writes it.
    #[derive(Clone, Serialize)]
    struct Said {
        source: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        id: Option<u64>,
        by: String,
        at: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        url: Option<String>,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        pr: Option<u64>,
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        line: Option<u64>,
    }

    fn said(source: &str, id: u64, at: &str, text: &str) -> Said {
        Said {
            source: source.to_string(),
            id: Some(id),
            by: "alice".to_string(),
            at: at.to_string(),
            url: Some(format!(
                "https://github.com/acme/widget/issues/42#issuecomment-{id}"
            )),
            text: text.to_string(),
            pr: None,
            path: None,
            line: None,
        }
    }

    /// An entry with no id and no link: the dispatcher's own task, or a
    /// comment of a record written before #1492.
    fn bare(source: &str, by: &str, text: &str) -> Said {
        Said {
            id: None,
            url: None,
            by: by.to_string(),
            ..said(source, 0, "2026-11-03T09:00:00Z", text)
        }
    }

    const ISSUE: u64 = 42;

    fn of(how: &str, ctx: &[Said]) -> Option<Blob> {
        blob(
            &json!({"how": how, "at": "2026-11-04T10:12:00Z", "retry_context": ctx}),
            ISSUE,
            "acme/widget",
            None,
        )
    }

    /// The blob's items, when the runner keeps each one. An item with a key
    /// of no field of [`Item`] fails to read.
    fn items(b: &Blob) -> Vec<Item> {
        let dropped = runner::drops(&b.text, ISSUE);
        assert!(dropped.is_empty(), "the runner drops {dropped:?}");
        let v: Value = serde_json::from_str(&b.text).unwrap();
        serde_json::from_value(v["items"].clone()).unwrap()
    }

    /// An item of the blob, of the fields every item has.
    fn item(source: &str, id: u64, by: &str, at: &str, url: &str, text: &str) -> Item {
        Item {
            at: at.to_string(),
            by: by.to_string(),
            id,
            line: None,
            path: None,
            pr: None,
            source: source.to_string(),
            text: text.to_string(),
            url: url.to_string(),
        }
    }

    #[test]
    fn a_comments_retry_gives_each_source_oldest_first_in_the_format_of_the_runner() {
        let mut inline = said("review-comment", 126, "2026-11-03T09:03:00Z", "line");
        inline.pr = Some(57);
        inline.path = Some("src/x.rs".to_string());
        inline.line = Some(88);
        let mut review = said("review", 125, "2026-11-03T09:02:00Z", "rev");
        review.pr = Some(57);
        let mut talk = said("pr-comment", 124, "2026-11-03T09:01:00Z", "talk\r\nmore");
        talk.pr = Some(57);
        let b = of(
            "reply",
            &[
                inline,
                said("issue-comment", 123, "2026-11-03T09:00:00Z", "one"),
                review,
                talk,
            ],
        )
        .unwrap();
        let v: Value = serde_json::from_str(&b.text).unwrap();
        assert_eq!(v["version"], 1);
        assert_eq!(v["issue"], 42);
        assert_eq!(v["until"], "2026-11-04T10:12:00Z");
        assert!(v.get("dropped").is_none());
        let got = items(&b);
        let url = |id: u64| format!("https://github.com/acme/widget/issues/42#issuecomment-{id}");
        assert_eq!(
            got[0],
            item(
                "issue-comment",
                123,
                "alice",
                "2026-11-03T09:00:00Z",
                &url(123),
                "one"
            )
        );
        assert_eq!(got[1].text, "talk\nmore");
        assert_eq!(got[1].pr, Some(57));
        assert_eq!(got[2].source, "review");
        assert_eq!(
            got[3],
            Item {
                line: Some(88),
                path: Some("src/x.rs".to_string()),
                pr: Some(57),
                ..item(
                    "review-comment",
                    126,
                    "alice",
                    "2026-11-03T09:03:00Z",
                    &url(126),
                    "line"
                )
            }
        );
        assert_eq!((b.count, b.dropped, b.bytes), (4, 0, b.text.len()));
        assert_eq!(b.sha256.len(), 64);
        assert_eq!(b.text, "{\"issue\":42,\"items\":[{\"at\":\"2026-11-03T09:00:00Z\",\"by\":\"alice\",\"id\":123,\"source\":\"issue-comment\",\"text\":\"one\",\"url\":\"https://github.com/acme/widget/issues/42#issuecomment-123\"},{\"at\":\"2026-11-03T09:01:00Z\",\"by\":\"alice\",\"id\":124,\"pr\":57,\"source\":\"pr-comment\",\"text\":\"talk\\nmore\",\"url\":\"https://github.com/acme/widget/issues/42#issuecomment-124\"},{\"at\":\"2026-11-03T09:02:00Z\",\"by\":\"alice\",\"id\":125,\"pr\":57,\"source\":\"review\",\"text\":\"rev\",\"url\":\"https://github.com/acme/widget/issues/42#issuecomment-125\"},{\"at\":\"2026-11-03T09:03:00Z\",\"by\":\"alice\",\"id\":126,\"line\":88,\"path\":\"src/x.rs\",\"pr\":57,\"source\":\"review-comment\",\"text\":\"line\",\"url\":\"https://github.com/acme/widget/issues/42#issuecomment-126\"}],\"until\":\"2026-11-04T10:12:00Z\",\"version\":1}");
    }

    #[test]
    fn comments_go_only_with_a_comments_retry() {
        let ctx = [said("issue-comment", 1, "2026-11-03T09:00:00Z", "x")];
        for how in ["approved", "refresh", "millwright", "outage-retry"] {
            assert_eq!(of(how, &ctx), None, "{how}");
        }
    }

    #[test]
    fn an_item_of_another_shape_is_left_out() {
        let mut no_pr = json!(said("review", 2, "2026-11-03T09:00:00Z", "x"));
        no_pr["pr"] = json!("57");
        for bad in [
            json!(said("issue-comment", 1, "now", "x")),
            json!({"source": "issue-comment", "id": "1", "by": "alice", "at": "2026", "url": "https://github.com/acme/widget/issues/42#issuecomment-1", "text": "x"}),
            json!({"source": "issue-comment", "id": 1, "by": "a b", "at": "2026", "url": "https://github.com/acme/widget/issues/42#issuecomment-1", "text": "x"}),
            json!({"source": "issue-comment", "id": 1, "by": "alice", "at": "2026", "text": "x"}),
            json!({"source": "other", "id": 1, "by": "alice", "at": "2026", "url": "https://github.com/acme/widget/issues/42#issuecomment-1", "text": "x"}),
            no_pr,
        ] {
            let record =
                json!({"how": "reply", "at": "2026-11-04T10:12:00Z", "retry_context": [bad]});
            assert_eq!(blob(&record, ISSUE, "acme/widget", None), None, "{bad}");
        }
    }

    #[test]
    fn a_refresh_task_goes_only_with_a_refresh() {
        let task = [bare("refresh", "tehas", "Merge it.")];
        let b = of("refresh", &task).unwrap();
        let v: Value = serde_json::from_str(&b.text).unwrap();
        assert_eq!(v["items"][0]["source"], "refresh");
        assert_eq!(v["items"][0]["text"], "Merge it.");
        assert_eq!(b.text, "{\"issue\":42,\"items\":[{\"at\":\"2026-11-03T09:00:00Z\",\"by\":\"tehas\",\"id\":0,\"source\":\"refresh\",\"text\":\"Merge it.\",\"url\":\"https://github.com/acme/widget/issues/42\"}],\"until\":\"2026-11-04T10:12:00Z\",\"version\":1}");
        assert_eq!(of("approved", &task), None);
    }

    /// The refresh note carries the site's own link for the issue where a
    /// handle read it; the test above keeps the link of the no-handle path.
    #[test]
    fn a_refresh_note_takes_the_link_the_handle_gives() {
        let task = [bare("refresh", "tehas", "Merge it.")];
        let record = json!({"how": "refresh", "at": "2026-11-04T10:12:00Z", "retry_context": task});
        let link = WebLink::new("https://site.test/o/p/issues/42").unwrap();
        let b = blob(&record, ISSUE, "acme/widget", Some(&link)).unwrap();
        let v: Value = serde_json::from_str(&b.text).unwrap();
        assert_eq!(v["items"][0]["url"], "https://site.test/o/p/issues/42");
    }

    /// The refresh note has id 0, and the runner wants a positive id. Its fix
    /// is the runner's, trail-openers/pi-rukas#2724: until it lands a refresh
    /// cycle does not see the note. This test says so; it does not hide it.
    #[test]
    fn the_runner_drops_the_refresh_note_until_pi_rukas_2724() {
        let task = [bare("refresh", "tehas", "Merge it.")];
        let b = of("refresh", &task).unwrap();
        let v: Value = serde_json::from_str(&b.text).unwrap();
        assert_eq!(v["items"][0]["id"], 0);
        assert_eq!(runner::drops(&b.text, ISSUE), [v["items"][0].to_string()]);
    }

    /// A record whose `at` cannot serve as the runner's `until` gives no
    /// blob: the runner would reject such a file whole, so tehas writes none.
    /// The mirror still checks the whole-blob rules it can see.
    #[test]
    fn a_record_without_a_usable_at_gives_no_blob() {
        let ctx = [said("issue-comment", 1, "2026-11-03T09:00:00Z", "x")];
        for untilless in [
            json!({"how": "reply"}),
            json!({"how": "reply", "at": null}),
            json!({"how": "reply", "at": "yesterday"}),
        ] {
            let mut record = untilless.clone();
            record["retry_context"] = json!(ctx);
            assert_eq!(
                blob(&record, ISSUE, "acme/widget", None),
                None,
                "{untilless}"
            );
        }
        let b = of("reply", &ctx).unwrap();
        assert_eq!(
            runner::drops(&b.text, ISSUE + 1),
            ["the whole blob: issue-mismatch"]
        );
        assert!(runner::drops(&b.text, ISSUE).is_empty());
    }

    /// The item checks that the runner's `parseItem` makes and tehas's own
    /// checks used to miss: an item that fails there now leaves here, so the
    /// blob holds only items the runner keeps.
    #[test]
    fn an_item_the_runner_would_drop_is_left_out_here() {
        for bad_at in ["2026", "2026-11-03T09:00", "2026-11-03 09:00:00Z", "T"] {
            let ctx = [said("issue-comment", 1, bad_at, "x")];
            assert_eq!(of("reply", &ctx), None, "{bad_at}");
        }
        for bad_by in ["-alice", &"a".repeat(40), "a b", ""] {
            let mut e = said("issue-comment", 1, "2026-11-03T09:00:00Z", "x");
            e.by = bad_by.to_string();
            assert_eq!(of("reply", &[e]), None, "{bad_by}");
        }
        for bad_id in [0, 1u64 << 53] {
            let ctx = [said("issue-comment", bad_id, "2026-11-03T09:00:00Z", "x")];
            assert_eq!(of("reply", &ctx), None, "{bad_id}");
        }
        let mut no_https = said("issue-comment", 1, "2026-11-03T09:00:00Z", "x");
        no_https.url = Some("http://example.com/x#1".to_string());
        assert_eq!(of("reply", &[no_https]), None);
        let mut long_url = said("issue-comment", 1, "2026-11-03T09:00:00Z", "x");
        long_url.url = Some(format!("https://example.com/{}", "x".repeat(300)));
        assert_eq!(of("reply", &[long_url]), None);
        let mut inline = said("review-comment", 126, "2026-11-03T09:03:00Z", "line");
        inline.pr = Some(57);
        inline.path = Some("src/x.rs".to_string());
        inline.line = Some(88);
        let mut zero_pr = inline.clone();
        zero_pr.pr = Some(0);
        assert_eq!(of("reply", &[zero_pr]), None);
        let mut tick_path = inline.clone();
        tick_path.path = Some("src/`x`.rs".to_string());
        assert_eq!(of("reply", &[tick_path]), None);
        let mut ctrl_path = inline.clone();
        ctrl_path.path = Some("src/x\u{1}.rs".to_string());
        assert_eq!(of("reply", &[ctrl_path]), None);
        let mut fmt_path = inline.clone();
        fmt_path.path = Some("src/x\u{200e}.rs".to_string());
        assert_eq!(of("reply", &[fmt_path]), None);
        // Characters that show as nothing leave too: an Mn mark, a variation
        // selector, the Hangul fillers, the separators, the no-break space.
        for hidden in [
            "src/x\u{301}.rs",
            "src/x\u{fe0f}.rs",
            "src/x\u{115f}.rs",
            "src/x\u{3164}.rs",
            "src/x\u{2028}.rs",
            "src/x\u{2029}.rs",
            "src/x\u{a0}.rs",
        ] {
            let mut hidden_path = inline.clone();
            hidden_path.path = Some(hidden.to_string());
            assert_eq!(of("reply", &[hidden_path]), None, "{hidden:?}");
        }
        // A plain space is a git path: it stays.
        let mut space_path = inline.clone();
        space_path.path = Some("src/my file.rs".to_string());
        assert_eq!(of("reply", &[space_path]).unwrap().count, 1);
        let mut long_path = inline.clone();
        long_path.path = Some(format!("src/{}.rs", "x".repeat(296)));
        assert_eq!(of("reply", &[long_path]), None);
        // The cap is on the whole path: 300 characters stay.
        let mut full_path = inline.clone();
        full_path.path = Some(format!("src/{}", "x".repeat(296)));
        assert_eq!(of("reply", &[full_path]).unwrap().count, 1);
        let mut zero_line = inline.clone();
        zero_line.line = Some(0);
        assert_eq!(of("reply", &[zero_line]), None);
        // A good inline item still passes.
        assert_eq!(of("reply", &[inline]).unwrap().count, 1);
    }

    /// Logins the runner's rule keeps: a dot and an underscore after the
    /// first character, and the bot suffix. The mirror agrees with tehas.
    #[test]
    fn a_login_the_runner_accepts_is_kept() {
        let mut e = said("issue-comment", 1, "2026-11-03T09:00:00Z", "x");
        e.by = "jane.doe".to_string();
        let b = of("reply", &[e]).unwrap();
        assert_eq!(items(&b)[0].by, "jane.doe");
        let mut e = said("issue-comment", 2, "2026-11-03T09:00:00Z", "x");
        e.by = "a.b_c-d[bot]".to_string();
        let b = of("reply", &[e]).unwrap();
        assert_eq!(items(&b)[0].by, "a.b_c-d[bot]");
    }

    #[test]
    fn a_record_of_before_gives_its_pull_request_comments_as_issue_comments() {
        let old = [bare("pr-comment:7", "alice", "x")];
        let b = of("reply", &old).unwrap();
        assert_eq!(
            items(&b)[0],
            item(
                "issue-comment",
                7,
                "alice",
                "2026-11-03T09:00:00Z",
                &tehas_core::forge::issue_comment_url("acme/widget", 7),
                "x"
            )
        );
        let url = tehas_core::forge::issue_comment_url("acme/widget", 7);
        assert_eq!(
            b.text,
            format!(
                r#"{{"issue":42,"items":[{{"at":"2026-11-03T09:00:00Z","by":"alice","id":7,"source":"issue-comment","text":"x","url":"{url}"}}],"until":"2026-11-04T10:12:00Z","version":1}}"#
            )
        );
    }

    #[test]
    fn each_item_is_cut_and_past_the_cap_the_oldest_are_dropped_and_counted() {
        let long = "\u{e4}".repeat(5000);
        let ctx: Vec<Said> = (1..=40)
            .map(|i| {
                said(
                    "issue-comment",
                    i,
                    &format!("2026-11-03T09:{:02}:00Z", i % 60),
                    &long,
                )
            })
            .collect();
        let b = of("reply", &ctx).unwrap();
        assert!(b.bytes <= BLOB_MAX);
        let v: Value = serde_json::from_str(&b.text).unwrap();
        let got = items(&b);
        assert_eq!(got[0].text.chars().count(), CUT_ITEM);
        assert_eq!(b.count + b.dropped, 40);
        assert!(b.dropped > 0);
        assert_eq!(v["dropped"], b.dropped);
        assert_eq!(got.last().unwrap().id, 40);
        assert_eq!(got[0].id, b.dropped as u64 + 1);
        assert_eq!(
            (b.bytes, b.count, b.dropped, b.sha256.as_str()),
            (
                65286,
                8,
                32,
                "e0ebe3d002d0e2c5ea038c3a03cd94927b5709a94e722966b491b8aece0e204c"
            )
        );
    }

    /// A format character leaves the text, not the item: the bidi controls
    /// and a tag character go, and with them the zero-width joiner, so a
    /// joiner sequence reaches the runner as its parts.
    #[test]
    fn invisible_characters_leave_the_text_and_the_item_stays() {
        let e = said(
            "issue-comment",
            7,
            "2026-11-03T09:07:00Z",
            "a\u{202b}b\u{202e}c\u{e0041}\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
        );
        let b = of("reply", &[e]).unwrap();
        assert_eq!((b.count, b.dropped), (1, 0));
        assert_eq!(items(&b)[0].text, "abc\u{1f468}\u{1f469}\u{1f467}");
    }

    #[test]
    fn a_record_that_gives_nothing_has_no_blob() {
        assert_eq!(of("reply", &[]), None);
        let null = json!({"how": "reply", "at": "2026-11-04T10:12:00Z", "retry_context": null});
        assert_eq!(blob(&null, ISSUE, "acme/widget", None), None);
    }
}
