//! The schemas of api/ that plugins add, checked with the keywords they use:
//! the tests hold the manifest's reader and `tehas plugin`'s samples to them.

use serde_json::{json, Value};

include!("schema/api.rs");
include!("schema/fits.rs");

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

/// A schema has one kind of number: 2.0 is 2 there and a whole number, so
/// the manifest's schema takes what its reader refuses.
#[test]
fn a_whole_number_with_a_point_is_whole_to_a_schema() {
    assert!(fits(&json!(2.0), &json!({"const": 2, "type": "integer"})));
    assert!(!fits(&json!(2.5), &json!({"type": "integer"})));
    assert!(!fits(&json!(3.0), &json!({"const": 2})));
}

/// `contains` alone wants one, and its bounds count the items that fit.
#[test]
fn the_items_a_list_contains_are_counted() {
    let two = json!({"contains": {"const": "a"}, "minContains": 0, "maxContains": 2});
    for (list, takes) in [
        (json!([]), true),
        (json!(["a", "b", "a"]), true),
        (json!(["a", "a", "a"]), false),
    ] {
        assert_eq!(fits(&list, &two), takes, "{list}");
    }
    assert!(!fits(&json!(["b"]), &json!({"contains": {"const": "a"}})));
}

/// The least number of keys is one of an object, and says nothing of a list.
#[test]
fn the_keys_an_object_has_at_least_are_counted() {
    let one = json!({"minProperties": 1});
    assert!(fits(&json!({"a": 1}), &one));
    assert!(!fits(&json!({}), &one));
    assert!(fits(&json!([]), &one));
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

/// A plugin pinned at a version: the tag and its note, and a commit unless
/// the row is refused or off, as one that nobody granted yet has none.
#[test]
fn a_version_row_fits_the_schema_and_only_an_ungranted_one_has_no_commit() {
    let s = api("plugin.schema.json");
    let row = |f: &dyn Fn(&mut Value)| {
        let mut d = api("plugin.ready.json");
        d["plugins"][0]["version"] = json!("v1.2.0");
        d["plugins"][0]["version_note"] = Value::Null;
        f(&mut d["plugins"][0]);
        fits(&d, &s)
    };
    assert!(row(&|_| {}));
    assert!(row(&|p| p["version_note"] = json!("not checked since")));
    assert!(row(&|p| p["version"] = json!("v1.2.0-rc.1")));
    assert!(!row(&|p| p["version"] = json!("main")), "no version");
    assert!(!row(&|p| p["commit"] = Value::Null), "ready at no commit");
    assert!(row(&|p| {
        p["commit"] = Value::Null;
        p["state"] = json!("refused");
        p["refusal"] = json!("not granted yet");
    }));
    let without = |field: &'static str| {
        row(&|p| {
            p.as_object_mut().unwrap().remove(field);
        })
    };
    assert!(!without("version"), "a note of no version");
    assert!(!without("version_note"));
    let mut plain = api("plugin.refused.json");
    plain["plugins"][0]["commit"] = Value::Null;
    assert!(!fits(&plain, &s), "a commit pin always has its commit");
}

/// `external` is a boolean a row may leave out: without it the plugin is
/// not external. A row that says false fits too.
#[test]
fn a_row_may_leave_external_out_and_a_false_fits_too() {
    let s = api("plugin.schema.json");
    let with = |v: Option<Value>| {
        let mut d = api("plugin.sample.json");
        let row = d["plugins"][0].as_object_mut().unwrap();
        row.remove("external");
        row.extend(v.map(|v| ("external".to_string(), v)));
        fits(&d, &s)
    };
    assert!(with(None), "a row without the field");
    assert!(with(Some(json!(true))));
    assert!(with(Some(json!(false))), "a row that says false");
    for other in [json!("yes"), json!(0), Value::Null] {
        assert!(!with(Some(other.clone())), "{other} is no boolean");
    }
}

