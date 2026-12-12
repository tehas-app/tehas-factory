//! The laws of the fakes (`tehas_plugin_api::fake`), each run as a plugin
//! runs: a WAT component (`tests/fake/probe.wat`) calls the world's imports
//! through the canonical ABI, `Host` holds each call to the grants, and the
//! fake answers. One law for each port, one for each of the seven named
//! errors (floating file, part 5), and the laws of what a test arranges and
//! reads back (`api/wit/test.wit`).

use std::sync::OnceLock;

use tehas_plugin_api::bindings::tehas::plugin::fs::{Entry, FileStat, Kind};
use tehas_plugin_api::bindings::tehas::plugin::git::Change;
use tehas_plugin_api::bindings::tehas::plugin::git::{ChangeKind, Commit, ObjectKind, TreeEntry};
use tehas_plugin_api::bindings::tehas::plugin::model::{ChatAnswer, ChatRequest, Message, Role};
use tehas_plugin_api::bindings::tehas::plugin::run::Exit;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::bindings::Plugin;
use tehas_plugin_api::fake::{CommitSpec, Fake, FileChange, Module, Ran};
use tehas_plugin_api::grant::{Grant, Grants, Live, Name};
use tehas_plugin_api::host::Host;
use wasmtime::component::{Component, ComponentNamedList, HasSelf, Instance, Lift, Linker, Lower};
use wasmtime::{Config, Engine, Store};

/// The engine and the compiled probe, once for every law.
fn probe_component() -> &'static (Engine, Component) {
    static PROBE: OnceLock<(Engine, Component)> = OnceLock::new();
    PROBE.get_or_init(|| {
        let mut config = Config::new();
        config.wasm_component_model(true);
        let engine = Engine::new(&config).expect("an engine");
        let wat = include_str!("fake/probe.wat");
        let component = Component::new(&engine, wat).expect("the probe compiles");
        (engine, component)
    })
}

/// A run of the probe: its store holds the `Host` over a `Fake`.
struct Probe {
    store: Store<Host<Fake>>,
    instance: Instance,
}

impl Probe {
    fn new(grants: impl IntoIterator<Item = Grant>, fake: Fake) -> Probe {
        let (engine, component) = probe_component();
        let mut linker = Linker::new(engine);
        Plugin::add_to_linker::<_, HasSelf<_>>(&mut linker, |h| h).expect("the world links");
        let mut store = Store::new(engine, Host::new(Grants::new(grants), fake));
        let instance = linker
            .instantiate(&mut store, component)
            .expect("the probe instantiates");
        Probe { store, instance }
    }

    fn call<P, R>(&mut self, export: &str, params: P) -> R
    where
        P: ComponentNamedList + Lower,
        R: ComponentNamedList + Lift,
    {
        let f = self
            .instance
            .get_typed_func::<P, R>(&mut self.store, export)
            .unwrap_or_else(|e| panic!("{export}: {e:?}"));
        f.call(&mut self.store, params)
            .unwrap_or_else(|e| panic!("{export}: {e:?}"))
    }

    fn fake(&self) -> &Fake {
        self.store.data().ports()
    }

    fn fake_mut(&mut self) -> &mut Fake {
        self.store.data_mut().ports_mut()
    }

    fn read(&mut self, path: &str) -> Result<Vec<u8>, Error> {
        self.call::<_, (Result<Vec<u8>, Error>,)>("fs-read", (path,))
            .0
    }

    fn list(&mut self, path: &str, recursive: bool) -> Result<Vec<Entry>, Error> {
        self.call::<_, (Result<Vec<Entry>, Error>,)>("fs-list", (path, recursive))
            .0
    }

    fn stat(&mut self, path: &str) -> Result<FileStat, Error> {
        self.call::<_, (Result<FileStat, Error>,)>("fs-stat", (path,))
            .0
    }

    fn write(&mut self, path: &str, data: &[u8]) -> Result<(), Error> {
        self.call::<_, (Result<(), Error>,)>("fs-write", (path, data))
            .0
    }

    fn remove(&mut self, path: &str) -> Result<(), Error> {
        self.call::<_, (Result<(), Error>,)>("fs-remove", (path,)).0
    }

    fn git0<T: Lift + ComponentNamedList>(&mut self, export: &str) -> T {
        self.call::<(), T>(export, ())
    }

    fn git2<T: Lift + ComponentNamedList>(&mut self, export: &str, a: &str, b: &str) -> T {
        self.call::<(&str, &str), T>(export, (a, b))
    }

