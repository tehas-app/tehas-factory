//! What the tests of the factory's state share:
//! `tehasbot status`, `tehasbot health` and `tehas status` through the console,
//! against a stub gh, the real store and a scratch home.
//!
//! The world starts as reset() made it: issues #3 and #4 ready, #5 awaiting a
//! merge, #6 needing a person, the factory not paused, nothing shipped, and a
//! fresh store with today's backup. The fixtures are files directly under `$T`,
//! named as the stubs read them (the comments of GH say which); every stub
//! records its calls in `calls/<name>`.

/// GitHub's words, so the stub gh answers the users-id question with the
/// very word the tests read the calls against (tests/github_words).
#[path = "../github_words/mod.rs"]
pub mod github_words;

use serde_json::{json, Value};
use std::cell::{Cell, RefCell};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Once};
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, State, TokenDir};
use tehas_core::testdir::TestDir;
use tehas_core::testing::{copy_exe, write_exe, GIT_BIN};
use tehas_ports::fake::{FakeSite, Faulty, World as FakeWorld};
use tehas_ports::{
    AccountKind, Actor, At, BlueprintNo, Body, Caller, ChangeNo, Depth, Mark, Relation, Scope,
    Standing, TicketKey, Write,
};

/// The answers of the stub gh. One answer per search: the count is the only
/// call that asks for a total and no nodes, so that shape tells the two apart.
/// The search of the issues in work opens a run of the snapshot, so the next
/// read of the closed issues is the run's one, for the events and the shipped
/// issues: `closed-down` fails it, and it answers `closed.json` when the case
/// wrote one, else `shipped.json`, failed by `shipped-down`. Any later read is
/// the shipped issues' own, from `shipped.json` and failed by `shipped-down`.
/// A file `<x>-down` makes its read fail; GH_MARK_FAILS fails a mark put on an issue and
/// GH_AUTH makes `gh auth status` fail and the release reads exit 4, as a gh
/// with no credential does.
const GH: &str = r####"gh_graphql() {
  case "$1" in
    *"filterBy: {states: [CLOSED], since: "*)
      if [ -e "$T/events-next" ]; then rm "$T/events-next"
        [ ! -e "$T/closed-down" ] || exit 1
        [ ! -e "$T/closed.json" ] || { cat "$T/closed.json"; exit 0; }
      fi
      [ ! -e "$T/shipped-down" ] || exit 1; cat "$T/shipped.json" ;;
    *"first: 0) { issueCount }"*) [ ! -e "$T/count-down" ] || exit 1
      cat "$T/count.json" ;;
    # The bounded search of the watched issues in work, oldest filed first.
    *is:open*sort:created-asc*) : >"$T/events-next"; [ ! -e "$T/issues-down" ] || exit 1
      cat "$T/issues-page.json" ;;
    # The search of the closed issues the watched marks name, the closed
    # read's fallback when the whole window is cut.
    *is:closed*sort:created-asc*) [ ! -e "$T/closed-marks-down" ] || exit 1
      cat "$T/closed-marks.json" ;;
    *) cat "$T/shipped.json" ;;
  esac
}
[ ! -e "$T/gh-down" ] || exit 1
case "$*" in
  "api -X POST repos/acme/widget/issues/"*"/labels "*) [ -z "${GH_MARK_FAILS:-}" ] || exit 1 ;;
  "auth status") exit "${GH_AUTH:-0}" ;;
  "api graphql"*) gh_graphql "$*" ;;
esac"####;

/// The calls of the tickets port, in the words the forge puts in them
/// (console/ops/src/tidy.rs). The harness owns the words; a stub case and
/// an assertion of a recorded call say `GH_ISSUE_LIST` and the like, so a
/// verb renamed in the forge breaks the cases that pin it and a test file
/// does not re-spell them.
#[allow(dead_code)] // each test file uses a part of this module
pub const GH_ISSUE_LIST: &str = "issue list";
#[allow(dead_code)] // each test file uses a part of this module
pub const GH_ISSUE_EDIT: &str = "issue edit";
#[allow(dead_code)] // each test file uses a part of this module
pub const GH_API_GRAPHQL: &str = "api graphql";

/// The marker files that make the closer read fail or hang, named by what
/// they do. The harness owns the names: the stub and a case that plants one
/// read these, so a marker name is not re-spelt in a test file.
#[allow(dead_code)] // each test file uses a part of this module
pub const FX_CLOSER_FAILS: &str = "fx/closer-fails";
#[allow(dead_code)] // each test file uses a part of this module
pub const FX_CLOSER_HANGS: &str = "fx/closer-hangs";

/// The name of the systemctl program the tests stub and read the calls of.
/// Owned by `tehas_core::testing`; a case says `SYSTEMCTL_BIN`.
pub use tehas_core::testing::SYSTEMCTL_BIN;

/// The name of the docker program the tests stub and read the calls of.
/// Owned by `tehas_core::testing`; a case says `DOCKER_BIN`.
pub use tehas_core::testing::DOCKER_BIN;

/// The other stubs, by name: what each does after it records its call.
const STUBS: &[(&str, &str)] = &[
    // No sandbox image: the label of the one cycles run is not found.
    (DOCKER_BIN, "exit 1"),
    // The failed tehas units: $T/failed-units, and SYSTEMCTL_RC.
    (
        SYSTEMCTL_BIN,
        r#"cat "$T/failed-units" 2>/dev/null; exit "${SYSTEMCTL_RC:-0}""#,
    ),
];

/// The values of a minimal valid instance (T_MINIMAL).
pub const MINIMAL: &[&str] = &[
    "TEHAS_ADAPTER_APP_ID=1",
    "TEHAS_REPO=acme/widget",
    "TEHAS_ALLOWED_LABELERS=alice",
    "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
    "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
];

