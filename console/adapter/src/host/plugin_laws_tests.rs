//! The ports' laws and the recorded samples over the GitHub adapter plugin
//! (#3326): the adapter host serves the plugin's component on its sockets,
//! the component's `http` import is answered from the plugin's recorded
//! GitHub exchanges, read only, and every law of `tehas_ports::laws` and
//! every sample of `console/ports/samples/github` is asked through the
//! served socket, one test per law group and one per sample file. The
//! harness is a test module of the host, beside its replay law, so it can
//! build the host's own data of a pass and still serve it over the host's
//! sockets, with nothing of the host made public for it.
//!
//! The component is not built here. `TEHAS_PLUGIN_GITHUB_WASM` names it,
//! and `TEHAS_PLUGIN_GITHUB_RECORDED` names the plugin's `tests` directory,
//! which holds `recorded/` and `replay/exchanges.json`. With no component
//! named, each test says so and passes, so the gate needs neither. With
//! one named, each test prints one `score|` line per law or sample (pass,
//! fail with what the law saw, or not run with why, and the requests the
//! component asked) and fails if any law or sample it ran failed.
//!
//! A request the recordings hold is answered with the recording; any
//! other is answered unavailable, nothing sent, and its line is kept as a
//! miss. Nothing reaches a network. The recordings cannot change, so a
//! law that moves the site between its reads (a rename, a move, a push)
//! runs with that step left out.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::num::{NonZeroU32, NonZeroU64};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use serde::Deserialize;
use tehas_adapter_api::bindings::tehas::adapter::{
    blobs as wb, http as wh, log as wl, outcome as w,
};
use tehas_adapter_api::blobs::{Files, Given};
use tehas_adapter_api::operator::{self, Unreached};
use tehas_adapter_api::sockets::Socket;
use tehas_adapter_api::Adapter;
use tehas_ports::laws::{self, Law};
use tehas_ports::*;
use wasmtime::component::{Component, HasSelf, Linker};
use wasmtime::{Engine, ResourceLimiter, Store, StoreLimits, StoreLimitsBuilder};

use crate::config::Config;
use crate::peer::Peer;

const C: Caller = Caller::new("test.plugin");

/// The variable naming the component.
const WASM: &str = "TEHAS_PLUGIN_GITHUB_WASM";
/// The variable naming the plugin's `tests` directory.
const RECORDED: &str = "TEHAS_PLUGIN_GITHUB_RECORDED";

/// The project the recordings were taken against.
const PROJECT: (&str, &str) = ("acme", "widget");

// The recordings.

/// The form of one recording, as the plugin's recorded transport reads it.
#[derive(Clone, Copy, Debug)]
enum Form {
    /// The body alone, of a 200.
    Body,
    /// Status line, headers, blank line, body.
    Http,
}

/// A request as the recordings name it: origin id, method, filled path,
/// joined query.
type Key = (String, String, String, String);

/// Every request the recordings answer, and where they are.
struct Book {
    root: Option<PathBuf>,
    known: BTreeMap<Key, (String, Form)>,
}

impl Book {
    fn open(tests: Option<PathBuf>) -> Book {
        let mut known = BTreeMap::new();
        if let Some(tests) = &tests {
            let at = tests.join("replay/exchanges.json");
            let text = fs::read_to_string(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
            let all: serde_json::Value =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
            for x in all["exchanges"].as_array().expect("an exchanges list") {
                let s = |v: &serde_json::Value| v.as_str().expect("text").to_string();
                let form = match x["form"].as_str() {
                    Some("http") => Form::Http,
                    _ => Form::Body,
                };
                known.insert(
                    (
                        s(&x["outbound"]["origin"]),
                        s(&x["outbound"]["method"]),
                        s(&x["sent"]["path"]),
                        s(&x["sent"]["query"]),
                    ),
                    (s(&x["recording"]), form),
                );
            }
        }
        Book {
            root: tests.map(|t| t.join("recorded")),
            known,
        }
    }

    /// The recording of a request: an exchange of `exchanges.json`; else
    /// a whole recording under `anonymous/` named by its path and query,
    /// as the plugin's transport names them; else an issue of the
    /// project, as the factory's runner read `issue-<n>/`.
    fn find(&self, key: &Key) -> Option<(PathBuf, Form)> {
        let root = self.root.as_ref()?;
        if let Some((file, form)) = self.known.get(key) {
            return Some((root.join(file), *form));
        }
        let (origin, method, path, query) = key;
        if origin != "api" || method != "GET" {
            return None;
        }
        let whole = if query.is_empty() {
            path.trim_start_matches('/').to_string()
        } else {
            format!("{}?{query}", path.trim_start_matches('/'))
        };
        let named: String = whole
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let anonymous = root.join("anonymous").join(&named);
        if anonymous.is_file() {
            return Some((anonymous, Form::Http));
        }
        let issues = format!("/repos/{}/{}/issues/", PROJECT.0, PROJECT.1);
        let rest = path.strip_prefix(&issues)?;
        let (n, file) = match rest.split_once('/') {
            None if query.is_empty() => (rest, "issue.json"),
            Some((n, "events")) if query == "per_page=100" => (n, "events.json"),
            _ => return None,
        };
        let at = root.join(format!("issue-{n}")).join(file);
        at.is_file().then_some((at, Form::Body))
    }
}

/// The answer a recording holds.
fn answer_of(at: &Path, form: Form) -> wh::Answer {
    let bytes = fs::read(at).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
    match form {
        Form::Body => wh::Answer {
            status: 200,
            headers: Vec::new(),
            body: bytes,
        },
        Form::Http => {
            let split = bytes
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .unwrap_or(bytes.len());
            let head = String::from_utf8_lossy(&bytes[..split]).to_string();
            let mut lines = head.split("\r\n");
            let status = lines
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .and_then(|s| s.parse().ok())
                .unwrap_or(0);
            let headers = lines
                .filter_map(|l| l.split_once(':'))
                .map(|(n, v)| (n.trim().to_ascii_lowercase(), v.trim().to_string()))
                .collect();
            wh::Answer {
                status,
                headers,
                body: bytes.get(split + 4..).unwrap_or_default().to_vec(),
            }
        }
    }
}

// The replaying host.

/// What the replay shares with the test: the instance it fills in, and
/// each request it was asked, as a line.
#[derive(Clone)]
struct Shared {
    book: Arc<Book>,
    instance: Arc<Mutex<(String, String)>>,
    asked: Arc<Mutex<Vec<String>>>,
}

/// The store's data of one pass: the replay in place of the host's gate.
struct Replay {
    shared: Shared,
    files: Files,
    limits: StoreLimits,
    end: Option<At>,
    made: bool,
}

impl Replay {
    /// The filled path, or why it cannot be filled.
    fn fill(&self, req: &wh::Outbound) -> Result<String, String> {
        let (owner, repo) = self
            .shared
            .instance
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone();
        let mut parts = Vec::new();
        for part in req.path.split('/') {
            let Some(name) = part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) else {
                parts.push(part.to_string());
                continue;
            };
            parts.push(match name {
                "owner" => owner.clone(),
                "repo" => repo.clone(),
                _ => req
                    .args
                    .iter()
                    .find(|(k, _)| k == name)
                    .map(|(_, v)| v.clone())
                    .ok_or_else(|| format!("{{{name}}} of {} is not filled", req.path))?,
            });
        }
        Ok(parts.join("/"))
    }
}

