use super::*;
use serde_json::json;
use std::collections::BTreeSet;
use std::path::PathBuf;
use tehas_core::features::{Stage, FEATURES};
use tehas_core::home::{Home, Live, State};
use tehas_core::log_line;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn source(file: &str) -> String {
    std::fs::read_to_string(root().join(file)).unwrap_or_else(|e| panic!("{file}: {e}"))
}

/// Every systemd unit of the tree, by its name.
fn units() -> Vec<String> {
    const KINDS: [&str; 7] = [
        "service", "timer", "socket", "path", "slice", "target", "mount",
    ];
    let mut out = Vec::new();
    let mut todo = vec![root().join("host")];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).unwrap().map(Result::unwrap) {
            let (path, kind) = (entry.path(), entry.file_type().unwrap());
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if kind.is_dir() {
                todo.push(path);
            } else if KINDS.contains(&ext) {
                out.push(entry.file_name().into_string().unwrap());
            }
        }
    }
    // An industry stops tehas-*.timer and tehas-*.path before it restores.
    let starts = |u: &String| u.ends_with(".timer") || u.ends_with(".path");
    let other = |u: &&String| starts(u) && !u.starts_with("tehas-");
    assert_eq!(out.iter().find(other), None, "it would go on in a restore");
    out.sort();
    out
}

/// The exit statuses: the common ones with their meaning, and each command's
/// own by its name in console/core/src/exit.rs.
fn exits() -> Vec<String> {
    let common = tehas_core::exit::COMMON.iter();
    let mut out: Vec<String> = common.map(|(n, what)| format!("{n} {what}")).collect();
    let text = source("console/core/src/exit.rs");
    let text = &text[..text.find("#[cfg(test)]").unwrap()];
    let mut command = "";
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("pub mod ") {
            command = name.trim_end_matches(" {");
        }
        if let Some((name, n)) = line
            .strip_prefix("    pub const ")
            .and_then(|l| l.split_once(": u8 = "))
        {
            out.push(format!("{command} {name} {}", n.trim_end_matches(';')));
        }
    }
    out
}

/// The parts of bootstrap.sh, each with the words of its usage.
fn bootstrap() -> Vec<String> {
    let text = source("bootstrap.sh");
    let up = text.lines().find_map(|l| l.strip_prefix("up_usage=\""));
    let up = up.unwrap().trim_end_matches('"').replace("\\\"", "\"");
    let usages: Vec<String> = text
        .split("usage: ")
        .skip(1)
        .filter_map(|l| l.split_once("./bootstrap.sh "))
        .map(|(_, l)| l.lines().next().unwrap())
        .map(|l| l.split("\" >&2").next().unwrap().trim_end_matches('"'))
        .map(|l| l.replace("$up_usage", &up))
        .collect();
    let parts = &text[text.rfind("\ncase \"${1:-}\" in\n").unwrap()..];
    let mut out: Vec<String> = parts
        .lines()
        .filter_map(|l| l.strip_prefix("  ")?.split_once(") "))
        .filter(|(part, does)| !part.starts_with(' ') && does.contains("do_"))
        .map(|(part, _)| {
            let of = |u: &&String| u.split(' ').next() == Some(part);
            usages.iter().find(of).cloned().unwrap_or(part.to_string())
        })
        .collect();
    out.sort();
    out
}

/// Each `tehas-` name in the sources of the adapter host's client that is no
/// agent's: the headers it sends to an upstream, and the one it reads.
fn headers() -> BTreeSet<String> {
    let dir = root().join("console/adapter/src/egress/config");
    let mut out = BTreeSet::new();
    for entry in std::fs::read_dir(&dir).unwrap().map(Result::unwrap) {
        let name = entry.file_name().into_string().unwrap();
        if !name.ends_with(".rs") || name == "tests.rs" {
            continue;
        }
        let text = std::fs::read_to_string(entry.path()).unwrap();
        let words = text.split('"').filter(|w| w.starts_with("tehas-"));
        // The bare prefix is what it takes from no caller.
        let header =
            |w: &&str| !w.ends_with('-') && w.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
        out.extend(words.filter(header).map(str::to_string));
    }
    assert!(out.remove("tehas-adapter"), "the client's agent");
    out
}