    fn chat(&mut self, max_tokens: u32) -> Result<ChatAnswer, Error> {
        let req = ChatRequest {
            messages: vec![Message {
                role: Role::User,
                content: "hello".into(),
            }],
            max_tokens,
        };
        self.call::<_, (Result<ChatAnswer, Error>,)>("model-chat", (req,))
            .0
    }

    fn module(&mut self, path: &str, argv: &[&str], env: &[(&str, &str)]) -> Result<Exit, Error> {
        let argv: Vec<String> = argv.iter().map(|a| a.to_string()).collect();
        let env: Vec<(String, String)> = env
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        self.call::<_, (Result<Exit, Error>,)>("run-module", (path, argv, env))
            .0
    }

    fn load(&mut self, name: &str) -> Result<u32, Error> {
        self.call::<_, (Result<u32, Error>,)>("wasm-load", (name,))
            .0
    }

    fn log(&mut self, line: &str) {
        self.call::<_, ()>("log-log", (line,))
    }
}

fn name(s: &str) -> Name {
    Name::parse(s).expect("a name")
}

fn paths(entries: Result<Vec<Entry>, Error>) -> Vec<String> {
    entries
        .expect("listed")
        .into_iter()
        .map(|e| e.path)
        .collect()
}

fn spec(subject: &str, changes: &[(&str, Option<&str>)]) -> CommitSpec {
    CommitSpec {
        subject: subject.into(),
        author: "Ada".into(),
        time: 1_700_000_000.0,
        changes: changes
            .iter()
            .map(|(path, data)| FileChange {
                path: path.to_string(),
                data: data.map(|d| d.as_bytes().to_vec()),
            })
            .collect(),
    }
}

/// A fake with two commits: `README` then `src/main.js` and a secret.
fn with_history() -> (Fake, String, String) {
    let (mut fake, first, second) = unnarrowed_history();
    fake.leave_out("secrets").expect("left out");
    (fake, first, second)
}

/// The history of `with_history`, with nothing left out.
fn unnarrowed_history() -> (Fake, String, String) {
    let mut fake = Fake::new();
    let first = fake
        .commit(spec("start", &[("README", Some("one\n"))]))
        .expect("commit");
    let second = fake
        .commit(spec(
            "code",
            &[
                ("README", Some("two\n")),
                ("src/main.js", Some("run()\n")),
                ("secrets/key", Some("hush\n")),
            ],
        ))
        .expect("commit");
    (fake, first, second)
}

/// Law (Fs): a run reads what the test put, writes and removes under `/out`,
/// and lists and stats what is there; the fake reads back each write.
#[test]
fn fs_reads_writes_lists_and_removes_through_the_component() {
    let mut fake = Fake::new();
    fake.file("/feed/mesh.json", b"{}".to_vec()).expect("file");
    let mut p = Probe::new([Grant::Feed(name("mesh"))], fake);

    assert_eq!(p.read("/feed/mesh.json"), Ok(b"{}".to_vec()));
    assert_eq!(p.write("/out/a/b.json", b"[1]"), Ok(()));
    assert_eq!(p.write("/out/c.txt", b"c"), Ok(()));
    assert_eq!(p.read("/out/a/b.json"), Ok(b"[1]".to_vec()));
    assert_eq!(paths(p.list("/out", false)), ["/out/a", "/out/c.txt"]);
    assert_eq!(
        p.list("/out", true),
        Ok(vec![
            Entry {
                path: "/out/a".into(),
                kind: Kind::Dir
            },
            Entry {
                path: "/out/a/b.json".into(),
                kind: Kind::File
            },
            Entry {
                path: "/out/c.txt".into(),
                kind: Kind::File
            },
        ])
    );
    assert_eq!(
        p.stat("/out/a/b.json").map(|s| (s.kind, s.size)),
        Ok((Kind::File, 3.0))
    );
    assert_eq!(p.stat("/out/a").map(|s| s.kind), Ok(Kind::Dir));
    assert_eq!(p.remove("/out/c.txt"), Ok(()));
    assert!(matches!(p.read("/out/c.txt"), Err(Error::Missing(_))));
    assert!(matches!(p.read("/out/a"), Err(Error::Refused(_))));
    assert!(matches!(p.remove("/out/a"), Err(Error::Refused(_))));
    assert!(matches!(
        p.list("/out/a/b.json", false),
        Err(Error::Refused(_))
    ));

    assert_eq!(
        p.fake().writes(),
        ["/out/a/b.json", "/out/c.txt", "/out/c.txt"]
    );
    assert_eq!(p.fake().written("/out/a/b.json"), Ok(b"[1]".to_vec()));
    assert!(matches!(
        p.fake().written("/out/c.txt"),
        Err(Error::Missing(_))
    ));
    assert!(matches!(
        p.fake().written("/feed/mesh.json"),
        Err(Error::Missing(_))
    ));
}