impl wh::Host for Replay {
    fn request(&mut self, req: wh::Outbound) -> Result<wh::Answer, wh::Error> {
        self.made = true;
        let query = req
            .query
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("&");
        let (line, found) = match self.fill(&req) {
            Err(why) => (format!("miss {} {} {why}", req.method, req.origin), None),
            Ok(path) => {
                let shown = if query.is_empty() {
                    path.clone()
                } else {
                    format!("{path}?{query}")
                };
                let body = if req.body.is_some() { " (body)" } else { "" };
                let key = (req.origin.clone(), req.method.clone(), path, query);
                match self.shared.book.find(&key) {
                    Some(found) if req.body.is_none() => (
                        format!("hit {} {} {shown}", req.method, req.origin),
                        Some(found),
                    ),
                    _ => (
                        format!("miss {} {} {shown}{body}", req.method, req.origin),
                        None,
                    ),
                }
            }
        };
        self.shared
            .asked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(line);
        match found {
            Some((at, form)) => Ok(answer_of(&at, form)),
            None => Err(wh::Error::Unavailable(w::Sent::No)),
        }
    }
}

impl wb::Host for Replay {
    fn read(&mut self, file: w::Sum, at: u32, len: u32) -> Result<Vec<u8>, w::Outcome> {
        wb::Host::read(&mut self.files, file, at, len)
    }
}

impl wl::Host for Replay {
    fn log(&mut self, line: String) {
        eprintln!("adapter: {line}");
    }
}

impl Given for Replay {
    fn files(&mut self) -> &mut Files {
        &mut self.files
    }

    fn bounded(&mut self, end: At, _call: Option<(&str, &dyn Fn(&str) -> Option<Vec<String>>)>) {
        self.end = Some(end);
        self.made = false;
    }

    fn made_request(&self) -> bool {
        self.made
    }

    fn ends_by(&self) -> Option<At> {
        self.end
    }
}

impl AsMut<dyn ResourceLimiter> for Replay {
    fn as_mut(&mut self) -> &mut (dyn ResourceLimiter + 'static) {
        &mut self.limits
    }
}

// The served host.

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A socket directory, removed with the host; short, for the kernel's
/// limit on a socket's path.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn temp() -> Temp {
    let tmp = std::env::temp_dir();
    let root = if tmp.as_os_str().len() + 40 < 107 {
        tmp
    } else {
        PathBuf::from("/tmp")
    };
    let dir = root.join(format!(
        "pg-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .expect("a temporary directory");
    Temp(dir)
}

/// The adapter host serving the plugin's component, and the caller's site
/// of the console's socket over it.
struct Served {
    _dir: Temp,
    site: Arc<dyn Site>,
    shared: Shared,
}

/// The engine, with its epoch ticker, the component and the linker of the
/// world's imports: compiled once for every test of the run.
type Compiled = (Engine, Arc<Component>, Arc<Linker<Replay>>);

fn compiled(wasm: &std::ffi::OsStr) -> &'static Compiled {
    static ONCE: OnceLock<Compiled> = OnceLock::new();
    ONCE.get_or_init(|| {
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        config.epoch_interruption(true);
        let engine = Engine::new(&config).expect("the engine starts");
        let tick = engine.clone();
        std::thread::spawn(move || loop {
            tick.increment_epoch();
            std::thread::sleep(tehas_adapter_api::shim::TICK);
        });
        let bytes = fs::read(wasm).expect("the component reads");
        let component = Component::new(&engine, bytes).expect("the component compiles");
        let mut linker = Linker::new(&engine);
        wh::add_to_linker::<_, HasSelf<_>>(&mut linker, |d| d).expect("http links");
        wb::add_to_linker::<_, HasSelf<_>>(&mut linker, |d| d).expect("blobs link");
        wl::add_to_linker::<_, HasSelf<_>>(&mut linker, |d| d).expect("log links");
        (engine, Arc::new(component), Arc::new(linker))
    })
}

impl Served {
    /// The host, or `None` with no component named.
    fn start() -> Option<Served> {
        let Some(wasm) = std::env::var_os(WASM) else {
            eprintln!("skipped: {WASM} names no component");
            return None;
        };
        let tests = std::env::var_os(RECORDED).map(PathBuf::from);
        if tests.is_none() {
            eprintln!("{RECORDED} is not set: the replay answers no request");
        }
        let (engine, component, linker) = compiled(&wasm).clone();
        let shared = Shared {
            book: Arc::new(Book::open(tests)),
            instance: Arc::new(Mutex::new((PROJECT.0.into(), PROJECT.1.into()))),
            asked: Arc::new(Mutex::new(Vec::new())),
        };
        let dir = temp();
        let cfg = Config {
            id: "plugin".to_string(),
            sock_dir: dir.0.clone(),
            component: PathBuf::from(&wasm),
            run: dir.0.clone(),
            peer: Peer {
                login_uid: rustix::process::getuid().as_raw(),
                login_name: "tehas-user".to_string(),
                group: "tehas-plugin".to_string(),
                group_gid: fs::metadata(&dir.0).expect("the directory").gid(),
            },
            group_text: String::new(),
            repo: Some(format!("{}/{}", PROJECT.0, PROJECT.1)),
        };
        let made = shared.clone();
        let _threads = super::bind_and_serve_with(&cfg, move |_: &_| {
            let data = Replay {
                shared: made.clone(),
                files: Files::default(),
                limits: StoreLimitsBuilder::new().build(),
                end: None,
                made: false,
            };
            let store = Store::new(&engine, data);
            match Adapter::new(store, &component, &linker, Arc::new(SameItem), None) {
                Ok(adapter) => Arc::new(adapter) as Arc<dyn Site>,
                Err(why) => Arc::new(Unreached {
                    why: format!("the component does not answer: {why}"),
                }) as Arc<dyn Site>,
            }
        })
        .expect("the sockets bind");
        let site = operator::site_at(&dir.0, Socket::Console, Ok(None));
        Some(Served {
            _dir: dir,
            site,
            shared,
        })
    }

    fn at(&self, owner: &str, repo: &str) {
        *self
            .shared
            .instance
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = (owner.to_string(), repo.to_string());
    }

    fn asked(&self) -> usize {
        self.shared
            .asked
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .len()
    }

    fn asked_since(&self, from: usize) -> Vec<String> {
        self.shared.asked.lock().unwrap_or_else(|p| p.into_inner())[from..].to_vec()
    }
}

// The score.

/// One law's or sample's line.
struct Score<'a> {
    group: &'static str,
    host: &'a Served,
    failed: Vec<String>,
}

impl<'a> Score<'a> {
    fn new(group: &'static str, host: &'a Served) -> Self {
        Score {
            group,
            host,
            failed: Vec::new(),
        }
    }

    fn line(&mut self, name: &str, verdict: &str, what: &str, from: usize) {
        let asked = self.host.asked_since(from);
        let mut line = format!("score|{}|{name}|{verdict}|{what}|", self.group);
        let _ = write!(line, "asked {}", asked.len());
        for a in &asked {
            let _ = write!(line, "; {a}");
        }
        // A fresh line: under `--nocapture` the harness may hold an open
        // status line here, and a score must start on a line of its own.
        eprintln!("\n{line}");
        if verdict == "fail" {
            self.failed.push(format!("{name}: {what}"));
        }
    }

