use super::curl::{read_array, read_url, Page, Pages, PAGE};
use super::solid::{self, satisfies};
use super::text::{changelog, choose, env_get, env_set, Held, Moved, Ver};
use super::tools::{sha256, World};
use super::{check, run, AnonCurl};
use serde_json::json;
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use tehas_core::testdir::TestDir;
use tehas_ports::fake;
use tehas_ports::{
    Access, Actor, Bound, Branch, Caller, ChangeFilter, ChangeNo, Cite, CodeHost, CommitId, Login,
    Outcome, Refusal, Release, RepoPath, Rev, Site, Tag, Unread, Whole, Window, ALL_MAX,
};

fn v(s: &str) -> Ver {
    Ver::parse(s).expect(s)
}

#[test]
fn a_version_is_three_numbers() {
    assert_eq!(Ver::parse("0.20.3"), Some(Ver(0, 20, 3)));
    for bad in ["1.2", "1.2.3.4", "1.2.3-rc.1", "v1.2.3", "1..3", ""] {
        assert_eq!(Ver::parse(bad), None, "{bad}");
    }
    assert!(v("0.10.1") > v("0.9.9"));
}

#[test]
fn the_newest_of_the_same_major_is_taken_and_a_later_major_is_held() {
    let found = [
        v("0.15.0"),
        v("0.20.2"),
        v("0.19.9"),
        v("1.0.0"),
        v("2.1.0"),
    ];
    assert_eq!(choose(v("0.15.0"), &found), (v("0.20.2"), Some(v("2.1.0"))));
    // Under 0.x a minor is the same major.
    assert_eq!(choose(v("0.5.0"), &[v("0.10.1")]), (v("0.10.1"), None));
    // A pin ahead of what is listed stays.
    assert_eq!(choose(v("1.4.4"), &[v("1.4.2")]), (v("1.4.4"), None));
}

#[test]
fn a_line_of_versions_env_is_read_and_set_in_place() {
    let env = "# NODE_VERSION=1 in a comment\nNODE_VERSION=22.1.0\nNODE_SHA256=aa\n";
    assert_eq!(env_get(env, "NODE_VERSION").as_deref(), Some("22.1.0"));
    assert_eq!(env_get(env, "NODE"), None);
    let set = env_set(env, "NODE_VERSION", "22.2.0").unwrap();
    assert_eq!(
        set,
        "# NODE_VERSION=1 in a comment\nNODE_VERSION=22.2.0\nNODE_SHA256=aa\n"
    );
    assert!(env_set(env, "GH_VERSION", "1")
        .unwrap_err()
        .contains("no GH_VERSION"));
}

const LOG: &str = "# Changelog\n\n## Unreleased\n\n### Changes\n\n- a change\n\n### Adopter action\n\nNone.\n\n## v0.1.0 (2026-01-01)\n\n### Changes\n\n- old\n";

fn moved(name: &str, from: &str, to: &str) -> Moved {
    Moved {
        name: name.into(),
        from: from.into(),
        to: to.into(),
    }
}

fn held(name: &str, current: &str, newest: &str) -> Held {
    Held {
        name: name.into(),
        current: current.into(),
        newest: newest.into(),
        file: "host/versions.env".into(),
    }
}

#[test]
fn the_changelog_names_each_move_and_what_was_held_back() {
    let out = changelog(
        LOG,
        Some("v0.2.0"),
        &[moved("gh", "2.97.0", "2.103.3")],
        &[held("Pi", "1.5.0", "2.0.0")],
    )
    .unwrap();
    assert_eq!(
        out,
        "# Changelog\n\n## Unreleased\n\n### Changes\n\n- a change\n- The pinned gh moves from 2.97.0 to 2.103.3.\n\n\
### Held back\n\n- Pi 2.0.0 is out, a new major version. `host/versions.env` keeps 1.5.0: the move is a person's call.\n\n\
### Adopter action\n\nNone.\n\n## v0.1.0 (2026-01-01)\n\n### Changes\n\n- old\n"
    );
    // A second run keeps where the release started, and replaces what it held.
    let again = changelog(&out, None, &[moved("gh", "2.103.3", "2.104.0")], &[]).unwrap();
    assert!(
        again.contains("- The pinned gh moves from 2.97.0 to 2.104.0.\n"),
        "{again}"
    );
    assert!(!again.contains("Held back"), "{again}");
    assert!(again.contains("- a change\n- The pinned gh moves"));
    assert!(
        again.contains("2.104.0.\n\n### Adopter action\n\nNone.\n\n## v0.1.0"),
        "{again}"
    );
}

#[test]
fn the_changelog_takes_the_section_already_named_for_the_release() {
    let log =
        "# Changelog\n\n## Unreleased\n\n## v0.2.0 (2026-11-05)\n\n### Adopter action\n\nNone.\n";
    let out = changelog(
        log,
        Some("v0.2.0"),
        &[moved("jq", "1.8.1", "1.8.2")],
        &[held("Node", "22.2.0", "24.0.0")],
    )
    .unwrap();
    assert_eq!(
        out,
        "# Changelog\n\n## Unreleased\n\n## v0.2.0 (2026-11-05)\n\n### Changes\n\n- The pinned jq moves from 1.8.1 to 1.8.2.\n\n\
### Held back\n\n- Node 24.0.0 is out, a new major version. `host/versions.env` keeps 22.2.0: the move is a person's call.\n\n\
### Adopter action\n\nNone.\n"
    );
    assert!(changelog("# Changelog\n", None, &[], &[]).is_err());
}

/// A world of fixed answers. npm writes the lockfile it is given.
#[derive(Default)]
pub(crate) struct Fake {
    bodies: HashMap<String, Vec<u8>>,
    /// The code host's answers of each public project, by `owner/name`.
    gh: HashMap<String, fake::World>,
    unpacked: String,
    lock: String,
    cutoff: Option<String>,
    asked: RefCell<Vec<String>>,
    /// The roots tools/vendor-solid was run in.
    vendored: RefCell<Vec<PathBuf>>,
    vendor_error: Option<String>,
}

impl Fake {
    fn with(mut self, url: &str, body: impl Into<Vec<u8>>) -> Self {
        self.bodies.insert(url.to_string(), body.into());
        self
    }
    fn json(self, url: &str, body: serde_json::Value) -> Self {
        self.with(url, body.to_string())
    }
    /// The code host's answers of the public project `repo`.
    fn gh(mut self, repo: &str, world: fake::World) -> Self {
        self.gh.insert(repo.to_string(), world);
        self
    }

    /// The anonymous code host handle of `repo`, on the ports' fake.
    fn host(&self, repo: &str) -> Result<Box<dyn CodeHost + Send>, String> {
        let world = self
            .gh
            .get(repo)
            .ok_or_else(|| format!("the fake names no project {repo}"))?;
        fake::FakeSite::new(world)
            .code_host(&Actor::Anonymous, Caller::new("pins"))
            .map_err(|o| o.line().to_string())
    }
}

impl World for Fake {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.asked.borrow_mut().push(url.to_string());
        self.bodies
            .get(url)
            .cloned()
            .ok_or_else(|| format!("cannot get {url}"))
    }
    fn gh_releases(&self, repo: &str) -> Result<Page<Release>, String> {
        self.host(repo)?
            .releases(ALL_MAX)
            .map(Whole::into_items)
            .map(Page::of)
            .map_err(|o| o.line().to_string())
    }
    fn gh_tags(&self, repo: &str) -> Result<Page<Tag>, String> {
        self.host(repo)?
            .tags(ALL_MAX)
            .map(Whole::into_items)
            .map(Page::of)
            .map_err(|o| o.line().to_string())
    }
    fn unpack(&self, _: &[u8], member: &str) -> Result<String, String> {
        assert_eq!(member, "src/embedding/engine.rs");
        Ok(self.unpacked.clone())
    }
    fn npm_cutoff(&self) -> Option<String> {
        self.cutoff.clone()
    }
    fn npm_lock(&self, dir: &Path) -> Result<(), String> {
        fs::write(dir.join("package-lock.json"), &self.lock).map_err(|e| e.to_string())
    }
    fn vendor_solid(&self, root: &Path) -> Result<(), String> {
        self.vendored.borrow_mut().push(root.to_path_buf());
        self.vendor_error.clone().map_or(Ok(()), Err)
    }
}

const H1: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const DIGEST: &str = "sha256:2222222222222222222222222222222222222222222222222222222222222222";
const NEW_DIGEST: &str = "sha256:3333333333333333333333333333333333333333333333333333333333333333";
const REV: &str = "5c38ec7c405ec4b44b94cc5a9bb96e735b38267a";
const NEW_REV: &str = "614241f622f53c4eeff9890bdc4f31cfecc418b3";

/// The code host's answers of a tool's project: these releases, with a
/// prerelease beside them that no move may take.
fn gh_releases(tags: &[&str]) -> fake::World {
    tags.iter().fold(
        fake::World::new().release_as("v99.0.0", false, true, &[]),
        |w, t| w.release(t, &[]),
    )
}

/// The code host's answers of a project that makes no releases: these tags.
fn gh_tags(names: &[&str]) -> fake::World {
    let at = CommitId::new("f".repeat(40)).expect("a commit");
    names.iter().fold(fake::World::new(), |w, t| w.tag(t, &at))
}

/// Readers that refuse everything, for arguments that never reach the
/// site.
fn no_pages() -> Pages {
    (
        Box::new(|_: &str| Err(Outcome::Refused(Refusal::Unsupported)))
            as Box<super::curl::AnonReleases>,
        Box::new(|_: &str| Err(Outcome::Refused(Refusal::Unsupported)))
            as Box<super::curl::AnonTags>,
    )
}

/// The consumer's page readers over a fake world, of the shape the
/// console wires: the handle per read, its answer into the one page.
fn pages_of(world: fake::World) -> Pages {
    let world = std::sync::Arc::new(world);
    let r = {
        let world = world.clone();
        Box::new(move |_: &str| {
            let mut host =
                fake::FakeSite::new(&world).code_host(&Actor::Anonymous, Caller::new("pins"))?;
            Ok(Page::of(host.releases(ALL_MAX)?.into_items()))
        }) as Box<super::curl::AnonReleases>
    };
    let t = {
        let world = world.clone();
        Box::new(move |_: &str| {
            let mut host =
                fake::FakeSite::new(&world).code_host(&Actor::Anonymous, Caller::new("pins"))?;
            Ok(Page::of(host.tags(ALL_MAX)?.into_items()))
        }) as Box<super::curl::AnonTags>
    };
    (r, t)
}

/// A `curl` stub the test's world runs by its path: the PATH every other
/// test of this crate spawns by is never changed. Each stub call keeps its
/// arguments as one line in `log` and answers `url_prefix` with `body`;
/// any other call fails.
struct StubbedCurl {
    /// Keeps the stub's directory alive: the guard removes it when it drops.
    _dir: TestDir,
    /// The log line of each call, for the test to read.
    pub log: PathBuf,
    /// The stub, which the world runs.
    stub: PathBuf,
}

