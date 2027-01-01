//! The laws of the run's context (`tehas_plugin_api::ctx`): each sample of
//! api/plugin-ctx.schema.json reads and writes back as it is, a trigger
//! word the host does not know reads as unknown and keeps its word, and
//! what the schema refuses the reader refuses. And the laws of the viewer
//! (floating 6.2): the login is the checked session's, only with the
//! grant, of the code host's shape, only on a press, and a press's result
//! is never shared output.

use serde_json::{json, Value};
use tehas_plugin_api::ctx::{Commit, Ctx, Item, Trigger, Viewer, LOGIN_MAX};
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

/// Law: a pressed ctx carries the session's login, and only with the
/// grant `viewer:login`. Without the grant no login is read at all, so
/// even one out of shape gives a ctx with no viewer.
#[test]
fn a_pressed_ctx_carries_the_session_login_only_with_the_grant() {
    let ctx = Ctx::pressed("octocat", true).expect("a pressed ctx");
    assert_eq!(ctx.trigger, Trigger::Press);
    assert_eq!(ctx.viewer, Some(Viewer::new("octocat").expect("a viewer")));
    assert_eq!(
        doc!(&ctx.text()),
        json!({"trigger": "press", "viewer": {"login": "octocat"}})
    );
    assert_eq!(Ctx::read(&ctx.text()), Ok(ctx));

    let ungranted = Ctx::pressed("octocat", false).expect("a pressed ctx");
    assert_eq!(ungranted.viewer, None);
    assert_eq!(ungranted.text(), r#"{"trigger":"press"}"#);
    for unread in ["", "not a login", "-x"] {
        let ctx = Ctx::pressed(unread, false).expect("the login is not read");
        assert_eq!(ctx.viewer, None, "{unread:?}");
    }

    // With the grant, a login out of shape is an error, never a ctx.
    for bad in ["", "a b", "-x", "\u{0}"] {
        assert!(Ctx::pressed(bad, true).is_err(), "{bad:?}");
    }
}

/// Law: a login is 1 to 39 ASCII letters, digits or `-` with single
/// inner hyphens, and no `[bot]` suffix (the code host's own shape,
/// operator spec 10.1).
#[test]
fn a_viewer_login_out_of_shape_is_refused() {
    assert_eq!(LOGIN_MAX, 39);
    let refused = [
        String::new(),
        "a".repeat(40),
        "-octocat".into(),
        "octo cat".into(),
        "octo@cat".into(),
        "octo/cat".into(),
        "octocät".into(),
        "octo\ncat".into(),
        "octo\u{7f}cat".into(),
        "a-".into(),
        "a--b".into(),
        "-a".into(),
        "octocat[bot]".into(),
    ];
    for login in &refused {
        assert!(Viewer::new(login).is_err(), "{login:?}");
    }
    for login in [
        "a".to_string(),
        "a".repeat(39),
        "octo-cat".into(),
        "Octo9".into(),
        "a-b-c".into(),
    ] {
        let built = Viewer::new(&login);
        assert!(built.is_ok(), "{login:?}");
        assert_eq!(built.expect("the login is in shape").login(), login);
    }
}

/// Law: every read of a viewer login holds the read bound: 1 to 64
/// characters and no control character. A serde read of a `Viewer`, and
/// of a `Ctx` outside `Ctx::read`, refuses an empty login, a login that
/// holds a control character and a login past 64 characters, as
/// `Ctx::read` does. A login of 64 characters reads, and every sample
/// login of api/ still reads.
#[test]
fn a_serde_read_of_a_viewer_holds_the_read_bound() {
    let refused: Vec<String> = vec![
        String::new(),
        "a".repeat(65),
        "\u{0}".into(),
        "oc\u{1}to".into(),
        "oc\nto".into(),
        "oc\u{7f}to".into(),
        "oc\u{9f}to".into(),
    ];
    for login in &refused {
        let text = json!({"login": login}).to_string();
        assert!(
            serde_json::from_str::<Viewer>(&text).is_err(),
            "viewer {login:?}"
        );
        let text = json!({"trigger": "press", "viewer": {"login": login}}).to_string();
        assert!(serde_json::from_str::<Ctx>(&text).is_err(), "ctx {login:?}");
    }
    for login in ["a", &"a".repeat(64), "octocat", "Octo9"] {
        let text = json!({"login": login}).to_string();
        let read = serde_json::from_str::<Viewer>(&text);
        assert_eq!(read.expect(login).login(), login, "{login:?}");
    }
    for name in SAMPLES {
        let text = sample(name);
        serde_json::from_str::<Ctx>(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
    }
    let press: Ctx =
        serde_json::from_str(&sample("press")).expect("the press sample reads through serde");
    assert_eq!(
        press.viewer,
        Some(Viewer::new("octocat").expect("a viewer"))
    );
}

/// Law: a serde read and `Ctx::read` agree on every login: for each
/// login of one table, the press that carries it is read by both paths
/// or refused by both.
#[test]
fn a_serde_read_and_ctx_read_agree_on_every_login() {
    for login in &login_table() {
        let text = json!({"trigger": "press", "viewer": {"login": login}}).to_string();
        let serde = serde_json::from_str::<Ctx>(&text);
        let read = Ctx::read(&text);
        assert_eq!(
            serde.is_ok(),
            read.is_ok(),
            "{login:?}: serde {serde:?}, read {read:?}"
        );
    }
}

/// The logins the reading laws walk: the shapes a read of a press meets,
/// the length bound and the control-character bound included, a login
/// ending in a newline among them.
fn login_table() -> Vec<String> {
    vec![
        String::new(),
        "a".into(),
        "octocat".into(),
        "octocat[bot]".into(),
        "octo cat".into(),
        "oc\ntocat".into(),
        "octo\n".into(),
        "\n".into(),
        "oc\u{7f}cat".into(),
        "oc\u{85}cat".into(),
        "\u{0}".into(),
        "ä".repeat(64),
        "ä".repeat(65),
        "a".repeat(64),
        "a".repeat(65),
        "a".repeat(200),
    ]
}

/// The ways `value` breaks api/plugin-ctx.schema.json, as the repo's
/// checker test/schema.jq prints them: "" when it fits. Called the way
/// `schema_errors` in console/tests/it/common/mod.rs calls it.
fn checker_errors(value: &str) -> String {
    let root = format!("{}/../..", env!("CARGO_MANIFEST_DIR"));
    let out = std::process::Command::new("jq")
        .args([
            "-r",
            "--slurpfile",
            "schema",
            &format!("{root}/api/plugin-ctx.schema.json"),
            "-f",
            &format!("{root}/test/schema.jq"),
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child
                .stdin
                .as_mut()
                .expect("a stdin")
                .write_all(value.as_bytes())?;
            child.wait_with_output()
        })
        .expect("the checker runs");
    assert!(
        out.status.success(),
        "the checker: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("the checker prints text")
}

/// Whether `c` is one of the characters the pattern of `viewer.login`
/// names: the Cc ranges U+0000 to U+001F and U+007F to U+009F.
fn named(c: char) -> bool {
    let cp = c as u32;
    cp <= 0x1F || (0x7F..=0x9F).contains(&cp)
}

/// Law: the `viewer.login` rule of api/plugin-ctx.schema.json, the
/// repo's checker test/schema.jq, and `Ctx::read` agree on the login
/// table: each login, set into the press sample of api/plugin-ctx, is
/// accepted by the checker exactly when `Ctx::read` accepts it. The
/// pattern text is pinned, and the two ranges it names are walked
/// against `char::is_control` over U+0000 to U+00FF: the pattern is the
/// Cc set exactly.
#[test]
fn the_schema_login_pattern_and_the_reader_agree_on_the_login_table() {
    let file = format!(
        "{}/../../api/plugin-ctx.schema.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{file}: {e}"));
    let schema = doc!(&text);
    let login = &schema["properties"]["viewer"]["properties"]["login"];
    assert_eq!(login["minLength"], json!(1), "the least login length");
    assert_eq!(login["maxLength"], json!(64), "the greatest login length");
    assert_eq!(
        login["pattern"].as_str(),
        Some("^[^\u{0}-\u{1F}\u{7F}-\u{9F}]*$"),
        "the pattern of viewer.login names the Cc ranges"
    );
    for cp in 0u32..=0xFF {
        let c = char::from_u32(cp).expect("a scalar value");
        assert_eq!(c.is_control(), named(c), "U+{cp:04X}");
    }
    for login in &login_table() {
        let mut press = doc!(&sample("press"));
        press["viewer"]["login"] = json!(login);
        let text = press.to_string();
        let read = Ctx::read(&text).is_ok();
        let fits = (1..=64).contains(&login.chars().count()) && !login.chars().any(named);
        assert_eq!(read, fits, "{login:?}");
        let errors = checker_errors(&text);
        assert_eq!(errors.is_empty(), read, "{login:?}: checker [{errors}]");
    }
}

/// Law: the form a viewer writes in is unchanged: an object with its one
/// member, and serialize then deserialize gives the same value, for a
/// `Viewer` and for a `Ctx`.
#[test]
fn a_viewer_and_a_ctx_round_trip_through_serde() {
    for login in ["octocat", "a", &"a".repeat(39), "Octo9", "a-b-c"] {
        let viewer = Viewer::new(login).expect(login);
        let text = serde_json::to_string(&viewer).expect("a viewer is JSON");
        assert_eq!(doc!(&text), json!({"login": login}), "{login:?}");
        assert_eq!(serde_json::from_str::<Viewer>(&text).expect(login), viewer);
        let ctx = Ctx::pressed(login, true).expect(login);
        let text = serde_json::to_string(&ctx).expect("a ctx is JSON");
        assert_eq!(serde_json::from_str::<Ctx>(&text).expect(login), ctx);
    }
    // A login of 64 characters is beyond the code host's shape, so it
    // arrives only through a read: it round trips too.
    let login = "a".repeat(64);
    let text = json!({"login": login}).to_string();
    let viewer: Viewer = serde_json::from_str(&text).expect(&login);
    let written = serde_json::to_string(&viewer).expect("a viewer is JSON");
    assert_eq!(doc!(&written), json!({"login": login}), "{login:?}");
    assert_eq!(
        serde_json::from_str::<Viewer>(&written).expect(&login),
        viewer
    );
}

/// Law: a viewer rides only on a press. The clock and hook samples, given
/// a viewer, are refused, and the press sample still reads. The schema
/// does not refuse this, so it is not in `what_the_schema_refuses_the_reader_refuses`.
#[test]
fn a_viewer_on_a_trigger_other_than_press_is_refused() {
    let viewer = r#"{"login":"octocat"}"#;
    for name in ["clock", "hook"] {
        match bent_of(name, "/viewer", viewer) {
            Err(why) => assert_eq!(why, "viewer is only on a press", "{name}"),
            Ok(ctx) => panic!("{name} with a viewer was read: {ctx:?}"),
        }
    }
    for word in ["once", "gate", "call", "tide"] {
        let text = json!({"trigger": word, "viewer": {"login": "octocat"}}).to_string();
        assert!(Ctx::read(&text).is_err(), "{word}");
    }
    let press = Ctx::read(&sample("press")).expect("the press sample reads");
    assert!(press.viewer.is_some());
    assert!(bent_of("press", "/viewer", viewer).is_ok());
}

/// Law: a press's result goes only to the pressing load (floating 6.2 and
/// 6.3), so it is never the shared last good output, with or without a
/// viewer.
#[test]
fn a_press_result_is_never_shared_output() {
    for ctx in [
        Ctx::pressed("octocat", true).unwrap(),
        Ctx::pressed("octocat", false).unwrap(),
        Ctx::read(&sample("press")).unwrap(),
        Ctx::new(Trigger::Press),
    ] {
        assert!(!ctx.output_is_shared(), "{ctx:?}");
    }
    // A viewer on another trigger, which the reader refuses, is not
    // shared either: the rule holds on the ctx, not only on what reads.
    let mut odd = Ctx::new(Trigger::Clock);
    odd.viewer = Some(Viewer::new("octocat").expect("a viewer"));
    assert!(!odd.output_is_shared());
}

/// Law: only a clock run and a run by hand are shared output. A hook, a
/// gate and a call answer whoever asked, and what a word this host does
/// not know stands for, nobody here can say.
#[test]
fn only_a_clock_or_a_hand_run_is_shared_output() {
    for (trigger, shared) in [
        (Trigger::Clock, true),
        (Trigger::Once, true),
        (Trigger::Press, false),
        (Trigger::Hook, false),
        (Trigger::Gate, false),
        (Trigger::Call, false),
        (Trigger::Unknown("tide".into()), false),
    ] {
        let ctx = Ctx::new(trigger);
        assert_eq!(ctx.output_is_shared(), shared, "{:?}", ctx.trigger);
    }
    for (name, shared) in [("clock", true), ("hook", false), ("press", false)] {
        let ctx = Ctx::read(&sample(name)).unwrap();
        assert_eq!(ctx.output_is_shared(), shared, "{name}");
    }
}