    /// Run one law and keep its line.
    fn law(&mut self, name: &str, run: impl FnOnce() -> Law) {
        let from = self.host.asked();
        match run() {
            Ok(()) => self.line(name, "pass", "", from),
            Err(e) => {
                let what = format!("{}: {}", e.law, e.what).replace('\n', " ");
                self.line(name, "fail", &what, from);
            }
        }
    }

    /// A law this harness cannot run, and why.
    fn not_run(&mut self, name: &str, why: &str) {
        let from = self.host.asked();
        self.line(name, "not run", why, from);
    }

    /// A sample: the answer of its call through the socket against the sample's.
    fn sample<T: PartialEq + std::fmt::Debug>(
        &mut self,
        name: &str,
        run: impl FnOnce() -> Got<T>,
        want: &Got<T>,
    ) {
        let from = self.host.asked();
        let got = run();
        if got == *want {
            self.line(name, "pass", "", from);
        } else {
            let got = format!("{got:?}");
            let got: String = got.chars().take(300).collect();
            self.line(name, "fail", &format!("got {got}"), from);
        }
    }

    fn end(self) {
        assert!(
            self.failed.is_empty(),
            "{}: {} failed:\n{}",
            self.group,
            self.failed.len(),
            self.failed.join("\n")
        );
    }
}

// The fixtures, named from the recorded project where it has the item.

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

fn b(n: u32) -> Bound {
    Bound::new(n).unwrap()
}

fn n32(n: u32) -> NonZeroU32 {
    NonZeroU32::new(n).unwrap()
}

fn k(n: u64) -> TicketKey {
    TicketKey::Number(NonZeroU64::new(n).unwrap())
}

fn bp(n: u64) -> BlueprintNo {
    BlueprintNo::new(n).unwrap()
}

fn cn(n: u64) -> ChangeNo {
    ChangeNo::new(n).unwrap()
}

fn branch(name: &str) -> Branch {
    Branch::new(name).unwrap()
}

fn tag(name: &str) -> TagName {
    TagName::new(name).unwrap()
}

fn commit(hex: &str) -> CommitId {
    CommitId::new(hex).unwrap()
}

/// The commit the recorded checks sample names: `e1` twenty times.
fn head() -> CommitId {
    commit(&"e1".repeat(20))
}

/// The handle `$open` makes, or the law broken by its refusal.
macro_rules! open {
    ($law:literal, $open:expr) => {
        match $open {
            Ok(h) => h,
            Err(o) => {
                return Err(laws::Broken {
                    law: $law.to_string(),
                    what: format!("the handle did not open: {}", o.line()),
                })
            }
        }
    };
}

/// The files a caller holds, by sum.
struct Held(Vec<(Sum, Vec<u8>)>);

impl Blobs for Held {
    fn open(&self, sum: &Sum) -> Option<Box<dyn std::io::Read + '_>> {
        self.0
            .iter()
            .find(|(s, _)| s == sum)
            .map(|(_, b)| Box::new(&b[..]) as Box<dyn std::io::Read>)
    }
}

fn sum(hex: &str, len: u64) -> Sum {
    Sum {
        sha256: Sha256::new(hex).unwrap(),
        len,
    }
}

/// The file `VERSION` holding `2.0.0\n`, under its true sum.
fn version_file() -> (Held, Vec<(RepoPath, Sum)>) {
    let s = sum(
        "c28fcca53637bc88e124af1725df13cb98c69dedefd62fb3cdbe1cdb6b760624",
        6,
    );
    (
        Held(vec![(s.clone(), b"2.0.0\n".to_vec())]),
        vec![(RepoPath::new("VERSION").unwrap(), s)],
    )
}

fn proposal(name: &str, files: &[(RepoPath, Sum)]) -> Proposal {
    Proposal {
        base: head(),
        branch: branch(name),
        files: files.to_vec(),
        message: format!("Propose {name}"),
        change: NewChange {
            head: branch(name),
            base: branch("main"),
            title: format!("Propose {name}"),
            body: Body::Text("A proposal.".into()),
            draft: false,
            closes: vec![],
        },
        takeover: Takeover::Never,
    }
}

fn release() -> NewRelease {
    NewRelease {
        tag: tag("v1.0.0"),
        title: "1.0.0".into(),
        notes: Body::Text("notes".into()),
        draft: true,
        prerelease: false,
    }
}

/// The recorded tickets of the project.
fn keys() -> Vec<TicketKey> {
    [7, 8, 17, 19, 20, 21, 25, 27].into_iter().map(k).collect()
}

/// Why the laws that need the host's wiring do not run over a socket.
const NO_TOKENS: &str = "(d) the token store, keyring and mint are the host's; the socket serves no TokenLog and the world mints nothing (10.5)";
const NO_WIRING: &str = "(d) the law wires the site to a ledger and a sink; the adapter host keeps neither for a component";
const NO_LEDGER: &str = "(d) the law's subject is the core's Ledger, which no adapter serves";

// One test per law group.