/// Files below a packed folder that an industry reads by their path, out of the
/// package of a release later than its own.
const READ_BY_PATH: [&str; 6] = [
    "api/plugins-default",
    "api/requires.json",
    "api/settings-rules.json",
    "host/labels.tsv",
    "host/release/install",
    "host/versions.env",
];

/// The paths in the package: the entries of lib/release.list, and what the
/// pack lays below libexec/ (console/xtask/src/pack.rs).
fn package() -> Vec<String> {
    let list = source("lib/release.list");
    let kept = ["dirs", "plain", "extra"].map(|s| crate::pack::release_list(&list, s));
    let mut out = kept.concat();
    out.extend(crate::pack::laid_in());
    for file in READ_BY_PATH {
        assert!(root().join(file).is_file(), "{file} is not in the tree");
        let below = |e: &String| file.starts_with(&format!("{e}/"));
        assert!(out.iter().any(below), "{file} is not packed");
        out.push(file.to_string());
    }
    out.sort();
    out
}

/// Where things stand on a machine, each with the line of the source that
/// puts or reads it there. No source says which places an industry reads, so
/// this table is made by hand, as are [`NAMES`] and [`READ_BY_PATH`]: an entry
/// that is gone from the code is red, and one that is missing here is not seen.
const PLACES: &[(&str, &str, &str)] = &[
    (
        "~/tehas/current",
        "host/release/install",
        "mv -Tf \"$home/tehas/current.new\" \"$home/tehas/current\"\n",
    ),
    (
        "~/tehas/versions/<tag>/VERSION",
        "host/release/install",
        "mv \"$tree\" \"$home/tehas/versions/$version\"\n",
    ),
    (
        "~/tehas/env.sh",
        "install.sh",
        "\"env.sh|$TEHAS_HOME/env.sh|644\"\n",
    ),
    (
        "~/.config/tehas/env",
        "install.sh",
        ". \"$HOME/.config/tehas/env\" ",
    ),
    (
        "~/.config/tehas/instance-dir",
        "lib/config.sh",
        "pointer=$HOME/.config/tehas/instance-dir\n",
    ),
    (
        "<instance>/instance.env",
        "console/core/src/kept.rs",
        "Kept::new(\"instance.env\", ",
    ),
    (
        "~/tehas/bin/tehas and tehasbot",
        "install.sh",
        "for f in tehas tehasbot; do\n  files+=(\"bin/$f|$TEHAS_HOME/bin/$f|755\")\n",
    ),
    (
        "~/tehas/edge/docs.compose.yaml",
        "install.sh",
        "|$TEHAS_HOME/edge/docs.compose.yaml|644\"\n",
    ),
    (
        "~/tehas/edge/router.compose.yaml",
        "install.sh",
        "|$TEHAS_HOME/edge/router.compose.yaml|644\"\n",
    ),
    (
        "/etc/tehas/instances/<id>",
        "bootstrap.sh",
        "plugin_records=$plugin_etc/tehas/instances\n",
    ),
    (
        "~/tehas/platform",
        "console/ops/src/update/checkout.rs",
        "let checkout = home.join(\"platform\");\n",
    ),
    (
        "~/tehas/work/<product>",
        "console/core/src/settings/load.rs",
        "vars.set(\"TEHAS_WORK_DIR\", format!(\"{home}/work/{name}\"));\n",
    ),
    (
        "~/tehas/work/<product>-<n>",
        "console/cycle/src/host.rs",
        "format!(\"{}-{}\", env(\"TEHAS_WORK_DIR\"), s.issue)\n",
    ),
    (
        "~/tehas/logs/dispatch.log",
        "host/systemd/tehas-dispatch.service",
        "/bin/tehasbot dispatch >> %h/tehas/logs/dispatch.log 2>&1",
    ),
    (
        "~/tehas/logs/refresh.log",
        "console/src/run.rs",
        "Some(format!(\"{home}/logs/refresh.log\"))",
    ),
    (
        "~/tehas/logs/work-<n>-<time>.jsonl",
        "console/cycle/src/work.rs",
        "home.join(format!(\"logs/work-{n}-{}.jsonl\", time::stamp(time::now())));\n",
    ),
    (
        "~/tehas/logs/work-<n>-<time>.jsonl.err",
        "console/cycle/src/work.rs",
        "PathBuf::from(format!(\"{}.err\", log.display()));\n",
    ),
    (
        "~/.config/tehas/adapter-app.pem",
        "console/core/src/kept.rs",
        "APP_KEY: Kept = Kept::new(\"adapter-app.pem\", ",
    ),
    (
        "~/.config/tehas/github-app.pem",
        "console/core/src/kept.rs",
        "OLD_APP_KEY: Kept = Kept::new(\"github-app.pem\", ",
    ),
    (
        "<instance>/models.json",
        "console/core/src/kept.rs",
        "MODELS: Kept = Kept::new(\"models.json\", ",
    ),
    (
        "<workspace>/.pi/work-state/<n>.json",
        "console/cycle/src/last_attempt.rs",
        "&format!(\".pi/work-state/{issue}.json\")",
    ),
    (
        "<workspace>/.pi/lean-state/<n>.json",
        "console/cycle/src/last_attempt.rs",
        "&format!(\".pi/lean-state/{issue}.json\")",
    ),
];

