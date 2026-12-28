//! The public surface of 2.x, held to api/surface-2.0.txt and
//! api/surface-2.1.txt, both closed, then api/surface-2.2.txt to
//! api/surface-2.4.txt, those lines' own, then api/surface-2.5.txt, the open
//! list.
//!
//! The surface is read from the files that already pin each part:
//! api/commands.txt for commands and flags, api/settings-rules.json for
//! settings and roles, host/labels.tsv for labels beside the frozen names of
//! api/frozen-2.x.txt, api/*.schema.json for
//! the fields of the `--json` objects, and the MCP server's own tool table
//! (mcp::tools::surface) for the `tool` lines, their `arg` lines and the
//! `answer` lines its output schemas name. What a feature still being built
//! adds is left out (console/core/src/features.rs), unless the baseline had it
//! before the feature became building, and so is what [`OPEN`] lists of a
//! shipped feature, the flags api/commands.txt marks internal and the fields
//! host/docs/contract.md says may change.
//!
//! Within 2.x the surface is only added to. A name of the baseline that the
//! surface no longer has fails; a name the surface has and the baseline does
//! not fails until it is appended to api/surface-2.5.txt, the open list.
//! A name added to either closed list fails its line-count test. No name
//! is in two baselines.
//!
//! The open list also holds every planned name of a feature still being built
//! that is listed there from its first alpha on (std5, C15), each on a line of
//! its own that begins with `# building=<feature> `. It is a comment to every
//! other reader of the list, so it promises nothing and can go. Here it is
//! held to what the feature has: its marked commands, its settings, its key in
//! `flags`, its schemas and its routes in api/openapi.yaml. A second test holds every public command to an
//! exit table in host/docs/contract.md.

mod openapi;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;
use tehas_core::features::{Feature, Shape, Stage, FEATURES};

/// The baselines of 2.x in order: surface-2.0.txt and surface-2.1.txt are
/// closed, surface-2.2.txt to surface-2.4.txt are those lines' own, and a name
/// the 2.5 line brings goes at the end of surface-2.5.txt, the open list, the
/// last one.
const BASELINES: [&str; 6] = [
    "api/surface-2.0.txt",
    "api/surface-2.1.txt",
    "api/surface-2.2.txt",
    "api/surface-2.3.txt",
    "api/surface-2.4.txt",
    "api/surface-2.5.txt",
];

/// The open baseline: the last of [`BASELINES`].
const OPEN_BASELINE: &str = BASELINES[BASELINES.len() - 1];

/// The list with the planned names of the read interface: that of 2.4, the
/// line that builds it. They leave it there when the feature ships.
const PLANNED_BASELINE: &str = "api/surface-2.4.txt";

/// The lines of the closed api/surface-2.0.txt, its comments included.
const CLOSED_LINES: usize = 1331;

/// The lines of the closed api/surface-2.1.txt, its comments included, as
/// v2.1.3 left them.
const CLOSED_2_1_LINES: usize = 292;

/// The names of a shipped feature that are not frozen yet, with the feature.
/// A command or a flag named here keeps its `building=` mark in
/// api/commands.txt, and a schema named here stays off the surface as a
/// building feature's does. The list holds nothing now: 2.1 froze every
/// plugin name with the release, the seventeen plugin schemas among them.
/// The law `surface_2_1_holds_the_frozen_plugin_schemas` refuses a plugin
/// name back onto it.
const OPEN: &[(&str, &str)] = &[];

/// Fields of a building feature's `--json` output, with the feature. When the
/// feature ships its row goes and the field joins the surface.
const BUILDING_FIELDS: &[(&str, &str)] = &[
    ("event-cycle-started.workOrder", "work-orders"),
    ("event-cycle-parked.workOrder", "work-orders"),
    ("event-question-asked.workOrder", "work-orders"),
    ("event-cycle-ended.workOrder", "work-orders"),
    ("event-change-offered.workOrder", "work-orders"),
    ("event-change-merged.workOrder", "work-orders"),
    ("event-cycle-started-before.workOrder", "work-orders"),
    ("status.running[].workOrder", "work-orders"),
    ("status.last.workOrder", "work-orders"),
    ("history.runs[].workOrder", "work-orders"),
    ("export.runs[].workOrder", "work-orders"),
];

/// Schemas of api/ that are a building feature's whole, with the feature:
/// none of their fields is on the surface until it ships. A shipped
/// feature's open schemas are on [`OPEN`].
const BUILDING_SCHEMAS: &[(&str, &str)] = &[
    ("read-cert-make", "read-interface"),
    ("read-cert-show", "read-interface"),
    ("read-cert-switch", "read-interface"),
    ("read-decisions", "read-interface"),
    ("read-endings", "read-interface"),
    ("read-events", "read-interface"),
    ("read-issues", "read-interface"),
    ("read-key-list", "read-interface"),
    ("read-key-make", "read-interface"),
    ("read-key-remove", "read-interface"),
    ("read-log", "read-interface"),
    ("read-problem", "read-interface"),
    ("read-run", "read-interface"),
    ("read-runs", "read-interface"),
    ("read-status", "read-interface"),
    ("read-stop", "read-interface"),
    ("remote-attempt", "remote-runner"),
    ("remote-check-in", "remote-runner"),
    ("remote-hold", "remote-runner"),
    ("remote-offers", "remote-runner"),
    ("remote-result", "remote-runner"),
    ("remote-state", "remote-runner"),
    ("remote-token", "remote-runner"),
];

/// Fields whose own fields may change: one driver's steps.
/// The field itself is public, what is under it is not.
const OPEN_FIELDS: &[&str] = &[
    "status.running[].progress",
    "status.last.progress",
    "history.runs[].progress",
    "export.runs[].progress",
];

fn repo(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join(rel)
}