#[test]
fn tickets_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("tickets", &host);
    let t = || s.tickets(&full(), C);
    let tw = || s.ticket_writes(&full(), C);
    score.law("recent_is_newest_updated_first", || {
        let mut h = open!("tickets", t());
        laws::tickets::recent_is_newest_updated_first(h.as_mut(), &Filter::default(), n32(2), b(50))
    });
    score.law("recently_closed_is_newest_updated_first", || {
        let mut h = open!("tickets", t());
        laws::tickets::recently_closed_is_newest_updated_first(h.as_mut(), n32(2), b(50))
    });
    score.law("count_is_the_lists_length", || {
        let mut h = open!("tickets", t());
        laws::tickets::count_is_the_lists_length(h.as_mut(), &[Filter::default()], b(50))
    });
    score.law("a_count_it_cannot_express_is_refused", || {
        let mut h = open!("tickets", t());
        let any = Filter {
            carrying_any: vec![Mark::Epic, Mark::State(State::Running)],
            ..Filter::default()
        };
        laws::tickets::a_count_it_cannot_express_is_refused(h.as_mut(), &any)
    });
    score.law("a_ticket_names_its_target_as_targets_does", || {
        let mut h = open!("tickets", t());
        laws::tickets::a_ticket_names_its_target_as_targets_does(h.as_mut(), &k(7), b(50))
    });
    score.law("carrying_any_takes_any_of_the_marks", || {
        let mut h = open!("tickets", t());
        laws::tickets::carrying_any_takes_any_of_the_marks(
            h.as_mut(),
            &[Mark::Epic, Mark::State(State::Running)],
            b(50),
        )
    });
    score.law("a_mark_event_names_the_marks_id", || {
        let mut h = open!("tickets", tw());
        laws::tickets::a_mark_event_names_the_marks_id(
            h.as_mut(),
            &k(7),
            &Mark::State(State::Question),
            b(50),
        )
    });
    score.law(
        "a_renamed_mark_keeps_its_id (no rename: recordings)",
        || {
            let mut h = open!("tickets", tw());
            laws::tickets::a_renamed_mark_keeps_its_id(
                h.as_mut(),
                &k(7),
                &Mark::Project(MarkName::new("bug").unwrap()),
                &Mark::Project(MarkName::new("defect").unwrap()),
                b(50),
                &mut || {},
            )
        },
    );
    score.law("a_parent_holds_its_parts", || {
        let mut h = open!("tickets", t());
        laws::tickets::a_parent_holds_its_parts(h.as_mut(), &keys())
    });
    score.law("a_stable_id_survives_a_move (no move: recordings)", || {
        let mut h = open!("tickets", t());
        laws::tickets::a_stable_id_survives_a_move(h.as_mut(), &k(7), &mut |k| k.clone())
    });
    score.law("stable_ids_are_each_ones", || {
        let mut h = open!("tickets", t());
        laws::tickets::stable_ids_are_each_ones(h.as_mut(), &keys())
    });
    score.law("every_digest_answers_parent_or_refuses", || {
        let mut h = open!("tickets", t());
        laws::tickets::every_digest_answers_parent_or_refuses(
            h.as_mut(),
            &keys(),
            At::new(0),
            b(100),
        )
    });
    score.law("every_label_is_in_labels_in_order", || {
        let mut h = open!("tickets", t());
        let held = [(
            k(27),
            vec!["bug".into(), "tehas:shipped".into(), "not a label?".into()],
        )];
        laws::tickets::every_label_is_in_labels_in_order(h.as_mut(), &held, b(50))
    });
    score.law("kinds_hold_no_unknown", || {
        let mut h = open!("tickets", t());
        laws::tickets::kinds_hold_no_unknown(h.as_mut())
    });
    score.law("several_carries_each_closer", || {
        let mut h = open!("tickets", t());
        laws::tickets::several_carries_each_closer(h.as_mut(), &keys())
    });
    score.law("several_lists_merged_as_closed_since", || {
        let mut h = open!("tickets", t());
        laws::tickets::several_lists_merged_as_closed_since(h.as_mut(), &keys(), b(10))
    });
    score.law("removing_an_absent_mark_is_done", || {
        let mut h = open!("tickets", tw());
        laws::tickets::removing_an_absent_mark_is_done(
            h.as_mut(),
            &k(7),
            &Mark::State(State::Question),
        )
    });
    score.law("closing_a_closed_ticket_is_done", || {
        let mut h = open!("tickets", tw());
        laws::tickets::closing_a_closed_ticket_is_done(h.as_mut(), &k(27), &CloseReason::NotPlanned)
    });
    score.law("a_part_of_another_parent_is_refused", || {
        let mut h = open!("tickets", tw());
        laws::tickets::a_part_of_another_parent_is_refused(h.as_mut(), &k(7), &k(8), &k(17))
    });
    score.law("an_account_that_cannot_be_assigned_is_refused", || {
        let mut h = open!("tickets", tw());
        laws::tickets::an_account_that_cannot_be_assigned_is_refused(
            h.as_mut(),
            &k(7),
            &AccountId::new("id-mallory"),
        )
    });
    score.end();
}

#[test]
fn writes_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("writes", &host);
    score.law("a_write_is_idempotent_by_its_inputs", || {
        let mut writer = Writer {
            tickets: open!("writes", s.ticket_writes(&full(), C)),
            blueprints: open!("writes", s.blueprint_writes(&full(), C)),
            code_host: open!("writes", s.code_host_writes(&full(), C)),
        };
        let mut t = open!("writes", s.tickets(&full(), C));
        laws::writes::a_write_is_idempotent_by_its_inputs(
            &mut writer,
            &Write::Prepare,
            &NoBlobs,
            || t.marks(ALL_MAX),
        )
    });
    score.end();
}

#[test]
fn code_host_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("code_host", &host);
    let c = || s.code_host(&full(), C);
    let cw = || s.code_host_writes(&full(), C);
    let at = head();
    host.at("tehas-app", "tehas-rec-releases");
    score.law("recent_tags_and_releases_are_newest_first", || {
        let mut h = open!("code_host", c());
        laws::code_host::recent_tags_and_releases_are_newest_first(
            h.as_mut(),
            n32(2),
            b(50),
            &tag("v1.1.0"),
        )
    });
    score.law("the_marked_release_is_the_latest", || {
        let mut h = open!("code_host", c());
        laws::code_host::the_marked_release_is_the_latest(h.as_mut(), &tag("v1.1.0"))
    });
    score.law("a_release_gives_its_notes", || {
        let mut h = open!("code_host", cw());
        laws::code_host::a_release_gives_its_notes(h.as_mut(), &tag("v1.1.0"), &tag("v1.0.0"))
    });
    host.at(PROJECT.0, PROJECT.1);
    score.law("the_sites_way_merges_and_an_unknown_one_is_refused", || {
        let mut h = open!("code_host", cw());
        laws::code_host::the_sites_way_merges_and_an_unknown_one_is_refused(h.as_mut(), cn(20), &at)
    });
    score.law("checks_hold_the_newest_run_of_each_app_and_name", || {
        let mut h = open!("code_host", c());
        laws::code_host::checks_hold_the_newest_run_of_each_app_and_name(
            h.as_mut(),
            &at,
            "build",
            &CheckStatus::Done(Conclusion::Passed),
        )
    });
    score.law("two_apps_runs_of_one_name_are_both_held", || {
        let mut h = open!("code_host", c());
        laws::code_host::two_apps_runs_of_one_name_are_both_held(h.as_mut(), &at, "build")
    });
    score.law("two_suites_runs_of_one_name_are_both_held", || {
        let mut h = open!("code_host", c());
        laws::code_host::two_suites_runs_of_one_name_are_both_held(h.as_mut(), &at, "test")
    });
    score.law("a_failed_status_beside_a_passing_run_fails", || {
        let mut h = open!("code_host", c());
        laws::code_host::a_failed_status_beside_a_passing_run_fails(
            h.as_mut(),
            &at,
            "build",
            "deploy",
        )
    });
    score.law("branch_checks_are_the_branch_then_its_checks", || {
        let mut h = open!("code_host", c());
        laws::code_host::branch_checks_are_the_branch_then_its_checks(
            h.as_mut(),
            &branch("main"),
            &branch("gone/branch"),
            "build",
        )
    });
    score.law("a_change_gives_its_reviews_and_notes", || {
        let mut h = open!("code_host", c());
        let when = At::new(1_767_225_600);
        laws::code_host::a_change_gives_its_reviews_and_notes(
            h.as_mut(),
            cn(21),
            &[(11, "alice", when, "looks well done")],
            &[(21, "alice", when, "use the port here", "src/main.rs", 7)],
        )
    });
    score.law("a_change_without_reviews_gives_none", || {
        let mut h = open!("code_host", c());
        laws::code_host::a_change_without_reviews_gives_none(h.as_mut(), cn(23))
    });
    score.law("conversation_is_the_changes_conversation", || {
        let mut h = open!("code_host", c());
        laws::code_host::conversation_is_the_changes_conversation(h.as_mut(), cn(21))
    });
    score.law("may_write_never_guesses_a_name_it_does_not_know", || {
        let mut h = open!("code_host", c());
        laws::code_host::may_write_never_guesses_a_name_it_does_not_know(
            h.as_mut(),
            &Login::new("alice"),
            &Login::new("nobody-here"),
        )
    });
    score.law("carrying_takes_changes_with_every_mark", || {
        let mut h = open!("code_host", c());
        laws::code_host::carrying_takes_changes_with_every_mark(
            h.as_mut(),
            &[Mark::State(State::Refreshing)],
        )
    });
    score.law("updated_is_at_or_after_every_time", || {
        let mut h = open!("code_host", c());
        laws::code_host::updated_is_at_or_after_every_time(h.as_mut())
    });
    score.law("a_change_gives_its_base_and_what_its_text_closes", || {
        let mut h = open!("code_host", c());
        laws::code_host::a_change_gives_its_base_and_what_its_text_closes(
            h.as_mut(),
            cn(21),
            &at,
            &[Ref::Here(bp(8))],
        )
    });
    score.law(
        "merge_at_a_moved_head_is_a_conflict (no push: recordings)",
        || {
            let mut h = open!("code_host", cw());
            laws::code_host::merge_at_a_moved_head_is_a_conflict(h.as_mut(), cn(20), &mut |_| {})
        },
    );
    score.law("merge_at_the_proposed_head (no push: recordings)", || {
        let mut h = open!("code_host", cw());
        let (blobs, files) = version_file();
        laws::code_host::merge_at_the_proposed_head(
            h.as_mut(),
            &proposal("bump-1", &files),
            &proposal("bump-2", &files),
            &blobs,
            &mut |_| {},
        )
    });
    score.law("a_closed_proposal_opens_anew", || {
        let mut h = open!("code_host", cw());
        let (blobs, files) = version_file();
        laws::code_host::a_closed_proposal_opens_anew(
            h.as_mut(),
            &proposal("bump-3", &files),
            &blobs,
        )
    });
    score.law("takeover_by_shape (no branch left: recordings)", || {
        let mut h = open!("code_host", cw());
        let (blobs, files) = version_file();
        let mut n = 0;
        laws::code_host::takeover_by_shape(h.as_mut(), &files, &blobs, &mut |_| {
            n += 1;
            laws::code_host::Leftover {
                branch: branch(&format!("left-{n}")),
                base: head(),
                into: branch("main"),
            }
        })
    });
    score.end();
}

