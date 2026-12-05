//! An answer's allowlist: what of a published file a tool copies into its
//! answer, and `pick`, the copy.
//!
//! A spec serialises as the allowlist was written before it had a type:
//! `true` for a scalar, `{}` for a map of counts, an object of keys, and a
//! list of one for each member of a list. The schema tests read it that way.

use serde::ser::{Serialize, SerializeMap, SerializeSeq, Serializer};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// What of a value an answer keeps.
#[derive(Debug, Clone, PartialEq)]
pub enum Spec {
    /// A scalar, as the file wrote it. An object, a list or null is left out.
    Keep,
    /// A map of the file's own words to counts. It is kept whole when every
    /// value is a whole number from 0, and left out otherwise, so a malformed
    /// file is served as a group that counted nothing of the kind.
    Counts,
    /// An object: these keys, each kept by its own spec.
    Keys(BTreeMap<String, Spec>),
    /// A list: each member kept by this spec, a member it drops left out.
    Each(Box<Spec>),
}

impl Spec {
    /// An object whose keys are all scalars.
    pub fn keys(names: &[&str]) -> Spec {
        Spec::Keys(names.iter().map(|k| (k.to_string(), Spec::Keep)).collect())
    }

    pub fn each(member: Spec) -> Spec {
        Spec::Each(Box::new(member))
    }

    /// This object with `key` kept by `spec`. A spec that is no object is
    /// returned as it was.
    pub fn with(mut self, key: &str, spec: Spec) -> Spec {
        if let Spec::Keys(m) = &mut self {
            m.insert(key.to_string(), spec);
        }
        self
    }

    /// The spec of `key` in this object.
    pub fn get(&self, key: &str) -> Option<&Spec> {
        match self {
            Spec::Keys(m) => m.get(key),
            _ => None,
        }
    }

    /// The keys of this object and their specs, in key order.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &Spec)> {
        let m = match self {
            Spec::Keys(m) => Some(m),
            _ => None,
        };
        m.into_iter().flatten().map(|(k, s)| (k.as_str(), s))
    }

    /// The part of `src` this spec keeps, or None when it keeps nothing.
    /// `src` is a file's JSON as it was published, read by no type: the copy
    /// keeps a scalar as the file wrote it, whatever its type.
    pub fn pick(&self, src: &Value) -> Option<Value> {
        match (self, src) {
            (_, Value::Null) => None,
            (Spec::Keep, Value::Object(_) | Value::Array(_)) => None,
            (Spec::Keep, v) => Some(v.clone()),
            (Spec::Counts, Value::Object(m)) => m
                .iter()
                .map(|(k, v)| v.as_u64().map(|_| (k.clone(), v.clone())))
                .collect::<Option<Map<String, Value>>>()
                .map(Value::Object),
            (Spec::Keys(s), Value::Object(m)) => Some(Value::Object(
                s.iter()
                    .filter_map(|(k, sub)| Some((k.clone(), sub.pick(m.get(k)?)?)))
                    .collect(),
            )),
            (Spec::Each(sub), Value::Array(a)) => {
                Some(Value::Array(a.iter().filter_map(|v| sub.pick(v)).collect()))
            }
            _ => None,
        }
    }
}

impl Serialize for Spec {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Spec::Keep => s.serialize_bool(true),
            Spec::Counts => s.serialize_map(Some(0))?.end(),
            Spec::Keys(m) => {
                let mut out = s.serialize_map(Some(m.len()))?;
                for (k, v) in m {
                    out.serialize_entry(k, v)?;
                }
                out.end()
            }
            Spec::Each(sub) => {
                let mut out = s.serialize_seq(Some(1))?;
                out.serialize_element(sub)?;
                out.end()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn it_serialises_as_the_allowlist_was_written() {
        let spec = Spec::keys(&["a"])
            .with("n", Spec::Counts)
            .with("rows", Spec::each(Spec::keys(&["b"])))
            .with("words", Spec::each(Spec::Keep));
        assert_eq!(
            serde_json::to_value(&spec).unwrap(),
            json!({"a": true, "n": {}, "rows": [{"b": true}], "words": [true]})
        );
    }

    #[test]
    fn a_scalar_is_kept_as_written_and_nothing_else_is() {
        for v in [json!("x"), json!(3), json!(-1.5), json!(false)] {
            assert_eq!(Spec::Keep.pick(&v), Some(v.clone()));
        }
        for v in [json!(null), json!({"a": 1}), json!([1])] {
            assert_eq!(Spec::Keep.pick(&v), None);
        }
    }

    #[test]
    fn an_object_keeps_only_its_named_keys_with_a_value() {
        let spec = Spec::keys(&["a", "b", "c"]).with("d", Spec::keys(&["e"]));
        let src = json!({"a": 1, "b": null, "c": {"x": 1}, "d": {"e": "y", "f": 2}, "z": 3});
        assert_eq!(spec.pick(&src), Some(json!({"a": 1, "d": {"e": "y"}})));
        assert_eq!(spec.pick(&json!([1])), None);
        assert_eq!(spec.pick(&json!("a")), None);
    }

    #[test]
    fn a_list_keeps_each_member_its_spec_keeps() {
        let spec = Spec::each(Spec::Keep);
        assert_eq!(
            spec.pick(&json!([1, null, {"a": 1}, "w"])),
            Some(json!([1, "w"]))
        );
        assert_eq!(spec.pick(&json!({"a": 1})), None);
    }

    #[test]
    fn counts_are_kept_whole_or_not_at_all() {
        assert_eq!(
            Spec::Counts.pick(&json!({"a": 1, "b": 0})),
            Some(json!({"a": 1, "b": 0}))
        );
        for bad in [
            json!({"a": 1, "b": -1}),
            json!({"a": 1.5}),
            json!({"a": "1"}),
        ] {
            assert_eq!(Spec::Counts.pick(&bad), None, "{bad}");
        }
        assert_eq!(Spec::Counts.pick(&json!({})), Some(json!({})));
        assert_eq!(Spec::Counts.pick(&json!([1])), None);
    }

    #[test]
    fn a_key_is_found_and_listed() {
        let spec = Spec::keys(&["b", "a"]).with("c", Spec::Counts);
        assert_eq!(spec.get("c"), Some(&Spec::Counts));
        assert_eq!(spec.get("z"), None);
        assert_eq!(Spec::Keep.get("a"), None);
        let names: Vec<&str> = spec.entries().map(|(k, _)| k).collect();
        assert_eq!(names, ["a", "b", "c"]);
    }
}