fn read(rel: &str) -> String {
    fs::read_to_string(repo(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn building(feature: &str) -> bool {
    FEATURES
        .iter()
        .any(|f| f.name == feature && f.stage == Stage::Building)
}

fn building_setting(name: &str) -> bool {
    FEATURES
        .iter()
        .filter(|f| f.stage == Stage::Building)
        .any(|f| f.setting == name || f.settings.contains(&name))
}

/// The lines of a list file, without comments and blank lines.
fn rows(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// `command <cmd> [<sub>]` and `flag <cmd> [<sub>] <flag>` of the public rows
/// of api/commands.txt, and `variable <NAME>` of the one a container is given.
fn commands(text: &str, out: &mut BTreeSet<String>) {
    commands_of(text, FEATURES, out);
}

fn commands_of(text: &str, features: &[Feature], out: &mut BTreeSet<String>) {
    for line in rows(text) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let name: Vec<&str> = words
            .iter()
            .take_while(|w| !w.starts_with('-') && !w.contains('='))
            .copied()
            .collect();
        let name = name.join(" ");
        if name.bytes().all(|b| b.is_ascii_uppercase() || b == b'_') {
            assert_eq!(name, line, "api/commands.txt: a variable stands alone");
            out.insert(format!("variable {name}"));
            continue;
        }
        let flags: Vec<(&str, Option<&str>)> = words
            .iter()
            .filter(|w| w.starts_with("--"))
            .map(|w| flag_word(w, &name, features).unwrap_or_else(|e| panic!("{e}")))
            .collect();
        if let Some(feature) = words.iter().find_map(|w| w.strip_prefix("building=")) {
            marked(&format!("command {name}"), feature, features).unwrap_or_else(|e| panic!("{e}"));
            continue;
        }
        let internal: Vec<&str> = words
            .iter()
            .filter_map(|w| w.strip_prefix("internal="))
            .flat_map(|l| l.split(','))
            .collect();
        out.insert(format!("command {name}"));
        for (flag, building) in flags {
            if building.is_none() && !internal.contains(&flag) {
                out.insert(format!("flag {name} {flag}"));
            }
        }
    }
}

/// A flag of the row of `command` and the feature its mark names:
/// `--flag:building=<feature>`. A mark of no building feature is an error,
/// unless [`OPEN`] lists the flag.
fn flag_word<'a>(
    word: &'a str,
    command: &str,
    features: &[Feature],
) -> Result<(&'a str, Option<&'a str>), String> {
    let Some((flag, name)) = word.split_once(":building=") else {
        return Ok((word, None));
    };
    marked(&format!("flag {command} {flag}"), name, features)?;
    Ok((flag, Some(name)))
}

/// Whether the surface name `what`, marked `building=<feature>` in
/// api/commands.txt, may be: the feature is building, or it has shipped and
/// [`OPEN`] lists the name.
fn marked(what: &str, feature: &str, features: &[Feature]) -> Result<(), String> {
    let (_, word) = what.rsplit_once(' ').unwrap_or(("", what));
    match features.iter().find(|f| f.name == feature) {
        Some(f) if f.stage == Stage::Building => Ok(()),
        Some(_) if OPEN.contains(&(feature, what)) => Ok(()),
        Some(_) => Err(format!(
            "api/commands.txt: {word} is marked building={feature}, which has shipped"
        )),
        None => Err(format!(
            "api/commands.txt: {word} is marked building={feature}, which is no feature"
        )),
    }
}

/// The mark of a planned name on the open list.
const PLANNED: &str = "# building=";

/// The planned names of a list and the feature each is marked with.
fn planned(text: &str) -> Vec<(&str, &str)> {
    text.lines()
        .filter_map(|l| l.strip_prefix(PLANNED))
        .map(|l| {
            l.split_once(' ')
                .unwrap_or_else(|| panic!("{PLANNED}{l}: no name"))
        })
        .collect()
}

/// Every name that a building feature will add, from the files that hold it.
/// The routes are the read interface's, the one feature that has any.
fn names_of_building(feature: &Feature) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mark = format!(" building={}", feature.name);
    let marked: String = read("api/commands.txt")
        .lines()
        .filter_map(|l| l.strip_suffix(&mark))
        .map(|l| format!("{l}\n"))
        .collect();
    commands_of(&marked, &[], &mut out);
    out.insert(format!("field api.flags.{}", feature.name));
    for setting in std::iter::once(&feature.setting).chain(feature.settings) {
        out.insert(format!("setting {setting}"));
    }
    for (object, schema) in schemas() {
        if BUILDING_SCHEMAS.contains(&(object.as_str(), feature.name)) {
            let mut paths = BTreeSet::new();
            every_field(&object, &schema, &mut paths);
            out.extend(
                paths
                    .iter()
                    .filter(|p| !p.ends_with(".workOrder"))
                    .map(|p| format!("field {p}")),
            );
        }
    }
    if feature.name == "read-interface" {
        routes(&mut out);
    }
    out
}

/// `route GET <path>` with its right, its parameters and the schema of its
/// answer, and `refusal <status> <kind>`, of api/openapi.yaml.
fn routes(out: &mut BTreeSet<String>) {
    let doc: Value = serde_json::from_str(&openapi::text()).expect("api/openapi.yaml");
    for (path, item) in doc["paths"].as_object().expect("paths") {
        let route = format!("route GET {path}");
        let get = &item["get"];
        out.insert(route.clone());
        let right = get["x-right"].as_str().expect("x-right");
        out.insert(format!("{route} right {right}"));
        for one in get["parameters"].as_array().into_iter().flatten() {
            let name = one["name"].as_str().expect("a parameter's name");
            out.insert(format!("{route} parameter {name}"));
        }
        let schema = &get["responses"]["200"]["content"]["application/json"]["schema"]["$ref"];
        let answer = schema.as_str().and_then(|r| r.strip_suffix(".schema.json"));
        out.insert(format!("{route} answer {}", answer.expect("an answer")));
    }
    for one in doc["x-refusals"].as_array().expect("x-refusals") {
        let kind = one["kind"].as_str().expect("kind");
        out.insert(format!("refusal {} {kind}", one["status"]));
    }
}

/// `setting <NAME>` and `role <ROLE>` of api/settings-rules.json.
fn settings(text: &str, out: &mut BTreeSet<String>) {
    let v: Value = serde_json::from_str(text).expect("api/settings-rules.json");
    let names = ["settings", "host"]
        .iter()
        .flat_map(|k| v[k].as_array().expect(k))
        .map(|row| row["name"].as_str().expect("name"))
        .chain(
            v["required"]
                .as_array()
                .expect("required")
                .iter()
                .map(|n| n.as_str().expect("required")),
        );
    // A name of the baseline stays when its feature became building after
    // it: the surface is only added to (review's settings, decided
    // 2026-11-19, host/docs/contract.md).
    let kept = baseline();
    for name in names.filter(|n| !building_setting(n) || kept.contains(&format!("setting {n}"))) {
        out.insert(format!("setting {name}"));
    }
    for role in v["roles"].as_array().expect("roles") {
        out.insert(format!("role {}", role.as_str().expect("role")));
    }
}

/// `label <name>` of host/labels.tsv.
fn labels(text: &str, out: &mut BTreeSet<String>) {
    for line in rows(text) {
        let name = line.split('\t').next().unwrap_or_default();
        out.insert(format!("label {name}"));
    }
}

/// The frozen public names: `api/frozen-2.x.txt` holds one surface line
/// per name, with its why and when it goes in the second column. A public
/// name is never removed within 2.x: a made table losing its row keeps the
/// line here until the name goes in 3.0.
fn frozen(text: &str, out: &mut BTreeSet<String>) {
    for line in rows(text) {
        out.insert(line.split('\t').next().unwrap_or_default().to_string());
    }
}

/// `field <path>` for every property a schema names, an array's items as `[]`.
fn fields(path: &str, schema: &Value, out: &mut BTreeSet<String>) {
    if let Some(props) = schema["properties"].as_object() {
        for (key, sub) in props {
            let path = format!("{path}.{key}");
            if BUILDING_FIELDS.iter().any(|(f, _)| *f == path) {
                continue;
            }
            if let Some(feature) = path.strip_prefix("api.flags.") {
                if building(feature) {
                    continue;
                }
            }
            out.insert(format!("field {path}"));
            if !OPEN_FIELDS.contains(&path.as_str()) {
                fields(&path, sub, out);
            }
        }
    }
    if schema["items"].is_object() {
        fields(&format!("{path}[]"), &schema["items"], out);
    }
}

/// Each schema of api/, with the name of its object: `status` for
/// status.schema.json.
fn schemas() -> Vec<(String, Value)> {
    let mut files: Vec<PathBuf> = fs::read_dir(repo("api"))
        .expect("api/")
        .flatten()
        .map(|e| e.path())
        .collect();
    files.sort();
    files
        .iter()
        .filter_map(|file| {
            let name = file.file_name()?.to_str()?;
            let object = name.strip_suffix(".schema.json")?;
            let text = fs::read_to_string(file).expect(name);
            Some((object.to_string(), serde_json::from_str(&text).expect(name)))
        })
        .collect()
}

fn surface() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    commands(&read("api/commands.txt"), &mut out);
    settings(&read("api/settings-rules.json"), &mut out);
    labels(&read("host/labels.tsv"), &mut out);
    frozen(&read("api/frozen-2.x.txt"), &mut out);
    for tool in mcp::tools::surface() {
        out.insert(format!("tool {}", tool.name));
        for arg in &tool.args {
            out.insert(format!("tool {} arg {arg}", tool.name));
        }
        // The answers of a building feature (mcp::tools::BUILDING_ANSWERS)
        // join the surface when it ships.
        let prefix = format!("tool {} answer ", tool.name);
        out.extend(tool.answers.into_iter().filter(|a| {
            !a.strip_prefix(&prefix).is_some_and(|path| {
                mcp::tools::BUILDING_ANSWERS
                    .iter()
                    .any(|(t, p, f)| *t == tool.name && *p == path && building(f))
            })
        }));
    }
    for (object, schema) in schemas() {
        let open = format!("schema {object}");
        let whole = BUILDING_SCHEMAS
            .iter()
            .any(|(o, feature)| *o == object && building(feature))
            || OPEN.iter().any(|(_, name)| *name == open);
        if !whole {
            fields(&object, &schema, &mut out);
        }
    }
    if !building("read-interface") {
        routes(&mut out);
    }
    out
}

