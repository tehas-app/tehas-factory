//! The `TEHAS_*` names tehas reads that are no setting, each with why. They
//! are internal: any release may change them. A name an operator sets has a
//! rule: a row of [`super::rules::TABLE`] for an instance, or of
//! [`super::rules::HOST`] for the host. The load's `KEPT` list says only which
//! names survive its sweep of the environment, so each of them is ruled or
//! listed here too. The test below holds every name the installed source
//! reads to a rule, to this list, to the load's retired or ignored names, or to a row of
//! api/renames-1.0.tsv, so a new knob cannot go in without a rule.

use super::{load, renamed, rules};

/// One name each.
pub const UNRULED: &[(&str, &str)] = &[
    ("TEHAS_WORK_DIR", "set by the load: where a cycle works"),
    (
        "TEHAS_HOOK_OFF",
        "given to a git that tehas starts on the host: the value of the words that name a hook",
    ),
    (
        "TEHAS_FIRST_INSTALL",
        "set by the console's setup for both of its install.sh runs: a record that could not mint through the upstream goes on as on a first install",
    ),
    (
        "TEHAS_CYCLE_LOGIN",
        "refused by the load: a cycle's token comes from the adapter's app",
    ),
    (
        "TEHAS_CYCLE_DONE_WAIT",
        "a test's bound on the poll's stop of a cycle",
    ),
    (
        "TEHAS_FAULT_CALLS",
        "a test's file where the store stub writes the calls it was asked to make",
    ),
    (
        "TEHAS_WORK_LAW_CHILD",
        "a test's console run by the law child of tehas work",
    ),
    (
        "TEHAS_WORK_LAW_OUT",
        "a test's file the law child writes what it said to",
    ),
    (
        "TEHAS_PINWORLD_DIR",
        "a test's folder with the files of the published plugin package, read by the laws of the adapter host over them",
    ),
    (
        "TEHAS_WORK_LAW_SERVED",
        "a test's mark that the law child answers through the served path",
    ),
    (
        "TEHAS_CREDENTIAL_DIR",
        "the place the container's credential folder is read from: the image's git credential helper of this line reads its two files there, and the host mounts the one folder there",
    ),
    (
        "TEHAS_GH",
        "which program gh is in a container (host/sandbox/forge-switch): the start of a cycle or a planning turn sets it, no setting does",
    ),
    (
        "TEHAS_DISPATCH_LOCK_WAIT",
        "tehas update's wait, from the environment of its run",
    ),
    (
        "TEHAS_UPDATE_LOCK_FD",
        "handed by tehas update to install.sh",
    ),
    (
        "TEHAS_INSTALL_STAGE",
        "read by the installer inside the release: the base it makes the release's root's-alone staging place under",
    ),
    ("TEHAS_FLAGS_TEST_NOW", "a test's clock"),
    ("TEHAS_STORE_TEST_NOW", "a test's clock"),
    (
        "TEHAS_STORE_TEST_BUSY_REPORT",
        "a test's view of the store's retries",
    ),
    (
        "TEHAS_RELAY_DIR",
        "the ask client of a container: the relay, for tests",
    ),
    (
        "TEHAS_RELAY_WAIT",
        "the ask client of a container: the relay's wait",
    ),
    ("TEHAS_ADAPTER_WRITES_LOG", "an older tehas's log of writes"),
    ("TEHAS_MCP_MASK", "handed by tehasbot mcp to the MCP server"),
    (
        "TEHAS_PREVIEW_SETTLE",
        "handed by the console to a preview run",
    ),
    ("TEHAS_REFRESH_LOG", "handed by the console to a refresh"),
    ("TEHAS_ETC", "the login script's /etc, for tests"),
    ("TEHAS_BASE", "an argument of the sandbox image build"),
    ("TEHAS_UID", "an argument of the sandbox image build"),
    ("TEHAS_CYCLE_BIN", "an argument of the sandbox image build"),
    (
        "TEHAS_RUKAS_IMAGES",
        "an argument of the sandbox image build",
    ),
    ("TEHAS_SSH", "release tooling, not installed"),
    // The load keeps these from the environment (KEPT in load.rs).
    ("TEHAS_WORK_CMD", "a test's tehas work"),
    ("TEHAS_STATUS_CMD", "a test's tehasbot status"),
    (
        "TEHAS_CONSOLE",
        "the console a test or the release tooling runs",
    ),
    ("TEHAS_CONSOLE_CMD", "a test's console"),
    ("TEHAS_INDEX_CMD", "a test's index"),
    ("TEHAS_PLAN_CMD", "a test's planning turn"),
    ("TEHAS_PLAN_START_CMD", "a test's start of a planning turn"),
    ("TEHAS_INDEX_START_CMD", "a test's start of the index"),
    ("TEHAS_INDEX_LOCK_WAIT", "a test's bound on the index lock"),
    ("TEHAS_DEV_LOCK_WAIT", "a test's bound on the dev lock"),
    (
        "TEHAS_DEV_TOKEN_WAIT",
        "a test's bound on the wait for a caller's token",
    ),
    ("TEHAS_CYCLE_START_CMD", "a test's start of a cycle"),
    ("TEHAS_CYCLE_STOP_CMD", "a test's stop of a cycle"),
    (
        "TEHAS_CYCLE_START_WAIT",
        "a test's bound on a cycle's start",
    ),
    ("TEHAS_CGROUP_ROOT", "a test's /sys/fs/cgroup"),
    (
        "TEHAS_DISK_WAIT",
        "the bound of tehas disk's walk, for tests",
    ),
    ("TEHAS_PREFLIGHT_WAIT", "a test's bound on the preflight"),
    ("TEHAS_STOP_WAIT", "a test's bound on a stop"),
    ("TEHAS_FETCH_WAIT", "a test's bound on a fetch"),
    ("TEHAS_CHECK_WAIT", "a test's bound on a check"),
    ("TEHAS_CONSOLE_WAIT", "a test's bound on the console"),
    (
        "TEHAS_WORK_GRACE",
        "a test's grace past a cycle's time limit",
    ),
    ("TEHAS_WATCH_TICK", "a test's tick of the cycle's watch"),
    ("TEHAS_WATCH_CLOCK", "a test's clock of the cycle's watch"),
    (
        "TEHAS_CAPS_WAIT",
        "a test's bound on asking an image's capabilities",
    ),
    ("TEHAS_TEXT_WAIT", "a test's bound on an attachment's text"),
    (
        "TEHAS_CYCLE_RETRY_WAIT",
        "a test's pause before a cycle's retry",
    ),
    (
        "TEHAS_CYCLE_STOP_GH_WAIT",
        "a test's bound on the adapter at a cycle's stop",
    ),
    (
        "TEHAS_CYCLE_FROM",
        "handed by tehas-cycle@.service to tehasbot cycle",
    ),
    (
        "TEHAS_CYCLE_ATTEMPT",
        "handed by tehasbot cycle to tehas work",
    ),
    ("TEHAS_TIDY_CMD", "a test's tidy"),
    ("TEHAS_FINISH_CMD", "a test's finish"),
    ("TEHAS_DISPATCH_CMD", "a test's dispatcher"),
    ("TEHAS_HEALTH_CMD", "a test's health"),
    ("TEHAS_ANALYTICS_WAIT", "a test's bound on analytics"),
    ("TEHAS_FROM_POLL", "handed by the poll to tehasbot status"),
    (
        "TEHAS_GH_TOKEN",
        "handed by the poll to the commands it runs",
    ),
    ("TEHAS_ADAPTER_API", "a test's code host API"),
    (
        "TEHAS_ADAPTER_APP_KEY",
        "handed by tehas setup for a key it has not installed yet",
    ),
    (
        "TEHAS_MANAGER_NAME",
        "written by a program that manages the factory, its own name, shown by tehas health",
    ),
    (
        "TEHAS_MANAGER_VERSION",
        "written by a program that manages the factory, shown by tehas health",
    ),
    ("TEHAS_SETTINGS_CMD", "a test's console for the settings"),
    (
        "TEHAS_ADAPTER_SOCK_DIR",
        "the adapter host's socket directory, given by the operator to each program that takes its ports",
    ),
    (
        "TEHAS_LIVE_CALLS",
        "the live run script's word naming the record of served calls, kept for what a command runs: no setting of the instance",
    ),
    (
        "TEHAS_CYCLE_MARK",
        "tehas-cycle's mark on every program it starts, so their calls ride the cycles' socket: no setting of the instance",
    ),
    (
        "TEHAS_DISPATCH_MARK",
        "tehas-dispatch's mark on the runs of its poll it starts, so their calls ride the dispatcher's socket: no setting of the instance",
    ),
    (
        "TEHAS_ADAPTER_COMPONENT",
        "the adapter host's component: a test's seam over the default beside the program",
    ),
    (
        "TEHAS_ADAPTER_INSTANCE_RECORD",
        "the adapter host's instance record: a test's seam over the default under /etc/tehas",
    ),
    (
        "TEHAS_ADAPTER_RUN",
        "the adapter host's run directory: a test's seam over the default under /var/lib/tehas",
    ),
    (
        "TEHAS_ADAPTER_LOGIN_UID",
        "the adapter host's login uid, rendered by the instance's unit",
    ),
    (
        "TEHAS_ADAPTER_AGENT_UID",
        "the adapter host's agent uids: rendered by the unit of an instance whose agent has a socket of its own, the uid the host admits there, or several with one space between two",
    ),
    (
        "TEHAS_ADAPTER_FOR",
        "the adapter host's word for the project it is the settings row's for, named by that host's unit alone",
    ),
    (
        "TEHAS_OPERATOR_LOGIN_UID",
        "the operator door's login uid, rendered by the instance's unit",
    ),
    ("TEHAS_GATE_POLL", "release tooling, not installed"),
    ("TEHAS_GATE_RUN", "release tooling, not installed"),
    ("TEHAS_PACK_ROOT", "release tooling, not installed"),
    (
        "TEHAS_LAB_BUILD",
        "set by install.sh while cargo builds, read when tehas-core is compiled",
    ),
    (
        "TEHAS_TSC",
        "the pinned tsc of the kit's type check, a workspace test",
    ),
    ("TEHAS_KNOWN", "a rehearsal test's placeholder setting"),
    ("TEHAS_ADAPTER_", "the prefix of the service's settings, kept from the child by name"),
];

