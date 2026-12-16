//! `tehas-cycle report <issue>` against a stub store, gh and docker: the order
//! of its writes, its tries, and each try's row in the journal. The cases of
//! the report's words are the shell tests', run a second time with it on.

mod common;

use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output};
use tehas_core::home::{Home, State};
use tehas_core::testdir::TestDir;

const STORE: &str = r#"#!/usr/bin/env bash
d=$(dirname "$0")
printf 'store %s\n' "$*" >>"$d/../calls.log"
if [ -f "$d/../store-fail" ] && [[ "$*" == $(cat "$d/../store-fail")* ]]; then
  echo "store: refused #7: not now" >&2
  exit 1
fi
case $1 in
  poll-begin) echo '{"api":1,"verb":"poll-begin","ok":true,"at":100}' ;;
  journal-record) n=$(($(cat "$d/../n" 2>/dev/null || echo 0) + 1)); echo "$n" >"$d/../n"
    echo "{\"api\":1,\"verb\":\"journal-record\",\"ok\":true,\"action\":$n}" ;;
  cycle-show) echo '{"api":1,"verb":"cycle-show","ok":true,"cycle":null}' ;;
  approval-current) echo '{"api":1,"verb":"approval-current","ok":true,"current":null}' ;;
  history-show) echo '{"api":1,"verb":"history-show","ok":true,"rows":[]}' ;;
  *) echo "{\"api\":1,\"verb\":\"$1\",\"ok\":true}" ;;
esac
"#;

const GH: &str = r#"#!/usr/bin/env bash
d=$(dirname "$0")
body=""
case " $* " in *" --body-file - "* | *" --input - "*) body=$(cat) ;; esac
printf 'gh %s%s\n' "$*" "${body:+ <<< $body}" >>"$d/../calls.log"
if [ -f "$d/../gh-hangs" ]; then exec sleep 30; fi
if [ -f "$d/../gh-fail" ]; then
  while IFS= read -r p; do case "$*" in *"$p"*)
    # gh-fail-once: the call fails the first time only.
    [ ! -f "$d/../gh-fail-once" ] || rm -f "$d/../gh-fail"
    cat "$d/../gh-says" >&2 2>/dev/null || echo "gh: HTTP 422" >&2; exit 1 ;; esac; done <"$d/../gh-fail"
fi
# What a ticket read asks beside the issue's: nothing beside it.
case "$*" in *"subIssues(first: 100"*) sed "s/@N@/7/g" "$d/../ticket-beside.json"; exit ;; esac
# The bot's pull requests on a branch, as the code host's list asks them:
# prs.json as GitHub's GraphQL gives it.
case "$*" in *"pullRequests(first: 100"*)
  head=$(printf "%s\n" "$@" | sed -n "s/^head=//p")
  jq -n --argjson prs "$(cat "$d/../prs.json" 2>/dev/null || echo '[]')" --arg head "$head" \
    --arg repo a/b -f "$d/../pulls.jq"
  exit ;;
esac
case "$1 $2" in
  "api repos/a/b/issues/7/comments?per_page=100") cat "$d/../comments.json" 2>/dev/null || exit 1 ;;
  "api repos/a/b/issues/7/comments") echo 4002 ;;
  "api repos/a/b/pulls/9") cat "$d/../pull.json" 2>/dev/null || exit 1 ;;
  "api repos/a/b/issues/7") cat "$d/../issue.json" 2>/dev/null || sed "s/@N@/7/g; s|acme/widget|a/b|" "$d/../issue-rest.json" ;;
esac
"#;

struct Host {
    dir: TestDir,
}

fn exe(p: &Path, text: &str) {
    tehas_core::testing::write_exe(p, text).unwrap();
}

