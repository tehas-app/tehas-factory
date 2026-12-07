//! The laws of the run's context (`tehas_plugin_api::ctx`): each sample of
//! api/plugin-ctx.schema.json reads and writes back as it is, a trigger
//! word the host does not know reads as unknown and keeps its word, and
//! what the schema refuses the reader refuses.

use serde_json::{json, Value};
use tehas_plugin_api::ctx::{Commit, Ctx, Item, Trigger};
use tehas_ports::{StableId, WorkOrderId};

const SAMPLES: [&str; 3] = ["clock", "press", "hook"];

fn sample(name: &str) -> String {
    let file = format!(
        "{}/../../api/plugin-ctx.{name}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// The JSON text `text` as a document, to compare two texts by what they
/// say.
macro_rules! doc {
    ($text:expr) => {
        serde_json::from_str::<Value>($text).unwrap()
    };
}

/// The sample `name` with the member at the JSON pointer `at` set to the
/// JSON text `to`, or taken out when `to` is empty, read.
fn bent_of(name: &str, at: &str, to: &str) -> Result<Ctx, String> {
    let mut v = doc!(&sample(name));
    let (parent, key) = at.rsplit_once('/').unwrap();
    let parent = v.pointer_mut(parent).unwrap().as_object_mut().unwrap();
    if to.is_empty() {
        parent.remove(key);
    } else {
        parent.insert(key.to_string(), serde_json::from_str(to).unwrap());
    }
    Ctx::read(&v.to_string())
}

/// The hook's sample, bent so.
fn bent(at: &str, to: &str) -> Result<Ctx, String> {
    bent_of("hook", at, to)
}

#[test]
fn each_sample_reads_and_writes_back_as_it_is() {
    for name in SAMPLES {
        let text = sample(name);
        let ctx = Ctx::read(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(doc!(&ctx.text()), doc!(&text), "{name}");
        assert_eq!(Ctx::read(&ctx.text()), Ok(ctx), "{name}");
    }
}

#[test]
fn the_hook_sample_carries_the_work_order_and_the_items_ids_in_the_ports_types() {
    let ctx = Ctx::read(&sample("hook")).unwrap();
    assert_eq!(ctx.trigger, Trigger::Hook);
    assert_eq!(
        ctx.work_order,
        Some(WorkOrderId::new("018f3e2c-7a41-7d2a-9b6f-3c1d2e4f5a6b").unwrap())
    );
    let item = ctx.item.expect("an item");
    assert_eq!(item.number, "42");
    assert_eq!(
        item.stable_id,
        Some(StableId::new("I_kwDOV9wUYc8AAAABi_XKUg").unwrap())
    );
    assert!(item.url.is_some() && item.parent_stable_id.is_some());
}

#[test]
fn an_unknown_trigger_word_reads_as_unknown_and_keeps_its_word() {
    let ctx = Ctx::read(r#"{"trigger":"tide"}"#).unwrap();
    assert_eq!(ctx.trigger, Trigger::Unknown("tide".into()));
    assert_eq!(ctx.text(), r#"{"trigger":"tide"}"#);
    for (word, t) in [
        ("clock", Trigger::Clock),
        ("press", Trigger::Press),
        ("once", Trigger::Once),
        ("hook", Trigger::Hook),
        ("gate", Trigger::Gate),
        ("call", Trigger::Call),
    ] {
        let ctx = Ctx::read(&json!({ "trigger": word }).to_string()).unwrap();
        assert_eq!(ctx.trigger, t, "{word}");
        assert_eq!(ctx.trigger.word(), word);
    }
}

#[test]
fn a_ctx_is_written_with_what_it_holds_and_nothing_null() {
    let mut ctx = Ctx::new(Trigger::Gate);
    assert_eq!(ctx.text(), r#"{"trigger":"gate"}"#);
    ctx.commit = Some(Commit::new("0123456789abcdef0123456789abcdef01234567").unwrap());
    ctx.item = Some(Item {
        number: "7".into(),
        stable_id: None,
        url: None,
        parent_stable_id: None,
    });
    assert_eq!(
        ctx.text(),
        r#"{"trigger":"gate","commit":"0123456789abcdef0123456789abcdef01234567","item":{"number":"7"}}"#
    );
}

#[test]
fn what_the_schema_refuses_the_reader_refuses() {
    let v4 = "018f3e2c-7a41-4d2a-9b6f-3c1d2e4f5a6b";
    let refused: Vec<(&str, Result<Ctx, String>)> = vec![
        (
            "a version 4 work order",
            bent("/workOrder", &json!(v4).to_string()),
        ),
        (
            "an upper case work order",
            bent("/workOrder", r#""018F3E2C-7A41-7D2A-9B6F-3C1D2E4F5A6B""#),
        ),
        ("an empty stable id", bent("/item/stableId", r#""""#)),
        (
            "a stable id past 256",
            bent("/item/stableId", &json!("a".repeat(257)).to_string()),
        ),
        ("a null url", bent("/item/url", "null")),
        ("an http url", bent("/item/url", r#""http://x.test/""#)),
        (
            "a url with a user part",
            bent("/item/url", r#""https://user@x.test/""#),
        ),
        (
            "a url with a space",
            bent("/item/url", r#""https://x.test/a b""#),
        ),
        ("a member it does not name", bent("/ticket", "1")),
        (
            "an item's member it does not name",
            bent("/item/page", r#""x""#),
        ),
        ("no trigger", bent("/trigger", "")),
        ("an empty trigger", bent("/trigger", r#""""#)),
        ("a short commit", bent("/commit", r#""0123456""#)),
        ("an empty number", bent("/item/number", r#""""#)),
        ("a null head", bent("/head", "null")),
    ];
    for (what, got) in refused {
        assert!(got.is_err(), "{what}: {got:?}");
    }
    let edge = bent("/item/parentStableId", &json!("a".repeat(256)).to_string());
    assert!(edge.is_ok(), "{edge:?}");
}

#[test]
fn a_clock_out_of_its_bounds_is_refused() {
    let read = |at: &str, to: &str| bent_of("clock", at, to);
    assert!(Ctx::read(&sample("clock")).is_ok());
    assert!(read("/clock/missed", "0").is_err());
    assert!(read("/clock/missed", "1001").is_err());
    assert!(read("/clock/missed", "1000").is_ok());
    assert!(read("/clock/due", r#""2026-12-07 05:00:00""#).is_err());
    assert!(read("/clock/due", r#""2026-12-07T05:00:00+00:00""#).is_err());
    assert!(read("/clock/local", r#""2026-12-07T07:00:00""#).is_err());
    assert!(read("/clock/zone", r#""""#).is_err());
    assert!(read("/clock/zone", "").is_err());
}