/// Names that a factory and its work go by, each with its line of the source. The
/// folder of the work inside the workspace is not among them: pi-rukas makes
/// it, and all that the factory says of that is the line it follows.
const NAMES: &[(&str, &str, &str)] = &[
    (
        "image tehas/pi-rukas:uid<uid>",
        "console/core/src/settings/load.rs",
        "format!(\"tehas/pi-rukas:uid{uid}\"),\n",
    ),
    (
        "branch lean/issue-<n>",
        "console/cycle/src/report.rs",
        "branch = format!(\"lean/issue-{issue}\");\n",
    ),
    (
        "marker <!-- pi-rukas:handoff issue=<n> cap=<word> -->",
        "console/core/src/question.rs",
        "<!-- pi-rukas:handoff issue=([0-9]+) cap=[A-Za-z0-9_.:-]{1,80} -->$",
    ),
    (
        "container tehas-work-<n>",
        "console/cycle/src/work.rs",
        "let name = format!(\"tehas-work-{n}\");\n",
    ),
    (
        "drop in <unit>.d/zzzz-tehas.conf",
        "bootstrap.sh",
        "\"$plugin_units/tehas-$1-$2.service.d/zzzz-tehas.conf\"; }",
    ),
    (
        "package tehas-<tag>-linux-x86_64.tar.gz",
        ".github/workflows/release.yml",
        "old=tehas-$TAG-linux-x86_64.tar.gz\n",
    ),
    (
        "variables TEHAS_MANAGER_NAME and TEHAS_MANAGER_VERSION",
        "console/core/src/settings.rs",
        "[\"TEHAS_MANAGER_NAME\", \"TEHAS_MANAGER_VERSION\"]\n",
    ),
    (
        "program /usr/local/bin/tehas-git-credential",
        "console/core/src/sandbox.rs",
        "CREDENTIAL_HELPER: &str = \"/usr/local/bin/tehas-git-credential\";\n",
    ),
    (
        "beside a package <file>.sha256",
        ".github/workflows/release.yml",
        "sha256sum \"$f\" >\"$f.sha256\"",
    ),
    (
        "beside a package <file>.minisig, signed as tehas <tag> <file>",
        ".github/workflows/release.yml",
        "              *) word=tehas ;;\n            esac\n            comment=\"$word $TAG $f\"\n            minisign -S ",
    ),
    (
        "group tehas-<id>",
        "bootstrap.sh",
        "groupadd --system \"tehas-$id\" ",
    ),
    (
        "the one line of /etc/tehas/instances/<id> is the instance directory",
        "bootstrap.sh",
        "plugin_record() { # <id> <path>\n  local new=$plugin_records/.$1.new\n  printf '%s\\n' \"$2\" >\"$new\"",
    ),
    (
        "tehas.slice MemoryMax=75%",
        "host/slice/tehas.slice",
        "\nMemoryMax=75%\n",
    ),
    (
        "tehas status, exit 3: health file, the dispatcher has not run",
        "console/src/status.rs",
        "no health file at {file} yet: the dispatcher has not run\");\n            return exit::NO;\n",
    ),
];