impl StubbedCurl {
    fn new(url_prefix: &str, body: &str) -> StubbedCurl {
        let dir = TestDir::short();
        let log = dir.join("curl.log");
        let script = format!(
            "#!/bin/sh\n\
             {{ sep=\"\"; for a in \"$@\"; do printf '%s%s' \"$sep\" \"$a\"; sep=\" \"; done; printf '\\n'; }} >> '{}'\n\
             for a in \"$@\"; do\n\
             \tcase $a in {url_prefix}*) printf '%s' '{body}'; exit 0 ;; esac\n\
             done\n\
             exit 7\n",
            log.display(),
            url_prefix = url_prefix,
            body = body,
        );
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).expect("the stub bin");
        let stub = bin.join("curl");
        // The executable is made by `install` in a child, never opened for
        // writing by this process: tehas_core::testing says why.
        tehas_core::testing::write_exe(&stub, script).expect("the stub");
        StubbedCurl {
            _dir: dir,
            log,
            stub,
        }
    }

    /// The stub's path, as the world runs it.
    fn path(&self) -> &str {
        self.stub.to_str().expect("a UTF-8 stub path")
    }

    /// Words for a read the stub should have answered: the stub and its
    /// mode, so a miss says what it was.
    pub fn said(&self, e: &str) -> String {
        let mode = fs::metadata(&self.stub)
            .map(|m| {
                format!(
                    "{:o}",
                    std::os::unix::fs::PermissionsExt::mode(&m.permissions())
                )
            })
            .unwrap_or_else(|e| format!("gone: {e}"));
        format!("{e}; stub {} mode {mode}", self.stub.display())
    }

    /// The kept lines of calls whose arguments name `needle`.
    pub fn lines(&self, needle: &str) -> Vec<String> {
        let text = fs::read_to_string(&self.log).unwrap_or_default();
        text.lines()
            .filter(|l| l.contains(needle))
            .map(String::from)
            .collect()
    }
}

#[test]
fn the_pins_curl_carries_no_credential_and_the_reads_go_on_the_port() {
    // The real Curl world, as main builds it: a closure of the wiring's
    // shape for the code host, curl for downloads. If a token block came
    // back into Curl::get, the kept arguments would carry a header and
    // this test would fail.
    let stub = StubbedCurl::new("https://pins-stub.invalid/", "pinned body");
    let pages = pages_of(gh_releases(&["v2.1.0"]));
    let world = super::Curl {
        pages: &pages,
        curl: stub.path(),
    };
    let url = "https://pins-stub.invalid/tool/tool.tgz";
    let got = world
        .get(url)
        .unwrap_or_else(|e| panic!("{}", stub.said(&e)));
    assert_eq!(got, b"pinned body");
    // The releases came on the port, not on curl. The fake's world also
    // holds a prerelease beside the one asked for: the whole answer comes
    // back and tools::versions does the pruning, so the read carries it.
    let releases = world.gh_releases("cli/cli").expect("the port answers");
    assert_eq!(
        releases
            .items
            .iter()
            .map(|r| r.tag.as_str())
            .collect::<Vec<_>>(),
        ["v99.0.0", "v2.1.0"]
    );
    let kept = stub.lines("pins-stub.invalid");
    assert_eq!(
        kept,
        [format!(
            "-fsSL --max-time 600 --retry 3 -A tehas-pins -w {} -K - {url}",
            super::LIMIT_OUT
        )],
        "the curl of a pins download, as it runs"
    );
    let said = kept[0].to_ascii_lowercase();
    for word in ["-h ", "authorization", "oauth", "token"] {
        assert!(
            !said.contains(word),
            "the pins curl carries {word}: {}",
            kept[0]
        );
    }
}

#[test]
fn a_refused_read_is_said_with_the_project_and_the_refusal_words() {
    // The wiring answers Err when it cannot make an anonymous reader at
    // all; the pins say it in our words, naming the project.
    let world = super::Curl {
        pages: &no_pages(),
        curl: "curl",
    };
    assert_eq!(
        world.gh_releases("cli/cli").unwrap_err(),
        "cannot read cli/cli: refused: not supported here"
    );
    assert_eq!(
        world.gh_tags("rust-lang/rustup").unwrap_err(),
        "cannot read rust-lang/rustup: refused: not supported here"
    );
}

#[test]
fn an_answer_over_the_bound_fails_closed_with_the_bound_words() {
    // Past ALL_MAX the whole list is not given: the read fails closed with
    // the bound's words, for tags and for releases alike.
    let many: Vec<String> = (0..=ALL_MAX.get()).map(|i| format!("1.0.{i}")).collect();
    let names: Vec<&str> = many.iter().map(String::as_str).collect();
    let pages = pages_of(gh_tags(&names));
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    assert_eq!(
        world.gh_tags("rust-lang/rustup").unwrap_err(),
        "cannot read rust-lang/rustup: the answer is longer than its bound"
    );
    let over = gh_releases(&many.iter().map(String::as_str).collect::<Vec<_>>());
    let pages = pages_of(over);
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    assert_eq!(
        world.gh_releases("cli/cli").unwrap_err(),
        "cannot read cli/cli: the answer is longer than its bound"
    );
    // Past the page's own count the consumer takes the page and no more:
    // the first hundred, in the order read, with the page flagged full.
    let some: Vec<&str> = names[..ALL_MAX.get() as usize].to_vec();
    let pages = pages_of(gh_tags(&some));
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    let page = world.gh_tags("rust-lang/rustup").expect("the page is read");
    assert_eq!(page.items.len(), PAGE as usize);
    assert!(page.full, "a list longer than the page is a full page");
    assert_eq!(page.items[0].name.as_str(), "1.0.0", "the order read");
}

/// The pins' words for a read of cli/cli that the anonymous handle
/// answers with `fault`.
fn said_of(fault: fake::Fault) -> String {
    let answers = gh_releases(&["v2.1.0"]);
    let faulty = fake::Faulty::new(fake::FakeSite::new(&answers))
        .on(fake::Op::CodeHost(fake::CodeHostOp::Releases), fault);
    let pages: Pages = (
        Box::new(move |_: &str| {
            let mut host = faulty.code_host(&Actor::Anonymous, Caller::new("pins"))?;
            Ok(Page::of(host.releases(ALL_MAX)?.into_items()))
        }) as Box<super::curl::AnonReleases>,
        no_pages().1,
    );
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    world.gh_releases("cli/cli").unwrap_err()
}

/// Every limit on an anonymous read is said in the same words, which hold
/// for each shape the handle answers `Spent` with: a spent budget with
/// GitHub's reset, the floor of a 429 with no rate headers, a secondary
/// limit's `retry-after` with a budget left, and a far reset held to the
/// hour. None of them is said as a spent budget that resets, and none as a
/// timeout (tehas-app/tehas-factory#4427).
#[test]
fn any_limit_on_an_anonymous_read_is_said_in_neutral_words() {
    for (until, at) in [
        (1_796_917_347, "2026-12-10T15:42:27Z"),
        (1_795_530_060, "2026-11-24T14:21:00Z"),
        (1_795_530_030, "2026-11-24T14:20:30Z"),
        (1_795_533_600, "2026-11-24T15:20:00Z"),
    ] {
        let spent = fake::Fault::Spent {
            pool: tehas_ports::Pool::Calls,
            until: tehas_ports::At::new(until),
        };
        assert_eq!(
            said_of(spent),
            format!(
                "cannot read cli/cli: GitHub limits reads from this address \
                 with no credential; try again after {at}"
            )
        );
    }
}

#[test]
fn a_read_that_timed_out_is_said_as_a_timeout() {
    let late = fake::Fault::TimeoutMaybe { applied: false };
    assert_eq!(
        said_of(late),
        "cannot read cli/cli: timed out; it may have been sent"
    );
}

/// A scripted `curl` the real reads run by their path, answering from
/// fixture text as the World's curl stubs do: each call keeps its
/// arguments as one line in the log and the four token variables it was
/// given as one line beside it; the read of a named url answers its body,
/// any other read fails as `curl -f` fails on a 404, so a stub that grants
/// nothing cannot pass as an answer. No law touches a network.
struct ScriptedCurl {
    /// Keeps the stub's directory alive: the guard removes it when it drops.
    _dir: TestDir,
    /// The log line of each call, for the law to read.
    log: PathBuf,
    /// The token lines each call kept.
    env_log: PathBuf,
    /// The stub, which the wiring runs.
    curl: PathBuf,
}

impl ScriptedCurl {
    /// A stub answering the url `url` with `body` for each pair given; a
    /// read of any other url fails as `curl -f` fails on a 404.
    fn new(answers: &[(&str, &str)]) -> ScriptedCurl {
        let dir = TestDir::short();
        let log = dir.join("read.log");
        let env_log = dir.join("read-env.log");
        let mut cases = String::from("\t:\n");
        for (url, body) in answers {
            cases.push_str(&format!(
                "\tcase $a in {url}*) printf '%s' '{body}'; exit 0 ;;\nesac\n"
            ));
        }
        let script = format!(
            "#!/bin/sh\n\
             {{ sep=\"\"; for a in \"$@\"; do printf '%s%s' \"$sep\" \"$a\"; sep=\" \"; done; printf '\\n'; }} >> '{}'\n\
             printf 'GH_TOKEN=%s GITHUB_TOKEN=%s GH_ENTERPRISE_TOKEN=%s GITHUB_ENTERPRISE_TOKEN=%s\\n' \"${{GH_TOKEN-}}\" \"${{GITHUB_TOKEN-}}\" \"${{GH_ENTERPRISE_TOKEN-}}\" \"${{GITHUB_ENTERPRISE_TOKEN-}}\" >> '{}'\n\
             for a in \"$@\"; do\n{cases}done\n\
             printf 'curl: (22) The requested URL returned error: 404\\n' >&2\n\
             exit 22\n",
            log.display(),
            env_log.display(),
        );
        let bin = dir.join("bin");
        fs::create_dir_all(&bin).expect("the stub bin");
        // The executable is made by `install` in a child, never opened for
        // writing by this process, as the curl stubs are.
        let curl = bin.join("curl");
        tehas_core::testing::write_exe(&curl, script).expect("the stub");
        ScriptedCurl {
            _dir: dir,
            log,
            env_log,
            curl,
        }
    }

    /// The stub's path, as the wiring runs it.
    fn path(&self) -> &str {
        self.curl.to_str().expect("a UTF-8 stub path")
    }

    /// The kept lines of calls whose arguments name `needle`.
    fn calls(&self, needle: &str) -> Vec<String> {
        let text = fs::read_to_string(&self.log).unwrap_or_default();
        text.lines()
            .filter(|l| l.contains(needle))
            .map(String::from)
            .collect()
    }

