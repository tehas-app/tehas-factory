//! What the tests of `tehas-cycle cycle` share: one cycle for issue #7 of
//! acme/widget against the ports' fake served on the run's sockets (no gh
//! answers any more: where the stub stood there is a deny recorder that
//! fails the case reaching for one), the real store, and a stub tehas work
//! that does what the case's fixture files say. The fixtures are files in
//! `fx/`, named as the stubs read them; the stubs record each call in
//! `calls/<name>`.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Once};
use tehas_core::home::{Home, State};
use tehas_core::testdir::TestDir;
use tehas_core::testing::{link_exe, write_exe, DOCKER_BIN};

/// The resolver of the programs a test starts (tehas_core::testing).
pub use tehas_core::testing::RESOLVER;

/// How many lines of `text` hold `part`.
#[allow(dead_code)] // each test file uses a part of this module
pub fn count_having(text: &str, part: &str) -> usize {
    text.lines().filter(|l| l.contains(part)).count()
}

const ISSUE: &str = include_str!("../fixtures/templates/issue-rest.json");

/// Issue `n` as GitHub's REST read answers it, with the fields of the JSON
/// object `fields` set over it.
#[allow(dead_code)] // each test file uses a part of this module
pub fn issue_answer(n: u64, fields: &str) -> String {
    let mut v: Value = serde_json::from_str(&ISSUE.replace("@N@", &n.to_string())).unwrap();
    let fields: Value = serde_json::from_str(fields).unwrap();
    for (k, x) in fields.as_object().unwrap() {
        v[k] = x.clone();
    }
    v.to_string()
}

/// The stub tehas work. A result and a progress the case wrote are put where
/// tehas work leaves them, and so is the note of a container that never
/// started. Without a progress of its own a case gets an empty one. work.sh is
/// what the runner does; rc is the exit of tehas work. `$T_CYCLES` is the
/// cycles directory Home gives, so no snippet writes the home's layout.
const WORK: &str = r#"#!/usr/bin/env bash
printf '%s\n' "$*" >>"$T/calls/fake-work"
for f in result progress; do
  [ ! -e "$T/fx/$f.json" ] || cp "$T/fx/$f.json" "$T_CYCLES/7.$f.json"
done
[ -e "$T/fx/progress.json" ] || [ -e "$T/fx/no-progress" ] ||
  echo "{\"roles\":[],\"reason\":\"\",\"reviewHeld\":false}" >"$T_CYCLES/7.progress.json"
[ -e "$T/fx/nostart" ] && cat "$T/fx/nostart" >"$T_CYCLES/7.nostart"
[ ! -e "$T/fx/work.sh" ] || . "$T/fx/work.sh"
exit "$(cat "$T/fx/rc" 2>/dev/null || echo 0)"
"#;

/// What tehas work leaves for a runner that died: an empty result, a progress,
/// the runner's status and exit, and a run log of the steps it reached.
const DIED: &str = r#"mkdir -p "$T_CYCLES" "$TEHAS_HOME/logs"
: >"$T_CYCLES/7.result.json"
echo '{"roles":[],"reason":"","reviewHeld":false}' >"$T_CYCLES/7.progress.json"
[ -s "$T/fx/status" ] && cat "$T/fx/status" >"$T_CYCLES/7.status"
cat "$T/fx/runner_exit" >"$T_CYCLES/7.runner_exit"
log=$TEHAS_HOME/logs/work-7-$(date -u +%y%m%d-%H%M%S).jsonl
: >"$log"
while IFS= read -r step; do
  printf '{"v":1,"kind":"step-started","issue":7,"event":{"step":"%s"}}\n' "$step" >>"$log"
done <"$T/fx/steps"
cp "$log" "$TEHAS_HOME/logs/dispatch-work-7.log"
"#;

/// The settings the console gives tehas-cycle for the minimal instance of the
/// shell tests, with the paths under the home left out.
const SETTINGS: &[(&str, &str)] = &[
    ("PI_ENSEMBLE_HOST_ALIASES", ""),
    ("PI_ENSEMBLE_IMAGE", "tehas/pi-rukas:uid1000"),
    ("PI_ENSEMBLE_INTEGRATION_VERIFY_TIMEOUT_MS", "1800000"),
    ("PI_ENSEMBLE_MAX_WORKSTREAMS", "1"),
    ("PI_ENSEMBLE_NO_DOCKER_SOCKET", "1"),
    ("PI_ENSEMBLE_NO_SSH", "1"),
    ("PI_ENSEMBLE_SUBAGENT_MODEL", "test-model"),
    ("PI_ENSEMBLE_SUBAGENT_PROVIDER", "test-provider"),
    ("PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS", "1800000"),
    ("PI_ENSEMBLE_VERIFY_TIMEOUT_MS", "1800000"),
    ("TEHAS_ALLOWED_LABELERS", "alice"),
    ("TEHAS_ANALYTICS", "on"),
    ("TEHAS_BOT_LOGIN", "tehas-bot[bot]"),
    ("TEHAS_CHILD_TIMEOUT", "7200"),
    (
        "TEHAS_CLEAN_DIRS",
        "target node_modules __pycache__ .venv .pytest_cache .mypy_cache .next .turbo .gradle",
    ),
    ("TEHAS_CLONE_DEPTH", "100"),
    ("TEHAS_CONSOLE_CMD", "fake-console"),
    ("TEHAS_CONTROL_ISSUE", "1"),
    ("TEHAS_CYCLE_RETRY_WAIT", "0"),
    ("TEHAS_DRIVER", "lean"),
    ("TEHAS_ADAPTER_APP_ID", "1"),
    ("TEHAS_LEAN", "1"),
    ("TEHAS_MAX_CYCLES", "127"),
    ("TEHAS_MILLWRIGHT_LOGIN", "tehas-bot[bot]"),
    ("TEHAS_READ_ONLY", "0"),
    ("TEHAS_REPO", "acme/widget"),
    ("TEHAS_RUKAS_WORKAROUNDS", ""),
    ("TEHAS_STATUS_CMD", "fake-status"),
    ("TEHAS_WORK_CMD", "fake-work"),
    ("TEHAS_WORK_IMAGES", "0"),
    ("TEHAS_WORK_STALL", "3600"),
    ("TEHAS_WORK_TIMEOUT", "21600"),
];

/// The logins whose user ids install.sh records, as the shell tests list them.
const LOGINS: &[&str] = &[
    "tehas-bot[bot]",
    "alice",
    "bob",
    "bob-2",
    "carol",
    "boss",
    "tehas-millwright",
    "tehas-mill",
    "millbot",
    "mill-bot",
    "acme-millwright",
    "acme-app-millwright",
];

/// Files of records that live on the store now, by their ends in `state/cycles`:
/// no cycle leaves one.
const OLD_STATE: &[&str] = &[
    ".taken",
    ".by",
    ".requeued",
    ".rukas",
    ".image",
    ".settings",
    ".branch",
    ".approved.json",
    ".approved.json.new",
    ".history.jsonl",
    ".park",
    ".park.new",
    ".quiet",
];

#[allow(dead_code)] // each test file uses a part of this module
/// The sha256 of the body `Words.`, which an approval is recorded against.
pub fn wsum() -> String {
    format!("{:x}", Sha256::digest(b"Words."))
}