fn names() -> Vec<String> {
    for &(name, file, text) in NAMES {
        assert!(source(file).contains(text), "{name}: {file} has no {text}");
    }
    NAMES.iter().map(|(n, ..)| n.to_string()).collect()
}

/// What belongs to a feature beside the programs and units that its row of
/// console/core/src/features.rs names: the feature, a kind of the list, and how
/// its entries begin.
const OF_FEATURES: &[(&str, &str, &str)] = &[
    ("remote-runner", "exits", "remote "),
    ("read-interface", "exits", "read "),
    ("read-interface", "units", "tehas-read.service"),
    ("read-interface", "package", "libexec/tehas-read"),
];

/// `facts` without what belongs to a feature for which `building` is true.
fn without(mut facts: List, building: impl Fn(&str) -> bool) -> List {
    let mut out: Vec<(&str, String)> = OF_FEATURES
        .iter()
        .filter(|(feature, ..)| building(feature))
        .map(|(_, kind, begins)| (*kind, begins.to_string()))
        .collect();
    for f in FEATURES.iter().filter(|f| building(f.name)) {
        out.extend(f.units.iter().map(|u| ("units", u.to_string())));
        out.extend(
            f.programs
                .iter()
                .map(|p| ("package", format!("libexec/{p}"))),
        );
    }
    for (kind, begins) in out {
        let entries = facts[kind].as_array_mut().unwrap();
        entries.retain(|e| !e.as_str().unwrap().starts_with(&begins));
    }
    facts
}

fn is_building(feature: &str) -> bool {
    let row = FEATURES.iter().find(|f| f.name == feature);
    row.unwrap_or_else(|| panic!("no feature {feature}")).stage == Stage::Building
}

fn places() -> Vec<String> {
    for &(place, file, text) in PLACES {
        assert!(source(file).contains(text), "{place}: {file} has no {text}");
    }
    let home = Home::new(Path::new("~/tehas"));
    let of_home = [
        home.state(State::Backups),
        home.state(State::AnalyticsDb),
        home.state(State::ReleaseHistory),
        home.live(Live::Health),
    ];
    let mut out: Vec<String> = PLACES.iter().map(|(p, ..)| p.to_string()).collect();
    out.extend(of_home.map(|p| p.display().to_string()));
    out.sort();
    out
}

/// The words that install.sh takes.
fn install() -> String {
    let text = source("install.sh");
    let usage = text.split("echo \"usage: ").nth(1).unwrap();
    usage.split('"').next().unwrap().to_string()
}

/// The arguments that host/release/install takes, with a word where one follows.
fn installer() -> Vec<String> {
    let text = source("host/release/install");
    let from = &text[text.find("\nwhile [ \"$#\" -gt 0 ]; do\n").unwrap()..];
    let from = &from[..from.find("\n  esac\n").unwrap()];
    let mut out = vec!["<user>".to_string()];
    assert!(from.ends_with("\n    *) [ -z \"$user\" ] || usage; user=$1 ;;"));
    for line in from.lines().filter_map(|l| l.strip_prefix("    ")) {
        let Some((options, does)) = line
            .split_once(") ")
            .filter(|(o, _)| o.starts_with('-') && !o.contains('*'))
        else {
            continue;
        };
        let word = if does.contains("-ge 2 ]") {
            " <word>"
        } else {
            ""
        };
        out.extend(options.split(" | ").map(|o| format!("{o}{word}")));
    }
    out.sort();
    out
}

