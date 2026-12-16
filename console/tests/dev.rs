//! `tehas dev`: the clone a manual session works in, whose name its commits
//! carry, what its container is given, the slice it is started in, the
//! issue's images it is given with `--issue`, and the lock of the session.
//! A stub docker records its arguments, one per line, and exits at once, so
//! no session runs. Where a case reaches no GitHub, gh is not a stub, so a
//! call to it fails the case; the cases of the issue's images read the issue
//! and its label events through a stub gh that answers those two reads, fetch
//! images through a stub curl, and run the real attachment checker of
//! console/attach. What the container is given is pinned here as strictly as
//! the shell pinned it (AGENTS.md rule 4): every mount, every variable and
//! every option, against the literal of console/cycle/tests/docker_args/.
//! Moved from test/dev_test.sh, which is gone with this port.

mod common;
#[path = "../cycle/tests/docker_args/mod.rs"]
mod docker_args;

use common::*;
use docker_args::*;
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, Once};
use std::time::Duration;
use tehas_core::home::{Live, State, TokenDir};
use tehas_core::testing::{link_exe, GIT_BIN};

const GIB: u64 = 1 << 30;
/// The container path of the session's cargo build output: the mount, the
/// variable and the manual name it.
const TARGET: &str = "/home/vscode/.tehas-target";
/// The host alias of the instance most cases run with.
const ALIAS: &str = "PI_ENSEMBLE_HOST_ALIASES=models:192.0.2.9";

/// A 64-hex pin of the upstream's server key: the shape the setting's
/// rule takes.
const SPKI: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";

/// The session's mint kept under the upstream mark: fresh, so the
/// session is given it with no ask of any host.
const UPSTREAM_SESSION: &str = "ghs_upstream_session";

/// The head every docker stub shares: the info and the image answer read
/// fixtures.
const DOCKER_HEAD: &str = r#"if [ "$1" = info ]; then cat "$T/docker.info"; exit; fi
if [ "$1" = image ]; then cat "$T/image.label" 2>/dev/null; exit; fi"#;

/// One record per call: a counter file gives each call a file of its own,
/// `calls/docker.args.<n>`, and the token it was given beside it.
fn docker() -> String {
    let body = r#"
n=0
[ -e "$T/docker.n" ] && n=$(<"$T/docker.n")
n=$((n + 1))
printf "%s\n" "$n" >"$T/docker.n"
printf "%s\n" "$@" >"$T/calls/docker.args.$n"
printf "%s\n" "${GH_TOKEN:-}" >"$T/calls/docker.token.$n""#;
    format!("{DOCKER_HEAD}{body}")
}

/// As `docker`, and a run whose build output source is not a directory is
/// refused: no line, no container.
fn guard() -> String {
    let body = r#"
prev=""
for a in "$@"; do
  if [ "$prev" = -v ]; then
    case $a in
      *".tehas-target")
        [ -d "${a%%:*}" ] || {
          echo "stub docker: mount source ${a%%:*} is not a directory" >&2
          exit 2
        } ;;
    esac
  fi
  prev=$a
done
n=0
[ -e "$T/docker.n" ] && n=$(<"$T/docker.n")
n=$((n + 1))
printf "%s\n" "$n" >"$T/docker.n"
printf "%s\n" "$@" >"$T/calls/docker.args.$n""#;
    format!("{DOCKER_HEAD}{body}")
}

/// The session's variables, by name: exactly a cycle's, plus the terminal's
/// two.
const WANT_ENV: &[&str] = &[
    "CARGO_TARGET_DIR",
    "COLORTERM",
    "GH_TOKEN",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_KEY_0",
    "GIT_CONFIG_KEY_1",
    "GIT_CONFIG_KEY_2",
    "GIT_CONFIG_KEY_3",
    "GIT_CONFIG_VALUE_0",
    "GIT_CONFIG_VALUE_1",
    "GIT_CONFIG_VALUE_2",
    "GIT_CONFIG_VALUE_3",
    "GIT_TERMINAL_PROMPT",
    "CBM_CACHE_DIR",
    "PI_ENSEMBLE_INTEGRATION_VERIFY_TIMEOUT_MS",
    "PI_ENSEMBLE_MAX_WORKSTREAMS",
    "PI_ENSEMBLE_SANDBOX_MODE",
    "PI_ENSEMBLE_SUBAGENT_MODEL",
    "PI_ENSEMBLE_SUBAGENT_PROVIDER",
    "PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS",
    "PI_ENSEMBLE_VERIFY_TIMEOUT_MS",
    "PI_ENSEMBLE_WORKSPACE_ROOT",
    "TERM",
];

/// The variables of a run that has a token, and the terminal's and one more
/// that must not reach the container.
const ENV: &[&str] = &[
    "GH_TOKEN=test-token",
    "TERM=xterm-256color",
    "COLORTERM=truecolor",
    "SECRET_THING=leak",
];

/// The answers of the gh of the image cases: the issue's text, and the two
/// reads of the judged vouch: the timeline that says who applied its last
/// ready label, and the repository's labels the pins are checked against.
/// Each reads a fixture the host sets and the case may write again.
fn attach_gh() -> String {
    String::from(
        r##"case "$1 $2" in
  "api repos/acme/widget/issues/7") cat "$T/fx/issue.json" 2>/dev/null || exit 1 ;;
  ""##,
    ) + GH_API_GRAPHQL
        + r##"") case "$*" in *"number=7"*) cat "$T/fx/timeline.json" ;; *"labels(first: 100"*) cat "$T/fx/marks.json" ;; esac ;;
esac"##
}

/// The curl of the image cases: a fetch of an address the case placed in
/// `$T/fx/net` copies it to the `-o` file and names its type; any other
/// address ends as curl's 22, for a file that is not there.
const CURL_NET: &str = r#"out="" url=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out=$2; shift ;;
    -H | --max-filesize | --proto | --proto-redir | --max-redirs | --max-time | -w) shift ;;
    https://*) url=$1 ;;
  esac
  shift
done
key=$(printf %s "$url" | tr -c "A-Za-z0-9" _)
[ -f "$T/fx/net/$key" ] || exit 22
cp "$T/fx/net/$key" "$out"
printf application/octet-stream"#;

/// As `docker`, but one call only, and it says whether its fd 9 is open: the
/// lock of the session must not reach docker.
fn frank_docker() -> String {
    let body = r#"
[ ! -e /proc/self/fd/9 ] || echo open >"$T/calls/docker.fd9"
printf "%s\n" "$@" >"$T/calls/docker.args.1""#;
    format!("{DOCKER_HEAD}{body}")
}

/// The address prefix of an issue's images.
const ASSETS: &str = "https://github.com/user-attachments/assets";

/// The bytes of an image the sniffer accepts.
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', b'P', b'N', b'G', b'D', b'A', b'T', b'A',
];

/// A host with the root step done, a product checkout of acme/widget, Pi's
/// settings and a git identity: the slice loaded from its file with 8 GiB, so
/// a container's ceiling is 2048m, Docker on the systemd driver and cgroup
/// v2, and nothing in the slice. The CPU quota follows the host's CPUs, 16.
struct Dev {
    w: World,
    /// The product repository.
    upstream: PathBuf,
    /// The host's checkout of it.
    checkout: PathBuf,
    /// Where the clones of the sessions are.
    devs: PathBuf,
    /// The clone of the session `main`.
    clone: PathBuf,
    /// Its own state on the host: what this session writes, and nothing a
    /// cycle wrote.
    state: PathBuf,
}

fn id(flag: &str) -> String {
    let out = Command::new("id").arg(flag).output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// The image a session runs.
fn image() -> String {
    format!("tehas/pi-rukas:uid{}", id("-u"))
}

/// A word as bash reads it back, in single quotes.
fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// The names in `dir` that `keep` takes, none when there is no `dir`.
fn names(dir: &Path, keep: impl Fn(&str) -> bool) -> Vec<String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return vec![];
    };
    sorted(
        rd.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| keep(n))
            .collect(),
    )
}

/// How many entries are under `dir`, at any depth.
fn under(dir: &Path) -> usize {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            1 + if p.is_dir() && !p.is_symlink() {
                under(&p)
            } else {
                0
            }
        })
        .sum()
}