/// The store of this build: above the harness when the workspace built it,
/// built once here otherwise.
fn store_binary() -> PathBuf {
    fn above() -> Option<PathBuf> {
        let exe = std::env::current_exe().unwrap();
        exe.ancestors()
            .skip(1)
            .map(|dir| dir.join("store"))
            .find(|p| p.is_file())
    }
    if let Some(found) = above() {
        return found;
    }
    static BUILT: Once = Once::new();
    BUILT.call_once(|| {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.toml");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../target"));
        let out = Command::new("cargo")
            .args([
                "build",
                "--locked",
                "--offline",
                "--quiet",
                "--manifest-path",
            ])
            .arg(&manifest)
            .arg("--target-dir")
            .arg(&target)
            .args(["-p", "store"])
            .args((!cfg!(debug_assertions)).then_some("--release"))
            .output()
            .expect("cargo");
        assert!(
            out.status.success(),
            "the store did not build: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    });
    above().expect("the store of this build is above the test binary")
}

/// The end of one run: its exit status and what it printed, both streams.
pub struct Run {
    pub rc: i32,
    pub out: String,
}

/// One host with issue #7, as reset() in the shell tests made it.
pub struct World {
    t: TestDir,
    pub home: PathBuf,
    pub fx: PathBuf,
    env: Vec<(String, String)>,
    /// What the last in-process report logged.
    logged: std::cell::RefCell<String>,
    /// The comments the in-process report posts keep the fake's own ids,
    /// which are no numbers.
    unnumbered: std::cell::Cell<bool>,
    /// Our markers beside #7's text on the in-process site.
    ticket_markers: std::cell::RefCell<Vec<tehas_ports::Marker>>,
    /// The served hosts alive for this test: each holds its socket directory,
    /// so the run that took it reads and writes the ports' fake.
    served: std::cell::RefCell<Vec<tehas_adapter_api::serve::Served>>,
    /// Whether a law stands its runs off the served fake: the host where no
    /// site stands, for the laws of the refusal.
    site_off: std::cell::Cell<bool>,
    /// Calls the served site answers with a fault, as the laws of the
    /// served read fault the fake (console/attach, the `Faulty` wrapper).
    faults: std::cell::RefCell<Vec<(tehas_ports::fake::Op, tehas_ports::fake::Fault)>>,
}

#[allow(dead_code)] // each test file uses a part of this module
impl World {
    /// The marks of a park, in what `said` says was written: needs-person goes on
    /// before the others, and the running mark goes off last.
    #[track_caller]
    pub fn parked(said: &str) {
        let on = |l: &&str| l.starts_with("mark ") || l.starts_with("unmark ");
        let marks: Vec<&str> = said.lines().filter(on).collect();
        assert_eq!(marks.first(), Some(&"mark State(NeedsPerson)"), "{said}");
        assert_eq!(marks.last(), Some(&"unmark State(Running)"), "{said}");
    }

    pub fn new(name: &str) -> World {
        let t = TestDir::new(&format!("cycle-{name}"));
        let home = t.join("home/tehas");
        let fx = t.join("fx");
        for d in ["fx", "calls", "bin", "deny", "tmp", "instance"] {
            fs::create_dir_all(t.join(d)).unwrap();
        }
        for d in ["libexec", "logs", "state"] {
            fs::create_dir_all(home.join(d)).unwrap();
        }
        link_exe(store_binary(), t.join("store-bin")).unwrap();
        link_exe(store_binary(), home.join("libexec/store")).unwrap();
        let w = World {
            t,
            home,
            fx,
            env: vec![],
            logged: std::cell::RefCell::new(String::new()),
            unnumbered: std::cell::Cell::new(false),
            ticket_markers: std::cell::RefCell::new(vec![]),
            served: std::cell::RefCell::new(vec![]),
            site_off: std::cell::Cell::new(false),
            faults: std::cell::RefCell::new(vec![]),
        };
        w.stub("fake-work", WORK);
        w.stub(
            DOCKER_BIN,
            // Its containers are in $T/containers, and docker-silent keeps it from
            // saying them.
            "if [ \"$1\" = ps ]; then [ ! -e \"$T/docker-silent\" ] || exit 1; cat \"$T/containers\" 2>/dev/null; exit 0; fi\n[ -e \"$T/fx/image.label\" ] || exit 1; cat \"$T/fx/image.label\"",
        );
        for s in ["fake-status", "fake-console", "systemctl"] {
            w.stub(s, "");
        }
        // Where the answering gh stub used to stand: a recorder that fails
        // the case that reaches for one of these, so the law that the cycle
        // runs no gh is proved and not merely kept (tehas-app/tehas-factory#5222).
        for name in tehas_core::testing::DENIED {
            write_exe(
                w.t.join("deny").join(name),
                format!(
                    "#!{}\necho \"{name} $*\" >>\"$T/denied\"\necho \"no stub stands in for {name}\" >&2\nexit 97\n",
                    "/bin/bash"
                ),
            )
            .unwrap();
        }
        w.store_ok(&[
            "init",
            "--version",
            "v0.0.0",
            "--commit",
            "0123456789abcdef0123456789abcdef01234567",
            "--instance",
            "instance",
            "--repo",
            "acme/widget",
        ]);
        let ids: String = LOGINS.iter().map(|l| format!("{l} {}\n", uid(l))).collect();
        fs::write(Home::new(&w.home).state(State::AccountIds), ids).unwrap();
        let until = tehas_core::time::now() + 86400;
        for (dir, token) in [
            ("github", "app"),
            ("adapter-cycle", "cycle"),
            ("adapter-session", "session"),
        ] {
            let d = Home::new(&w.home).state_dir().join(dir);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("user"), "tehas-bot[bot]\n").unwrap();
            fs::write(d.join("token"), format!("ghs_{token}\n")).unwrap();
            fs::write(d.join("token.expires"), format!("{until}\n")).unwrap();
        }
        fs::write(
            Home::new(&w.home).state(State::BotLogin),
            "tehas-bot[bot]\n",
        )
        .unwrap();
        // As an install leaves it where the setting is not there.
        fs::write(Home::new(&w.home).state(State::CommentsEnded), "none\n").unwrap();
        w.instance(&[
            "TEHAS_ADAPTER_APP_ID=1",
            "TEHAS_REPO=acme/widget",
            "TEHAS_CONTROL_ISSUE=1",
            "TEHAS_ALLOWED_LABELERS=alice",
            "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
            "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
        ]);
        w
    }

    /// The scratch root, `$T` of the stubs.
    pub fn t(&self) -> &Path {
        &self.t
    }

    /// The cycle's state directory.
    pub fn state(&self) -> PathBuf {
        Home::new(&self.home).cycles_dir()
    }

    /// The workspace tehas work makes for #7.
    pub fn workdir(&self) -> PathBuf {
        self.home.join("work/widget-7")
    }

    /// How a comment names the workspace: in ~ form.
    pub fn kept_here(&self) -> String {
        "~/tehas/work/widget-7".to_string()
    }

    /// A stub program on the PATH of a run, recording its arguments.
    pub fn stub(&self, name: &str, body: &str) {
        let text = if body.starts_with("#!") {
            body.to_string()
        } else {
            format!("#!/usr/bin/env bash\nprintf '%s\\n' \"$*\" >>\"$T/calls/{name}\"\n{body}\n")
        };
        write_exe(self.t.join("bin").join(name), text).unwrap();
    }

    /// A stub of the analytics program where the cycle looks for it.
    pub fn stub_analytics(&self, body: &str) {
        let text = format!(
            "#!/usr/bin/env bash\nprintf '%s\\n' \"$*\" >>\"$T/calls/analytics\"\n{body}\n"
        );
        write_exe(self.home.join("libexec/analytics"), text).unwrap();
    }

    /// instance.env, as given.
    pub fn instance(&self, lines: &[&str]) {
        let mut text = lines.join("\n");
        text.push('\n');
        fs::write(self.t.join("instance/instance.env"), text).unwrap();
    }

    /// A variable of every later run, as T_ENV+= is.
    pub fn env(&mut self, k: &str, v: &str) {
        self.env.push((k.into(), v.into()));
    }

    /// A fixture file, with these bytes.
    pub fn fx(&self, name: &str, text: &str) {
        fs::write(self.fx.join(name), text).unwrap();
    }

    /// A fixture file that is there, empty.
    pub fn touch(&self, name: &str) {
        self.fx(name, "");
    }

    /// What the runner does, as a bash snippet tehas work sources.
    pub fn work(&self, snippet: &str) {
        self.fx("work.sh", &format!("{snippet}\n"));
    }

    /// More of what the runner does, after what it does already.
    pub fn work_more(&self, snippet: &str) {
        let path = self.fx.join("work.sh");
        let mut text = fs::read_to_string(&path).unwrap_or_default();
        text.push_str(snippet);
        text.push('\n');
        fs::write(path, text).unwrap();
    }

    /// The runner's result for the cycle and the exit of tehas work that goes
    /// with it. A handoff's cap is a waiting merge unless one is named; "-"
    /// is none.
    pub fn ended(&self, status: &str, step: &str, branch: &str, cap: &str) {
        let cap = match (cap, status) {
            ("", "handoff") => "awaiting-human-merge",
            ("-", _) => "",
            (c, _) => c,
        };
        fs::create_dir_all(self.workdir()).unwrap();
        let mut entry = json!({"issue": 7, "status": status, "failedStep": step, "branch": branch});
        if !cap.is_empty() {
            entry["cap"] = json!(cap);
        }
        let r = json!({"schemaVersion": 5, "issues": [entry]});
        self.fx("result.json", &r.to_string());
        let rc = match status {
            "merged" => 0,
            "handoff" => 10,
            "aborted" => 20,
            "interrupted" => 21,
            _ => 30,
        };
        self.fx("rc", &format!("{rc}\n"));
    }

    /// The runner's result, changed.
    pub fn result(&self, change: impl FnOnce(&mut Value)) {
        let path = self.fx.join("result.json");
        let mut v: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        change(&mut v);
        fs::write(path, v.to_string()).unwrap();
    }

    /// The first entry of the runner's result, changed.
    pub fn entry(&self, change: impl FnOnce(&mut Value)) {
        self.result(|r| change(&mut r["issues"][0]));
    }

    /// The progress summary tehas work leaves.
    pub fn progress(&self, v: Value) {
        self.fx("progress.json", &v.to_string());
    }

    /// The bot's pull request on the branch, merged. Its number comes with
    /// the digest entry, as the port gives it; the merge time itself is
    /// tested on the ports' fake (R7).
    pub fn merged_pr(&self) {
        self.fx("pr.txt", "https://fake.test/acme/widget/c/9\n");
        self.fx("pr-state", "MERGED\n");
    }

    /// The bot's pull request on the branch, open.
    pub fn open_pr(&self, url: &str) {
        let url = if url.is_empty() {
            "https://fake.test/acme/widget/c/347"
        } else {
            url
        };
        self.fx("pr.txt", &format!("{url}\n"));
        self.fx("pr-state", "OPEN\n");
    }

    /// The note tehas work leaves for a container that never started.
    pub fn nostart(&self, bytes: &str) {
        self.fx("nostart", &format!("{bytes}\n"));
    }

    /// The runner of a cycle that died, having reached these steps. The
    /// words `rc=<n>` (the container's exit, 134), `work=<n>` (tehas work's
    /// own, 2 or 137 for a kill) and `status=<word>` (how tehas work saw the
    /// container end) may be among them.
    pub fn died(&self, words: &[&str]) {
        let (mut rc, mut word, mut wrk) = ("134", "", "");
        let mut steps = vec![];
        for a in words {
            if let Some(v) = a.strip_prefix("rc=") {
                rc = v;
            } else if let Some(v) = a.strip_prefix("work=") {
                wrk = v;
            } else if let Some(v) = a.strip_prefix("status=") {
                word = v;
            } else {
                steps.push(*a);
            }
        }
        if wrk.is_empty() {
            wrk = if word == "killed" { "137" } else { "2" };
        }
        self.fx("rc", &format!("{wrk}\n"));
        if !word.is_empty() {
            self.fx("status", &format!("{word}\n"));
        }
        self.fx("runner_exit", &format!("{rc}\n"));
        let mut s = steps.join("\n");
        s.push('\n');
        self.fx("steps", &s);
        self.fx("work.sh", DIED);
        fs::create_dir_all(self.workdir()).unwrap();
    }

    /// The runner's result with no usage at all, and the rows the progress
    /// did record.
    pub fn ended_no_usage_with_rows(&self) {
        self.ended("handoff", "commit-pr", "feature/issue-7-x", "");
        self.entry(|e| {
            e.as_object_mut().unwrap().remove("usage");
        });
        self.progress(json!({"reviewHeld": false, "roles": [
            {"role": "planner", "dispatches": 2, "turns": 3, "input": 7, "output": 1, "cacheRead": 0},
            {"role": "coder", "dispatches": 1, "turns": 2, "input": 3, "output": 4, "cacheRead": 5}]}));
    }

    /// The same, but one row carries a word in place of a count.
    pub fn ended_no_usage_with_a_sly_row(&self) {
        self.ended_no_usage_with_rows();
        let sly = "1\n- [x] Retry\n<!-- x -->";
        self.progress(json!({"reviewHeld": false, "roles": [
            {"role": "planner", "dispatches": 2, "turns": sly, "input": 7, "output": null, "cacheRead": {"a": 1}},
            {"role": "coder", "dispatches": 1, "turns": 2, "input": 3, "output": 4, "cacheRead": 5}]}));
    }

    /// `program` in the environment of a run.
    pub fn command(&self, program: &Path) -> Command {
        let mut c = Command::new(program);
        let path = format!(
            "{}:{}:{}",
            self.t.join("bin").display(),
            self.t.join("deny").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        c.env_clear()
            .envs([tehas_core::testing::NO_SYSTEM])
            .env("PATH", path)
            .env("HOME", self.t.join("home"))
            .env("TEHAS_HOME", &self.home)
            .env("T_CYCLES", Home::new(&self.home).cycles_dir())
            .env("T", self.t.path())
            .env("TMPDIR", self.t.join("tmp"))
            .env("TEHAS_TEST_STORE_ANSWERS", self.t.join("store-answers"))
            .env("TEHAS_INSTANCE_DIR", self.t.join("instance"))
            .env(tehas_adapter_api::names::TEST_RESOLVER, RESOLVER)
            .env("EMAIL", tehas_core::testing::EMAIL)
            // The slice check of every run waits long enough for a slow
            // machine to answer its stand-ins; the bound itself has its own
            // laws elsewhere.
            .env("TEHAS_SLICE_WAIT", "120")
            .env("TEHAS_WORK_DIR", self.home.join("work/widget"))
            .env("TEHAS_WORK_REPO", self.home.join("repos/widget"))
            .envs(SETTINGS.iter().copied())
            .envs(self.env.iter().map(|(k, v)| (k.as_str(), v.as_str())));
        // A case that names the socket directory of its own answers its
        // runs from the world it planted: the harness then serves nothing,
        // for its own stand below would answer over that world and the
        // last setting of the variable would win.
        if !self.site_off.get()
            && !self
                .env
                .iter()
                .any(|(k, _)| k == tehas_adapter_api::operator::SOCK_DIR)
        {
            // The run answers its ports from the fake of the tehas-ports
            // fakes, served on the sockets of a directory of its own: the
            // adapter program's mark in the home is the road that takes it
            // (console/ops/src/operator.rs), as the stand of the work
            // harness serves it. A stray gh meets the deny recorder: the
            // cycle runs no gh, which the denied line proves.
            let world = site_of(self);
            let faults = self.faults.borrow().clone();
            let site: Arc<dyn tehas_ports::Site> = if faults.is_empty() {
                Arc::new(tehas_ports::fake::FakeSite::new(&world))
            } else {
                let mut faulty =
                    tehas_ports::fake::Faulty::new(tehas_ports::fake::FakeSite::new(&world));
                for (op, fault) in faults {
                    faulty = faulty.on(op, fault);
                }
                Arc::new(faulty)
            };
            let served = tehas_adapter_api::serve::Served::temp(site).expect("the sockets bind");
            let (name, dir) = served.env();
            let dir = dir.to_path_buf();
            self.served.borrow_mut().push(served);
            c.env(name, dir);
            fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
            // The adapter joins the features a case named rather than
            // taking their place: a law that names `lean` keeps it.
            let have = self
                .env
                .iter()
                .rev()
                .find(|(k, _)| k == tehas_core::features::TEST_VAR)
                .map(|(_, v)| v.clone());
            let names = match have {
                Some(have) if have.split_whitespace().any(|n| n == "adapter") => have,
                Some(have) => format!("{have} adapter"),
                None => "adapter".to_string(),
            };
            c.env(tehas_core::features::TEST_VAR, names);
            // The stub branch is off for every run: it was the switch of the
            // stub gh, and no gh answers here any more.
            c.env(tehas_core::features::GH_STUB_VAR, "");
        }
        c
    }

    /// The served site answers calls of `op` with `fault`, as the laws of
    /// the served read fault the fake (console/attach/src/take_tests.rs):
    /// a law whose stub once refused a read faults the port that answers
    /// that read instead. The faulted code host stands here, not behind an
    /// answering stub: the stub gh that answered such laws left with
    /// tehas-app/tehas-factory#5222, and the roads of the programs
    /// themselves to gh fall under tehas-app/tehas-factory#5522.
    #[allow(dead_code)] // each test file uses a part of this module
    pub fn site_refuses(&self, op: tehas_ports::fake::Op, fault: tehas_ports::fake::Fault) {
        self.faults.borrow_mut().push((op, fault));
    }

    /// `tehas-cycle` with these words, as the console execs it.
    pub fn exec(&self, words: &[&str]) -> Run {
        let mut c = self.command(Path::new(env!("CARGO_BIN_EXE_tehas-cycle")));
        c.args(words);
        run(c)
    }

    /// `tehas-cycle after 7` with these words, as the supervisor runs it after
    /// its cycle.
    pub fn after(&self, words: &[&str]) -> Run {
        let out = after(
            self.command(Path::new(env!("CARGO_BIN_EXE_tehas-cycle"))),
            words,
        );
        let mut text = String::from_utf8_lossy(&out.stdout).to_string();
        text.push_str(&String::from_utf8_lossy(&out.stderr));
        Run {
            rc: out.status.code().unwrap_or(-1),
            out: text.trim_end_matches('\n').to_string(),
        }
    }

    /// `tehasbot cycle <words>`, as the console runs it.
    pub fn cycle(&self, words: &[&str]) -> Run {
        let mut all = vec!["cycle"];
        all.extend_from_slice(words);
        all.extend_from_slice(&[
            "--work",
            "fake-work",
            "--status-cmd",
            "fake-status",
            "--console",
            "fake-console",
        ]);
        self.exec(&all)
    }

    /// A setting as a run of this world is given it: its own, the settings
    /// every run has, then the ones `command` sets.
    pub fn setting(&self, k: &str) -> String {
        if let Some((_, v)) = self.env.iter().rev().find(|(n, _)| n == k) {
            return v.clone();
        }
        if let Some((_, v)) = SETTINGS.iter().find(|(n, _)| *n == k) {
            return v.to_string();
        }
        match k {
            "HOME" => self.t.join("home").display().to_string(),
            "TEHAS_HOME" => self.home.display().to_string(),
            "TEHAS_WORK_DIR" => self.home.join("work/widget").display().to_string(),
            _ => String::new(),
        }
    }

    /// The writes of #7's report, decided and made in process on the ports'
    /// fake `site`: the start on record, the stub tehas work this world sets
    /// up, the facts the report reads from this home, and its writes through
    /// the fake's handles. `run7` proves the binary reaches the adapter; this
    /// is what its report decides to write, in tehas's terms.
    /// What the last in-process report logged: the lines an operator reads in
    /// the cycle's journal.
    pub fn report_log(&self) -> String {
        self.logged.borrow().clone()
    }

    /// The comments the in-process report posts keep the fake's ids, which
    /// GitHub's never are: no number from 4002 on.
    pub fn unnumbered(&self) {
        self.unnumbered.set(true);
    }

    /// One of our markers beside #7's text on the in-process site, as the
    /// adapter reads it out of the issue's body.
    pub fn ticket_marker(&self, m: tehas_ports::Marker) {
        self.ticket_markers.borrow_mut().push(m);
    }

    /// #7's report run in process on a site of its own, `site_of` this
    /// world, as `said` says its writes, and its end on record as
    /// tehas-cycle records it. Run again, the store goes on from there.
    pub fn report_said(&self) -> String {
        let site = site_of(self);
        let t = self.report_through(&site, &tehas_ports::fake::FakeSite::new(&site));
        self.record_end(&t);
        said(&t.applied)
    }

    /// The end of the report `t` on record, under the issue's lock, as
    /// tehas-cycle records it after the writes. A store that will not take
    /// it is the case's own: nothing is asserted here.
    pub fn record_end(&self, t: &Tried) {
        let _ = Command::new("flock")
            .args(["-w", "5"])
            .arg(self.state().join("7.lock"))
            .arg(self.t.join("store-bin"))
            .args(&t.end)
            .env("TEHAS_HOME", &self.home)
            .env("TEHAS_TEST_STORE_ANSWERS", self.t.join("store-answers"))
            .output();
    }

    pub fn report_writes(&self, site: &tehas_ports::fake::World) -> Vec<tehas_ports::Write> {
        let fake = tehas_ports::fake::FakeSite::new(site);
        self.report_through(site, &fake).applied
    }

    /// The same, through `through`, a site over `site` such as a `Faulty`
    /// one: the writes `site` took, and each write the report sent.
    pub fn report_through(
        &self,
        site: &tehas_ports::fake::World,
        through: &impl tehas_ports::Site,
    ) -> Tried {
        use tehas_ports::{Actor, Caller, Scope};
        // The cycle's lock, held as tehas-cycle holds it while a cycle runs:
        // the store starts no cycle and takes no park without it.
        let cycles = Home::new(&self.home).cycles_dir();
        fs::create_dir_all(&cycles).unwrap();
        let _held =
            tehas_cycle::lock::take(&cycles.join("7.lock"), std::time::Duration::from_secs(5))
                .expect("the lock")
                .expect("the lock is free");
        // As tehas-cycle starts it: by hand unless the unit runs it.
        let mut start = vec!["cycle-start", "7"];
        if self.setting("TEHAS_CYCLE_FROM") != "unit" {
            start.push("--by-hand");
        }
        let started = Command::new(self.t.join("store-bin"))
            .args(&start)
            .env("TEHAS_HOME", &self.home)
            .output()
            .unwrap();
        assert!(started.status.success(), "cycle-start: {started:?}");
        let answer: Value = serde_json::from_slice(&started.stdout).unwrap_or(Value::Null);
        let text = |k: &str| {
            answer
                .get(k)
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string()
        };
        let attempt = answer.get("attempt").and_then(Value::as_u64).unwrap_or(0);
        // As tehas-cycle clears them before tehas work: an earlier cycle's notes.
        for note in tehas_core::cycle_notes::started() {
            let _ = fs::remove_file(cycles.join(format!("7.{note}")));
        }
        let mut work = self.command(&self.t.join("bin/fake-work"));
        work.arg("7");
        let rc = run(work).rc;
        let start = tehas_cycle::host::Start {
            issue: 7,
            attempt,
            rc: i64::from(rc),
            started: tehas_core::time::now(),
            signalled: false,
            by: text("started_by"),
            how: text("how"),
            approval_at: match answer.get("approval_at") {
                Some(Value::Number(x)) => x.to_string(),
                _ => String::new(),
            },
            requeued: answer.get("requeued") == Some(&Value::Bool(true)),
            attention: false,
            now: None,
            console: "fake-console".to_string(),
            status_cmd: "fake-status".to_string(),
            status_args: vec![],
            stop: None,
        };
        // The store the report reads and calls answers as a run's store
        // does, unless the case took it away.
        let store = self.home.join("libexec/store");
        if store.exists() {
            self.as_run(&store, &self.t.join("store-bin"));
        }
        let env = |k: &str| self.setting(k);
        let mut facts = tehas_cycle::host::facts_with(&self.home, &start, &env)
            .checked()
            .expect("the facts read");
        // The report reads its addresses back on a site of the fixture's
        // project, as the run's wiring gives it the served one.
        facts.site = fixture_site();
        let mut ask = self.fx_answers();
        let mut r = tehas_cycle::report::report(&facts, &mut ask);
        let fake = through;
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("report"));
        let sent = std::rc::Rc::new(std::cell::RefCell::new(vec![]));
        let ids = std::rc::Rc::new(std::cell::RefCell::new(Ids {
            numbered: !self.unnumbered.get(),
            next: 4002,
            given: vec![],
        }));
        let handles = tehas_cycle::apply::Handles {
            writes: Box::new(Counted {
                inner: Box::new(tehas_ports::Writer {
                    tickets: fake.ticket_writes(&by, c).unwrap(),
                    blueprints: fake.blueprint_writes(&by, c).unwrap(),
                    code_host: fake.code_host_writes(&by, c).unwrap(),
                }),
                sent: sent.clone(),
                ids: ids.clone(),
            }),
            tickets: fake.tickets(&by, c).unwrap(),
            blueprints: Box::new(Numbered {
                inner: fake.blueprints(&by, c).unwrap(),
                ids,
            }),
            code_host: fake.code_host(&by, c).unwrap(),
            board: fake.board(&by, c).unwrap(),
        };
        // A report that waits out every settle time: what follows a lost
        // write is asked here, the bound of the waits in src/apply.rs.
        let clock = Skips::default();
        let how = tehas_cycle::apply::How {
            repo: facts.repo.clone(),
            issue: 7,
            attempt,
            now: tehas_core::time::now(),
            tries: 3,
            retry_wait: std::time::Duration::ZERO,
            bound: std::time::Duration::from_secs(10),
            again: None,
            settling: tehas_cycle::apply::Settling {
                seconds: 60,
                most: std::time::Duration::from_secs(3600),
                stop: None,
                clock: &clock,
            },
            workdir: tehas_cycle::host::workdir_with(&start, &env),
            stays: false,
        };
        let (written, logged) = tehas_cycle::after::holding(|| {
            tehas_cycle::apply::write(&self.home, &how, &mut r, &facts, handles)
        });
        *self.logged.borrow_mut() = logged;
        let sent = sent.borrow().clone();
        // The end as tehas-cycle records it after the writes: the report's
        // words, the files it keeps named at their place.
        let mut end_call = r.end.clone().expect("the report's end");
        if let tehas_core::verb::Verb::CycleEndByReport(e) = &mut end_call {
            for k in &r.files {
                let path = cycles.join(format!("7.{k}.json")).display().to_string();
                match k.as_str() {
                    "result" => e.result = Some(path),
                    "progress" => e.progress = Some(path),
                    _ => {}
                }
            }
        }
        let end = end_call.args();
        Tried {
            applied: site.wrote().into_iter().map(|w| w.what).collect(),
            sent,
            written,
            end,
        }
    }

    /// `path`, a program that runs `program` with what a run of this world
    /// gives the stubs and the store: `$T` and the store's answers.
    fn as_run(&self, path: &Path, program: &Path) -> String {
        let text = format!(
            "#!/usr/bin/env bash\nexport T='{}' TEHAS_TEST_STORE_ANSWERS='{}'\nexec '{}' \"$@\"\n",
            self.t.display(),
            self.t.join("store-answers").display(),
            program.display()
        );
        write_exe(path, text).unwrap();
        path.display().to_string()
    }

    /// The report's questions of GitHub answered from the fixtures the case
    /// plants in its world: the bot's pull request of `pr.txt` (or the whole
    /// of `pr.json`), none at all while `pr-fails-times` outlasts the report's
    /// three asks, and the issue of `issue-7.json`.
    pub fn fx_answers(&self) -> tehas_cycle::report::Given {
        let fx = |n: &str| fs::read_to_string(self.fx.join(n)).ok();
        let or = |n: &str, d: &str| fx(n).map_or(d.to_string(), |t| t.trim().to_string());
        let refused = fx("pr-fails-times")
            .and_then(|t| t.trim().parse::<u32>().ok())
            .is_some_and(|n| n >= 3);
        let prs = if refused {
            Value::Null
        } else if let Some(all) = fx("pr.json") {
            serde_json::from_str(&all).unwrap_or(Value::Null)
        } else if let Some(url) = fx("pr.txt") {
            let url = url.trim();
            // The port gives each digest entry its own number, read from
            // the address as its own project's change: the harness says the
            // same, so the report never needs the site for one.
            let number = url
                .rsplit_once("/c/")
                .and_then(|(_, k)| k.trim_end_matches('/').parse::<u64>().ok());
            let mut entry = json!({"url": url, "state": or("pr-state", "OPEN"),
                "body": or("pr-body", "Fixes #7"), "isDraft": self.fx.join("pr-draft").exists(),
                "createdAt": tehas_core::time::iso(tehas_core::time::now())});
            if let Some(n) = number {
                entry["number"] = json!(n);
            }
            json!([entry])
        } else {
            json!([])
        };
        let issue = fx("issue-7.json")
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_else(|| json!({"number": 7, "state": "open"}));
        let attention = issue["labels"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|l| l.get("name").and_then(Value::as_str) == Some("needs-human-attention"));
        tehas_cycle::report::Given(json!({"prs": prs, "attention": attention, "issue": issue}))
    }

    /// A cycle of #7.
    pub fn run7(&self) -> Run {
        self.cycle(&["7"])
    }

    /// What a stub was called with, one call per line.
    pub fn calls(&self, name: &str) -> String {
        fs::read_to_string(self.t.join("calls").join(name)).unwrap_or_default()
    }

    /// The calls are forgotten.
    pub fn clear_calls(&self) {
        let d = self.t.join("calls");
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d).unwrap();
    }

    /// A verb of the real store against this home; its answer, or a panic.
    pub fn store_ok(&self, args: &[&str]) -> Value {
        let out = self.store(args);
        assert_eq!(out.rc, 0, "store {args:?}: {}", out.out);
        serde_json::from_str(&out.out).unwrap_or(Value::Null)
    }

    /// The store's home, and the store clock pin when the case set one, so
    /// the store calls of the case share the clock of `tehas-cycle`'s.
    fn store_env<'c>(&self, c: &'c mut Command) -> &'c mut Command {
        c.env("TEHAS_HOME", &self.home);
        if let Some((_, at)) = self
            .env
            .iter()
            .rev()
            .find(|(k, _)| k == "TEHAS_STORE_TEST_NOW")
        {
            c.env("TEHAS_STORE_TEST_NOW", at);
        }
        c
    }

    /// A verb of the real store against this home.
    pub fn store(&self, args: &[&str]) -> Run {
        let mut c = Command::new(self.t.join("store-bin"));
        self.store_env(&mut c).args(args);
        let out = c.output().unwrap();
        Run {
            rc: out.status.code().unwrap_or(-1),
            out: String::from_utf8_lossy(&out.stdout).trim_end().to_string(),
        }
    }

    /// Makes the newest approval on record of issue 7 a comment, as a store may
    /// hold one: no verb of the store writes such a row.
    pub fn by_comment(&self) {
        let changed = rusqlite::Connection::open(
            tehas_core::home::Home::new(&self.home).state(tehas_core::home::State::StoreDb),
        )
        .unwrap()
        .execute(
            "UPDATE approvals SET proof = 'comment', event_id = 'C_12345'
             WHERE rowid = (SELECT max(rowid) FROM approvals WHERE issue = 7)",
            [],
        )
        .unwrap();
        assert_eq!(changed, 1);
    }

    /// What the store has on record, through a read verb.
    pub fn row(&self, args: &[&str]) -> Value {
        self.store_ok(args)
    }

    /// The store verb run under the issue's lock, as a cycle holds it.
    pub fn store_locked(&self, args: &[&str]) {
        fs::create_dir_all(self.state()).unwrap();
        let mut c = Command::new("flock");
        c.args(["-w", "5"])
            .arg(self.state().join("7.lock"))
            .arg(self.t.join("store-bin"))
            .args(args);
        let out = self.store_env(&mut c).output().unwrap();
        assert!(out.status.success(), "store {args:?}: {out:?}");
    }

    /// An approval on record, as the dispatcher records one: a person's row
    /// carries the proof the claim gives it, and a retry row names the
    /// proven root it rests on, as the claim reads it off the parked cycle's
    /// start.
    pub fn approve(&self, by: &str, how: &str, at: u64, extra: &[&str]) {
        let root = at.saturating_sub(60).to_string();
        let at = at.to_string();
        let mut a = vec![
            "approval-record",
            "7",
            "--at",
            &at,
            "--by",
            by,
            "--how",
            how,
        ];
        if matches!(how, "approved" | "millwright") {
            a.extend(["--label", "tehas:ready"]);
        }
        let sum = wsum();
        if !extra.contains(&"--body-sha") {
            a.extend(["--body-sha", &sum]);
        }
        if how == "approved" && !extra.contains(&"--event-id") {
            a.extend(["--event-id", "LE_7", "--label-id", "LA_7"]);
        }
        if how == "outage-retry" && !extra.contains(&"--rests-issue-at") {
            self.approve(by, "approved", root.parse().unwrap_or(0), &[]);
            a.extend(["--rests-issue-at", &root]);
        }
        a.extend_from_slice(extra);
        self.store_ok(&a);
    }

    /// The attempt on record for #7, 0 for none.
    pub fn attempt(&self) -> u64 {
        self.row(&["cycle-show", "7"])["cycle"]["attempt"]
            .as_u64()
            .unwrap_or(0)
    }

    /// An earlier cycle of #7 that ended with these words, started by `by`
    /// with an approval of `how`, or by hand for "-".
    pub fn t_ended(&self, by: &str, how: &str, args: &[&str]) {
        let a = self.attempt();
        if by == "-" {
            self.store_locked(&["cycle-start", "7", "--by-hand"]);
        } else {
            self.approve(by, how, 1_700_000_000 + a, &[]);
            self.store_locked(&["cycle-start", "7"]);
        }
        let next = (a + 1).to_string();
        let mut e = vec!["cycle-end", "7", "--attempt", &next];
        if !args.contains(&"--status") {
            e.extend(["--status", "failed"]);
        }
        e.extend_from_slice(args);
        self.store_locked(&e);
    }

    /// A park of #7 on record, with its question when an id is given.
    pub fn t_park(&self, reason: &str, question: &str, args: &[&str]) {
        let a = self.attempt().to_string();
        let mut p = vec!["park", "7", "--attempt", &a, "--reason", reason];
        p.extend_from_slice(args);
        self.store_ok(&p);
        if question != "-" {
            self.store_ok(&["question-asked", "7", "--id", question, "--kind", "park"]);
        }
    }

    /// The store answers a call whose arguments begin with `args` with `rc`
    /// and `line`, for its first `times` calls (all for 0).
    pub fn store_answers(&self, args: &str, rc: i32, line: &str, times: u32) {
        let times = if times == 0 {
            String::new()
        } else {
            format!("|{times}")
        };
        fs::write(
            self.t.join("store-answers"),
            format!("{args}|{rc}|{line}{times}\n"),
        )
        .unwrap();
        let _ = fs::remove_file(self.t.join("store-answers.n"));
    }

    /// The store answers as itself again.
    pub fn store_answers_off(&self) {
        let _ = fs::remove_file(self.t.join("store-answers"));
    }

    /// How many calls the answer matched.
    pub fn store_answered(&self) -> u64 {
        fs::read_to_string(self.t.join("store-answers.n"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    }

    /// #7's current park on record.
    pub fn park(&self) -> Value {
        self.row(&["park-show", "7"])["park"].clone()
    }

    /// The first row of #7's history.
    pub fn history0(&self) -> Value {
        self.row(&["history-show", "7"])["rows"][0].clone()
    }

    /// The names of the files in a directory, sorted.
    pub fn files(&self, dir: &Path) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(dir)
            .map(|d| {
                d.map(|e| e.unwrap().file_name().to_string_lossy().to_string())
                    .collect()
            })
            .unwrap_or_default();
        v.sort();
        v
    }

    /// A cycle of #7 as the binary makes it, `world` served to it on sockets
    /// of its own, and the writes the site took, as [`said`] says them. A
    /// later cycle of the case is given a world of its own.
    pub fn run_on(&mut self, world: &tehas_ports::fake::World) -> (Run, String) {
        let site = Arc::new(tehas_ports::fake::FakeSite::new(world));
        let served = tehas_adapter_api::serve::Served::temp(site).expect("the sockets bind");
        let (name, dir) = served.env();
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        let before = self.env.len();
        self.env(name, &dir.to_string_lossy());
        self.env(tehas_core::features::GH_STUB_VAR, "");
        self.env(tehas_core::features::TEST_VAR, "adapter");
        let r = self.run7();
        self.env.truncate(before);
        let wrote: Vec<_> = world.wrote().into_iter().map(|x| x.what).collect();
        (r, said(&wrote))
    }

    /// The mark tehas work leaves on the directory of its workspaces.
    pub fn mark_workspaces(&self) {
        let work = self.home.join("work");
        fs::create_dir_all(&work).unwrap();
        fs::write(work.join(".tehas-workspaces"), "").unwrap();
    }

    /// The later runs of this world answered by `world` in place of the
    /// harness's own: the sockets, which stay bound while they are held, and
    /// the site behind them, whose asked log holds every call.
    pub fn serves(
        &mut self,
        world: &tehas_ports::fake::World,
    ) -> (
        tehas_adapter_api::serve::Served,
        Arc<tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>>,
    ) {
        let site = Arc::new(tehas_ports::fake::Faulty::new(
            tehas_ports::fake::FakeSite::new(world),
        ));
        let served =
            tehas_adapter_api::serve::Served::temp(site.clone()).expect("the sockets bind");
        let (name, dir) = served.env();
        self.env(name, &dir.to_string_lossy());
        self.env(tehas_core::features::GH_STUB_VAR, "");
        self.env(tehas_core::features::TEST_VAR, "adapter");
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        (served, site)
    }

    /// Every later run answered by `world` served on the sockets, its calls
    /// faulted as `wrap` arms them: the launched cycle's own asks and writes
    /// stand in the log of what comes back.
    pub fn stand_on(
        &mut self,
        world: &tehas_ports::fake::World,
        wrap: impl FnOnce(Faulted) -> Faulted,
    ) -> SiteStand {
        let site = Arc::new(wrap(Faulted::new(tehas_ports::fake::FakeSite::new(world))));
        let served =
            tehas_adapter_api::serve::Served::temp(site.clone()).expect("the sockets bind");
        let (name, dir) = served.env();
        self.env(name, &dir.to_string_lossy());
        self.env(tehas_core::features::GH_STUB_VAR, "");
        self.env(tehas_core::features::TEST_VAR, "adapter");
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        SiteStand {
            world: world.clone(),
            site,
            _served: served,
        }
    }
}