/// Law (Fs): a link is listed with the kind `other`, never what is behind
/// it, and a call through it is refused before the fake is asked.
#[test]
fn a_link_is_listed_as_other_and_refused() {
    let mut fake = Fake::new();
    fake.file("/product/real.txt", b"r".to_vec()).expect("file");
    fake.file("/product/link/inside.txt", b"i".to_vec())
        .expect("file");
    fake.link("/product/link").expect("link");
    let mut p = Probe::new([Grant::Product], fake);

    assert_eq!(
        p.list("/product", true),
        Ok(vec![
            Entry {
                path: "/product/link".into(),
                kind: Kind::Other
            },
            Entry {
                path: "/product/real.txt".into(),
                kind: Kind::File
            },
        ])
    );
    assert!(matches!(
        p.read("/product/link/inside.txt"),
        Err(Error::Refused(_))
    ));
}

/// Law (Git): the history a test commits answers every `git.*` call, and
/// the product's files follow the head.
#[test]
fn git_answers_the_arranged_history() {
    let (mut fake, first, second) = with_history();
    fake.changed("README", ChangeKind::Modified)
        .expect("change");
    let mut p = Probe::new([Grant::Product], fake);

    assert_eq!(
        p.git0::<(Result<String, Error>,)>("git-head").0,
        Ok(second.clone())
    );
    assert_eq!(
        p.git0::<(Result<String, Error>,)>("git-default-branch").0,
        Ok("main".into())
    );
    assert_eq!(first.len(), 40);
    assert_ne!(first, second);
    assert_eq!(
        p.git2::<(Result<Vec<u8>, Error>,)>("git-show", &first, "README")
            .0,
        Ok(b"one\n".to_vec())
    );
    assert_eq!(
        p.git2::<(Result<Vec<u8>, Error>,)>("git-show", "HEAD", "README")
            .0,
        Ok(b"two\n".to_vec())
    );
    assert_eq!(
        p.git2::<(Result<Vec<u8>, Error>,)>("git-show", "HEAD~1", "README")
            .0,
        Ok(b"one\n".to_vec())
    );
    assert_eq!(p.read("/product/README"), Ok(b"two\n".to_vec()));
    assert_eq!(
        p.git2::<(Result<Vec<u8>, Error>,)>("git-show", &first[..4], "README")
            .0,
        Ok(b"one\n".to_vec()),
        "a sha of four digits names its commit"
    );
    for rev in [&first[..3], "HEAD~2", "HEAD~9", "HEAD^^"] {
        let shown = p
            .git2::<(Result<Vec<u8>, Error>,)>("git-show", rev, "README")
            .0;
        assert!(matches!(shown, Err(Error::Missing(_))), "{rev}: {shown:?}");
    }
    assert_eq!(
        p.git2::<(Result<bool, Error>,)>("git-is-ancestor", &first, "main")
            .0,
        Ok(true)
    );
    assert_eq!(
        p.git2::<(Result<bool, Error>,)>("git-is-ancestor", "HEAD", &first)
            .0,
        Ok(false)
    );
    assert_eq!(
        p.git2::<(Result<bool, Error>,)>("git-is-ancestor", "HEAD", "HEAD")
            .0,
        Ok(true),
        "a commit is its own ancestor"
    );
    assert_eq!(
        p.git2::<(Result<String, Error>,)>("git-diff", "HEAD", "main")
            .0,
        Ok(String::new())
    );
    assert_eq!(
        p.call::<_, (Result<Vec<String>, Error>,)>("git-files", ("HEAD",))
            .0,
        Ok(vec!["README".to_string(), "src/main.js".to_string()])
    );

    let tree = p
        .git2::<(Result<Vec<TreeEntry>, Error>,)>("git-tree", "HEAD", "")
        .0
        .expect("tree");
    let kinds: Vec<(String, ObjectKind)> = tree.iter().map(|e| (e.path.clone(), e.kind)).collect();
    assert_eq!(
        kinds,
        [
            ("README".to_string(), ObjectKind::Blob),
            ("src".to_string(), ObjectKind::Tree)
        ]
    );
    assert_eq!(
        p.call::<_, (Result<Vec<u8>, Error>,)>("git-blob", (tree[0].sha.as_str(),))
            .0,
        Ok(b"two\n".to_vec())
    );
    let missing = p
        .git2::<(Result<Vec<TreeEntry>, Error>,)>("git-tree", "HEAD", "lib")
        .0;
    assert!(matches!(missing, Err(Error::Missing(_))), "{missing:?}");
    let file = p
        .git2::<(Result<Vec<TreeEntry>, Error>,)>("git-tree", "HEAD", "README")
        .0;
    assert!(matches!(file, Err(Error::Refused(_))), "{file:?}");

    let diff = p
        .git2::<(Result<String, Error>,)>("git-diff", &first, &second)
        .0
        .expect("diff");
    assert_eq!(
        diff,
        "diff --git a/README b/README\n--- a/README\n+++ b/README\n\
         @@ -1,1 +1,1 @@\n-one\n+two\n\
         diff --git a/src/main.js b/src/main.js\n--- /dev/null\n+++ b/src/main.js\n\
         @@ -0,0 +1,1 @@\n+run()\n"
    );

    let log = p
        .call::<_, (Result<Vec<Commit>, Error>,)>("git-log", ("HEAD", Some("src"), 10u32))
        .0
        .expect("log");
    assert_eq!(log.len(), 1);
    assert_eq!(
        (
            log[0].sha.as_str(),
            log[0].subject.as_str(),
            log[0].paths.clone()
        ),
        (
            second.as_str(),
            "code",
            vec!["README".to_string(), "src/main.js".to_string()]
        )
    );
    let all = p
        .call::<_, (Result<Vec<Commit>, Error>,)>("git-log", ("HEAD", None::<&str>, 1u32))
        .0
        .expect("log");
    assert_eq!(all.len(), 1);
    assert_eq!(
        p.git0::<(Result<Vec<Change>, Error>,)>("git-status").0,
        Ok(vec![Change {
            path: "README".into(),
            kind: ChangeKind::Modified
        }])
    );
}