/// The lines of every baseline, in order.
fn baseline() -> Vec<String> {
    BASELINES
        .iter()
        .flat_map(|file| rows(&read(file)).map(str::to_string).collect::<Vec<_>>())
        .collect()
}

#[test]
fn a_building_features_setting_the_baseline_never_had_stays_out() {
    assert!(building_setting("TEHAS_WORK_ORDERS"));
    assert!(!building_setting("TEHAS_REPO"));
    assert!(!surface().contains("setting TEHAS_WORK_ORDERS"));
    // Lean ships in 2.4: its setting is on the surface and in the baseline.
    assert!(!building_setting("TEHAS_LEAN"));
    assert!(surface().contains("setting TEHAS_LEAN"));
    assert!(baseline().contains(&"setting TEHAS_LEAN".to_string()));
}

#[test]
fn no_name_of_the_baseline_is_gone() {
    let surface = surface();
    let gone: Vec<String> = baseline()
        .into_iter()
        .filter(|n| !surface.contains(n))
        .collect();
    assert!(
        gone.is_empty(),
        "{}: within 2.x a public name is never removed, renamed or made \
         internal, and a building feature's is not public. Gone:\n{}",
        BASELINES.join(" and "),
        gone.join("\n")
    );
}

#[test]
fn every_public_name_is_in_the_baseline() {
    let listed: BTreeSet<String> = baseline().into_iter().collect();
    let new: Vec<String> = surface()
        .into_iter()
        .filter(|n| !listed.contains(n))
        .collect();
    assert!(new.is_empty(), "{}", append_message(&new));
}