/// The code of each Rust file below `folder` outside the tests, by its path.
fn product(folder: &str) -> Vec<(String, String)> {
    let mut todo = vec![root().join(folder)];
    let mut out = Vec::new();
    while let Some(path) = todo.pop() {
        if path.is_dir() {
            if !path.ends_with("tests") {
                todo.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
            }
            continue;
        }
        let name = path.display().to_string();
        if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            let text = crate::tag::tests::without_tests(&text);
            let code = |l: &&str| !l.trim_start().starts_with("//");
            let code: Vec<&str> = text.lines().filter(code).collect();
            out.push((name, code.join("\n")));
        }
    }
    out
}

/// How a line of the dispatcher's log begins that says why an issue does not
/// start: an industry takes these issues out of those that are ready. The core's
/// `log_line` makes each, and the poll's own tests see that no other is printed.
fn log_lines() -> Vec<String> {
    let say = "outln!(\"{} {line}\", iso_now());";
    assert!(
        source("console/dispatch/src/poll.rs").contains(say),
        "the time"
    );
    let line = |word: &str| format!("<time> {}", log_line::held(word, "<n>", "").trim_end());
    let mut out = vec![line(log_line::WAIT), line(log_line::SKIP)];
    out.sort();
    out
}

/// Nobody writes such a line, or a request to a gateway, beside its owner.
#[test]
fn a_line_and_a_request_have_one_owner() {
    for (file, text) in product("console/dispatch/src") {
        for word in [log_line::WAIT, log_line::SKIP] {
            let begins = format!("\"{word} ");
            let by_hand = text.split(&begins).skip(1);
            let line = by_hand
                .filter(|r| !r.starts_with("pull request #"))
                .find_map(|r| r.lines().next());
            assert_eq!(line, None, "{file}: a line of \"{word}\" by hand");
        }
    }
    for (file, text) in product("console/adapter/src/egress") {
        let owner = file.ends_with("config/requests.rs");
        assert!(
            owner || !text.contains("/v2"),
            "{file} names a path of its own"
        );
        let send = file.ends_with("config/send.rs") || file.ends_with("egress/direct.rs");
        assert!(send || !text.contains("Request::builder"), "{file}");
    }
}

/// The markers that tehas leaves in a comment or a body, as they are written.
fn markers() -> Vec<String> {
    let table = source("host/markers.tsv");
    let rows = table
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty());
    rows.map(|row| row.split('\t').nth(1).unwrap().to_string())
        .collect()
}

/// The release of pi-rukas that the factory follows.
fn follows() -> String {
    let versions = source("host/versions.env");
    let mut lines = versions
        .lines()
        .filter_map(|l| l.strip_prefix("PI_RUKAS_FOLLOW="));
    lines.next().unwrap().to_string()
}

/// The version of a store's schema, as its source has it.
fn schema(file: &str) -> u64 {
    let text = source(file);
    let version = text.split("pub const SCHEMA_VERSION: i64 = ").nth(1);
    let version = version.and_then(|s| s.split(';').next()).unwrap();
    version.parse().unwrap()
}

/// The facts of the list, as the code has them: all but what is being built.
fn facts() -> List {
    without(every_fact(), is_building)
}

fn every_fact() -> List {
    let rules: Value = serde_json::from_str(&source("api/settings-rules.json")).unwrap();
    let key = source("host/release/minisign.pub");
    let facts = json!({
        "units": units(),
        "exits": exits(),
        "bootstrap": bootstrap(),
        "headers": headers(),
        "install": install(),
        "installer": installer(),
        "log": log_lines(),
        "requests": tehas_adapter::egress::config::requests::forms(),
        "places": places(),
        "required": rules["required"],
        "labels": ["name", "colour", "description", "port word"],
        "package": package(),
        "store": schema("console/store/src/db.rs"),
        "analytics": schema("console/analytics/src/db.rs"),
        "names": names(),
        "markers": markers(),
        "pi-rukas": follows(),
        "key": key.lines().nth(1).unwrap(),
    });
    facts.as_object().unwrap().clone()
}