/// The commit a fresh store is made with (T_COMMIT).
pub const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// The logins whose user ids install.sh records, as the shell tests list them.
pub const LOGINS: &[&str] = &[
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

/// What reset() takes away, under `$T`.
const RESET: &[&str] = &[
    "gh-down",
    "shipped-down",
    "closed-down",
    "closed.json",
    "closed-marks-down",
    "closed-marks.json",
    "events-next",
    "count-down",
    "issues-down",
    "home/tehas/live",
    "home/tehas/state",
    "home/tehas/current",
    "home/tehas/versions",
    "home/tehas/versions.env",
];

/// The checkout of this source: lib/ and bin/ come from it.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .canonicalize()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

/// The store of this build.
fn store_binary() -> PathBuf {
    static BUILT: Once = Once::new();
    built("store", &BUILT)
}

/// The program of a package of the workspace, named as the package: above the
/// harness when the workspace built it, built once here otherwise.
pub fn built(package: &str, once: &Once) -> PathBuf {
    let above = || {
        let exe = std::env::current_exe().unwrap();
        exe.ancestors()
            .skip(1)
            .map(|dir| dir.join(package))
            .find(|p| p.is_file())
    };
    if let Some(found) = above() {
        return found;
    }
    once.call_once(|| {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("target"));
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
            .args(["-p", package])
            .args((!cfg!(debug_assertions)).then_some("--release"))
            .output()
            .expect("cargo");
        assert!(
            out.status.success(),
            "{package} did not build: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    });
    above().unwrap_or_else(|| panic!("{package} of this build is above the test binary"))
}

/// A program on the PATH of the tests, by its path.
fn which(name: &str) -> String {
    std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .map(|d| Path::new(d).join(name))
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| format!("/usr/bin/{name}"))
}

/// A hard link of a built program, or a copy where the two cannot link.
fn place(from: &Path, to: &Path) {
    let _ = fs::remove_file(to);
    if fs::hard_link(from, to).is_err() {
        copy_exe(from, to).unwrap();
    }
}

/// The end of one run: its exit status and what it printed, both streams.
#[derive(Debug)]
pub struct Run {
    pub rc: i32,
    pub out: String,
}

/// The issue site the attachment checker reads #7 through on an instance
/// the adapter host serves: the ports' fake behind served sockets, as the
/// laws of the served read drive it (console/attach, laws from #5262).
/// A law records the issue with `site_issue`; every later run then asks
/// the site where the checker reads the issue for its images. Until one
/// does, nothing is served and the checker's callers read as they do on a
/// host without the adapter host.
/// A law's fault arming: the wrapper from the plain fake to the faulty one.
type SiteFaults = dyn Fn(Faulty<FakeSite>) -> Faulty<FakeSite> + Send + Sync;

struct Site {
    /// What the site holds of #7. The served host of a run answers from a
    /// clone of it, so the world can go on holding the issue for the next
    /// law and the next run.
    world: FakeWorld,
    /// The served hosts alive for this test: each holds its socket directory
    /// open until the test ends. A served stand shares its copy.
    served: RefCell<Vec<Arc<Served>>>,
    /// Whether a law recorded an issue: the switch of the served branch.
    on: Cell<bool>,
    /// The world `sites_from_fixtures` built: when set it answers the
    /// served branch in place of `world`, so a law's fixture pages are the
    /// ports' answer.
    fixture: RefCell<Option<FakeWorld>>,
    /// A law's arming of faults: the wrapper applied to the fake on the
    /// way to the sockets of every later served run.
    faults: RefCell<Option<Box<SiteFaults>>>,
    /// The wrapped site of the last served run, for its record of calls.
    faulty: RefCell<Option<Arc<Faulty<FakeSite>>>>,
    /// What the laws taught to `net` and `net_gone`, in the order they
    /// were taught: a link with its bytes, or a link whose fetch ends with
    /// the host's word. The served fetch crosses the console socket now,
    /// not the curl stub, so the teaching seeds the fake's store as well
    /// (see `seed_store_files`).
    net: RefCell<Vec<(String, Option<Vec<u8>>)>>,
}

impl Site {
    fn new() -> Site {
        Site {
            // The world of a served case: named, on the clock, with the
            // accounts standing to write, so a comment or a mark the run
            // sends through the site reaches its ledger.
            world: served_world(),
            served: RefCell::new(vec![]),
            on: Cell::new(false),
            fixture: RefCell::new(None),
            faults: RefCell::new(None),
            faulty: RefCell::new(None),
            net: RefCell::new(vec![]),
        }
    }
}

/// One host, as reset() leaves it.
pub struct World {
    t: TestDir,
    /// `~/tehas` of the host.
    pub home: PathBuf,
    /// `live/` of the home, where status writes.
    pub live: PathBuf,
    bash: String,
    console: PathBuf,
    instance: RefCell<bool>,
    env: RefCell<Vec<(String, String)>>,
    always: RefCell<Vec<(String, String)>>,
    site: Site,
    /// The sockets of the served site, once `serve` has given one: the
    /// variable `Served::env` names and the directory it points at. Every
    /// later run of this host is answered by the served fake.
    serving: RefCell<Option<(String, PathBuf)>>,
    /// What the world owes on its way out: guards the rig helpers attach
    /// when they hold something of the world's in a place that outlives it,
    /// such as the served preview of the preview rig's own table (#5480).
    end_guards: RefCell<Vec<Box<dyn FnOnce() + Send>>>,
}

#[allow(dead_code)] // each test file uses a part of this module
impl World {
    pub fn new(name: &str) -> World {
        World::build(TestDir::new(&format!("status-{name}")))
    }

    /// One host whose whole tree stands under /tmp whatever TMPDIR names,
    /// for a run whose answer folds paths by device: the disk samples hold
    /// the home and /tmp as one file system, and a scratch tree on another
    /// disk answers two (console/ops/src/disk.rs, same_dev).
    #[allow(dead_code)] // each test file uses a part of this module
    pub fn new_tmp(name: &str) -> World {
        World::build(TestDir::new_under(
            Path::new("/tmp"),
            &format!("status-{name}"),
        ))
    }

    fn build(t: TestDir) -> World {
        let home = t.join("home/tehas");
        for d in ["bin", "calls", "deny", "tmp", "tree/bin", "tree/libexec"] {
            fs::create_dir_all(t.join(d)).unwrap();
        }
        fs::create_dir_all(home.join("libexec")).unwrap();
        // A host has a logs/: the event lines of `tehas limit`, `tehas
        // drain`, `tehas stop` and the poll go there, and their absence
        // would print the line to a command's output instead.
        fs::create_dir_all(home.join("logs")).unwrap();
        copy_exe(store_binary(), t.join("store-bin")).unwrap();
        let console = t.join("console-bin");
        place(Path::new(env!("CARGO_BIN_EXE_console")), &console);
        // The command as a host has it: bin/tehasbot above the console, with
        // lib/ beside them.
        std::os::unix::fs::symlink(root().join("lib"), t.join("tree/lib")).unwrap();
        place(&console, &t.join("tree/libexec/console"));
        std::os::unix::fs::symlink(root().join("bin/tehasbot"), t.join("tree/bin/tehasbot"))
            .unwrap();
        let w = World {
            live: Home::new(&home).live_dir(),
            home,
            bash: which("bash"),
            console,
            t,
            instance: RefCell::new(false),
            env: RefCell::new(vec![]),
            always: RefCell::new(vec![]),
            site: Site::new(),
            serving: RefCell::new(None),
            end_guards: RefCell::new(Vec::new()),
        };
        for name in tehas_core::testing::DENIED {
            let text = format!(
                "#!{}\necho \"{name} $*\" >>\"$T/denied\"\necho \"no stub stands in for {name}\" >&2\nexit 97\n",
                w.bash
            );
            write_exe(w.t.join("deny").join(name), w.pin(text)).unwrap();
        }
        w.gh_stub(GH);
        for (name, body) in STUBS {
            w.stub(name, body);
        }
        // The adapter's curl, so nothing asks the network in a test: each
        // call is kept in $T/calls/curl, CURL_RC alone answers as curl
        // itself failing when a test wants that, and any URL a surviving
        // read asks is answered 404.
        w.stub(
            "curl",
            &format!(
                "#!{bash}\nT='{t}'\nprintf '%s\\n' \"$*\" >>\"$T/calls/curl\"\n\
                 if [ -n \"${{CURL_RC:-}}\" ]; then exit \"$CURL_RC\"; fi\n\
                 printf 'HTTP/2 404 \\r\\n\\r\\n{{\"message\":\"Not Found\"}}'\n\
                 exit 0\n",
                bash = w.bash,
                t = w.t.display(),
            ),
        );
        w.fx("gh-n.lock", "");
        fs::set_permissions(w.t.join("gh-n.lock"), fs::Permissions::from_mode(0o600)).unwrap();
        w.env_always("TEHAS_CONSOLE", &w.console.to_string_lossy());
        w.reset();
        w
    }

    /// The world of the shell's reset(): the fixtures and the home of a case
    /// before it says anything, the minimal instance, and a fresh store with
    /// today's backup.
    pub fn reset(&self) {
        self.clear_calls();
        for rel in RESET {
            let p = self.t.join(rel);
            if p.is_dir() && !p.is_symlink() {
                let _ = fs::remove_dir_all(&p);
            } else {
                let _ = fs::remove_file(&p);
            }
        }
        self.shipped(&[]);
        self.shipped_count(0);
        self.env.borrow_mut().clear();
        self.minimal(&[]);
        self.store_home();
        self.store_ok(&["backup"]);
        let issues = [
            issue(3, "tehas:ready", "OPEN"),
            issue(4, "tehas:ready", "OPEN"),
            issue(5, "tehas:awaiting-merge", "OPEN"),
            issue(6, "needs-human-attention", "OPEN"),
        ];
        self.fx("issues-page.json", &search_page(&issues));
        self.fx("closed-marks.json", &search_page(&[]));
        // The console reads no label events: the old control issue is gone,
        // and tests/pause.rs cats the flag through its own stub.
        self.fx("events.json", "[]\n");
    }

    /// The real store in the home, a fresh database and the account ids
    /// (t_store_home).
    pub fn store_home(&self) {
        for f in ["store-answers", "store-answers.n", "calls/store"] {
            let _ = fs::remove_file(self.t.join(f));
        }
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        place(&self.t.join("store-bin"), &self.home.join("libexec/store"));
        self.store_db();
        let ids: String = LOGINS.iter().map(|l| format!("{l} {}\n", uid(l))).collect();
        fs::write(self.at().state(State::AccountIds), ids).unwrap();
    }

    /// The database is gone, with its journal files.
    pub fn no_db(&self) {
        for f in ["tehas.db", "tehas.db-wal", "tehas.db-shm"] {
            let _ = fs::remove_file(self.at().state_dir().join(f));
        }
    }

    /// A fresh database, made by the store's own init (t_store_db).
    pub fn store_db(&self) {
        self.no_db();
        fs::create_dir_all(self.at().state_dir()).unwrap();
        self.store_ok(&[
            "init",
            "--version",
            "v0.0.0",
            "--commit",
            COMMIT,
            "--instance",
            "instance",
            "--repo",
            "acme/widget",
        ]);
    }

    /// The scratch root, `$T` of the stubs.
    pub fn t(&self) -> &Path {
        &self.t
    }

    /// What the world owes on its way out: a helper that holds something
    /// the world made in a place that outlives the world attaches its let-go
    /// here, and the world runs it first when it goes, on the panicking
    /// path as on the passing one (#5480).
    pub fn on_end(&self, f: impl FnOnce() + Send + 'static) {
        self.end_guards.borrow_mut().push(Box::new(f));
    }

    /// The console of this build, which every run is given as TEHAS_CONSOLE.
    pub fn console(&self) -> &Path {
        &self.console
    }

    /// A file of `live/`.
    pub fn live_file(&self, name: &str) -> PathBuf {
        self.live.join(name)
    }

    /// A JSON file of `live/`, Null when there is none or it is no JSON.
    pub fn live_json(&self, name: &str) -> Value {
        fs::read_to_string(self.live_file(name))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(Value::Null)
    }

    /// `tehasbot status` as a shell snippet: bin/tehasbot of the tree.
    pub fn status_cmd(&self) -> String {
        self.t
            .join("tree/bin/tehasbot status")
            .display()
            .to_string()
    }

    /// `tehasbot health` as a shell snippet: bin/tehasbot of the checkout.
    pub fn health_cmd(&self) -> String {
        root().join("bin/tehasbot health").display().to_string()
    }

    /// `tehas status` as a shell snippet: bin/tehas of the checkout.
    pub fn summary_cmd(&self) -> String {
        root().join("bin/tehas status").display().to_string()
    }

    /// tehasbot status, which writes the queue snapshot and the health file.
    pub fn status(&self) -> Run {
        let mut c = self.command(&self.t.join("tree/bin/tehasbot").to_string_lossy());
        c.arg("status");
        run(c)
    }

    /// tehasbot health.
    pub fn health(&self) -> Run {
        let mut c = self.command(&root().join("bin/tehasbot").to_string_lossy());
        c.arg("health");
        run(c)
    }

    /// tehas status with these words.
    pub fn summary(&self, words: &[&str]) -> Run {
        self.tehas("status", words)
    }

    /// bin/tehas of the checkout: `verb` with these words.
    pub fn tehas(&self, verb: &str, words: &[&str]) -> Run {
        let mut c = self.command(&root().join("bin/tehas").to_string_lossy());
        c.arg(verb).args(words);
        run(c)
    }

    /// A bash snippet in the environment of a run (t_run).
    pub fn sh(&self, snippet: &str) -> Run {
        let mut c = self.command(&self.bash);
        c.args(["-c", snippet]);
        run(c)
    }

    fn command(&self, program: &str) -> Command {
        let mut c = Command::new(program);
        let path = format!(
            "{}:{}:{}",
            self.t.join("bin").display(),
            self.t.join("deny").display(),
            std::env::var("PATH").unwrap_or_default()
        );
        c.env_clear()
            .env("PATH", path)
            .env("HOME", self.t.join("home"))
            .env("TEHAS_HOME", &self.home)
            .env("T", self.t.path())
            .env("T_ROOT", root())
            .env("CARGO_TARGET_DIR", self.t.join("target"))
            .env("TEHAS_SETTINGS_CMD", &self.console)
            .env("TEHAS_TEST_STORE_ANSWERS", self.t.join("store-answers"))
            .env("TEHAS_TEST_GH_STUB", "1")
            .env("TMPDIR", self.t.join("tmp"));
        if *self.instance.borrow() {
            c.env("TEHAS_INSTANCE_DIR", self.t.join("instance"));
        }
        c.envs(self.env.borrow().iter().map(|(k, v)| (k, v)))
            .envs(self.always.borrow().iter().map(|(k, v)| (k, v)));
        if self.site.on.get() {
            // A site for this run: the attachment checker reads the issue
            // for its images as the tickets port of this fake answers it
            // (the served read of console/attach/src/take.rs). Where a law
            // called `sites_from_fixtures` its built world answers instead.
            let world = self
                .site
                .fixture
                .borrow()
                .clone()
                .unwrap_or_else(|| self.site.world.clone());
            // What the laws taught for the curl stub stands under the same
            // link in the fake's store: the served fetch answers over the
            // console socket now, so the teaching must reach the store.
            self.seed_store_files(&world);
            let inner = FakeSite::new(&world);
            // Every run's site stands behind the faulty wrapper: its
            // record of asked calls is what the socket-observing laws read
            // back, whether or not the law armed any faults.
            let faulty = match self.site.faults.borrow().as_ref() {
                Some(arm) => Arc::new(arm(Faulty::new(inner))),
                None => Arc::new(Faulty::new(inner)),
            };
            *self.site.faulty.borrow_mut() = Some(Arc::clone(&faulty));
            let served =
                Served::temp(faulty as Arc<dyn tehas_ports::Site>).expect("the sockets bind");
            let (name, dir) = served.env();
            let dir = dir.to_path_buf();
            self.site.served.borrow_mut().push(Arc::new(served));
            c.env(name, dir);
            // The site stands on its evidence and the socket directory
            // alone (`features::served`), no naming of the adapter feature:
            // naming it here would make the health file say lab build of
            // every case that never asked for a feature. A case that names
            // features keeps its naming, with the adapter joined to it.
            if self
                .env
                .borrow()
                .iter()
                .chain(self.always.borrow().iter())
                .any(|(k, _)| k == tehas_core::features::TEST_VAR)
            {
                c.env(tehas_core::features::TEST_VAR, self.joined_features());
            }
        }
        if let Some((name, dir)) = self.serving.borrow().as_ref() {
            // The served host: every run is answered by the fake behind
            // these sockets, and no run may reach for the gh of the PATH.
            c.env(name, dir.as_path());
            c.env(tehas_core::features::GH_STUB_VAR, "");
            // The adapter's health and served checks stand on their
            // evidence and the socket directory, not on a naming in the
            // features variable: naming the adapter here would make the
            // health file say lab build of every served case that never
            // asked for a feature. A case that names features keeps its
            // naming, with the adapter joined to it.
            if self
                .env
                .borrow()
                .iter()
                .chain(self.always.borrow().iter())
                .any(|(k, _)| k == tehas_core::features::TEST_VAR)
            {
                c.env(tehas_core::features::TEST_VAR, self.joined_features());
            }
        }
        c.stdin(Stdio::null());
        c
    }

    /// The adapter joined to the features a case named, rather than taking
    /// their place: a law that names `lean` keeps it.
    fn joined_features(&self) -> String {
        let have = self
            .env
            .borrow()
            .iter()
            .chain(self.always.borrow().iter())
            .rev()
            .find(|(k, _)| k == tehas_core::features::TEST_VAR)
            .map(|(_, v)| v.clone());
        match have {
            Some(have) if have.split_whitespace().any(|n| n == "adapter") => have,
            Some(have) => format!("{have} adapter"),
            None => "adapter".to_string(),
        }
    }

    /// The `$T` of a stub: assigned after the shebang rather than read at
    /// run time. A host may drop variables from a child's environment -- the
    /// code host adapter runs curl with one of its own, and attach runs its
    /// verb under `timeout` with `env_clear` (#3661) -- and every path a stub
    /// writes is under the test directory of whoever made it. Assigned as
    /// its own line rather than replaced in the text, so that a body's
    /// `$TEHAS_*` or `$TMPDIR` keep their meaning.
    fn pin(&self, script: String) -> String {
        let dir = self.t.path().display().to_string();
        match script.split_once('\n') {
            Some((head, rest)) => format!("{head}\nT='{dir}'\n{rest}"),
            None => format!("{script}\nT='{dir}'\n"),
        }
    }

    /// A stub program on the PATH of a run that records its arguments, then
    /// runs `body`. A body that starts with `#!` is the whole program. The
    /// body's exit status and standard error go to `$T/stub.log` too, in one
    /// write, which a failing case prints; a call with no line there did not
    /// finish. A body killed by signal `n` makes the stub exit 128+n. After
    /// the body only builtins and one `rm` run, as a starved runner is the
    /// case for it. The `rm` is what tells a stub that finished from one
    /// that was killed: only the killed one leaves its `stub-err.` file.
    pub fn stub(&self, name: &str, body: &str) {
        let text = if body.starts_with("#!") {
            body.to_string()
        } else {
            format!(
                "#!{}\nprintf '%s\\n' \"$*\" >>\"$T/calls/{name}\"\n\
                 err=\"$T/stub-err.{name}.$$\"\n(\n{body}\n) 2>\"$err\"\nrc=$?\n\
                 e=\nIFS= read -r -d '' e <\"$err\"\n\
                 printf '%s' \"$e\" >&2\n\
                 printf '%s rc=%s\\n%s' {name} \"$rc\" \"$e\" >>\"$T/stub.log\"\n\
                 rm -f \"$err\"\nexit \"$rc\"\n",
                self.bash
            )
        };
        let text = self.pin(text);
        write_exe(self.t.join("bin").join(name), text).unwrap();
    }

    /// The stub gh with these answers in place of GH, as `t_stub gh` writes
    /// one: each call is numbered, recorded with a body read from standard
    /// input written out, answered by gh_fail() when it names it, and every
    /// login in its answer is given the test's user id.
    pub fn gh_stub(&self, answers: &str) {
        // The users-id case matches github_words' question with a `*` for
        // the login. The case expands `$t_users`, so its `*` stays a match
        // and the word is written once, in tests/github_words.
        let users = github_words::user_id("*");
        let text = format!(
            "#!{}\n{GH_HEAD}\nt_answer() {{\n:\n{answers}\n}}\nt_users='{users}'\n{GH_TAIL}",
            self.bash
        );
        let text = self.pin(text);
        write_exe(self.t.join("bin/gh"), text).unwrap();
    }

    /// The `n`-th gh call prints `message` on stderr and ends with `rc`.
    /// Several calls may be named.
    pub fn gh_fail(&self, n: u32, rc: u8, message: &str) {
        assert!(n > 0 && rc > 0 && !message.contains(['\t', '\n']));
        let path = self.t.join("gh-fails");
        let mut text = fs::read_to_string(&path).unwrap_or_default();
        assert!(
            !text
                .lines()
                .any(|l| l.split('\t').next() == Some(&n.to_string())),
            "call {n} is already named"
        );
        text.push_str(&format!("{n}\t{rc}\t{message}\n"));
        fs::write(path, text).unwrap();
    }

    /// A stub of the analytics program where the commands look for it
    /// (t_stub_analytics); its calls are `calls("analytics")`.
    pub fn stub_analytics(&self, body: &str) {
        let text = format!(
            "#!{}\nprintf '%s\\n' \"$*\" >>\"$T/calls/analytics\"\n{body}\n",
            self.bash
        );
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        write_exe(self.home.join("libexec/analytics"), text).unwrap();
    }

    /// instance.env, as given, and the app's tokens unless they are there
    /// (t_instance).
    pub fn instance(&self, lines: &[&str]) {
        let dir = self.t.join("instance");
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let mut text = lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        fs::write(dir.join("instance.env"), text).unwrap();
        *self.instance.borrow_mut() = true;
        if !self.at().state(State::BotLogin).exists() {
            self.app_world("tehas-bot");
        }
    }

    /// The minimal instance, with more settings after it.
    pub fn minimal(&self, more: &[&str]) {
        let mut lines = MINIMAL.to_vec();
        lines.extend_from_slice(more);
        self.instance(&lines);
    }

    /// No instance directory, and none named to a run (t_no_instance).
    pub fn no_instance(&self) {
        assert!(*self.instance.borrow(), "no instance to remove");
        *self.instance.borrow_mut() = false;
        fs::remove_dir_all(self.t.join("instance")).unwrap();
    }

    /// The factory as the one GitHub App `slug` is: its login and tokens with
    /// hours left (t_app_world).
    pub fn app_world(&self, slug: &str) {
        let until = tehas_core::time::now() + 86400;
        for (dir, token) in [
            (TokenDir::App, "app"),
            (TokenDir::Cycle, "cycle"),
            (TokenDir::Session, "session"),
        ] {
            let d = self.at().token_dir(dir);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("user"), "tehas-bot[bot]\n").unwrap();
            fs::write(d.join("token"), format!("ghs_{token}\n")).unwrap();
            fs::write(d.join("token.expires"), format!("{until}\n")).unwrap();
        }
        fs::write(self.at().state(State::BotLogin), format!("{slug}[bot]\n")).unwrap();
    }

    /// The variables of every later run until reset(), in place of those
    /// before: `T_ENV=(K=V ...)`.
    pub fn set_env(&self, pairs: &[&str]) {
        *self.env.borrow_mut() = pairs
            .iter()
            .map(|p| {
                let (k, v) = p.split_once('=').expect("K=V");
                (k.to_string(), v.to_string())
            })
            .collect();
    }

    /// One more variable of every later run, until reset() (T_ENV+=).
    pub fn env(&self, k: &str, v: &str) {
        self.env.borrow_mut().push((k.into(), v.into()));
    }

    /// The issue #7 as the site holds it: `body` its text, opened by
    /// `login`, who stands to the repository as `relation`. From this on
    /// every run reads the issue for its images through the served site:
    /// the adapter host's program stands beside the console, and every
    /// later run is given the directory its sockets are asked at. What the
    /// command-line tool answers goes unread: the read of the issue for
    /// its images is the tickets port's alone (#5262).
    pub fn site_issue(&self, body: &str, login: &str, relation: Relation) {
        self.site
            .world
            .clone()
            .relation(login, relation)
            .ticket(7, |t| {
                t.title("The issue")
                    .text(body)
                    .raw(body)
                    .author(login)
                    .listed_of_text(Self::SITE_STORES)
            });
        // The evidence of the installed adapter host: the program every
        // release install leaves in the home's libexec
        // (tehas_core::features::adapter_installed_in). The directory
        // makes itself first, as the cycle harness's twin does.
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        // The stub is no longer claimed: the programs stand the operator's
        // site for their port reads, and keep the gh of the PATH only for
        // the reads the ports do not answer.
        self.env(tehas_core::features::GH_STUB_VAR, "");
        // The App's token program, as `serve_with` and `sites_from_fixtures`
        // write one: a write of a run mints its token here, and without it
        // it is refused before it reaches the world.
        let token = self.home.join("bin/tehasbot");
        fs::create_dir_all(token.parent().unwrap()).unwrap();
        write_exe(
            &token,
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
        )
        .unwrap();
        self.site.on.set(true);
    }

    /// The drained read of the GitHub sides: a fresh fake answers the ports
    /// for every later run, built from the fixture pages the law has just
    /// written (`issues-page.json`, `closed-marks.json`, `shipped.json`), so
    /// the law seeds once and the stub gh stands on for the reads the ports
    /// do not yet own (the epics graphql). Call it after the last fixture
    /// write. It returns the world, for a law that seeds past the pages.
    pub fn sites_from_fixtures(&self) -> FakeWorld {
        // The world of a served case: the repository named and the
        // accounts standing to write, so the mark writes of a run reach
        // the ledger instead of being refused.
        let world = served_world();
        for rel in [
            "issues-page.json",
            "closed-marks.json",
            "shipped.json",
            "tickets-page.json",
        ] {
            if let Ok(text) = fs::read_to_string(self.t.join(rel)) {
                mirror_page(&world, &text);
            }
        }
        *self.site.fixture.borrow_mut() = Some(world.clone());
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        self.site.on.set(true);
        // The programs keep the gh of the PATH for the epics graphql, but
        // they stand the operator's site only where no test gh stub is
        // claimed (`gh_stub_in`): the variable goes, the stub file stays.
        self.env(tehas_core::features::GH_STUB_VAR, "");
        // The App's token program, as the dispatch pattern and `serve_with`
        // write one: the mark writes of a run mint their token here, and
        // without it they are refused before they reach the world.
        let token = self.home.join("bin/tehasbot");
        fs::create_dir_all(token.parent().unwrap()).unwrap();
        write_exe(
            &token,
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
        )
        .unwrap();
        world
    }

    /// Arm faults on the site the served branch answers from: `faults`
    /// wraps the fake on the way to the sockets of every later run, as
    /// `serve_with` does for a served host. The gh stub stays for the
    /// reads the ports do not own.
    pub fn site_faults(
        &self,
        faults: impl Fn(Faulty<FakeSite>) -> Faulty<FakeSite> + Send + Sync + 'static,
    ) {
        *self.site.faults.borrow_mut() = Some(Box::new(faults));
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        self.site.on.set(true);
        self.env(tehas_core::features::GH_STUB_VAR, "");
        let token = self.home.join("bin/tehasbot");
        fs::create_dir_all(token.parent().unwrap()).unwrap();
        write_exe(
            &token,
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
        )
        .unwrap();
    }

    /// How many calls of `op` the faulted site of the last run was handed.
    pub fn site_calls(&self, op: tehas_ports::fake::Op) -> u32 {
        self.site
            .faulty
            .borrow()
            .as_ref()
            .expect("a faulted site stands")
            .calls(op)
    }

    /// Serve the fake `site` to every program this host runs from here on:
    /// the same seam the dispatch harness builds by hand
    /// (console/dispatch/tests/common/mod.rs), built beside the stub so a
    /// standing case keeps running on the stub and a served case beside it.
    /// A second call takes the place of the first; every served host stays
    /// alive, and the host's Drop checks the record of denied runs, so a
    /// served case cannot forget `denied_nothing`.
    /// The site stands beside the gh stub: the sockets of this world's fake
    /// answer the ports for every later run, and the stub gh of the PATH
    /// stays for the reads the ports do not yet answer (the epics graphql).
    /// The law seeds the world through `site_world`.
    pub fn site_beside_gh(&self) {
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        self.site.on.set(true);
    }

    /// The fake world the site beside the gh stub answers from: seed the
    /// issues, their marks and the code host's answers here.
    pub fn site_world(&self) -> FakeWorld {
        self.site.world.clone()
    }

    /// The two roads of the site's own file store, as these laws name
    /// them: a link of one is a file the site holds and lists as its own,
    /// a link of any other site is not the site's. The fake takes the
    /// names from the caller, the ports keep no supplier name of their
    /// own.
    pub const SITE_STORES: &'static [&'static str] = &[
        "https://github.com/user-attachments/",
        "https://user-images.githubusercontent.com/",
    ];

    /// Something GitHub would hand out at `link`: the curl stub keeps it
    /// for the roads that still run curl, and the fake's store is taught to
    /// hold it under the link for the served fetch that crosses the
    /// sockets. The teaching stands until the run takes its world.
    pub fn site_net(&self, link: &str, bytes: &[u8]) {
        self.site
            .net
            .borrow_mut()
            .push((link.to_string(), Some(bytes.to_vec())));
    }

    /// The fetch of `link` ends with the host's word, as a file the store
    /// cannot hand out does: the served fetch of the link fails, and the
    /// start that asked for it is held.
    pub fn site_net_gone(&self, link: &str) {
        self.site.net.borrow_mut().push((link.to_string(), None));
    }

    /// Teach the fake's store what the laws taught for the curl stub: the
    /// bytes a law wrote under a link stand as the file the store keeps,
    /// and a link taught as gone ends its fetch with the host's word. The
    /// served fetch crosses the console socket now, so the answer it reads
    /// must be the answer the law taught; one place here, not law by law.
    fn seed_store_files(&self, fake: &FakeWorld) {
        for (link, bytes) in self.site.net.borrow().iter() {
            // The site must know the file before the store can hold it:
            // issue 7 lists the taught link as its own, nameless until
            // the bytes come.
            fake.list_file(
                &TicketKey::Number(std::num::NonZeroU64::new(7).expect("issue seven")),
                link,
            );
            match bytes {
                Some(bytes) => {
                    fake.give_store_bytes(link, bytes.clone());
                }
                None => {
                    fake.fail_store_file(link);
                }
            }
        }
    }

    /// `serve`, keeping the stub gh on the PATH for the reads the ports do
    /// not yet answer: the sockets stand, the adapter evidence stands, and
    /// the denied recorder still records any other program's run.
    pub fn serve_keeping_gh(&self, site: FakeWorld) -> Stand {
        let faulty = Arc::new(Faulty::new(FakeSite::new(&site)));
        let served = Arc::new(
            Served::temp(faulty.clone() as Arc<dyn tehas_ports::Site>).expect("the sockets bind"),
        );
        let (name, dir) = served.env();
        let dir = dir.to_path_buf();
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        // The stub gh file stays on the PATH for the epics graphql; the
        // variable that claims it is cleared, so the programs stand the
        // operator's site (`gh_stub_in` asks the variable, not the file).
        self.env(tehas_core::features::GH_STUB_VAR, "");
        self.site.served.borrow_mut().push(Arc::clone(&served));
        *self.serving.borrow_mut() = Some((name.to_string(), dir));
        Stand {
            world: site,
            site: faulty,
            _served: served,
            from: (0, 0),
        }
    }

    pub fn serve(&self, site: FakeWorld) -> Stand {
        self.serve_with(site, |f| f)
    }

    /// `serve`, with the site wrapped by `faults` first: the faults of
    /// `Faulty` armed on the way to the sockets. Nothing here builds or
    /// names a real child program: the adapter of the home stays the empty
    /// file the landed dispatch pattern leaves it.
    pub fn serve_with(
        &self,
        site: FakeWorld,
        faults: impl FnOnce(Faulty<FakeSite>) -> Faulty<FakeSite>,
    ) -> Stand {
        let faulty = Arc::new(faults(Faulty::new(FakeSite::new(&site))));
        let served = Arc::new(
            Served::temp(faulty.clone() as Arc<dyn tehas_ports::Site>).expect("the sockets bind"),
        );
        let (name, dir) = served.env();
        let dir = dir.to_path_buf();
        // No stub gh on this host: the gh first on the PATH is the denied
        // one, which records each run and fails.
        let _ = fs::remove_file(self.t.join("bin/gh"));
        // The evidence of the installed adapter host: an empty file, no
        // program (the later units that build one are not here).
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        // The App's token program, as the dispatch pattern writes one.
        let token = self.home.join("bin/tehasbot");
        fs::create_dir_all(token.parent().unwrap()).unwrap();
        write_exe(
            &token,
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\necho ghs_app\n",
        )
        .unwrap();
        self.site.served.borrow_mut().push(Arc::clone(&served));
        *self.serving.borrow_mut() = Some((name.to_string(), dir));

        Stand {
            world: site,
            site: faulty,
            _served: served,
            from: (0, 0),
        }
    }

    /// The answers of the code host, beside those of `site_issue`: the law
    /// registers its changes, facts and branches on the ports' fake world
    /// with `answers` and gets that world back to read its record of
    /// writes from. The evidence of the installed adapter host is planted
    /// as `site_issue` plants it. What the world answers only reaches a
    /// run once the law binds a site of it over the operator's socket, as
    /// the preview layer does: registering answers arms nothing.
    pub fn site_code(&self, answers: impl FnOnce(&FakeWorld)) -> FakeWorld {
        let world = self.site.world.clone();
        answers(&world);
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        world
    }

    /// A variable of every later run, reset() or not (T_ENV_ALWAYS+=).
    pub fn env_always(&self, k: &str, v: &str) {
        self.always.borrow_mut().push((k.into(), v.into()));
    }

    /// A fixture: a file under `$T`, with these bytes.
    pub fn fx(&self, rel: &str, text: &str) {
        let p = self.t.join(rel);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(p, text).unwrap();
    }

    /// A fixture file that is there, empty: `gh-down` and the like.
    pub fn touch(&self, rel: &str) {
        self.fx(rel, "");
    }

    /// A fixture file is gone.
    pub fn rm_fx(&self, rel: &str) {
        let _ = fs::remove_file(self.t.join(rel));
    }

    /// The home's layout.
    pub fn at(&self) -> Home {
        Home::new(&self.home)
    }

    /// A file under the home, with these bytes: `rel` is relative to the
    /// home, or a path `at` gives.
    pub fn home_file(&self, rel: impl AsRef<Path>, text: &str) {
        let p = self.home.join(rel);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(p, text).unwrap();
    }

    /// What a file under the home holds, "" when there is none.
    pub fn read_home(&self, rel: impl AsRef<Path>) -> String {
        fs::read_to_string(self.home.join(rel)).unwrap_or_default()
    }

    /// The closed issues the tickets port's read of the closed tickets
    /// answers: one page of the adapter's question, in the project
    /// `acme/widget` (GitHub's id 7001).
    pub fn shipped(&self, nodes: &[String]) {
        self.fx("shipped.json", &closed_page(nodes));
    }

    /// The total of the closed issues labelled tehas:shipped.
    pub fn shipped_count(&self, n: u64) {
        self.fx(
            "count.json",
            &format!(r#"{{"data":{{"search":{{"issueCount":{n}}}}}}}"#),
        );
    }

    /// The state the count cases share: one closed issue a merged pull
    /// request closed, and the count still saying 0.
    pub fn one_shipped(&self) {
        self.reset();
        self.shipped(&[closed(20, "2099-01-02T00:00:00Z", r#"{"merged":true}"#, "")]);
    }

    /// One cycle of issue `n` on the store, as the live view shows it (t_live):
    /// started by hand `started` seconds ago [600], its heartbeat `updated`
    /// seconds ago [5 running, else 180] with `step`, and when not running,
    /// its end then with `status`.
    pub fn one(
        &self,
        n: u64,
        running: bool,
        status: &str,
        step: &str,
        started: Option<i64>,
        updated: Option<i64>,
    ) {
        let now = tehas_core::time::now();
        let ago = updated.unwrap_or(if running { 5 } else { 180 });
        let n_s = n.to_string();
        let lock = format!("{n}.lock");
        self.store_must(
            &["cycle-start", &n_s, "--by-hand"],
            Some(now - started.unwrap_or(600)),
            Some(&lock),
        );
        let attempt = self.attempt(n).to_string();
        let state = if running { "--running" } else { "--ended" };
        self.store_must(
            &[
                "cycle-heartbeat",
                &n_s,
                state,
                "--status",
                status,
                "--step",
                step,
            ],
            Some(now - ago),
            None,
        );
        if !running {
            self.store_must(
                &[
                    "cycle-end",
                    &n_s,
                    "--attempt",
                    &attempt,
                    "--status",
                    status,
                    "--step",
                    step,
                ],
                Some(now - ago),
                Some(&lock),
            );
        }
    }

    /// `one` of issue 12 with the default times.
    pub fn cycle(&self, running: bool, status: &str, step: &str) {
        self.one(12, running, status, step, None, None);
    }

    /// The hold of the last poll in live/dispatch.json, written 30 seconds
    /// ago: why, its text, the free bytes and the room to await.
    pub fn held(&self, why: &str, hold: &str, free: Value, await_room: Value) {
        fs::create_dir_all(&self.live).unwrap();
        let v = json!({
            "time": tehas_core::time::iso(tehas_core::time::now() - 30),
            "why": why, "hold": hold, "count": 1, "room": 3,
            "committed": 2147483648u64, "max": 21474836480u64, "reserve": "2g",
            "free": free, "awaitRoom": await_room,
        });
        fs::write(self.live.join("dispatch.json"), v.to_string()).unwrap();
    }

    /// A planning turn in flight (t_plan): its session running on the state
    /// store after `before` turns, the turn started `ago` seconds back, and its
    /// lock held until the File is dropped, as the turn's unit holds it.
    pub fn plan_turn(&self, n: u64, before: u32, ago: i64) -> fs::File {
        let w = self;
        let brief = w.t().join("plan-brief.md");
        fs::write(&brief, "# Faster search\n\nMake it fast.\n").unwrap();
        let brief = brief.to_string_lossy().into_owned();
        let n_s = n.to_string();
        w.store_must(
            &[
                "plan-begin",
                &n_s,
                "--by",
                "alice",
                "--label",
                "tehas:plan",
                "--brief-file",
                &brief,
            ],
            None,
            None,
        );
        let answer = |t: u32, at: Option<i64>| {
            let t = t.to_string();
            let args = [
                "plan-answer",
                &n_s,
                "--turn",
                &t,
                "--by",
                "alice",
                "--text-file",
                &brief,
            ];
            let r = match at {
                Some(e) => w.store_at(e, &args),
                None => w.store(&args),
            };
            assert_eq!(r.rc, 0, "the store refused {args:?}: {}", r.out);
        };
        for t in 1..=before {
            if t > 1 {
                answer(t, None);
            }
            let ts = t.to_string();
            let end = [
                "plan-end",
                &n_s,
                "--turn",
                &ts,
                "--outcome",
                "finished",
                "--rc",
                "0",
                "--session",
                "abc",
            ];
            w.store_must(&end, None, None);
            if t < before {
                w.store_must(&["plan-end", &n_s, "--posted"], None, None);
            }
        }
        if before > 0 {
            w.store_must(&["plan-end", &n_s, "--posted"], None, None);
            answer(before + 1, Some(tehas_core::time::now() - ago));
        }
        let p = w.at().plan_file(n, ".lock");
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        let f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(p)
            .unwrap();
        f.try_lock().unwrap();
        f
    }

    /// What a stub was called with, one call per line.
    pub fn calls(&self, name: &str) -> String {
        fs::read_to_string(self.t.join("calls").join(name)).unwrap_or_default()
    }

    /// The gh calls.
    pub fn gh(&self) -> String {
        self.calls("gh")
    }

    /// The calls are forgotten, and so are the gh answers of gh_fail.
    pub fn clear_calls(&self) {
        let d = self.t.join("calls");
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d).unwrap();
        for f in ["gh-fails", "gh-n"] {
            let _ = fs::remove_file(self.t.join(f));
        }
    }

    fn store_cmd(&self, args: &[&str], now: Option<i64>, lock: Option<&str>) -> Run {
        let mut c = match lock {
            Some(name) => {
                let cycles = self.at().cycles_dir();
                fs::create_dir_all(&cycles).unwrap();
                let mut c = Command::new("flock");
                c.args(["-w", "5"])
                    .arg(cycles.join(name))
                    .arg(self.t.join("store-bin"));
                c
            }
            None => Command::new(self.t.join("store-bin")),
        };
        c.env("TEHAS_HOME", &self.home).args(args);
        if let Some(t) = now {
            c.env("TEHAS_STORE_TEST_NOW", t.to_string());
        }
        let out = c.stdin(Stdio::null()).output().unwrap();
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        if !out.status.success() {
            text.push_str(&String::from_utf8_lossy(&out.stderr));
        }
        Run {
            rc: out.status.code().unwrap_or(-1),
            out: text.trim_end().to_string(),
        }
    }

    fn store_must(&self, args: &[&str], now: Option<i64>, lock: Option<&str>) {
        let r = self.store_cmd(args, now, lock);
        assert_eq!(r.rc, 0, "the store refused {args:?}: {}", r.out);
    }

    /// A verb of the real store against this home. A refusal carries its
    /// stderr.
    pub fn store(&self, args: &[&str]) -> Run {
        self.store_cmd(args, None, None)
    }

    /// A verb of the store with its clock at `epoch` (t_at).
    pub fn store_at(&self, epoch: i64, args: &[&str]) -> Run {
        self.store_cmd(args, Some(epoch), None)
    }

    /// A verb of the store under the lock of issue `n`, as a cycle runs it.
    pub fn store_locked(&self, n: u64, args: &[&str]) -> Run {
        self.store_cmd(args, None, Some(&format!("{n}.lock")))
    }

    /// A verb of the store with its clock at `epoch`, under the cycles file
    /// `lock`, as `t_started` and `t_history_end` run theirs under a flock.
    #[allow(dead_code)] // each test file uses a part of this module
    pub fn store_at_locked(&self, epoch: i64, lock: &str, args: &[&str]) -> Run {
        self.store_cmd(args, Some(epoch), Some(lock))
    }

    /// A verb of the real store; its answer, or a panic.
    pub fn store_ok(&self, args: &[&str]) -> Value {
        let out = self.store(args);
        assert_eq!(out.rc, 0, "store {args:?}: {}", out.out);
        serde_json::from_str(&out.out).unwrap_or(Value::Null)
    }

    /// The attempt on record for issue `n`, 0 for none.
    pub fn attempt(&self, n: u64) -> u64 {
        self.store_ok(&["cycle-show", &n.to_string()])["cycle"]["attempt"]
            .as_u64()
            .unwrap_or(0)
    }

    /// The store of a run answers a call whose arguments are `args`, or begin
    /// with them and a space, with `rc` and `line`, for its first `times`
    /// calls (all for 0), and is the real store otherwise (t_store_answers).
    pub fn store_answers(&self, args: &str, rc: i32, line: &str, times: u32) {
        let times = if times == 0 {
            String::new()
        } else {
            format!("|{times}")
        };
        self.fx("store-answers", &format!("{args}|{rc}|{line}{times}\n"));
        self.rm_fx("store-answers.n");
    }

    /// The store answers as itself again.
    pub fn store_answers_off(&self) {
        self.rm_fx("store-answers");
    }

    /// How many calls the answer matched.
    pub fn store_answered(&self) -> u64 {
        fs::read_to_string(self.t.join("store-answers.n"))
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    }

    /// One end of a cycle of issue `n` at epoch `e` on the store, as tehasbot
    /// cycle records it (t_history_end). `fields` is a JSON object: `started`
    /// [e - 60], `by` and `how` [approved] for an approved start, else by
    /// hand, and the end's `status` [unknown], `rc`, `step`, `cap`,
    /// `park_reason`, `failure_kind`, `failure_cause`, `provider`, `parked`,
    /// `signalled`, `lost` [an end with `--lost` and no status] and `pr`, a
    /// pull request's address. Any other field is not recorded.
    pub fn history_end(&self, n: u64, e: i64, fields: &str) {
        let x: Value = serde_json::from_str(fields).unwrap();
        let text = |k: &str| x[k].as_str().map(str::to_string);
        let started = x["started"].as_i64().unwrap_or(e - 60);
        let lost = x["lost"] == Value::Bool(true);
        let a = self.attempt(n);
        let n_s = n.to_string();
        let lock = format!("{n}.lock");
        match text("by").filter(|b| !b.is_empty()) {
            Some(by) => {
                let how = text("how").unwrap_or_else(|| "approved".into());
                let at = (started - 1 - a as i64).to_string();
                let mut args = vec![
                    "approval-record".to_string(),
                    n_s.clone(),
                    "--at".into(),
                    at,
                    "--by".into(),
                    by,
                    "--how".into(),
                    how.clone(),
                    "--body-sha".into(),
                    WORDS_SUM.into(),
                ];
                if how == "approved" || how == "millwright" {
                    args.extend(["--label".into(), label_of("Act::Approve")]);
                }
                // A row of no proof starts no cycle (the store's H2 check):
                // the seed gives it the event a claim's row carries.
                if how == "approved" {
                    args.extend([
                        "--event-id".into(),
                        "LE_12".into(),
                        "--label-id".into(),
                        "LA_12".into(),
                    ]);
                }
                let args: Vec<&str> = args.iter().map(String::as_str).collect();
                self.store_must(&args, None, None);
                self.store_must(&["cycle-start", &n_s], Some(started), Some(&lock));
            }
            None => {
                self.store_must(
                    &["cycle-start", &n_s, "--by-hand"],
                    Some(started),
                    Some(&lock),
                );
            }
        }
        let attempt = (a + 1).to_string();
        let mut end = vec!["cycle-end".to_string(), n_s, "--attempt".into(), attempt];
        if lost {
            end.push("--lost".into());
        } else {
            end.extend([
                "--status".into(),
                text("status").unwrap_or_else(|| "unknown".into()),
            ]);
        }
        if let Some(rc) = x["rc"].as_i64() {
            end.extend(["--rc".into(), rc.to_string()]);
        }
        for (k, flag) in [
            ("step", "--step"),
            ("cap", "--cap"),
            ("park_reason", "--park-reason"),
            ("failure_kind", "--failure-kind"),
            ("failure_cause", "--failure-cause"),
        ] {
            if let Some(v) = text(k) {
                end.extend([flag.into(), v]);
            }
        }
        for (k, flag) in [
            ("provider", "--provider"),
            ("parked", "--parked"),
            ("signalled", "--signalled"),
        ] {
            if x[k] == Value::Bool(true) {
                end.push(flag.into());
            }
        }
        if let Some(pr) = text("pr") {
            end.extend(["--pr".into(), pr.rsplit('/').next().unwrap().into()]);
        }
        let end: Vec<&str> = end.iter().map(String::as_str).collect();
        // A lost end holds the free lock, not the cycle's, as the unit that
        // writes it holds no cycle lock (t_history_end).
        let end_lock = if lost {
            format!("{n}.free")
        } else {
            format!("{n}.lock")
        };
        self.store_must(&end, Some(e), Some(&end_lock));
    }

    /// The end at epoch `e` of the first planning turn of issue `n` on the
    /// store, as the dispatcher records it (t_plan_end). `fields` is a JSON
    /// object: `started` [e - 60], `by` [alice], `label` [the plan's],
    /// `auto`, `status` [finished], `rc` of a failed turn [2] and `filed`.
    /// A finished turn has the session abc-123; any other field is not
    /// recorded.
    pub fn plan_end(&self, n: u64, e: i64, fields: &str) {
        let x: Value = serde_json::from_str(fields).unwrap();
        let text = |k: &str| x[k].as_str().map(str::to_string);
        let started = x["started"].as_i64().unwrap_or(e - 60);
        let brief = self.t.join("plan-brief.md");
        fs::write(&brief, "# Faster search\n").unwrap();
        let n_s = n.to_string();
        let mut begin = vec![
            "plan-begin".to_string(),
            n_s.clone(),
            "--by".into(),
            text("by").unwrap_or_else(|| "alice".into()),
            "--label".into(),
            text("label").unwrap_or_else(|| label_of("Act::Plan")),
            "--brief-file".into(),
            brief.to_string_lossy().into_owned(),
        ];
        if x["auto"] == Value::Bool(true) {
            begin.push("--auto".into());
        }
        let begin: Vec<&str> = begin.iter().map(String::as_str).collect();
        self.store_must(&begin, Some(started), None);
        let outcome = text("status").unwrap_or_else(|| "finished".into());
        let mut end = vec![
            "plan-end".to_string(),
            n_s,
            "--turn".into(),
            "1".into(),
            "--outcome".into(),
            outcome.clone(),
        ];
        match outcome.as_str() {
            "finished" => end.extend(["--rc", "0", "--session", "abc-123"].map(String::from)),
            "failed" => end.extend(["--rc".into(), x["rc"].as_i64().unwrap_or(2).to_string()]),
            _ => {}
        }
        for f in x["filed"].as_array().into_iter().flatten() {
            end.extend(["--filed".into(), f.as_str().unwrap().into()]);
        }
        let end: Vec<&str> = end.iter().map(String::as_str).collect();
        self.store_must(&end, Some(e), None);
    }
}

/// Where the two logs of a stand stand: the writes the world took and the
/// calls the site was asked. `Stand::mark_time` reads it; `Stand::since`
/// makes the same stand read from there.
#[allow(dead_code)] // each test file uses a part of this module
pub struct Since {
    wrote: usize,
    asked: usize,
}

/// A world served to this host's programs, and what it was asked. The
/// harness keeps the sockets alive beside the stand, so the case may drop
/// the stand and go on running; `since` makes a view of the same stand
/// that reads the two logs from a point.
#[allow(dead_code)] // each test file uses a part of this module
pub struct Stand {
    /// The fake world served.
    pub world: FakeWorld,
    /// The wrapped site, for the calls it was asked.
    pub site: Arc<Faulty<FakeSite>>,
    /// The served sockets, shared with the harness's kept copy.
    _served: Arc<Served>,
    /// Where the two logs stood when this view was made.
    from: (usize, usize),
}

#[allow(dead_code)] // each test file uses a part of this module
impl Stand {
    /// Every write the world took, oldest first.
    pub fn writes(&self) -> Vec<Write> {
        self.world
            .wrote()
            .into_iter()
            .skip(self.from.0)
            .map(|w| w.what)
            .collect()
    }

    /// Those writes that name ticket, blueprint or change `n`.
    pub fn writes_on(&self, n: u64) -> Vec<Write> {
        let key = self.world.key(n);
        let change = ChangeNo::new(n);
        let blue = BlueprintNo::new(n);
        self.writes()
            .into_iter()
            .filter(|w| names_item(w, &key, &change, &blue))
            .collect()
    }

    /// The marks ticket `n` carries now, read off the world.
    pub fn marks_of(&self, n: u64) -> Vec<Mark> {
        let key = self.world.key(n);
        let read = tehas_ports::Site::tickets(
            self.site.inner(),
            &Actor::Ours(Scope::Full),
            Caller::new("harness"),
        )
        .and_then(|mut t| t.ticket(&key, Depth::Cut { notes: 0 }, None));
        match read {
            Ok(t) => t.digest.marks,
            Err(_) => vec![],
        }
    }

    /// The texts posted on `n`, oldest first.
    pub fn notes_on(&self, n: u64) -> Vec<String> {
        self.writes_on(n)
            .into_iter()
            .filter_map(|w| match w {
                Write::TicketNote { body, .. }
                | Write::Comment { body, .. }
                | Write::CommentChange { body, .. } => Some(match body {
                    Body::Text(t) => t,
                    Body::Summed(s) => format!("{s:?}"),
                }),
                _ => None,
            })
            .collect()
    }

    /// How many calls of `op` the site was handed.
    pub fn calls(&self, op: tehas_ports::fake::Op) -> u32 {
        self.site.calls(op)
    }

    /// The calls the fake keeps, in the order they came.
    pub fn asked(&self) -> Vec<tehas_ports::fake::Call> {
        self.site.asked().into_iter().skip(self.from.1).collect()
    }

    /// Where the two logs stand now.
    pub fn mark_time(&self) -> Since {
        Since {
            wrote: self.world.wrote().len(),
            asked: self.site.asked().len(),
        }
    }

    /// The same stand read from `t`: writes and calls older than there are
    /// gone from its answers.
    pub fn since(&self, t: &Since) -> Stand {
        Stand {
            world: self.world.clone(),
            site: Arc::clone(&self.site),
            _served: Arc::clone(&self._served),
            from: (t.wrote, t.asked),
        }
    }
}

/// Whether a write names ticket `key`, blueprint or change `no`.
#[allow(dead_code)] // each test file uses a part of this module
fn names_item(
    w: &Write,
    key: &TicketKey,
    change: &Option<ChangeNo>,
    blue: &Option<BlueprintNo>,
) -> bool {
    let same = |k: &TicketKey| k == key;
    let is_change = |c: &ChangeNo| Some(*c) == *change;
    let is_blue = |b: &BlueprintNo| Some(*b) == *blue;
    let on_item = |i: &tehas_ports::Item| match i {
        tehas_ports::Item::Ticket(k) => same(k),
        tehas_ports::Item::Change(c) => is_change(c),
    };
    match w {
        Write::Mark { ticket, .. }
        | Write::Unmark { ticket, .. }
        | Write::Close { ticket, .. }
        | Write::TicketNote { ticket, .. }
        | Write::EditTicket { ticket, .. }
        | Write::SetKind { ticket, .. }
        | Write::Assign { ticket, .. }
        | Write::SetTarget { ticket, .. } => same(ticket),
        Write::WaitOn { ticket, on } | Write::StopWaiting { ticket, on } => {
            same(ticket) || on_item(on)
        }
        Write::AddPart { parent, child } => same(parent) || same(child),
        Write::Comment { on, .. } | Write::EditBlueprint { no: on, .. } => is_blue(on),
        Write::EditChange { no, .. }
        | Write::MarkChange { no, .. }
        | Write::UnmarkChange { no, .. }
        | Write::CommentChange { no, .. }
        | Write::CloseChange { no, .. }
        | Write::Merge { no, .. } => is_change(no),
        _ => false,
    }
}

#[allow(dead_code)] // each test file uses a part of this module
/// The seed clock of the harness: one fresh now, captured once per test
/// binary, so that two worlds seeded by one case carry the same stamps
/// across the edge of a real second. The clock still reads a fresh now
/// when the binary starts; the pin only stops the tick between two
/// seedings of the same case (tehas-app/tehas-factory#5208, the manager's
/// ruling of 2026-12-18).
pub fn seed_now() -> i64 {
    use std::sync::OnceLock;
    static PIN: OnceLock<i64> = OnceLock::new();
    *PIN.get_or_init(tehas_core::time::now)
}

#[allow(dead_code)] // each test file uses a part of this module
/// The served world of a case that names none: `acme/widget` on the seed
/// clock, with the accounts of `LOGINS` and the factory's own account as
/// the bot.
pub fn served_world() -> FakeWorld {
    let w = FakeWorld::new()
        .named("acme/widget")
        .on_clock(tehas_ports::fake::Clock::new(At::new(seed_now())));
    for login in LOGINS {
        let login = login.trim_end_matches("[bot]");
        let kind = if login == "tehas-bot" {
            AccountKind::Ours
        } else if login.ends_with("bot") {
            AccountKind::Bot
        } else {
            AccountKind::Person
        };
        let _ = w.clone().with_account(login, kind, Standing::Write);
    }
    w
}

/// The sha256 of the body "Words.", which an approval records (T_WSUM).
#[allow(dead_code)] // each test file uses a part of this module
pub const WORDS_SUM: &str = "44dcebcdcc564a642123c985ea211a70d843bbb02df908a1a46172c4ca15c11f";

#[allow(dead_code)] // each test file uses a part of this module
/// The label of one of tehas's words (`Act::Plan`), as host/labels.tsv, the
/// table's one owner, names it.
pub fn label_of(word: &str) -> String {
    let table = fs::read_to_string(root().join("host/labels.tsv")).unwrap();
    table
        .lines()
        .find_map(|l| {
            let cols: Vec<&str> = l.split('\t').collect();
            (cols.last() == Some(&word)).then(|| cols[0].to_string())
        })
        .unwrap_or_else(|| panic!("no label for {word} in host/labels.tsv"))
}

/// The typed mark the table says a label word is; None for a word the
/// table does not carry. The mirror of the fixture pages asks it, so it is
/// never dead.
pub fn typed_mark(word: &str) -> Option<Mark> {
    let table = fs::read_to_string(root().join("host/labels.tsv")).ok()?;
    let typ = table
        .lines()
        .find(|l| l.split('\t').next() == Some(word))?
        .split('\t')
        .next_back()?
        .to_string();
    use tehas_ports::{Act, Choice, State};
    Some(match typ.as_str() {
        "Act::Approve" => Mark::Act(Act::Approve),
        "Act::Plan" => Mark::Act(Act::Plan),
        "Act::Refine" => Mark::Act(Act::Refine),
        "Act::Finish" => Mark::Act(Act::Finish),
        "Act::Block" => Mark::Act(Act::Block),
        "Act::Pause" => Mark::Act(Act::Pause),
        "State::Running" => Mark::State(State::Running),
        "State::Planning" => Mark::State(State::Planning),
        "State::AwaitingMerge" => Mark::State(State::AwaitingMerge),
        "State::Shipped" => Mark::State(State::Shipped),
        "State::NeedsPerson" => Mark::State(State::NeedsPerson),
        "State::Question" => Mark::State(State::Question),
        "State::Replaced" => Mark::State(State::Replaced),
        "State::Refined" => Mark::State(State::Refined),
        "State::Escalated" => Mark::State(State::Escalated),
        "State::Refreshing" => Mark::State(State::Refreshing),
        "State::Proposal" => Mark::State(State::Proposal),
        "Choice::Lean" => Mark::Choice(Choice::Lean),
        "Choice::Classic" => Mark::Choice(Choice::Classic),
        "Mark::Epic" => Mark::Epic,
        _ => return None,
    })
}

/// One search page as the fake's world: each node becomes the ticket of
/// its number, carrying the marks its label names have in the table, and
/// closed when its state says so (a merged closing pull request closes it
/// as a merged change). Rows the text cannot be read as are left: a law
/// that writes a broken page keeps its broken page for the stub.
fn mirror_page(world: &FakeWorld, text: &str) {
    let Ok(v) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let Some(nodes) = v
        .pointer("/data/search/nodes")
        .or_else(|| v.pointer("/nodes"))
        .and_then(Value::as_array)
    else {
        return;
    };
    for node in nodes {
        let Some(n) = node.get("number").and_then(Value::as_u64) else {
            continue;
        };
        if n == 0 {
            continue;
        }
        let title = node.get("title").and_then(Value::as_str).unwrap_or("t");
        let closed = node.get("state").and_then(Value::as_str) == Some("CLOSED");
        let merged = node
            .pointer("/closes/nodes/0/closer/merged")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let text = node.get("body").and_then(Value::as_str).unwrap_or("");
        let mut marks: Vec<Mark> = Vec::new();
        if let Some(ls) = node.pointer("/labels/nodes").and_then(Value::as_array) {
            for l in ls {
                if let Some(name) = l.get("name").and_then(Value::as_str) {
                    if let Some(m) = typed_mark(name) {
                        marks.push(m);
                    } else {
                        marks.push(Mark::Project(tehas_ports::MarkName::new(name).unwrap()));
                    }
                }
            }
        }
        world.clone().ticket(n, |t| {
            let mut t = t.title(title).text(text);
            for m in marks {
                t = t.mark(m);
            }
            if closed && merged {
                t.closed_by(
                    tehas_ports::CloseReason::Done,
                    tehas_ports::Closer::Change {
                        no: tehas_ports::ChangeNo::new(n).unwrap(),
                        merged: true,
                    },
                )
            } else if closed {
                t.closed(tehas_ports::CloseReason::Done)
            } else {
                t
            }
        });
    }
}

impl Drop for World {
    fn drop(&mut self) {
        // First, whatever else the drop goes on to: the helpers attach
        // their let-goes here when they hold something the world made in a
        // place that outlives the world, and a run that passed must leave
        // the temporary directory empty. Run before the panicking branch
        // too, so the failing case gives its holds back as the passing one
        // does (#5480).
        for guard in std::mem::take(&mut *self.end_guards.borrow_mut()) {
            guard();
        }
        if std::thread::panicking() {
            self.print_stub_log();
            return;
        }
        let denied = fs::read_to_string(self.t.join("denied")).unwrap_or_default();
        assert!(denied.is_empty(), "no stub stands in for:\n{denied}");
    }
}

impl World {
    /// What the stubs of a failed case ended with, and the standard error of
    /// any that did not finish.
    fn print_stub_log(&self) {
        let log = fs::read_to_string(self.t.join("stub.log")).unwrap_or_default();
        eprintln!("--- stub.log ---\n{log}");
        for (stub, err) in self.unfinished() {
            eprintln!("{stub} did not finish:\n{err}");
        }
    }

    /// Each stub that did not finish, as `<name>.<pid>`, with its standard
    /// error so far.
    pub fn unfinished(&self) -> Vec<(String, String)> {
        let Ok(dir) = fs::read_dir(self.t.path()) else {
            return vec![];
        };
        let mut out: Vec<_> = dir
            .flatten()
            .filter_map(|e| {
                let file = e.file_name().to_string_lossy().into_owned();
                let stub = file.strip_prefix("stub-err.")?.to_string();
                Some((stub, fs::read_to_string(e.path()).unwrap_or_default()))
            })
            .collect();
        out.sort();
        out
    }
}

/// The start of the stub gh: the call numbered and recorded, and the answer
/// gh_fail() named for it.
const GH_HEAD: &str = r####"# The question of the repository's name, asked before a write: the
# fixture project's, recorded but kept out of the count gh_fail() numbers.
case "$*" in *"{ databaseId nameWithOwner } }") printf '%s\n' "$*" >>"$T/calls/gh"; echo '{"data":{"repository":{"databaseId":7001,"nameWithOwner":"acme/widget"}}}'; exit 0 ;; esac
exec 6>>"$T/gh-n.lock" || exit 64
command -p flock 6
raw=$(command -p cat "$T/gh-n" 2>/dev/null)
case $raw in '' | *[!0-9]*) raw=0 ;; esac
n=$((raw + 1))
echo "$n" >"$T/gh-n"
exec 6<&-
call="$*"
case " $* " in
  *" --body-file - "*) body=$(cat); call=${call/--body-file -/--body $body} ;;
  *" --input - "*) body=$(cat); body=$(jq -r '.body // empty' <<<"$body" 2>/dev/null); call=${call/--input -/-f body=$body} ;;