#[test]
fn lists_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("lists", &host);
    score.law("past_the_bound_is_unread", || {
        let mut h = open!("lists", s.tickets(&full(), C));
        laws::lists::past_the_bound_is_unread(|bound| h.list(&Filter::default(), bound), 3)
    });
    score.law("last_n_is_never_cut", || {
        let mut h = open!("lists", s.tickets(&full(), C));
        laws::lists::last_n_is_never_cut(|win| h.history(&k(7), win, None), 5)
    });
    score.law("more_is_exact", || {
        let mut h = open!("lists", s.tickets(&full(), C));
        laws::lists::more_is_exact(|win| h.history(&k(7), win, None), 5)
    });
    score.end();
}

#[test]
fn board_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("board", &host);
    score.law("as_blockers_name_each_number", || {
        let mut h = open!("board", s.board(&full(), C));
        let n = |x| NonZeroU64::new(x).unwrap();
        let ticket = |x: u64, st| Ok(Blocker::new(Ref::Here(Item::Ticket(k(x))), st));
        let change = |x: u64, st| Ok(Blocker::new(Ref::Here(Item::Change(cn(x))), st));
        laws::board::as_blockers_name_each_number(
            h.as_mut(),
            &[
                (n(7), ticket(7, BlockerState::Open)),
                (n(27), ticket(27, BlockerState::Closed)),
                (n(21), change(21, BlockerState::Merged)),
            ],
        )
    });
    score.law("one_item_fails_alone", || {
        let mut h = open!("board", s.board(&full(), C));
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        ask.history = Some(Window::Whole(b(3)));
        laws::board::one_item_fails_alone(h.as_mut(), &ask, b(50), &k(7))
    });
    score.law("a_window_per_kind_cuts_no_other", || {
        let mut h = open!("board", s.board(&full(), C));
        let mut t = open!("board", s.tickets(&full(), C));
        let mut ask = BoardAsk::new(Depth::Cut { notes: 0 });
        ask.history = Some(Window::Last(n32(2)));
        ask.history_by_kind = vec![
            (HappenedKind::Marked, Window::Whole(b(50))),
            (HappenedKind::Unmarked, Window::Last(n32(1))),
        ];
        laws::board::a_window_per_kind_cuts_no_other(h.as_mut(), t.as_mut(), &k(7), &ask)
    });
    score.end();
}

#[test]
fn history_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("history", &host);
    score.law("oldest_first", || {
        let mut h = open!("history", s.tickets(&full(), C));
        laws::history::oldest_first(h.as_mut(), &k(7))
    });
    score.end();
}

#[test]
fn blueprints_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("blueprints", &host);
    let bl = || s.blueprints(&full(), C);
    let bw = || s.blueprint_writes(&full(), C);
    score.law("attachments_in_a_text_are_the_blueprints", || {
        let mut h = open!("blueprints", bl());
        laws::blueprints::attachments_in_a_text_are_the_blueprints(h.as_mut(), bp(7))
    });
    score.law("an_authors_relation_is_given", || {
        let mut h = open!("blueprints", bl());
        let mut c = open!("blueprints", s.code_host(&full(), C));
        laws::blueprints::an_authors_relation_is_given(
            h.as_mut(),
            bp(7),
            c.as_mut(),
            cn(21),
            Relation::Collaborator,
        )
    });
    score.law("a_changes_number_is_no_blueprint", || {
        let mut h = open!("blueprints", bl());
        laws::blueprints::a_changes_number_is_no_blueprint(h.as_mut(), bp(21))
    });
    score.law("several_edits_are_each_ones", || {
        let mut h = open!("blueprints", bl());
        laws::blueprints::several_edits_are_each_ones(
            h.as_mut(),
            &[bp(7), bp(8), bp(9999), bp(7)],
            &[CommentId::new("no-such-comment")],
            ALL_MAX,
        )
    });
    score.law("an_attachment_has_a_link_and_a_pasted_one_no_name", || {
        let mut h = open!("blueprints", bl());
        laws::blueprints::an_attachment_has_a_link_and_a_pasted_one_no_name(
            h.as_mut(),
            bp(7),
            &["plan.pdf"],
            1,
        )
    });
    score.law("only_its_own_comment_is_edited", || {
        let mut h = open!("blueprints", bw());
        let mut other = open!(
            "blueprints",
            s.blueprint_writes(&Actor::Ours(Scope::Agent), C)
        );
        laws::blueprints::only_its_own_comment_is_edited(
            h.as_mut(),
            other.as_mut(),
            bp(7),
            &CommentId::new("ours"),
            &[CommentId::new("theirs")],
        )
    });
    score.law("an_edit_moves_the_revision", || {
        let mut h = open!("blueprints", bw());
        laws::blueprints::an_edit_moves_the_revision(h.as_mut(), bp(7))
    });
    score.end();
}