/// The fake with faults armed over it.
pub type Faulted = tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>;

/// The site a launched cycle runs on, served while this stands.
pub struct SiteStand {
    pub world: tehas_ports::fake::World,
    pub site: Arc<Faulted>,
    _served: tehas_adapter_api::serve::Served,
}

#[allow(dead_code)] // each test file uses a part of this module
impl SiteStand {
    /// The directory of the sockets the site answers on.
    pub fn dir(&self) -> &Path {
        self._served.dir()
    }

    /// The method of every call the site was asked, in order.
    pub fn ops(&self) -> Vec<tehas_ports::fake::Op> {
        self.site.asked().into_iter().map(|c| c.op).collect()
    }

    /// How many calls of `op` the site was asked.
    pub fn count(&self, op: tehas_ports::fake::Op) -> usize {
        self.ops().into_iter().filter(|o| *o == op).count()
    }

    /// The writes the site was sent, taken or not, as `said` says them.
    pub fn sent(&self) -> String {
        let writes: Vec<_> = self
            .site
            .asked()
            .into_iter()
            .filter_map(|c| c.write)
            .collect();
        said(&writes)
    }

    /// The writes the site took, as `said` says them.
    pub fn wrote(&self) -> String {
        let writes: Vec<_> = self.world.wrote().into_iter().map(|w| w.what).collect();
        said(&writes)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        // The comment beside the plant of the denied recorders says they
        // fail the case that reaches for one of these; here the record of
        // the run says it, as the Drop of the work harness says it there,
        // so a run of the command whose own failure was tolerated cannot
        // pass unseen.
        let denied = fs::read_to_string(self.t.join("denied")).unwrap_or_default();
        assert!(denied.is_empty(), "no stub stands in for:\n{denied}");
        let mut left = vec![];
        let home = Home::new(&self.home);
        for f in self.files(&home.cycles_dir()) {
            if OLD_STATE.iter().any(|suffix| f.ends_with(suffix)) {
                left.push(home.cycles_dir().join(f));
            }
        }
        for f in self.files(&home.state_dir()) {
            if f.starts_with("park-") || f.starts_with("plan-") {
                left.push(home.state_dir().join(f));
            }
        }
        assert!(left.is_empty(), "an old record file is there: {left:?}");
    }
}