esac
printf '%s\n' "$call" >>"$T/calls/gh"
f_rc=
f_answer=
while IFS=$'\t' read -r f_n f_w f_msg || [ -n "$f_n" ]; do
  [ "$f_n" = "$n" ] || continue
  f_rc=$f_w
  f_answer=$f_msg
done < <(command -p cat "$T/gh-fails" 2>/dev/null)
if [ -n "$f_rc" ]; then
  printf '%s\n' "$f_answer" >&2
  exit "$f_rc"
fi"####;

/// The end of the stub gh: the answer run in the background, so a signal
/// ends it at once, and every login in it given its user id. The users-id
/// case runs on `$t_users`, the question of github_words with a `*` for
/// the login, which gh_stub writes ahead of this.
const GH_TAIL: &str = r####"t_got=$T/gh-out.$$
exec 3<&0
( t_answer "$@" ) <&3 3<&- >"$t_got" 2>"$t_got.e" &
t_pid=$!
exec 3<&-
trap 'kill -TERM "$t_pid" 2>/dev/null; command -p cat "$t_got.e" >&2; command -p rm -f "$t_got" "$t_got.e"; exit 143' TERM INT
wait "$t_pid"
t_rc=$?
command -p cat "$t_got.e" >&2
if [ "$t_rc" = 0 ] && [ ! -s "$t_got" ]; then
  case "$1 $2 $3 $4" in
    $t_users) jq -rn --arg l "${2#users/}" '$l | sub("\\[bot\\]$"; "") | explode | add' >"$t_got" ;;
    "api repos/"*/labels/*" --jq .node_id") t_l=${2##*/}; echo "LA_${t_l#tehas:}" >"$t_got" ;;
  esac