#[test]
fn cites_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("cites", &host);
    score.law("a_link_is_the_items_own", || {
        let mut t = open!("cites", s.tickets(&full(), C));
        let mut bl = open!("cites", s.blueprints(&full(), C));
        let mut c = open!("cites", s.code_host(&full(), C));
        laws::cites::a_link_is_the_items_own(
            t.as_mut(),
            &k(7),
            bl.as_mut(),
            bp(8),
            c.as_mut(),
            cn(21),
            Ref::Elsewhere {
                project: ProjectName::new("acme/docs"),
                item: ItemName::new("acme/docs 3"),
            },
        )
    });
    score.end();
}

#[test]
fn marks_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("marks", &host);
    let ours = [Mark::Project(MarkName::new("bug").unwrap())];
    score.law("prepare_one_makes_the_mark_held", || {
        let mut h = open!("marks", s.ticket_writes(&full(), C));
        laws::marks::prepare_one_makes_the_mark_held(h.as_mut(), &Mark::State(State::Escalated))
    });
    score.law("every_mark_names_a_word", || {
        laws::marks::every_mark_names_a_word(s, &ours)
    });
    for m in laws::marks::factory_marks().iter().chain(&ours) {
        score.law(
            &format!("a_cited_mark_reads_back_as_its_name {m:?}"),
            || {
                let mut h = open!("marks", s.blueprint_writes(&full(), C));
                laws::marks::a_cited_mark_reads_back_as_its_name(s, h.as_mut(), bp(7), m)
            },
        );
    }
    score.end();
}

#[test]
fn delta_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("delta", &host);
    score.law("a_change_comment_is_in_the_change_delta", || {
        let mut h = open!("delta", s.code_host_writes(&full(), C));
        let mut t = open!("delta", s.tickets(&full(), C));
        let mut bl = open!("delta", s.blueprints(&full(), C));
        laws::delta::a_change_comment_is_in_the_change_delta(
            h.as_mut(),
            t.as_mut(),
            bl.as_mut(),
            cn(21),
        )
    });
    score.law("tickets_page_on", || {
        let mut h = open!("delta", s.tickets(&full(), C));
        laws::delta::tickets_page_on(h.as_mut(), None, b(1))
    });
    score.law("blueprints_page_on", || {
        let mut h = open!("delta", s.blueprints(&full(), C));
        laws::delta::blueprints_page_on(h.as_mut(), None, b(1))
    });
    score.law("changes_page_on", || {
        let mut h = open!("delta", s.code_host(&full(), C));
        laws::delta::changes_page_on(h.as_mut(), None, b(1))
    });
    score.end();
}

#[test]
fn search_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("search", &host);
    score.law("first_n_by_relevance", || {
        let mut h = open!("search", s.blueprints(&full(), C));
        laws::search::first_n_by_relevance(|n| h.search("alpha", Within::Titles, None, n), 3)
    });
    score.law("titles_only_matches_titles", || {
        let mut h = open!("search", s.blueprints(&full(), C));
        laws::search::titles_only_matches_titles(
            |within| h.search("alpha", within, None, n32(50)),
            |hit: &BlueprintHit| hit.title.as_str(),
            "alpha",
        )
    });
    score.law("words_never_widen", || {
        let mut h = open!("search", s.tickets(&full(), C));
        laws::search::words_never_widen(
            |words, within| h.search(words, within, None, n32(50)),
            |d: &TicketDigest| d.title.as_str(),
            |d: &TicketDigest| d.title.clone(),
            &["alpha", "alpha docs"],
        )
    });
    score.end();
}

#[test]
fn markers_laws() {
    use laws::markers::{self as m, Text};
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("markers", &host);
    let kind = MarkerKind::Blocked;
    macro_rules! body {
        ($name:literal, |$at:ident| $law:expr) => {
            score.law($name, || {
                let mut h = open!("markers", s.blueprints(&full(), C));
                let $at = Text::Body(h.as_mut(), bp(7));
                $law
            });
        };
    }
    body!("a_quoted_marker_is_no_marker", |at| {
        m::a_quoted_marker_is_no_marker(at)
    });
    body!("a_bad_field_is_unreadable", |at| {
        m::a_bad_field_is_unreadable(at, &kind)
    });
    body!("leading_zeros_are_unreadable", |at| {
        m::leading_zeros_are_unreadable(at, &kind)
    });
    body!("a_list_over_its_limit_is_unreadable", |at| {
        m::a_list_over_its_limit_is_unreadable(at)
    });
    body!("a_bare_marker_is_bare", |at| m::a_bare_marker_is_bare(
        at, &kind, None
    ));
    body!("words_without_a_field_are_prose", |at| {
        m::words_without_a_field_are_prose(at)
    });
    // The ports' own order for this law, which the plugin's blueprint 7
    // text answers with: an unreadable blocked marker, a good one,
    // another unreadable, then the hold cleared. The old fixture named
    // only the hold cleared, an order with no marker on each side of a
    // good one, which fails the law before it reads.
    let order = vec![
        Marker::Unreadable {
            kind: MarkerKind::Blocked,
        },
        Marker::Blocked {
            by: vec![Ref::Here(k(1))],
        },
        Marker::Unreadable {
            kind: MarkerKind::Blocked,
        },
        Marker::HoldCleared,
    ];
    body!("markers_keep_their_order", |at| {
        m::markers_keep_their_order(at, &order)
    });
    body!("another_items_marker_does_not_read", |at| {
        m::another_items_marker_does_not_read(at, &kind)
    });
    body!("a_block_without_its_close_is_unreadable", |at| {
        m::a_block_without_its_close_is_unreadable(at, &kind)
    });
    score.law("a_cited_marker_is_no_marker", || {
        let mut h = open!("markers", s.blueprint_writes(&full(), C));
        let marker = Marker::HoldCleared;
        let typed = tehas_ports::fake::marker_text(&marker);
        m::a_cited_marker_is_no_marker(h.as_mut(), bp(7), &marker, &typed)
    });
    score.law("an_unreadable_marker_is_kept", || {
        let mut h = open!("markers", s.blueprint_writes(&full(), C));
        m::an_unreadable_marker_is_kept(h.as_mut(), bp(7))
    });
    score.end();
}