impl Host {
    fn new(name: &str) -> Host {
        let dir = TestDir::new(&format!("apply-{name}"));
        for d in ["libexec", "bin", "logs", "work"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        fs::create_dir_all(Home::new(dir.path()).cycles_dir()).unwrap();
        exe(&dir.join("libexec/store"), STORE);
        exe(&dir.join("bin/gh"), GH);
        fs::write(dir.join("pulls.jq"), include_str!("fixtures/pulls.jq")).unwrap();
        let issue = include_str!("fixtures/templates/issue-rest.json");
        fs::write(dir.join("issue-rest.json"), issue).unwrap();
        let beside = include_str!("fixtures/templates/ticket-beside.json");
        fs::write(dir.join("ticket-beside.json"), beside).unwrap();
        exe(&dir.join("bin/docker"), "#!/bin/sh\nexit 1\n");
        exe(&dir.join("bin/systemctl"), "#!/bin/sh\nexit 0\n");
        Host { dir }
    }

    /// The cycle's end as the runner left it.
    fn result(&self, status: &str, step: &str, branch: &str, cap: &str) {
        let r = json!({"schemaVersion": 5, "issues": [{"issue": 7, "status": status,
            "failedStep": step, "branch": branch, "cap": cap}]});
        fs::write(
            Home::new(self.dir.path()).cycle_note(7, "result.json"),
            r.to_string(),
        )
        .unwrap();
        // As the progress summary writes it: its review held nothing.
        fs::write(
            Home::new(self.dir.path()).cycle_note(7, "progress.json"),
            r#"{"roles":[],"reason":"","reviewHeld":false}"#,
        )
        .unwrap();
    }

    /// The store answers that the approval of the start bound the lean driver.
    fn approve_lean(&self) {
        let store = self.dir.join("libexec/store");
        let body = fs::read_to_string(&store).unwrap().replace(
            r#"  approval-current) echo '{"api":1,"verb":"approval-current","ok":true,"current":null}' ;;"#,
            r#"  approval-current) echo '{"api":1,"verb":"approval-current","ok":true,"current":{"at":"900","how":"approved","input":{"driver":"lean"}}}' ;;"#,
        );
        exe(&store, &body);
    }

    fn report_cmd(&self, rc: i64, signalled: bool, status: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"));
        c.args(["report", "7", "--attempt", "1", "--rc", &rc.to_string()])
            .args(["--started", "1000", "--by", "alice", "--how", "approved"])
            .args(["--signalled", if signalled { "1" } else { "0" }])
            .args(["--approval-at", "900", "--requeued", "0", "--now", "1060"])
            .args(["--console", "true"])
            .args(status)
            .env(
                "PATH",
                format!(
                    "{}/bin:{}",
                    self.dir.display(),
                    std::env::var("PATH").unwrap()
                ),
            )
            .env("TEHAS_HOME", self.dir.path())
            .env("HOME", self.dir.path())
            .env("TEHAS_REPO", "a/b")
            .env("TEHAS_WORK_DIR", self.dir.join("work/widget"))
            .env("TEHAS_CYCLE_RETRY_WAIT", "0")
            .env("TEHAS_CYCLE_STOP_GH_WAIT", "1")
            .env("TEHAS_ANALYTICS", "off")
            .env("TEHAS_TEST_GH_STUB", "1");
        c
    }

    /// `tehas-cycle after` as the cycle runs it, the words on its stdin.
    fn after(&self, words: &[&str]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"));
        c.env(
            "PATH",
            format!(
                "{}/bin:{}",
                self.dir.display(),
                std::env::var("PATH").unwrap()
            ),
        )
        .env("TEHAS_HOME", self.dir.path())
        .env("HOME", self.dir.path())
        .env("TEHAS_ANALYTICS", "on")
        .env("TEHAS_ANALYTICS_WAIT", "60");
        common::after(c, words)
    }

    fn calls(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }
}

fn out(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

#[test]
fn a_cycle_whose_facts_name_no_repo_still_keeps_the_lean_record_and_ends_70() {
    let h = Host::new("lean-no-repo");
    h.result("handoff", "verify", "feature/issue-7-x", "build-blocked");
    let work = h.dir.join("work");
    fs::write(work.join(".tehas-workspaces"), "").unwrap();
    fs::create_dir_all(work.join("widget-7/.pi/lean-state")).unwrap();
    fs::write(
        work.join("widget-7/.pi/lean-state/7.json"),
        r#"{"schema":1,"issue":7,"steps":[{"state":"ready","startedAt":1}]}"#,
    )
    .unwrap();
    h.approve_lean();
    exe(&h.dir.join("libexec/analytics"), "#!/bin/sh\nexit 0\n");
    let o = h
        .report_cmd(10, false, &["--status-cmd", "true"])
        .env("TEHAS_ANALYTICS", "on")
        .env("TEHAS_REPO", "")
        .output()
        .unwrap();
    // The facts are refused, but only after the driver's record went with the
    // run: the copy comes before anything can refuse them.
    assert_eq!(o.status.code(), Some(70), "{}", out(&o));
    assert!(out(&o).contains("the facts name no repo"), "{}", out(&o));
    assert!(Home::new(h.dir.path())
        .cycle_note(7, "lean-state.json")
        .exists());
}

#[test]
fn a_report_not_named_its_programs_is_refused() {
    let h = Host::new("no-programs");
    let o = Command::new(env!("CARGO_BIN_EXE_tehas-cycle"))
        .args(["report", "7", "--attempt", "1", "--console", "true"])
        .env("TEHAS_HOME", h.dir.path())
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(64), "{}", out(&o));
    assert_eq!(h.calls().len(), 0);
}

#[test]
fn a_store_that_cannot_run_is_absent_and_is_not_asked_again() {
    let h = Host::new("no-store");
    let store = h.dir.join("libexec/store");
    fs::remove_file(&store).unwrap();
    let missing =
        tehas_cycle::host::store_try(&h.dir, 3, &tehas_core::verb::Verb::Publish { health: None })
            .unwrap_err();
    assert_eq!(missing.word, "absent", "{}", missing.line);
    assert!(missing.line.contains("is not an executable file"));
    fs::write(&store, "not a program").unwrap();
    fs::set_permissions(&store, fs::Permissions::from_mode(0o644)).unwrap();
    let plain =
        tehas_cycle::host::store_try(&h.dir, 3, &tehas_core::verb::Verb::Publish { health: None })
            .unwrap_err();
    assert_eq!(plain.word, "absent", "{}", plain.line);
}

#[test]
fn a_history_line_of_200000_characters_goes_through_after_whole() {
    let h = Host::new("after-long");
    exe(
        &h.dir.join("libexec/analytics"),
        r#"#!/usr/bin/env bash
d=$(dirname "$0")
[ "$1" = run ] || exit 0
while [ $# -gt 1 ]; do
  [ "$1" = --facts ] && cp "$2" "$d/../facts.json"
  shift
done
"#,
    );
    let step = "x".repeat(200_000);
    let out = h.after(&[
        "--attempt",
        "1",
        "--started",
        "1000",
        "--rc",
        "2",
        "--status",
        "failed",
        "--step",
        &step,
        "--console",
        "true",
        "--status-cmd",
        "true",
    ]);
    assert!(out.status.success(), "{out:?}");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(!said.contains("WARN"), "{said}");
    let facts: Value =
        serde_json::from_str(&fs::read_to_string(h.dir.join("facts.json")).unwrap()).unwrap();
    assert_eq!(facts["line"]["step"].as_str(), Some(step.as_str()));
    assert!(Home::new(h.dir.path()).state(State::DispatchAgain).exists());
}