fi
if command -p grep -q '"login"' "$t_got" &&
  jq -c 'walk(if type == "object" and has("login") and (has("id") or has("databaseId") | not)
    then . + {id: (.login | tostring | sub("\\[bot\\]$"; "") | explode | add)} else . end)' "$t_got" >"$t_got.j" 2>/dev/null; then
  command -p cat "$t_got.j"
else
  command -p cat "$t_got"
fi
command -p rm -f "$t_got" "$t_got.j" "$t_got.e"
exit "$t_rc"
"####;

#[allow(dead_code)] // each test file uses a part of this module
/// A template of `tests/fixtures/` rendered: the trailing newline trimmed,
/// each `@TOKEN@` replaced with its value in order, then a check that no
/// token is left. A token with no pair names itself in the panic.
pub fn render(tpl: &str, pairs: &[(&str, &str)]) -> String {
    let mut out = tpl.trim_end().to_string();
    for (token, value) in pairs {
        out = out.replace(token, value);
    }
    let mut at = 0;
    while let Some(i) = out[at..].find('@') {
        let name = &out[at + 1 + i..];
        let len = name.bytes().take_while(|b| b.is_ascii_uppercase()).count();
        if len > 0 && name.as_bytes().get(len) == Some(&b'@') {
            panic!("token @{}@ left in a template", &name[..len]);
        }
        at += i + 1;
    }
    out
}