#[test]
fn scopes_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("scopes", &host);
    let by = |scope| Actor::Ours(scope);
    let head = head();
    score.law("an_agent_makes_no_file_write_and_no_push", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::Agent), C));
        let (blobs, files) = version_file();
        laws::scopes::an_agent_makes_no_file_write_and_no_push(
            h.as_mut(),
            &proposal("agent-bump", &files),
            &blobs,
        )
    });
    score.law("an_agent_merges_tags_and_releases_nothing", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::Agent), C));
        laws::scopes::an_agent_merges_tags_and_releases_nothing(
            h.as_mut(),
            cn(20),
            &head,
            &tag("v2.0.0"),
            &release(),
        )
    });
    score.law("a_cycle_merges_tags_and_releases_nothing", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::Cycle), C));
        laws::scopes::a_cycle_merges_tags_and_releases_nothing(
            h.as_mut(),
            cn(20),
            &head,
            &tag("v2.0.0"),
            &release(),
        )
    });
    score.law("a_cycle_marks_closes_and_uploads_nothing", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::Cycle), C));
        let status = Status {
            name: "tehas/verify".into(),
            state: StatusState::Passed,
            about: "the gate passed".into(),
            link: None,
        };
        let abc = sum(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            3,
        );
        let files = Held(vec![(abc.clone(), b"abc".to_vec())]);
        let (v09, name) = (tag("v0.9.0"), FileName::new("tehas.tar.gz").unwrap());
        let refused = laws::scopes::Refusals {
            no: cn(20),
            on: &Mark::State(State::Refreshing),
            off: &Mark::State(State::AwaitingMerge),
            at: &head,
            status: &status,
            upload: (&v09, &name, &abc),
        };
        laws::scopes::a_cycle_marks_closes_and_uploads_nothing(h.as_mut(), &refused, &files)
    });
    score.law("a_cycle_with_the_merge_grant_merges_its_own_change", || {
        let mut h = open!("scopes", s.code_host_writes(&by(Scope::CycleMerge), C));
        laws::scopes::a_cycle_with_the_merge_grant_merges_its_own_change(
            h.as_mut(),
            (cn(20), &head),
            (cn(22), &head),
            &tag("v2.0.0"),
            &release(),
        )
    });
    score.law("a_cycle_marks_and_closes_no_ticket", || {
        let mut h = open!("scopes", s.ticket_writes(&by(Scope::Cycle), C));
        let off = Mark::State(State::Question);
        let marked = NewTicket {
            marks: vec![off.clone()],
            title: "t".into(),
            text: Body::Text(String::new()),
            markers: vec![],
            kind: None,
            priority: Priority::Normal,
            target: None,
            parent: None,
        };
        laws::scopes::a_cycle_marks_and_closes_no_ticket(
            h.as_mut(),
            &k(7),
            &Mark::State(State::Running),
            &off,
            &marked,
        )
    });
    score.law("read_scope_fetches_and_writes_nothing", || {
        laws::scopes::read_scope_fetches_and_writes_nothing(s, C)
    });
    score.end();
}

#[test]
fn anonymous_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("anonymous", &host);
    host.at("tehas-app", "tehas-rec-releases");
    score.law("reads_public_releases_and_writes_nothing", || {
        laws::anonymous::reads_public_releases_and_writes_nothing(
            s,
            C,
            &tag("v1.1.0"),
            &FileName::new("tehas.tar.gz").unwrap(),
            &head(),
            1 << 20,
        )
    });
    score.end();
}

#[test]
fn pin_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("pin", &host);
    score.law("facts_give_the_projects_id", || {
        let mut h = open!("pin", s.code_host(&full(), C));
        laws::pin::facts_give_the_projects_id(h.as_mut(), &ProjectId::new("R_widget"))
    });
    let aimed = laws::pin::Aimed {
        ticket: &k(7),
        mark: &Mark::State(State::Question),
        blueprint: bp(8),
        change: cn(20),
    };
    score.law("its_own_project_is_written", || {
        laws::pin::its_own_project_is_written(s, C, &aimed)
    });
    score.law("another_projects_id_writes_nothing", || {
        laws::pin::another_projects_id_writes_nothing(s, C, &aimed)
    });
    score.end();
}

#[test]
fn identity_laws() {
    let Some(host) = Served::start() else { return };
    let s = host.site.as_ref();
    let mut score = Score::new("identity", &host);
    score.law("an_accounts_spellings_fold_to_one_login", || {
        let mut h = open!("identity", s.identity(&full(), C));
        laws::identity::an_accounts_spellings_fold_to_one_login(
            h.as_mut(),
            &[
                Login::new("tehas-app"),
                Login::new("Tehas-App"),
                Login::new("tehas-app[bot]"),
                Login::new("app/tehas-app"),
            ],
        )
    });
    score.law(
        "a_failure_is_never_standing_none (signed out person)",
        || {
            let mut h = open!(
                "identity",
                s.identity(&Actor::Person(PersonKey::new("p1")), C)
            );
            laws::identity::a_failure_is_never_standing_none(
                h.as_mut(),
                &AccountId::new("id-mallory"),
            )
        },
    );
    score.law("standings_are_ranked", || {
        let mut h = open!("identity", s.identity(&full(), C));
        laws::identity::standings_are_ranked(
            h.as_mut(),
            &[(AccountId::new("id-alice"), Standing::Admin)],
        )
    });
    score.not_run("a_token_covers_its_set_alone", NO_TOKENS);
    score.not_run("a_given_token_is_never_minted", NO_TOKENS);
    score.not_run("a_keyless_site_never_mints", NO_TOKENS);
    score.end();
}

#[test]
fn health_laws() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("health", &host);
    for name in [
        "held_calls_raise_no_recovered",
        "a_held_read_raises_no_recovered",
        "a_kept_token_raises_no_recovered",
        "an_expired_token_raises_no_recovered",
        "an_out_of_set_token_raises_no_recovered",
        "past_the_deadline_raises_no_unavailable",
    ] {
        score.not_run(name, NO_WIRING);
    }
    score.end();
}

#[test]
fn ledger_laws() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("ledger", &host);
    for name in [
        "a_budget_is_read_back",
        "an_unkept_state_is_healthy",
        "a_swap_writes_only_on_a_match",
        "failures_are_kept_within_keep_oldest_first",
    ] {
        score.not_run(name, NO_LEDGER);
    }
    score.end();
}

// The recorded samples, one test per file.

/// The samples of `file`, with REST's `x[bot]` folded to the adapter's one
/// spelling, as the factory's own sample test reads them.
fn samples<T: for<'de> Deserialize<'de>>(file: &str) -> Vec<T> {
    let at = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ports/samples/github")
        .join(file);
    let text = fs::read_to_string(&at).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
    let mut all: serde_json::Value =
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", at.display()));
    let mut left = vec![&mut all];
    while let Some(v) = left.pop() {
        match v {
            serde_json::Value::Object(o) => {
                if o.contains_key("realm") {
                    if let Some(serde_json::Value::String(login)) = o.get_mut("login") {
                        *login = tehas_core::accounts::folded(tehas_core::accounts::account(login));
                    }
                }
                left.extend(o.values_mut());
            }
            serde_json::Value::Array(a) => left.extend(a.iter_mut()),
            _ => {}
        }
    }
    serde_json::from_value(all).unwrap_or_else(|e| panic!("{}: {e}", at.display()))
}

/// The instance a sample's project names: `owner/repo`, or a bare name
/// the factory's runner gave a fixture of its own, kept as the repo.
fn instance(host: &Served, project: Option<&str>) {
    match project.and_then(|p| p.split_once('/')) {
        Some((owner, repo)) => host.at(owner, repo),
        None => match project {
            Some(name) => host.at("tehas-sample", name),
            None => host.at(PROJECT.0, PROJECT.1),
        },
    }
}

#[derive(Deserialize)]
struct Search {
    actor: Actor,
    words: String,
    within: Within,
    open: Option<bool>,
    first: u32,
    answer: Got<Took<BlueprintHit>>,
}

#[test]
fn samples_blueprints_search() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("samples/blueprints-search", &host);
    for (i, x) in samples::<Search>("blueprints-search.json")
        .into_iter()
        .enumerate()
    {
        instance(&host, None);
        let got = || {
            host.site
                .blueprints(&x.actor, C)
                .and_then(|mut h| h.search(&x.words, x.within, x.open, n32(x.first)))
        };
        score.sample(&format!("{i} {}", x.words), got, &x.answer);
    }
    score.end();
}