/// The planned names of 2.4's list are all those of the read interface and
/// no other, and each is marked while it is building and no longer.
#[test]
fn the_planned_names_are_those_of_their_building_feature() {
    let text = read(PLANNED_BASELINE);
    let planned = planned(&text);
    let of: BTreeSet<&str> = planned.iter().map(|(f, _)| *f).collect();
    let listed: BTreeSet<&str> = FEATURES
        .iter()
        .filter(|f| f.name == "read-interface" && f.stage == Stage::Building)
        .map(|f| f.name)
        .collect();
    assert_eq!(of, listed, "{PLANNED_BASELINE}: the features of its marks");
    for feature in FEATURES.iter().filter(|f| of.contains(f.name)) {
        let have: Vec<&str> = planned
            .iter()
            .filter(|(f, _)| *f == feature.name)
            .map(|(_, name)| *name)
            .collect();
        let want = names_of_building(feature);
        let missing: Vec<String> = want
            .iter()
            .filter(|n| !have.contains(&n.as_str()))
            .map(|n| format!("{PLANNED}{} {n}", feature.name))
            .collect();
        assert!(
            missing.is_empty(),
            "{PLANNED_BASELINE}: append these lines at its end:\n{}",
            missing.join("\n")
        );
        let stray: Vec<&&str> = have.iter().filter(|n| !want.contains(**n)).collect();
        assert!(
            stray.is_empty(),
            "{PLANNED_BASELINE}: planned by nothing: {stray:?}"
        );
        assert_eq!(
            have.len(),
            want.len(),
            "{PLANNED_BASELINE}: a planned name twice"
        );
    }
}

/// A planned name is no public name: it is not on the surface and in no list.
#[test]
fn no_planned_name_is_public() {
    let (surface, listed) = (surface(), baseline());
    for (_, name) in planned(&read(PLANNED_BASELINE)) {
        assert!(!surface.contains(name), "{name} is on the surface");
        assert!(!listed.iter().any(|l| l == name), "{name} is in a baseline");
    }
}

#[test]
fn a_mark_is_read_and_a_comment_or_a_name_is_not() {
    let text = "# building of it\n# building=x route GET /v1/a right b\nsetting A\n";
    assert_eq!(planned(text), [("x", "route GET /v1/a right b")]);
    assert_eq!(rows(text).collect::<Vec<_>>(), ["setting A"]);
}