/// Every name that starts with one of these.
pub const FAMILIES: &[(&str, &str)] = &[
    (
        "TEHAS_SLICE_",
        "what the slice's probe prints for the console",
    ),
    ("TEHAS_TEST_", "the tests' and the gate's own"),
    ("TEHAS_FIXER_", "refused by the load: the fixer is gone"),
];

/// A setting of the instance or of the host, a model key's name included.
fn ruled(name: &str) -> bool {
    name.starts_with(rules::MODEL_KEY)
        || name.starts_with(crate::plugin::GRANTS)
        || name.starts_with(rules::PLUGIN_ORIGINS)
        || rules::TABLE
            .iter()
            .chain(rules::HOST)
            .any(|s| s.name == name)
}

/// Whether tehas knows `name`: a ruled setting, a name the load refuses or
/// derives, a renamed or removed setting, or one of this file. A name the
/// load keeps is not known for that alone.
pub fn known(name: &str) -> bool {
    // The load gives each size setting in megabytes too.
    let derived = name.strip_suffix("_MB").is_some_and(|base| {
        rules::TABLE
            .iter()
            .any(|s| s.name == base && matches!(s.rule, rules::Rule::FreeDisk))
    });
    ruled(name)
        || derived
        || load::retired(name)
        || load::ignored(name)
        || renamed::rows().iter().any(|r| r.old == name)
        || crate::carry::rows().iter().any(|r| r.old == name)
        || UNRULED.iter().any(|(n, _)| *n == name)
        || FAMILIES.iter().any(|(f, _)| name.starts_with(f))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            if p.is_dir() {
                if !matches!(
                    name.as_str(),
                    "target" | "tests" | "docs" | "fun" | "node_modules"
                ) {
                    walk(&p, out);
                }
            } else {
                out.push(p);
            }
        }
    }

    /// The `TEHAS_` names in `text`: after a quote in Rust, as words in a
    /// script.
    fn names(text: &str, rust: bool) -> Vec<String> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(at) = rest.find("TEHAS_") {
            let before = rest[..at].chars().last();
            let tail = &rest[at..];
            let end = tail
                .find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
                .unwrap_or(tail.len());
            let word_start = !before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            if (rust && before == Some('"')) || (!rust && word_start) {
                found.push(tail[..end].to_string());
            }
            rest = &tail[end.max(1)..];
        }
        found
    }

    /// Rust source with its test module, if it ends with one, cut off.
    fn installed_rust(text: &str) -> &str {
        let cut = text
            .match_indices("#[cfg(test)]")
            .find(|(at, m)| text[at + m.len()..].trim_start().starts_with("mod "))
            .map_or(text.len(), |(at, _)| at);
        &text[..cut]
    }

    #[test]
    fn every_name_the_source_reads_is_ruled_or_internal() {
        let root = root();
        let mut files = Vec::new();
        walk(&root.join("console"), &mut files);
        for dir in ["bin", "lib", "libexec", "host"] {
            walk(&root.join(dir), &mut files);
        }
        files.push(root.join("install.sh"));
        files.push(root.join("bootstrap.sh"));
        let mut unknown = Vec::new();
        let mut read = 0;
        for f in files {
            let Ok(text) = fs::read_to_string(&f) else {
                continue;
            };
            let name = f.file_name().unwrap_or_default().to_string_lossy();
            let rust = name.ends_with(".rs");
            if rust && (name.ends_with("_tests.rs") || name == "tests.rs") {
                continue;
            }
            read += 1;
            let text = if rust { installed_rust(&text) } else { &text };
            for n in names(text, rust) {
                // The bare prefix is the family itself.
                if n != "TEHAS_" && !known(&n) {
                    unknown.push(format!(
                        "{n} in {}",
                        f.strip_prefix(&root).unwrap_or(&f).display()
                    ));
                }
            }
        }
        assert!(
            read > 100,
            "the source was not found under {}",
            root.display()
        );
        unknown.sort();
        unknown.dedup();
        assert!(
            unknown.is_empty(),
            "give each a rule in settings/rules.rs, or a line in settings/unruled.rs:\n{}",
            unknown.join("\n")
        );
    }

    #[test]
    fn the_scan_finds_a_name_in_a_string_and_in_a_script() {
        assert_eq!(
            names(r#"env("TEHAS_NEW_KNOB") // TEHAS_X"#, true),
            ["TEHAS_NEW_KNOB"]
        );
        assert_eq!(
            names("x=${TEHAS_NEW_KNOB:-1} MY_TEHAS_Y", false),
            ["TEHAS_NEW_KNOB"]
        );
        assert!(!known("TEHAS_NEW_KNOB"));
        assert!(known("TEHAS_REPO"));
        assert!(known("TEHAS_CLEAN_MIN_FREE_MB"));
        assert!(!known("TEHAS_REPO_MB"));
        assert!(known("TEHAS_MODEL_KEY_MAIN"));
        assert!(known("TEHAS_HOME"));
        assert!(known("TEHAS_OWNER"));
        assert!(known("TEHAS_ADAPTER"));
        assert!(known("TEHAS_ADAPTER_UPSTREAM_CERT_KEY"));
        assert!(known("TEHAS_PLUGIN_ORIGINS_FLOORPLAN"));
        assert_eq!(
            installed_rust("a\n#[cfg(test)]\nmod tests { \"TEHAS_X\" }"),
            "a\n"
        );
    }

    #[test]
    fn no_unruled_name_has_a_rule_too() {
        for (name, _) in UNRULED {
            assert!(!ruled(name), "{name} is ruled");
        }
    }

    #[test]
    fn every_name_the_load_keeps_is_ruled_or_internal() {
        // A carry row is a third home: kept and still read under the old name.
        let internal = |n: &str| {
            UNRULED.iter().any(|(u, _)| *u == n)
                || FAMILIES.iter().any(|(f, _)| n.starts_with(f))
                || crate::carry::carried(n).is_some()
        };
        for name in load::KEPT {
            assert!(
                ruled(name) != internal(name),
                "{name}: give it a rule or a line in UNRULED, not both"
            );
        }
        assert!(ruled("TEHAS_HOME") && ruled("TEHAS_MCP_KEYS"));
        assert!(ruled("TEHAS_BUILD_TIMEOUT") && load::KEPT.contains(&"TEHAS_BUILD_TIMEOUT"));
        assert!(!ruled("TEHAS_WORK_CMD") && internal("TEHAS_WORK_CMD"));
    }
}