/// Law (Git): a commit that removes a file (a change with no data) takes it
/// out of that commit's tree and out of the product, and keeps it in the
/// commits before.
#[test]
fn a_removed_file_is_gone_from_the_head_and_the_product() {
    let (mut fake, _, second) = with_history();
    let third = fake
        .commit(spec("drop", &[("src/main.js", None)]))
        .expect("commit");
    let mut p = Probe::new([Grant::Product], fake);

    assert_eq!(
        p.call::<_, (Result<Vec<String>, Error>,)>("git-files", (third.as_str(),))
            .0,
        Ok(vec!["README".to_string()])
    );
    let shown = p
        .git2::<(Result<Vec<u8>, Error>,)>("git-show", "HEAD", "src/main.js")
        .0;
    assert!(matches!(shown, Err(Error::Missing(_))), "{shown:?}");
    assert_eq!(
        p.git2::<(Result<Vec<u8>, Error>,)>("git-show", &second, "src/main.js")
            .0,
        Ok(b"run()\n".to_vec())
    );
    assert!(matches!(
        p.read("/product/src/main.js"),
        Err(Error::Missing(_))
    ));
    assert_eq!(paths(p.list("/product", true)), ["/product/README"]);
    let log = p
        .call::<_, (Result<Vec<Commit>, Error>,)>("git-log", ("HEAD", Some("src"), 10u32))
        .0
        .expect("log");
    assert_eq!(log[0].paths, ["src/main.js"]);
}