/// The released industry 2.1.0 and 2.2.0 read the adapter's row with its
/// fields closed and refuse the whole row for one they do not know. So no
/// row of the samples has a field the schema of 2.2 does not know, whatever
/// its name, and each fits that schema: all but the one that says external.
#[test]
fn only_an_external_row_has_a_field_the_schema_of_2_2_does_not_know() {
    let new = api("plugin.schema.json");
    // `api/plugin.schema.json` of the tag v2.2.1, byte for byte (blob
    // d6e2a64ac19e): a copy kept to test against, never changed.
    let old: Value = serde_json::from_str(include_str!("schema/plugin.schema.2.2.json")).unwrap();
    let known = &old["properties"]["plugins"]["items"]["properties"];
    let mut external = Vec::new();
    for name in ["sample", "empty", "refused", "ready", "off", "adapter"] {
        let doc = api(&format!("plugin.{name}.json"));
        for (i, p) in doc["plugins"].as_array().unwrap().iter().enumerate() {
            let mut one = doc.clone();
            one["plugins"] = json!([p]);
            assert!(fits(&one, &new), "{name} {i}");
            if p.get("external") == Some(&json!(true)) {
                assert!(!fits(&one, &old), "{name} {i}: 2.2 knows no external");
                external.push((name, i));
                continue;
            }
            let row = p.as_object().unwrap();
            let unknown: Vec<_> = row.keys().filter(|k| known.get(k).is_none()).collect();
            assert!(
                unknown.is_empty(),
                "plugin.{name}.json, row {i}: 2.2 does not know {unknown:?}. A released \
                 industry (2.1.0, 2.2.0) refuses the adapter's row for one unknown field: \
                 leave it out of the row of a plugin that is not external"
            );
            assert!(fits(&one, &old), "{name} {i} against the schema of 2.2");
        }
    }
    assert_eq!(external, [("ready", 0)]);
}

