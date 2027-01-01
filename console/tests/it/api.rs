//! `tehas api`: what this factory speaks, for a program to read first. Run as
//! a host runs it: bin/tehas, this build's console, the real store where a
//! case has one. api/api.schema.json says what the object holds, and the
//! samples beside it, api/api.nopoll.json, api/api.nolog.json and
//! api/api.sample.json, are what the command prints. Moved from
//! test/api_test.sh.
//!
//! To write the samples again from the command after a change to it:
//!   TEHAS_SAMPLES_WRITE=1 cargo test --locked -p console --test api

use crate::common;

use common::*;
use std::fs;
use std::path::PathBuf;
use tehas_core::home::State;
use tehas_core::testing::{copy_exe, write_exe, GIT_BIN};
use tehas_core::time::now;

/// A host as the shell's reset() left it: a git stub that answers nothing,
/// the minimal instance, and no home at all: no store, no app. The host is
/// served: its programs reach the ports' fake over the real sockets, and
/// the gh of the PATH is the denied one.
fn host(name: &str) -> (World, Stand) {
    let w = World::new(&format!("api-{name}"));
    w.stub(GIT_BIN, "");
    instance_env(&w, MINIMAL);
    fs::remove_dir_all(&w.home).unwrap();
    let s = w.serve(served_world());
    (w, s)
}

/// `host`, for the cases that read no record of the site.
fn host_plain(name: &str) -> World {
    let (w, _s) = host(name);
    w
}

/// instance.env with these lines, and no app made for it (T_APP_WORLD=0):
/// the file only, where `World::instance` also stands the app's world.
fn instance_env(w: &World, lines: &[&str]) {
    let mut text = lines.join("\n");
    if !text.is_empty() {
        text.push('\n');
    }
    fs::write(w.t().join("instance/instance.env"), text).unwrap();
}

/// The minimal instance with more settings after it, file only: see
/// `instance_env` for why this does not use `World::minimal`.
fn minimal_env(w: &World, more: &[&str]) {
    let mut lines = MINIMAL.to_vec();
    lines.extend_from_slice(more);
    instance_env(w, &lines);
}

/// The real store in the home with a fresh database (t_store_home): the
/// store program and its database, without the account ids
/// `World::store_home` also writes.
fn fresh_store_home(w: &World) {
    fs::create_dir_all(w.home.join("libexec")).unwrap();
    copy_exe(w.t().join("store-bin"), w.home.join("libexec/store")).unwrap();
    w.store_db();
}

/// What install.sh writes beside the pages.
fn installed(w: &World, line: &str) {
    w.home_file("docs/version.txt", &format!("{line}\n"));
}

/// The app's login on the host.
fn millwright(w: &World) {
    w.home_file(w.at().state(State::BotLogin), "millbot[bot]\n");
}

fn api(w: &World, words: &[&str]) -> Run {
    w.tehas("api", words)
}

/// bin/tehas api as a shell snippet with these words.
fn api_sh(w: &World, rest: &str) -> Run {
    w.sh(&format!(
        "{} api {rest}",
        root().join("bin/tehas").display()
    ))
}

/// A poll on the store at `at`, 24 seconds long, of 3 site calls of which
/// 2 went through the adapter, with its writes by kind when given.
fn poll_record(w: &World, at: i64, writes: Option<&str>, starts: &str) {
    let started = (at - 24).to_string();
    let mut words = vec![
        "poll-record",
        "--started",
        &started,
        "--cpu-ms",
        "3100",
        "--calls",
        "3",
        "--adapter",
        "2",
        "--starts",
        starts,
    ];
    if let Some(writes) = writes {
        words.extend(["--writes", writes]);
    }
    let r = w.store_at(at, &words);
    assert_eq!(r.rc, 0, "no poll recorded: {}", r.out);
}

/// A word as a jq string.
fn q(word: &str) -> String {
    serde_json::to_string(word).unwrap()
}

fn api_file(name: &str) -> PathBuf {
    root().join("api").join(name)
}

/// The ways a value breaks api/api.schema.json; "" when it fits.
fn fits(text: &str) -> String {
    schema_errors("api", text)
}

/// The words of api/features.txt as one JSON array.
fn pinned_features() -> String {
    let words: Vec<String> = read(&api_file("features.txt"))
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(str::to_string)
        .collect();
    serde_json::to_string(&words).unwrap()
}