/// Law (Git): a left-out path is gone at every commit and refused when
/// asked for by name, under `/product` too.
#[test]
fn a_left_out_path_is_gone_at_every_commit() {
    // A blob's sha is made from its bytes alone, so the secret's sha is read
    // where nothing is left out.
    let mut open = Probe::new([Grant::Product], unnarrowed_history().0);
    let secret = open
        .git2::<(Result<Vec<TreeEntry>, Error>,)>("git-tree", "HEAD", "secrets")
        .0
        .expect("tree")[0]
        .sha
        .clone();
    assert_eq!(
        open.call::<_, (Result<Vec<u8>, Error>,)>("git-blob", (secret.as_str(),))
            .0,
        Ok(b"hush\n".to_vec())
    );

    let (mut fake, _, second) = with_history();
    fake.changed("secrets/key", ChangeKind::Modified)
        .expect("change");
    fake.changed("README", ChangeKind::Modified)
        .expect("change");
    let mut p = Probe::new([Grant::Product], fake);

    let blob = p
        .call::<_, (Result<Vec<u8>, Error>,)>("git-blob", (secret.as_str(),))
        .0;
    assert!(matches!(blob, Err(Error::Missing(_))), "{blob:?}");
    assert_eq!(
        p.git0::<(Result<Vec<Change>, Error>,)>("git-status").0,
        Ok(vec![Change {
            path: "README".into(),
            kind: ChangeKind::Modified
        }])
    );

    let files = p
        .call::<_, (Result<Vec<String>, Error>,)>("git-files", (second.as_str(),))
        .0
        .expect("files");
    assert!(!files.iter().any(|f| f.starts_with("secrets")), "{files:?}");
    let shown = p
        .git2::<(Result<Vec<u8>, Error>,)>("git-show", "HEAD", "secrets/key")
        .0;
    assert!(matches!(shown, Err(Error::Refused(_))), "{shown:?}");
    let diff = p
        .git2::<(Result<String, Error>,)>("git-diff", "HEAD~1", "HEAD")
        .0
        .expect("diff");
    assert!(!diff.contains("secrets"), "{diff}");
    let log = p
        .call::<_, (Result<Vec<Commit>, Error>,)>("git-log", ("HEAD", None::<&str>, 10u32))
        .0
        .expect("log");
    assert!(log
        .iter()
        .all(|c| c.paths.iter().all(|p| !p.starts_with("secrets"))));
    assert!(matches!(
        p.read("/product/secrets/key"),
        Err(Error::Refused(_))
    ));
    assert!(!paths(p.list("/product", true))
        .iter()
        .any(|e| e.contains("secrets")));
}

/// Law (Model): `model.chat` answers the queued answers in order, the fake
/// keeps each request with its ask whole, and the answers count against
/// `model:<tokens>`: what an answer spends, the next call no longer holds.
#[test]
fn model_answers_what_is_queued_and_keeps_each_request() {
    let mut fake = Fake::new();
    for (text, tokens) in [("one", 30), ("two", 50)] {
        fake.answer(ChatAnswer {
            text: text.into(),
            tokens,
        });
    }
    // "hello" is five bytes: each call holds two tokens of prompt and
    // its ask.
    let mut p = Probe::new([Grant::Model { tokens: 100 }], fake);

    assert_eq!(p.chat(60).map(|a| a.text), Ok("one".into()));
    assert_eq!(p.chat(60).map(|a| a.text), Ok("two".into()));
    let max: Vec<u32> = p.fake().asked().iter().map(|r| r.max_tokens).collect();
    assert_eq!(max, [60, 60], "the ask was cut");
    assert_eq!(p.fake().asked()[0].messages[0].content, "hello");
    assert!(
        matches!(p.chat(50), Err(Error::Budget(_))),
        "100 less the two answers leaves 20, not 52"
    );
    assert_eq!(p.fake().asked().len(), 2, "the refused call asked");
}

/// Law (Run): `run.module` answers the arranged exit of an entry, and the
/// fake keeps what each call was given.
#[test]
fn run_module_answers_the_arranged_entry() {
    let mut fake = Fake::new();
    let exit = Exit {
        stdout: "built\n".into(),
        code: 3,
    };
    fake.entry("bin/tool.js", exit.clone()).expect("entry");
    let mut p = Probe::new([], fake);

    assert_eq!(p.module("bin/tool.js", &["-v"], &[("A", "1")]), Ok(exit));
    assert!(matches!(
        p.module("bin/other.js", &[], &[]),
        Err(Error::Missing(_))
    ));
    assert!(matches!(
        p.module("../x.js", &[], &[]),
        Err(Error::Refused(_))
    ));
    assert_eq!(
        p.fake().ran(),
        [
            Ran {
                entry: "bin/tool.js".into(),
                argv: vec!["-v".into()],
                env: vec![("A".into(), "1".into())],
            },
            Ran {
                entry: "bin/other.js".into(),
                argv: Vec::new(),
                env: Vec::new(),
            },
        ]
    );
}

fn add(args: &[f64]) -> Vec<f64> {
    vec![args.iter().sum()]
}

