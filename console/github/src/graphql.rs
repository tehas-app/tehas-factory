//! GitHub's GraphQL answers: the one rule for an answer that carries
//! `errors`. GraphQL answers 200 with `errors` beside a `data` that may be
//! partial, so a read that takes `data` without this rule can take a part
//! for the whole. An answer with errors is no whole answer: a spent priced
//! budget when GitHub says the rate is limited, `Refused(Invalid)` when it
//! refused the whole question as too large, `Unread(Inconsistent)` for any
//! other. The queue's reads name any type of a whole refusal
//! ([`refused_line`]) and are `Refused(Invalid)` for each. `items.rs`,
//! which reads aliased questions alias by alias,
//! applies its own form of it, an error naming its alias.
//!
//! [`Error`] is the adapter's one reading of an error of GraphQL's.

use crate::rate;
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Deserializer};
use serde_json::Value;
use tehas_ports::{Got, Outcome, Pool, Refusal, Unread};

/// The `errors` of an answer, and nothing else of it.
#[derive(Deserialize)]
struct Head {
    #[serde(default)]
    errors: Option<Errors>,
}

/// GitHub's list of errors, or anything else in its place, which is errors
/// too.
#[derive(Deserialize)]
#[serde(untagged)]
enum Errors {
    List(Vec<Error>),
    Other(IgnoredAny),
}

/// One of GraphQL's `errors`: its type, and where in the answer it lies.
#[derive(Deserialize)]
pub(crate) struct Error {
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(default, deserialize_with = "steps")]
    pub(crate) path: Vec<Step>,
}

/// A step of an error's path: a field or an alias, or a place in a list.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum Step {
    At(u64),
    Name(String),
    Other(IgnoredAny),
}

impl Error {
    /// Whether GitHub gave this error the type `kind`.
    pub(crate) fn is(&self, kind: &str) -> bool {
        self.kind.as_deref() == Some(kind)
    }
}

/// A path that is no list, null among them, is none.
fn steps<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Step>, D::Error> {
    Ok(serde_json::from_value(Value::deserialize(d)?).unwrap_or_default())
}

/// The errors of the answer `out`, each that is an object: none for an
/// answer that does not read or has none.
pub(crate) fn errors(out: &str) -> Vec<Error> {
    serde_json::from_str::<Value>(out.trim())
        .ok()
        .and_then(|v| v.get("errors").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| serde_json::from_value(e).ok())
        .collect()
}

/// A spent budget of a GraphQL call is the priced pool's.
pub(crate) fn priced(o: Outcome) -> Outcome {
    match o {
        Outcome::Spent { until, .. } => Outcome::Spent {
            pool: Pool::Priced,
            until,
        },
        o => o,
    }
}

/// The outcome of an answer carrying `errors` at `now`: a spent priced
/// budget held out by `rate` when GitHub says the rate is limited, else
/// `Unread(Inconsistent)`.
pub(crate) fn limited<'a>(errors: impl IntoIterator<Item = &'a Error>, now: i64) -> Outcome {
    let limited = errors.into_iter().any(|e| e.is(rate::RATE_LIMITED));
    rate::limited(
        limited,
        Pool::Priced,
        now,
        None,
        Outcome::Unread(Unread::Inconsistent),
    )
}

/// The types of GitHub's errors that refuse a whole question as too large,
/// each with the line that says so: fixed words, never the site's text.
const REFUSED: [(&str, &str); 2] = [
    (
        "EXCESSIVE_PAGINATION",
        "GitHub refused the read as EXCESSIVE_PAGINATION, more than 100 asked in one page",
    ),
    (
        "MAX_NODE_LIMIT_EXCEEDED",
        "GitHub refused the read as MAX_NODE_LIMIT_EXCEEDED, too many items asked at once",
    ),
];

/// The line of a refusal whose type is no plain word.
const UNNAMED: &str = "GitHub refused the read, its error type not shown";