/// The api files say what the registry says of each feature's stage: a
/// shipped feature's word is in api/features.txt, its key is required in
/// `flags`, and its flag and settings are lines of the baselines; a
/// building feature has none of those, and its rows are marked building.
#[test]
fn the_api_files_agree_with_the_registry_on_each_features_stage() {
    let words: Vec<String> = rows(&read("api/features.txt"))
        .map(str::to_string)
        .collect();
    let schema: Value = serde_json::from_str(&read("api/api.schema.json")).expect("api.schema");
    let required: Vec<&str> = schema["properties"]["flags"]["required"]
        .as_array()
        .expect("flags.required")
        .iter()
        .map(|n| n.as_str().expect("required"))
        .collect();
    let listed: BTreeSet<String> = baseline().into_iter().collect();
    let rules: Value =
        serde_json::from_str(&read("api/settings-rules.json")).expect("settings-rules");
    let marked = |name: &str| {
        ["settings", "host"]
            .iter()
            .flat_map(|k| rules[k].as_array().expect(k))
            .any(|row| row["name"] == name && row["building"] == Value::Bool(true))
    };
    let mut wrong = Vec::new();
    for f in FEATURES {
        let shipped = f.stage == Stage::Shipped;
        let names = std::iter::once(f.setting).chain(f.settings.iter().copied());
        let mut says = vec![
            (
                "api/features.txt".to_string(),
                words.iter().any(|w| w == f.name),
            ),
            ("flags.required".to_string(), required.contains(&f.name)),
            (
                "the field in a baseline".to_string(),
                listed.contains(&format!("field api.flags.{}", f.name)),
            ),
        ];
        for name in names {
            says.push((
                format!("setting {name} in a baseline"),
                listed.contains(&format!("setting {name}")),
            ));
            if !shipped {
                says.push((format!("{name} marked building"), !marked(name)));
            }
        }
        for (what, has) in says {
            if has != shipped {
                let stage = if shipped { "shipped" } else { "building" };
                wrong.push(format!("{} ({stage}): {what} says otherwise", f.name));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// 2.1 freezes the flag and the four settings of adapter-upstream, and
/// nothing of adapter-egress, which is still being built.
#[test]
fn surface_2_1_lists_the_adapter_upstream_and_nothing_of_adapter_egress() {
    let text = read("api/surface-2.1.txt");
    let lines: Vec<&str> = rows(&text).collect();
    for want in [
        "field api.flags.adapter-upstream",
        "setting TEHAS_ADAPTER_UPSTREAM",
        "setting TEHAS_ADAPTER_UPSTREAM_SPKI",
        "setting TEHAS_ADAPTER_UPSTREAM_CERT",
        "setting TEHAS_ADAPTER_UPSTREAM_CERT_KEY",
    ] {
        assert!(lines.contains(&want), "api/surface-2.1.txt has no {want:?}");
    }
    for line in lines {
        for word in [
            "adapter-egress",
            "TEHAS_ADAPTER_EGRESS",
            "TEHAS_PLUGIN_ORIGINS",
        ] {
            assert!(!line.contains(word), "api/surface-2.1.txt: {line}");
        }
    }
}

/// 2.1 freezes the five commands of `tehas plugin` and the two flags of
/// `tehas setup` that keep the App's client id and secret for the gate's
/// sign-in. The names froze at the first rc: a later release may only add.
#[test]
fn surface_2_1_lists_the_plugin_commands_and_setup_flags() {
    let text = read("api/surface-2.1.txt");
    let lines: Vec<&str> = rows(&text).collect();
    for want in [
        "command plugin",
        "command plugin check",
        "command plugin review",
        "command plugin skills",
        "command plugin test",
        "flag plugin skills --chat",
        "flag plugin test --filter",
        "flag setup --app-client-id",
        "flag setup --app-secret-file",
    ] {
        assert!(lines.contains(&want), "api/surface-2.1.txt has no {want:?}");
    }
}

/// 2.1 froze the seventeen plugin schemas as they stand on main, names and
/// fields as the release ships them: one characteristic line of each is on
/// the surface list, and a later release adds to them and renames none.
/// The open list holds no plugin name: the freeze is whole.
#[test]
fn surface_2_1_holds_the_frozen_plugin_schemas() {
    let text = read("api/surface-2.1.txt");
    let lines: Vec<&str> = rows(&text).collect();
    for want in [
        "field plugin.plugins[].name",
        "field plugin-ctx.trigger",
        "field plugin-manifest.name",
        "field plugin-review.name",
        "field plugin-skills.skills[].id",
        "field plugin-test.passed",
        "field plugin-view-answer.nonce",
        "field plugin-view-context.protocol",
        "field plugin-view-end.why",
        "field plugin-view-error.code",
        "field plugin-view-event.name",
        "field plugin-view-output.run.id",
        "field plugin-view-press.action",
        "field plugin-view-ready.v",
        "field plugin-view-request.method",
        "field plugin-view-response.status",
        "field plugin-view-subscribe.path",
    ] {
        assert!(lines.contains(&want), "api/surface-2.1.txt has no {want:?}");
    }
    for (_, name) in OPEN {
        assert!(
            !name.split(' ').skip(1).any(|w| w.starts_with("plugin")),
            "OPEN holds {name:?}: 2.1 froze every plugin name with the release"
        );
    }
}

/// The 1.x run's context and the 1.x hook's verdict are ruled out of 2.1:
/// nothing writes the context, and the 2.1 run path has no hook and no tar
/// reader. No line of the open baseline names them, and api/ holds no
/// schema or sample of theirs.
#[test]
fn surface_2_1_holds_nothing_of_the_plugin_context_or_verdict() {
    let text = read("api/surface-2.1.txt");
    for line in rows(&text) {
        for word in ["plugin-context", "plugin-verdict"] {
            assert!(!line.contains(word), "api/surface-2.1.txt: {line}");
        }
    }
    // A prefix, not a fixed list: a sample brought back under another name
    // (api/plugin-verdict.fail.json) must fail here too.
    for entry in fs::read_dir(repo("api")).expect("api/") {
        let name = entry.expect("api entry").file_name();
        let name = name.to_string_lossy();
        assert!(
            !name.starts_with("plugin-context.") && !name.starts_with("plugin-verdict."),
            "api/{name} is a context or verdict file of 1.x"
        );
    }
}

/// What the gate says of public names no baseline lists: they go to the
/// open baseline, never back onto a closed one.
fn append_message(new: &[String]) -> String {
    format!(
        "{}: append these lines at its end:\n{}",
        OPEN_BASELINE,
        new.join("\n")
    )
}

#[test]
fn the_append_message_names_the_open_baseline() {
    let got = append_message(&["setting TEHAS_X".to_string()]);
    assert_eq!(
        got,
        "api/surface-2.5.txt: append these lines at its end:\nsetting TEHAS_X"
    );
}

#[test]
fn the_baseline_is_surface_2_0_then_2_1_then_2_2() {
    let want: Vec<String> = BASELINES
        .iter()
        .flat_map(|file| rows(&read(file)).map(str::to_string).collect::<Vec<_>>())
        .collect();
    assert_eq!(baseline(), want);
}

#[test]
fn surface_2_0_is_closed_at_its_line_count() {
    assert_eq!(
        read(BASELINES[0]).lines().count(),
        CLOSED_LINES,
        "{} is closed: a new name goes at the end of {}",
        BASELINES[0],
        OPEN_BASELINE
    );
}

/// A name does not go back onto the closed api/surface-2.1.txt: its line
/// count is the one v2.1.3 left, comments included. What the 2.2 line
/// brings, the names cut back out of it at the API freeze
/// (tehas-app/tehas-factory#5575) among them, stands in
/// api/surface-2.2.txt, and what the 2.3 line brings at the end of
/// api/surface-2.3.txt.
#[test]
fn surface_2_1_is_closed_at_its_line_count() {
    assert_eq!(
        read(BASELINES[1]).lines().count(),
        CLOSED_2_1_LINES,
        "{} is closed: a new name goes at the end of {}",
        BASELINES[1],
        OPEN_BASELINE
    );
}

/// No name is in two baselines: every pair of them is checked.
#[test]
fn no_name_is_in_both_baselines() {
    let texts: Vec<String> = BASELINES.iter().map(|file| read(file)).collect();
    for (i, earlier) in texts.iter().enumerate() {
        let names: BTreeSet<&str> = rows(earlier).collect();
        for (j, later) in texts.iter().enumerate().skip(i + 1) {
            for name in rows(later) {
                assert!(
                    !names.contains(name),
                    "{name} is in {} and in {}",
                    BASELINES[i],
                    BASELINES[j]
                );
            }
        }
    }
}

#[test]
fn the_open_list_is_of_shipped_features_and_off_the_surface() {
    let pinned = read("api/commands.txt");
    let listed: BTreeSet<String> = baseline().into_iter().collect();
    let surface = surface();
    for (feature, name) in OPEN {
        assert!(
            FEATURES
                .iter()
                .any(|f| f.name == *feature && f.stage == Stage::Shipped),
            "{name}: {feature} has not shipped; it is building, not open"
        );
        let (kind, rest) = name.split_once(' ').unwrap();
        match kind {
            "command" => assert!(
                rows(&pinned).any(|l| {
                    let words: Vec<&str> = l.split_whitespace().collect();
                    let cmd: Vec<&str> = words
                        .iter()
                        .take_while(|w| !w.starts_with('-') && !w.contains('='))
                        .copied()
                        .collect();
                    cmd.join(" ") == rest && words.contains(&format!("building={feature}").as_str())
                }),
                "api/commands.txt has no row {rest} marked building={feature}"
            ),
            "flag" => {
                let (cmd, flag) = rest.rsplit_once(' ').unwrap();
                let mark = format!("{flag}:building={feature}");
                assert!(
                    rows(&pinned).any(|l| l.starts_with(&format!("{cmd} "))
                        && l.split_whitespace().any(|w| w == mark)),
                    "api/commands.txt marks no {mark} of {cmd}"
                );
            }
            "schema" => assert!(
                repo(&format!("api/{rest}.schema.json")).is_file(),
                "no api/{rest}.schema.json"
            ),
            _ => panic!("{name}: of no kind"),
        }
        if kind != "schema" {
            assert!(!surface.contains(*name), "{name} is on the surface");
            assert!(!listed.contains(*name), "{name} is in a baseline");
        }
    }
}

#[test]
fn the_surface_holds_exactly_the_served_tools() {
    // The table and the list of called names are one owner's two views. The
    // five ticket and git tools are listed by rpc.rs beside the table, so
    // the served set is the table's names and their modules' NAMES.
    let served: BTreeSet<String> = mcp::tools::called()
        .iter()
        .chain(mcp::tickets::NAMES.iter())
        .chain(mcp::git::NAMES.iter())
        .map(|n| format!("tool {n}"))
        .collect();
    let table: BTreeSet<String> = mcp::tools::surface()
        .iter()
        .map(|t| format!("tool {}", t.name))
        .collect();
    assert_eq!(
        table, served,
        "the tool table and the served names name different tools"
    );
    // The number is pinned like the commands': a tool added or dropped must
    // be felt here and in api/surface-2.0.txt, not only noticed by a client.
    assert_eq!(served.len(), 20, "the server serves twenty tools");
    let on_surface: BTreeSet<String> = surface()
        .into_iter()
        .filter(|n| n.starts_with("tool ") && !n.contains(" arg ") && !n.contains(" answer "))
        .collect();
    assert_eq!(on_surface, served);
}

#[test]
fn the_ticket_and_git_tools_are_listed_without_answer_lines() {
    // They copy their answer shapes and carry no output schema of their own:
    // the departure written down in docs/architecture.md, "Departures and
    // floors". The guard holds it: no answer line of theirs is on the
    // surface, so none is in the baseline either.
    let listed: Vec<&str> = mcp::tickets::NAMES
        .iter()
        .chain(mcp::git::NAMES.iter())
        .copied()
        .collect();
    let answered: Vec<String> = surface()
        .into_iter()
        .filter(|n| {
            n.starts_with("tool ")
                && n.contains(" answer ")
                && listed
                    .iter()
                    .any(|t| n.starts_with(&format!("tool {t} answer")))
        })
        .collect();
    assert!(
        answered.is_empty(),
        "a schemaless tool names answer fields: {answered:?}"
    );
}

#[test]
fn the_baseline_lists_each_name_once() {
    let mut seen = BTreeSet::new();
    for name in baseline() {
        assert!(seen.insert(name.clone()), "{name} twice in the baselines");
        let kind = name.split(' ').next().unwrap_or_default();
        assert!(
            [
                "command", "flag", "setting", "role", "label", "field", "tool", "variable",
                "route", "refusal",
            ]
            .contains(&kind),
            "{name:?} of the baselines is of no kind"
        );
    }
}

#[test]
fn the_status_last_lines_of_the_baseline_are_in_order() {
    // #4080: the block of status.last lines once sat out of its place in
    // the file. A line of it sits where the sorted surface puts it, so a
    // reader of the block finds every name where it expects one.
    let lines: Vec<String> = rows(&read(BASELINES[0]))
        .filter(|l| l.starts_with("field status.last"))
        .map(str::to_string)
        .collect();
    let mut sorted = lines.clone();
    sorted.sort();
    assert_eq!(
        lines, sorted,
        "{}: a field status.last line is out of order",
        BASELINES[0]
    );
    // Twelve lines, and the title of #3897 in its sorted place.
    assert_eq!(lines.len(), 13, "the block of thirteen lines is not whole");
}

#[test]
fn each_building_field_is_of_a_building_feature() {
    for (field, feature) in BUILDING_FIELDS {
        assert!(
            building(feature),
            "{field}: {feature} is not building; take the row out of BUILDING_FIELDS"
        );
    }
    for (tool, path, feature) in mcp::tools::BUILDING_ANSWERS {
        assert!(
            building(feature),
            "tool {tool} answer {path}: {feature} is not building; take the row out of BUILDING_ANSWERS"
        );
    }
    for (object, feature) in BUILDING_SCHEMAS {
        assert!(
            building(feature),
            "{object}: {feature} is not building; take the row out of BUILDING_SCHEMAS"
        );
        assert!(
            repo(&format!("api/{object}.schema.json")).is_file(),
            "no api/{object}.schema.json"
        );
    }
}

#[test]
fn the_open_and_building_fields_are_in_their_schemas() {
    let mut all = BTreeSet::new();
    for (object, schema) in schemas() {
        every_field(&object, &schema, &mut all);
    }
    for field in OPEN_FIELDS
        .iter()
        .chain(BUILDING_FIELDS.iter().map(|(f, _)| f))
    {
        assert!(all.contains(*field), "{field} is in no schema of api/");
    }
}

/// Every property path of a schema, with nothing left out.
fn every_field(path: &str, schema: &Value, out: &mut BTreeSet<String>) {
    if let Some(props) = schema["properties"].as_object() {
        for (key, sub) in props {
            let path = format!("{path}.{key}");
            every_field(&path, sub, out);
            out.insert(path);
        }
    }
    if schema["items"].is_object() {
        every_field(&format!("{path}[]"), &schema["items"], out);
    }
}

/// The commands a `### ` heading of the exit statuses of contract.md names:
/// `tehas freeze and tehas thaw` names freeze and thaw, `gh in ...` a
/// container's gh.
fn exit_tables(contract: &str) -> BTreeSet<String> {
    let section = contract
        .split_once("\n## Exit statuses\n")
        .map(|(_, s)| s)
        .expect("host/docs/contract.md has no Exit statuses section");
    let section = section.split("\n## ").next().unwrap_or(section);
    let mut named = BTreeSet::new();
    for heading in section.lines().filter_map(|l| l.strip_prefix("### ")) {
        for part in heading.split(" and ") {
            let mut words = part.split_whitespace();
            let first = words.next().unwrap_or_default();
            if first == "tehas" {
                if let Some(command) = words.next() {
                    named.insert(command.to_string());
                }
            } else if part.starts_with("gh in ") {
                named.insert(first.to_string());
            }
        }
    }
    named
}

#[test]
fn each_public_command_has_an_exit_table() {
    let tables = exit_tables(&read("host/docs/contract.md"));
    let mut surface = BTreeSet::new();
    commands(&read("api/commands.txt"), &mut surface);
    let missing: Vec<&str> = surface
        .iter()
        .filter_map(|n| n.strip_prefix("command "))
        .filter(|c| !c.contains(' '))
        .filter(|c| !tables.contains(*c))
        .collect();
    assert!(
        missing.is_empty(),
        "host/docs/contract.md: no exit table under Exit statuses for tehas {}",
        missing.join(", tehas ")
    );
}

#[test]
fn a_heading_names_each_command_it_joins() {
    let doc = "# x\n\n## Exit statuses\n\n### tehas freeze and tehas thaw\n\n\
               ### tehas adapter check and tehas adapter writes\n\n### gh in a container\n\n## After\n\n### tehas nope\n";
    let names: Vec<String> = exit_tables(doc).into_iter().collect();
    assert_eq!(names.join(" "), "adapter freeze gh thaw");
}

fn feature(name: &'static str, stage: Stage) -> Feature {
    Feature {
        name,
        stage,
        setting: "",
        shape: Shape::Switch,
        settings: &[],
        since: "",
        programs: &[],
        units: &[],
    }
}

#[test]
fn a_flag_of_a_building_feature_is_not_public() {
    let features = [feature("setup-app", Stage::Building)];
    let mut out = BTreeSet::new();
    commands_of(
        "setup --check --app-secret-file:building=setup-app\n",
        &features,
        &mut out,
    );
    let got: Vec<&str> = out.iter().map(String::as_str).collect();
    assert_eq!(got, ["command setup", "flag setup --check"]);
}

#[test]
fn an_unmarked_new_flag_is_not_in_the_baseline() {
    let mut out = BTreeSet::new();
    commands("status --json --no-such-flag\n", &mut out);
    let listed: BTreeSet<String> = baseline().into_iter().collect();
    let new: Vec<&String> = out.iter().filter(|n| !listed.contains(*n)).collect();
    assert_eq!(new, ["flag status --no-such-flag"]);
}

#[test]
fn a_flag_marked_with_no_building_feature_is_refused() {
    let features = [feature("done", Stage::Shipped)];
    assert_eq!(
        flag_word("--x:building=done", "status", &features),
        Err("api/commands.txt: --x is marked building=done, which has shipped".to_string())
    );
    assert_eq!(
        flag_word("--x:building=nope", "status", &features),
        Err("api/commands.txt: --x is marked building=nope, which is no feature".to_string())
    );
    assert_eq!(flag_word("--x", "status", &features), Ok(("--x", None)));
}

#[test]
#[should_panic(expected = "runs is marked building=plugins, which has shipped")]
fn the_read_refuses_a_shipped_features_mark_the_open_list_does_not_hold() {
    commands(
        "plugin runs --json building=plugins\n",
        &mut BTreeSet::new(),
    );
}

#[test]
#[should_panic(expected = "which is no feature")]
fn the_read_refuses_a_flag_of_no_feature() {
    commands("status --json:building=nope\n", &mut BTreeSet::new());
}

#[test]
fn a_containers_rows_are_a_variable_and_the_lines_of_its_gh() {
    let mut out = BTreeSet::new();
    let text = "TEHAS_GH\ngh --version\ngh a b --c -d\n";
    commands(text, &mut out);
    let got: Vec<&str> = out.iter().map(String::as_str).collect();
    assert_eq!(
        got,
        [
            "command gh",
            "command gh a b",
            "flag gh --version",
            "flag gh a b --c",
            "variable TEHAS_GH",
        ]
    );
    let marked = marked("command gh a b", "tehas-forge", FEATURES);
    assert!(marked.is_err(), "the mark of the rows a container had not");
}

#[test]
fn the_reads_leave_out_what_is_not_public() {
    let mut out = BTreeSet::new();
    commands(
        "# c\nplan --kind --out internal=--kind\nremote check-in --json building=remote-runner\nremote offers --json building=remote-runner\nsetup --repo --app-client-id:building=remote-runner\n",
        &mut out,
    );
    let got: Vec<&str> = out.iter().map(String::as_str).collect();
    assert_eq!(
        got,
        [
            "command plan",
            "command setup",
            "flag plan --out",
            "flag setup --repo"
        ]
    );

    let mut out = BTreeSet::new();
    let schema: Value = serde_json::from_str(
        r#"{"properties": {
            "running": {"items": {"properties": {"progress": {"properties": {"step": {}}}}}}
        }}"#,
    )
    .unwrap();
    fields("status", &schema, &mut out);
    let got: Vec<&str> = out.iter().map(String::as_str).collect();
    assert_eq!(
        got,
        ["field status.running", "field status.running[].progress"]
    );

    let mut out = BTreeSet::new();
    settings(
        r#"{"required": ["TEHAS_REPO"], "roles": ["OPS"],
            "settings": [{"name": "TEHAS_PLACEMENT"}, {"name": "TEHAS_WORK_ORDERS"}],
            "host": [{"name": "TEHAS_HOME"}]}"#,
        &mut out,
    );
    let got: Vec<&str> = out.iter().map(String::as_str).collect();
    assert_eq!(
        got,
        ["role OPS", "setting TEHAS_HOME", "setting TEHAS_REPO"]
    );
}

#[test]
fn a_frozen_name_is_a_baseline_line_the_product_no_longer_makes() {
    let listed: BTreeSet<String> = baseline().into_iter().collect();
    for line in rows(&read("api/frozen-2.x.txt")) {
        let name = line.split('\t').next().unwrap_or_default();
        assert!(
            listed.contains(name),
            "api/frozen-2.x.txt: {name} is no line of the baselines"
        );
    }
}

/// The names of the settings of `pub const TABLE` in rules.rs, as the shell
/// read them: a row names its setting by a `TEHAS_` string after the opener,
/// on its line or alone on the next.
fn table_setting_names() -> BTreeSet<String> {
    let text = read("console/core/src/settings/rules.rs");
    let (_, rest) = text
        .split_once("pub const TABLE: &[Setting] = &[\n")
        .expect("no TABLE in rules.rs");
    let body = rest.split_once("\n];").map_or(rest, |(b, _)| b);
    let mut out = BTreeSet::new();
    let mut lines = body.lines().peekable();
    while let Some(line) = lines.next() {
        let t = line.trim();
        for opener in ["always(", "given(", "given_or(", "required(", "row("] {
            let Some(rest) = t.strip_prefix(opener) else {
                continue;
            };
            if let Some(name) = rest.strip_prefix('"').and_then(|r| r.split('"').next()) {
                if is_tehas_name(name) {
                    out.insert(name.to_string());
                }
            } else if rest.trim().is_empty() {
                if let Some(next) = lines.peek() {
                    let n = next.trim().trim_matches(',').trim_matches('"');
                    if is_tehas_name(n) {
                        out.insert(n.to_string());
                    }
                }
            }
        }
    }
    out
}

/// The `TEHAS_` names of `KEPT` in load.rs: settings the load keeps out of
/// the caller's shell, whose manual rows the shell test let pass unnamed.
fn kept_setting_names() -> BTreeSet<String> {
    let text = read("console/core/src/settings/load.rs");
    let (_, rest) = text
        .split_once("pub(super) const KEPT: &[&str] = &[\n")
        .expect("no KEPT in load.rs");
    let body = rest.split_once("\n];").map_or(rest, |(b, _)| b);
    body.lines()
        .map(str::trim)
        .filter_map(|l| l.strip_prefix('"').and_then(|r| r.split('"').next()))
        .filter(|n| is_tehas_name(n))
        .map(str::to_string)
        .collect()
}

fn is_tehas_name(s: &str) -> bool {
    s.strip_prefix("TEHAS_").is_some_and(|rest| {
        !rest.is_empty()
            && rest
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b == b'_' || b.is_ascii_digit())
    })
}