/// The adapter's row: the kind adapter, the pin's tag, commit and digests,
/// no URL and no package digest; a plugin's row has none of the pin's
/// fields. The top level names the adapter. The list has no bound of its
/// own: TEHAS_PLUGINS_MAX bounds the pins, and an annex adds its plugins.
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
    // The row carries the serial it is shown under, when a list or the
    // release's default entry covers the adapter and the pinned commit.
    assert!(
        with(&|d| d["plugins"][1]["vetted_serial"] = json!(9)),
        "an adapter row under a serial"
    );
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
    // No bound on the rows: 42 pins, the default most, and the adapter.
    let plugin = doc["plugins"][0].clone();
    assert!(with(&|d| {
        let list = d["plugins"].as_array_mut().unwrap();
        for _ in 0..41 {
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
    let mut tag = api("plugin-review.sample.json");
    tag["version"] = json!("v1.2.0");
    assert!(fits(&tag, &s));
    tag["version"] = json!("main");
    assert!(!fits(&tag, &s), "a branch is no version");
    let mut more = api("plugin-review.sample.json");
    more["asks"][0]["value"] = json!("x");
    assert!(!fits(&more, &s));
    let mut yes = api("plugin-review.sample.json");
    yes["asks"][0]["granted"] = json!("yes");
    assert!(!fits(&yes, &s));
}

#[test]
fn the_samples_of_tehas_plugin_check_fit_its_schema() {
    let s = api("plugin-check.schema.json");
    assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema");
    assert_eq!(
        s["$id"],
        "https://github.com/tehas-app/tehas-factory/api/plugin-check.schema.json"
    );
    closed(&s);
    for name in ["ok", "refused"] {
        assert!(
            fits(&api(&format!("plugin-check.{name}.json")), &s),
            "{name}"
        );
    }
    let mut more = api("plugin-check.ok.json");
    more["extra"] = json!(1);
    assert!(!fits(&more, &s), "the schema takes a key it does not name");
    let mut short = api("plugin-check.ok.json");
    short["manifest_sha256"] = json!("0123");
    assert!(!fits(&short, &s), "a sha256 that is not a whole one");
    let mut named = api("plugin-check.refused.json");
    named["name"] = json!("Demo Plugin");
    assert!(!fits(&named, &s), "a name of no grammar");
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
    // A skill's id, here and as a grant, is what the reader takes (#5728).
    let p = api("plugin.schema.json");
    let (whole, over) = ("a".repeat(64), "a".repeat(65));
    for id in ["grill", "greet2", "a-name-of-more-than-16", "a--b", &whole]
        .into_iter()
        .chain(["", "a_b", "Grill", "greet2-", "greet2--b", &over])
    {
        let mut one = sample.clone();
        one["skills"][0]["id"] = json!(id);
        let mut granted = api("plugin.sample.json");
        granted["plugins"][0]["grants"][0] = json!(format!("skill:{id}"));
        let takes = crate::plugin::is_skill_id(id);
        assert_eq!(fits(&one, &s), takes, "{id}");
        assert_eq!(fits(&granted, &p), takes, "skill:{id}");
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
    // 2.1 drops industry's ticket wizard (tehas-app/tehas-factory#4886):
    // wizard names no chat host, and no listing names it.
    for not in ["annex", "wizard", "Slack", "a_b", "2obeya"] {
        let mut one = sample.clone();
        one["chat"] = json!(not);
        assert!(!fits(&one, &s), "{not} is no chat host");
        let mut many = sample.clone();
        many["skills"][0]["chats"] = json!([not]);
        assert!(!fits(&many, &s), "{not} in chats");
    }
}

#[test]
fn the_samples_of_tehas_plugin_views_fit_its_schema() {
    let s = api("plugin-views.schema.json");
    assert_eq!(s["$schema"], "https://json-schema.org/draft/2020-12/schema");
    assert_eq!(
        s["$id"],
        "https://github.com/tehas-app/tehas-factory/api/plugin-views.schema.json"
    );
    closed(&s);
    let sample = api("plugin-views.sample.json");
    for name in ["sample", "empty"] {
        assert!(
            fits(&api(&format!("plugin-views.{name}.json")), &s),
            "{name}"
        );
    }
    let with = |list: &str, field: &str, v: Value| {
        let mut b = sample.clone();
        b[list][0][field] = v;
        b
    };
    for (list, field, v) in [
        ("views", "plugin", json!("Hoststats")),
        ("views", "commit", json!("abc")),
        ("views", "version", json!("main")),
        ("views", "label", json!("")),
        ("views", "label", json!("x".repeat(241))),
        ("views", "method", json!("html")),
        ("views", "open", json!("tab")),
        ("views", "reads", json!("host")),
        ("views", "acts", json!(null)),
        (
            "views",
            "acts",
            json!([{"name": "refresh", "from": "self"}]),
        ),
        (
            "views",
            "acts",
            json!([{"name": "a", "from": "view", "label": "A"}]),
        ),
        ("views", "menu", json!(null)),
        ("views", "area", json!("left")),
        ("views", "order", json!(-1)),
        ("views", "more", json!(1)),
        ("groups", "title", json!(null)),
        ("groups", "area", json!(null)),
        ("left_out", "why", json!("")),
        ("left_out", "why", json!("x".repeat(501))),
    ] {
        let b = with(list, field, v);
        assert!(!fits(&b, &s), "{list} {field}: {}", b[list][0][field]);
    }
    for (field, v) in [
        ("version", json!(null)),
        ("area", json!(null)),
        ("group", json!(null)),
        ("order", json!(u64::MAX)),
        ("reads", json!([])),
        ("reads", json!([{"name": "live:status", "from": "factory"}])),
        // The longest a label comes to: each of its characters as a code.
        (
            "label",
            json!("\\u{e0001}".repeat(super::manifest::LABEL_MAX)),
        ),
    ] {
        assert!(fits(&with("views", field, v.clone()), &s), "{field}: {v}");
    }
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
        (
            "plugin-view-output",
            &["sample", "empty", "nested", "too-large"],
        ),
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
    for (field, bad) in [
        ("of", json!(0)),
        ("of", json!("2")),
        ("files", json!([{"name": "a.txt"}])),
        ("files", json!([{"name": "a.txt", "bytes": -1}])),
        ("files", json!([{"name": 1, "bytes": 1}])),
        ("files", json!(vec![json!({"name": "a", "bytes": 1}); 201])),
    ] {
        let mut left = api("plugin-view-output.too-large.json");
        left["too_large"][field] = bad.clone();
        assert!(!fits(&left, &output), "too_large.{field} {bad}");
    }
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