#[allow(dead_code)] // each test file uses a part of this module
/// The GitHub user id of a login in a test: the sum of its characters.
pub fn uid(login: &str) -> u64 {
    login
        .trim_end_matches("[bot]")
        .chars()
        .map(|c| c as u64)
        .sum()
}

#[allow(dead_code)] // each test file uses a part of this module
/// A program run to its end, its two streams as one.
pub fn run(mut c: Command) -> Run {
    let (mut r, w) = std::io::pipe().unwrap();
    c.stdin(Stdio::null())
        .stdout(w.try_clone().unwrap())
        .stderr(w);
    let mut child = c.spawn().unwrap();
    drop(c);
    let mut out = String::new();
    std::io::Read::read_to_string(&mut r, &mut out).unwrap();
    let status = child.wait().unwrap();
    Run {
        rc: status.code().unwrap_or(-1),
        out: out.trim_end_matches('\n').to_string(),
    }
}

#[allow(dead_code)] // each test file uses a part of this module
/// `tehas-cycle after 7` as `c` runs it: the words go NUL-ended on its
/// standard input, never on argv.
pub fn after(mut c: Command, words: &[&str]) -> std::process::Output {
    c.args(["after", "7"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = c.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for word in words {
        std::io::Write::write_all(&mut stdin, word.as_bytes()).unwrap();
        std::io::Write::write_all(&mut stdin, b"\0").unwrap();
    }
    drop(stdin);
    child.wait_with_output().unwrap()
}

#[allow(dead_code)] // each test file uses a part of this module
/// `want` is in `got`.
#[track_caller]
pub fn has(got: &str, want: &str) {
    assert!(got.contains(want), "{want:?} is not in:\n{got}");
}

#[allow(dead_code)] // each test file uses a part of this module
/// `want` is not in `got`.
#[track_caller]
pub fn lacks(got: &str, want: &str) {
    assert!(!got.contains(want), "{want:?} should not be in:\n{got}");
}

#[allow(dead_code)] // each test file uses a part of this module
/// The lines of `text` that start with `prefix`.
pub fn count_lines(text: &str, prefix: &str) -> usize {
    text.lines().filter(|l| l.starts_with(prefix)).count()
}

/// The writes of a report: those the site took, and each one sent, a write
/// tried again once for each try.
#[allow(dead_code)] // each test file uses a part of this module
pub struct Tried {
    pub applied: Vec<tehas_ports::Write>,
    pub sent: Vec<tehas_ports::Write>,
    /// What the writes left for the end: the handoff posted or not, and why.
    pub written: tehas_cycle::apply::Written,
    /// The store's words that record the end, as tehas-cycle gives them
    /// after the writes; not recorded here.
    pub end: Vec<String>,
}

/// The numbers the in-process report's comments get, as GitHub's ids are
/// numbers: each id of the fake gets the next one from 4002 the first time
/// it is seen, in a receipt or in a read, and keeps it.
struct Ids {
    numbered: bool,
    next: u64,
    given: Vec<(tehas_ports::CommentId, tehas_ports::CommentId)>,
}

impl Ids {
    fn number(&mut self, id: &mut tehas_ports::CommentId) {
        if !self.numbered {
            return;
        }
        if let Some((_, n)) = self.given.iter().find(|(f, _)| f == id) {
            *id = n.clone();
            return;
        }
        let n = tehas_ports::CommentId::new(self.next.to_string());
        self.next += 1;
        self.given.push((id.clone(), n.clone()));
        *id = n;
    }
}

/// A writer that keeps each write it is given before it sends it on, and
/// numbers the comments it posts.
struct Counted {
    inner: Box<dyn tehas_ports::Writes>,
    sent: std::rc::Rc<std::cell::RefCell<Vec<tehas_ports::Write>>>,
    ids: std::rc::Rc<std::cell::RefCell<Ids>>,
}

impl tehas_ports::Writes for Counted {
    fn send(
        &mut self,
        w: &tehas_ports::Write,
        files: &dyn tehas_ports::Blobs,
    ) -> tehas_ports::Got<tehas_ports::Receipt> {
        self.sent.borrow_mut().push(w.clone());
        let mut got = self.inner.send(w, files);
        if let Ok(tehas_ports::Receipt::Comment(p)) = &mut got {
            self.ids.borrow_mut().number(&mut p.id);
        }
        got
    }
    fn read_only(&self) -> bool {
        self.inner.read_only()
    }
}

/// The fake's blueprint reads, the comments they give numbered as the
/// writer numbers them: a comment read back has the id it was posted with.
struct Numbered {
    inner: Box<dyn tehas_ports::Blueprints>,
    ids: std::rc::Rc<std::cell::RefCell<Ids>>,
}

impl Numbered {
    fn comment(&self, mut c: tehas_ports::Comment) -> tehas_ports::Comment {
        self.ids.borrow_mut().number(&mut c.id);
        c
    }
}

impl tehas_ports::Cites for Numbered {
    fn cite(&self, what: &tehas_ports::Cite) -> String {
        self.inner.cite(what)
    }
    fn link(&self, what: &tehas_ports::Cite) -> Option<tehas_ports::WebLink> {
        self.inner.link(what)
    }
}

impl tehas_ports::Reports for Numbered {
    fn take_reports(&mut self) -> tehas_ports::Got<Vec<tehas_ports::Report>> {
        self.inner.take_reports()
    }
}

impl tehas_ports::Blueprints for Numbered {
    fn blueprint(
        &mut self,
        no: tehas_ports::BlueprintNo,
        depth: tehas_ports::Depth,
    ) -> tehas_ports::Got<tehas_ports::Blueprint> {
        self.inner.blueprint(no, depth)
    }
    fn several(
        &mut self,
        nos: &[tehas_ports::BlueprintNo],
        depth: tehas_ports::Depth,
    ) -> Vec<(
        tehas_ports::BlueprintNo,
        tehas_ports::Got<tehas_ports::Blueprint>,
    )> {
        self.inner.several(nos, depth)
    }
    fn comments(
        &mut self,
        no: tehas_ports::BlueprintNo,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Comment>> {
        let all = self.inner.comments(no, bound)?.into_items();
        Ok(tehas_ports::Whole::new(
            all.into_iter().map(|c| self.comment(c)).collect(),
        ))
    }
    fn comments_by_id(
        &mut self,
        ids: &[tehas_ports::CommentId],
    ) -> Vec<(
        tehas_ports::CommentId,
        tehas_ports::Got<tehas_ports::Comment>,
    )> {
        self.inner.comments_by_id(ids)
    }
    fn body_edits(
        &mut self,
        no: tehas_ports::BlueprintNo,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Edit>> {
        self.inner.body_edits(no, bound)
    }
    fn search(
        &mut self,
        words: &str,
        within: tehas_ports::Within,
        open: Option<bool>,
        first: std::num::NonZeroU32,
    ) -> tehas_ports::Got<tehas_ports::Took<tehas_ports::BlueprintHit>> {
        self.inner.search(words, within, open, first)
    }
    fn attachments(
        &mut self,
        no: tehas_ports::BlueprintNo,
    ) -> tehas_ports::Got<tehas_ports::Whole<tehas_ports::Attachment>> {
        self.inner.attachments(no)
    }
    fn attachments_in(&self, text: &str) -> tehas_ports::Got<Vec<tehas_ports::Attachment>> {
        self.inner.attachments_in(text)
    }
    fn fetch(
        &mut self,
        a: &tehas_ports::AttachmentId,
        limit: u64,
        into: &mut dyn std::io::Write,
    ) -> tehas_ports::Did {
        self.inner.fetch(a, limit, into)
    }
    fn delta(
        &mut self,
        from: Option<&tehas_ports::Cursor>,
        bound: tehas_ports::Bound,
    ) -> tehas_ports::Got<tehas_ports::BlueprintDelta> {
        self.inner.delta(from, bound)
    }
}

/// The same case run twice: the binary on one world, for what it owns (its
/// exit, the store, its reads of GitHub), and its report decided and written
/// in process on the ports' fake on another, for what the report writes.
#[allow(dead_code)] // each test file uses a part of this module
pub fn twin(name: &str, setup: impl Fn(&mut World)) -> (World, Run, String) {
    let mut w = World::new(name);
    setup(&mut w);
    let r = w.run7();
    let mut twin = World::new(&format!("{name}-writes"));
    setup(&mut twin);
    let said = twin.report_said();
    (w, r, said)
}

/// A case's report alone, in process, through the site `wrap` makes of the
/// fake: its world, and the writes the site took and each write sent, as
/// `said` says them.
#[allow(dead_code)] // each test file uses a part of this module
pub fn through<S: tehas_ports::Site>(
    name: &str,
    setup: impl Fn(&mut World),
    wrap: impl FnOnce(tehas_ports::fake::FakeSite) -> S,
) -> (World, String, String) {
    let mut w = World::new(name);
    setup(&mut w);
    let world = site_of(&w);
    let t = w.report_through(&world, &wrap(tehas_ports::fake::FakeSite::new(&world)));
    w.record_end(&t);
    (w, said(&t.applied), said(&t.sent))
}

/// The site the in-process reports read their addresses back on: the fake
/// naming `acme/widget`, the project of the fixtures' addresses.
pub fn fixture_site() -> tehas_cycle::facts::ReportSite {
    tehas_cycle::facts::ReportSite(Some(std::sync::Arc::new(tehas_ports::fake::FakeSite::new(
        &tehas_ports::fake::World::new().named("acme/widget"),
    ))))
}

/// The host's clock for a site, read anew at each write: a journal row's
/// time is the host's, and a note is looked for since its send.
fn host_clock() -> tehas_ports::fake::Clock {
    tehas_ports::fake::Clock::following(|| tehas_ports::At::new(tehas_core::time::now()))
}

/// The site the report writes to in process: issue 7, running, and the bot's
/// pull requests #9 and #347 of the cases.
#[allow(dead_code)] // each test file uses a part of this module
pub fn site() -> tehas_ports::fake::World {
    use tehas_ports::{Mark, State};
    tehas_ports::fake::World::new()
        .on_clock(host_clock())
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(Mark::State(State::Running))
        })
        .change(9, "feature/issue-7-a", |c| c)
        .change(347, "feature/issue-7-b", |c| c)
}

/// `site`, with #7's text the body of the case's `issue-7.json` and the
/// markers `World::ticket_marker` put beside it: the issue as the adapter
/// reads it.
#[allow(dead_code)] // each test file uses a part of this module
pub fn site_of(w: &World) -> tehas_ports::fake::World {
    use tehas_ports::{Mark, State};
    let body = fs::read_to_string(w.fx.join("issue-7.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["body"].as_str().map(str::to_string));
    let markers = w.ticket_markers.borrow().clone();
    tehas_ports::fake::World::new()
        .on_clock(host_clock())
        .ticket(7, |t| {
            let mut t = t
                .title("Install.sh checks the instance env")
                .mark(Mark::State(State::Running));
            if let Some(b) = &body {
                t = t.text(b);
            }
            markers.into_iter().fold(t, |t, m| t.marker(m))
        })
        .change(9, "feature/issue-7-a", |c| c)
        .change(347, "feature/issue-7-b", |c| c)
}

/// A marker with its fields, as `said` says it.
#[allow(dead_code)] // each test file uses a part of this module
pub fn marker(m: &tehas_ports::Marker) -> String {
    use tehas_ports::Marker;
    match m {
        Marker::Park(p) => format!(
            "Park(blueprint={} step={} kind={} provider={} sig={})",
            p.blueprint.get(),
            p.step.as_str(),
            p.kind.as_str(),
            p.provider,
            p.sig.as_str()
        ),
        Marker::Question {
            kind,
            blueprint,
            turn,
        } => format!(
            "Question(kind={kind:?} blueprint={} turn={turn})",
            blueprint.get()
        ),
        Marker::LastAttempt(l) => format!(
            "LastAttempt(base={} note={})",
            l.base.as_str(),
            l.note.lines().next().unwrap_or("")
        ),
        other => format!("{other:?}"),
    }
}

/// The report's writes as lines a test reads: each mark taken off or put on,
/// each note or comment with its text, and the line `markers: ` with our
/// markers beside a note, in their order. An edit of the issue says the
/// markers it sets.
#[allow(dead_code)] // each test file uses a part of this module
pub fn said(writes: &[tehas_ports::Write]) -> String {
    use tehas_ports::{Body, Write};
    let text = |b: &Body| match b {
        Body::Text(t) => t.clone(),
        Body::Summed(_) => String::new(),
    };
    let all = |ms: &[tehas_ports::Marker]| ms.iter().map(marker).collect::<Vec<_>>().join(", ");
    writes
        .iter()
        .map(|w| match w {
            Write::Unmark { mark, .. } => format!("unmark {mark:?}"),
            Write::Mark { mark, .. } => format!("mark {mark:?}"),
            Write::TicketNote { body, markers, .. } if markers.is_empty() => {
                format!("note: {}", text(body))
            }
            Write::TicketNote { body, markers, .. } => {
                format!("note: {}\nmarkers: {}", text(body), all(markers))
            }
            Write::EditTicket {
                text: t, markers, ..
            } => {
                let mut said = String::new();
                if let Some(t) = t {
                    said.push_str(&format!("edit: text: {}\n", text(t)));
                }
                said.push_str(&format!("edit: set {}", all(&markers.set)));
                if !markers.drop.is_empty() {
                    said.push_str(&format!(" drop {:?}", markers.drop));
                }
                said
            }
            Write::CommentChange { no, body, .. } => {
                format!("change {} comment: {}", no.get(), text(body))
            }
            Write::UnmarkChange { no, mark } => format!("change {} unmark {mark:?}", no.get()),
            other => format!("{:?}", other.kind()),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The host's clock, on which a wait passes at once.
#[derive(Default)]
struct Skips(std::cell::Cell<u64>);

impl tehas_cycle::apply::Clock for Skips {
    fn now(&self) -> i64 {
        tehas_core::time::now() + self.0.get() as i64
    }
    fn sleep(&self, d: std::time::Duration) {
        self.0.set(self.0.get() + d.as_secs());
    }
}

/// The cycles that run: launched with the served fake answering their calls,
/// the recorder of a denial standing where the gh on the PATH would be.
#[allow(dead_code)] // each test file uses a part of this module
pub fn serve(w: &mut World, world: &tehas_ports::fake::World) -> tehas_adapter_api::serve::Served {
    let site = Arc::new(tehas_ports::fake::Faulty::new(
        tehas_ports::fake::FakeSite::new(world),
    ));
    let served = tehas_adapter_api::serve::Served::temp(site).expect("the sockets bind");
    let (name, dir) = served.env();
    w.env(name, &dir.to_string_lossy());
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
    fs::create_dir_all(w.home.join("libexec")).unwrap();
    fs::write(w.home.join("libexec/tehas-adapter"), "").unwrap();
    let recorder =
        "#!/bin/sh\necho \"$*\" >>\"$T/denied\"\necho 'no stub stands in for it' >&2\nexit 97\n";
    tehas_core::testing::write_exe(w.t().join("bin/gh"), recorder).unwrap();
    served
}