/// What GitHub gave as the type of a whole refusal.
enum Refused {
    /// A type [`REFUSED`] names: its line.
    TooLarge(&'static str),
    /// Any other type that is a plain word.
    Named(String),
    /// A type that is no plain word.
    Unnamed,
}

/// The type of an answer GitHub refused whole: errors and no data, one of
/// them with a type, none a spent rate. None for any other answer. Only the
/// `type` field is read, never the message.
fn refused(out: &str) -> Option<Refused> {
    let v: Value = serde_json::from_str(out.trim()).ok()?;
    if !v.get("data").is_none_or(Value::is_null) {
        return None;
    }
    if errors(out).iter().any(|e| e.is(rate::RATE_LIMITED)) {
        return None;
    }
    let kinds: Vec<&Value> = v
        .get("errors")?
        .as_array()?
        .iter()
        .filter_map(|e| e.get("type"))
        .filter(|t| !t.is_null())
        .collect();
    let plain: Vec<&str> = kinds
        .iter()
        .filter_map(|t| t.as_str())
        .filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .collect();
    if let Some((_, line)) = REFUSED.iter().find(|(kind, _)| plain.contains(kind)) {
        return Some(Refused::TooLarge(line));
    }
    match (plain.first(), kinds.is_empty()) {
        (Some(kind), _) => Some(Refused::Named(kind.to_string())),
        (None, false) => Some(Refused::Unnamed),
        (None, true) => None,
    }
}

/// The line of an answer GitHub refused whole, in fixed words that name
/// its type: None for any other answer. GitHub gives it in an HTTP 200,
/// and gh prints it as it exits 1.
pub(crate) fn refused_line(out: &str) -> Option<String> {
    Some(match refused(out)? {
        Refused::TooLarge(line) => line.to_string(),
        Refused::Named(kind) => format!("GitHub refused the read as {kind}"),
        Refused::Unnamed => UNNAMED.to_string(),
    })
}

/// The outcome of the answer `out` when it carries errors, at `now`; None
/// for one without, or one that is no JSON object (which its reader finds
/// malformed). An object whose `errors` the head cannot read, a key given
/// twice among them, carries errors too: no reading of it may say none. A
/// question GitHub refused whole as too large ([`REFUSED`]) is
/// `Refused(Invalid)`.
pub(crate) fn refusal(out: &str, now: i64) -> Option<Outcome> {
    let text = out.trim();
    let v: Value = serde_json::from_str(text).ok()?;
    if !v.is_object() {
        return None;
    }
    if matches!(refused(text), Some(Refused::TooLarge(_))) {
        return Some(Outcome::Refused(Refusal::Invalid));
    }
    let Ok(head) = serde_json::from_str::<Head>(text) else {
        return Some(Outcome::Unread(Unread::Inconsistent));
    };
    if head.errors.is_none() && v.get("errors").is_none_or(Value::is_null) {
        return None;
    }
    Some(match head.errors {
        Some(Errors::List(all)) => limited(&all, now),
        _ => Outcome::Unread(Unread::Inconsistent),
    })
}

/// The part of the answer `out` at `at` (a JSON pointer), its logins
/// vouched: [`refusal`] first, then `Unread(Malformed)` for an answer that
/// does not read or a part that is not there or not a `T`.
pub(crate) fn part<T: DeserializeOwned>(out: &str, at: &str, now: i64) -> Got<T> {
    let malformed = Outcome::Unread(Unread::Malformed);
    if let Some(refused) = refusal(out, now) {
        return Err(refused);
    }
    let mut v: Value = serde_json::from_str(out.trim()).map_err(|_| malformed.clone())?;
    tehas_core::accounts::vouch(&mut v);
    let part = v
        .pointer_mut(at)
        .map(std::mem::take)
        .ok_or(malformed.clone())?;
    serde_json::from_value(part).map_err(|_| malformed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_ports::At;

    const NOW: i64 = 1_800_000_000;

    /// The answer GitHub gives, in an HTTP 200, to a search that asks more
    /// than a hundred a page.
    const EXCESSIVE: &str = r#"{"errors":[{"type":"EXCESSIVE_PAGINATION","path":["search"],"locations":[{"line":1,"column":60}],"message":"Requesting 200 records on the `search` connection exceeds the `first` limit of 100 records."}]}"#;

    #[test]
    fn a_question_github_refused_whole_is_a_refusal_naming_its_type() {
        assert_eq!(
            part::<Value>(EXCESSIVE, "/data/search", NOW),
            Err(Outcome::Refused(Refusal::Invalid))
        );
        let line = refused_line(EXCESSIVE).expect("a refusal");
        assert!(line.starts_with("GitHub refused the read"), "{line}");
        assert!(line.contains("EXCESSIVE_PAGINATION"), "{line}");
        let null = EXCESSIVE.replacen('{', r#"{"data":null,"#, 1);
        assert_eq!(refused_line(&null), Some(line.clone()));
        // Data beside the error is a part, not a refusal of the whole.
        let beside = EXCESSIVE.replacen('{', r#"{"data":{"search":{}},"#, 1);
        assert_eq!(refused_line(&beside), None);
        assert_eq!(
            refusal(&beside, NOW),
            Some(Outcome::Unread(Unread::Inconsistent))
        );
        // A spent rate stays spent, and an error of no known type stays
        // an answer that does not agree with itself.
        let both = r#"{"errors":[{"type":"EXCESSIVE_PAGINATION"},{"type":"RATE_LIMITED"}]}"#;
        assert_eq!(refused_line(both), None);
        assert!(matches!(refusal(both, NOW), Some(Outcome::Spent { .. })));
        let other = r#"{"errors":[{"type":"SOMETHING_ELSE"}]}"#;
        assert_eq!(
            refusal(other, NOW),
            Some(Outcome::Unread(Unread::Inconsistent))
        );
    }

    /// Any type GitHub refuses a whole question with is named by its type
    /// field alone; a type that is no plain word is not shown.
    #[test]
    fn a_refusal_of_any_type_names_its_type_and_no_message() {
        let of = |kind: &str| EXCESSIVE.replace("\"EXCESSIVE_PAGINATION\"", kind);
        assert_eq!(
            refused_line(&of("\"RESOURCE_LIMITS_EXCEEDED\"")).as_deref(),
            Some("GitHub refused the read as RESOURCE_LIMITS_EXCEEDED")
        );
        assert_eq!(
            refused_line(&of("\"UNKNOWN_KIND\"")).as_deref(),
            Some("GitHub refused the read as UNKNOWN_KIND")
        );
        for odd in [r#""acme/widget""#, r#""NOT FOUND""#, r#""""#, "7"] {
            assert_eq!(refused_line(&of(odd)).as_deref(), Some(UNNAMED), "{odd}");
        }
        // No type at all, or data beside it, is no whole refusal.
        assert_eq!(refused_line(r#"{"errors":[{"message":"no"}]}"#), None);
        let beside = of("\"UNKNOWN_KIND\"").replacen('{', r#"{"data":{"search":{}},"#, 1);
        assert_eq!(refused_line(&beside), None);
    }

    #[test]
    fn errors_beside_data_are_no_whole_answer() {
        let with =
            r#"{"errors":[{"message":"Something went wrong"}],"data":{"repository":{"n":1}}}"#;
        assert_eq!(
            part::<Value>(with, "/data/repository", NOW),
            Err(Outcome::Unread(Unread::Inconsistent))
        );
        let limited = r#"{"errors":[{"type":"RATE_LIMITED","message":"API rate limit exceeded"}],"data":null}"#;
        assert_eq!(
            part::<Value>(limited, "/data", NOW),
            Err(Outcome::Spent {
                pool: Pool::Priced,
                until: At::new(NOW + 60)
            })
        );
        // An empty list of errors still carries errors: the rule is their
        // presence, not their count.
        let empty = r#"{"errors":[],"data":{"repository":{"n":1}}}"#;
        assert_eq!(
            part::<Value>(empty, "/data/repository", NOW),
            Err(Outcome::Unread(Unread::Inconsistent))
        );
    }

    #[test]
    fn errors_given_twice_are_errors_whichever_comes_last() {
        for twice in [
            r#"{"errors":[{"message":"no"}],"errors":null,"data":{"repository":{"n":1}}}"#,
            r#"{"errors":null,"errors":[{"message":"no"}],"data":{"repository":{"n":1}}}"#,
            r#"{"errors":null,"errors":null,"data":{"repository":{"n":1}}}"#,
        ] {
            assert_eq!(
                part::<Value>(twice, "/data/repository", NOW),
                Err(Outcome::Unread(Unread::Inconsistent)),
                "{twice}"
            );
        }
    }

    #[test]
    fn an_answer_without_errors_gives_its_part() {
        let fine = r#"{"errors":null,"data":{"repository":{"n":1}}}"#;
        assert_eq!(
            part::<Value>(fine, "/data/repository/n", NOW),
            Ok(Value::from(1))
        );
        assert_eq!(
            part::<Value>(r#"{"data":{}}"#, "/data/repository", NOW),
            Err(Outcome::Unread(Unread::Malformed))
        );
        assert_eq!(
            part::<Value>("not json", "/data", NOW),
            Err(Outcome::Unread(Unread::Malformed))
        );
    }
}