    /// The token lines the calls kept.
    fn tokens(&self) -> String {
        fs::read_to_string(&self.env_log).unwrap_or_default()
    }
}

/// The JSON array a releases read of these tags answers: each published
/// its own minute of 2026-11-01, neither a draft nor a prerelease, with no
/// files.
fn releases_json(tags: &[&str]) -> String {
    let items: Vec<String> = tags
        .iter()
        .enumerate()
        .map(|(i, t)| {
            format!(
                "{{\"id\":{},\"tag_name\":\"{t}\",\"name\":\"{t}\",\"draft\":false,\
                 \"prerelease\":false,\"published_at\":\"2026-11-01T{:02}:{:02}:00Z\",\
                 \"body\":\"\",\"html_url\":\"https://github.com/p/p/releases/tag/{t}\",\
                 \"assets\":[]}}",
                i + 1,
                i / 60,
                i % 60
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// The JSON array a tags read of these names answers, each at its own
/// commit.
fn tags_json(names: &[&str]) -> String {
    let items: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(i, t)| {
            format!(
                "{{\"name\":\"{t}\",\"commit\":{{\"sha\":\"{:040x}\"}}}}",
                i + 1
            )
        })
        .collect();
    format!("[{}]", items.join(","))
}

/// The scripted curl's answers of every project the pins name, mirroring
/// what `sources()` gives the Fake: each tool's project releases, and
/// rustup's tags, each the one page its read asks.
fn curl_answers() -> Vec<(String, String)> {
    vec![
        (read_url("cli/cli", "releases"), releases_json(&["v2.1.0"])),
        (
            read_url("oven-sh/bun", "releases"),
            releases_json(&["bun-v1.1.0"]),
        ),
        (
            read_url("koalaman/shellcheck", "releases"),
            releases_json(&["v0.11.0", "v0.12.0"]),
        ),
        (
            read_url("jqlang/jq", "releases"),
            releases_json(&["jq-1.8.2"]),
        ),
        (
            read_url("rust-lang/rust", "releases"),
            releases_json(&["1.99.1"]),
        ),
        (read_url("rust-lang/rustup", "tags"), tags_json(&["1.29.2"])),
        (
            read_url("DeusData/codebase-memory-mcp", "releases"),
            releases_json(&["v0.12.1"]),
        ),
        (
            read_url("google/osv-scanner", "releases"),
            releases_json(&["v2.7.0", "v2.7.1"]),
        ),
        (
            read_url("nextest-rs/nextest", "releases"),
            releases_json(&[
                "cargo-nextest-0.9.1",
                "cargo-nextest-0.9.2",
                "nextest-runner-0.99.0",
            ]),
        ),
    ]
}

/// The Fake of the npm, nodejs, crates.io and Docker reads whose code
/// host reads run the real wiring: the plain anonymous curl call of the
/// wiring's program, said by the Curl world in the pins' words, as main
/// wires it.
struct CurlWorld {
    fake: Fake,
    curl: AnonCurl,
}

impl World for CurlWorld {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.fake.get(url)
    }
    fn gh_releases(&self, repo: &str) -> Result<Page<Release>, String> {
        super::Curl {
            pages: &self.curl.pages(),
            curl: "curl",
        }
        .gh_releases(repo)
    }
    fn gh_tags(&self, repo: &str) -> Result<Page<Tag>, String> {
        super::Curl {
            pages: &self.curl.pages(),
            curl: "curl",
        }
        .gh_tags(repo)
    }
    fn unpack(&self, archive: &[u8], member: &str) -> Result<String, String> {
        self.fake.unpack(archive, member)
    }
    fn npm_cutoff(&self) -> Option<String> {
        self.fake.npm_cutoff()
    }
    fn npm_lock(&self, dir: &Path) -> Result<(), String> {
        self.fake.npm_lock(dir)
    }
    fn vendor_solid(&self, root: &Path) -> Result<(), String> {
        self.fake.vendor_solid(root)
    }
}

/// The answers as `(&str, &str)` pairs, for the stub's constructor.
fn as_pairs(answers: &[(String, String)]) -> Vec<(&str, &str)> {
    answers
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect()
}

#[test]
fn a_releases_answer_of_two_releases_reads_into_the_ports_shapes_in_the_order_read() {
    let body = json!([
        {"id": 7, "tag_name": "v2.1.0", "name": "Two one zero", "draft": false,
         "prerelease": false, "published_at": "2026-11-01T00:00:00Z", "body": "notes one",
         "html_url": "https://github.com/cli/cli/releases/tag/v2.1.0",
         "assets": [{"id": 70, "name": "tool.bin", "size": 12}]},
        {"id": 8, "tag_name": "v2.2.0-beta.1", "name": null, "draft": false,
         "prerelease": true, "published_at": null, "body": null,
         "html_url": "https://github.com/cli/cli/releases/tag/v2.2.0-beta.1",
         "assets": []},
    ])
    .to_string();
    let stub = ScriptedCurl::new(&[(&read_url("cli/cli", "releases"), &body)]);
    let mut host = (AnonCurl::at(stub.path()).anon())("cli/cli").expect("a handle");
    let got = host
        .releases(ALL_MAX)
        .expect("the answer reads")
        .into_items();
    assert_eq!(
        got.iter().map(|r| r.tag.as_str()).collect::<Vec<_>>(),
        ["v2.1.0", "v2.2.0-beta.1"],
        "the order the site answered, not a sorted one"
    );
    let first = &got[0];
    assert_eq!(first.id.as_str(), "7");
    assert_eq!(first.title, "Two one zero");
    assert!(!first.draft && !first.prerelease);
    assert_eq!(
        first.published,
        Some(tehas_ports::At::new(
            tehas_core::time::from_iso("2026-11-01T00:00:00Z").expect("a time")
        ))
    );
    assert_eq!(first.notes, "notes one");
    assert_eq!(
        first.link.as_str(),
        "https://github.com/cli/cli/releases/tag/v2.1.0"
    );
    assert_eq!(first.files.len(), 1);
    assert_eq!(first.files[0].name.as_str(), "tool.bin");
    assert_eq!(first.files[0].size, 12);
    let second = &got[1];
    assert!(second.title.is_empty() && second.notes.is_empty());
    assert!(second.prerelease);
    assert_eq!(second.published, None);
    assert!(second.files.is_empty());
}

#[test]
fn a_tags_answer_reads_into_the_ports_shapes_in_the_order_read() {
    let stub = ScriptedCurl::new(&[(
        &read_url("rust-lang/rustup", "tags"),
        tags_json(&["1.29.2", "1.28.0"]).as_str(),
    )]);
    let mut host = (AnonCurl::at(stub.path()).anon())("rust-lang/rustup").expect("a handle");
    let got = host.tags(ALL_MAX).expect("the answer reads").into_items();
    assert_eq!(
        got.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(),
        ["1.29.2", "1.28.0"]
    );
    assert_eq!(got[0].commit.as_str(), format!("{:040x}", 1));
    assert_eq!(got[1].commit.as_str(), format!("{:040x}", 2));
    // The list names no tag's time and no annotation.
    assert_eq!(got[0].at, None);
    assert!(!got[0].annotated);
}

#[test]
fn each_project_is_asked_once_per_run_however_many_tools_name_it() {
    let releases_url = read_url("cli/cli", "releases");
    let tags_url = read_url("cli/cli", "tags");
    let stub = ScriptedCurl::new(&[(&releases_url, releases_json(&["v2.1.0"]).as_str())]);
    let curl = AnonCurl::at(stub.path());
    let pages = curl.pages();
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    for _ in 0..3 {
        let got = world.gh_releases("cli/cli").expect("the read answers");
        assert_eq!(got.items.len(), 1);
    }
    assert_eq!(
        stub.calls(&releases_url).len(),
        1,
        "the second and third asking came from the first answer, with no second child"
    );
    // The tags of the same project are the run's one tags read, asked
    // once per run too, however many times it is asked and whatever the
    // answer was.
    let no_tags = ScriptedCurl::new(&[]);
    let curl = AnonCurl::at(no_tags.path());
    let pages = curl.pages();
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    for _ in 0..2 {
        assert!(world.gh_tags("cli/cli").is_err(), "the stub grants no tags");
    }
    assert_eq!(
        no_tags.calls(&tags_url).len(),
        1,
        "the failed tags read was asked of the site once per run"
    );
}

#[test]
fn a_broken_answer_is_refused_with_a_line_naming_the_project() {
    // An answer that is no JSON array: refused by the Curl world in the
    // pins' words, naming the project, and once asked per run however
    // many times it is asked again.
    let url = read_url("cli/cli", "releases");
    let stub = ScriptedCurl::new(&[(&url, "not json at all")]);
    let curl = AnonCurl::at(stub.path());
    let pages = curl.pages();
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    assert_eq!(
        world.gh_releases("cli/cli").unwrap_err(),
        "cannot read cli/cli: the answer does not read"
    );
    assert_eq!(
        world.gh_releases("cli/cli").unwrap_err(),
        "cannot read cli/cli: the answer does not read"
    );
    assert_eq!(
        stub.calls(&url).len(),
        1,
        "the broken first answer served the second asking, with no second child"
    );
    let said = read_array(stub.path(), &url).unwrap_err().said;
    assert_eq!(said, format!("cannot get {url}: the answer does not read"));
    // An item that misses its tag does not read either.
    let stub = ScriptedCurl::new(&[(&url, "[{\"id\": 1}]")]);
    let curl = AnonCurl::at(stub.path());
    let pages = curl.pages();
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    assert_eq!(
        world.gh_releases("cli/cli").unwrap_err(),
        "cannot read cli/cli: the answer does not read"
    );
    // A read the site did not grant fails closed too, said as the
    // operations library says a curl that came back with a status.
    let stub = ScriptedCurl::new(&[]);
    let curl = AnonCurl::at(stub.path());
    let pages = curl.pages();
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    assert_eq!(
        world.gh_releases("cli/cli").unwrap_err(),
        "cannot read cli/cli: not found, or not visible to this actor"
    );
}

#[test]
fn a_missing_program_is_a_failure_naming_curl() {
    // The wiring's program is the curl on the PATH, and a law hands its
    // scripted fake to that field by its path.
    assert_eq!(AnonCurl::on_path().curl, "curl");
    let said = read_array(
        "/nonexistent/tehas-pins-curl",
        &read_url("cli/cli", "releases"),
    )
    .unwrap_err()
    .said;
    assert!(
        said.starts_with("cannot run /nonexistent/tehas-pins-curl"),
        "{said}"
    );
    // On the ports' road the run fails closed with the neutral words.
    let curl = AnonCurl::at("/nonexistent/tehas-pins-curl");
    let pages = curl.pages();
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    assert_eq!(
        world.gh_releases("cli/cli").unwrap_err(),
        "cannot read cli/cli: the site could not be reached"
    );
}

#[test]
fn the_unserved_methods_of_the_anon_curl_handle_refuse_with_no_child_started() {
    // A stub that grants nothing: were any method to start a child, its
    // call would stand in the log.
    let stub = ScriptedCurl::new(&[]);
    let mut host = (AnonCurl::at(stub.path()).anon())("cli/cli").expect("a handle");
    let refused = Outcome::Refused(Refusal::Unsupported);
    let commit = CommitId::new("f".repeat(40)).expect("a commit");
    let tag = tehas_ports::TagName::new("v1.0.0").expect("a tag");
    assert_eq!(host.facts().unwrap_err(), refused);
    assert_eq!(
        host.branch(&Branch::new("main").expect("a branch"))
            .unwrap_err(),
        refused
    );
    assert_eq!(
        host.file(
            &RepoPath::new("README.md").expect("a path"),
            &Rev::Commit(commit.clone()),
            1024,
        )
        .unwrap_err(),
        refused
    );
    assert_eq!(
        host.changes(&ChangeFilter::default(), ALL_MAX).unwrap_err(),
        refused
    );
    let no = ChangeNo::new(7).expect("a number");
    assert_eq!(host.change(no, ALL_MAX).unwrap_err(), refused);
    assert_eq!(host.changed_files(no, ALL_MAX).unwrap_err(), refused);
    assert_eq!(
        host.activity(no, Window::Whole(ALL_MAX)).unwrap_err(),
        refused
    );
    assert_eq!(host.checks(&commit, None).unwrap_err(), refused);
    assert_eq!(
        host.recent_tags(NonZeroU32::new(5).expect("five"))
            .unwrap_err(),
        refused
    );
    assert_eq!(host.resolve_tag(&tag).unwrap_err(), refused);
    assert_eq!(
        host.recent_releases(NonZeroU32::new(5).expect("five"))
            .unwrap_err(),
        refused
    );
    assert_eq!(host.latest_release().unwrap_err(), refused);
    assert_eq!(host.release(&tag).unwrap_err(), refused);
    assert_eq!(
        host.download(
            &tag,
            &tehas_ports::FileName::new("x.bin").expect("a file"),
            1024,
            &mut std::io::sink()
        )
        .unwrap_err(),
        refused
    );
    assert_eq!(
        host.archive(&commit, 1024, &mut std::io::sink())
            .unwrap_err(),
        refused
    );
    assert_eq!(host.delta(None, ALL_MAX).unwrap_err(), refused);
    assert_eq!(host.remote(Access::Fetch).unwrap_err(), refused);
    // The report and cite duties answer empty, as unserved names do.
    assert!(host.take_reports().unwrap().is_empty());
    assert_eq!(host.cite(&Cite::Account(Login::new("someone"))), "");
    assert_eq!(host.link(&Cite::Account(Login::new("someone"))), None);
    assert!(
        stub.calls("").is_empty(),
        "a method started a child: {:?}",
        stub.calls("")
    );
}

#[test]
fn the_curl_child_starts_with_no_token_and_its_argv_carries_no_credential() {
    // The task program never sets, reads, or forwards a credential for
    // these reads: even with the account's token variables in the air,
    // the child is started without them; `-q` stands first, so the
    // person's curl file is never read; and no argument of the family
    // asks for a header, an authorization or the netrc.
    let url = read_url("cli/cli", "releases");
    let stub = ScriptedCurl::new(&[(&url, releases_json(&["v2.1.0"]).as_str())]);
    std::env::set_var("GH_TOKEN", "tehas-pins-law-token");
    std::env::set_var("GITHUB_TOKEN", "tehas-pins-law-token-two");
    std::env::set_var("GH_ENTERPRISE_TOKEN", "tehas-pins-law-token-three");
    std::env::set_var("GITHUB_ENTERPRISE_TOKEN", "tehas-pins-law-token-four");
    let curl = AnonCurl::at(stub.path());
    let pages = curl.pages();
    let world = super::Curl {
        pages: &pages,
        curl: "curl",
    };
    let got = world.gh_releases("cli/cli");
    std::env::remove_var("GH_TOKEN");
    std::env::remove_var("GITHUB_TOKEN");
    std::env::remove_var("GH_ENTERPRISE_TOKEN");
    std::env::remove_var("GITHUB_ENTERPRISE_TOKEN");
    assert!(got.is_ok(), "{:?}", got.unwrap_err());
    let kept = stub.tokens();
    assert_eq!(
        kept, "GH_TOKEN= GITHUB_TOKEN= GH_ENTERPRISE_TOKEN= GITHUB_ENTERPRISE_TOKEN=\n",
        "a token rode the read"
    );
    // The argv is the World's curl family with `-q` first and the read
    // url, and nothing else: one call, no header, no netrc, no second
    // page asked of the run.
    let lines = stub.calls("api.github.com");
    assert_eq!(
        lines,
        [format!(
            "-q -fsSL --max-time 600 --retry 3 -A tehas-pins -w {} -K - {url}",
            super::LIMIT_OUT
        )],
        "the pins read as it runs"
    );
    let line = &lines[0];
    assert!(
        line.starts_with("-q "),
        "the personal curl file could be read: {line}"
    );
    let said = line.to_ascii_lowercase();
    for word in [
        "-h ",
        "--header",
        "authorization",
        "netrc",
        "token",
        "oauth",
        "paginate",
    ] {
        assert!(!said.contains(word), "the read carries {word}: {line}");
    }
}

#[test]
fn the_pins_check_reads_the_pins_through_the_real_wiring() {
    // Not only through the old fake handle: the check's releases and
    // tags come over the real AnonCurl, run against the scripted curl,
    // with the npm, nodejs, crates.io and Docker reads still the Fake's.
    let answers = curl_answers();
    let stub = ScriptedCurl::new(&as_pairs(&answers));
    let dir = tree();
    let world = CurlWorld {
        fake: sources(),
        curl: AnonCurl::at(stub.path()),
    };
    let lines = check(&dir, &world).unwrap();
    for want in [
        "Node 22.1.0 22.2.0 held 24.0.0",
        "gh 2.1.0 2.1.0",
        "shellcheck 0.11.0 0.12.0",
        "jq 1.8.2 1.8.2",
        "rustup 1.29.2 1.29.2",
        "OSV-Scanner 2.7.0 2.7.1",
        "cargo-nextest 0.9.1 0.9.2",
    ] {
        assert!(lines.contains(&want.to_string()), "{want}: {lines:?}");
    }
    // The budget kept: a second run of the check over the same wiring
    // asks the site nothing more, and the first asked each read url once.
    let lines2 = check(&tree(), &world).unwrap();
    assert_eq!(lines2, lines);
    for (url, _) in &answers {
        assert_eq!(
            stub.calls(url).len(),
            1,
            "{url} was asked more than once per run"
        );
    }
    // No code host read went through the World's curl.
    assert!(world
        .fake
        .asked
        .borrow()
        .iter()
        .all(|u| !u.starts_with("https://api.github")));
}

#[test]
fn the_pins_move_reads_the_pins_through_the_real_wiring() {
    let answers = curl_answers();
    let stub = ScriptedCurl::new(&as_pairs(&answers));
    let dir = tree();
    let world = CurlWorld {
        fake: Fake {
            unpacked: vipune_engine(NEW_REV),
            lock: lock("1.5.0"),
            ..sources()
        },
        curl: AnonCurl::at(stub.path()),
    };
    let out = run(&dir, Some("v0.3.0"), &world).unwrap();
    assert_eq!(
        out,
        [
            "moved Node: 22.1.0 to 22.2.0",
            "moved shellcheck: 0.11.0 to 0.12.0",
            "moved Pi: 1.4.0 to 1.5.0",
            &format!("moved vipune model: {REV} to {NEW_REV}"),
            "moved vipune: 0.15.0 to 0.20.2",
            "moved OSV-Scanner: 2.7.0 to 2.7.1",
            "moved cargo-nextest: 0.9.1 to 0.9.2",
            "moved tsc: 7.0.2 to 7.0.3",
            "moved Caddy: 2.11.7 to 2.11.8",
            "held Node: 22.2.0, 24.0.0 is out",
            "held Pi: 1.5.0, 2.0.0 is out",
            "held tsc: 7.0.3, 8.0.0 is out",
        ]
    );
    let env = fs::read_to_string(dir.join("host/versions.env")).unwrap();
    assert_eq!(env_get(&env, "GH_VERSION").as_deref(), Some("2.1.0"));
    for (url, _) in &answers {
        assert_eq!(
            stub.calls(url).len(),
            1,
            "{url} was asked more than once per run"
        );
    }
}

#[test]
fn check_refuses_in_its_own_words_when_a_read_fails() {
    // The stub grants nothing: every tool whose source is the code host
    // says so, in the pins' words, naming the project.
    let stub = ScriptedCurl::new(&[]);
    let world = CurlWorld {
        fake: sources(),
        curl: AnonCurl::at(stub.path()),
    };
    let e = check(&tree(), &world).unwrap_err();
    assert!(e.starts_with("gh: cannot read cli/cli: "), "{e}");
}

#[test]
fn a_full_page_is_answered_bounded_and_never_none() {
    // The read asks one page of a hundred, never a paginated one. A page
    // that comes back full cannot say the list ends there: it is a
    // bounded read, said as the ports say a read cut past its bound,
    // never vouched whole and never answered as none — asked at its own
    // count and asked past the page's reach, as the pins ask it, alike.
    // A page with room left is the whole list, in the order read.
    let many: Vec<String> = (0..100).map(|i| format!("v1.0.{i}")).collect();
    let names: Vec<&str> = many.iter().map(String::as_str).collect();
    let url = read_url("cli/cli", "releases");
    let stub = ScriptedCurl::new(&[(&url, &releases_json(&names))]);
    let curl = AnonCurl::at(stub.path());
    let hundred = Bound::new(100).expect("a hundred");
    let mut host = (curl.anon())("cli/cli").expect("a handle");
    assert_eq!(
        host.releases(hundred).unwrap_err(),
        Outcome::Unread(Unread::Cut),
        "a full page was vouched whole at the bound it exhausts"
    );
    // The pins' own ask goes past the page's reach, and the full page is
    // the same bounded read there: the vouch of a whole list stands only
    // for a page with room left, never as none either.
    let mut host = (curl.anon())("cli/cli").expect("a handle");
    assert_eq!(
        host.releases(ALL_MAX).unwrap_err(),
        Outcome::Unread(Unread::Cut),
        "a full page was vouched whole past the bound it was asked at"
    );
    // The one page of the run was the only child the budget let out.
    assert_eq!(stub.calls("api.github.com").len(), 1, "a second child ran");
    // A page with room left is the whole list, in the order read.
    let some: Vec<&str> = names[..99].to_vec();
    let stub = ScriptedCurl::new(&[(&url, &releases_json(&some))]);
    let mut host = (AnonCurl::at(stub.path()).anon())("cli/cli").expect("a handle");
    assert_eq!(
        host.releases(ALL_MAX)
            .expect("room left on the page is a whole list")
            .items()
            .len(),
        99
    );
    // The tags answer the same way, at both asks.
    let tags_url = read_url("rust-lang/rustup", "tags");
    let stub = ScriptedCurl::new(&[(&tags_url, tags_json(&names).as_str())]);
    let curl = AnonCurl::at(stub.path());
    let mut host = (curl.anon())("rust-lang/rustup").expect("a handle");
    assert_eq!(
        host.tags(hundred).unwrap_err(),
        Outcome::Unread(Unread::Cut),
        "a full tags page was vouched whole at the bound it exhausts"
    );
    let mut host = (curl.anon())("rust-lang/rustup").expect("a handle");
    assert_eq!(
        host.tags(ALL_MAX).unwrap_err(),
        Outcome::Unread(Unread::Cut),
        "a full tags page was vouched whole past the bound it was asked at"
    );
}

/// The answers with cli/cli answering a page of exactly a hundred
/// releases, the pinned `v2.1.0` among them or a later major alone.
fn full_page_answers(with_pin: bool) -> Vec<(String, String)> {
    let mut names: Vec<String> = (0..99).map(|i| format!("v9.0.{i}")).collect();
    names.push(if with_pin {
        "v2.1.0".to_string()
    } else {
        "v9.0.99".to_string()
    });
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let mut answers = curl_answers();
    answers[0] = (read_url("cli/cli", "releases"), releases_json(&names));
    answers
}

/// The check over a cli/cli that answers a full page, pin or none.
fn check_with_full_page(with_pin: bool) -> Result<Vec<String>, String> {
    let answers = full_page_answers(with_pin);
    let stub = ScriptedCurl::new(&as_pairs(&answers));
    let world = CurlWorld {
        fake: sources(),
        curl: AnonCurl::at(stub.path()),
    };
    check(&tree(), &world)
}

#[test]
fn a_full_page_carrying_the_pin_is_read_and_the_check_says_how_far_it_read() {
    // The newest pins, not the whole list: the check names the pin and
    // its line says how far the read went.
    let lines = check_with_full_page(true).expect("the page carries the pin");
    let line = lines
        .iter()
        .find(|l| l.starts_with("gh "))
        .expect("the gh line");
    assert!(line.starts_with("gh 2.1.0 2.1.0"), "{line}");
    assert!(
        line.ends_with(" (read 100)"),
        "the line hides the reach: {line}"
    );
}

#[test]
fn a_full_page_without_the_pin_is_refused_as_older_and_never_as_absent() {
    // A pin older than the page is a refusal that says so, never the
    // words of none: the list may continue past what was read.
    let e = check_with_full_page(false).unwrap_err();
    assert!(
        e.starts_with("gh: none of the newest 100 releases of cli/cli"),
        "{e}"
    );
    assert!(e.contains("refused, not said absent"), "{e}");
    assert!(
        !e.contains("lists no release"),
        "a full page said none: {e}"
    );
}

#[test]
fn a_short_page_without_the_pin_may_be_answered_as_none() {
    // A page with room left is the whole list: a pin it does not carry
    // is absent, and the check is free to say so.
    let mut answers = curl_answers();
    answers[0] = (read_url("cli/cli", "releases"), releases_json(&[]));
    let stub = ScriptedCurl::new(&as_pairs(&answers));
    let world = CurlWorld {
        fake: sources(),
        curl: AnonCurl::at(stub.path()),
    };
    let e = check(&tree(), &world).unwrap_err();
    assert!(e.contains("lists no release"), "{e}");
}

fn npm(versions: &[&str]) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for v in versions {
        map.insert(v.to_string(), json!({}));
    }
    map.insert("9.0.0".into(), json!({"deprecated": "no"}));
    let times: serde_json::Map<_, _> = versions
        .iter()
        .enumerate()
        .map(|(i, v)| {
            (
                v.to_string(),
                json!(format!("2026-10-0{}T08:00:00.000Z", i + 1)),
            )
        })
        .collect();
    json!({ "versions": map, "time": times })
}

const TSC_TARBALL: &str =
    "https://registry.npmjs.org/@typescript/typescript-linux-x64/-/typescript-linux-x64-7.0.3.tgz";

fn sha512(body: &[u8]) -> String {
    use sha2::{Digest, Sha512};
    format!("sha512-{}", tehas_core::file::base64(&Sha512::digest(body)))
}

/// npm's document of the tsc package: 7.0.3's tarball has `integrity`, and a
/// prerelease and a later major are out beside it.
fn tsc_doc(integrity: &str) -> serde_json::Value {
    let mut doc = npm(&["7.0.2", "7.0.3", "7.1.0-dev.20261121.1", "8.0.0"]);
    doc["versions"]["7.0.3"]["dist"] = json!({ "integrity": integrity });
    doc
}

fn crate_versions(versions: &[(&str, bool)]) -> serde_json::Value {
    json!({ "versions": versions.iter().map(|(n, y)| json!({"num": n, "yanked": y})).collect::<Vec<_>>() })
}

/// Every source answering with what is pinned, the pins of a tree at
/// `root`, and the changes the tests make on top.
fn sources() -> Fake {
    Fake::default()
        .json("https://nodejs.org/dist/index.json", json!([{"version": "v22.1.0"}, {"version": "v24.0.0"}, {"version": "v22.2.0"}]))
        .with(
            "https://nodejs.org/dist/v22.2.0/SHASUMS256.txt",
            format!("{}  node-v22.2.0-linux-arm64.tar.xz\n{H1}  node-v22.2.0-linux-x64.tar.xz\n", "9".repeat(64)),
        )
        .gh("cli/cli", gh_releases(&["v2.1.0"]))
        .gh("oven-sh/bun", gh_releases(&["bun-v1.1.0"]))
        .gh("koalaman/shellcheck", gh_releases(&["v0.11.0", "v0.12.0"]))
        .with("https://github.com/koalaman/shellcheck/releases/download/v0.12.0/shellcheck-v0.12.0.linux.x86_64.tar.xz", "tarball")
        .gh("jqlang/jq", gh_releases(&["jq-1.8.2"]))
        .gh("rust-lang/rust", gh_releases(&["1.99.1"]))
        .gh("rust-lang/rustup", gh_tags(&["1.29.2"]))
        .gh("DeusData/codebase-memory-mcp", gh_releases(&["v0.12.1"]))
        .gh("google/osv-scanner", gh_releases(&["v2.7.0", "v2.7.1"]))
        .with(
            "https://github.com/google/osv-scanner/releases/download/v2.7.1/osv-scanner_SHA256SUMS",
            format!("{H1}  osv-scanner_linux_amd64\n"),
        )
        .gh("nextest-rs/nextest", gh_releases(&["cargo-nextest-0.9.1", "cargo-nextest-0.9.2", "nextest-runner-0.99.0"]))
        .with("https://github.com/nextest-rs/nextest/releases/download/cargo-nextest-0.9.2/cargo-nextest-0.9.2-x86_64-unknown-linux-gnu.tar.gz", "nextest tarball")
        .json("https://registry.npmjs.org/@earendil-works%2Fpi-coding-agent", npm(&["1.4.0", "1.5.0", "2.0.0"]))
        .json("https://registry.npmjs.org/ctx7", npm(&["0.8.2"]))
        .json("https://registry.npmjs.org/parallel-web-cli", npm(&["0.9.4"]))
        .json("https://registry.npmjs.org/playwright", npm(&["1.64.1"]))
        .json("https://registry.npmjs.org/@typescript%2Ftypescript-linux-x64", tsc_doc(&sha512(b"tsc tarball")))
        .with(TSC_TARBALL, "tsc tarball")
        .json("https://crates.io/api/v1/crates/vipune", crate_versions(&[("0.15.0", false), ("0.20.2", false), ("0.20.3", true)]))
        .with("https://crates.io/api/v1/crates/vipune/0.20.2/download", "crate")
        .json(
            &format!("https://huggingface.co/api/models/BAAI/bge-small-en-v1.5/tree/{NEW_REV}/onnx"),
            json!([{"path": "onnx/model.onnx", "lfs": {"oid": H1}}]),
        )
        .with(&format!("https://huggingface.co/BAAI/bge-small-en-v1.5/resolve/{NEW_REV}/tokenizer.json"), "tokens")
        .json("https://crates.io/api/v1/crates/double-o", crate_versions(&[("0.5.0", false)]))
        .json(
            "https://hub.docker.com/v2/repositories/library/caddy/tags?page_size=100&name=2.",
            json!({"results": [{"name": "2.11.7"}, {"name": "2.11.8-alpine"}], "next": "https://hub.docker.com/page2"}),
        )
        .json("https://hub.docker.com/page2", json!({"results": [{"name": "2.11.8"}], "next": null}))
        .json("https://hub.docker.com/v2/repositories/library/caddy/tags/2.11.8", json!({"digest": NEW_DIGEST}))
        .json("https://registry.npmjs.org/solid-js", solid_doc("solid-js", &[("2.0.3", json!({}))]))
        .json("https://registry.npmjs.org/@solidjs%2Fsignals", solid_doc("@solidjs/signals", &[("2.0.3", json!({}))]))
        .json("https://registry.npmjs.org/@solidjs%2Fweb", solid_doc("@solidjs/web", &[("2.0.3", json!({"solid-js": "^2.0.3"}))]))
        .json("https://registry.npmjs.org/@solidjs%2Fhtml", solid_doc("@solidjs/html", &[("2.0.1", json!({"@solidjs/web": "^2.0.3"}))]))
}

/// The head a tag law carries so the move of the pinned tools runs in the
/// tag process for real, and the world it reads: every pin at the newest
/// its source has, `jq` alone at `jq_from`, so `jq` is the only tool the
/// move takes and no other source is asked for more than its one page. The
/// kit's Solid stands at what npm has, so its bundle is not rebuilt. The
/// files are relative to the tree root; the law writes them under its head.
pub(crate) fn moving_rig(jq_from: &str) -> (Fake, Vec<(&'static str, String)>) {
    let env = format!(
        "# header\nNODE_VERSION=22.2.0\nGH_VERSION=2.1.0\nBUN_VERSION=1.1.0\nSHELLCHECK_VERSION=0.12.0\nJQ_VERSION={jq_from}\n\
PI_VERSION=1.5.0\nCTX7_VERSION=0.8.2\nPARALLEL_CLI_VERSION=0.9.4\nPLAYWRIGHT_VERSION=1.64.1\nRUST_VERSION=1.99.1\n\
RUSTUP_VERSION=1.29.2\nVIPUNE_VERSION=0.20.2\nVIPUNE_MODEL=BAAI/bge-small-en-v1.5\nVIPUNE_MODEL_REVISION={REV}\n\
OO_VERSION=0.5.0\nCBM_VERSION=0.12.1\nOSV_SCANNER_VERSION=2.7.1\nNEXTEST_VERSION=0.9.2\nTSC_VERSION=7.0.3\n\
CADDY_VERSION=2.11.8\nCADDY_DIGEST={DIGEST}\nJQ_SHA256=hh\n"
    );
    (
        sources().with(
            "https://github.com/jqlang/jq/releases/download/jq-1.8.2/sha256sum.txt",
            format!("{H1}  jq-linux-amd64\n"),
        ),
        vec![
            ("host/versions.env", env),
            ("host/npm/pi/package.json", "{\n  \"dependencies\": {\n    \"@earendil-works/pi-coding-agent\": \"1.5.0\"\n  }\n}\n".to_string()),
            (super::solid::MAIN_RS, SOLID_MAIN.to_string()),
        ],
    )
}

/// The same head at its full newest: no tool moves and none is held back,
/// so the move writes nothing anywhere. The three sources that had a later
/// major out in `sources` answer at their newest of the pinned major alone.
pub(crate) fn newest_rig() -> (Fake, Vec<(&'static str, String)>) {
    let (rig, files) = moving_rig("1.8.2");
    let mut tsc = npm(&["7.0.2", "7.0.3"]);
    tsc["versions"]["7.0.3"]["dist"] = json!({ "integrity": sha512(b"tsc tarball") });
    let rig = rig
        .json(
            "https://nodejs.org/dist/index.json",
            json!([{"version": "v22.1.0"}, {"version": "v22.2.0"}]),
        )
        .json(
            "https://registry.npmjs.org/@earendil-works%2Fpi-coding-agent",
            npm(&["1.4.0", "1.5.0"]),
        )
        .json(
            "https://registry.npmjs.org/@typescript%2Ftypescript-linux-x64",
            tsc,
        );
    (rig, files)
}

/// A world that answers nothing: for a law whose run must never ask the
/// site, every reading is an error of its own and every command a miss.
pub(crate) fn mute_rig() -> Fake {
    Fake::default()
}

fn tree() -> TestDir {
    let dir = TestDir::new("pins");
    let env = format!(
        "# header\nNODE_VERSION=22.1.0\nGH_VERSION=2.1.0\nBUN_VERSION=1.1.0\nSHELLCHECK_VERSION=0.11.0\nJQ_VERSION=1.8.2\n\
PI_VERSION=1.4.0\nCTX7_VERSION=0.8.2\nPARALLEL_CLI_VERSION=0.9.4\nPLAYWRIGHT_VERSION=1.64.1\nRUST_VERSION=1.99.1\n\
RUSTUP_VERSION=1.29.2\nVIPUNE_VERSION=0.15.0\nVIPUNE_MODEL=BAAI/bge-small-en-v1.5\nVIPUNE_MODEL_REVISION={REV}\n\
OO_VERSION=0.5.0\nCBM_VERSION=0.12.1\nOSV_SCANNER_VERSION=2.7.0\nNEXTEST_VERSION=0.9.1\nNEXTEST_SHA256=hh\nTSC_VERSION=7.0.2\nTSC_SHA256=gg\nNODE_SHA256=aa\nSHELLCHECK_SHA256=bb\nVIPUNE_MODEL_SHA256_ONNX=cc\n\
VIPUNE_MODEL_SHA256_TOKENIZER=dd\nPI_LOCK_SHA256=ee\nOSV_SCANNER_SHA256=ff\nCADDY_VERSION=2.11.7\nCADDY_DIGEST={DIGEST}\n"
    );
    for (path, text) in [
        ("host/versions.env", env),
        ("CHANGELOG.md", "# Changelog\n\n## Unreleased\n\n### Adopter action\n\nNone.\n".to_string()),
        ("host/npm/pi/package.json", "{\n  \"dependencies\": {\n    \"@earendil-works/pi-coding-agent\": \"1.4.0\"\n  }\n}\n".to_string()),
        ("host/edge/docs.compose.yaml", format!("    # caddy 2.11.7, named by digest\n    image: caddy@{DIGEST}\n")),
        ("host/edge/router.compose.yaml", format!("    # caddy 2.11.7, named by digest\n    image: caddy@{DIGEST}\n")),
        ("preview/Dockerfile", format!("# caddy 2.11.7, named by digest\nFROM caddy@{DIGEST}\n")),
        (solid::MAIN_RS, SOLID_MAIN.to_string()),
    ] {
        let p = dir.join(path);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    dir
}

fn lock(version: &str) -> String {
    json!({"packages": {
        "": {"dependencies": {"@earendil-works/pi-coding-agent": version}},
        "node_modules/@earendil-works/pi-coding-agent": {"version": version}
    }})
    .to_string()
}

fn vipune_engine(rev: &str) -> String {
    format!("pub const EMBED_MODEL_ID: &str = \"BAAI/bge-small-en-v1.5\";\n/// doc\npub const EMBED_MODEL_REVISION: &str = \"{rev}\";\n")
}

#[test]
fn check_says_what_each_tool_would_move_to_and_changes_nothing() {
    let dir = tree();
    let before = fs::read_to_string(dir.join("host/versions.env")).unwrap();
    let lines = check(&dir, &sources()).unwrap();
    assert_eq!(lines[0], "Node 22.1.0 22.2.0 held 24.0.0");
    assert!(lines.contains(&"jq 1.8.2 1.8.2".to_string()), "{lines:?}");
    assert!(
        lines.contains(&"Pi 1.4.0 1.5.0 held 2.0.0".to_string()),
        "{lines:?}"
    );
    assert!(
        lines.contains(&"vipune 0.15.0 0.20.2".to_string()),
        "a yanked crate is not one: {lines:?}"
    );
    assert_eq!(
        fs::read_to_string(dir.join("host/versions.env")).unwrap(),
        before
    );
}

#[test]
fn move_writes_each_version_with_what_moves_with_it() {
    let dir = tree();
    let world = Fake {
        unpacked: vipune_engine(NEW_REV),
        lock: lock("1.5.0"),
        ..sources()
    };
    let out = run(&dir, Some("v0.3.0"), &world).unwrap();
    assert_eq!(
        out,
        [
            "moved Node: 22.1.0 to 22.2.0",
            "moved shellcheck: 0.11.0 to 0.12.0",
            "moved Pi: 1.4.0 to 1.5.0",
            &format!("moved vipune model: {REV} to {NEW_REV}"),
            "moved vipune: 0.15.0 to 0.20.2",
            "moved OSV-Scanner: 2.7.0 to 2.7.1",
            "moved cargo-nextest: 0.9.1 to 0.9.2",
            "moved tsc: 7.0.2 to 7.0.3",
            "moved Caddy: 2.11.7 to 2.11.8",
            "held Node: 22.2.0, 24.0.0 is out",
            "held Pi: 1.5.0, 2.0.0 is out",
            "held tsc: 7.0.3, 8.0.0 is out",
        ]
    );
    let env = fs::read_to_string(dir.join("host/versions.env")).unwrap();
    for (key, value) in [
        ("NODE_VERSION", "22.2.0"),
        ("NODE_SHA256", H1),
        ("SHELLCHECK_SHA256", &sha256(b"tarball")),
        ("PI_VERSION", "1.5.0"),
        ("PI_LOCK_SHA256", &sha256(lock("1.5.0").as_bytes())),
        ("VIPUNE_VERSION", "0.20.2"),
        ("VIPUNE_MODEL_REVISION", NEW_REV),
        ("VIPUNE_MODEL_SHA256_ONNX", H1),
        ("VIPUNE_MODEL_SHA256_TOKENIZER", &sha256(b"tokens")),
        ("GH_VERSION", "2.1.0"),
        ("OSV_SCANNER_VERSION", "2.7.1"),
        ("OSV_SCANNER_SHA256", H1),
        ("NEXTEST_VERSION", "0.9.2"),
        ("NEXTEST_SHA256", &sha256(b"nextest tarball")),
        ("TSC_VERSION", "7.0.3"),
        ("TSC_SHA256", &sha256(b"tsc tarball")),
        ("CADDY_VERSION", "2.11.8"),
        ("CADDY_DIGEST", NEW_DIGEST),
    ] {
        assert_eq!(env_get(&env, key).as_deref(), Some(value), "{key}");
    }
    assert!(env.starts_with("# header\n"));
    let manifest = fs::read_to_string(dir.join("host/npm/pi/package.json")).unwrap();
    assert!(manifest.contains("\"@earendil-works/pi-coding-agent\": \"1.5.0\""));
    for f in [
        "host/edge/docs.compose.yaml",
        "host/edge/router.compose.yaml",
        "preview/Dockerfile",
    ] {
        let text = fs::read_to_string(dir.join(f)).unwrap();
        assert!(
            text.contains(&format!("caddy@{NEW_DIGEST}")) && text.contains("caddy 2.11.8,"),
            "{f}: {text}"
        );
    }
    let log = fs::read_to_string(dir.join("CHANGELOG.md")).unwrap();
    assert!(
        log.contains("### Changes\n\n- The pinned Node moves from 22.1.0 to 22.2.0.\n"),
        "{log}"
    );
    assert!(
        log.contains("- Pi 2.0.0 is out, a new major version."),
        "{log}"
    );
    // Nothing GitHub serves is downloaded for a tool that did not move.
    assert!(!world
        .asked
        .borrow()
        .iter()
        .any(|u| u.contains("/download/v2.1.0/")));
    // No GitHub read goes through curl: the releases and tags are the code
    // host's answers, asked on the port.
    assert!(
        !world
            .asked
            .borrow()
            .iter()
            .any(|u| u.starts_with("https://api.github")),
        "{:?}",
        *world.asked.borrow()
    );
}

#[test]
fn a_move_that_fails_stops_with_its_reason() {
    // A lockfile that does not pin the new version.
    let dir = tree();
    let world = Fake {
        unpacked: vipune_engine(NEW_REV),
        lock: lock("1.4.0"),
        ..sources()
    };
    let e = run(&dir, None, &world).unwrap_err();
    assert!(
        e.contains("does not pin @earendil-works/pi-coding-agent 1.5.0 after npm ran"),
        "{e}"
    );

    // A checksum list without the file.
    let dir = tree();
    let world = Fake {
        unpacked: vipune_engine(NEW_REV),
        lock: lock("1.5.0"),
        ..sources()
    }
    .with(
        "https://nodejs.org/dist/v22.2.0/SHASUMS256.txt",
        "nothing here\n",
    );
    let e = run(&dir, None, &world).unwrap_err();
    assert!(
        e.contains("Node 22.2.0:")
            && e.contains("lists no sha256 for node-v22.2.0-linux-x64.tar.xz"),
        "{e}"
    );

    // A tsc tarball that is not the one npm's integrity names.
    let world = Fake {
        unpacked: vipune_engine(NEW_REV),
        lock: lock("1.5.0"),
        ..sources()
    }
    .with(TSC_TARBALL, "another tarball");
    let e = run(&tree(), None, &world).unwrap_err();
    assert!(
        e.starts_with("tsc 7.0.3:")
            && e.contains("is not the tarball the registry's integrity names"),
        "{e}"
    );

    // A source that cannot be read.
    let mut world = sources();
    world.bodies.remove("https://registry.npmjs.org/ctx7");
    let e = run(&tree(), None, &world).unwrap_err();
    assert!(e.starts_with("ctx7: cannot get"), "{e}");

    // A vipune that names no model revision.
    let world = Fake {
        unpacked: "nothing".into(),
        lock: lock("1.5.0"),
        ..sources()
    };
    let e = run(&tree(), None, &world).unwrap_err();
    assert!(
        e.contains("names no EMBED_MODEL_ID and EMBED_MODEL_REVISION"),
        "{e}"
    );
}

#[test]
fn an_npm_release_younger_than_npms_min_release_age_is_not_taken() {
    // Pi's 1.4.0, 1.5.0 and 2.0.0 are from the 1st, 2nd and 3rd of October.
    let lines = check(
        &tree(),
        &Fake {
            cutoff: Some("2026-10-01T12:00:00".into()),
            ..sources()
        },
    )
    .unwrap();
    assert!(lines.contains(&"Pi 1.4.0 1.4.0".to_string()), "{lines:?}");
    let lines = check(
        &tree(),
        &Fake {
            cutoff: Some("2026-10-02T08:00:00".into()),
            ..sources()
        },
    )
    .unwrap();
    assert!(lines.contains(&"Pi 1.4.0 1.5.0".to_string()), "{lines:?}");
}

#[test]
fn move_takes_a_release_or_a_prerelease_and_nothing_else() {
    let args = |v: &str| {
        ["move", "--release", v, "--root"]
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>()
    };
    // A root that is no tree fails after the arguments are taken: 1, not 64.
    for good in ["v1.0.0", "v1.0.0-beta.1", "v1.0.0-rc.2"] {
        let mut a = args(good);
        a.push("/nonexistent/tehas-pins-root".to_string());
        assert_ne!(super::main(&a, &no_pages()), 64, "{good}");
    }
    for bad in ["1.0.0", "v1.0", "v1.0.0-beta", "latest"] {
        let mut a = args(bad);
        a.push("/nonexistent/tehas-pins-root".to_string());
        assert_eq!(super::main(&a, &no_pages()), 64, "{bad}");
    }
}

/// tools/vendor-solid/src/main.rs as the tests know it: its shape, its pins
/// and a line after them that names a version and is no pin.
const SOLID_MAIN: &str = r#"//! Bundles the pinned Solid 2 packages.

struct Pin {
    name: &'static str,
    version: &'static str,
    tarball: &'static str,
    integrity: &'static str,
}

const PINS: [Pin; 4] = [
    Pin {
        name: "solid-js",
        version: "2.0.3",
        tarball: "https://registry.npmjs.org/solid-js/-/solid-js-2.0.3.tgz",
        integrity: "sha512-OLD1",
    },
    Pin {
        name: "@solidjs/signals",
        version: "2.0.3",
        tarball: "https://registry.npmjs.org/@solidjs/signals/-/signals-2.0.3.tgz",
        integrity: "sha512-OLD2",
    },
    Pin {
        name: "@solidjs/web",
        version: "2.0.3",
        tarball: "https://registry.npmjs.org/@solidjs/web/-/web-2.0.3.tgz",
        integrity: "sha512-OLD3",
    },
    Pin {
        name: "@solidjs/html",
        version: "2.0.1",
        tarball: "https://registry.npmjs.org/@solidjs/html/-/html-2.0.1.tgz",
        integrity: "sha512-OLD4",
    },
];

const NOT_A_PIN: [&str; 2] = ["name: \"solid-js\",", "version: \"2.0.3\","];
"#;

fn integrity(name: &str, v: &str) -> String {
    format!(
        "sha512-{}{}==",
        sha256(format!("{name}@{v}").as_bytes()),
        "x".repeat(22)
    )
}

fn tarball(name: &str, v: &str) -> String {
    let base = name.rsplit('/').next().unwrap();
    format!("https://registry.npmjs.org/{name}/-/{base}-{v}.tgz")
}

/// A registry document of a Solid package: each version with its peer
/// dependencies, published a day apart from the 1st of October.
fn solid_doc(name: &str, versions: &[(&str, serde_json::Value)]) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    let mut times = serde_json::Map::new();
    for (i, (v, peers)) in versions.iter().enumerate() {
        map.insert(
            v.to_string(),
            json!({
                "peerDependencies": peers,
                "dist": {"tarball": tarball(name, v), "integrity": integrity(name, v)},
            }),
        );
        times.insert(
            v.to_string(),
            json!(format!("2026-10-{:02}T08:00:00.000Z", i + 1)),
        );
    }
    json!({ "versions": map, "time": times })
}

fn solid_url(name: &str) -> String {
    format!("https://registry.npmjs.org/{}", name.replace('/', "%2F"))
}

/// The sources with these Solid documents in place of the ones that offer
/// only what is pinned.
fn with_solid(docs: Vec<(&str, serde_json::Value)>) -> Fake {
    docs.into_iter()
        .fold(sources(), |f, (name, doc)| f.json(&solid_url(name), doc))
}

/// The entry of SOLID_MAIN for `name`, its three strings replaced.
fn main_with(text: &str, name: &str, old: (&str, &str), new: &str) -> String {
    let (version, integrity_was) = old;
    let was = format!(
        "        version: \"{version}\",\n        tarball: \"{}\",\n        integrity: \"{integrity_was}\",\n",
        tarball(name, version)
    );
    let now = format!(
        "        version: \"{new}\",\n        tarball: \"{}\",\n        integrity: \"{}\",\n",
        tarball(name, new),
        integrity(name, new)
    );
    assert_eq!(text.matches(&was).count(), 1, "{name}");
    text.replace(&was, &now)
}

#[test]
fn check_lists_each_solid_package_with_its_newest_2x_and_a_held_3x() {
    let dir = tree();
    let world = with_solid(vec![(
        "solid-js",
        solid_doc(
            "solid-js",
            &[
                ("2.0.3", json!({})),
                ("2.0.4", json!({})),
                ("3.0.0", json!({})),
            ],
        ),
    )]);
    let lines = check(&dir, &world).unwrap();
    for want in [
        "solid-js 2.0.3 2.0.4 held 3.0.0",
        "@solidjs/signals 2.0.3 2.0.3",
        "@solidjs/web 2.0.3 2.0.3",
        "@solidjs/html 2.0.1 2.0.1",
    ] {
        assert!(lines.contains(&want.to_string()), "{want}: {lines:?}");
    }
    assert_eq!(
        fs::read_to_string(dir.join(solid::MAIN_RS)).unwrap(),
        SOLID_MAIN
    );
    assert!(world.vendored.borrow().is_empty());
}

#[test]
fn move_takes_solid_patches_rewrites_their_pins_and_rebuilds_the_bundle() {
    let dir = tree();
    let world = Fake {
        unpacked: vipune_engine(NEW_REV),
        lock: lock("1.5.0"),
        ..with_solid(vec![
            (
                "solid-js",
                solid_doc("solid-js", &[("2.0.3", json!({})), ("2.0.4", json!({}))]),
            ),
            (
                "@solidjs/signals",
                solid_doc(
                    "@solidjs/signals",
                    &[("2.0.3", json!({})), ("2.0.4", json!({}))],
                ),
            ),
            (
                "@solidjs/web",
                solid_doc(
                    "@solidjs/web",
                    &[
                        ("2.0.3", json!({"solid-js": "^2.0.3"})),
                        ("2.0.4", json!({"solid-js": "^2.0.4"})),
                    ],
                ),
            ),
            (
                "@solidjs/html",
                solid_doc(
                    "@solidjs/html",
                    &[
                        ("2.0.1", json!({"@solidjs/web": "^2.0.3"})),
                        ("3.0.0", json!({"@solidjs/web": "^3.0.0"})),
                    ],
                ),
            ),
        ])
    };
    let out = run(&dir, Some("v0.3.0"), &world).unwrap();
    let solid_lines: Vec<&String> = out.iter().filter(|l| l.contains("solid")).collect();
    assert_eq!(
        solid_lines,
        [
            "moved solid-js: 2.0.3 to 2.0.4",
            "moved @solidjs/signals: 2.0.3 to 2.0.4",
            "moved @solidjs/web: 2.0.3 to 2.0.4",
            "held @solidjs/html: 2.0.1, 3.0.0 is out",
        ]
    );
    let mut want = main_with(SOLID_MAIN, "solid-js", ("2.0.3", "sha512-OLD1"), "2.0.4");
    want = main_with(&want, "@solidjs/signals", ("2.0.3", "sha512-OLD2"), "2.0.4");
    want = main_with(&want, "@solidjs/web", ("2.0.3", "sha512-OLD3"), "2.0.4");
    assert_eq!(fs::read_to_string(dir.join(solid::MAIN_RS)).unwrap(), want);
    assert_eq!(*world.vendored.borrow(), [dir.to_path_buf()]);
    let log = fs::read_to_string(dir.join("CHANGELOG.md")).unwrap();
    assert!(
        log.contains("- The pinned solid-js moves from 2.0.3 to 2.0.4.\n"),
        "{log}"
    );
    assert!(
        log.contains("- @solidjs/html 3.0.0 is out, a new major version. `tools/vendor-solid/src/main.rs` keeps 2.0.1: the move is a person's call.\n"),
        "{log}"
    );
    assert!(
        log.contains("- Node 24.0.0 is out, a new major version. `host/versions.env` keeps 22.2.0"),
        "{log}"
    );
}

#[test]
fn a_solid_release_whose_peers_are_not_met_is_not_taken() {
    // solid-js 2.0.4 asks for a signals that is not out, web 2.0.4 for that
    // solid-js, and html 2.0.2 for that web.
    let mut solid_js = solid_doc("solid-js", &[("2.0.3", json!({})), ("2.0.4", json!({}))]);
    solid_js["versions"]["2.0.4"]["dependencies"] =
        json!({"@solidjs/signals": "^2.0.4", "seroval": "^1.8.0"});
    let world = with_solid(vec![
        ("solid-js", solid_js),
        (
            "@solidjs/web",
            solid_doc(
                "@solidjs/web",
                &[
                    ("2.0.3", json!({"solid-js": "^2.0.3"})),
                    ("2.0.4", json!({"solid-js": "^2.0.4"})),
                ],
            ),
        ),
        (
            "@solidjs/html",
            solid_doc(
                "@solidjs/html",
                &[
                    ("2.0.1", json!({"@solidjs/web": "^2.0.3"})),
                    ("2.0.2", json!({"@solidjs/web": "^2.0.4"})),
                ],
            ),
        ),
    ]);
    let lines = check(&tree(), &world).unwrap();
    assert!(
        lines.contains(&"@solidjs/web 2.0.3 2.0.3 kept: 2.0.4 asks for solid-js ^2.0.4, and solid-js would be 2.0.3".to_string()),
        "{lines:?}"
    );
    let dir = tree();
    let world = Fake {
        unpacked: vipune_engine(NEW_REV),
        lock: lock("1.5.0"),
        ..world
    };
    let out = run(&dir, None, &world).unwrap();
    let solid_lines: Vec<&String> = out.iter().filter(|l| l.contains("solid")).collect();
    assert_eq!(
        solid_lines,
        [
            "kept solid-js 2.0.3: 2.0.4 asks for @solidjs/signals ^2.0.4, and @solidjs/signals would be 2.0.3",
            "kept @solidjs/web 2.0.3: 2.0.4 asks for solid-js ^2.0.4, and solid-js would be 2.0.3",
            "kept @solidjs/html 2.0.1: 2.0.2 asks for @solidjs/web ^2.0.4, and @solidjs/web would be 2.0.3",
        ]
    );
    assert_eq!(
        fs::read_to_string(dir.join(solid::MAIN_RS)).unwrap(),
        SOLID_MAIN
    );
    assert!(world.vendored.borrow().is_empty());
}

#[test]
fn keeping_a_later_solid_pin_can_keep_an_earlier_one() {
    // solid-js 2.0.4 asks for an html that would move, and that html for a
    // web that is not out: html is kept, and then solid-js.
    let world = with_solid(vec![
        (
            "solid-js",
            solid_doc(
                "solid-js",
                &[
                    ("2.0.3", json!({})),
                    ("2.0.4", json!({"@solidjs/html": "^2.0.2"})),
                ],
            ),
        ),
        (
            "@solidjs/html",
            solid_doc(
                "@solidjs/html",
                &[
                    ("2.0.1", json!({"@solidjs/web": "^2.0.3"})),
                    ("2.0.2", json!({"@solidjs/web": "^2.0.5"})),
                ],
            ),
        ),
    ]);
    let lines = check(&tree(), &world).unwrap();
    for want in [
        "solid-js 2.0.3 2.0.3 kept: 2.0.4 asks for @solidjs/html ^2.0.2, and @solidjs/html would be 2.0.1",
        "@solidjs/html 2.0.1 2.0.1 kept: 2.0.2 asks for @solidjs/web ^2.0.5, and @solidjs/web would be 2.0.3",
    ] {
        assert!(lines.contains(&want.to_string()), "{want}: {lines:?}");
    }
}

#[test]
fn a_solid_pin_that_stays_keeps_a_move_it_does_not_meet() {
    // No newer web is out, and web 2.0.3 asks for solid-js ~2.0.3.
    let world = with_solid(vec![
        (
            "solid-js",
            solid_doc("solid-js", &[("2.0.3", json!({})), ("2.1.0", json!({}))]),
        ),
        (
            "@solidjs/web",
            solid_doc("@solidjs/web", &[("2.0.3", json!({"solid-js": "~2.0.3"}))]),
        ),
    ]);
    let lines = check(&tree(), &world).unwrap();
    let want = "solid-js 2.0.3 2.0.3 kept: @solidjs/web 2.0.3 asks for solid-js ~2.0.3, which 2.1.0 does not meet";
    assert!(lines.contains(&want.to_string()), "{lines:?}");
}

#[test]
fn a_solid_release_younger_than_npms_min_release_age_is_not_taken() {
    // 2.0.3 is from the 1st of October, 2.0.4 from the 2nd.
    let docs = || {
        vec![(
            "solid-js",
            solid_doc("solid-js", &[("2.0.3", json!({})), ("2.0.4", json!({}))]),
        )]
    };
    for (cutoff, want) in [
        ("2026-10-01T12:00:00", "solid-js 2.0.3 2.0.3"),
        ("2026-10-02T08:00:00", "solid-js 2.0.3 2.0.4"),
    ] {
        let world = Fake {
            cutoff: Some(cutoff.into()),
            ..with_solid(docs())
        };
        let lines = check(&tree(), &world).unwrap();
        assert!(lines.contains(&want.to_string()), "{cutoff}: {lines:?}");
    }
}

#[test]
fn no_solid_move_leaves_main_rs_and_the_bundle_alone() {
    let dir = tree();
    let world = Fake {
        unpacked: vipune_engine(NEW_REV),
        lock: lock("1.5.0"),
        ..sources()
    };
    let out = run(&dir, None, &world).unwrap();
    assert!(!out.iter().any(|l| l.contains("solid")), "{out:?}");
    assert_eq!(
        fs::read_to_string(dir.join(solid::MAIN_RS)).unwrap(),
        SOLID_MAIN
    );
    assert!(world.vendored.borrow().is_empty());
}

#[test]
fn a_solid_move_that_fails_stops_with_its_reason() {
    let newer = |dist: serde_json::Value| {
        let mut doc = solid_doc("solid-js", &[("2.0.3", json!({})), ("2.0.4", json!({}))]);
        doc["versions"]["2.0.4"]["dist"] = dist;
        Fake {
            unpacked: vipune_engine(NEW_REV),
            lock: lock("1.5.0"),
            ..with_solid(vec![("solid-js", doc)])
        }
    };
    let good = integrity("solid-js", "2.0.4");
    for (dist, why) in [
        (
            json!({"tarball": "https://example.org/solid-js-2.0.4.tgz", "integrity": good}),
            "tarball",
        ),
        (
            json!({"tarball": tarball("solid-js", "2.0.4"), "integrity": "sha1-abc"}),
            "integrity",
        ),
        (
            json!({"tarball": tarball("solid-js", "2.0.4"), "integrity": format!("{good}\"")}),
            "integrity",
        ),
        (
            json!({"tarball": tarball("solid-js", "2.0.4"), "integrity": "sha512-abc="}),
            "integrity",
        ),
        (json!({}), "tarball"),
    ] {
        let dir = tree();
        let e = run(&dir, None, &newer(dist)).unwrap_err();
        assert!(e.starts_with("solid-js 2.0.4: ") && e.contains(why), "{e}");
    }

    let dir = tree();
    let world = Fake {
        vendor_error: Some("tools/vendor-solid failed".into()),
        ..newer(json!({"tarball": tarball("solid-js", "2.0.4"), "integrity": good}))
    };
    let e = run(&dir, None, &world).unwrap_err();
    assert!(e.contains("tools/vendor-solid failed"), "{e}");

    let dir = tree();
    fs::write(dir.join(solid::MAIN_RS), "no pins here\n").unwrap();
    let e = check(&dir, &sources()).unwrap_err();
    assert!(e.contains("names no PINS"), "{e}");
}

#[test]
fn a_pin_of_vendor_solid_is_read_and_set_in_place() {
    let pins = solid::pins(SOLID_MAIN).unwrap();
    let names: Vec<(&str, &str)> = pins
        .iter()
        .map(|p| (p.name.as_str(), p.version.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("solid-js", "2.0.3"),
            ("@solidjs/signals", "2.0.3"),
            ("@solidjs/web", "2.0.3"),
            ("@solidjs/html", "2.0.1"),
        ]
    );
    let web = solid::Pin {
        name: "@solidjs/web".into(),
        version: "2.0.4".into(),
        tarball: tarball("@solidjs/web", "2.0.4"),
        integrity: integrity("@solidjs/web", "2.0.4"),
    };
    assert_eq!(
        solid::set(SOLID_MAIN, &web).unwrap(),
        main_with(
            SOLID_MAIN,
            "@solidjs/web",
            ("2.0.3", "sha512-OLD3"),
            "2.0.4"
        )
    );
    let other = solid::Pin {
        name: "solid-js/store".into(),
        ..web
    };
    assert!(solid::set(SOLID_MAIN, &other)
        .unwrap_err()
        .contains("no pin of solid-js/store"));

    // The real file reads, and setting each pin to itself changes nothing.
    let real = include_str!("../../../../tools/vendor-solid/src/main.rs");
    let pins = solid::pins(real).unwrap();
    let names: Vec<&str> = pins.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "solid-js",
            "@solidjs/signals",
            "@solidjs/web",
            "@solidjs/html"
        ]
    );
    for p in &pins {
        assert!(p.integrity.starts_with("sha512-"), "{}", p.name);
        assert_eq!(solid::set(real, p).unwrap(), real, "{}", p.name);
    }
}

#[test]
fn a_range_of_npm_is_met_or_not() {
    for (range, ver, met) in [
        ("^2.0.3", "2.0.3", true),
        ("^2.0.3", "2.9.0", true),
        ("^2.0.3", "2.0.2", false),
        ("^2.0.3", "3.0.0", false),
        ("^0.2.3", "0.2.9", true),
        ("^0.2.3", "0.3.0", false),
        ("^0.0.3", "0.0.4", false),
        ("^2.0.0-rc.22", "2.0.1", true),
        ("~2.1.0", "2.1.9", true),
        ("~2.1.0", "2.2.0", false),
        ("2.0.3", "2.0.3", true),
        ("=2.0.3", "2.0.4", false),
        ("2.x", "2.7.1", true),
        ("2", "3.0.0", false),
        ("*", "9.9.9", true),
        ("", "1.0.0", true),
        (">=2.0.0 <3.0.0", "2.5.0", true),
        (">=2.0.0 <3.0.0", "3.0.0", false),
        ("^1.9.0 || ^2.0.0", "2.0.3", true),
        ("^1.9.0 || ^2.1.0", "2.0.3", false),
        (">2.0.3", "2.0.4", true),
        ("<=2.0.3", "2.0.4", false),
        (">2.0.3-rc.1", "2.0.3", true),
        (">2.0.3-rc.1", "2.0.2", false),
        ("~2.1.3", "2.1.2", false),
        ("~2.1.3", "2.1.3", true),
        // Forms this does not read are not met.
        ("2.0.0 - 2.9.0", "2.0.3", false),
        ("2.0.3-rc.1", "2.0.3", false),
        ("latest", "2.0.3", false),
        ("workspace:*", "2.0.3", false),
    ] {
        assert_eq!(satisfies(range, v(ver)), met, "{range} {ver}");
    }
}

/// Every package of the pinned Pi tree carries a license: an entry
/// without one is a package nobody checked. The root entry names the
/// tree itself, not a package, and answers for none. A regeneration
/// that loses the field fails here, not in a scan.
#[test]
fn every_package_of_the_pi_lockfile_carries_a_license() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/npm/pi/package-lock.json");
    let text = fs::read_to_string(&file).unwrap();
    let lock: serde_json::Value = serde_json::from_str(&text).unwrap();
    let packages = lock["packages"].as_object().expect("packages map");
    let mut missing = Vec::new();
    for (path, entry) in packages {
        if path.is_empty() {
            continue;
        }
        if entry
            .get("license")
            .and_then(|l| l.as_str())
            .unwrap_or("")
            .is_empty()
        {
            missing.push(path.as_str());
        }
    }
    assert!(
        missing.is_empty(),
        "{} packages of {} name no license: {missing:?}",
        missing.len(),
        file.display()
    );
}