fn is_name(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b == b'_' || b.is_ascii_digit())
}

/// The names at the front of the first cell of the Instance settings table
/// of host/docs/tools.md, as the shell read them: backticked words at the
/// front of a row, letters and underscores only, a trailing comma off, a
/// `<ROLE>` suffix for the PI_ENSEMBLE_ family, and the short `_NAME` of
/// the analytics row for its whole name.
fn manual_setting_rows() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut on = false;
    for line in read("host/docs/tools.md").lines() {
        if line.trim_end() == "## Instance settings" {
            on = true;
            continue;
        }
        if on && line.starts_with("## ") {
            break;
        }
        if !on || !line.starts_with("| ") {
            continue;
        }
        for field in line.split('`').skip(1).step_by(2) {
            let core = field.strip_suffix(',').unwrap_or(field);
            let ok = if let Some((head, _)) = core.split_once('<') {
                core.ends_with('>')
                    && !head.is_empty()
                    && head.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_')
            } else {
                !core.is_empty() && core.bytes().all(|b| b.is_ascii_alphabetic() || b == b'_')
            };
            if !ok {
                break;
            }
            let name = if core == "_NAME" {
                "TEHAS_SITE_ANALYTICS_NAME".to_string()
            } else {
                core.to_string()
            };
            let kept = if let Some(rest) = name.strip_prefix("TEHAS_") {
                is_name(rest)
            } else if let Some(rest) = name.strip_prefix("PI_ENSEMBLE_") {
                match rest.split_once('<') {
                    Some((head, tail)) => tail.ends_with('>') && is_name(head),
                    None => is_name(rest),
                }
            } else {
                false
            };
            if kept {
                out.insert(name);
            }
        }
    }
    out
}

#[test]
fn every_row_of_the_manual_names_a_read_setting() {
    // The case the shell test held before api/frozen-2.x.txt had its one
    // reader: a row of the manual's Instance settings table names a setting
    // the loader, the host, the frozen list or pi-rukas stands behind, and
    // every frozen setting has such a row telling the operator it is
    // ignored and goes in 3.0.
    let table = table_setting_names();
    let kept = kept_setting_names();
    let frozen: BTreeSet<String> = rows(&read("api/frozen-2.x.txt"))
        .filter_map(|l| l.strip_prefix("setting "))
        .map(|s| s.split('\t').next().unwrap_or(s).to_string())
        .collect();
    let manual = manual_setting_rows();
    for name in &manual {
        assert!(
            table.contains(name)
                || kept.contains(name)
                || frozen.contains(name)
                || name.starts_with("PI_ENSEMBLE_")
                || ["TEHAS_DISK_WAIT", "TEHAS_ISSUE_TYPES", "TEHAS_CYCLE_LOGIN"]
                    .contains(&name.as_str()),
            "no setting behind the row of {name}",
        );
    }
    for name in &frozen {
        assert!(
            manual.contains(name),
            "the frozen setting {name} has no row in the manual's table",
        );
    }
}