fn write(p: impl AsRef<Path>, text: &str) {
    let p = p.as_ref();
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn read(p: impl AsRef<Path>) -> String {
    fs::read_to_string(p.as_ref()).unwrap_or_default()
}

/// A program on the PATH, as `command -v` would name it, or nothing: an
/// ordinary file with an execute bit of someone's.
fn on_path(name: &str) -> bool {
    std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .any(|d| {
            Path::new(d)
                .join(name)
                .metadata()
                .map(|m| m.is_file() && m.mode() & 0o111 != 0)
                .unwrap_or(false)
        })
}

/// A process that holds the flock of a file until it is released, as the
/// shell's t_hold left it: the holder becomes a sleep, so killing it frees
/// the lock at once.
struct Holder {
    child: Mutex<Option<std::process::Child>>,
    pid: u32,
}

fn hold(path: &Path) -> Holder {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(format!(
            "exec 9>{} && flock 9 && exec sleep 600",
            quote(&path.display().to_string())
        ))
        .spawn()
        .unwrap();
    let pid = child.id();
    for _ in 0..1500 {
        let free = Command::new("flock")
            .arg("-n")
            .arg(path)
            .arg("true")
            .status()
            .unwrap()
            .success();
        if !free {
            return Holder {
                child: Mutex::new(Some(child)),
                pid,
            };
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // A holder that never took the lock is ended and reaped before the case
    // gives up on it: no zombie is left behind.
    let _ = child.kill();
    let _ = child.wait();
    panic!("the holder never took the lock of {}", path.display());
}

impl Holder {
    /// The login `ps` names for the holder, as the shell asked for it.
    fn user(&self) -> String {
        let out = Command::new("ps")
            .args(["-o", "user=", "-p", &self.pid.to_string()])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// End the holder and reap it, once. The kill goes through the held
    /// Child, so it can only ever name this holder's own process.
    fn release(&self) {
        if let Some(mut child) = self.child.lock().unwrap().take() {
            if child.try_wait().unwrap().is_none() {
                let _ = child.kill();
            }
            let _ = child.wait();
        }
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        self.release();
    }
}

/// End the held process once the log at `err` has a line with `word`: what
/// the session waits for, not a guess at how long the wait takes. The kill
/// goes through the held Child, as `Holder::release` does.
fn free_when(err: PathBuf, h: Arc<Holder>, word: &str) -> std::thread::JoinHandle<()> {
    let word = word.to_string();
    std::thread::spawn(move || {
        for _ in 0..1200 {
            if read(&err).contains(&word) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        h.release();
    })
}

impl Dev {
    fn new(name: &str) -> Dev {
        static CYCLE: Once = Once::new();
        let w = World::new(&format!("dev-{name}"));
        fs::remove_file(w.t().join("bin/gh")).unwrap();
        tehas_core::testing::install_gh_shim(&w.home).unwrap();
        w.stub("nproc", "echo 16");
        let t = w.t().to_path_buf();
        let upstream = t.join("git/acme/widget");
        let checkout = w.home.join("repos/widget");
        fs::create_dir_all(&upstream).unwrap();
        git(&upstream, &["init", "-q", "-b", "main"]);
        git(
            &upstream,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "first",
            ],
        );
        fs::create_dir_all(checkout.parent().unwrap()).unwrap();
        git(
            &t,
            &[
                "clone",
                "-q",
                &upstream.to_string_lossy(),
                &checkout.to_string_lossy(),
            ],
        );
        w.stub(DOCKER_BIN, &docker());
        // The command beside the console, as a host has it: the session is
        // the console's (console/src/dev.rs), with tehas-cycle beside it.
        symlink(root().join("bin/tehas"), t.join("tree/bin/tehas")).unwrap();
        link_exe(
            built("tehas-cycle", &CYCLE),
            t.join("tree/libexec/tehas-cycle"),
        )
        .unwrap();
        w.fx(
            "home/.gitconfig",
            "[user]\n\tname = Test Bot\n\temail = bot@example.com\n",
        );
        // Pi's settings as install.sh leaves them on a host.
        w.fx(
            "home/.pi/agent/settings.json",
            "{\"retry\":{\"provider\":{\"timeoutMs\":600000,\"maxRetries\":8,\"maxRetryDelayMs\":60000}}}\n",
        );
        w.fx("home/.pi/agent/models.json", "{\"providers\":{}}\n");
        w.stub(SYSTEMCTL_BIN, r#"cat "$T/slice.show""#);
        // Each host call goes through `timeout` as `[-k <secs>] <wait>
        // <program> <words>`, the wait counted on the real clock. Here the
        // words run with no bound of their own: a starved runner cannot
        // lose an answer that was only late (#3399), and the harness still
        // records every call in calls/timeout.
        w.stub(
            "timeout",
            r#"if [ "$1" = -k ]; then shift 2; fi
shift
"$@"
exit $?"#,
        );
        let devs = w.home.join("dev");
        let d = Dev {
            clone: devs.join("main"),
            state: devs.join("main.state"),
            devs,
            upstream,
            checkout,
            w,
        };
        d.slice_good();
        d.w.minimal(&[ALIAS]);
        d.env(ENV);
        d
    }

    fn t(&self) -> &Path {
        self.w.t()
    }

    /// The variables of every later run: these, and the cgroup root of the
    /// slice.
    fn env(&self, pairs: &[&str]) {
        self.w.set_env(pairs);
        let root = self.t().join("cgroup");
        self.w.env("TEHAS_CGROUP_ROOT", &root.to_string_lossy());
    }

    /// tehas dev with these words, `tail` appended to the command line, as a
    /// host runs it. No program the gate denies is reached.
    fn dev_run(&self, words: &[&str], tail: &str) -> Run {
        let words: Vec<String> = words.iter().map(|w| quote(w)).collect();
        let cmd = self.t().join("tree/bin/tehas");
        let r = self.w.sh(&format!(
            "{} dev {}{}",
            cmd.display(),
            words.join(" "),
            tail
        ));
        assert_eq!(read(self.t().join("denied")), "", "{}", r.out);
        r
    }

    /// tehas dev with these words, as a host runs it.
    fn dev(&self, words: &[&str]) -> Run {
        self.dev_run(words, "")
    }

    /// The first run of the session `main`, which makes its clone.
    fn first(name: &str) -> (Dev, Run) {
        let d = Dev::new(name);
        let r = d.dev(&[]);
        assert_eq!(r.rc, 0, "{}", r.out);
        (d, r)
    }

    /// The calls are forgotten.
    fn again(&self) {
        self.w.clear_calls();
        let _ = fs::remove_file(self.t().join("docker.n"));
    }

    /// The arguments of the docker calls that started a session, in order.
    fn session_args(&self) -> Vec<String> {
        (1..)
            .map(|n| self.t().join(format!("calls/docker.args.{n}")))
            .take_while(|p| p.exists())
            .flat_map(|p| read(p).lines().map(String::from).collect::<Vec<_>>())
            .collect()
    }

    /// How many containers were started.
    fn containers(&self) -> usize {
        names(&self.t().join("calls"), |n| n.starts_with("docker.args.")).len()
    }

    /// The values that follow a flag, e.g. every -v or every -e.
    fn after(&self, flag: &str) -> Vec<String> {
        security_of(&self.session_args(), flag)
    }

    /// The value of one variable passed as NAME=value.
    fn passed(&self, name: &str) -> String {
        let pre = format!("{name}=");
        self.after("-e")
            .iter()
            .filter_map(|e| e.strip_prefix(&pre).map(String::from))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// The words from the image to the end: what the container runs.
    fn run_words(&self) -> Vec<String> {
        let args = self.session_args();
        let at = args.iter().position(|a| *a == image()).expect("no image");
        args[at..].to_vec()
    }

    /// How many times this exact word stands in the arguments.
    fn exactly(&self, word: &str) -> usize {
        self.session_args().iter().filter(|a| *a == word).count()
    }

    /// The entries of the clones' directory whose name has `part`.
    fn devs_with(&self, part: &str) -> Vec<String> {
        names(&self.devs, |n| n.contains(part))
    }

    /// What `systemctl show` of the slice answers.
    fn slice_show(&self, lines: &[&str]) {
        self.w.fx("slice.show", &format!("{}\n", lines.join("\n")));
    }

    fn slice_good(&self) {
        self.slice_show(&[
            "FragmentPath=/etc/systemd/system/tehas.slice",
            "ActiveState=active",
            "MemoryMax=8589934592",
        ]);
        self.w.fx("docker.info", "systemd 2\n");
        self.slice_state("0.00");
    }

    fn slice_dir(&self) -> PathBuf {
        self.t().join("cgroup/tehas.slice")
    }

    /// The cgroup tree, started again: the controllers, and the slice's
    /// pressure with `full` as its avg60. No child.
    fn slice_state(&self, full: &str) {
        let _ = fs::remove_dir_all(self.t().join("cgroup"));
        write(
            self.t().join("cgroup/cgroup.controllers"),
            "cpuset cpu io memory hugetlb pids rdma misc\n",
        );
        write(
            self.slice_dir().join("memory.pressure"),
            &format!(
                "some avg10=0.00 avg60=0.00 avg300=0.00 total=0\nfull avg10=0.00 avg60={full} avg300=0.00 total=0\n"
            ),
        );
    }

    /// One container in the slice, with its anon, its reclaimable slab and
    /// its floor.
    fn slice_child(&self, id: &str, anon: u64, slab: u64, low: u64) {
        let dir = self.slice_dir().join(format!("docker-{id}.scope"));
        write(
            dir.join("memory.stat"),
            &format!(
                "anon {anon}\nfile 0\nkernel {slab}\nkernel_stack 0\nshmem 0\nslab_reclaimable {slab}\nslab_unreclaimable 0\n"
            ),
        );
        write(dir.join("memory.low"), &format!("{low}\n"));
        write(
            dir.join("memory.events"),
            "low 0\nhigh 0\nmax 0\noom 0\noom_kill 0\noom_group_kill 0\n",
        );
    }

    /// Exactly a cycle's mounts, with the clone in place of the workspace,
    /// and the clone's own cargo target directory.
    fn mounts(&self) -> Vec<String> {
        let (clone, state) = (self.clone.display(), self.state.display());
        let pi = self.t().join("home/.pi/agent");
        let pi = pi.display();
        let session = self.w.at().token_dir(TokenDir::Session);
        sorted(vec![
            format!("{clone}:{clone}"),
            format!("{state}/runs:/home/vscode/.pi/agent/ensemble-runs"),
            format!("{state}/cache:/home/vscode/.tehas-cache"),
            format!("{state}/target:{TARGET}"),
            format!("{state}/memory:/home/vscode/.vipune"),
            format!("{state}/sessions:/home/vscode/.pi/agent/sessions"),
            format!("{pi}/mcp.json:/home/vscode/.pi/agent/mcp.json:ro"),
            format!("{state}/models.json:/home/vscode/.pi/agent/models.json:ro"),
            format!("{pi}/settings.json:/home/vscode/.pi/agent/settings.json:ro"),
            format!("{}:/run/tehas/github:ro", session.display()),
        ])
    }

    /// Refused with 78: neither a clone nor a container was made.
    #[track_caller]
    fn refused(&self, r: &Run) {
        assert_eq!(r.rc, 78, "{}", r.out);
        assert_eq!(self.containers(), 0);
        lacks(&self.w.calls(DOCKER_BIN), "run ");
        assert_eq!(self.devs_with("zed"), Vec::<String>::new());
    }

    /// The attachment checker beside the console, as install.sh leaves it
    /// (t_attach_home).
    fn attach_home(&self) {
        static ATTACH: Once = Once::new();
        let bin = self.w.home.join("libexec/attach");
        let _ = fs::remove_file(&bin);
        link_exe(built("attach", &ATTACH), &bin).unwrap();
    }

    /// The host an issue's images are read on: the instance gives images and
    /// names one of its own, gh answers the two reads of issue 7, curl
    /// serves `$T/fx/net`, and the attachment checker is installed.
    fn attach_on(&self) {
        self.again();
        self.slice_good();
        let _ = fs::remove_dir_all(self.t().join("fx"));
        fs::create_dir_all(self.t().join("fx")).unwrap();
        // The pins pin the ready label, and the timeline and the labels the
        // judged vouch reads are there, empty: `labelled_by` fills the
        // timeline of the case.
        write(
            self.w.at().state(State::LabelPins),
            &format!("{}\tLA_ready\n", label_of("Act::Approve")),
        );
        self.w.fx("fx/timeline.json", &timeline_answer(&[]));
        self.w.fx(
            "fx/marks.json",
            &marks_answer("LA_ready", &label_of("Act::Approve")),
        );
        let _ = fs::remove_file(self.t().join("image.label"));
        let _ = fs::remove_dir_all(self.devs.join("main.images"));
        let _ = fs::remove_file(self.devs.join("main.author"));
        self.w.stub(DOCKER_BIN, &docker());
        self.w.gh_stub(&attach_gh());
        self.w.stub("curl", CURL_NET);
        self.attach_home();
        self.env(&["GH_TOKEN=test-token"]);
        self.w.minimal(&[
            "TEHAS_WORK_IMAGES=1",
            "PI_ENSEMBLE_EXTRA_IMAGE_DIRS=/elsewhere",
        ]);
        self.ids(&[]);
    }

    /// What `state/account-ids` records, as `tehas update` leaves it: one
    /// `<login> <id>` line per login, `extra` beside the ones every host
    /// records. With pairs recorded, the outsider cases ask the id-matched
    /// path of the vouch, not the login-only one: a listed login whose
    /// event carries no recorded id counts for nobody.
    fn ids(&self, extra: &[&str]) {
        let mut v: Vec<String> = LOGINS.iter().map(|l| format!("{l} {}\n", uid(l))).collect();
        v.extend(extra.iter().map(|l| format!("{l} {}\n", uid(l))));
        write(self.w.at().state(State::AccountIds), &v.concat());
    }

    /// The image at `link`, as the curl stub will serve it.
    fn net(&self, link: &str, bytes: &[u8]) {
        let key: String = link
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let p = self.t().join(format!("fx/net/{key}"));
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    }

    /// Issue 7's text, and who wrote it: as the site holds it, the read
    /// the checker makes of it, and in the fixture the reads of the vouch
    /// and of a home without the checker answer from.
    fn issue_is(&self, body: &str, who: &str) {
        let v = json!({"number": 7, "body": body, "author_association": who});
        self.w.fx("fx/issue.json", &format!("{v}\n"));
        let relation = match who {
            "OWNER" => tehas_ports::Relation::Owner,
            "MEMBER" => tehas_ports::Relation::Member,
            "COLLABORATOR" => tehas_ports::Relation::Collaborator,
            _ => tehas_ports::Relation::Outside,
        };
        self.w.site_issue(body, "author", relation);
    }

    /// The last tehas:ready on issue 7 was applied by `who`, its actor
    /// carrying the test's user id of the login: the case runs the
    /// id-matched path, as the gh stub gives a bare login its id.
    fn labelled_by(&self, who: &str) {
        self.labelled_by_id(who, uid(who));
    }

    /// As `labelled_by`, and the actor carries `databaseId`: `uid(who)` is
    /// the one the vouch counts, any other it doubts. The timeline names the
    /// event and the label by the site's own ids.
    fn labelled_by_id(&self, who: &str, id: u64) {
        self.w.fx(
            "fx/timeline.json",
            &format!(
                "{}\n",
                timeline_answer(&[labelled_event(
                    who,
                    json!(id),
                    "LA_ready",
                    &label_of("Act::Approve"),
                    "2026-10-11T00:00:00Z",
                )])
            ),
        );
    }

    /// Where the images of the session `main` are.
    fn images_dir(&self) -> PathBuf {
        self.devs.join("main.images")
    }

    /// The session's docker line has these `-e` names and nothing else,
    /// `more` beside the ones every session gets.
    #[track_caller]
    fn env_names_are(&self, more: &[&str]) {
        let mut want: Vec<String> = WANT_ENV.iter().map(|s| s.to_string()).collect();
        want.extend(more.iter().map(|s| s.to_string()));
        let got: Vec<String> = self
            .after("-e")
            .iter()
            .map(|e| e.split('=').next().unwrap().to_string())
            .collect();
        assert_eq!(sorted(got), sorted(want));
    }

    /// How many `-e` words start with this variable's name.
    fn passed_count(&self, name: &str) -> usize {
        self.after("-e")
            .iter()
            .filter(|e| e.starts_with(&format!("{name}=")))
            .count()
    }

    /// tehas dev with these words, its standard error to `$T/dev.err`: what
    /// waits and refusals say goes there.
    fn dev_to_err(&self, words: &[&str]) -> Run {
        self.dev_run(words, " 2>\"$T/dev.err\"")
    }
}

// --- Refusals before anything is made -------------------------------------

#[test]
fn help_prints_the_usage_with_no_instance_and_starts_nothing() {
    let d = Dev::new("help");
    d.w.no_instance();
    d.env(&[]);
    let r = d.dev(&["--help"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "Usage: tehas dev");
    assert_eq!(d.containers(), 0);
}

#[test]
fn an_unknown_argument_starts_no_container_and_makes_no_clone() {
    let d = Dev::new("unknown");
    d.w.minimal(&[]);
    d.env(&["GH_TOKEN=test-token"]);
    let r = d.dev(&["--resume"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "unknown argument: --resume");
    let r = d.dev(&["main", "other"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    assert_eq!(d.containers(), 0);
    assert!(!d.devs.exists());
}

#[test]
fn a_name_that_is_not_one_plain_word_is_refused() {
    let d = Dev::new("name");
    for bad in ["../repos/widget", "a/b", "a.author", "-x", ""] {
        let r = d.dev(&[bad]);
        assert_eq!(r.rc, 64, "{bad}: {}", r.out);
    }
    assert_eq!(d.containers(), 0);
    assert!(!d.devs.exists());
}

#[test]
fn a_malformed_author_is_refused_and_not_stored() {
    let d = Dev::new("author-bad");
    for bad in [
        "Alice",
        "Alice alice@example.com",
        "<alice@example.com>",
        "Alice <alice>",
        "A <a@b> <c@d>",
        "",
    ] {
        let r = d.dev(&["main", "--author", bad]);
        assert_eq!(r.rc, 64, "{bad}: {}", r.out);
    }
    let r = d.dev(&["main", "--author"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    assert_eq!(d.containers(), 0);
    assert!(!d.devs.exists());
}

#[test]
fn an_invalid_instance_starts_no_container() {
    let d = Dev::new("instance");
    d.w.instance(&[]);
    let r = d.dev(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(d.containers(), 0);
    assert!(!d.devs.exists());
}

#[test]
fn no_token_to_be_had_starts_no_container() {
    let d = Dev::new("token");
    for dir in [TokenDir::App, TokenDir::Cycle, TokenDir::Session] {
        fs::remove_dir_all(d.w.at().token_dir(dir)).unwrap();
    }
    let key = d.t().join("no-such-key.pem");
    d.env(&[&format!("TEHAS_GITHUB_APP_KEY={}", key.display())]);
    let r = d.dev(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "tehas dev: no GitHub token for the app");
    assert_eq!(d.containers(), 0);
    assert!(!d.devs.exists());
}

#[test]
fn a_checkout_of_another_repository_starts_no_container() {
    let d = Dev::new("other");
    git(
        &d.checkout,
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/acme/other.git",
        ],
    );
    let r = d.dev(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "not of acme/widget");
    assert_eq!(d.containers(), 0);
}

#[test]
fn without_pis_settings_no_container_starts_and_no_clone_is_made() {
    let d = Dev::new("settings");
    let settings = d.t().join("home/.pi/agent/settings.json");
    fs::remove_file(&settings).unwrap();
    let r = d.dev(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        &format!("no {}: run install.sh", settings.display()),
    );
    assert_eq!(d.w.calls(DOCKER_BIN), "");
    assert_eq!(d.containers(), 0);
    assert!(!d.devs.exists());
}

// --- The first run, and what its container is given ------------------------

#[test]
fn the_first_run_makes_the_clone_at_the_branchs_tip_with_the_products_origin() {
    let (d, _) = Dev::first("first");
    assert_eq!(d.containers(), 1);
    assert_eq!(
        git(&d.clone, &["rev-parse", "HEAD"]),
        git(&d.upstream, &["rev-parse", "main"])
    );
    assert_eq!(git(&d.clone, &["branch", "--show-current"]), "main");
    assert_eq!(
        git(&d.clone, &["config", "--get", "remote.origin.url"]),
        git(&d.checkout, &["config", "--get", "remote.origin.url"])
    );
    assert_eq!(
        git(
            &d.clone,
            &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]
        ),
        "origin/main"
    );
}

#[test]
fn without_an_author_the_bots_identity_is_used_and_the_command_says_so() {
    let (d, r) = Dev::first("bot");
    has(&r.out, "Test Bot");
    assert_eq!(d.passed("GIT_CONFIG_VALUE_2"), "Test Bot");
    assert_eq!(d.passed("GIT_CONFIG_VALUE_3"), "bot@example.com");
}

#[test]
fn the_session_gets_the_slice_a_cycles_limits_and_no_privileges() {
    let (d, _) = Dev::first("limits");
    let one = |flag: &str| d.after(flag).join("\n");
    assert_eq!(one("--cgroup-parent"), "tehas.slice");
    assert_eq!(one("--memory"), "2048m");
    assert_eq!(one("--memory-swap"), "2048m");
    assert_eq!(one("--memory-reservation"), "2g");
    assert_eq!(one("--pids-limit"), "4096");
    assert_eq!(one("--cpu-shares"), "1024");
    assert_eq!(one("--cpus"), "15.00");
    let args = d.session_args();
    assert_eq!(security_line(&args), format!("{SECURITY_OPTS} "));
    assert_eq!(sorted(security_of(&args, "--cap-add")), ["CHOWN", "FOWNER"]);
    assert_eq!(
        security_of(&args, "--security-opt"),
        ["no-new-privileges:true"]
    );
    // One bounded /tmp, as a cycle's container has. The whole line is counted
    // beside security_line, so a second mount outside the block it matches
    // fails, and the equals form docker also accepts counts as a mount too.
    assert_eq!(security_of(&args, "--tmpfs"), [security_tmpfs()]);
    assert_eq!(count_of(&args, "--tmpfs"), 1);
    // The image's entrypoint drops from root with setpriv, which the dropped
    // SETUID and SETGID refuse: the container starts as the host's user.
    assert_eq!(one("--user"), format!("{}:{}", id("-u"), id("-g")));
    assert!(!args.iter().any(|a| a.contains("--cidfile")));
}

#[test]
fn the_slice_is_read_once_and_the_session_is_told_its_room() {
    let (d, r) = Dev::first("room");
    assert_eq!(
        d.w.calls(SYSTEMCTL_BIN).trim_end(),
        "show tehas.slice -p FragmentPath -p ActiveState -p MemoryMax"
    );
    // The call went through a `timeout` with the default bound: the command
    // bounds its host calls, and the test owns what that bound can do to an
    // answer (#3399). The docker call beside it is bounded the same way.
    assert!(
        d.w.calls("timeout")
            .lines()
            .any(|l| l
                == "10 systemctl show tehas.slice -p FragmentPath -p ActiveState -p MemoryMax"),
        "{}",
        d.w.calls("timeout")
    );
    assert!(
        d.w.calls("timeout")
            .lines()
            .any(|l| l.starts_with(&format!("10 {DOCKER_BIN} info "))),
        "{}",
        d.w.calls("timeout")
    );
    assert_eq!(count_lines(&d.w.calls(DOCKER_BIN), "info "), 1);
    has(&r.out, "tehas dev: tehas.slice has room for 4 more cycles");
    assert_eq!(d.after("-w"), [d.clone.display().to_string()]);
    assert_eq!(d.after("--name"), ["tehas-dev-main"]);
    assert_eq!(d.run_words(), [image(), "pi".into()]);
}

#[test]
fn exactly_a_cycles_mounts_with_the_clone_and_its_own_target() {
    let (d, _) = Dev::first("mounts");
    let want = d.mounts();
    assert_eq!(sorted(d.after("-v")), want);
    // The count of -v is asked of the docker line, not of the list: an
    // option written --volume or --mount is a mount too, and the sorted list
    // would not see it.
    assert_eq!(count_of(&d.session_args(), "-v"), want.len());
}

#[test]
fn the_sessions_container_is_given_the_narrowed_token_never_the_apps() {
    let (d, _) = Dev::first("narrowed");
    assert_eq!(read(d.t().join("calls/docker.token.1")), "ghs_session\n");
}

impl Dev {
    /// Name an upstream in the instance, with the pins, the client
    /// certificate and its key the settings demand beside it. The kept
    /// session's mint answers, so the upstream is never asked and none
    /// of these files is read.
    fn upstream_named(&self) {
        self.w.minimal(&[
            ALIAS,
            "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
            &format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}"),
            "TEHAS_ADAPTER_UPSTREAM_CERT=/home/u/tehas/adapter.crt",
            "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/home/u/tehas/adapter.key",
        ]);
        let dir = self.w.at().token_dir(TokenDir::Session);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("token"), format!("{UPSTREAM_SESSION}\n")).unwrap();
        let until = tehas_core::time::now() + 3600;
        fs::write(dir.join("token.expires"), format!("{until}\n")).unwrap();
        fs::write(dir.join("token.upstream"), "1\n").unwrap();
    }
}

/// With an upstream named and the session's mint kept on the upstream's
/// side, the session reaches its container on that mint alone: the
/// command does not stop asking the App for a `GH_TOKEN` it never
/// gives, and the container reads the session's own directory.
#[test]
fn a_dev_session_with_an_upstream_named_reaches_docker_on_the_sessions_mint() {
    let d = Dev::new("upstream-mint");
    d.upstream_named();
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "GH_TOKEN is not set");
    assert_eq!(d.containers(), 1);
    assert_eq!(
        read(d.t().join("calls/docker.token.1")),
        format!("{UPSTREAM_SESSION}\n")
    );
    // The session's own kept directory is the mount: the path comes from
    // `Home::token_dir` alone, never a name the law repeats.
    let session = d.w.at().token_dir(TokenDir::Session);
    assert_eq!(
        d.exactly(&format!("{}:/run/tehas/github:ro", session.display())),
        1
    );
}

#[test]
fn the_sessions_state_is_its_own_made_beside_the_clone_and_kept() {
    let (d, _) = Dev::first("state");
    // target is made before the container starts, so it is there to hold a
    // build.
    fs::create_dir_all(d.state.join("target/debug")).unwrap();
    let dirs = names(&d.state, |_| true)
        .into_iter()
        .filter(|n| d.state.join(n).is_dir())
        .collect::<Vec<_>>();
    assert_eq!(dirs, ["cache", "memory", "runs", "sessions", "target"]);
    let mounts = d.after("-v").join("\n");
    lacks(&mounts, "pi-ensemble");
    let home = d.t().join("home");
    lacks(&mounts, &home.join(".pi/agent/sessions").to_string_lossy());
    lacks(&mounts, &home.join(".vipune").to_string_lossy());
    write(d.state.join("sessions/one.jsonl"), "mine\n");
    write(d.state.join("target/debug/console"), "built\n");
    d.again();
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(d.state.join("sessions/one.jsonl")), "mine\n");
    assert_eq!(read(d.state.join("target/debug/console")), "built\n");
}

#[test]
fn exactly_a_cycles_variables_plus_the_terminals_two() {
    let (d, _) = Dev::first("variables");
    let names: Vec<String> = d
        .after("-e")
        .iter()
        .map(|e| e.split('=').next().unwrap().to_string())
        .collect();
    let want = sorted(WANT_ENV.iter().map(|s| s.to_string()).collect());
    assert_eq!(sorted(names), want);
    assert_eq!(
        d.passed("PI_ENSEMBLE_WORKSPACE_ROOT"),
        d.clone.display().to_string()
    );
    assert_eq!(d.passed("CARGO_TARGET_DIR"), TARGET);
    // One mount of it, with no option on it: a mount given :ro, one given
    // :rw,exec, or a second -v of the same source is not the mount the
    // session needs.
    assert_eq!(
        d.exactly(&format!("{}/target:{TARGET}", d.state.display())),
        1
    );
}

#[test]
fn the_sessions_container_gets_no_option_beyond_the_documented_ones() {
    let (d, _) = Dev::first("options");
    let args = d.session_args();
    let valued = format!("--name {DOCKER_OPTS} --user -w -v -e");
    assert_eq!(
        unknown_options(&args, &image(), &valued, "--rm -it --init"),
        Vec::<String>::new()
    );
    assert_eq!(count_of(&args, "--tmpfs"), 1);
    assert_eq!(d.exactly("--init"), 1);
    assert!(args.iter().any(|a| a == "--add-host=models:192.0.2.9"));
}

#[test]
fn the_token_and_the_environment_are_not_in_the_arguments_and_nothing_controls_the_host() {
    let (d, _) = Dev::first("host");
    let args = d.session_args().join("\n");
    for word in ["test-token", "leak", "xterm-256color"] {
        lacks(&args, word);
    }
    lacks(&args, &d.checkout.to_string_lossy());
    for word in ["docker.sock", ".ssh", ".config", "--privileged"] {
        lacks(&args, word);
    }
}

// --- Later runs of a clone ---------------------------------------------------

#[test]
fn a_later_run_keeps_what_is_in_the_clone_and_the_host_runs_none_of_it() {
    let (d, _) = Dev::first("later");
    let t = d.t().to_path_buf();
    // Everything an agent could leave to be run later, and a person's own
    // work.
    let head = git(&d.clone, &["rev-parse", "HEAD"]);
    write(d.clone.join("in-progress.txt"), "mine\n");
    let hook = format!("#!/bin/sh\ntouch \"{}\"\n", t.join("ran-hook").display());
    for name in ["post-checkout", "reference-transaction"] {
        let p = d.clone.join(".git/hooks").join(name);
        write(&p, &hook);
        fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    }
    let mut config = OpenOptions::new()
        .append(true)
        .open(d.clone.join(".git/config"))
        .unwrap();
    std::io::Write::write_all(
        &mut config,
        format!(
            "[core]\n\tfsmonitor = touch {}; false\n\tsshCommand = touch {}\n",
            t.join("ran-fsmonitor").display(),
            t.join("ran-ssh").display()
        )
        .as_bytes(),
    )
    .unwrap();
    drop(config);
    git(
        &d.upstream,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "second",
        ],
    );
    git(&d.checkout, &["fetch", "-q", "origin"]);
    d.again();
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.containers(), 1);
    assert_eq!(read(d.clone.join("in-progress.txt")), "mine\n");
    assert_eq!(names(&t, |n| n.starts_with("ran-")), Vec::<String>::new());
    assert_eq!(
        git(
            &d.clone,
            &["-c", "core.fsmonitor=false", "rev-parse", "HEAD"]
        ),
        head
    );
}

#[test]
fn an_author_is_stored_next_to_the_clone_used_again_and_checked() {
    let (d, _) = Dev::first("author");
    d.again();
    let r = d.dev(&["main", "--author", "Alice Example <alice@example.com>"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let stored = d.devs.join("main.author");
    assert_eq!(
        read(&stored).trim_end(),
        "Alice Example <alice@example.com>"
    );
    assert_eq!(d.passed("GIT_CONFIG_VALUE_2"), "Alice Example");
    assert_eq!(d.passed("GIT_CONFIG_VALUE_3"), "alice@example.com");
    lacks(&r.out, "Test Bot");
    let out = Command::new("find")
        .arg(&d.clone)
        .args(["-name", "*.author"])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "");
    // The stored author is used on the next run without the option.
    d.again();
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.passed("GIT_CONFIG_VALUE_2"), "Alice Example");
    assert_eq!(d.passed("GIT_CONFIG_VALUE_3"), "alice@example.com");
    // A stored author that is not Name <email> starts no container.
    fs::write(&stored, "not an author\n").unwrap();
    d.again();
    let r = d.dev(&[]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "main.author");
    assert_eq!(d.containers(), 0);
}

#[test]
fn a_second_name_is_a_second_clone_with_its_own_author() {
    let d = Dev::new("second");
    let r = d.dev(&["main", "--author", "Alice Example <alice@example.com>"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    d.again();
    let r = d.dev(&["bob"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let bob = d.devs.join("bob");
    assert_eq!(d.after("-w"), [bob.display().to_string()]);
    assert_eq!(d.after("--name"), ["tehas-dev-bob"]);
    assert_eq!(d.passed("GIT_CONFIG_VALUE_2"), "Test Bot");
    assert_eq!(
        git(&bob, &["rev-parse", "HEAD"]),
        git(&d.checkout, &["rev-parse", "origin/main"])
    );
}

#[test]
fn a_clone_that_could_not_be_finished_is_not_left_to_pass_for_one() {
    let d = Dev::new("unfinished");
    // The clone is made by a fetch of the product's own remote, so a git that
    // will not fetch is the failure the rule is for. The tree is moved into
    // its place whole, or not at all: nothing of a name is left behind to
    // pass for a clone.
    let out = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(out.stdout).unwrap().trim().to_string();
    d.w.stub(
        GIT_BIN,
        &format!(r#"case " $* " in *' fetch '*) exit 1 ;; esac; exec {real} "$@""#),
    );
    let r = d.dev(&["carol"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "could not make the clone");
    assert_eq!(d.containers(), 0);
    assert_eq!(d.devs_with("carol"), Vec::<String>::new());
    // A state a person kept from an earlier clone is theirs: only what is
    // empty goes.
    let kept = d.devs.join("dora.state/sessions/one.jsonl");
    write(&kept, "mine\n");
    d.again();
    let r = d.dev(&["dora"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(read(&kept), "mine\n");
    fs::remove_dir_all(d.devs.join("dora.state")).unwrap();
    fs::remove_file(d.t().join("bin/git")).unwrap();
    d.again();
    let r = d.dev(&["carol"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        git(&d.devs.join("carol"), &["rev-parse", "HEAD"]),
        git(&d.checkout, &["rev-parse", "origin/main"])
    );
    assert_eq!(names(&d.devs, |n| n.starts_with('.')), Vec::<String>::new());
}

#[test]
fn the_arguments_after_the_dashes_reach_pi() {
    let (d, _) = Dev::first("dashes");
    d.again();
    let r = d.dev(&["main", "--", "-r", "--model", "a b"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        d.run_words(),
        [
            image(),
            "pi".into(),
            "-r".into(),
            "--model".into(),
            "a b".into()
        ]
    );
    d.again();
    let r = d.dev(&["--", "-r"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.after("-w"), [d.clone.display().to_string()]);
    let args = d.session_args();
    assert_eq!(args[args.len() - 2..], ["pi", "-r"]);
}

#[test]
fn a_directory_that_is_not_a_clone_is_left_alone() {
    let d = Dev::new("notes");
    let file = d.devs.join("notes/file.txt");
    write(&file, "keep\n");
    let r = d.dev(&["notes"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "not a clone");
    assert_eq!(read(&file), "keep\n");
    assert_eq!(d.containers(), 0);
}

// --- What the session is told, and what it ends with -----------------------

#[test]
fn running_cycles_are_announced_and_the_session_starts() {
    let d = Dev::new("running");
    let running = d.w.at().live(Live::Running);
    write(
        &running,
        r#"{"cycles":[{"issue":12,"running":true}],"last":null}"#,
    );
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "a cycle is running on issue 12");
    assert_eq!(d.containers(), 1);
    write(
        &running,
        r#"{"cycles":[],"last":{"issue":12,"running":false}}"#,
    );
    lacks(&d.dev(&[]).out, "issue 12");
    // Several running cycles are all named.
    write(
        &running,
        r#"{"cycles":[{"issue":12,"running":true},{"issue":14,"running":true}],"last":null}"#,
    );
    has(&d.dev(&[]).out, "cycles are running on issues 12, 14");
    // The one object an earlier version wrote is still read.
    write(&running, r#"{"issue":12,"running":true}"#);
    has(&d.dev(&[]).out, "a cycle is running on issue 12");
    write(&running, r#"{"issue":12,"running":false}"#);
    lacks(&d.dev(&[]).out, "issue 12");
}

#[test]
fn the_sessions_exit_status_is_passed_on() {
    let d = Dev::new("exit");
    d.w.stub(
        DOCKER_BIN,
        "[ \"$1\" != info ] || { cat \"$T/docker.info\"; exit; }\nexit 7",
    );
    assert_eq!(d.dev(&[]).rc, 7);
}

#[test]
fn the_room_counts_another_container_at_its_use_and_a_cycle_with_none_at_one_reserve() {
    let d = Dev::new("counts");
    d.slice_child(&"b".repeat(64), 3 * GIB, 0, 2 * GIB);
    let r = d.dev(&[]);
    has(&r.out, "tehas dev: tehas.slice has room for 2 more cycles");
    let at = d.w.at();
    fs::create_dir_all(at.cycles_dir()).unwrap();
    let lock = OpenOptions::new()
        .append(true)
        .create(true)
        .open(at.cycle_note(12, "lock"))
        .unwrap();
    lock.lock().unwrap();
    let r = d.dev(&[]);
    has(&r.out, "tehas dev: tehas.slice has room for 1 more cycles");
    // The cycle's container is in the slice: it is counted once, at its
    // floor.
    let c = "c".repeat(64);
    fs::write(at.cycle_note(12, "cid"), format!("{c}\n")).unwrap();
    d.slice_child(&c, 1000, 0, 2 * GIB);
    let r = d.dev(&[]);
    has(&r.out, "tehas dev: tehas.slice has room for 1 more cycles");
    drop(lock);
}

#[test]
fn a_slice_under_pressure_or_unread_has_no_room_and_the_session_still_starts() {
    let d = Dev::new("pressure");
    d.slice_state("12.00");
    d.slice_child(&"b".repeat(64), 5 * GIB, 0, 2 * GIB);
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        "tehas dev: tehas.slice has room for 0 more cycles (it is under memory pressure)",
    );
    d.slice_good();
    let pressure = d.slice_dir().join("memory.pressure");
    fs::remove_file(&pressure).unwrap();
    let r = d.dev(&[]);
    has(
        &r.out,
        &format!(
            "tehas dev: tehas.slice has room for 0 more cycles (its use could not be read: {} cannot be read)",
            pressure.display()
        ),
    );
    assert_eq!(d.containers(), 2);
}

#[test]
fn an_answer_that_comes_late_is_still_the_answer() {
    // The bound on the host calls of the slice check is `timeout` on
    // TEHAS_SLICE_WAIT (console/core/src/slice.rs), counted on the real
    // clock: a starved runner once ran the systemctl stub past the 10 s of
    // its default, the answer was lost with it and the session was refused
    // as if there were no slice at all (#3399). Here the bound is the
    // test's: the run answers a stub that is slower than the bound it was
    // given, and the session starts on its answer.
    let d = Dev::new("late");
    d.w.env("TEHAS_SLICE_WAIT", "1");
    d.w.stub(SYSTEMCTL_BIN, "sleep 2\ncat \"$T/slice.show\"");
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "tehas dev: tehas.slice has room for 4 more cycles");
    assert_eq!(d.containers(), 1);
}

// --- The session's build output ---------------------------------------------

#[test]
fn a_build_output_that_is_not_a_directory_starts_no_session() {
    let (d, _) = Dev::first("target-file");
    let target = d.state.join("target");
    let says = format!("{} is not a directory", target.display());
    fs::remove_dir_all(&target).unwrap();
    fs::write(&target, "").unwrap();
    d.again();
    let r = d.dev(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, &says);
    assert_eq!(d.containers(), 0);
    // A symlink to a directory is no mount source either: the session would
    // build where it points, outside the clone's state, and mkdir -p answers
    // 0 for it.
    fs::remove_file(&target).unwrap();
    let outside = d.t().join("outside-target");
    fs::create_dir_all(&outside).unwrap();
    symlink(&outside, &target).unwrap();
    d.again();
    let r = d.dev(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, &says);
    assert_eq!(d.containers(), 0);
}

#[test]
fn the_build_output_of_a_clone_the_command_made_is_owned_empty_and_there_when_docker_is_called() {
    let d = Dev::new("target-made");
    let r = d.dev(&["bob3"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let target = d.devs.join("bob3.state/target");
    // Empty, so what a session builds is its own, and owned by the user the
    // container runs as, not by root: Docker would make a missing source
    // root-owned.
    assert_eq!(under(&target), 0);
    assert_eq!(fs::metadata(&target).unwrap().uid().to_string(), id("-u"));
    assert_eq!(d.exactly(&format!("{}:{TARGET}", target.display())), 1);
}

#[test]
fn the_build_of_the_last_session_of_a_clone_survives_the_next_session() {
    let d = Dev::new("target-kept");
    // The gate of the next session builds on what the last one built: the
    // file the earlier build left is still there after a run of the command,
    // which neither empties the directory it was handed nor replaces it.
    let built = d.devs.join("bob2.state/target/debug/console");
    let session = d.devs.join("bob2.state/sessions/one.jsonl");
    write(&built, "built\n");
    write(&session, "mine\n");
    let r = d.dev(&["bob2"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(&built), "built\n");
    assert_eq!(read(&session), "mine\n");
    d.again();
    let r = d.dev(&["bob2"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(&built), "built\n");
}

#[test]
fn a_session_whose_build_output_docker_would_have_to_make_is_refused() {
    let d = Dev::new("target-guard");
    let r = d.dev(&["bob2"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    // Two claims about the mount source, both read from the recorded call.
    // The stub refuses a container whose build output source is not a
    // directory, so a run that got here with none answers nothing and the
    // case fails. And the source is older than the record of the call, so
    // this command made it and Docker was not left to. The comparison is only
    // as sharp as the clock: the tree is put a minute behind before the run.
    d.again();
    d.w.stub(DOCKER_BIN, &guard());
    let state = d.devs.join("bob2.state");
    let target = state.join("target");
    fs::remove_dir_all(&target).unwrap();
    let out = Command::new("find")
        .arg(&state)
        .args(["-exec", "touch", "-d", "1 minute ago", "{}", "+"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    std::thread::sleep(Duration::from_millis(1100));
    let r = d.dev(&["bob2"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.containers(), 1);
    assert_eq!(under(&target), 0);
    assert_eq!(d.exactly(&format!("{}:{TARGET}", target.display())), 1);
    // The directory predates the call that mounted it.
    let made = fs::metadata(&target).unwrap().modified().unwrap();
    let call = fs::metadata(d.t().join("calls/docker.args.1"))
        .unwrap()
        .modified()
        .unwrap();
    assert!(made < call, "{made:?} is not before {call:?}");
}

// --- Without a usable slice ---------------------------------------------------

#[test]
fn refuses_with_78_without_the_slice_before_any_docker_run() {
    let d = Dev::new("no-slice");
    d.slice_show(&[
        "FragmentPath=",
        "ActiveState=inactive",
        "MemoryMax=infinity",
    ]);
    let r = d.dev(&["zed", "--author", "Zed Example <zed@example.com>"]);
    d.refused(&r);
    has(
        &r.out,
        "tehas dev: no slice file on this host (sudo ./bootstrap.sh slice)",
    );
}

#[test]
fn a_cgroupfs_driver_cgroup_v1_and_a_silent_docker_are_refused_the_same_way() {
    let d = Dev::new("driver");
    for answer in ["cgroupfs 2", "systemd 1", ""] {
        d.again();
        d.slice_good();
        d.w.fx("docker.info", &format!("{answer}\n"));
        let r = d.dev(&["zed"]);
        d.refused(&r);
        has(&r.out, "tehas dev: ");
        has(&r.out, "ocker");
    }
}

#[test]
fn a_reserve_above_the_ceiling_is_refused() {
    let d = Dev::new("reserve");
    d.w.minimal(&["TEHAS_CYCLE_RESERVE=3g"]);
    let r = d.dev(&["zed"]);
    d.refused(&r);
    has(
        &r.out,
        "tehas dev: TEHAS_CYCLE_RESERVE=3g is more than a container may use here (2048m",
    );
}

// --- The issue's images -------------------------------------------------------

#[test]
fn with_an_issue_the_session_gets_the_issue_images_read_only_and_the_variable_that_names_them() {
    let d = Dev::new("issue-images");
    d.attach_on();
    d.net(&format!("{ASSETS}/1111"), PNG);
    d.issue_is(&format!("Look ![shot]({ASSETS}/1111)"), "OWNER");
    // The image reads the manifest, so the session is given them: the label
    // the image carries, 40 bytes and 1.
    d.w.fx("image.label", &format!("{}|1\n", "a".repeat(40)));
    let r = d.dev(&["--issue", "7"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.containers(), 1);
    let imgs = d.images_dir();
    let mut want = d.mounts();
    want.push(format!("{}:{}:ro", imgs.display(), imgs.display()));
    assert_eq!(sorted(d.after("-v")), sorted(want));
    assert_eq!(d.passed_count("PI_ENSEMBLE_EXTRA_IMAGE_DIRS"), 1);
    assert_eq!(
        d.passed("PI_ENSEMBLE_EXTRA_IMAGE_DIRS"),
        imgs.display().to_string()
    );
    d.env_names_are(&["PI_ENSEMBLE_EXTRA_IMAGE_DIRS"]);
    let args = d.session_args();
    let valued = format!("--name {DOCKER_OPTS} --user -w -v -e");
    assert_eq!(
        unknown_options(&args, &image(), &valued, "--rm -it --init"),
        Vec::<String>::new()
    );
    assert_eq!(
        names(&imgs, |_| true),
        ["image-1.png".to_string(), "manifest.json".to_string()]
    );
    has(
        &r.out,
        "tehas dev: Tehas gave this session 1 image from the issue text.",
    );
    let _ = fs::remove_file(d.t().join("image.label"));
    lacks(&d.session_args().join("\n"), "/elsewhere");
}

#[test]
fn without_an_issue_the_session_gets_neither_and_the_instances_image_directory_is_not_passed_on() {
    let d = Dev::new("no-issue-images");
    d.attach_on();
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(sorted(d.after("-v")), d.mounts());
    assert_eq!(d.passed_count("PI_ENSEMBLE_EXTRA_IMAGE_DIRS"), 0);
    d.env_names_are(&[]);
}

#[test]
fn an_outsiders_issue_gives_its_images_only_when_an_allowed_account_applied_the_last_ready() {
    let d = Dev::new("outsider-images");
    for (who, got) in [("alice", "1"), ("mallory", "0")] {
        d.attach_on();
        d.net(&format!("{ASSETS}/1111"), PNG);
        d.issue_is(&format!("Look ![shot]({ASSETS}/1111)"), "NONE");
        d.labelled_by(who);
        let r = d.dev(&["--issue", "7"]);
        assert_eq!(r.rc, 0, "{who}: {}", r.out);
        let manifest = read(d.images_dir().join("manifest.json"));
        assert_eq!(jq(".images | length", &manifest), got, "{who}: {manifest}");
    }
    // The vouch's own case: mallory stands on the allowed list and is
    // recorded, and the event carries another id: mallory is doubted, said
    // once, and gives no images.
    d.attach_on();
    d.net(&format!("{ASSETS}/1111"), PNG);
    d.issue_is(&format!("Look ![shot]({ASSETS}/1111)"), "NONE");
    d.w.minimal(&[
        "TEHAS_ALLOWED_LABELERS='alice mallory'",
        "TEHAS_WORK_IMAGES=1",
        "PI_ENSEMBLE_EXTRA_IMAGE_DIRS=/elsewhere",
    ]);
    d.ids(&["mallory"]);
    d.labelled_by_id("mallory", uid("mallory") + 1);
    let r = d.dev_to_err(&["--issue", "7"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &read(d.t().join("dev.err")),
        &format!(
            "mallory acted with the user id {}, not the recorded {}",
            uid("mallory") + 1,
            uid("mallory")
        ),
    );
    let manifest = read(d.images_dir().join("manifest.json"));
    assert_eq!(jq(".images | length", &manifest), "0", "{manifest}");
}

#[test]
fn an_image_that_cannot_be_fetched_starts_no_session() {
    let d = Dev::new("image-gone");
    d.attach_on();
    d.issue_is(&format!("Look ![shot]({ASSETS}/9999)"), "OWNER");
    let r = d.dev(&["--issue", "7"]);
    assert_eq!(r.rc, 4, "{}", r.out);
    assert_eq!(d.containers(), 0);
    has(
        &r.out,
        &format!("tehas dev: {ASSETS}/9999 could not be fetched, not starting a session"),
    );
    assert!(!d.images_dir().exists());
}

#[test]
fn an_issue_on_an_instance_that_gives_no_images_starts_nothing() {
    let d = Dev::new("no-images-instance");
    d.attach_on();
    d.w.minimal(&[]);
    let r = d.dev(&["--issue", "7"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(d.containers(), 0);
    assert_eq!(format!("{}{}", d.w.gh(), d.w.calls("curl")), "");
}

#[test]
fn a_fault_stops_before_github_is_called_and_before_anything_is_written() {
    // A fault that is told before GitHub is asked: nothing is fetched, no
    // container starts, and no images directory is left.
    #[track_caller]
    fn nothing_fetched(d: &Dev, r: &Run, rc: i32) {
        assert_eq!(r.rc, rc, "{}", r.out);
        assert_eq!(d.containers(), 0);
        assert_eq!(format!("{}{}", d.w.gh(), d.w.calls("curl")), "");
        assert_eq!(d.devs_with(".images"), Vec::<String>::new());
    }
    let d = Dev::new("fault-before-github");
    d.attach_on();
    d.slice_show(&[
        "FragmentPath=",
        "ActiveState=inactive",
        "MemoryMax=infinity",
    ]);
    let r = d.dev(&["--issue", "7"]);
    nothing_fetched(&d, &r, 78);
    has(
        &r.out,
        "tehas dev: no slice file on this host (sudo ./bootstrap.sh slice)",
    );
    d.attach_on();
    d.slice_good();
    write(d.devs.join("notes/file.txt"), "keep\n");
    let r = d.dev(&["notes", "--issue", "7"]);
    nothing_fetched(&d, &r, 78);
    has(&r.out, "not a clone");
    let _ = fs::remove_dir_all(d.devs.join("notes"));
    d.attach_on();
    write(d.devs.join("main.author"), "not an author\n");
    let r = d.dev(&["--issue", "7"]);
    nothing_fetched(&d, &r, 64);
    has(&r.out, "main.author");
}

#[test]
fn an_issue_without_a_number_is_refused() {
    let d = Dev::new("issue-bad");
    for bad in [
        vec!["--issue"],
        vec!["--issue", "x"],
        vec!["--issue", "07"],
        vec!["--issue", ""],
    ] {
        d.attach_on();
        let r = d.dev(&bad);
        assert_eq!(r.rc, 64, "{bad:?}: {}", r.out);
        assert_eq!(d.containers(), 0);
    }
}

// --- The git identity, and the lock of the session ----------------------------

#[test]
fn no_git_identity_at_all_starts_no_container() {
    let d = Dev::new("no-identity");
    d.w.fx("home/.gitconfig", "");
    let r = d.dev(&["bob"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "user.name");
    assert_eq!(d.containers(), 0);
}

#[test]
fn a_clone_whose_lock_another_holds_waits_for_it_and_then_starts_its_session() {
    let d = Dev::new("lock-wait");
    d.again();
    d.env(&["GH_TOKEN=test-token"]);
    let lock = d.w.at().dev_lock("erin");
    // What the session's container sees: the lock is held while it starts.
    d.w.stub(
        DOCKER_BIN,
        &format!(
            "{}\nflock -n '{}' true || echo held >\"$T/calls/docker.lock\"",
            docker(),
            lock.display()
        ),
    );
    let h = Arc::new(hold(&lock));
    // The lock comes free once the command says it is waiting, not after a
    // guess at how long the wait takes.
    let killer = free_when(d.t().join("dev.err"), Arc::clone(&h), "waiting");
    let r = d.dev_to_err(&["erin"]);
    killer.join().unwrap();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&read(d.t().join("dev.err")), "is held");
    assert_eq!(d.containers(), 1);
    let target = format!("{}/erin.state/target:{}", d.devs.display(), TARGET);
    has(&d.session_args().join("\n"), &target);
    assert_eq!(under(&d.devs.join("erin.state/target")), 0);
    // The lock of the session is the clone's own, named by its clone, held
    // for the session's life, and beside the locks of the cycles rather than
    // among them.
    assert_eq!(read(d.t().join("calls/docker.lock")).trim_end(), "held");
    assert!(!d.w.at().cycles_dir().join("erin.lock").exists());
    h.release();
}

#[test]
fn the_build_output_taken_during_the_wait_is_made_again_and_docker_is_not_given_the_lock() {
    let d = Dev::new("lock-target");
    d.again();
    d.env(&["GH_TOKEN=test-token"]);
    d.slice_good();
    d.w.stub(DOCKER_BIN, &frank_docker());
    let lock = d.w.at().dev_lock("frank");
    // The order the case is about: the command waits on the lock, the cleaner
    // takes the build output away during that wait, and the lock comes free
    // afterwards. Each of the three is told by a marker rather than by a
    // count of looks: the lock the holder has taken, the target the command
    // made, and the target the case removed.
    let h = Arc::new(hold(&lock));
    let target = d.devs.join("frank.state/target");
    let held = Arc::clone(&h);
    let cleaner = std::thread::spawn(move || {
        for _ in 0..600 {
            if target.is_dir() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = fs::remove_dir(&target);
        held.release();
    });
    let r = d.dev(&["frank"]);
    cleaner.join().unwrap();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.containers(), 1);
    assert_eq!(
        fs::metadata(d.devs.join("frank.state/target"))
            .unwrap()
            .uid()
            .to_string(),
        id("-u")
    );
    assert_eq!(read(d.t().join("calls/docker.fd9")), "");
    h.release();
}

#[test]
fn a_lock_that_is_not_free_in_time_starts_no_session_and_says_who_holds_it() {
    let d = Dev::new("lock-timeout");
    d.again();
    d.env(&["TEHAS_DEV_LOCK_WAIT=1", "GH_TOKEN=test-token"]);
    d.slice_good();
    // The holder is the sleep the case left behind, so the line names that
    // account: the person running the other session.
    let lock = d.w.at().dev_lock("erin");
    let h = hold(&lock);
    let (fuser, ps) = (on_path("fuser"), on_path("ps"));
    let holder_user = h.user();
    // The case waits one second of the five minutes the command asks.
    let r = d.dev(&["erin"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(d.containers(), 0);
    lacks(&d.w.calls(DOCKER_BIN), "run ");
    has(&r.out, &format!("{} is held", lock.display()));
    has(&r.out, "waiting 1 seconds for it");
    // fuser and ps are no part of what the gate needs. Without them the line
    // stops at "is held".
    if fuser && ps {
        has(&r.out, &format!("is held by {holder_user}"));
        lacks(&r.out, "console");
    }
    assert!(!d.devs.join("erin").exists());
    // The refusal neither makes the clone nor takes what an earlier session
    // of it left: the lock is asked for before the tree is made, and nothing
    // is removed on the way to the refusal.
    fs::create_dir_all(d.devs.join("erin")).unwrap();
    write(d.devs.join("erin.state/target/debug/console"), "built\n");
    let r = d.dev(&["erin"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    assert!(!d.devs.join("erin/.git").exists());
    assert_eq!(
        read(d.devs.join("erin.state/target/debug/console")),
        "built\n"
    );
    h.release();
}

// --- A disposable session: a fresh clone, removed with it -------------------

/// As `docker`, and what the session found in place when its container
/// started: the clone, its marker, and a file an earlier session left.
fn seeing(d: &Dev, name: &str, rc: u8) -> String {
    let tree = d.devs.join(name);
    let marker = d.devs.join(format!("{name}.disposable"));
    format!(
        "{}\n[ ! -d '{tree}/.git' ] || echo clone >>\"$T/calls/docker.seen\"\n\
         [ ! -e '{marker}' ] || echo marked >>\"$T/calls/docker.seen\"\n\
         [ ! -e '{tree}/left.txt' ] || echo left >>\"$T/calls/docker.seen\"\n\
         [ ! -e '{tree}.state/sessions/old.jsonl' ] || echo old >>\"$T/calls/docker.seen\"\n\
         exit {rc}",
        docker(),
        tree = tree.display(),
        marker = marker.display(),
    )
}

#[test]
fn a_disposable_session_starts_in_a_fresh_clone_and_leaves_nothing_of_its_name() {
    let d = Dev::new("disposable");
    d.w.stub(DOCKER_BIN, &seeing(&d, "p-alice", 0));
    let r = d.dev(&[
        "p-alice",
        "--disposable",
        "--author",
        "Alice <alice@example.com>",
    ]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.containers(), 1);
    assert_eq!(read(d.t().join("calls/docker.seen")), "clone\nmarked\n");
    let tree = d.devs.join("p-alice");
    has(
        &d.session_args().join("\n"),
        &format!("{}:{}", tree.display(), tree.display()),
    );
    assert_eq!(d.passed("GIT_CONFIG_VALUE_2"), "Alice");
    // The clone, its state, its marker and its author are gone with it.
    assert_eq!(d.devs_with("p-alice"), Vec::<String>::new());
    assert_eq!(names(&d.devs, |n| n.starts_with('.')), Vec::<String>::new());
    has(&r.out, "removed");
}

#[test]
fn a_disposable_session_passes_on_its_status_and_is_removed_all_the_same() {
    let d = Dev::new("disposable-exit");
    d.w.stub(DOCKER_BIN, &seeing(&d, "p-bob", 7));
    let r = d.dev(&["p-bob", "--disposable"]);
    assert_eq!(r.rc, 7, "{}", r.out);
    assert_eq!(read(d.t().join("calls/docker.seen")), "clone\nmarked\n");
    assert_eq!(d.devs_with("p-bob"), Vec::<String>::new());
}

#[test]
fn a_disposable_session_reads_no_stored_author_and_stores_none() {
    let d = Dev::new("disposable-author");
    write(d.devs.join("p-carol.author"), "Mallory <m@example.com>\n");
    let r = d.dev(&["p-carol", "--disposable"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.passed("GIT_CONFIG_VALUE_2"), "Test Bot");
    // An author file it did not write is not its own to remove.
    assert_eq!(
        read(d.devs.join("p-carol.author")),
        "Mallory <m@example.com>\n"
    );
    fs::remove_file(d.devs.join("p-carol.author")).unwrap();
    d.again();
    let r = d.dev(&[
        "p-carol",
        "--disposable",
        "--author",
        "Carol <c@example.com>",
    ]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.passed("GIT_CONFIG_VALUE_2"), "Carol");
    assert!(!d.devs.join("p-carol.author").exists());
}

#[test]
fn a_disposable_session_never_takes_a_kept_clone() {
    let (d, _) = Dev::first("disposable-kept");
    write(d.clone.join("mine.txt"), "mine\n");
    write(d.state.join("sessions/one.jsonl"), "mine\n");
    d.again();
    let r = d.dev(&["main", "--disposable"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "is a kept clone");
    assert_eq!(d.containers(), 0);
    assert_eq!(read(d.clone.join("mine.txt")), "mine\n");
    assert_eq!(read(d.state.join("sessions/one.jsonl")), "mine\n");
    assert!(!d.devs.join("main.disposable").exists());
    // Nor a directory that is no clone at all.
    let file = d.devs.join("notes/file.txt");
    write(&file, "keep\n");
    let r = d.dev(&["notes", "--disposable"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(read(&file), "keep\n");
    assert_eq!(d.containers(), 0);
}

#[test]
fn a_kept_session_does_not_start_in_what_a_disposable_one_left() {
    let d = Dev::new("disposable-left-kept");
    write(d.devs.join("p-dan/left.txt"), "left\n");
    fs::create_dir_all(d.devs.join("p-dan/.git")).unwrap();
    write(d.devs.join("p-dan.disposable"), "");
    let r = d.dev(&["p-dan"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "--disposable");
    assert_eq!(d.containers(), 0);
    assert_eq!(read(d.devs.join("p-dan/left.txt")), "left\n");
}

#[test]
fn what_a_disposable_session_left_is_removed_before_the_next_one_starts() {
    let d = Dev::new("disposable-left");
    // A session whose command was killed: its marker, a clone with work in
    // it, and its state.
    write(d.devs.join("p-erin/left.txt"), "left\n");
    fs::create_dir_all(d.devs.join("p-erin/.git")).unwrap();
    write(d.devs.join("p-erin.state/sessions/old.jsonl"), "old\n");
    write(d.devs.join("p-erin.disposable"), "");
    // A directory the container left without its write bit.
    let locked = d.devs.join("p-erin/locked");
    write(locked.join("f"), "x\n");
    fs::set_permissions(&locked, std::os::unix::fs::PermissionsExt::from_mode(0o555)).unwrap();
    d.w.stub(DOCKER_BIN, &seeing(&d, "p-erin", 0));
    let r = d.dev(&["p-erin", "--disposable"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(d.t().join("calls/docker.seen")), "clone\nmarked\n");
    assert_eq!(d.devs_with("p-erin"), Vec::<String>::new());
}

#[test]
fn a_disposable_clone_that_could_not_be_made_leaves_nothing() {
    let d = Dev::new("disposable-unfinished");
    let out = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(out.stdout).unwrap().trim().to_string();
    d.w.stub(
        GIT_BIN,
        &format!(r#"case " $* " in *'.p-fay.making fetch '*) exit 1 ;; esac; exec {real} "$@""#),
    );
    let r = d.dev(&["p-fay", "--disposable"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "could not make the clone");
    assert_eq!(d.containers(), 0);
    assert_eq!(d.devs_with("p-fay"), Vec::<String>::new());
    assert_eq!(names(&d.devs, |n| n.starts_with('.')), Vec::<String>::new());
}

#[test]
fn what_could_not_be_removed_is_named_with_74_and_its_marker_stays() {
    if id("-u") == "0" {
        // root writes where the mode says no, so nothing here can fail.
        return;
    }
    let d = Dev::new("disposable-stays");
    // The session leaves the directory of clones without its write bit, so
    // nothing in it can be removed.
    let devs = d.devs.display().to_string();
    d.w.stub(
        DOCKER_BIN,
        &format!("{}\nchmod 555 '{devs}'\nexit 0", docker()),
    );
    let r = d.dev(&["p-gus", "--disposable"]);
    let open = || fs::set_permissions(&d.devs, std::os::unix::fs::PermissionsExt::from_mode(0o755));
    open().unwrap();
    assert_eq!(r.rc, 74, "{}", r.out);
    has(&r.out, &d.devs.join("p-gus").display().to_string());
    assert!(d.devs.join("p-gus.disposable").exists());
    // The next start of the name removes it.
    d.again();
    d.w.stub(DOCKER_BIN, &docker());
    let r = d.dev(&["p-gus", "--disposable"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.devs_with("p-gus"), Vec::<String>::new());
}

#[test]
fn a_disposable_session_with_an_issue_has_its_images_removed_with_it() {
    let d = Dev::new("disposable-images");
    d.attach_on();
    d.net(&format!("{ASSETS}/1111"), PNG);
    d.issue_is(&format!("Look ![shot]({ASSETS}/1111)"), "OWNER");
    d.w.fx("image.label", &format!("{}|1\n", "a".repeat(40)));
    let r = d.dev(&["--disposable", "--issue", "7"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.containers(), 1);
    let imgs = d.images_dir();
    has(
        &d.session_args().join("\n"),
        &format!("{}:{}:ro", imgs.display(), imgs.display()),
    );
    assert!(!imgs.exists());
    assert_eq!(d.devs_with("main"), Vec::<String>::new());
}

#[test]
fn a_disposable_session_holds_the_lock_of_its_name_for_its_life() {
    let d = Dev::new("disposable-lock");
    let lock = d.w.at().dev_lock("p-hal");
    d.w.stub(
        DOCKER_BIN,
        &format!(
            "{}\nflock -n '{}' true || echo held >\"$T/calls/docker.lock\"",
            docker(),
            lock.display()
        ),
    );
    let r = d.dev(&["p-hal", "--disposable"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(d.t().join("calls/docker.lock")).trim_end(), "held");
    assert_eq!(d.devs_with("p-hal"), Vec::<String>::new());
}

/// As `docker`, and the commit the clone was at when the container started.
fn seeing_head(d: &Dev, name: &str) -> String {
    format!(
        "{}\ngit -C '{}' rev-parse HEAD >\"$T/calls/docker.head\"\nexit 0",
        docker(),
        d.devs.join(name).display(),
    )
}

/// A commit on the product's remote that the checkout has not fetched.
fn ahead(d: &Dev) -> String {
    git(
        &d.upstream,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            "second",
        ],
    );
    git(&d.upstream, &["rev-parse", "HEAD"])
}

#[test]
fn a_disposable_session_starts_at_the_tip_the_product_remote_has_now() {
    let d = Dev::new("disposable-fresh");
    let before = git(&d.checkout, &["rev-parse", "origin/main"]);
    let tip = ahead(&d);
    assert_ne!(before, tip);
    d.w.stub(DOCKER_BIN, &seeing_head(&d, "p-ida"));
    let r = d.dev(&["p-ida", "--disposable"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(d.t().join("calls/docker.head")).trim_end(), tip);
    // The fetch is bounded, as the clone's own is.
    has(&read(d.t().join("calls/timeout")), "fetch");
    assert_eq!(git(&d.checkout, &["rev-parse", "origin/main"]), tip);
    assert_eq!(d.devs_with("p-ida"), Vec::<String>::new());
}

#[test]
fn a_disposable_start_whose_fetch_fails_refuses_with_1_and_makes_nothing() {
    let d = Dev::new("disposable-unreachable");
    // The product's address, at a place nothing answers.
    let gone = d.t().join("gone/acme/widget");
    git(
        &d.checkout,
        &["remote", "set-url", "origin", &gone.to_string_lossy()],
    );
    let r = d.dev(&["p-jo", "--disposable"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "could not fetch");
    assert_eq!(d.containers(), 0);
    assert_eq!(d.devs_with("p-jo"), Vec::<String>::new());
    assert_eq!(names(&d.devs, |n| n.starts_with('.')), Vec::<String>::new());
    // What an earlier session of the name left stays as it was.
    write(d.devs.join("p-kim/left.txt"), "left\n");
    fs::create_dir_all(d.devs.join("p-kim/.git")).unwrap();
    write(d.devs.join("p-kim.disposable"), "");
    let r = d.dev(&["p-kim", "--disposable"]);
    assert_eq!(r.rc, 1, "{}", r.out);
    assert_eq!(read(d.devs.join("p-kim/left.txt")), "left\n");
    assert!(d.devs.join("p-kim.disposable").exists());
    assert_eq!(d.containers(), 0);
}

#[test]
fn a_kept_session_starts_from_what_the_checkout_last_fetched_and_fetches_nothing() {
    let d = Dev::new("kept-no-fetch");
    let before = git(&d.checkout, &["rev-parse", "origin/main"]);
    ahead(&d);
    // The product's address, at a place nothing answers.
    let gone = d.t().join("gone/acme/widget");
    git(
        &d.checkout,
        &["remote", "set-url", "origin", &gone.to_string_lossy()],
    );
    d.w.stub(DOCKER_BIN, &seeing_head(&d, "main"));
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(d.t().join("calls/docker.head")).trim_end(), before);
}

#[test]
fn a_kept_clone_made_while_a_disposable_start_waits_on_the_lock_is_not_taken() {
    let d = Dev::new("disposable-race");
    let lock = d.w.at().dev_lock("p-lee");
    // A kept session of the name holds the lock and makes its clone while the
    // disposable start waits: the start saw no clone before the wait, and
    // there is one when the lock comes free.
    let h = Arc::new(hold(&lock));
    let target = d.devs.join("p-lee.state/target");
    let tree = d.devs.join("p-lee");
    let held = Arc::clone(&h);
    let kept = std::thread::spawn(move || {
        for _ in 0..600 {
            if target.is_dir() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        fs::create_dir_all(tree.join(".git")).unwrap();
        write(tree.join("mine.txt"), "mine\n");
        held.release();
    });
    let r = d.dev(&["p-lee", "--disposable"]);
    kept.join().unwrap();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "is a kept clone");
    assert_eq!(d.containers(), 0);
    assert_eq!(read(d.devs.join("p-lee/mine.txt")), "mine\n");
    assert!(d.devs.join("p-lee/.git").is_dir());
    assert!(!d.devs.join("p-lee.disposable").exists());
    h.release();
}

#[test]
fn a_disposable_session_refused_after_its_clone_is_made_leaves_nothing() {
    let d = Dev::new("disposable-late-refusal");
    let out = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(out.stdout).unwrap().trim().to_string();
    // The sandbox cannot be prepared: where its cache directory goes, a file.
    let state = d.devs.join("p-max.state");
    d.w.stub(
        GIT_BIN,
        &format!(
            "{real} \"$@\"\nrc=$?\n[ ! -d '{s}' ] || [ -e '{s}/cache' ] || : >'{s}/cache'\nexit $rc",
            s = state.display()
        ),
    );
    let r = d.dev(&["p-max", "--disposable"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "could not prepare the sandbox");
    has(&r.out, "made ");
    assert_eq!(d.containers(), 0);
    assert_eq!(d.devs_with("p-max"), Vec::<String>::new());
    assert_eq!(names(&d.devs, |n| n.starts_with('.')), Vec::<String>::new());
    // The network cannot be given: the egress proxy is asked for and this
    // host has no program to run it.
    d.again();
    d.w.stub(GIT_BIN, &format!("exec {real} \"$@\""));
    d.w.minimal(&[ALIAS, "TEHAS_EGRESS=1"]);
    let r = d.dev(&["p-ned", "--disposable"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "tehas-mcp: run install.sh, not starting a session");
    has(&r.out, "made ");
    assert_eq!(d.containers(), 0);
    assert_eq!(d.devs_with("p-ned"), Vec::<String>::new());
    assert_eq!(names(&d.devs, |n| n.starts_with('.')), Vec::<String>::new());
}

#[test]
fn a_disposable_session_whose_command_is_hung_up_on_or_terminated_is_still_removed() {
    for (name, sig) in [("p-oz", "HUP"), ("p-pat", "TERM")] {
        let d = Dev::new(&format!("disposable-{sig}"));
        // The terminal closes, or the command is told to stop: the command is
        // sent the signal while its container runs, and the container ends.
        d.w.stub(
            DOCKER_BIN,
            &format!(
                "{}\nif [ \"$1\" = run ]; then kill -{sig} \"$PPID\"; sleep 1; fi\nexit 0",
                docker()
            ),
        );
        let r = d.dev(&[name, "--disposable"]);
        assert_eq!(r.rc, 0, "{sig}: {}", r.out);
        // The run, and the stop of the container named for it.
        assert_eq!(d.containers(), 2, "{sig}");
        assert_eq!(
            read(d.t().join("calls/docker.args.2")).trim(),
            format!("rm\n-f\ntehas-dev-{name}"),
            "{sig}"
        );
        has(&r.out, "removed");
        assert_eq!(d.devs_with(name), Vec::<String>::new(), "{sig}");
    }
}

#[test]
fn a_disposable_session_stops_its_container_by_name_before_it_removes_the_clone() {
    let d = Dev::new("disposable-stop");
    let tree = d.devs.join("p-qui").join(".git");
    let marker = d.devs.join("p-qui.disposable");
    // The run call takes the signal and ends the client, as a hangup does.
    // The stop call names what still stands while it is made: the removal
    // takes them only after it returns.
    d.w.stub(
        DOCKER_BIN,
        &format!(
            "{}
if [ \"$1\" = run ]; then kill -HUP \"$PPID\"; sleep 1; exit 0; fi
if [ \"$1\" = rm ]; then
  [ -d '{}' ] && echo tree >>\"$T/calls/docker.stop\"
  [ -e '{}' ] && echo marked >>\"$T/calls/docker.stop\"
  exit 0
fi
exit 0",
            docker(),
            tree.display(),
            marker.display(),
        ),
    );
    let r = d.dev(&["p-qui", "--disposable"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.containers(), 2);
    assert_eq!(read(d.t().join("calls/docker.stop")), "tree\nmarked\n");
    has(&r.out, "removed");
    assert_eq!(d.devs_with("p-qui"), Vec::<String>::new());
}

#[test]
fn a_disposable_start_whose_marker_cannot_be_written_refuses_with_78() {
    if id("-u") == "0" {
        // root writes where the mode says no, so nothing here can fail.
        return;
    }
    let d = Dev::new("disposable-marker");
    let found = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(found.stdout).unwrap().trim().to_string();
    let devs = d.devs.display().to_string();
    // The fetch of the tip goes first; as it is asked for, the directory of
    // clones loses its write bit, so the marker cannot be written under it.
    d.w.stub(
        GIT_BIN,
        &format!(
            r#"case " $* " in *" -C {c} fetch -q --no-tags origin "*) chmod 555 '{devs}' ;; esac; exec {real} "$@""#,
            c = d.checkout.display(),
        ),
    );
    let r = d.dev(&["p-ron", "--disposable"]);
    fs::set_permissions(&d.devs, PermissionsExt::from_mode(0o755)).unwrap();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "cannot write");
    has(
        &r.out,
        &d.devs.join("p-ron.disposable").display().to_string(),
    );
    assert!(!d.devs.join("p-ron.disposable").exists());
    assert!(!d.devs.join("p-ron").exists());
    assert_eq!(d.containers(), 0);
    assert_eq!(names(&d.devs, |n| n.starts_with('.')), Vec::<String>::new());
    // What the lock made before the refusal, the empty state, goes with the
    // next start of the name.
    assert!(d.devs.join("p-ron.state").is_dir());
    d.again();
    d.w.stub(GIT_BIN, &format!("exec {real} \"$@\""));
    let r = d.dev(&["p-ron", "--disposable"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.devs_with("p-ron"), Vec::<String>::new());
}

#[test]
fn a_marker_that_is_not_a_regular_file_is_not_taken_and_not_followed() {
    let d = Dev::new("disposable-planted");
    // A link at the marker's name, to a file of someone's.
    let theirs = d.t().join("theirs.txt");
    write(&theirs, "theirs\n");
    fs::create_dir_all(&d.devs).unwrap();
    symlink(&theirs, d.devs.join("p-quin.disposable")).unwrap();
    let r = d.dev(&["p-quin", "--disposable"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "p-quin.disposable is not a file this command wrote");
    assert_eq!(read(&theirs), "theirs\n");
    assert!(d.devs.join("p-quin.disposable").is_symlink());
    assert_eq!(d.containers(), 0);
    assert!(!d.devs.join("p-quin").exists());
    // A directory at its name, with a clone beside it.
    fs::create_dir_all(d.devs.join("p-rex.disposable")).unwrap();
    write(d.devs.join("p-rex/mine.txt"), "mine\n");
    fs::create_dir_all(d.devs.join("p-rex/.git")).unwrap();
    let r = d.dev(&["p-rex", "--disposable"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "p-rex.disposable is not a file this command wrote");
    assert_eq!(read(d.devs.join("p-rex/mine.txt")), "mine\n");
    assert!(d.devs.join("p-rex.disposable").is_dir());
    assert_eq!(d.containers(), 0);
}

// --- A session that acts as its caller (--login) -----------------------------

/// The curl of the caller cases: what it is given on standard input is
/// recorded, and it answers `GET /user` with `$T/fx/user.answer`.
const CURL_USER: &str = r#"cat >>"$T/calls/curl.stdin"
cat "$T/fx/user.answer""#;

/// How the caller gives a session its first token.
enum Give<'a> {
    /// With `console dev token`, as a caller does.
    Command(&'a str),
    /// Put in the login's directory by a hand, in one rename, as no write
    /// of the command could: a token GitHub no longer takes, say.
    Planted(&'a str),
}

impl Dev {
    /// GitHub answers that a token is `login`'s, or with `status` alone.
    fn user_is(&self, status: u16, login: &str) {
        self.w.stub("curl", CURL_USER);
        let body = format!("{{\"id\":1,\"login\":\"{login}\"}}");
        self.w
            .fx("fx/user.answer", &format!("HTTP/2 {status}\r\n\r\n{body}"));
    }

    /// The caller writes `token` for `login`, as the factory's user, on
    /// standard input.
    fn give(&self, login: &str, token: &str) -> Run {
        let console = self.t().join("tree/libexec/console");
        self.w.sh(&format!(
            "printf '%s\\n' {} | {} dev token {}",
            quote(token),
            console.display(),
            quote(login)
        ))
    }

    /// The token directory of `login`.
    fn logins(&self, login: &str) -> PathBuf {
        self.w.at().login_token_dir(login)
    }

    /// The lock a session that acts as `login` holds.
    fn login_lock(&self, login: &str) -> PathBuf {
        self.w
            .at()
            .token_dir(TokenDir::Logins)
            .join(format!("{login}.lock"))
    }

    /// What a session that acts as `login` has made, held by another
    /// process: its lock and its directory.
    fn open_as(&self, login: &str) -> Holder {
        let held = hold(&self.login_lock(login));
        fs::create_dir_all(self.logins(login)).unwrap();
        fs::set_permissions(self.logins(login), fs::Permissions::from_mode(0o700)).unwrap();
        fs::set_permissions(
            self.logins(login).parent().unwrap(),
            fs::Permissions::from_mode(0o700),
        )
        .unwrap();
        held
    }

    /// tehas dev with these words as a host runs it, and its caller giving
    /// the first token for `login` once the session has made the login's
    /// directory. What the giving printed is `calls/give.out`, its status
    /// `calls/give.rc`.
    fn dev_giving(&self, words: &[&str], login: &str, give: Give) -> Run {
        let dir = quote(&self.logins(login).display().to_string());
        let console = self.t().join("tree/libexec/console");
        let giving = match give {
            Give::Command(token) => format!(
                "printf '%s\\n' {} | '{}' dev token {} >\"$T/calls/give.out\" 2>&1; echo $? >\"$T/calls/give.rc\"",
                quote(token),
                console.display(),
                quote(login)
            ),
            Give::Planted(token) => format!(
                "printf '%s\\n' {} >{dir}/.planted && mv {dir}/.planted {dir}/token",
                quote(token)
            ),
        };
        let words: Vec<String> = words.iter().map(|w| quote(w)).collect();
        let cmd = self.t().join("tree/bin/tehas");
        let r = self.w.sh(&format!(
            "( i=0; while [ ! -d {dir} ] && [ $i -lt 1500 ]; do sleep 0.02; i=$((i+1)); done; \
             [ -d {dir} ] && {{ {giving}; }} ) </dev/null >/dev/null 2>&1 &\n\
             {} dev {}\nrc=$?\nwait\nexit $rc",
            cmd.display(),
            words.join(" "),
        ));
        assert_eq!(read(self.t().join("denied")), "", "{}", r.out);
        r
    }
}

fn mode_of(p: &Path) -> u32 {
    fs::symlink_metadata(p).unwrap().mode() & 0o777
}

#[test]
fn a_callers_token_is_kept_only_while_a_session_of_its_login_runs() {
    let d = Dev::new("caller-keep");
    d.user_is(200, "Alice");
    // No session: nothing asked, nothing made, 3.
    let r = d.give("Alice", "ghu_one");
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "no session acts as alice");
    assert!(!d.logins("alice").exists());
    assert_eq!(d.w.calls("curl"), "");
    // A directory a session killed before its end left, whose lock no one
    // holds: nothing is put in it.
    fs::create_dir_all(d.logins("alice")).unwrap();
    let r = d.give("alice", "ghu_one");
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(names(&d.logins("alice"), |_| true), Vec::<String>::new());
    // While a session of the login runs: kept after one question.
    let held = d.open_as("alice");
    let r = d.give("Alice", "ghu_one");
    assert_eq!(r.rc, 0, "{}", r.out);
    let file = d.logins("alice").join("token");
    assert_eq!(read(&file), "ghu_one\n");
    assert_eq!(mode_of(&file), 0o600);
    assert_eq!(mode_of(&d.logins("alice")), 0o700);
    assert_eq!(mode_of(d.logins("alice").parent().unwrap()), 0o700);
    // One call, and the token only on its standard input.
    assert_eq!(d.w.calls("curl").lines().count(), 1);
    lacks(&d.w.calls("curl"), "ghu_one");
    assert!(d.w.calls("curl").trim_end().ends_with(".com/user"));
    has(
        &d.w.calls("curl.stdin"),
        "header = \"Authorization: Bearer ghu_one\"",
    );
    lacks(&r.out, "ghu_one");
    // The caller writes it again before it expires: it is replaced whole.
    let r = d.give("alice", "ghu_two");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(&file), "ghu_two\n");
    assert_eq!(names(&d.logins("alice"), |_| true), ["token"]);
    held.release();
    let r = d.give("alice", "ghu_three");
    assert_eq!(r.rc, 3, "{}", r.out);
    assert_eq!(read(&file), "ghu_two\n");
}

#[test]
fn a_token_github_does_not_take_as_the_logins_is_not_kept() {
    let d = Dev::new("caller-refused");
    let _held = d.open_as("alice");
    d.user_is(200, "bob");
    let r = d.give("alice", "ghu_bob");
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "the token is bob's, not alice's");
    assert!(!d.logins("alice").join("token").exists());
    d.user_is(401, "");
    let r = d.give("alice", "ghu_old");
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "does not take the token");
    assert!(!d.logins("alice").join("token").exists());
    // Asked nothing: no token, a token of another kind, or not a login.
    d.again();
    d.user_is(200, "alice");
    let r = d.give("alice", "");
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "no token on standard input");
    for other in ["ghp_classic", "gho_oauth", "github_pat_x"] {
        let r = d.give("alice", other);
        assert_eq!(r.rc, 64, "{}", r.out);
        has(&r.out, "not a GitHub App user access token");
        lacks(&r.out, other);
    }
    let r = d.give("../alice", "ghu_x");
    assert_eq!(r.rc, 64, "{}", r.out);
    assert_eq!(d.w.calls("curl"), "");
    assert!(!d.logins("alice").join("token").exists());
}

#[test]
fn a_session_with_a_login_reads_its_callers_token_from_its_directory_alone() {
    let d = Dev::new("caller-session");
    // The mounts of the same session acting as the App.
    let r = d.dev(&["p-alice", "--disposable"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    let session = d.w.at().token_dir(TokenDir::Session);
    let callers = d.logins("alice");
    let want: Vec<String> = d
        .after("-v")
        .into_iter()
        .map(|m| {
            m.replace(
                &session.display().to_string(),
                &callers.display().to_string(),
            )
        })
        .collect();
    d.again();
    d.user_is(200, "alice");
    // The container finds the token there, and the caller rewrites it while
    // the session runs.
    let console = d.t().join("tree/libexec/console");
    d.w.stub(
        DOCKER_BIN,
        &format!(
            "{}\ncat '{dir}/token' >>\"$T/calls/docker.seen\"\n\
             printf 'ghu_two\\n' | '{console}' dev token alice >/dev/null 2>&1\n\
             cat '{dir}/token' >>\"$T/calls/docker.seen\"",
            docker(),
            dir = callers.display(),
            console = console.display(),
        ),
    );
    d.w.clear_calls();
    let r = d.dev_giving(
        &["p-alice", "--disposable", "--login", "Alice"],
        "alice",
        Give::Command("ghu_one"),
    );
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(d.t().join("calls/give.rc")), "0\n");
    has(&r.out, "waiting up to 120 seconds for the token of alice");
    assert_eq!(read(d.t().join("calls/docker.seen")), "ghu_one\nghu_two\n");
    assert_eq!(sorted(d.after("-v")), sorted(want));
    assert_eq!(
        d.exactly(&format!("{}:/run/tehas/github:ro", callers.display())),
        1
    );
    lacks(&d.session_args().join("\n"), "github-session");
    // No GH_TOKEN: not by name to the container, not to the docker client.
    let mut env: Vec<&str> = WANT_ENV.to_vec();
    env.retain(|n| *n != "GH_TOKEN");
    let got: Vec<String> = d
        .after("-e")
        .iter()
        .map(|e| e.split('=').next().unwrap().to_string())
        .collect();
    assert_eq!(
        sorted(got),
        sorted(env.iter().map(|s| s.to_string()).collect())
    );
    assert_eq!(read(d.t().join("calls/docker.token.1")), "\n");
    let args = d.session_args().join("\n");
    lacks(&args, "ghu_");
    lacks(&r.out, "ghu_");
    // One question at the first token, one at the start, one at the rewrite.
    assert_eq!(d.w.calls("curl").lines().count(), 3);
    has(&r.out, "acts on GitHub as alice");
    // Gone with the session, and a write after its end puts nothing back.
    assert!(!callers.exists());
    has(&r.out, "removed the token of alice");
    assert_eq!(d.devs_with("p-alice"), Vec::<String>::new());
    let r = d.give("alice", "ghu_three");
    assert_eq!(r.rc, 3, "{}", r.out);
    assert!(!callers.exists());
}

#[test]
fn a_session_with_a_login_needs_disposable_and_its_callers_token_in_time() {
    let d = Dev::new("caller-refusals");
    d.env(&["TEHAS_DEV_TOKEN_WAIT=1"]);
    d.user_is(200, "alice");
    let r = d.dev(&["p-alice", "--login", "alice"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "--login needs --disposable");
    let r = d.dev(&["p-alice", "--disposable", "--login", "a/b"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    // No token given in time: GitHub is not asked, nothing stays.
    let r = d.dev(&["p-alice", "--disposable", "--login", "alice"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "no token of alice was given within 1 seconds");
    assert_eq!(d.w.calls("curl"), "");
    assert!(!d.logins("alice").exists());
    // A token GitHub says is another's, or does not take: refused, and the
    // token goes with the refusal.
    for (status, login) in [(200, "bob"), (401, "")] {
        d.user_is(status, login);
        let r = d.dev_giving(
            &["p-alice", "--disposable", "--login", "alice"],
            "alice",
            Give::Planted("ghu_one"),
        );
        assert_eq!(r.rc, 64, "{}", r.out);
        has(&r.out, "not starting a session");
        assert!(!d.logins("alice").exists());
    }
    // The lock is free again: a later write is not kept.
    d.user_is(200, "alice");
    assert_eq!(d.give("alice", "ghu_one").rc, 3);
    assert_eq!(d.containers(), 0);
    lacks(&d.w.calls(DOCKER_BIN), "run ");
    assert_eq!(d.devs_with("p-alice"), Vec::<String>::new());
}

#[test]
fn a_second_session_acting_as_a_login_is_refused_while_one_is_open() {
    let d = Dev::new("caller-one");
    d.user_is(200, "alice");
    let held = d.open_as("alice");
    assert_eq!(d.give("alice", "ghu_one").rc, 0);
    let r = d.dev(&["p-alice", "--disposable", "--login", "alice"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "a session that acts as alice is open");
    assert_eq!(d.containers(), 0);
    // The open session's token is its own: the refused one takes nothing.
    assert_eq!(read(d.logins("alice").join("token")), "ghu_one\n");
    held.release();
}

#[test]
fn a_session_with_a_login_first_removes_what_sessions_killed_before_their_end_left() {
    let d = Dev::new("caller-sweep");
    d.user_is(200, "alice");
    // bob's session was killed: its lock is free. carol's is open.
    write(d.logins("bob").join("token"), "ghu_bob\n");
    let carol = d.open_as("carol");
    write(d.logins("carol").join("token"), "ghu_carol\n");
    // A link and a name that is no login are not a session's.
    let elsewhere = d.t().join("elsewhere");
    fs::create_dir_all(&elsewhere).unwrap();
    symlink(&elsewhere, d.logins("dave")).unwrap();
    fs::create_dir_all(d.logins("x").parent().unwrap().join("Not_A_Login")).unwrap();
    let r = d.dev_giving(
        &["p-alice", "--disposable", "--login", "alice"],
        "alice",
        Give::Command("ghu_one"),
    );
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &r.out,
        &format!(
            "removed {}, a caller's token no session holds",
            d.logins("bob").display()
        ),
    );
    assert!(!d.logins("bob").exists());
    assert_eq!(read(d.logins("carol").join("token")), "ghu_carol\n");
    assert!(d.logins("dave").is_symlink());
    assert!(elsewhere.is_dir());
    assert!(d.logins("x").parent().unwrap().join("Not_A_Login").is_dir());
    assert!(!d.logins("alice").exists());
    carol.release();
}

#[test]
fn of_two_writers_neither_takes_the_others_question_for_a_session() {
    let d = Dev::new("caller-two-writers");
    d.user_is(200, "alice");
    // A directory a session killed before its end left, whose lock no one
    // holds.
    fs::create_dir_all(d.logins("alice")).unwrap();
    let logins = d.logins("alice").parent().unwrap().to_path_buf();
    // The first writer is asking whether a session of alice runs: it holds
    // the lock of the login's writes and, for the moment of its question,
    // the session's lock. The second writer starts then, and must wait for
    // the writes' lock before it asks, so it never takes the first one's
    // question for a session: it asks GitHub nothing and keeps nothing.
    let console = console_of(&d);
    let r = d.w.sh(&format!(
        "exec 8>>{writes} && flock 8 && exec 9>>{session} && flock 9 || exit 70\n\
         ( exec 8>&- 9>&-; printf 'ghu_two\\n' | '{console}' dev token alice >\"$T/calls/second.out\" 2>&1; \
           echo $? >\"$T/calls/second.rc\" ) &\n\
         second=$!\n\
         sleep 1\n\
         kill -0 $second 2>/dev/null && echo second-waits\n\
         flock -u 9 && exec 9>&-\n\
         flock -u 8 && exec 8>&-\n\
         wait $second",
        writes = quote(&logins.join("alice.write.lock").display().to_string()),
        session = quote(&logins.join("alice.lock").display().to_string()),
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "second-waits");
    let out = read(d.t().join("calls/second.out"));
    assert_eq!(read(d.t().join("calls/second.rc")).trim(), "3", "{out}");
    has(&out, "no session acts as alice");
    assert_eq!(d.w.calls("curl"), "");
    assert_eq!(names(&d.logins("alice"), |_| true), Vec::<String>::new());
}

/// The console program a caller runs.
fn console_of(d: &Dev) -> String {
    d.t().join("tree/libexec/console").display().to_string()
}