/// Law (Wasm): a listed module loads as a fresh instance, its exports
/// answer, and bytes go in and out of its own memory by copy.
#[test]
fn wasm_modules_load_call_and_copy() {
    let mut fake = Fake::new();
    fake.module("calc", Module::new(1).export("add", add))
        .expect("module");
    let mut p = Probe::new([Grant::Module(name("calc"))], fake);

    let a = p.load("calc").expect("loads");
    let b = p.load("calc").expect("loads again");
    assert_eq!(
        p.call::<_, (Result<Vec<f64>, Error>,)>("wasm-call", (a, "add", vec![1.0, 2.5]))
            .0,
        Ok(vec![3.5])
    );
    let missing = p
        .call::<_, (Result<Vec<f64>, Error>,)>("wasm-call", (a, "nope", Vec::<f64>::new()))
        .0;
    assert!(matches!(missing, Err(Error::Missing(_))), "{missing:?}");
    assert_eq!(
        p.call::<_, (Result<(), Error>,)>("wasm-copy-in", (a, 10u32, vec![7u8, 8, 9]))
            .0,
        Ok(())
    );
    assert_eq!(
        p.call::<_, (Result<Vec<u8>, Error>,)>("wasm-copy-out", (a, 9u32, 5u32))
            .0,
        Ok(vec![0, 7, 8, 9, 0])
    );
    assert_eq!(
        p.call::<_, (Result<Vec<u8>, Error>,)>("wasm-copy-out", (b, 10u32, 3u32))
            .0,
        Ok(vec![0, 0, 0]),
        "instances share no memory"
    );
    assert_eq!(
        p.call::<_, (Result<Vec<u8>, Error>,)>("wasm-copy-out", (a, 65534u32, 2u32))
            .0,
        Ok(vec![0, 0]),
        "the last bytes of the memory"
    );
    let past = p
        .call::<_, (Result<Vec<u8>, Error>,)>("wasm-copy-out", (a, 65535u32, 2u32))
        .0;
    assert!(matches!(past, Err(Error::Refused(_))), "{past:?}");
    p.call::<_, ()>("wasm-drop", (a,));
    p.call::<_, ()>("wasm-drop", (b,));
}

/// Law (Log): the run's lines are kept in order.
#[test]
fn log_keeps_the_lines_in_order() {
    let mut p = Probe::new([], Fake::new());
    p.log("one");
    p.log("two");
    assert_eq!(p.fake().logged(), ["one", "two"]);
}

/// Law: `not-granted` reaches the plugin by name, and the fake is not asked.
#[test]
fn the_error_not_granted() {
    let mut fake = Fake::new();
    fake.file("/state/a", b"a".to_vec()).expect("file");
    let mut p = Probe::new([], fake);
    assert!(matches!(p.read("/state/a"), Err(Error::NotGranted(_))));
    assert!(matches!(
        p.write("/state/a", b"b"),
        Err(Error::NotGranted(_))
    ));
    assert!(matches!(
        p.git0::<(Result<String, Error>,)>("git-head").0,
        Err(Error::NotGranted(_))
    ));
    assert!(matches!(p.chat(1), Err(Error::NotGranted(_))));
    assert!(matches!(p.load("calc"), Err(Error::NotGranted(_))));
    assert!(p.fake().writes().is_empty() && p.fake().asked().is_empty());
}

/// Law: `refused` reaches the plugin by name: `..`, a read-only root, a
/// revision that is an option, and a write over a directory.
#[test]
fn the_error_refused() {
    let mut p = Probe::new([Grant::Product], Fake::new());
    assert!(matches!(
        p.read("/product/../out/a"),
        Err(Error::Refused(_))
    ));
    assert!(matches!(
        p.write("/product/a", b"a"),
        Err(Error::Refused(_))
    ));
    assert!(matches!(
        p.git2::<(Result<String, Error>,)>("git-diff", "--output=x", "HEAD")
            .0,
        Err(Error::Refused(_))
    ));
    assert_eq!(p.write("/out/d/f", b"f"), Ok(()));
    assert!(matches!(p.write("/out/d", b"x"), Err(Error::Refused(_))));
}

/// Law: `missing` reaches the plugin by name: no file, no commit, no
/// module, no export.
#[test]
fn the_error_missing() {
    let mut p = Probe::new([Grant::Product, Grant::Module(name("calc"))], Fake::new());
    assert!(matches!(p.read("/product/none"), Err(Error::Missing(_))));
    assert!(matches!(
        p.git0::<(Result<String, Error>,)>("git-head").0,
        Err(Error::Missing(_))
    ));
    assert!(matches!(p.load("calc"), Err(Error::Missing(_))));
}

