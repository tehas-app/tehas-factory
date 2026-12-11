//! The schemas of api/ that plugins add, checked with the keywords they use:
//! the tests hold the manifest's reader and `tehas plugin`'s samples to them.

use serde_json::{json, Value};

/// Whether `v` fits `s`. A keyword this does not know fails the test, so
/// none is passed over. `$ref` names another file of api/, which
/// console/tests/events_contract.rs resolves: here it adds nothing.
pub fn fits(v: &Value, s: &Value) -> bool {
    let s = s.as_object().unwrap();
    let known = [
        "$schema",
        "$id",
        "$ref",
        "title",
        "description",
        "type",
        "const",
        "enum",
        "required",
        "additionalProperties",
        "properties",
        "items",
        "minimum",
        "maximum",
        "minLength",
        "maxLength",
        "pattern",
        "maxItems",
        "uniqueItems",
        "contains",
        "dependentSchemas",
        "not",
        "allOf",
        "anyOf",
        "if",
        "then",
        "else",
        "minItems",
        "prefixItems",
        "maxProperties",
        "propertyNames",
        "default",
    ];
    for key in s.keys() {
        assert!(known.contains(&key.as_str()), "the schema uses {key}");
    }
    let ty = |t: &Value| match t.as_str().unwrap() {
        "object" => v.is_object(),
        "array" => v.is_array(),
        "string" => v.is_string(),
        "integer" => v.is_u64() || v.is_i64(),
        "null" => v.is_null(),
        "boolean" => v.is_boolean(),
        other => panic!("type {other}"),
    };
    let types = match s.get("type") {
        None => vec![],
        Some(Value::Array(list)) => list.iter().collect(),
        Some(t) => vec![t],
    };
    if !types.is_empty() && !types.into_iter().any(ty) {
        return false;
    }
    if s.get("const").is_some_and(|c| c != v) {
        return false;
    }
    if s.get("enum")
        .and_then(Value::as_array)
        .is_some_and(|words| !words.contains(v))
    {
        return false;
    }
    if s.get("not").is_some_and(|n| fits(v, n)) {
        return false;
    }
    if let Some(list) = s.get("allOf").and_then(Value::as_array) {
        if !list.iter().all(|p| fits(v, p)) {
            return false;
        }
    }
    if let Some(list) = s.get("anyOf").and_then(Value::as_array) {
        if !list.iter().any(|p| fits(v, p)) {
            return false;
        }
    }
    // if/then/else: the then arm when the if fits, the else arm when it does not.
    if let Some(p) = s.get("if") {
        let branch = if fits(v, p) {
            s.get("then")
        } else {
            s.get("else")
        };
        if branch.is_some_and(|b| !fits(v, b)) {
            return false;
        }
    }
    if let Some(n) = v.as_f64() {
        if s.get("minimum")
            .and_then(Value::as_f64)
            .is_some_and(|m| n < m)
            || s.get("maximum")
                .and_then(Value::as_f64)
                .is_some_and(|m| n > m)
        {
            return false;
        }
    }
    if let Some(text) = v.as_str() {
        let len = text.chars().count() as u64;
        if s.get("minLength")
            .and_then(Value::as_u64)
            .is_some_and(|m| len < m)
            || s.get("maxLength")
                .and_then(Value::as_u64)
                .is_some_and(|m| len > m)
        {
            return false;
        }
        if let Some(p) = s.get("pattern").and_then(Value::as_str) {
            if !regex::Regex::new(p).unwrap().is_match(text) {
                return false;
            }
        }
    }
    if let Some(list) = v.as_array() {
        if s.get("minItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| (list.len() as u64) < m)
        {
            return false;
        }
        if s.get("maxItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| list.len() as u64 > m)
        {
            return false;
        }
        if s.get("uniqueItems") == Some(&json!(true))
            && list.iter().enumerate().any(|(i, x)| list[..i].contains(x))
        {
            return false;
        }
        if let Some(prefix) = s.get("prefixItems").and_then(Value::as_array) {
            if !list.iter().zip(prefix).all(|(x, p)| fits(x, p)) {
                return false;
            }
        }
        if let Some(item) = s.get("items") {
            if !list.iter().all(|x| fits(x, item)) {
                return false;
            }
        }
        if let Some(c) = s.get("contains") {
            if !list.iter().any(|x| fits(x, c)) {
                return false;
            }
        }
    }
    if let Some(m) = v.as_object() {
        if s.get("maxProperties")
            .and_then(Value::as_u64)
            .is_some_and(|n| (m.len() as u64) > n)
        {
            return false;
        }
        // A map's keys, each a string held to the schema there.
        if let Some(names) = s.get("propertyNames") {
            if !m.keys().all(|k| fits(&json!(k), names)) {
                return false;
            }
        }
        let props = s.get("properties").and_then(Value::as_object);
        if let Some(req) = s.get("required").and_then(Value::as_array) {
            if !req.iter().all(|k| m.contains_key(k.as_str().unwrap())) {
                return false;
            }
        }
        for (k, x) in m {
            match props.and_then(|p| p.get(k)) {
                Some(sub) if !fits(x, sub) => return false,
                Some(_) => {}
                None if s.get("additionalProperties") == Some(&json!(false)) => return false,
                // A map: the key is free and the value keeps to the schema
                // in additionalProperties, which is a schema, not false.
                None => {
                    if let Some(ap) = s.get("additionalProperties") {
                        if ap != &json!(true) && !fits(x, ap) {
                            return false;
                        }
                    }
                }
            }
        }
        if let Some(deps) = s.get("dependentSchemas").and_then(Value::as_object) {
            for (k, sub) in deps {
                if m.contains_key(k) && !fits(v, sub) {
                    return false;
                }
            }
        }
    }
    true
}

/// A file of api/, read as JSON.
pub fn api(name: &str) -> Value {
    let file = format!("{}/../../api/{name}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap()
}

/// Every object of a schema is closed: an unknown field is refused, at
/// every level. A map (`additionalProperties` a schema) is open in its
/// keys — the key is data, like an action id — and closed in its values,
/// which the schema there bounds.
pub fn closed(s: &Value) {
    // An object of another file is closed there.
    if s["type"] == "object" && s.get("$ref").is_none() {
        match s.get("additionalProperties") {
            Some(v) if v == &json!(false) => {}
            Some(v) if v.is_object() => closed(v),
            other => panic!("not closed: {other:?} in {s}"),
        }
    }
    for key in ["properties", "dependentSchemas"] {
        if let Some(p) = s[key].as_object() {
            p.values().for_each(closed);
        }
    }
    if s["items"].is_object() {
        closed(&s["items"]);
    }
    for key in ["allOf", "anyOf"] {
        if let Some(p) = s[key].as_array() {
            p.iter().for_each(closed);
        }
    }
    for key in ["not", "if", "then", "else"] {
        if s[key].is_object() {
            closed(&s[key]);
        }
    }
}

#[test]
fn the_samples_of_tehas_plugin_fit_its_schema() {
    let s = api("plugin.schema.json");
    assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema");
    assert_eq!(
        s["$id"],
        "https://github.com/tehas-app/tehas-factory/api/plugin.schema.json"
    );
    closed(&s);
    for name in ["sample", "empty", "refused", "ready", "off", "adapter"] {
        assert!(fits(&api(&format!("plugin.{name}.json")), &s), "{name}");
    }
    let mut built = api("plugin.ready.json");
    built["plugins"][0]["state"] = json!("built");
    assert!(!fits(&built, &s));
    let mut more = api("plugin.sample.json");
    more["plugins"][0]["label"] = json!("Floorplan");
    assert!(!fits(&more, &s));
    let mut v2 = api("plugin.sample.json");
    v2["plugins"][0]["grants"][0] = json!("gate:verify");
    assert!(!fits(&v2, &s));
    // An adapter's package digest and the serial it was accepted under.
    let mut filled = api("plugin.ready.json");
    filled["plugins"][0]["package_sha256"] = json!("a".repeat(64));
    filled["plugins"][0]["vetted_serial"] = json!(7);
    assert!(fits(&filled, &s), "a digested adapter under a serial");
    let mut short = api("plugin.sample.json");
    short["plugins"][0]["package_sha256"] = json!("abc");
    assert!(!fits(&short, &s), "a digest that is not a whole sha");
    let mut under = api("plugin.sample.json");
    under["plugins"][0]["vetted_serial"] = json!(-1);
    assert!(!fits(&under, &s), "a serial under zero");
    let mut word = api("plugin.sample.json");
    word["plugins"][0]["vetted_serial"] = json!("seven");
    assert!(!fits(&word, &s), "a serial that is text");
}

/// The adapter's row: the kind adapter, the pin's tag, commit and digests,
/// no URL and no package digest; a plugin's row has none of the pin's
/// fields. The top level names the adapter, and the list holds four
/// plugins and the adapter at most.
#[test]
fn the_adapter_row_fits_the_schema_of_tehas_plugin() {
    let s = api("plugin.schema.json");
    let doc = api("plugin.adapter.json");
    assert_eq!(doc["plugins"][1]["kind"], "adapter");
    assert!(fits(&doc, &s));
    let with = |f: &dyn Fn(&mut Value)| {
        let mut d = doc.clone();
        f(&mut d);
        fits(&d, &s)
    };
    // A pin that could not be read: refused, the pin's values null.
    assert!(with(&|d| {
        let a = &mut d["plugins"][1];
        a["state"] = json!("refused");
        a["refusal"] = json!("this release's adapter pin cannot be read");
        for k in ["tag", "commit", "asset_sha256", "component_sha256"] {
            a[k] = json!(null);
        }
    }));
    assert!(
        !with(&|d| d["plugins"][1]["commit"] = json!(null)),
        "ready with no commit"
    );
    assert!(
        !with(&|d| d["plugins"][0]["commit"] = json!(null)),
        "a plugin with no commit"
    );
    for k in ["tag", "commit", "asset_sha256", "component_sha256"] {
        assert!(
            !with(&|d| {
                d["plugins"][1].as_object_mut().unwrap().remove(k);
            }),
            "an adapter with no {k}"
        );
    }
    for (k, v) in [
        ("tag", json!("v1.0.0-rc.5")),
        ("asset_sha256", json!("a".repeat(64))),
        ("component_sha256", json!("a".repeat(64))),
    ] {
        assert!(
            !with(&|d| d["plugins"][0][k] = v.clone()),
            "a plugin with {k}"
        );
    }
    assert!(!with(
        &|d| d["plugins"][1]["package_sha256"] = json!("a".repeat(64))
    ));
    assert!(!with(
        &|d| d["plugins"][1]["url"] = json!("https://github.com/a/b")
    ));
    assert!(!with(&|d| d["plugins"][1]["state"] = json!("off")));
    assert!(!with(&|d| d["plugins"][1]["tag"] = json!("1.0.0")));
    assert!(!with(&|d| d["plugins"][1]["commit"] = json!("0123abc")));
    assert!(!with(
        &|d| d["plugins"][1]["asset_sha256"] = json!("A".repeat(64))
    ));
    assert!(!with(&|d| d["plugins"][0]["kind"] = json!("annex")));
    assert!(!with(&|d| {
        d["plugins"][0].as_object_mut().unwrap().remove("kind");
    }));
    assert!(!with(&|d| {
        d.as_object_mut().unwrap().remove("adapter");
    }));
    assert!(!with(&|d| d["adapter"] = json!("GitHub")));
    // Four plugins and the adapter, and no more.
    let plugin = doc["plugins"][0].clone();
    assert!(with(&|d| {
        let list = d["plugins"].as_array_mut().unwrap();
        for _ in 0..3 {
            list.insert(0, plugin.clone());
        }
    }));
    assert!(!with(&|d| {
        let list = d["plugins"].as_array_mut().unwrap();
        for _ in 0..4 {
            list.insert(0, plugin.clone());
        }
    }));
}

/// A plugin an annex delivered (tehas-app/tehas-factory#4479): no URL of
/// its own, the annex it came in, and its standing, embedded with no
/// reason or none with one. A URL is still one of https when given, and
/// the annex a name, never an object.
#[test]
fn a_plugin_an_annex_delivered_fits_the_schema_of_tehas_plugin() {
    let s = api("plugin.schema.json");
    let mut embedded = api("plugin.ready.json");
    let row = &mut embedded["plugins"][0];
    row["url"] = json!(null);
    row["annex"] = json!("obeya");
    row["grants"] = json!([]);
    row["package_sha256"] = json!("a".repeat(64));
    row["standing"] = json!("embedded");
    row["standing_why"] = json!(null);
    row["last_run"] = json!(null);
    row["tokens_today"] = json!(0);
    assert!(fits(&embedded, &s), "an embedded plugin");
    let mut none = embedded.clone();
    none["plugins"][0]["state"] = json!("refused");
    none["plugins"][0]["refusal"] = json!("the annex obeya is refused");
    none["plugins"][0]["standing"] = json!("none");
    none["plugins"][0]["standing_why"] = json!("the annex obeya is refused");
    assert!(fits(&none, &s), "a delivered plugin standing none");
    let mut http = embedded.clone();
    http["plugins"][0]["url"] = json!("http://example.org");
    assert!(!fits(&http, &s), "a URL not of https");
    let mut object = embedded.clone();
    object["plugins"][0]["annex"] = json!({"name": "obeya"});
    assert!(!fits(&object, &s), "an annex that is no name");
    let mut why = embedded.clone();
    why["plugins"][0]["standing_why"] = json!("a reason");
    assert!(!fits(&why, &s), "embedded with a reason");
    let mut bare = none.clone();
    bare["plugins"][0]["standing_why"] = json!(null);
    assert!(!fits(&bare, &s), "none with no reason");
}

#[test]
fn the_samples_of_tehas_plugin_review_fit_its_schema() {
    let s = api("plugin-review.schema.json");
    assert_eq!(
        s["$id"],
        "https://github.com/tehas-app/tehas-factory/api/plugin-review.schema.json"
    );
    closed(&s);
    for name in ["sample", "refused"] {
        assert!(
            fits(&api(&format!("plugin-review.{name}.json")), &s),
            "{name}"
        );
    }
    let mut more = api("plugin-review.sample.json");
    more["asks"][0]["value"] = json!("x");
    assert!(!fits(&more, &s));
    let mut yes = api("plugin-review.sample.json");
    yes["asks"][0]["granted"] = json!("yes");
    assert!(!fits(&yes, &s));
}

#[test]
fn the_samples_of_tehas_plugin_skills_fit_its_schema() {
    let s = api("plugin-skills.schema.json");
    assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema");
    assert_eq!(
        s["$id"],
        "https://github.com/tehas-app/tehas-factory/api/plugin-skills.schema.json"
    );
    closed(&s);
    let sample = api("plugin-skills.sample.json");
    for name in ["sample", "empty"] {
        assert!(
            fits(&api(&format!("plugin-skills.{name}.json")), &s),
            "{name}"
        );
    }
    let broken: [(&str, Value); 4] = [
        ("label", json!(null)),
        ("chats", json!([])),
        ("sha256", json!("abc")),
        ("text", json!("x".repeat(8193))),
    ];
    for (field, v) in broken {
        let mut b = sample.clone();
        b["skills"][0][field] = v;
        assert!(!fits(&b, &s), "{field}");
    }
    // A skill's text may be as long as a skill's file.
    let mut long = sample.clone();
    long["skills"][0]["text"] = json!("x".repeat(8192));
    assert!(fits(&long, &s));
    // A skill may name every chat the host has, the annexes' included
    // (#4479): a chat is a host's own name or an annex name of the grammar.
    let mut every = sample.clone();
    let mut hosts: Vec<&str> = super::manifest::CHATS.to_vec();
    hosts.push("obeya");
    hosts.push("bodyshop");
    every["skills"][0]["chats"] = json!(hosts);
    assert!(fits(&every, &s));
    for chat in super::manifest::CHATS.iter().chain(["obeya"].iter()) {
        let mut one = sample.clone();
        one["chat"] = json!(chat);
        assert!(fits(&one, &s), "{chat}");
    }
    for not in ["annex", "Slack", "a_b", "2obeya"] {
        let mut one = sample.clone();
        one["chat"] = json!(not);
        assert!(!fits(&one, &s), "{not} is no chat host");
        let mut many = sample.clone();
        many["skills"][0]["chats"] = json!([not]);
        assert!(!fits(&many, &s), "{not} in chats");
    }
}

/// The context a plugin's run is told. Nothing writes it now; the schema
/// and its samples stay for the plugins still being built, and this holds
/// them to each other.
#[test]
fn the_samples_of_a_plugin_context_fit_its_schema() {
    let s = api("plugin-context.schema.json");
    assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema");
    assert_eq!(
        s["$id"],
        "https://github.com/tehas-app/tehas-factory/api/plugin-context.schema.json"
    );
    closed(&s);
    for name in ["refresh", "hook", "call"] {
        assert!(
            fits(&api(&format!("plugin-context.{name}.json")), &s),
            "{name}"
        );
    }
    // The least each kind may be: nothing granted beyond the run itself.
    let commit = "0123456789abcdef0123456789abcdef01234567";
    for (kind, trigger) in [("refresh", "host"), ("hook", "host"), ("call", "mcp")] {
        let mut least = json!({"kind": kind, "trigger": trigger, "commit": commit});
        if kind == "call" {
            least["tool"] = json!("find-doc");
        }
        assert!(fits(&least, &s), "{least}");
    }
    let mut person = api("plugin-context.refresh.json");
    person["login"] = json!("someone");
    assert!(!fits(&person, &s));
    let mut refresh = api("plugin-context.hook.json");
    refresh["kind"] = json!("refresh");
    assert!(!fits(&refresh, &s), "only a hook names a pull request");
    let mut model = api("plugin-context.hook.json");
    model["model"] = json!({"id": "plugin", "tokens": 5});
    assert!(!fits(&model, &s), "a hook has no model");
    let mut tool = api("plugin-context.refresh.json");
    tool["tool"] = json!("find-doc");
    assert!(!fits(&tool, &s), "only a call names a tool");
    let mut model = api("plugin-context.call.json");
    model["model"] = json!({"id": "plugin", "tokens": 5});
    assert!(!fits(&model, &s), "a call has no model");
    let mut none = api("plugin-context.refresh.json");
    none["model"]["tokens"] = json!(0);
    assert!(!fits(&none, &s), "a budget of no tokens");
    let mut short = api("plugin-context.call.json");
    short["commit"] = json!("0123");
    assert!(!fits(&short, &s), "a commit is a whole sha");
    let mut gone = api("plugin-context.call.json");
    gone["trigger"] = json!("tick");
    assert!(!fits(&gone, &s), "a trigger the schema does not name");
}

#[test]
fn a_keyword_the_check_does_not_know_fails() {
    let got = std::panic::catch_unwind(|| fits(&json!(1), &json!({"oneOf": []})));
    assert!(got.is_err());
}

/// The keywords the manifest's schema added: each is checked, not passed
/// over, and each is proven both ways, so a check that never fires cannot
/// ride along green.
#[test]
fn the_keywords_of_the_manifest_schema_are_checked_both_ways() {
    // allOf: both arms must hold.
    let both = json!({"allOf": [{"type": "integer"}, {"minimum": 2}]});
    assert!(fits(&json!(3), &both));
    assert!(!fits(&json!(1), &both), "under the minimum");
    assert!(!fits(&json!("3"), &both), "not an integer");
    // anyOf: one arm is enough, and neither is none.
    let either = json!({"anyOf": [{"type": "integer"}, {"type": "string"}]});
    assert!(fits(&json!(3), &either));
    assert!(fits(&json!("x"), &either));
    assert!(!fits(&json!(true), &either), "neither arm");
    // if/then/else: the then arm when the if holds, the else when it does not.
    let arms = json!({
        "if": {"properties": {"kind": {"const": "a"}}, "required": ["kind"]},
        "then": {"required": ["block"]},
        "else": {"not": {"required": ["block"]}},
    });
    assert!(fits(&json!({"kind": "a", "block": {}}), &arms));
    assert!(
        !fits(&json!({"kind": "a"}), &arms),
        "the then arm does not hold"
    );
    assert!(fits(&json!({"kind": "b"}), &arms));
    assert!(
        !fits(&json!({"kind": "b", "block": {}}), &arms),
        "the else arm does not hold"
    );
    // minItems: the bound is inclusive on the floor.
    let some = json!({"type": "array", "minItems": 1});
    assert!(fits(&json!(["x"]), &some));
    assert!(!fits(&json!([]), &some), "empty passes minItems");
    // A map: any key, values kept to the schema. false is the closed case.
    let map = json!({"type": "object", "additionalProperties": {"type": "string"}});
    assert!(fits(&json!({"left-pad": "x", "ms": "y"}), &map));
    assert!(
        !fits(&json!({"left-pad": 1}), &map),
        "a value of the wrong shape"
    );
    assert!(!fits(&json!([]), &map), "a map is an object");
    // maxProperties: the count is what is bounded.
    let two = json!({"type": "object", "maxProperties": 2});
    assert!(fits(&json!({"a": 1, "b": 2}), &two));
    assert!(fits(&json!({}), &two));
    assert!(
        !fits(&json!({"a": 1, "b": 2, "c": 3}), &two),
        "over the bound"
    );
}

/// The messages of a plugin's view (host/fun/kit/plugin-view.js): each
/// sample fits its schema, a view's messages are closed, and each bound a
/// schema states refuses one step past it.
#[test]
fn the_samples_of_a_plugin_views_messages_fit_their_schemas() {
    let id = |n: &str| format!("https://github.com/tehas-app/tehas-factory/api/{n}.schema.json");
    let samples: [(&str, &[&str]); 11] = [
        ("plugin-view-ready", &["sample"]),
        ("plugin-view-context", &["sample", "industry"]),
        ("plugin-view-press", &["sample"]),
        ("plugin-view-output", &["sample", "empty"]),
        ("plugin-view-answer", &["result", "refused"]),
        ("plugin-view-error", &["sample"]),
        ("plugin-view-request", &["sample", "upload"]),
        ("plugin-view-subscribe", &["sample"]),
        ("plugin-view-response", &["sample"]),
        ("plugin-view-event", &["sample"]),
        ("plugin-view-end", &["refused", "reload", "no-relay"]),
    ];
    for (name, of) in samples {
        let s = api(&format!("{name}.schema.json"));
        assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema");
        assert_eq!(s["$id"], id(name));
        for sample in of {
            let v = api(&format!("{name}.{sample}.json"));
            assert!(fits(&v, &s), "{name}.{sample}");
            assert_eq!(v["v"], 1, "{name}.{sample}");
        }
        let mut later = api(&format!("{name}.{}.json", of[0]));
        later["v"] = json!(2);
        assert!(!fits(&later, &s), "{name}: a later version");
        let mut other = api(&format!("{name}.{}.json", of[0]));
        other["type"] = json!("module");
        assert!(!fits(&other, &s), "{name}: another type");
    }
    // A view's messages are closed: a field of its own, a confirm among
    // them, is refused.
    let ready = api("plugin-view-ready.schema.json");
    closed(&ready);
    let press = api("plugin-view-press.schema.json");
    assert_eq!(press["additionalProperties"], json!(false));
    let sample = api("plugin-view-press.sample.json");
    let mut confirmed = sample.clone();
    confirmed["confirmed"] = json!(true);
    assert!(!fits(&confirmed, &press));
    let mut extra = api("plugin-view-ready.sample.json");
    extra["at"] = json!(1);
    assert!(!fits(&extra, &ready));
    let broken: [(&str, Value); 7] = [
        ("action", json!("Refresh")),
        ("action", json!("a".repeat(17))),
        ("nonce", json!("5F0C2A9E4B7D13C86A2E9F01D4B3C7A8")),
        ("nonce", json!("5f0c2a9e4b7d13c86a2e9f01d4b3c7a")),
        ("args", json!([])),
        ("args", json!(null)),
        ("v", json!("1")),
    ];
    for (field, v) in broken {
        let mut b = sample.clone();
        b[field] = v.clone();
        assert!(!fits(&b, &press), "{field} {v}");
    }
    let mut long = sample.clone();
    long["action"] = json!("a".repeat(16));
    assert!(fits(&long, &press));
    // An answer has a result or an error, never both and never neither.
    let answer = api("plugin-view-answer.schema.json");
    let mut both = api("plugin-view-answer.result.json");
    both["error"] = json!({"code": "failed", "text": "The run failed."});
    assert!(!fits(&both, &answer));
    let mut neither = api("plugin-view-answer.result.json");
    neither.as_object_mut().unwrap().remove("result");
    assert!(!fits(&neither, &answer));
    // A null result is a result.
    let mut null = api("plugin-view-answer.result.json");
    null["result"] = Value::Null;
    assert!(fits(&null, &answer));
    // A later release may add an error code: the schema takes a word it
    // does not list, so a reader reads it as a refusal, not a misfit.
    let error = api("plugin-view-error.schema.json");
    let mut code = api("plugin-view-error.sample.json");
    code["code"] = json!("later-code");
    assert!(fits(&code, &error));
    code["code"] = json!("Later");
    assert!(!fits(&code, &error));
    let mut text = api("plugin-view-error.sample.json");
    text["text"] = json!("x".repeat(140));
    assert!(fits(&text, &error));
    text["text"] = json!("x".repeat(141));
    assert!(!fits(&text, &error));
    // A host's message may gain a field in a later release.
    let output = api("plugin-view-output.schema.json");
    let mut more = api("plugin-view-output.sample.json");
    more["later"] = json!(1);
    assert!(fits(&more, &output));
    let mut file = api("plugin-view-output.sample.json");
    file["files"]["a.txt"] = json!(1);
    assert!(!fits(&file, &output));
    let mut at = api("plugin-view-output.sample.json");
    at["run"]["at"] = json!("yesterday");
    assert!(!fits(&at, &output));
}

/// The host's context on ready is closed, with exactly its six fields and
/// nothing of the person: the part is null when industry shows the view, and
/// the framed version is null when the frame has no versioned path.
#[test]
fn the_context_of_a_ready_is_closed_and_names_no_person() {
    let context = api("plugin-view-context.schema.json");
    closed(&context);
    assert_eq!(context["additionalProperties"], json!(false));
    let required: Vec<&str> = context["required"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(
        required,
        ["type", "v", "part", "view", "theme", "locale", "protocol", "framed"]
    );
    let sample = api("plugin-view-context.sample.json");
    for field in ["person", "token", "session", "user"] {
        let mut more = sample.clone();
        more[field] = json!("x");
        assert!(!fits(&more, &context), "a context with {field}");
    }
    for (field, bad) in [
        ("part", json!("Acme")),
        ("view", json!("Room")),
        ("theme", json!("<b>")),
        ("locale", json!("fi FI")),
        ("protocol", json!(0)),
        ("framed", json!("../1")),
    ] {
        let mut b = sample.clone();
        b[field] = bad.clone();
        assert!(!fits(&b, &context), "{field} {bad}");
    }
    let mut none = sample.clone();
    none.as_object_mut().unwrap().remove("framed");
    assert!(
        !fits(&none, &context),
        "a context without its framed version"
    );
}

/// A view's annex calls (`request` and `subscribe`) are closed, and a path
/// is relative to the annex's own API root: a letter or a digit first, no
/// scheme, authority, fragment, backslash, whitespace or control character,
/// and no dot or dot dot segment. A query may follow `?`. Only the five
/// methods are taken.
#[test]
fn a_views_annex_calls_are_closed_and_relative() {
    let request = api("plugin-view-request.schema.json");
    closed(&request);
    assert_eq!(request["additionalProperties"], json!(false));
    let subscribe = api("plugin-view-subscribe.schema.json");
    closed(&subscribe);
    assert_eq!(subscribe["additionalProperties"], json!(false));
    let sample = api("plugin-view-request.sample.json");
    let path = |schema: &Value, base: &Value, p: &str| {
        let mut v = base.clone();
        v["path"] = json!(p);
        fits(&v, schema)
    };
    let takes = |p: &str| path(&request, &sample, p);
    assert!(takes("f/1/t/2"));
    assert!(takes("f/1/live?since=3"));
    for bad in [
        "/api/x",
        "//evil.example/x",
        "https://evil.example/x",
        "http:x",
        "../x",
        "a/../b",
        "./a",
        "a/./b",
        "a\\b",
        "a b",
        "a#f",
        "a\u{1}b",
        "",
        "a//b",
        "a/%2e%2e/b",
        "a/%252e/b",
        "a/..;x",
        "a/\u{FF0E}\u{FF0E}/b",
        "a/%EF%BC%8E/b",
        "a/\u{2025}/b",
        "a\u{FE68}b",
        "a/..%3Bx/b",
    ] {
        assert!(!takes(bad), "{bad}");
    }
    assert!(takes("a?q=a%2Fb"), "an encoded slash in the query");
    assert!(takes(&format!("f/{}", "x".repeat(2046))), "at 2048");
    assert!(
        !takes(&format!("f/{}", "x".repeat(2047))),
        "a path over 2048"
    );
    // The method is one of the five, in their own case.
    for method in ["get", "CONNECT"] {
        let mut m = sample.clone();
        m["method"] = json!(method);
        assert!(!fits(&m, &request), "method {method}");
    }
    // Closed: a field of the view's own, a credential among them, is refused.
    let mut extra = sample.clone();
    extra["credential"] = json!("x");
    assert!(!fits(&extra, &request));
    let mut bad_id = sample.clone();
    bad_id["id"] = json!("a.b");
    assert!(!fits(&bad_id, &request), "an id with a dot");
    let mut long_id = sample.clone();
    long_id["id"] = json!("a".repeat(33));
    assert!(!fits(&long_id, &request), "an id over 32");
    // A subscribe is a call of the same shape: closed, the same path law,
    // and no method of its own.
    let sub = api("plugin-view-subscribe.sample.json");
    assert!(path(&subscribe, &sub, "f/1/live"));
    for bad in ["/live", "a/../b", "https://evil.example/x", "a#f"] {
        assert!(!path(&subscribe, &sub, bad), "subscribe {bad}");
    }
    let mut method = sub.clone();
    method["method"] = json!("GET");
    assert!(!fits(&method, &subscribe), "a subscribe names no method");
}

/// The host's annex answers (`response`, `event` and `end`) are open: a
/// field may be added in a later release. A status is a number of the
/// class range, an event's data is the annex's own text, and `end` takes a
/// code of the error grammar, one it does not list among them.
#[test]
fn an_annex_answer_and_stream_are_open_and_bounded() {
    let response = api("plugin-view-response.schema.json");
    let event = api("plugin-view-event.schema.json");
    let end = api("plugin-view-end.schema.json");
    // A status is an integer of 100 to 599, the class range the annex's
    // own HTTP answers.
    let status = |v: Value| {
        let mut r = api("plugin-view-response.sample.json");
        r["status"] = v;
        fits(&r, &response)
    };
    assert!(status(json!(100)));
    assert!(status(json!(599)));
    assert!(!status(json!(99)), "a status under 100");
    assert!(!status(json!(600)), "a status over 599");
    assert!(!status(json!("200")), "a status that is text");
    // A response's body is any JSON value.
    let mut body = api("plugin-view-response.sample.json");
    for value in [json!(null), json!([1, 2]), json!("text")] {
        body["body"] = value.clone();
        assert!(fits(&body, &response), "a body of {value}");
    }
    // An event's data is a string, the bytes of the annex's event as sent.
    let mut data = api("plugin-view-event.sample.json");
    data["data"] = json!(1);
    assert!(!fits(&data, &event), "data that is a number");
    data["data"] = json!({"at": 1});
    assert!(!fits(&data, &event), "data that is an object");
    // A word of the error grammar: a code the release does not list fits,
    // so a view reads it as an end and not a misfit, and only this grammar.
    let mut why = api("plugin-view-end.refused.json");
    why["why"] = json!("refused");
    assert!(fits(&why, &end));
    why["why"] = json!("later-reason");
    assert!(fits(&why, &end), "a reason added in a later release");
    why["why"] = json!("Refused");
    assert!(!fits(&why, &end), "a reason with a capital");
    // Host messages are open: a field may be added in a later release, and
    // a view ignores one it does not know.
    for (name, schema, base) in [
        (
            "response",
            &response,
            api("plugin-view-response.sample.json"),
        ),
        ("event", &event, api("plugin-view-event.sample.json")),
        ("end", &end, api("plugin-view-end.refused.json")),
    ] {
        let mut later = base.clone();
        later["later"] = json!(1);
        assert!(fits(&later, schema), "a field added on {name}");
    }
}