#[allow(dead_code)] // each test file uses a part of this module
/// One page of the adapter's read of the closed tickets of `acme/widget`
/// (GitHub's id 7001), from `tests/fixtures/closed-page.json`.
pub fn closed_page(nodes: &[String]) -> String {
    render(
        include_str!("../fixtures/closed-page.json"),
        &[("@NODES@", &nodes.join(","))],
    )
}

#[allow(dead_code)] // each test file uses a part of this module
/// One closed issue's node of the closer read's answer, from
/// `tests/fixtures/closer-node.json`: GitHub's answer to the adapter's
/// question of what closed the issue. The closer is the only part a case
/// chooses.
pub fn closer_node(n: u64, closer: &str) -> String {
    render(
        include_str!("../fixtures/closer-node.json"),
        &[("@N@", &n.to_string()), ("@CLOSER@", closer)],
    )
}

#[allow(dead_code)] // each test file uses a part of this module
/// A pull request of this project as a closer, from
/// `tests/fixtures/closer-pull.json`, merged when `merged`.
pub fn closer_pull(pr: u64, merged: bool) -> String {
    render(
        include_str!("../fixtures/closer-pull.json"),
        &[("@PR@", &pr.to_string()), ("@MERGED@", &merged.to_string())],
    )
}

#[allow(dead_code)] // each test file uses a part of this module
/// A closed issue as the adapter's read of the closed tickets returns it,
/// from the templates in `tests/fixtures/`. `closer` says what closed it:
/// `{"merged":true}` a pull request of this project, merged, which GitHub
/// also lists as closing it; `{"merged":false}` one not merged; anything
/// else no closer. An empty `label` gives it none.
pub fn closed(n: u64, closed_at: &str, closer: &str, label: &str) -> String {
    let (labels, count) = if label.is_empty() {
        (String::new(), 0)
    } else {
        (json!({"name": label}).to_string(), 1)
    };
    let pr = (n + 1000).to_string();
    let merged = match closer {
        r#"{"merged":true}"# => Some("true"),
        r#"{"merged":false}"# => Some("false"),
        _ => None,
    };
    let by = match merged {
        Some(m) => render(
            include_str!("../fixtures/closer-pull.json"),
            &[("@PR@", &pr), ("@MERGED@", m)],
        ),
        None => "null".to_string(),
    };
    let refs = match merged {
        Some("true") => render(
            include_str!("../fixtures/merged-change.json"),
            &[
                ("@HEAD@", &format!("{:040x}", n + 1000)),
                ("@COMMIT@", &format!("{:040x}", n + 1001)),
                ("@PR@", &pr),
                ("@N@", &n.to_string()),
                ("@AT@", closed_at),
            ],
        ),
        _ => String::new(),
    };
    let refs_count = if refs.is_empty() { "0" } else { "1" };
    render(
        include_str!("../fixtures/closed-node.json"),
        &[
            ("@CLOSER@", &by),
            ("@REFS@", &refs),
            ("@REFS_COUNT@", refs_count),
            ("@LABELS@", &labels),
            ("@LABELS_COUNT@", &count.to_string()),
            ("@N@", &n.to_string()),
            ("@AT@", closed_at),
        ],
    )
}