/// The rows of api/renames-1.0.tsv of this kind, as (old, new).
fn renames(kind: &str) -> Vec<(String, String)> {
    read(&api_file("renames-1.0.tsv"))
        .lines()
        .filter_map(|l| {
            let mut f = l.split('\t');
            (f.next() == Some(kind)).then(|| {
                let old = f.next().unwrap_or("").to_string();
                let new = f.next().unwrap_or("").to_string();
                (old, new)
            })
        })
        .collect()
}

#[test]
fn json_the_version_the_release_the_repository_and_the_features() {
    let (w, s) = host("version");
    installed(&w, "v0.8.0+cb6912a");
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let o = &r.out;
    assert_eq!(
        jq("{api, tehas, commit, repo, millwright}", o),
        r#"{"api":1,"tehas":"v0.8.0","commit":"cb6912a","repo":"acme/widget","millwright":null}"#
    );
    assert_eq!(raw(r#"has("fixer")"#, o), "false");
    assert_eq!(raw(".features | type", o), "array");
    assert_eq!(raw(r#".features | all(type == "string")"#, o), "true");
    let words = raw(r#".features | join(" ")"#, o);
    has(&words, "status");
    assert_eq!(raw(r#".features | index("fixer-grant")"#, o), "null");
    has(&words, "limit");
    has(&words, "drain");
    assert_eq!(jq(r#".features | index("refresh-conflicts")"#, o), "null");
    for word in [
        "analytics",
        "state-move",
        "clean",
        "mcp-dashboard-keys",
        "state-check",
        "finish",
        "status-versions",
        "state-copy",
        "state-load",
        "host-bridge",
        "cycle-writes",
        "settings-rules",
        "start-order",
        "host-message",
        "refresh-pr",
    ] {
        has(&words, word);
    }
    for gone in [
        "store-copy",
        "host-message-health",
        "refresh-pr-starts",
        "refresh-pr-lane",
        "refresh-pr-json",
    ] {
        assert_eq!(
            format!(
                "{gone} {}",
                jq(&format!(".features | index({})", q(gone)), o)
            ),
            format!("{gone} null")
        );
    }
    assert_eq!(raw(".features | last", o), "read-interface");
    assert_eq!(raw(".features | length", o), "41");
    assert_eq!(raw(r#".features | index("host-bridge-tokens")"#, o), "null");
    // Every word of features is in the manual's example and has its own
    // entry, with what it is, in the manual's row of features.
    let page = read(&root().join("host/docs/api.md"));
    let row = page
        .lines()
        .filter(|l| l.starts_with("| `features` |"))
        .collect::<Vec<_>>()
        .join("\n");
    // The line of `features` alone: `flags` names some of the words too.
    let example = page
        .lines()
        .find(|l| l.trim_start().starts_with("\"features\": ["))
        .expect("the example has its features on one line");
    for word in raw(".features[]", o).lines() {
        has(example, &format!("\"{word}\""));
        has(&row, &format!("`{word}` ("));
    }
    // The guide to updating from 0.30.x names the old words to say what
    // replaced them; the rest of the manual names only the new ones.
    let mut pages: Vec<PathBuf> = fs::read_dir(root().join("host/docs"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "md"))
        .collect();
    pages.sort();
    let mut manual = String::new();
    for p in pages {
        let mut skip = false;
        for line in read(&p).lines() {
            if line == "### Updating from 0.30.x to 1.0" {
                skip = true;
                continue;
            }
            if skip && line.starts_with("##") {
                skip = false;
            }
            if !skip {
                manual.push_str(line);
                manual.push('\n');
            }
        }
    }
    for old in [
        "refresh-pr-starts",
        "refresh-pr-lane",
        "refresh-pr-json",
        "host-message-health",
        "`store-copy`",
    ] {
        lacks(&manual, old);
    }
    assert_eq!(raw(r#"has("refreshScan")"#, o), "false");
    assert_eq!(w.calls(GIT_BIN), "");
    assert!(
        s.asked().is_empty(),
        "the api asked the site: {:?}",
        s.asked()
    );
    assert!(s.writes().is_empty(), "the api wrote: {:?}", s.writes());
}

#[test]
fn json_every_word_and_field_of_0_30_is_still_there_or_a_row_of_the_renames_file() {
    let w = host_plain("renames");
    installed(&w, "v0.8.0+cb6912a");
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let o = &r.out;
    let words = renames("word");
    let fields = renames("field");
    let expect = |name: &str, has: String, row: bool| {
        assert_eq!(
            format!("{name}: {has} {}", if row { "row" } else { "" }),
            format!("{name}: {}", if row { "false row" } else { "true " })
        );
    };
    // What v0.30.6, the last 0.30 release, printed: the base 1.0 updates
    // from. panels left core in 2.0, with no renames row, so it is not here.
    for word in [
        "status",
        "limit",
        "drain",
        "history",
        "export",
        "refresh-conflicts",
        "analytics",
        "state-move",
        "mcp-dashboard-keys",
        "clean",
        "disk",
        "state-check",
        "finish",
        "status-versions",
        "store-copy",
        "state-load",
        "freeze",
        "host-bridge",
        "cycle-writes",
        "settings-rules",
        "start-order",
        "host-message",
        "refresh-pr",
        "host-message-health",
        "refresh-pr-starts",
        "refresh-pr-lane",
        "refresh-pr-sweep",
        "refresh-pr-json",
        "host-start",
    ] {
        let row = words.iter().any(|(old, _)| old == word);
        let has = jq(&format!(".features | index({}) != null", q(word)), o);
        expect(word, has, row);
    }
    for key in [
        "api",
        "tehas",
        "commit",
        "repo",
        "features",
        "millwright",
        "fixer",
        "refreshScan",
        "poll",
    ] {
        let row = fields.iter().any(|(old, _)| *old == format!("api.{key}"));
        let has = jq(&format!("has({})", q(key)), o);
        expect(key, has, row);
    }
    // A word or a field that took the old one's place is there.
    for (_, new) in words.iter().filter(|(_, new)| !new.is_empty()) {
        assert_eq!(
            format!(
                "{new}: {}",
                jq(&format!(".features | index({}) != null", q(new)), o)
            ),
            format!("{new}: true")
        );
    }
    for (_, new) in &fields {
        if let Some(key) = new.strip_prefix("api.") {
            assert_eq!(
                format!("{key}: {}", jq(&format!("has({})", q(key)), o)),
                format!("{key}: true")
            );
        }
    }
}

#[test]
fn json_flags_names_every_registered_feature_lean_on_and_the_building_ones_off() {
    let w = host_plain("flags");
    installed(&w, "v0.8.0+cb6912a");
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    // Lean ships in 2.4 and its switch is on with the line left out, so the
    // host of the minimal instance reports it on, and its word is in features.
    assert_eq!(
        jq(".flags", &r.out),
        r#"{"plugins":false,"adapter":true,"adapter-upstream":true,"lean":true,"work-orders":false,"remote-runner":false,"adapter-egress":false,"read-interface":false}"#
    );
    assert_eq!(
        raw(r#".features | index("adapter-egress")"#, &r.out),
        "null"
    );
    // The shipped words come next, in the registry's order: the three 2.1
    // ships, the word of the upstream's bot login that closed 2.1's list,
    // 2.3's plugin-take, then lean and the read interface, which ship after them.
    assert_eq!(
        raw(r#".features[-6:] | join(" ")"#, &r.out),
        "adapter adapter-upstream adapter-upstream-login plugin-take lean read-interface"
    );
    assert_eq!(
        raw(r#"keys_unsorted | join(" ")"#, &r.out),
        "api tehas commit repo features flags millwright poll store project"
    );
    let r = api(&w, &[]);
    has(
        &r.out,
        "flags       plugins=off adapter=on adapter-upstream=on lean=on work-orders=off remote-runner=off adapter-egress=off read-interface=off",
    );
}

#[test]
fn json_plugins_on_in_a_release_shows_it_on_in_flags() {
    // The hold is lifted: the switch rules in a release, with no test
    // variable, and the line prints it on.
    let w = host_plain("plugins-on");
    installed(&w, "v0.8.0+cb6912a");
    minimal_env(&w, &["TEHAS_PLUGIN=on"]);
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(raw(r#".flags.plugins"#, &r.out), "true");
    let r = api(&w, &[]);
    has(&r.out, "flags       plugins=on adapter=on adapter-upstream=on lean=on work-orders=off remote-runner=off adapter-egress=off read-interface=off");
}

#[test]
fn json_a_test_that_turns_a_building_feature_on_sees_it_on_in_flags_only() {
    let w = host_plain("orders-test");
    installed(&w, "v0.8.0+cb6912a");
    minimal_env(&w, &["TEHAS_WORK_ORDERS=on"]);
    w.set_env(&["TEHAS_TEST_FEATURES=work-orders"]);
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        jq(".flags", &r.out),
        r#"{"plugins":false,"adapter":true,"adapter-upstream":true,"lean":true,"work-orders":true,"remote-runner":false,"adapter-egress":false,"read-interface":false}"#
    );
    assert_eq!(raw(r#".features | index("work-orders")"#, &r.out), "null");
}

#[test]
fn tehas_lean_off_is_refused_with_78_and_names_the_only_driver() {
    let w = host_plain("lean-off");
    installed(&w, "v0.8.0+cb6912a");
    minimal_env(&w, &["TEHAS_LEAN=off"]);
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "TEHAS_LEAN is off and lean has been the only driver since 2.4",
    );
}

#[test]
fn a_building_feature_switched_on_is_refused_with_78_and_its_name() {
    let w = host_plain("orders-on");
    installed(&w, "v0.8.0+cb6912a");
    minimal_env(&w, &["TEHAS_WORK_ORDERS=on"]);
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "work-orders is still being built");
}

#[test]
fn json_the_millwright_is_the_apps_login_when_the_factory_has_one() {
    let w = host_plain("millwright");
    installed(&w, "v0.8.0+cb6912a");
    millwright(&w);
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        jq(r#"[.millwright, has("fixer")]"#, &r.out),
        r#"["millbot[bot]",false]"#
    );
}

#[test]
fn without_json_prints_the_millwrights_login() {
    let w = host_plain("millwright-text");
    installed(&w, "v0.8.0+cb6912a");
    millwright(&w);
    let r = api(&w, &[]);
    has(&r.out, "millwright  millbot[bot]");
    lacks(&r.out, "fixer");
}

#[test]
fn json_a_checkout_without_a_tag_has_a_commit_and_no_release() {
    let w = host_plain("checkout");
    installed(&w, "cb6912a");
    let r = api(&w, &["--json"]);
    assert_eq!(jq("[.tehas, .commit]", &r.out), r#"[null,"cb6912a"]"#);
}

#[test]
fn json_a_release_install_has_the_tag_and_no_commit() {
    let w = host_plain("release");
    installed(&w, "v0.10.2");
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(jq("[.tehas, .commit]", &r.out), r#"["v0.10.2",null]"#);
}

#[test]
fn without_json_a_release_install_prints_the_tag_with_no_commit() {
    let w = host_plain("release-text");
    installed(&w, "v0.10.2");
    let r = api(&w, &[]);
    has(&r.out, "tehas       v0.10.2");
    lacks(&r.out, "(");
}

#[test]
fn json_an_install_with_no_version_file_has_neither() {
    let w = host_plain("no-version");
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(jq("[.api, .tehas, .commit]", &r.out), "[1,null,null]");
}

#[test]
fn json_prints_one_object_and_nothing_else() {
    let w = host_plain("one-object");
    installed(&w, "v0.8.0+cb6912a");
    let r = api_sh(&w, "--json 2>/dev/null");
    assert_eq!(jq_checked(&["-s", "length"], &r.out), "1");
}

#[test]
fn json_the_last_polls_figures_and_the_hours_sums_from_the_store() {
    let w = host_plain("poll");
    fresh_store_home(&w);
    installed(&w, "v0.8.0+cb6912a");
    let at = now();
    poll_record(&w, at, None, "0");
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let o = &r.out;
    assert_eq!(raw(".poll.last.cpuMs", o), "3100");
    assert_eq!(raw(".poll.last.gh", o), "3");
    assert_eq!(raw(".poll.last.adapter", o), "2");
    assert_eq!(raw(".poll.last.starts", o), "0");
    assert_eq!(raw(".poll.last.wallMs > 0", o), "true");
    assert_eq!(raw(".poll.last.at", o), at.to_string());
    assert_eq!(raw(".poll.last.ageMin", o), "0");
    assert_eq!(
        raw("[.poll.hour.polls, .poll.hour.cpuMs] | @json", o),
        "[1,3100]"
    );
    // No count was given, so the writes are not on record: null, not 0.
    assert_eq!(raw(".poll.last.writes | type", o), "null");
    assert_eq!(raw(".poll.hour.writes | type", o), "null");
    assert_eq!(raw(".poll.last.kinds | type", o), "null");
}

#[test]
fn json_the_writes_of_the_last_poll_by_kind() {
    let w = host_plain("writes");
    fresh_store_home(&w);
    installed(&w, "v0.8.0+cb6912a");
    let at = now();
    poll_record(&w, at, Some("1,1,1,0"), "2");
    let r = api(&w, &["--json"]);
    let o = &r.out;
    assert_eq!(raw(".poll.last.writes", o), "3");
    assert_eq!(raw(".poll.last.starts", o), "2");
    assert_eq!(
        jq(
            "[.poll.last.kinds.label, .poll.last.kinds.comment, .poll.last.kinds.edit, .poll.last.kinds.other]",
            o
        ),
        "[1,1,1,0]"
    );
    assert_eq!(raw(".poll.hour.writes", o), "3");
}

#[test]
fn without_json_the_poll_line_of_the_store_under_the_millwrights() {
    let w = host_plain("poll-text");
    fresh_store_home(&w);
    installed(&w, "v0.8.0+cb6912a");
    let at = now();
    poll_record(&w, at, None, "0");
    let r = api(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "poll        last 2");
    has(
        &r.out,
        " s wall, 3.1 s CPU, 3 calls; last hour 1 poll, 3.1 s CPU",
    );
}

#[test]
fn a_factory_with_no_poll_on_record_says_null_and_prints_no_poll_line() {
    let w = host_plain("no-poll");
    fresh_store_home(&w);
    installed(&w, "v0.8.0+cb6912a");
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(raw(".poll | type", &r.out), "null");
    let r = api(&w, &[]);
    lacks(&r.out, "poll ");
}

#[test]
fn a_store_that_cannot_answer_is_no_poll_on_record_and_still_exits_0() {
    let w = host_plain("store-corrupt");
    fresh_store_home(&w);
    installed(&w, "v0.8.0+cb6912a");
    let store = w.home.join("libexec/store");
    fs::remove_file(&store).unwrap();
    write_exe(
        &store,
        "#!/usr/bin/env bash\nprintf \"store: corrupt: not a database\\n\" >&2\nexit 78\n",
    )
    .unwrap();
    let r = api_sh(&w, "--json 2>/dev/null");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(jq_checked(&["-s", "length"], &r.out), "1");
    assert_eq!(raw(".poll | type", &r.out), "null");
    let r = api_sh(&w, "2>/dev/null");
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "poll ");
}

#[test]
fn without_json_prints_for_a_person() {
    let w = host_plain("text");
    installed(&w, "v0.8.0+cb6912a");
    let r = api(&w, &[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "api         1");
    has(&r.out, "tehas       v0.8.0 (cb6912a)");
    has(&r.out, "repo        acme/widget");
    has(&r.out, "millwright  none");
}

#[test]
fn without_settings_is_exit_78_and_prints_no_object() {
    let w = host_plain("no-settings");
    instance_env(&w, &[]);
    let r = api_sh(&w, "--json 2>/dev/null");
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(r.out, "");
}

#[test]
fn writes_nothing() {
    let w = host_plain("writes-nothing");
    installed(&w, "v0.8.0+cb6912a");
    let home = w.t().join("home");
    let before = tree(&home);
    api(&w, &["--json"]);
    assert_eq!(tree(&home), before);
}

#[test]
fn an_argument_it_does_not_know_is_exit_64() {
    let w = host_plain("usage");
    let r = api(&w, &["--jsn"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "usage: tehas api");
}

#[test]
fn schema_every_sample_fits_it_and_it_names_every_field_the_command_prints() {
    let w = host_plain("schema");
    installed(&w, "v0.8.0+cb6912a");
    // The store answers, with no id on record: the object the schema
    // names field by field is the one the command prints. Where the
    // store answers nothing at all the whole project is null, held to
    // by its own law.
    fresh_store_home(&w);
    let mut samples: Vec<PathBuf> = fs::read_dir(root().join("api"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| {
            let name = p.file_name().unwrap().to_string_lossy();
            name.starts_with("api.") && name.ends_with(".json") && name != "api.schema.json"
        })
        .collect();
    samples.sort();
    assert!(!samples.is_empty());
    for sample in samples {
        let name = sample.file_name().unwrap().to_string_lossy().into_owned();
        let text = read(&sample);
        assert_eq!(format!("{name} {}", fits(&text)), format!("{name} "));
        assert_eq!(
            format!("{name} {}", jq(".features", &text)),
            format!("{name} {}", pinned_features())
        );
    }
    let r = api(&w, &["--json"]);
    let o = &r.out;
    let schema = read(&api_file("api.schema.json"));
    assert_eq!(fits(o), "");
    // Every key the command prints is named as required, save `project`:
    // the id record is the one field the contract does not require (#5226).
    assert_eq!(
        jq(".required", &schema),
        jq("[keys_unsorted[] | select(. != \"project\")]", o)
    );
    assert_eq!(jq(".required | index(\"project\")", &schema), "null");
    assert_eq!(jq(".project | keys_unsorted", o), r#"["recorded"]"#);
    // The schema names every flag, and requires only a shipped feature's: a
    // building feature's key is outside the contract and may go.
    assert_eq!(
        jq(".properties.flags.properties | keys_unsorted", &schema),
        jq(".flags | keys_unsorted", o)
    );
    assert_eq!(
        jq(".properties.flags.required", &schema),
        jq(
            // All that shipped, but for the one that a release had and did not require.
            ".features as $f | [.flags | keys_unsorted[] | select(IN($f[])) | select(. != \"read-interface\")]",
            o
        )
    );
    assert_eq!(
        jq(
            ".flags | keys_unsorted",
            &read(&api_file("api.sample.json"))
        ),
        jq(".flags | keys_unsorted", o)
    );
}

/// `project.recorded` is true when the store answers an id (#5226).
#[test]
fn project_recorded_is_true_when_the_store_answers_an_id() {
    let w = host_plain("project-true");
    installed(&w, "v0.8.0+cb6912a");
    fresh_store_home(&w);
    w.store_ok(&["project-pin", "123456789"]);
    let r = api(&w, &["--json"]);
    assert_eq!(raw(".project.recorded", &r.out), "true");
    assert!(
        !r.out.contains("123456789"),
        "the id was printed: {}",
        r.out
    );
}

/// `project.recorded` is false when the store answers no id, and null
/// when the store answers nothing at all.
#[test]
fn project_recorded_is_false_without_an_id_and_null_without_an_answer() {
    let w = host_plain("project-false");
    installed(&w, "v0.8.0+cb6912a");
    fresh_store_home(&w);
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(raw(".project.recorded", &r.out), "false");
    // No store to answer: the whole project is null, not an object
    // holding a null field.
    let w = host_plain("project-null");
    installed(&w, "v0.8.0+cb6912a");
    let r = api(&w, &["--json"]);
    assert_eq!(raw(".project", &r.out), "null");
}

/// The id bytes reach no printed line: neither the json object nor the
/// person's lines hold them.
#[test]
fn the_id_itself_reaches_no_printed_line() {
    let w = host_plain("project-noid");
    installed(&w, "v0.8.0+cb6912a");
    fresh_store_home(&w);
    let id = "0123456789abcdef0123456789abcdef";
    w.store_ok(&["project-pin", id]);
    let r = api(&w, &["--json"]);
    assert_eq!(raw(".project.recorded", &r.out), "true");
    assert!(!r.out.contains(id), "the json holds the id: {}", r.out);
    let r = api(&w, &[]);
    assert!(!r.out.contains(id), "the lines hold the id: {}", r.out);
}

#[test]
fn schema_refuses_a_field_it_does_not_name_a_flag_that_is_no_boolean_and_a_word_of_another_form() {
    let sample = read(&api_file("api.sample.json"));
    assert_eq!(
        fits(&jq(
            r#".zz = 1 | .flags.lean = "on" | .features += ["Two words"]"#,
            &sample
        )),
        [
            ".zz: not in the schema",
            r#".features[41]: "Two words" does not match "^[a-z][a-z0-9-]*$""#,
            ".flags.lean: string, not boolean",
        ]
        .join("\n")
    );
    assert_eq!(
        fits(&jq(
            "del(.poll.last.ageMin) | .poll.hour.polls = -1",
            &sample
        )),
        [
            ".poll.last: ageMin is missing",
            ".poll.hour.polls: -1 is under 0"
        ]
        .join("\n")
    );
}

#[test]
fn schema_takes_the_adapter_figure_of_the_shape_gh_has_and_requires_it_of_no_one() {
    let sample = read(&api_file("api.sample.json"));
    assert_eq!(
        fits(&jq(".poll.last.adapter = -1", &sample)),
        ".poll.last.adapter: -1 is under 0"
    );
    // The polls last answer gained the figure beside its gh: the object is
    // whole with it and whole without it, gh keeps its required place alone.
    assert_eq!(fits(&jq("del(.poll.last.adapter)", &sample)), "");
    assert_eq!(
        fits(&jq("del(.poll.last.gh)", &sample)),
        ".poll.last: gh is missing"
    );
}

#[test]
fn schema_a_building_features_key_is_not_required_in_flags() {
    let sample = read(&api_file("api.sample.json"));
    assert_eq!(
        fits(&jq(
            r#"del(.flags["work-orders"], .flags["remote-runner"], .flags["adapter-egress"])"#,
            &sample
        )),
        ""
    );
}

#[test]
fn schema_requires_the_keys_of_plugins_the_adapter_its_upstream_and_lean_in_flags() {
    let schema = read(&api_file("api.schema.json"));
    assert_eq!(
        jq(".properties.flags.required", &schema),
        r#"["plugins","adapter","adapter-upstream","lean"]"#
    );
    // The release before had this one and did not require it.
    let sample = read(&api_file("api.sample.json"));
    assert_eq!(fits(&jq("del(.flags[\"read-interface\"])", &sample)), "");
    assert_eq!(
        fits(&jq(
            "del(.flags.plugins, .flags.adapter, .flags[\"adapter-upstream\"], .flags.lean)",
            &sample
        )),
        ".flags: plugins is missing\n.flags: adapter is missing\n.flags: adapter-upstream is missing\n.flags: lean is missing"
    );
}

#[test]
fn json_features_is_api_features_txt_word_for_word_and_in_its_order() {
    let w = host_plain("features");
    installed(&w, "v0.10.2");
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(jq(".features", &r.out), pinned_features());
    // A building feature is a key of flags and never a word of the list; a
    // shipped one is both, once.
    let list = read(&api_file("features.txt"));
    let shipped = tehas_core::features::shipped();
    for name in raw(".flags | keys[]", &r.out).lines() {
        let n = list.lines().filter(|l| *l == name).count();
        let want = usize::from(shipped.contains(&name));
        assert_eq!(format!("{name} {n}"), format!("{name} {want}"));
    }
}

/// The object with the clock of its poll and its store's random id as the
/// samples hold them.
const STEADY: &str = r#"if .poll then .poll.last |= (.at = 1761400000 | .wallMs = 24000 | .ageMin = 0) else . end | .store |= if . then "8f14e45fceea167a5a36dedd4bea2543" else . end"#;

/// The object is api/api.<name>.json, but for the clock. TEHAS_SAMPLES_WRITE
/// writes the sample from the command instead.
fn sample_is(name: &str, text: &str) {
    assert_eq!(fits(text), "");
    let file = api_file(&format!("api.{name}.json"));
    if std::env::var_os("TEHAS_SAMPLES_WRITE").is_some_and(|v| !v.is_empty()) {
        fs::write(&file, format!("{}\n", jq_checked(&[STEADY], text))).unwrap();
    } else {
        assert_eq!(
            format!("{name} {}", jq(STEADY, text)),
            format!("{name} {}", jq(".", &read(&file)))
        );
    }
}

#[test]
fn json_prints_the_samples_no_poll_on_record_a_poll_with_no_count_of_writes_and_one_with_it() {
    // The clock and the wall time of the last poll are the run's, so the
    // samples keep their own; every other value is what the command printed.
    let w = host_plain("samples");
    fresh_store_home(&w);
    let r = api(&w, &["--json"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(raw(".poll", &r.out), "null");
    sample_is("nopoll", &r.out);
    installed(&w, "v0.10.2");
    let at = now();
    poll_record(&w, at, None, "0");
    let r = api(&w, &["--json"]);
    assert_eq!(raw(".poll | type", &r.out), "object");
    sample_is("nolog", &r.out);
    installed(&w, "v0.8.0+cb6912a");
    millwright(&w);
    poll_record(&w, at, Some("1,0,0,0"), "1");
    let r = api(&w, &["--json"]);
    assert_eq!(raw(".poll.last.kinds.label", &r.out), "1");
    sample_is("sample", &r.out);
}
