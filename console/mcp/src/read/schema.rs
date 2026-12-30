//! Whether an answer is what api/ promises of its route. The tools' own check
//! (`crate::conform`) passes over a `pattern` and a `const`. Here a keyword
//! that is not known makes the schema unreadable, so none is passed over.

use super::routes::Route;
use regex::Regex;
use serde::de::IgnoredAny;
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Object,
    Array,
    String,
    Integer,
    Boolean,
}

#[derive(Debug, Deserialize)]
#[serde(try_from = "String")]
struct Pattern(Regex);

impl TryFrom<String> for Pattern {
    type Error = regex::Error;

    fn try_from(text: String) -> Result<Pattern, regex::Error> {
        Regex::new(&text).map(Pattern)
    }
}

/// The part of JSON Schema that the schemas of the routes use.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Schema {
    #[serde(rename = "$schema", default)]
    _dialect: IgnoredAny,
    #[serde(rename = "$id", default)]
    _id: IgnoredAny,
    #[serde(rename = "title", default)]
    _title: IgnoredAny,
    #[serde(rename = "description", default)]
    _description: IgnoredAny,
    #[serde(rename = "type")]
    kind: Option<Kind>,
    #[serde(rename = "const")]
    only: Option<Value>,
    #[serde(rename = "enum")]
    words: Option<Vec<Value>>,
    pattern: Option<Pattern>,
    minimum: Option<i64>,
    items: Option<Box<Schema>>,
    #[serde(default)]
    properties: BTreeMap<String, Schema>,
    #[serde(default)]
    required: Vec<String>,
}

impl Schema {
    /// Whether `v` fits, whole. It does not say what misfits: that could be a
    /// value of the factory's file.
    pub(crate) fn fits(&self, v: &Value) -> bool {
        let is_kind = self.kind.is_none_or(|kind| match kind {
            Kind::Object => v.is_object(),
            Kind::Array => v.is_array(),
            Kind::String => v.is_string(),
            Kind::Integer => v.is_i64() || v.is_u64(),
            Kind::Boolean => v.is_boolean(),
        });
        let text = v.as_str().unwrap_or_default();
        is_kind
            && self.only.as_ref().is_none_or(|only| only == v)
            && self.words.as_ref().is_none_or(|w| w.contains(v))
            && self.pattern.as_ref().is_none_or(|p| p.0.is_match(text))
            // A number over an i64 is over every minimum.
            && self.minimum.is_none_or(|least| v.as_i64().is_none_or(|n| n >= least))
            && self.required.iter().all(|name| v.get(name).is_some())
            && self.properties.iter().all(|(name, s)| v.get(name).is_none_or(|v| s.fits(v)))
            && self.items.as_ref().is_none_or(|s| v.as_array().into_iter().flatten().all(|v| s.fits(v)))
    }
}

/// The text of the schema that `api/` has of a route's answer.
pub(super) const fn text(route: Route) -> &'static str {
    match route {
        Route::Status => include_str!("../../../../api/read-status.schema.json"),
        Route::Issues => include_str!("../../../../api/read-issues.schema.json"),
        Route::Endings => include_str!("../../../../api/read-endings.schema.json"),
        Route::Events => include_str!("../../../../api/read-events.schema.json"),
        Route::Decisions => include_str!("../../../../api/read-decisions.schema.json"),
        Route::Runs => include_str!("../../../../api/read-runs.schema.json"),
        Route::Run => include_str!("../../../../api/read-run.schema.json"),
        Route::Stop => include_str!("../../../../api/read-stop.schema.json"),
        Route::Log => include_str!("../../../../api/read-log.schema.json"),
    }
}

static ALL: LazyLock<[Schema; 9]> = LazyLock::new(|| {
    Route::ALL.map(|route| serde_json::from_str(text(route)).expect("a schema of api/ reads"))
});

pub(super) fn of(route: Route) -> &'static Schema {
    &ALL[route as usize]
}

/// The schema of one run in the list of the runs.
pub(super) fn of_a_listed_run() -> &'static Schema {
    let list = of(Route::Runs).properties.get("runs");
    list.and_then(|list| list.items.as_deref())
        .expect("the list of the runs has a schema of its runs")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn each_route_has_the_schema_of_its_name() {
        for (at, route) in Route::ALL.into_iter().enumerate() {
            assert_eq!(route as usize, at);
            let schema: Value = serde_json::from_str(text(route)).unwrap();
            let id = schema["$id"].as_str().unwrap();
            assert!(id.ends_with(&format!("/{}.schema.json", route.schema())));
            assert_eq!(schema["title"], format!("GET {}", route.address()));
            assert!(!of(route).fits(&json!({})), "{route:?}");
        }
    }

    #[test]
    fn a_value_that_misfits_in_any_way_does_not_fit() {
        let schema: Schema = serde_json::from_value(json!({
        "type": "object", "required": ["api"], "properties": {
            "api": {"const": 1},
            "word": {"enum": ["a", "b"]},
            "time": {"type": "string", "pattern": "^[0-9]{4}$"},
            "count": {"type": "integer", "minimum": 0},
            "is": {"type": "boolean"},
            "list": {"type": "array", "items": {"type": "object", "required": ["n"]}},
        }}))
        .unwrap();
        for good in [
            json!({"api": 1}),
            json!({"api": 1, "new": "a field of a later release"}),
            json!({"api": 1, "word": "b", "time": "2026", "count": 0, "is": true, "list": []}),
            json!({"api": 1, "count": u64::MAX, "list": [{"n": null}]}),
        ] {
            assert!(schema.fits(&good), "{good}");
        }
        for bad in [
            json!([]),
            json!({}),
            json!({"api": 2}),
            json!({"api": "1"}),
            json!({"api": 1, "word": "c"}),
            json!({"api": 1, "time": "20260"}),
            json!({"api": 1, "time": 2026}),
            json!({"api": 1, "time": null}),
            json!({"api": 1, "count": -1}),
            json!({"api": 1, "count": 0.5}),
            json!({"api": 1, "is": "true"}),
            json!({"api": 1, "list": {}}),
            json!({"api": 1, "list": [{"n": 1}, {}]}),
        ] {
            assert!(!schema.fits(&bad), "{bad}");
        }
    }

    // Harm: a rule that this check does not know is written into api/ and
    // nobody holds the answers to it.
    #[test]
    fn a_schema_with_a_keyword_that_is_not_known_does_not_read() {
        for text in [
            r#"{"maximum": 5}"#,
            r#"{"type": "null"}"#,
            r#"{"pattern": "("}"#,
        ] {
            assert!(serde_json::from_str::<Schema>(text).is_err(), "{text}");
        }
    }
}