#[allow(dead_code)] // each test file uses a part of this module
/// The site's answer of the label events of issue 7, from
/// `tests/fixtures/timeline-answer.json`, of the `nodes` given.
pub fn timeline_answer(nodes: &[String]) -> String {
    include_str!("../fixtures/timeline-answer.json")
        .trim_end()
        .replace("@NODES@", &nodes.join(","))
}

#[allow(dead_code)] // each test file uses a part of this module
/// One label event as the site names it, from
/// `tests/fixtures/labelled-event.json`: the ready label applied by
/// `login`, the actor carrying `id` as its user id, the label given by
/// `label_id` and `label`, at the time `at`.
pub fn labelled_event(login: &str, id: Value, label_id: &str, label: &str, at: &str) -> String {
    include_str!("../fixtures/labelled-event.json")
        .trim_end()
        .replace("@ID@", &id.to_string())
        .replace(
            "@DIGITS@",
            &at.chars()
                .filter(|c| c.is_ascii_digit())
                .collect::<String>(),
        )
        .replace("@LOGIN@", login)
        .replace("@LABEL_ID@", label_id)
        .replace("@LABEL@", label)
        .replace("@AT@", at)
}

#[allow(dead_code)] // each test file uses a part of this module
/// The site's answer of the repository's labels, from
/// `tests/fixtures/marks-answer.json`: the one label given.
pub fn marks_answer(label_id: &str, label: &str) -> String {
    include_str!("../fixtures/marks-answer.json")
        .trim_end()
        .replace("@LABEL_ID@", label_id)
        .replace("@LABEL@", label)
}