#[derive(Deserialize)]
struct OpenChanges {
    actor: Actor,
    state: String,
    ask: ChangeAsk,
    bound: u32,
    answer: Got<Whole<ChangeItem>>,
}

#[test]
fn samples_board_open_changes() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("samples/board-open-changes", &host);
    for (i, x) in samples::<OpenChanges>("board-open-changes.json")
        .into_iter()
        .enumerate()
    {
        instance(&host, None);
        let got = || {
            host.site
                .board(&x.actor, C)
                .and_then(|mut h| h.open_changes(&x.ask, b(x.bound)))
        };
        score.sample(&format!("{i} {}", x.state), got, &x.answer);
    }
    score.end();
}

#[derive(Deserialize)]
struct Activity {
    actor: Actor,
    project: String,
    no: u64,
    window: Window,
    answer: Got<Took<ChangeEvent>>,
}

#[test]
fn samples_code_host_activity() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("samples/code-host-activity", &host);
    for (i, x) in samples::<Activity>("code-host-activity.json")
        .into_iter()
        .enumerate()
    {
        instance(&host, Some(&x.project));
        let got = || {
            host.site
                .code_host(&x.actor, C)
                .and_then(|mut h| h.activity(cn(x.no), x.window))
        };
        score.sample(&format!("{i} {} {}", x.project, x.no), got, &x.answer);
    }
    score.end();
}

#[derive(Deserialize)]
struct BranchSample {
    actor: Actor,
    project: String,
    branch: String,
    answer: Got<Option<CommitId>>,
}

#[test]
fn samples_code_host_branch() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("samples/code-host-branch", &host);
    for (i, x) in samples::<BranchSample>("code-host-branch.json")
        .into_iter()
        .enumerate()
    {
        instance(&host, Some(&x.project));
        let got = || {
            host.site
                .code_host(&x.actor, C)
                .and_then(|mut h| h.branch(&branch(&x.branch)))
        };
        score.sample(&format!("{i} {} {}", x.project, x.branch), got, &x.answer);
    }
    score.end();
}

#[derive(Deserialize)]
struct Changes {
    actor: Actor,
    project: String,
    filter: ChangeFilter,
    bound: u32,
    answer: Got<Whole<ChangeDigest>>,
}

#[test]
fn samples_code_host_changes() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("samples/code-host-changes", &host);
    for (i, x) in samples::<Changes>("code-host-changes.json")
        .into_iter()
        .enumerate()
    {
        instance(&host, Some(&x.project));
        let got = || {
            host.site
                .code_host(&x.actor, C)
                .and_then(|mut h| h.changes(&x.filter, b(x.bound)))
        };
        score.sample(&format!("{i} {}", x.project), got, &x.answer);
    }
    score.end();
}

#[derive(Deserialize)]
struct ChecksSample {
    actor: Actor,
    project: String,
    at: CommitId,
    name: Option<String>,
    answer: Got<Checks>,
}

#[test]
fn samples_code_host_checks() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("samples/code-host-checks", &host);
    for (i, x) in samples::<ChecksSample>("code-host-checks.json")
        .into_iter()
        .enumerate()
    {
        instance(&host, Some(&x.project));
        let got = || {
            host.site
                .code_host(&x.actor, C)
                .and_then(|mut h| h.checks(&x.at, x.name.as_deref()))
        };
        score.sample(&format!("{i} {}", x.project), got, &x.answer);
    }
    score.end();
}

#[derive(Deserialize)]
struct FactsSample {
    actor: Actor,
    project: String,
    answer: Got<Facts>,
}

#[test]
fn samples_code_host_facts() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("samples/code-host-facts", &host);
    for (i, x) in samples::<FactsSample>("code-host-facts.json")
        .into_iter()
        .enumerate()
    {
        instance(&host, Some(&x.project));
        let got = || host.site.code_host(&x.actor, C).and_then(|mut h| h.facts());
        score.sample(&format!("{i} {}", x.project), got, &x.answer);
    }
    score.end();
}

#[derive(Deserialize)]
struct History {
    actor: Actor,
    ticket: TicketKey,
    window: Window,
    only: Option<Vec<HappenedKind>>,
    answer: Got<Took<TicketEvent>>,
}

#[test]
fn samples_tickets_history() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("samples/tickets-history", &host);
    for (i, x) in samples::<History>("tickets-history.json")
        .into_iter()
        .enumerate()
    {
        instance(&host, None);
        let got = || {
            host.site
                .tickets(&x.actor, C)
                .and_then(|mut h| h.history(&x.ticket, x.window, x.only.as_deref()))
        };
        score.sample(&format!("{i} {:?}", x.ticket), got, &x.answer);
    }
    score.end();
}

#[derive(Deserialize)]
struct Labels {
    actor: Actor,
    ticket: TicketKey,
    answer: Got<Vec<String>>,
}

#[test]
fn samples_tickets_labels() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("samples/tickets-labels", &host);
    for (i, x) in samples::<Labels>("tickets-labels.json")
        .into_iter()
        .enumerate()
    {
        instance(&host, None);
        let got = || {
            host.site.tickets(&x.actor, C).and_then(|mut h| {
                h.several(std::slice::from_ref(&x.ticket))
                    .pop()
                    .map_or(Err(Outcome::NotFound), |(_, d)| d.map(|d| d.labels))
            })
        };
        score.sample(&format!("{i} {:?}", x.ticket), got, &x.answer);
    }
    score.end();
}

#[derive(Deserialize)]
struct Marks {
    actor: Actor,
    ticket: TicketKey,
    answer: Got<Vec<Mark>>,
}

#[test]
fn samples_tickets_marks() {
    let Some(host) = Served::start() else { return };
    let mut score = Score::new("samples/tickets-marks", &host);
    for (i, x) in samples::<Marks>("tickets-marks.json")
        .into_iter()
        .enumerate()
    {
        instance(&host, None);
        let got = || {
            host.site.tickets(&x.actor, C).and_then(|mut h| {
                h.ticket(&x.ticket, Depth::Cut { notes: 0 }, None)
                    .map(|t| t.digest.marks)
            })
        };
        score.sample(&format!("{i} {:?}", x.ticket), got, &x.answer);
    }
    score.end();
}

/// The replay finds every exchange the plugin's recordings list, and each
/// answer reads: a law that asks a recorded request is answered by it.
#[test]
fn the_replay_answers_every_recorded_exchange() {
    let Some(tests) = std::env::var_os(RECORDED).map(PathBuf::from) else {
        eprintln!("skipped: {RECORDED} names no recordings");
        return;
    };
    let book = Book::open(Some(tests));
    assert!(!book.known.is_empty(), "the recordings list no exchange");
    for (key, (file, _)) in &book.known {
        let (at, form) = book.find(key).unwrap_or_else(|| panic!("{key:?}"));
        let answer = answer_of(&at, form);
        assert!(
            (200..300).contains(&answer.status),
            "{file}: answers {}",
            answer.status
        );
        eprintln!("score|replay|{file}|pass||asked 0");
    }
}