/// Law: `budget` reaches the plugin by name, when the tokens or the issues
/// of the run are spent.
#[test]
fn the_error_budget() {
    let mut fake = Fake::new();
    fake.answer(ChatAnswer {
        text: "a".into(),
        tokens: 10,
    });
    fake.file("/given/7/a", b"a".to_vec()).expect("file");
    fake.file("/given/8/b", b"b".to_vec()).expect("file");
    // "hello" is five bytes: the call holds two tokens of prompt and its
    // ask, so 12 pays for the first. It uses ten and two are given back,
    // and the second call, holding twelve again, does not fit.
    let grants = [Grant::Model { tokens: 12 }, Grant::Files { issues: 1 }];
    let mut p = Probe::new(grants, fake);
    assert!(p.chat(10).is_ok());
    assert!(matches!(p.chat(10), Err(Error::Budget(_))));
    assert_eq!(p.read("/given/7/a"), Ok(b"a".to_vec()));
    assert!(matches!(p.read("/given/8/b"), Err(Error::Budget(_))));
    assert_eq!(p.fake().asked().len(), 1);
}

/// Law: `too-large` reaches the plugin by name, for a write over the cap,
/// and nothing is written.
#[test]
fn the_error_too_large() {
    let mut fake = Fake::new();
    fake.cap(4);
    let mut p = Probe::new([], fake);
    assert_eq!(p.write("/out/a", b"1234"), Ok(()));
    assert!(matches!(
        p.write("/out/b", b"12345"),
        Err(Error::TooLarge(_))
    ));
    assert_eq!(p.fake().writes(), ["/out/a"]);
}

/// Law: `timeout` reaches the plugin by name when a test makes a call run
/// past its deadline, once; the next call is answered.
#[test]
fn the_error_timeout() {
    let (mut fake, _, second) = with_history();
    fake.fail("git.head", Error::Timeout("10 s".into()))
        .expect("a function");
    let mut p = Probe::new([Grant::History], fake);
    assert_eq!(
        p.git0::<(Result<String, Error>,)>("git-head").0,
        Err(Error::Timeout("10 s".into()))
    );
    assert_eq!(p.git0::<(Result<String, Error>,)>("git-head").0, Ok(second));
}

/// Law: `unavailable` reaches the plugin by name when the model has no
/// answer.
#[test]
fn the_error_unavailable() {
    let mut p = Probe::new([Grant::Model { tokens: 10 }], Fake::new());
    assert!(matches!(p.chat(5), Err(Error::Unavailable(_))));
    assert_eq!(p.fake().asked().len(), 1);
}

/// Law: a test can make any function of `api/wit/functions.txt` fail with
/// any of the seven errors, and no other name.
#[test]
fn a_test_fails_only_the_functions_of_the_world() {
    let mut fake = Fake::new();
    let errors = [
        Error::NotGranted("a".into()),
        Error::Refused("b".into()),
        Error::Missing("c".into()),
        Error::Budget("d".into()),
        Error::TooLarge("e".into()),
        Error::Timeout("f".into()),
        Error::Unavailable("g".into()),
    ];
    for (f, err) in [
        "fs.read",
        "fs.write",
        "model.chat",
        "run.module",
        "wasm.load",
        "git.log",
        "wasm.module.copy-out",
    ]
    .into_iter()
    .zip(errors.clone())
    {
        assert_eq!(fake.fail(f, err), Ok(()), "{f}");
    }
    for other in ["fs.open", "fs", "", "markdown.pages", "log.log"] {
        let refused = fake.fail(other, Error::Missing("x".into()));
        assert!(
            matches!(refused, Err(Error::Refused(_))),
            "{other}: {refused:?}"
        );
    }
    fake.file("/out/a", b"a".to_vec()).expect("file");
    fake.entry(
        "bin/t.js",
        Exit {
            stdout: String::new(),
            code: 0,
        },
    )
    .expect("entry");
    fake.module("calc", Module::new(1)).expect("module");
    let grants = [
        Grant::Model { tokens: 10 },
        Grant::Module(name("calc")),
        Grant::History,
    ];
    let mut p = Probe::new(grants, fake);
    assert_eq!(p.read("/out/a"), Err(errors[0].clone()));
    assert_eq!(p.write("/out/b", b"b"), Err(errors[1].clone()));
    assert_eq!(p.chat(1), Err(errors[2].clone()));
    assert_eq!(p.module("bin/t.js", &[], &[]), Err(errors[3].clone()));
    // A call a test made fail is still kept: the run asked it.
    assert_eq!(p.fake().asked().len(), 1);
    assert_eq!(p.fake().ran().len(), 1);
    assert_eq!(p.load("calc"), Err(errors[4].clone()));
    assert_eq!(
        p.call::<_, (Result<Vec<Commit>, Error>,)>("git-log", ("HEAD", None::<&str>, 1u32))
            .0,
        Err(errors[5].clone())
    );
    let m = p.load("calc").expect("loads now");
    assert_eq!(
        p.call::<_, (Result<Vec<u8>, Error>,)>("wasm-copy-out", (m, 0u32, 1u32))
            .0,
        Err(errors[6].clone())
    );
    assert_eq!(p.read("/out/a"), Ok(b"a".to_vec()));
}