#[allow(dead_code)] // each test file uses a part of this module
/// An issue as the site's search returns it for a digest, with these
/// labels (comma separated, as the site returns one issue once) and
/// standing times.
pub fn issue(n: u64, label: &str, state: &str) -> String {
    let names: Vec<&str> = label.split(',').filter(|l| !l.is_empty()).collect();
    let labels: Vec<String> = names
        .iter()
        .map(|l| json!({"name": l}).to_string())
        .collect();
    let (labels, count) = if names.is_empty() {
        ("[]".to_string(), 0)
    } else {
        (labels.join(","), names.len())
    };
    render(
        include_str!("../fixtures/issue-node.json"),
        &[
            ("@N@", &n.to_string()),
            ("@STATE@", state),
            ("@COUNT@", &count.to_string()),
            ("@LABELS@", &labels),
        ],
    )
}

#[allow(dead_code)] // each test file uses a part of this module
/// The search's page of these nodes, one page, no next.
pub fn search_page(nodes: &[String]) -> String {
    render(
        include_str!("../fixtures/search-page.json"),
        &[("@NODES@", &nodes.join(","))],
    )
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
/// The ways `value` breaks api/<schema>.schema.json, as test/schema.jq
/// prints them: "" when it fits.
pub fn schema_errors(schema: &str, value: &str) -> String {
    let file = root().join(format!("api/{schema}.schema.json"));
    let filter = root().join("test/schema.jq");
    jq_checked(
        &[
            "-r",
            "--slurpfile",
            "schema",
            &file.to_string_lossy(),
            "-f",
            &filter.to_string_lossy(),
        ],
        value,
    )
}

#[allow(dead_code)] // each test file uses a part of this module
/// The ways `value` breaks the schema whose JSON text is `schema`, as
/// test/schema.jq prints them: "" when it fits.
pub fn schema_value_errors(schema: &str, value: &str) -> String {
    let filter = root().join("test/schema.jq");
    jq_checked(
        &[
            "-r",
            "--argjson",
            "schema",
            &format!("[{schema}]"),
            "-f",
            &filter.to_string_lossy(),
        ],
        value,
    )
}

#[allow(dead_code)] // each test file uses a part of this module
/// jq -c `filter` of `input`, its output without the last newline.
pub fn jq(filter: &str, input: &str) -> String {
    jq_checked(&["-c", filter], input)
}

/// jq run with these arguments over `input`: `input` on its standard input,
/// both streams piped, and the program's answer as it came.
fn jq_spawn(args: &[&str], input: &str) -> std::process::Output {
    use std::io::Write;
    let mut child = Command::new("jq")
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[allow(dead_code)] // each test file uses a part of this module
/// jq -r `filter` of `input`, its output without the last newline.
pub fn raw(filter: &str, input: &str) -> String {
    jq_checked(&["-r", filter], input)
}

#[allow(dead_code)] // each test file uses a part of this module
/// jq with these arguments of `input`, its standard output without the last
/// newline. A panic when jq's exit status says no: a filter that failed must
/// not read on as the empty text it printed.
#[track_caller]
pub fn jq_checked(args: &[&str], input: &str) -> String {
    let out = jq_spawn(args, input);
    assert!(
        out.status.success(),
        "no jq {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .trim_end_matches('\n')
        .to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// git in `dir`, its output without the last newline. The harness runs the
/// git of the fixture workspaces; a case says `git`.
pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(GIT_BIN)
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim_end().to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The text of a file, with its path in the message when it cannot be read.
pub fn read(p: &Path) -> String {
    fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

#[allow(dead_code)] // each test file uses a part of this module
/// Every path under `dir`, sorted, as `find .` names them.
pub fn tree(dir: &Path) -> Vec<String> {
    fn walk(base: &Path, d: &Path, out: &mut Vec<String>) {
        for e in fs::read_dir(d).unwrap() {
            let p = e.unwrap().path();
            out.push(p.strip_prefix(base).unwrap().display().to_string());
            if p.is_dir() && !p.is_symlink() {
                walk(base, &p, out);
            }
        }
    }
    let mut out = vec![];
    walk(dir, dir, &mut out);
    out.sort();
    out
}

#[allow(dead_code)] // each test file uses a part of this module
/// The epoch of a time `date -d` reads.
pub fn epoch(when: &str) -> i64 {
    let out = Command::new("date")
        .args(["-u", "-d", when, "+%s"])
        .output()
        .unwrap();
    assert!(out.status.success(), "date -d {when}");
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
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
/// The JSON text at `pointer` in the JSON `text`, "null" where there is none.
#[track_caller]
pub fn json_at(text: &str, pointer: &str) -> String {
    let doc: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
    doc.pointer(pointer).unwrap_or(&Value::Null).to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The JSON `text` without the key at `pointer`, its keys in order.
#[track_caller]
pub fn json_without(text: &str, pointer: &str) -> String {
    let mut doc: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
    let (parent, key) = pointer.rsplit_once('/').unwrap();
    if let Some(Value::Object(m)) = doc.pointer_mut(parent) {
        m.remove(key);
    }
    doc.to_string()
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

#[allow(dead_code)] // each test file uses a part of this module
/// The JSON of a run's output; a panic with the output when it is none.
#[track_caller]
pub fn json_of(r: &Run) -> Value {
    serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("no JSON ({e}):\n{}", r.out))
}

#[allow(dead_code)] // each test file uses a part of this module
/// The twelve calls that are not a turn, from the shell world's loop over
/// bad words: each is refused with 64 before a container is made. The words
/// name the files of the world as `@OUT`, `@KEEP`, `@BRIEF` and `@MISSING`.
pub const NOT_A_TURN_CALLS: &[&[&str]] = &[
    &[],
    &["7"],
    &["x", "--out", "@OUT", "--keep", "@KEEP", "--brief", "@BRIEF"],
    &["7", "--out", "@OUT", "--keep", "@KEEP"],
    &["7", "--out", "@OUT", "--brief", "@BRIEF"],
    &["7", "--keep", "@KEEP", "--brief", "@BRIEF"],
    &[
        "7",
        "--out",
        "@OUT",
        "--keep",
        "@KEEP",
        "--brief",
        "@BRIEF",
        "--session",
        "abc",
    ],
    &["7", "--out", "@OUT", "--keep", "@KEEP", "--session", "abc"],
    &[
        "7", "--out", "@OUT", "--keep", "@KEEP", "--brief", "@MISSING",
    ],
    &[
        "7",
        "--out",
        "@OUT",
        "--keep",
        "@KEEP",
        "--session",
        "a b;c",
        "--answer",
        "@BRIEF",
    ],
    &[
        "7",
        "--out",
        "@OUT",
        "--keep",
        "@KEEP",
        "--brief",
        "@BRIEF",
        "--verbose",
    ],
    &[
        "7", "--out", "@OUT", "--keep", "@KEEP", "--brief", "@BRIEF", "--kind", "plan",
    ],
];

#[allow(dead_code)] // each test file uses a part of this module
/// The places a refused call is read against in the caller's own world:
/// `calls` is what the check reads (no container recorded); `work`,
/// `logs` and `out_json` are carried for the caller's own cases, as a
/// usage refusal may still leave the logs directory.
pub struct RefusedCalls {
    pub calls: PathBuf,
    pub work: PathBuf,
    pub logs: PathBuf,
    pub out_json: PathBuf,
}

#[allow(dead_code)] // each test file uses a part of this module
/// Each of `NOT_A_TURN_CALLS` with its placeholders read from `paths`, run
/// through `run` (which resets its world and runs the plan command): each
/// must end 64 and record no container call under `paths.calls`, as the
/// shell read it. `work`, `logs` and `out_json` are carried, not checked
/// here.
#[track_caller]
pub fn refused_calls(paths: &RefusedCalls, run: impl Fn(&[&str]) -> Run) {
    let t = paths
        .calls
        .parent()
        .unwrap_or_else(|| panic!("{} is not inside a directory", paths.calls.display()));
    let at = [
        ("@OUT", paths.out_json.display().to_string()),
        ("@KEEP", t.join("keep").display().to_string()),
        ("@BRIEF", t.join("brief.md").display().to_string()),
        ("@MISSING", t.join("missing.md").display().to_string()),
    ];
    for words in NOT_A_TURN_CALLS {
        let made: Vec<String> = words
            .iter()
            .map(|w| {
                at.iter()
                    .fold(String::from(*w), |s, (k, v)| s.replace(k, v))
            })
            .collect();
        let words: Vec<&str> = made.iter().map(String::as_str).collect();
        let r = run(&words);
        assert_eq!(r.rc, 64, "{words:?}: {}", r.out);
        let containers = fs::read_dir(&paths.calls)
            .map(|d| {
                d.filter_map(|e| e.ok())
                    .filter(|e| e.file_name().to_string_lossy().starts_with("docker.args."))
                    .count()
            })
            .unwrap_or(0);
        assert_eq!(containers, 0, "{words:?} made a container");
    }
}