/// An entry that the code has no more is red, and so is one that the list lacks,
/// but for the kinds whose tables are made by hand ([`PLACES`]).
#[test]
fn the_list_is_what_the_code_has() {
    let listed = read(Some(&source(FILE)), "the tree").unwrap();
    let wrong = changes(&listed, &facts());
    // The code's own answer, to put in the file.
    let whole = serde_json::to_string_pretty(&facts()).unwrap();
    assert!(
        wrong.is_empty(),
        "{FILE} is not what the code has. Before vX.Y.0 change it in this pull request; a patch cannot: {wrong:#?}\nthe code has:\n{whole}"
    );
    for (kind, entries) in &listed {
        let empty = entries.as_array().is_some_and(Vec::is_empty);
        assert!(!empty, "{kind} was not found in the code");
    }
}

/// What a feature owns is out while it is built and in once it ships, and each
/// row says something of the code.
#[test]
fn a_feature_comes_into_the_list_when_it_ships() {
    let has = |list: &List, kind: &str, begins: &str| {
        let entries = list[kind].as_array().unwrap();
        entries
            .iter()
            .any(|e| e.as_str().unwrap().starts_with(begins))
    };
    let every = every_fact();
    for (feature, kind, begins) in OF_FEATURES {
        is_building(feature);
        assert!(
            has(&every, kind, begins),
            "{feature}: no {begins} in {kind}"
        );
        let building = without(every.clone(), |f| f == *feature);
        assert!(!has(&building, kind, begins), "{feature}: {begins}");
    }
    assert_eq!(without(every.clone(), |_| false), every);
    // A row of features.rs counts by itself.
    let gate = without(every, |f| f == "plugins");
    assert!(!has(&gate, "units", "tehas-plugin-gate.service"));
    assert!(!has(&gate, "package", "libexec/tehas-plugin-gate"));
}

/// The columns of host/labels.tsv have no heading, so their shape is held.
#[test]
fn a_label_has_its_four_columns() {
    let hex = |c: &str| c.len() == 6 && c.bytes().all(|b| b.is_ascii_hexdigit());
    for row in source("host/labels.tsv").lines() {
        let cells: Vec<&str> = row.split('\t').collect();
        let [name, colour, description, word] = cells[..] else {
            panic!("{row}");
        };
        assert!(!name.contains(' ') && hex(colour), "{row}");
        assert!(description.contains(' ') && word.contains("::"), "{row}");
    }
}

/// A list with each of `changes`: a kind and the JSON of its entries.
fn list(changes: &[(&str, &str)]) -> String {
    let mut list = json!({"units": ["a.service", "b.timer"], "store": 39});
    for (kind, entries) in changes {
        list[*kind] = serde_json::from_str(entries).unwrap();
    }
    list.to_string()
}