/// Law (#3599): a listing of `/given` names the issues, not their files,
/// so `files:<n>` cannot be got around by `fs.list("/given", true)`; a
/// file's name is read only under an issue the run counted.
#[test]
fn listing_given_names_issues_not_their_files() {
    let mut fake = Fake::new();
    fake.file("/given/7/manifest.json", b"{}".to_vec())
        .expect("file");
    fake.file("/given/8/files/secret-name.png", b"x".to_vec())
        .expect("file");
    let mut p = Probe::new([Grant::Files { issues: 1 }], fake);

    assert_eq!(paths(p.list("/given", true)), ["/given/7", "/given/8"]);
    assert_eq!(paths(p.list("/given", false)), ["/given/7", "/given/8"]);
    assert_eq!(paths(p.list("/given/7", true)), ["/given/7/manifest.json"]);
    let other = p.list("/given/8", true);
    assert!(matches!(other, Err(Error::Budget(_))), "{other:?}");
}

/// Law: `/live` and `/feed` list only the granted names, on the fake as on
/// any port.
#[test]
fn listing_live_and_feed_shows_only_granted_names() {
    let mut fake = Fake::new();
    for path in [
        "/live/status.json",
        "/live/running.json",
        "/feed/mesh.json",
        "/feed/other.json",
    ] {
        fake.file(path, b"{}".to_vec()).expect("file");
    }
    let grants = [Grant::Live(Live::Status), Grant::Feed(name("mesh"))];
    let mut p = Probe::new(grants, fake);
    assert_eq!(paths(p.list("/live", true)), ["/live/status.json"]);
    assert_eq!(paths(p.list("/feed", false)), ["/feed/mesh.json"]);
}

/// Law: what a test arranges is checked as the world checks it, and reset
/// goes back to an empty host.
#[test]
fn arranging_is_checked_and_reset_empties_the_host() {
    let mut fake = Fake::new();
    assert!(matches!(
        fake.file("/etc/passwd", Vec::new()),
        Err(Error::Refused(_))
    ));
    assert!(matches!(
        fake.file("/out/../x", Vec::new()),
        Err(Error::Refused(_))
    ));
    assert!(matches!(fake.leave_out(""), Err(Error::Refused(_))));
    assert!(matches!(
        fake.entry(
            "/abs.js",
            Exit {
                stdout: String::new(),
                code: 0
            }
        ),
        Err(Error::Refused(_))
    ));
    assert!(matches!(
        fake.module("Bad", Module::new(1)),
        Err(Error::Refused(_))
    ));
    assert!(matches!(
        fake.commit(spec("bad", &[("../x", Some("x"))])),
        Err(Error::Refused(_))
    ));

    fake.file("/out/a", b"a".to_vec()).expect("file");
    fake.commit(spec("one", &[("a", Some("a"))]))
        .expect("commit");
    fake.answer(ChatAnswer {
        text: "x".into(),
        tokens: 1,
    });
    fake.reset();
    let mut p = Probe::new([Grant::History, Grant::Model { tokens: 5 }], fake);
    assert!(matches!(p.read("/out/a"), Err(Error::Missing(_))));
    assert!(matches!(
        p.git0::<(Result<String, Error>,)>("git-head").0,
        Err(Error::Missing(_))
    ));
    assert!(matches!(p.chat(1), Err(Error::Unavailable(_))));
    p.fake_mut().reset();
    assert!(p.fake().asked().is_empty());
}