/// Until vX.Y.0 the list goes with the code, and nothing is refused.
#[test]
fn a_list_may_change_until_the_first_release_of_its_minor() {
    let (was, now) = (list(&[]), list(&[("store", r#"40"#)]));
    for tag in ["v2.4.0-alpha.2", "v2.4.0-rc.1", "v2.4.0", "v2.5.0-alpha.1"] {
        assert_eq!(held(tag, Some(&now), Some(&was)), Ok(vec![]), "{tag}");
        assert_eq!(held(tag, Some(&now), None), Ok(vec![]), "{tag}");
        assert!(held(tag, None, None).is_err(), "{tag}");
        assert!(held(tag, Some("["), None).is_err(), "{tag}");
    }
    assert_eq!(held("v2.3.9", None, None), Ok(vec![]));
}

#[test]
fn a_patch_changes_nothing_of_the_list() {
    let was = list(&[]);
    for tag in ["v2.4.1", "v2.4.1-beta.1", "v2.4.12", "v3.0.1"] {
        assert_eq!(held(tag, Some(&was), Some(&was)), Ok(vec![]), "{tag}");
        for (now, says) in [
            (
                list(&[("store", r#"40"#)]),
                "store: `39` is gone; store: `40` is new",
            ),
            (
                list(&[("units", r#"["a.service"]"#)]),
                "units: `b.timer` is gone",
            ),
            (
                list(&[("units", r#"["a.service", "b.timer", "c.path"]"#)]),
                "units: `c.path` is new",
            ),
            (list(&[("key", r#""k""#)]), "key: `k` is new"),
            (list(&[("units", r#"["b.timer", "a.service"]"#)]), "units: "),
            (list(&[("units", r#"[]"#)]), "units: `a.service` is gone"),
            (list(&[("more", r#"[]"#)]), "more: the whole kind"),
        ] {
            let why = held(tag, Some(&now), Some(&was)).unwrap_err();
            assert!(why.contains(says), "{says}: {why}");
        }
    }
    // The package alone may grow, and what is new is named; nothing goes from it.
    let packed = |files: &str| list(&[("package", files)]);
    let was = packed(r#"["api", "libexec/store"]"#);
    let grown = packed(r#"["api", "libexec/mend", "libexec/store"]"#);
    assert_eq!(
        held("v2.4.1", Some(&grown), Some(&was)),
        Ok(vec![
            "New in the package since v2.4.0: `libexec/mend`.".to_string()
        ])
    );
    for less in [r#"["api"]"#, r#"["api", "libexec/mend"]"#] {
        let why = held("v2.4.1", Some(&packed(less)), Some(&was)).unwrap_err();
        assert!(why.ends_with("package: `libexec/store` is gone"), "{why}");
    }
    let both = list(&[
        ("package", r#"["api", "x", "libexec/store"]"#),
        ("store", "40"),
    ]);
    assert!(held("v2.4.1", Some(&both), Some(&was)).is_err());
    // What is no text is no file, and nothing that a patch may add.
    for odd in ["7", r#"{"x": 1}"#, "null"] {
        let now = packed(&format!(r#"["api", "libexec/store", {odd}]"#));
        let why = held("v2.4.1", Some(&now), Some(&was)).unwrap_err();
        assert!(why.contains("package: `"), "{odd}: {why}");
    }
    // pi-rukas moves within its major, and the move is told.
    let follows = |release: &str| list(&[("pi-rukas", &format!("\"{release}\""))]);
    let was = follows("release:3.0");
    for other in ["release:3.1", "release:3.12", "release:3"] {
        let told = held("v2.4.1", Some(&follows(other)), Some(&was)).unwrap();
        let says = format!("pi-rukas goes from release:3.0 to {other}: look whether");
        assert!(told.len() == 1 && told[0].starts_with(&says), "{told:?}");
    }
    for other in [
        "release:4.0",
        "release:30.1",
        "release:2.9",
        "commit:3.1",
        "release:",
        "3.1",
    ] {
        let why = held("v2.4.1", Some(&follows(other)), Some(&was)).unwrap_err();
        let says = format!("pi-rukas: `release:3.0` is gone; pi-rukas: `{other}` is new");
        assert!(why.ends_with(&says), "{why}");
    }
    let commit = follows("commit:3.1");
    assert!(held("v2.4.1", Some(&follows("commit:3.2")), Some(&commit)).is_err());
    // Each kind is said for itself, and one that stands as it was is not.
    let now = list(&[
        ("store", r#"40"#),
        ("units", r#"["b.timer", "a.service"]"#),
        ("key", r#""k""#),
    ]);
    let was = list(&[("key", r#""k""#)]);
    let why = held("v2.4.1", Some(&now), Some(&was)).unwrap_err();
    let says = "since v2.4.0: store: `39` is gone; store: `40` is new; units: the entries stand in another way";
    assert!(why.ends_with(says), "{why}");
    // No list to hold it to is no yes.
    assert!(held("v2.4.1", Some(&was), None).is_err());
    assert!(held("v2.4.1", Some(&was), Some("{")).is_err());
    assert!(held("v2.4.1", None, Some(&was)).is_err());
}
