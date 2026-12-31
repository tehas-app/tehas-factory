//! `tehas dev`: the clone a manual session works in, whose name its commits
//! carry, what its container is given, the slice it is started in, the
//! issue's images it is given with `--issue`, and the lock of the session.
//! A stub docker records its arguments, one per line, and exits at once, so
//! no session runs. Where a case reaches no GitHub, the denied recorder of
//! the PATH names a run of gh and fails it; the cases of the issue's images
//! read the issue and its label events through the ports' fake, fetch images
//! over the adapter host's socket, and run the real attachment checker of
//! console/attach. What the container is given is pinned here as strictly as
//! the shell pinned it (AGENTS.md rule 4): every mount, every variable and
//! every option, against the literal of console/cycle/tests/docker_args/.
//! Moved from test/dev_test.sh, which is gone with this port.

mod common;
#[path = "../cycle/tests/docker_args/mod.rs"]
mod docker_args;
mod forge;

use common::*;
use docker_args::*;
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
printf '%s\n' "GH_TOKEN=${GH_TOKEN:-none}" >>"$T/calls/docker.env"
case " $* " in
  *"-x /usr/local/bin/tehas-git-credential "*)
    [ ! -e "$T/fx/helper.absent" ] || exit 1
    exit 0 ;;
esac"#;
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
printf "%s\n" "$@" >"$T/calls/docker.args.$n"
printf '%s\n' "GH_TOKEN=${GH_TOKEN:-none}" >>"$T/calls/docker.env"
case " $* " in
  *"-x /usr/local/bin/tehas-git-credential "*)
    [ ! -e "$T/fx/helper.absent" ] || exit 1
    exit 0 ;;
esac"#;
    format!("{DOCKER_HEAD}{body}")
}

/// The session's variables, by name: exactly a cycle's, plus the terminal's
/// two.
const WANT_ENV: &[&str] = &[
    "CARGO_TARGET_DIR",
    "COLORTERM",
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
        Dev::on(World::new(&format!("dev-{name}")))
    }

    /// As `new`, the host in a short folder: forge.sock in the session's
    /// state fits the bound a socket binds at.
    fn short() -> Dev {
        Dev::on(World::short())
    }

    fn on(w: World) -> Dev {
        static CYCLE: Once = Once::new();
        // The denied recorder of the PATH stands for gh: it records a run of
        // the command and fails it, so a case that reaches it fails by name.
        w.stub("nproc", "echo 16");
        w.env("TEHAS_SLICE_WAIT", "120");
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
    /// The start's question to the image about its credential helper is no
    /// session and is left out (tehas-app/tehas-factory#5087).
    fn session_args(&self) -> Vec<String> {
        (1..)
            .map(|n| self.t().join(format!("calls/docker.args.{n}")))
            .take_while(|p| p.exists())
            .filter(|p| !self.is_helper_ask(p))
            .flat_map(|p| read(p).lines().map(String::from).collect::<Vec<_>>())
            .collect()
    }

    /// Whether this recorded docker call is the start's `test -x` question
    /// to the image about its credential helper: no mounts, no variables,
    /// the helper path asked as one word (tehas-app/tehas-factory#5087).
    fn is_helper_ask(&self, path: &std::path::Path) -> bool {
        let text = read(path);
        let lines: Vec<&str> = text.lines().collect();
        lines.contains(&"-x") && lines.contains(&tehas_core::sandbox::CREDENTIAL_HELPER)
    }

    /// The words of the docker calls that asked the image about its
    /// credential helper, in order: normally one, empty when the start
    /// never reached the question.
    fn helper_ask_words(&self) -> Vec<Vec<String>> {
        (1..)
            .map(|n| self.t().join(format!("calls/docker.args.{n}")))
            .take_while(|p| p.exists())
            .filter(|p| self.is_helper_ask(p))
            .map(|p| read(p).lines().map(String::from).collect::<Vec<_>>())
            .collect()
    }

    /// How many containers were started: the session's own runs, the image
    /// question of the start not among them.
    fn containers(&self) -> usize {
        (1..)
            .map(|n| self.t().join(format!("calls/docker.args.{n}")))
            .take_while(|p| p.exists())
            .filter(|p| !self.is_helper_ask(p))
            .count()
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
            format!("{}:/run/tehas/adapter:ro", session.display()),
            format!("{state}/forge:/run/tehas/forge:ro"),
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
    /// names one of its own, the ports' fake answers the reads of issue 7
    /// (the case seeds it with `issue_is` and `labelled_by`), and the
    /// attachment checker is installed. No gh stands: the denied recorder of
    /// the PATH records any run of it.
    fn attach_on(&self) {
        self.again();
        self.slice_good();
        let _ = fs::remove_dir_all(self.t().join("fx"));
        fs::create_dir_all(self.t().join("fx")).unwrap();
        // The pins pin the ready label; the history and the marks the
        // judged vouch reads are seeded on the fake world by the case.
        write(
            self.w.at().state(State::LabelPins),
            &format!("{}\tLA_act:approve\n", label_of("Act::Approve")),
        );
        let _ = fs::remove_file(self.t().join("image.label"));
        let _ = fs::remove_dir_all(self.devs.join("main.images"));
        let _ = fs::remove_file(self.devs.join("main.author"));
        self.w.stub(DOCKER_BIN, &docker());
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

    /// The image at `link`: the site's store is taught to hold it under the
    /// link for the served fetch that crosses the sockets.
    fn net(&self, link: &str, bytes: &[u8]) {
        self.w.site_net(link, bytes);
    }

    /// The fetch of `link` ends with the host's word: the store cannot
    /// hand that file out, and the start that asked for it is held.
    fn net_gone(&self, link: &str) {
        self.w.site_net_gone(link);
    }

    /// Issue 7's text, and who wrote it: as the site holds it, the read
    /// the checker and the judged vouch make of it.
    fn issue_is(&self, body: &str, who: &str) {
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
    /// id-matched path of the vouch.
    fn labelled_by(&self, who: &str) {
        self.labelled_by_id(who, uid(who));
    }

    /// As `labelled_by`, and the actor carries `id`: `uid(who)` is
    /// the one the vouch counts, any other it doubts. The judged read asks
    /// the site's history: the application is seeded there, the event
    /// and the label named by the site's own ids.
    fn labelled_by_id(&self, who: &str, id: u64) {
        let ready = tehas_ports::Mark::Act(tehas_ports::Act::Approve);
        let mut by = tehas_ports::Account::new(
            tehas_ports::Realm::CodeHost,
            tehas_ports::Login::new(who),
            tehas_ports::AccountKind::Person,
        );
        by.id = Some(tehas_ports::AccountId::new(id.to_string()));
        let mut e = tehas_ports::TicketEvent::new(tehas_ports::Happened::Marked(ready.clone()));
        e.by = Some(by);
        e.at = Some(tehas_ports::At::new(1_791_676_800)); // 2026-10-11T00:00:00Z
        e.mark_id = Some(tehas_ports::MarkId::new("LA_act:approve"));
        e.event_id = Some(tehas_ports::EventId::new(format!("LE_{who}")));
        self.w.site_world().ticket(7, |t| t.mark(ready).seeded(e));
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
    d.env(&[&format!("TEHAS_ADAPTER_APP_KEY={}", key.display())]);
    let r = d.dev(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    // The token command says its own refusal, and dev says its own in
    // its own words: nothing is left without a line.
    has(&r.out, "the key of the adapter's app is not readable");
    has(
        &r.out,
        "tehas dev: no session token from the app, not starting",
    );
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

/// No session is given a token by name: the variable that once carried one
/// stands in no `-e` option, no token value of the host is in the arguments,
/// and the container's git signs from the session's own credential folder,
/// mounted read-only at the adapter place.
#[test]
fn the_sessions_container_signs_from_its_own_credential_folder_and_no_token_name() {
    let (d, _) = Dev::first("narrowed");
    assert_eq!(d.passed_count("GH_TOKEN"), 0);
    let args = d.session_args().join("\n");
    lacks(&args, "test-token");
    lacks(&args, "ghs_app");
    let session = d.w.at().token_dir(TokenDir::Session);
    assert_eq!(
        d.exactly(&format!("{}:/run/tehas/adapter:ro", session.display())),
        1
    );
}

impl Dev {
    /// Name an upstream in the instance, with the pins, the client
    /// certificate and its key the settings demand beside it. The kept
    /// session's mint answers, so the upstream is never asked and none
    /// of these files is read.
    fn upstream_named(&self) {
        self.upstream_at("https://adapter.example.org");
    }

    /// As [`Dev::upstream_named`], the upstream at `url`.
    fn upstream_at(&self, url: &str) {
        self.w.minimal(&[
            ALIAS,
            &format!("TEHAS_ADAPTER_UPSTREAM={url}"),
            &format!("TEHAS_ADAPTER_UPSTREAM_SPKI={SPKI}"),
            "TEHAS_ADAPTER_UPSTREAM_CERT=/home/u/tehas/adapter.crt",
            "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/home/u/tehas/adapter.key",
        ]);
        let dir = self.w.at().token_dir(TokenDir::Session);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("user"), "tehas-bot[bot]\n").unwrap();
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
    // No adapter host answers here, and that is all: an upstream named is
    // no reason to run without forge.sock.
    lacks(&r.out, "forge.sock");
    assert_eq!(d.containers(), 1);
    // The session's own kept directory is the mount: the path comes from
    // `Home::token_dir` alone, never a name the law repeats.
    let session = d.w.at().token_dir(TokenDir::Session);
    assert_eq!(
        d.exactly(&format!("{}:/run/tehas/adapter:ro", session.display())),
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
    assert_eq!(
        dirs,
        ["cache", "forge", "memory", "runs", "sessions", "target"]
    );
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

/// Who stops the command while it fetches the issue's files stops the checker with
/// it: the next command would meet it in the same folder.
#[test]
fn a_ctrl_c_during_the_fetch_ends_the_checker_too() {
    let d = Dev::new("fetch-stopped");
    d.attach_on();
    d.net(&format!("{ASSETS}/1111"), PNG);
    d.issue_is(&format!("Look ![shot]({ASSETS}/1111)"), "OWNER");
    let pid = d.t().join("checker.pid");
    let bin = d.w.home.join("libexec/attach");
    fs::remove_file(&bin).unwrap();
    let checker = format!("#!/bin/bash\necho $$ >'{}'\nexec sleep 60\n", pid.display());
    tehas_core::testing::write_exe(&bin, checker).unwrap();
    let r = d.w.sh(&format!(
        "set -m; '{tehas}' dev --issue 7 >/dev/null 2>&1 & p=$!
         for i in $(seq 300); do [ -s '{pid}' ] && break; sleep 0.1; done
         c=$(cat '{pid}'); kill -INT -- \"-$p\"; wait \"$p\"
         for i in $(seq 50); do kill -0 \"$c\" 2>/dev/null || break; sleep 0.1; done
         if kill -0 \"$c\" 2>/dev/null; then echo alive; kill \"$c\"; else echo gone; fi",
        tehas = d.t().join("tree/bin/tehas").display(),
        pid = pid.display()
    ));
    // The last line: a bash of 5.2 says first that its job was interrupted.
    assert_eq!(r.out.lines().last(), Some("gone"), "{}", r.out);
    assert_eq!(d.containers(), 0);
}

/// A time that is none is told by its own name, and nothing is asked.
#[test]
fn a_wrong_time_of_the_slice_check_names_itself() {
    let d = Dev::new("wait");
    for wrong in ["10s", "0", "1.5", "-1"] {
        d.w.env("TEHAS_SLICE_WAIT", wrong);
        let r = d.dev(&[]);
        assert_eq!(r.rc, 78, "{}", r.out);
        let why = format!("TEHAS_SLICE_WAIT must be whole seconds, at least 1, not {wrong:?}");
        has(&r.out, &why);
    }
    assert_eq!(d.w.calls(SYSTEMCTL_BIN), "");
    assert_eq!(d.containers(), 0);
}

/// The slice check waits for its host calls as long as TEHAS_SLICE_WAIT says
/// (console/core/src/slice.rs), on the real clock. A silent one refuses the session,
/// and a slow one within its time is the answer. The time of every other case is long,
/// for a starved runner once lost an answer past the 10 s of the default (#3399).
#[test]
fn a_silent_slice_starts_no_session_and_a_slow_answer_is_the_answer() {
    let d = Dev::new("silent");
    d.w.env("TEHAS_SLICE_WAIT", "1");
    d.w.stub(SYSTEMCTL_BIN, "exec sleep 60");
    let r = d.dev(&[]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "systemctl gave no answer");
    assert_eq!(d.containers(), 0);

    let d = Dev::new("late");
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
    d.net_gone(&format!("{ASSETS}/9999"));
    let r = d.dev(&["--issue", "7"]);
    assert_eq!(r.rc, 4, "{}", r.out);
    assert_eq!(d.containers(), 0);
    has(
        &r.out,
        &format!(
            "tehas dev: {ASSETS}/9999 could not be fetched: the site could not be reached, \
             not starting a session"
        ),
    );
    assert!(!d.images_dir().exists());
}

#[test]
fn an_issue_on_an_instance_that_gives_no_images_starts_nothing() {
    let d = Dev::new("no-images-instance");
    d.attach_on();
    d.w.minimal(&[]);
    d.w.site_beside_gh();
    let r = d.dev(&["--issue", "7"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(d.containers(), 0);
    assert_eq!(
        d.w.site_calls(tehas_ports::fake::Op::Blueprints(
            tehas_ports::fake::BlueprintsOp::Fetch
        )),
        0,
        "the instance that gives no images asks the site for no file"
    );
}

#[test]
fn a_fault_stops_before_github_is_called_and_before_anything_is_written() {
    // A fault that is told before GitHub is asked: nothing is fetched, no
    // container starts, and no images directory is left.
    #[track_caller]
    fn nothing_fetched(d: &Dev, r: &Run, rc: i32) {
        assert_eq!(r.rc, rc, "{}", r.out);
        assert_eq!(d.containers(), 0);
        assert_eq!(
            d.w.site_calls(tehas_ports::fake::Op::Blueprints(
                tehas_ports::fake::BlueprintsOp::Fetch
            )),
            0,
            "the fault that speaks before GitHub asks the site for nothing"
        );
        assert_eq!(d.devs_with(".images"), Vec::<String>::new());
    }
    let d = Dev::new("fault-before-github");
    d.attach_on();
    d.w.site_beside_gh();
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
        // The holder and not this program. The lock's path is no part of that: the
        // folder of the tests may lie in one of that name.
        lacks(&r.out.replace(&lock.display().to_string(), ""), "console");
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

/// An image of an older release carries no credential helper: the session
/// is refused before the agent begins, the line names the command that
/// builds the image, no container starts, and a disposable session takes
/// back its clone, its state and its marker (tehas-app/tehas-factory#5087).
#[test]
fn a_session_is_refused_when_the_image_lacks_the_helper_and_its_disposable_clone_leaves() {
    let d = Dev::new("old-image");
    d.w.fx("fx/helper.absent", "");
    let r = d.dev(&["p-old", "--disposable"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "is older than this host");
    has(&r.out, "/usr/local/bin/tehas-git-credential");
    has(&r.out, "sandbox/build.sh");
    assert_eq!(d.containers(), 0, "no session container starts");
    assert_eq!(d.helper_ask_words().len(), 1, "the start asked the image");
    assert_eq!(d.devs_with("p-old"), Vec::<String>::new());
}

/// The host's own token stands in no docker client the session starts:
/// neither the image's helper question nor the session's container is
/// given a GH_TOKEN (tehas-app/tehas-factory#5087).
#[test]
fn no_docker_client_of_the_session_is_given_the_hosts_token() {
    let d = Dev::new("no-host-token");
    d.w.env("GH_TOKEN", "host-secret");
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.containers(), 1);
    let env = read(d.t().join("calls/docker.env"));
    assert!(!env.is_empty(), "the clients recorded their environment");
    for line in env.lines() {
        assert_eq!(line, "GH_TOKEN=none", "a client was given the host token");
    }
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
        &format!(
            r#"case " $* " in *'.p-fay.making '*' fetch '*) exit 1 ;; esac; exec {real} "$@""#
        ),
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
    has(&read(d.t().join("calls/timeout")), " fetch ");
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
        // The run, and the stop of the container named for it. The question
        // to the image came before both and is the first call.
        assert_eq!(d.containers(), 2, "{sig}");
        assert_eq!(
            read(d.t().join("calls/docker.args.3")).trim(),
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
            r#"case " $* " in *" -C {c} "*" fetch -q --no-tags origin "*) chmod 555 '{devs}' ;; esac; exec {real} "$@""#,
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

/// The premise of the person's credential, proven over the shipped files
/// alone before any of this head's code: `api/plugins-default` holds two
/// rows for `GET /user`, the one that carries the credential taken under
/// the credential port's own method and the person's own under
/// `identity.me`, and its entry speaks its provider's name by its own
/// label. A brought token is asked about with `identity.me` on
/// a handle opened as the person, so the question crosses the served
/// socket's table, the entry of the opened person and the person's law to
/// the site's wire, and the token's bytes reach no line a person reads.
/// Red while the verb stands down.
#[test]
fn a_lent_person_token_reaches_the_wire_through_the_shipped_files() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../api/plugins-default");
    let bytes = fs::read(&path).expect("the release ships its default entries");
    let defaults = tehas_core::plugin::vetted::parse_defaults(&bytes)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let github = defaults
        .entries
        .iter()
        .find(|d| d.plugin == "github")
        .expect("the defaults hold the github entry");
    assert_eq!(
        github.entry.label.as_deref(),
        Some("GitHub"),
        "the entry names its provider by its own label"
    );
    let reach = github
        .entry
        .reach
        .as_ref()
        .expect("the entry carries its reach");
    let user: Vec<_> = reach
        .exact
        .iter()
        .filter(|r| r.method == "GET" && r.path == "/user")
        .collect();
    assert_eq!(user.len(), 2, "the two rows for GET /user");
    let of = |class| {
        user.iter()
            .find(|r| r.credential == class)
            .unwrap_or_else(|| panic!("no row for GET /user under {class:?}"))
    };
    assert_eq!(
        of(tehas_ports::reach::Class::Taken).methods,
        ["credentials.signed_in"],
        "the one taken from the answer stands under the credential port alone"
    );
    assert_eq!(
        of(tehas_ports::reach::Class::Person).methods,
        ["identity.me"],
        "the person's own stands under the question of who they are alone"
    );

    const TOKEN: &str = "ghu_proof0000000000000";
    let d = Dev::new("token-proof");
    let world = tehas_ports::fake::World::same_item().person("alice", "alice");
    d.w.serve(world.clone());
    // A token is kept only while a session of its login runs: one stands,
    // its lock held by another process.
    let _held = d.open_as("alice");
    let cmd = d.t().join("tree/bin/tehas");
    let r = d.w.sh(&format!(
        "printf '%s\\n' {} | {} dev token alice",
        quote(TOKEN),
        cmd.display()
    ));
    assert_eq!(read(d.t().join("denied")), "", "{}", r.out);
    assert_eq!(r.rc, 0, "the kept token answers the law: {}", r.out);
    lacks(&r.out, TOKEN);
    assert!(
        world.sent_by(&tehas_ports::Actor::Person(tehas_ports::PersonKey::new(
            "alice"
        ))) >= 1,
        "the question of whose the token is went over the wire as the person"
    );
    let kept = d.handed("alice").join("token");
    assert_eq!(
        read(&kept),
        format!("{TOKEN}\n"),
        "kept in the one place, the folder the container has mounted"
    );
}

/// The part of the proof that must not wait for the verb: the crossing of
/// a brought token over the served fake world, with no command of the
/// console in the way. A handle is opened as the person on the served
/// console socket the way the landed credential work opens one, `me` of
/// the identity port is asked with the brought token, and the answer says
/// whose it is. The caller lends no factory token, the request reaches
/// the world as the person's and nothing else's, and the token's bytes
/// stand in no line. Red while the table, the entry or the gate refuses
/// the crossing.
#[test]
fn the_brought_token_crosses_the_served_socket_as_the_person() {
    use tehas_adapter_api::serve::Served;
    use tehas_adapter_api::site::{AdapterSite, Lender};
    use tehas_ports::{AccountId, Actor, At, Caller, PersonKey, PersonToken, Secret, Site, Token};

    const TOKEN: &str = "ghu_brought00000000000";

    /// The caller's desk of the law: it lends no factory token, and the
    /// brought one for alice alone, which is what a handle opened as that
    /// person asks with.
    struct Brought {
        token: Token,
    }

    impl Lender for Brought {
        fn lend(&self) -> Option<Token> {
            None
        }

        fn person(&self, key: &PersonKey) -> Option<PersonToken> {
            (key.as_str() == "alice")
                .then(|| PersonToken::new(self.token.clone(), AccountId::new("77")))
        }
    }

    let world = tehas_ports::fake::World::same_item().person("alice", "alice");
    let served = Served::temp(std::sync::Arc::new(tehas_ports::fake::FakeSite::new(
        &world,
    )))
    .expect("the sockets bind");
    let site = AdapterSite::connect_lending(
        served.dir(),
        tehas_adapter_api::sockets::Socket::Console,
        Ok(None),
        std::sync::Arc::new(Brought {
            token: Token::new(Secret::new(TOKEN), At::new(tehas_core::time::now() + 3600)),
        }),
    )
    .expect("the served host answers its socket");
    let mut identity = site
        .identity(
            &Actor::Person(PersonKey::new("alice")),
            Caller::new("dev.token"),
        )
        .expect("a person's handle opens on the identity port");
    let account = identity.me().expect("the answer says whose the token is");
    assert_eq!(
        account.login.as_str(),
        "alice",
        "the answer names the person the token was brought for"
    );
    let by = Actor::Person(PersonKey::new("alice"));
    assert!(
        world.sent_by(&by) >= 1,
        "the question of whose the token is went over the wire as the person"
    );
    assert_eq!(
        world.sent(),
        world.sent_by(&by),
        "no request of the factory's own went with it"
    );
    lacks(&format!("{account:?}"), TOKEN);
    lacks(&world.held(), TOKEN);
}

// --- A session that acts as its caller (--login) -----------------------------

fn mode_of(p: &Path) -> u32 {
    fs::symlink_metadata(p).unwrap().mode() & 0o777
}

impl Dev {
    /// The one place of `login`'s token: the folder the session's container
    /// has mounted and the record of its caller's token.
    fn handed(&self, login: &str) -> PathBuf {
        self.w.at().login_token_dir(login)
    }

    /// The lock a session that acts as `login` holds.
    fn login_lock(&self, login: &str) -> PathBuf {
        self.w
            .at()
            .token_dir(TokenDir::Logins)
            .join(format!("{login}.lock"))
    }

    /// The lock of the login's writes, which every hand takes.
    fn write_lock(&self, login: &str) -> PathBuf {
        self.w
            .at()
            .token_dir(TokenDir::Logins)
            .join(format!("{login}.write.lock"))
    }

    /// The caller writes `token` for `login`, as the factory's user, on
    /// standard input: the console's own verb, as the caller types it.
    fn give(&self, login: &str, token: &str) -> Run {
        let console = self.t().join("tree/libexec/console");
        self.w.sh(&format!(
            "printf '%s\\n' {} | {} dev token {}",
            quote(token),
            console.display(),
            quote(login)
        ))
    }

    /// A session that acts as `login` stands: its session lock is held by
    /// another process, which is all that says a session of the login runs.
    fn open_as(&self, login: &str) -> Holder {
        hold(&self.login_lock(login))
    }

    /// The words of a shell that give `token` for `login` behind it, once
    /// the session of the login waits on one, as [`Dev::dev_giving`] says.
    fn giving(&self, login: &str, token: &str) -> String {
        let dir = quote(&self.handed(login).display().to_string());
        let console = self.t().join("tree/libexec/console");
        let give = format!(
            "printf '%s\\n' {} | '{}' dev token {} >\"$T/calls/give.out\" 2>&1; echo $? >\"$T/calls/give.rc\"",
            quote(token),
            console.display(),
            quote(login)
        );
        format!(
            "rm -f \"$T/calls/give.rc\" \"$T/calls/dev.rc\"\n\
             ( i=0; while [ $i -lt 7500 ]; do \
               if [ -d {dir} ] && [ ! -e {dir}/token ]; then \
                 k=0; while [ $k -lt 200 ]; do {give}; \
                   [ \"$(cat \"$T/calls/give.rc\")\" = 0 ] && break; \
                   [ -e \"$T/calls/dev.rc\" ] && break; sleep 0.05; k=$((k+1)); done; \
                 break; \
               fi; sleep 0.02; i=$((i+1)); \
             done ) </dev/null >/dev/null 2>&1 &\n"
        )
    }

    /// tehas dev of the session `name` with these words as a host runs it,
    /// and its caller giving the first token for `login` once the session
    /// of the login waits on one: the sign is the one place standing empty,
    /// which the start makes under the lock of the writes just before it
    /// waits. The watcher never flocks the login's lock to look: a
    /// momentary hold of its own, or the start's sweep holding it, would
    /// answer for a session that does not wait. The giving asks again until
    /// one is kept or the command has ended. What the giving printed is
    /// `calls/give.out`, its status `calls/give.rc`; the command's own
    /// status is `calls/dev.rc`.
    fn dev_giving(&self, words: &[&str], login: &str, token: &str) -> Run {
        let giving = self.giving(login, token);
        let words: Vec<String> = words.iter().map(|w| quote(w)).collect();
        let cmd = self.t().join("tree/bin/tehas");
        let r = self.w.sh(&format!(
            "{giving}\
             {{ {} dev {}; echo $? >\"$T/calls/dev.rc\"; }}\n\
             rc=$(cat \"$T/calls/dev.rc\")\nwait\nexit $rc",
            cmd.display(),
            words.join(" ")
        ));
        assert_eq!(read(self.t().join("denied")), "", "{}", r.out);
        r
    }
}

fn person(login: &str) -> tehas_ports::Actor {
    tehas_ports::Actor::Person(tehas_ports::PersonKey::new(login))
}

/// A token of the shapes the shipped entry names: ghu_ and word after it.
const T_KEEP: &str = "ghu_while000000000000";
const T_KEEP2: &str = "ghu_whilst00000000000";
const T_TAKEN: &str = "ghu_notake00000000000";
const T_ALONE: &str = "ghu_planted0000000000";
const T_STALE: &str = "ghu_staleleft00000000";
const T_FRESH: &str = "ghu_freshgive00000000";
const T_FIRST: &str = "ghu_firstwrite0000000";
const T_SECOND: &str = "ghu_secondwrit000000";
const T_LATER: &str = "ghu_latergive0000000";

#[test]
fn a_callers_token_is_kept_only_while_a_session_of_its_login_runs() {
    let d = Dev::new("caller-keep");
    let world = tehas_ports::fake::World::same_item().person("alice", "alice");
    let _s = d.w.serve(world.clone());
    // The law is not about the wait: it is long, so that a slow host keeps it.
    d.w.env("TEHAS_DEV_TOKEN_WAIT", "120");
    // No session of the login runs: the token has nowhere to be kept. The
    // person reads that none runs, the exit is 3, and no file stands
    // anywhere under dev/ or in the login's folder.
    let r = d.give("alice", T_KEEP);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "no session of alice runs");
    lacks(&r.out, T_KEEP);
    assert!(
        !d.devs.exists() || under(&d.devs) == 0,
        "nothing under dev/"
    );
    assert!(!d.handed("alice").exists());
    assert_eq!(
        world.sent_by(&person("alice")),
        0,
        "no question is asked for a token nowhere to be kept"
    );
    // A session of the login runs: the same files stand in the one
    // place, the directory the container reads, with the modes the mount
    // needs.
    let held = d.open_as("alice");
    let r = d.give("alice", T_KEEP);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, T_KEEP);
    assert_eq!(read(d.handed("alice").join("token")), format!("{T_KEEP}\n"));
    assert!(d.handed("alice").join("token.expires").is_file());
    assert_eq!(mode_of(&d.handed("alice").join("token")), 0o600);
    assert_eq!(mode_of(&d.handed("alice")), 0o700);
    drop(held);
    // A whole session of the login, started by the command itself and
    // ended: its end takes the token with it, the one place gone.
    let r = d.dev_giving(&["--disposable", "--login", "alice"], "alice", T_KEEP2);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, T_KEEP2);
    lacks(&read(d.t().join("calls/give.out")), T_KEEP2);
    has(
        &r.out,
        "acts as alice, with the token its caller keeps fresh",
    );
    has(&r.out, "removed the token of alice");
    assert_eq!(d.containers(), 1);
    assert_eq!(
        d.exactly(&format!(
            "{}:/run/tehas/adapter:ro",
            d.handed("alice").display()
        )),
        1
    );
    assert!(!d.handed("alice").exists());
    assert!(
        world.sent_by(&person("alice")) >= 1,
        "whose the token is went over the wire as the person"
    );
}

#[test]
fn a_token_the_provider_does_not_take_as_the_logins_is_not_kept() {
    // The world answers nothing to the person's handle: no token kept.
    // A session of the login runs in every case, so the refusal is the
    // provider's, not the absence of a session to keep it for.
    let d = Dev::new("not-taken");
    let _s = d.w.serve(tehas_ports::fake::World::same_item());
    let _held = d.open_as("alice");
    let r = d.give("alice", T_TAKEN);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "does not take the token given for alice");
    lacks(&r.out, T_TAKEN);
    assert!(!d.handed("alice").exists());
    // The answer says the token is another's.
    let d = Dev::new("other-owner");
    let _s =
        d.w.serve(tehas_ports::fake::World::same_item().person("alice", "bob"));
    let _held = d.open_as("alice");
    let r = d.give("alice", T_TAKEN);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "the token is bob's, not alice's");
    lacks(&r.out, T_TAKEN);
    assert!(!d.handed("alice").exists());
    // A world that cannot be reached is no refusal of the token: 1, and
    // nothing is read from it. No served socket stands where the table
    // says one, so the question itself cannot go.
    let d = Dev::new("unaskable");
    let _held = d.open_as("alice");
    let r = d.give("alice", T_TAKEN);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "could not be asked whose the token is");
    lacks(&r.out, T_TAKEN);
    assert!(!d.handed("alice").exists());
}

#[test]
fn a_session_with_a_login_reads_its_callers_token_from_its_directory_alone() {
    let d = Dev::new("reads-alone");
    let _s =
        d.w.serve(tehas_ports::fake::World::same_item().person("alice", "alice"));
    d.w.env("TEHAS_DEV_TOKEN_WAIT", "0");
    // A token stands in the login's folder before the session is made:
    // the session starts its one place empty, reads nothing there, and
    // ends with nothing. The planted bytes reach no line and stay nowhere.
    fs::create_dir_all(d.handed("alice")).unwrap();
    write(d.handed("alice").join("token"), &format!("{T_ALONE}\n"));
    write(d.handed("alice").join("token.expires"), "4102444800\n");
    let r = d.dev(&["--disposable", "--login", "alice"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "no token of alice was given within 0 seconds");
    lacks(&r.out, T_ALONE);
    assert_eq!(d.containers(), 0);
    assert!(!d.handed("alice").join("token").exists());
}

#[test]
fn a_session_with_a_login_needs_disposable_and_its_callers_token_in_time() {
    let d = Dev::new("login-check");
    let _s =
        d.w.serve(tehas_ports::fake::World::same_item().person("alice", "alice"));
    // --login without --disposable: refused, nothing made.
    let r = d.dev(&["--login", "alice"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "--login needs --disposable");
    assert_eq!(d.containers(), 0);
    assert!(!d.devs.exists());
    // And no token within the wait: no container, the wait said first.
    d.w.env("TEHAS_DEV_TOKEN_WAIT", "0");
    let r = d.dev(&["--disposable", "--login", "alice"]);
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "waiting up to 0 seconds for the token of alice");
    has(&r.out, "no token of alice was given within 0 seconds");
    assert_eq!(d.containers(), 0);
}

#[test]
fn a_second_session_acting_as_a_login_is_refused_while_one_is_open() {
    let d = Dev::new("second-session");
    let _s =
        d.w.serve(tehas_ports::fake::World::same_item().person("alice", "alice"));
    // The law is not about the wait: it is long, so that a slow host keeps it.
    d.w.env("TEHAS_DEV_TOKEN_WAIT", "120");
    let held = d.open_as("alice");
    let r = d.dev(&["--disposable", "--login", "alice"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "a session that acts as alice is open, not starting another",
    );
    assert_eq!(d.containers(), 0);
    assert!(!d.handed("alice").exists());
    drop(held);
    // The login's lock given back, the session opens.
    let r = d.dev_giving(&["--disposable", "--login", "alice"], "alice", T_KEEP);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.containers(), 1);
}

#[test]
fn a_session_with_a_login_first_removes_what_sessions_killed_before_their_end_left() {
    let d = Dev::new("killed-left");
    let _s =
        d.w.serve(tehas_ports::fake::World::same_item().person("alice", "alice"));
    // The law is not about the wait: it is long, so that a slow host keeps it.
    d.w.env("TEHAS_DEV_TOKEN_WAIT", "120");
    // What a session killed before its end left in the one place: the
    // login's folder with its token, no one holding the login's lock.
    fs::create_dir_all(d.handed("alice")).unwrap();
    write(d.handed("alice").join("token"), &format!("{T_STALE}\n"));
    let r = d.dev_giving(&["--disposable", "--login", "alice"], "alice", T_FRESH);
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "a caller's token no session holds");
    has(&r.out, &d.handed("alice").display().to_string());
    lacks(&r.out, T_STALE);
    // The given token stands while the session runs, and none of the
    // stale bytes stayed anywhere.
    assert_eq!(read(d.t().join("calls/give.rc")).trim(), "0");
    assert_eq!(d.containers(), 1);
    assert!(!d.handed("alice").exists());
}

#[test]
fn of_two_writers_neither_takes_the_others_question_for_a_session() {
    let d = Dev::new("two-writers");
    let world = tehas_ports::fake::World::same_item()
        .person("alice", "alice")
        .person("bob", "bob");
    let _s = d.w.serve(world.clone());
    // Only alice has a session open. Both writers write at once, each
    // asking its own question under the lock of its own login's writes.
    let held = d.open_as("alice");
    let console = d.t().join("tree/libexec/console");
    let one = format!(
        "( printf '%s\\n' {} | '{}' dev token alice >\"$T/calls/a.out\" 2>&1; echo $? >\"$T/calls/a.rc\" ) &",
        quote(T_FIRST),
        console.display()
    );
    let two = format!(
        "( printf '%s\\n' {} | '{}' dev token bob >\"$T/calls/b.out\" 2>&1; echo $? >\"$T/calls/b.rc\" ) &",
        quote(T_SECOND),
        console.display()
    );
    let r = d.w.sh(&format!("{one} {two} wait\ntrue"));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(d.t().join("calls/a.rc")).trim(), "0");
    assert_eq!(read(d.t().join("calls/b.rc")).trim(), "3");
    lacks(&read(d.t().join("calls/a.out")), T_FIRST);
    lacks(&read(d.t().join("calls/b.out")), T_SECOND);
    has(&read(d.t().join("calls/b.out")), "no session of bob runs");
    // Alice's writer asked about its token, as its own person; bob's ends
    // before any question, his having no session to keep it for.
    assert_eq!(world.sent_by(&person("alice")), 1);
    assert_eq!(world.sent_by(&person("bob")), 0);
    // Alice's stands in the one place, where its session and its
    // container read the same files; bob's is kept nowhere: no writer
    // took the other's question for a session, and none kept for a
    // session that does not run.
    assert_eq!(
        read(d.handed("alice").join("token")),
        format!("{T_FIRST}\n")
    );
    assert!(!d.handed("bob").exists());
    drop(held);
}

/// A line shorter than a token shape must be refused as no token, never
/// crash the console: the rest of a line is taken only where the prefix
/// matches. Across the shapes the release ships, the first characters of
/// each prefix and the empty line all answer 64 with the provider's words,
/// and no line says `panicked`.
#[test]
fn a_line_shorter_than_a_token_shape_is_refused_never_a_panic() {
    let d = Dev::new("short-shape");
    let _s =
        d.w.serve(tehas_ports::fake::World::same_item().person("alice", "alice"));
    // A session of the login runs, so the refusal is the shape's, not the
    // absence of a session.
    let held = d.open_as("alice");
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../api/plugins-default");
    let bytes = fs::read(&path).expect("the release ships its default entries");
    let defaults = tehas_core::plugin::vetted::parse_defaults(&bytes)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let github = defaults
        .entries
        .iter()
        .find(|d| d.plugin == "github")
        .expect("the defaults hold the github entry");
    let shapes = github
        .entry
        .token_shapes
        .clone()
        .expect("the entry speaks its token shapes");
    assert!(!shapes.is_empty());
    // Shorter than every prefix, and one byte shy of each of them.
    let shortest = shapes.iter().map(|s| s.prefix.len()).min().unwrap();
    let mut lines: Vec<String> = (1..shortest).map(|n| "g".repeat(n)).collect();
    lines.extend(
        shapes
            .iter()
            .map(|s| s.prefix[..s.prefix.len() - 1].to_string()),
    );
    for line in lines {
        let r = d.give("alice", &line);
        assert_eq!(r.rc, 64, "{line:?}: {}", r.out);
        has(&r.out, "not a GitHub token");
        assert!(!r.out.contains("panicked"), "{line:?}: {}", r.out);
    }
    // The empty line: the same refusal of no token, and no panic.
    let r = d.give("alice", "");
    assert_eq!(r.rc, 64, "{}", r.out);
    has(&r.out, "no token on standard input");
    assert!(!r.out.contains("panicked"), "{}", r.out);
    assert!(!d.handed("alice").join("token").exists());
    drop(held);
}

/// A token given while no session of its login runs is kept nowhere: the
/// person reads that none runs, the exit is 3 (the token with nowhere to
/// be kept), and no file stands anywhere under `dev/` or in the login's
/// folder. The provider is never asked for a token that has nowhere to go.
#[test]
fn a_token_given_with_no_session_running_keeps_nothing_anywhere() {
    let d = Dev::new("no-session-keeps");
    let world = tehas_ports::fake::World::same_item().person("alice", "alice");
    let _s = d.w.serve(world.clone());
    let r = d.give("alice", T_KEEP);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "no session of alice runs");
    lacks(&r.out, T_KEEP);
    assert!(
        !d.devs.exists() || under(&d.devs) == 0,
        "no file anywhere under dev/"
    );
    assert!(!d.handed("alice").join("token").exists());
    assert_eq!(
        world.sent_by(&person("alice")),
        0,
        "no question goes to the provider for a token nowhere to be kept"
    );
    // The person's line names no session: with one running, the same
    // token is kept in the login's folder.
    let held = d.open_as("alice");
    let r = d.give("alice", T_KEEP);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(d.handed("alice").join("token")), format!("{T_KEEP}\n"));
    drop(held);
}

/// A session that ends after its caller's token was read and before the
/// keep answers: the give ends 3 with the person's word, and no token
/// file stands in the dead session's folder. The session is asked again
/// under the lock of the writes, and the keep obeys that second answer.
#[test]
fn a_session_that_ends_before_the_keep_leaves_no_token_in_its_folder() {
    let d = Dev::new("ends-before-keep");
    let world = tehas_ports::fake::World::same_item().person("alice", "alice");
    let _s = d.w.serve(world.clone());
    // The session of alice stands: its lock held by another process, the
    // login's folder made as its session makes it before the first token.
    let held = d.open_as("alice");
    fs::create_dir_all(d.handed("alice")).unwrap();
    let spid = held.pid;
    let console = d.t().join("tree/libexec/console");
    let wlock = quote(&d.write_lock("alice").display().to_string());
    // The give starts and stops at its standard input; while it waits
    // there, the lock of alice's writes is taken, the session is killed
    // outright, and only then the token is given: the give reads it, asks
    // the provider, and then comes for a lock its dead session was
    // holding when it asked the first time.
    // A spare writer holds the pipe open so the give can start and ask
    // its first question while the session stands: the console blocks at
    // its standard input, not at opening it. When the token is finally
    // given, the spare goes too and the read sees its end.
    let r = d.w.sh(&format!(
        "mkfifo \"$T/fifo\"\n\
         ( exec 7>\"$T/fifo\"; exec sleep 60 ) &\n\
         wp=$!\n\
         '{}' dev token alice <\"$T/fifo\" >\"$T/calls/give.out\" 2>&1 &\n\
         gp=$!\n\
         sleep 2\n\
         ( exec 8>{wlock}; flock 8\n\
           kill -9 {spid}\n\
           printf '%s\\n' {} >\"$T/fifo\"\n\
           kill -9 $wp\n\
           sleep 1 ) &\n\
         wait $gp; rc=$?\n\
         printf '%s\\n' $rc >\"$T/calls/give.rc\"\n\
         true",
        console.display(),
        quote(T_KEEP)
    ));
    assert_eq!(read(d.t().join("denied")), "", "{}", r.out);
    assert_eq!(read(d.t().join("calls/give.rc")).trim(), "3");
    let out = read(d.t().join("calls/give.out"));
    has(&out, "no session of alice runs");
    lacks(&out, T_KEEP);
    assert!(
        world.sent_by(&person("alice")) >= 1,
        "the token was read and the provider asked before the end"
    );
    assert!(
        !d.handed("alice").join("token").exists(),
        "the dead session's folder holds no token"
    );
    drop(held);
}

/// A session killed outright under name a left its login's folder in the
/// one place, its token standing where no session reads it; the live
/// session of alice runs under name b. The start removes what the killed
/// one left, so the dead name cannot shadow the live one and leave it
/// waiting without a token: the give goes to b and reaches its container.
#[test]
fn a_killed_session_under_another_name_does_not_shadow_the_live_one() {
    let d = Dev::new("dead-name-shadow");
    let world = tehas_ports::fake::World::same_item().person("alice", "alice");
    let _s = d.w.serve(world.clone());
    // The law is not about the wait: it is long, so that a slow host keeps it.
    d.w.env("TEHAS_DEV_TOKEN_WAIT", "120");
    // Killed outright under name a: its state on the host and its login's
    // folder in the one place, no one holding the login's lock.
    fs::create_dir_all(d.devs.join("a.state")).unwrap();
    fs::create_dir_all(d.handed("alice")).unwrap();
    write(d.handed("alice").join("token"), &format!("{T_STALE}\n"));
    let r = d.dev_giving(&["b", "--disposable", "--login", "alice"], "alice", T_FRESH);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(d.t().join("calls/give.rc")).trim(), "0");
    let gave = read(d.t().join("calls/give.out"));
    lacks(&gave, T_FRESH);
    lacks(&gave, T_STALE);
    lacks(&gave, "a.state");
    has(&gave, &d.handed("alice").display().to_string());
    // The kept line names the one place, and the stale folder went with
    // the start.
    has(&r.out, "a caller's token no session holds");
    lacks(&r.out, T_STALE);
    assert!(!d.handed("alice").join("token").exists());
    // The live session got its token and reached its container.
    assert_eq!(d.containers(), 1);
    assert_eq!(
        d.exactly(&format!(
            "{}:/run/tehas/adapter:ro",
            d.handed("alice").display()
        )),
        1
    );
}

/// A start of the command's own, with the stub container standing: the
/// caller's first token let the session through to its container, and a
/// SECOND give while that container runs ends 0 with the new token in the
/// folder the container has mounted. The session is started as the
/// command starts one, not made by hand beside a held lock: what tells a
/// give where the session waits belongs to the start, and a start that
/// loses it leaves the container alone with its first token while every
/// later give reads that no session runs.
#[test]
fn a_second_give_while_the_stub_container_runs_keeps_the_new_token_in_the_login_folder() {
    let d = Dev::new("second-give");
    let world = tehas_ports::fake::World::same_item().person("alice", "alice");
    let _s = d.w.serve(world.clone());
    // The law is not about the wait: it is long, so that a slow host keeps it.
    d.w.env("TEHAS_DEV_TOKEN_WAIT", "120");
    // The stub container records its words and stands until the case lets
    // it go: the session is truly running when the second give comes. The
    // helper question of the start answers at once, as in every stub.
    d.w.stub(
        DOCKER_BIN,
        &format!(
            "{}\nwhile [ ! -e \"$T/fx/letgo\" ]; do sleep 0.05; done",
            docker()
        ),
    );
    fs::create_dir_all(d.t().join("fx")).unwrap();
    // The session of the command itself, and its caller giving the first
    // token once the session of the login waits on one: the sign is the
    // one place standing empty, which the start makes under the lock of
    // the writes just before it waits. The watcher never flocks the
    // login's lock to look: a momentary hold of its own, or the start's
    // sweep holding it, would answer for a session that does not wait.
    let dir = quote(&d.handed("alice").display().to_string());
    let console = d.t().join("tree/libexec/console");
    let cmd = d.t().join("tree/bin/tehas");
    let giving = format!(
        "printf '%s\\n' {} | '{}' dev token alice >\"$T/calls/give.out\" 2>&1; echo $? >\"$T/calls/give.rc\"",
        quote(T_FIRST),
        console.display()
    );
    d.w.ends_job("dev");
    let r = d.w.sh(&format!(
        "rm -f \"$T/calls/give.rc\"\n\
         set -m\n\
         ( i=0; while [ $i -lt 7500 ] && [ -d \"$T/calls\" ]; do \
           if [ -d {dir} ] && [ ! -e {dir}/token ]; then \
             k=0; while [ $k -lt 200 ] && [ -d \"$T/calls\" ]; do {giving}; \
               [ \"$(cat \"$T/calls/give.rc\")\" = 0 ] && break; sleep 0.05; k=$((k+1)); done; \
             break; \
           fi; sleep 0.02; i=$((i+1)); \
         done ) </dev/null >/dev/null 2>&1 &\n\
         {{ '{}' dev main --disposable --login alice; \
            echo $? >\"$T/calls/dev.rc.w\"; \
            mv \"$T/calls/dev.rc.w\" \"$T/calls/dev.rc\"; }} \
            </dev/null >\"$T/calls/dev.out\" 2>&1 &\n\
         echo $! >\"$T/calls/dev.pid\"\n\
         n=0; while [ $n -lt 7500 ]; do \
           grep -qs -- '/run/tehas/adapter' \"$T\"/calls/docker.args.* && \
             [ \"$(cat \"$T/calls/give.rc\" 2>/dev/null)\" = 0 ] && break; \
           sleep 0.02; n=$((n+1)); \
         done; \
         grep -qs -- '/run/tehas/adapter' \"$T\"/calls/docker.args.*",
        cmd.display()
    ));
    assert_eq!(r.rc, 0, "the container never stood: {}", r.out);
    assert_eq!(read(d.t().join("calls/give.rc")).trim(), "0", "first give");
    let mount = format!("{}:/run/tehas/adapter:ro", d.handed("alice").display());
    assert_eq!(d.exactly(&mount), 1, "the one place is the mount source");
    // The container runs and the session of the login holds its lock: the
    // second give comes now, from the caller, and must be kept.
    let r2 = d.give("alice", T_LATER);
    assert_eq!(
        r2.rc, 0,
        "the second give reaches the running session: {}",
        r2.out
    );
    lacks(&r2.out, T_LATER);
    assert_eq!(
        read(d.handed("alice").join("token")),
        format!("{T_LATER}\n"),
        "the new token stands in the folder the container has mounted"
    );
    assert!(d.handed("alice").join("token.expires").is_file());
    // Let the container go: the session ends and the end takes the token.
    // Its status comes by a rename, so the file stands only once it holds
    // the status, and the wait is as long as the start's.
    write(d.t().join("fx/letgo"), "go\n");
    let mut ended = false;
    for _ in 0..7500 {
        if d.t().join("calls/dev.rc").is_file() {
            ended = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        ended,
        "the session did not end when its container was let go"
    );
    assert_eq!(read(d.t().join("calls/dev.rc")).trim(), "0");
    assert!(!d.handed("alice").join("token").exists());
    has(
        &read(d.t().join("calls/dev.out")),
        "removed the token of alice",
    );
    assert!(
        world.sent_by(&person("alice")) >= 2,
        "both gives asked whose the token is, as the person"
    );
}

// --- forge.sock of a session ------------------------------------------------

/// The stub container of a forge law: it records whether forge.sock stood
/// in the session's state and the marks its environment carries, and it
/// stands until the case lets it go. A Ctrl-C ends it, by a trap: bash
/// drops one that comes as a `sleep` of the loop has just ended by itself.
fn forge_docker(d: &Dev) -> String {
    let sock = d.state.join("forge/forge.sock");
    format!(
        "{}\n{}\ntrap 'exit 130' INT\n\
         [ ! -S '{}' ] || echo served >>\"$T/calls/forge.seen\"\n\
         while [ ! -e \"$T/fx/letgo\" ]; do sleep 0.05; done",
        docker(),
        forge::MARKS_SEEN,
        sock.display()
    )
}

impl Dev {
    /// tehas dev with these words started in the background, in a job of
    /// its own, and the case back once forge.sock answers or the command
    /// ended. What it printed is `calls/dev.out`, its status
    /// `calls/dev.rc`, its job `calls/dev.pid`.
    fn dev_behind(&self, words: &[&str]) -> PathBuf {
        let words: Vec<String> = words.iter().map(|w| quote(w)).collect();
        let cmd = self.t().join("tree/bin/tehas");
        self.w.ends_job("dev");
        let r = self.w.sh(&format!(
            "set -m\n\
             {{ '{}' dev {}; echo $? >\"$T/calls/dev.rc.w\"; \
                mv \"$T/calls/dev.rc.w\" \"$T/calls/dev.rc\"; }} \
                </dev/null >\"$T/calls/dev.out\" 2>&1 &\n\
             echo $! >\"$T/calls/dev.pid\"",
            cmd.display(),
            words.join(" ")
        ));
        assert_eq!(r.rc, 0, "{}", r.out);
        let sock = self.state.join("forge/forge.sock");
        assert!(
            forge::answers_within(&sock, 120),
            "no supervisor answers {}: {}",
            sock.display(),
            read(self.t().join("calls/dev.out"))
        );
        sock
    }

    /// [`Dev::dev_behind`], its caller giving `token` for `login`.
    fn dev_behind_giving(&self, words: &[&str], login: &str, token: &str) -> PathBuf {
        let r = self.w.sh(&self.giving(login, token));
        assert_eq!(r.rc, 0, "{}", r.out);
        self.dev_behind(words)
    }

    /// The command started by `dev_behind` waited for: its status.
    fn dev_ended(&self) -> String {
        let rc = self.t().join("calls/dev.rc");
        assert!(
            forge::stands_within(&rc, 120),
            "the session did not end: {}",
            read(self.t().join("calls/dev.out"))
        );
        read(rc).trim().to_string()
    }
}

/// A dev session on the App's token is served forge.sock while its
/// container runs: a frame of the container is answered, the read went
/// out on the cycles' socket as the session, `Ours(Session)`, by the
/// caller name `forge`, with no mark set on the console, and the socket,
/// 0600 in a 0700 folder, is gone once the container ends. The session's
/// token reaches no argument, file or line of the run.
#[test]
fn an_app_token_session_is_answered_on_forge_sock_as_the_session() {
    let d = Dev::short();
    let stand = d.w.serve(forge::world());
    let secrets = forge::rows_answered(&d.w);
    d.w.stub(DOCKER_BIN, &forge_docker(&d));
    fs::create_dir_all(d.t().join("fx")).unwrap();
    let sock = d.dev_behind(&[]);
    assert_eq!(mode_of(&sock), 0o600);
    assert_eq!(mode_of(sock.parent().unwrap()), 0o700);
    let mut client = forge::Client::connect(&sock);
    assert_eq!(client.read_7().as_deref(), Ok(forge::TEXT));
    drop(client);
    write(d.t().join("fx/letgo"), "go\n");
    assert_eq!(d.dev_ended(), "0", "{}", read(d.t().join("calls/dev.out")));
    assert!(fs::symlink_metadata(&sock).is_err(), "the socket is gone");
    assert_eq!(read(d.t().join("calls/forge.seen")), "served\n");
    assert_eq!(read(d.t().join("calls/marks.seen")), "", "no mark is set");
    // A session keeps the kit's gh, and nothing is asked for it.
    let args = d.session_args();
    assert!(!args.iter().any(|w| w.contains("TEHAS_GH")), "{args:?}");
    forge::all_as_the_session(&forge::forge_calls(&stand.site));
    // The read above was lent the lend's token (a call lent none is
    // answered signed-out, and none was): it, and the
    // session's, are in no argument of docker, no file of the session's
    // state and no line of the run.
    for (what, text) in [
        ("the recorded calls", forge::all_files(&d.t().join("calls"))),
        ("state", forge::all_files(&d.state)),
        ("output", read(d.t().join("calls/dev.out"))),
    ] {
        for secret in &secrets {
            assert!(!text.contains(secret), "the token in {what}");
        }
    }
}

/// With an upstream named the session is served forge.sock as on the direct
/// path, and answered as the session: no token of the supervisor's lend is
/// asked. The upstream's name is this host's own, so nothing asks a network.
#[test]
fn a_session_behind_an_upstream_is_answered_on_forge_sock() {
    let d = Dev::short();
    d.upstream_at("https://localhost:9");
    let stand = d.w.serve(forge::world());
    forge::rows_answered(&d.w);
    d.w.stub(DOCKER_BIN, &forge_docker(&d));
    fs::create_dir_all(d.t().join("fx")).unwrap();
    let sock = d.dev_behind(&[]);
    let mut client = forge::Client::connect(&sock);
    assert_eq!(client.read_7().as_deref(), Ok(forge::TEXT));
    drop(client);
    write(d.t().join("fx/letgo"), "go\n");
    assert_eq!(d.dev_ended(), "0", "{}", read(d.t().join("calls/dev.out")));
    assert!(fs::symlink_metadata(&sock).is_err(), "the socket is gone");
    assert_eq!(read(d.t().join("calls/forge.seen")), "served\n");
    forge::all_as_the_session(&forge::forge_calls(&stand.site));
    lacks(&forge::all_files(&d.t().join("calls")), "--lend");
}

/// A case that fails before it lets its session go leaves no job behind.
#[test]
fn a_case_that_fails_leaves_no_session_behind() {
    let mut pid = String::new();
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let d = Dev::short();
        let _stand = d.w.serve(forge::world());
        forge::rows_answered(&d.w);
        d.w.stub(DOCKER_BIN, &forge_docker(&d));
        fs::create_dir_all(d.t().join("fx")).unwrap();
        d.dev_behind(&[]);
        // The container stands, and nothing but the case ends it.
        assert!(forge::stands_within(&d.t().join("calls/forge.seen"), 120));
        pid = read(d.t().join("calls/dev.pid"));
        panic!("the case fails here, as this law wants it to");
    }));
    assert!(failed.is_err() && !pid.is_empty());
    assert!(!forge::left_behind(&pid, 5), "job {pid} was left");
}

/// Ctrl-C while the container runs ends the session's supervisor with
/// it: the socket is gone once the command has ended.
#[test]
fn a_ctrl_c_ends_the_sessions_supervisor_and_its_socket() {
    let d = Dev::short();
    let _stand = d.w.serve(forge::world());
    forge::rows_answered(&d.w);
    d.w.stub(DOCKER_BIN, &forge_docker(&d));
    fs::create_dir_all(d.t().join("fx")).unwrap();
    let sock = d.dev_behind(&[]);
    // The container stands: the signal reaches it as a terminal's would.
    assert!(forge::stands_within(&d.t().join("calls/forge.seen"), 120));
    let r = d.w.sh("kill -INT -- -\"$(cat \"$T/calls/dev.pid\")\"");
    assert_eq!(r.rc, 0, "{}", r.out);
    d.dev_ended();
    assert!(fs::symlink_metadata(&sock).is_err(), "the socket is gone");
    assert!(std::os::unix::net::UnixStream::connect(&sock).is_err());
}

/// The number of change #8 as forge.sock reads the change, or the end in
/// words.
fn change_8(sock: &Path) -> Result<u64, String> {
    use tehas_adapter_api::typed::{decode, encode};
    use tehas_forge_supervise::wire::Reply;
    let no = tehas_ports::ChangeNo::new(8).expect("no zero");
    let args = encode(&(no, tehas_ports::ALL_MAX)).expect("encodes");
    let port = tehas_adapter_api::sockets::Port::CodeHost;
    match forge::Client::connect(sock).ask(port, "change", args) {
        Reply::Answer(item) => {
            let got: tehas_ports::Got<tehas_ports::Change> =
                decode(&item).map_err(|e| format!("{e:?}"))?;
            got.map(|c| c.digest.no.get()).map_err(|o| format!("{o:?}"))
        }
        other => Err(format!("{other:?}")),
    }
}

/// The world of a person's session: #7, change #8, and alice, who may write.
fn alices_world() -> tehas_ports::fake::World {
    use tehas_ports::{AccountKind, Standing};
    forge::world()
        .change(8, "feat", |c| c)
        .with_account("alice", AccountKind::Person, Standing::Write)
        .person("alice", "alice")
}

/// A dev session on a person's token is served forge.sock while its
/// container runs: a read, a pull request's read and a write are answered,
/// each asked as that person by the caller name `forge` and never as the
/// factory, the write stands as the person's own, and the socket is gone
/// with the container. The person's token is in no argument, file of the
/// session's state or line of the run, and no reply holds it.
#[test]
fn a_person_token_session_is_answered_on_forge_sock_as_the_person() {
    let d = Dev::short();
    let world = alices_world();
    let stand = d.w.serve(world.clone());
    let secrets = forge::rows_answered(&d.w);
    d.w.env("TEHAS_DEV_TOKEN_WAIT", "120");
    d.w.stub(DOCKER_BIN, &forge_docker(&d));
    fs::create_dir_all(d.t().join("fx")).unwrap();
    forge::on_record(&d.w, world.project_id().as_str());
    let sock = d.dev_behind_giving(&["--disposable", "--login", "alice"], "alice", T_KEEP);
    assert_eq!(mode_of(&sock), 0o600);
    assert_eq!(
        forge::Client::connect(&sock).read_7().as_deref(),
        Ok(forge::TEXT)
    );
    assert_eq!(change_8(&sock), Ok(8));
    let ((status, out, err), reply) =
        overheard(&sock, |tap| forge::forge(tap, COMMENT_8, &[], "Done."));
    assert_eq!((status, err.as_str()), (0, ""), "{out}");
    lacks(&String::from_utf8_lossy(&reply), T_KEEP);
    let (status, _, err) = forge::forge(&sock, COMMENT_8, &[], "retry");
    assert_eq!(status, 9, "{err}");
    has(&err, "would start a new cycle, which a person does");
    write(d.t().join("fx/letgo"), "go\n");
    assert_eq!(d.dev_ended(), "0", "{}", read(d.t().join("calls/dev.out")));
    assert!(fs::symlink_metadata(&sock).is_err(), "the socket is gone");
    assert_eq!(read(d.t().join("calls/forge.seen")), "served\n");
    assert_eq!(read(d.t().join("calls/marks.seen")), "", "no mark is set");
    let calls = forge::forge_calls(&stand.site);
    assert!(calls.len() >= 3, "{calls:?}");
    for call in &calls {
        assert_eq!(call.by, person("alice"), "{call:?}");
    }
    let wrote = world.wrote();
    assert_eq!(wrote.len(), 1, "{wrote:?}");
    assert_eq!(wrote[0].by.login.as_str(), "alice");
    // Each write that was sent left its line in the host's log, a file of
    // the user's alone, and the one that was not sent left none.
    let log = d.w.at().state(State::PersonWrites);
    assert_eq!(mode_of(&log), 0o600);
    let lines = read(&log);
    assert!(
        lines.ends_with("\talice\tcomment-change\t#8\tok\n"),
        "{lines}"
    );
    assert_eq!(lines.lines().count(), 1, "{lines}");
    // No mount of the container holds the log or a folder it lies in.
    let mut mounts = 0;
    for n in 1.. {
        let args = d.t().join(format!("calls/docker.args.{n}"));
        if !args.exists() {
            break;
        }
        let args = read(args);
        let words: Vec<&str> = args.lines().collect();
        for pair in words.windows(2).filter(|p| p[0] == "-v") {
            let source = pair[1].split(':').next().unwrap();
            assert!(!log.starts_with(source), "{source} gives the log");
            mounts += 1;
        }
        assert!(!args.contains("person-writes"), "{args}");
    }
    assert!(mounts > 5, "only {mounts} mounts read");
    for (what, text) in [
        ("the recorded calls", forge::all_files(&d.t().join("calls"))),
        ("state", forge::all_files(&d.state)),
        ("output", read(d.t().join("calls/dev.out"))),
    ] {
        for secret in secrets.iter().map(String::as_str).chain([T_KEEP]) {
            assert!(!text.contains(secret), "a token in {what}");
        }
    }
}

/// On a read-only instance a session on a person's token writes nothing,
/// though the token may: every write is refused before the adapter host is
/// asked, a loop of them leaves one line in the log, and the terminal of
/// the session is told nothing of it.
#[test]
fn a_read_only_instance_sends_no_write_of_a_person_token_session() {
    let d = Dev::short();
    d.w.minimal(&[ALIAS, "TEHAS_READ_ONLY=on"]);
    let world = alices_world();
    let stand = d.w.serve(world.clone());
    forge::rows_answered(&d.w);
    d.w.env("TEHAS_DEV_TOKEN_WAIT", "120");
    d.w.stub(DOCKER_BIN, &forge_docker(&d));
    fs::create_dir_all(d.t().join("fx")).unwrap();
    // The session starts on the App's token, which carries the mark of one
    // made on a read-only instance.
    let bots = d.w.at().token_dir(TokenDir::Session);
    write(bots.join("token.read-only"), "");
    let sock = d.dev_behind_giving(&["--disposable", "--login", "alice"], "alice", T_KEEP);
    for _ in 0..2 {
        let (status, out, err) = forge::forge(&sock, COMMENT_8, &[], "Done.");
        assert_eq!((status, out.as_str()), (9, ""), "{err}");
        has(&err, "read-only: nothing was written");
    }
    write(d.t().join("fx/letgo"), "go\n");
    let said = read(d.t().join("calls/dev.out"));
    assert_eq!(d.dev_ended(), "0", "{said}");
    assert!(world.wrote().is_empty(), "{:?}", world.wrote());
    let calls = forge::forge_calls(&stand.site);
    assert!(calls.is_empty(), "the site was asked: {calls:?}");
    let log = read(d.w.at().state(State::ReadOnlyLog));
    let kept = log.matches("read-only: would send comment-change").count();
    assert_eq!(kept, 1, "{log}");
    lacks(&read(d.t().join("calls/dev.out")), "would send");
    let sent = d.w.at().state(State::PersonWrites);
    assert!(!sent.exists(), "a held write was logged as sent");
}

/// The person's token is read from the login's folder at each call: past
/// its end, gone, or another account's, the call is signed-out and the site
/// is asked nothing; a token the caller gives again is lent to the next
/// call of the same session.
#[test]
fn a_person_token_session_reads_the_logins_folder_at_each_call() {
    let d = Dev::short();
    let world = alices_world();
    let stand = d.w.serve(world.clone());
    forge::rows_answered(&d.w);
    d.w.env("TEHAS_DEV_TOKEN_WAIT", "120");
    d.w.stub(DOCKER_BIN, &forge_docker(&d));
    fs::create_dir_all(d.t().join("fx")).unwrap();
    let sock = d.dev_behind_giving(&["--disposable", "--login", "alice"], "alice", T_FIRST);
    let asked = || forge::Client::connect(&sock).read_7();
    let folder = d.handed("alice");
    let spoil: [(&str, &dyn Fn()); 3] = [
        ("past its end", &|| {
            write(folder.join("token.expires"), "1\n")
        }),
        ("another account's", &|| {
            write(folder.join("account"), "other\n")
        }),
        ("gone", &|| fs::remove_file(folder.join("token")).unwrap()),
    ];
    for (what, spoil) in spoil {
        assert_eq!(asked().as_deref(), Ok(forge::TEXT), "before {what}");
        spoil();
        let before = forge::forge_calls(&stand.site).len();
        assert_eq!(
            asked(),
            Err("Outcome(SignedOut, None)".to_string()),
            "{what}"
        );
        assert_eq!(forge::forge_calls(&stand.site).len(), before, "{what}");
        let r = d.give("alice", T_LATER);
        assert_eq!(r.rc, 0, "{}", r.out);
    }
    assert_eq!(asked().as_deref(), Ok(forge::TEXT));
    write(d.t().join("fx/letgo"), "go\n");
    assert_eq!(d.dev_ended(), "0", "{}", read(d.t().join("calls/dev.out")));
    lacks(&read(d.t().join("calls/dev.out")), T_FIRST);
    lacks(&read(d.t().join("calls/dev.out")), T_LATER);
}

/// With no adapter host the console finds, a session on the App's token
/// starts no supervisor: its forge folder is mounted, 0700 and empty.
#[test]
fn a_session_with_no_adapter_host_is_served_no_forge_sock() {
    let d = Dev::short();
    d.w.stub(
        DOCKER_BIN,
        &format!(
            "{}\n[ ! -S '{}' ] || echo served >>\"$T/calls/forge.seen\"",
            docker(),
            d.state.join("forge/forge.sock").display()
        ),
    );
    let r = d.dev(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(d.containers(), 1);
    assert_eq!(read(d.t().join("calls/forge.seen")), "");
    assert_eq!(mode_of(&d.state.join("forge")), 0o700);
    assert_eq!(fs::read_dir(d.state.join("forge")).unwrap().count(), 0);
}

/// A comment on change #8 through forge.sock: Ok, or the end in words.
fn comment_8(sock: &Path) -> Result<(), String> {
    use tehas_adapter_api::typed::{decode, encode};
    let no = tehas_ports::ChangeNo::new(8).expect("no zero");
    let args = encode(&(no, "Done.", Vec::<tehas_ports::Marker>::new())).expect("encodes");
    let end = forge::Client::connect(sock).ask(
        tehas_adapter_api::sockets::Port::CodeHostWrites,
        "comment-change",
        args,
    );
    match end {
        tehas_forge_supervise::wire::Reply::Answer(item) => {
            let got: tehas_ports::Got<tehas_ports::Posted<tehas_ports::CommentId>> =
                decode(&item).map_err(|e| format!("{e:?}"))?;
            got.map(|_| ()).map_err(|o| format!("{o:?}"))
        }
        other => Err(format!("{other:?}")),
    }
}

/// An App-token session's write through forge.sock is held to the
/// project's id on record, as a cycle's is: another id is refused unread
/// with nothing written, the one the site holds is written on, as the
/// session.
#[test]
fn an_app_token_sessions_write_is_held_to_the_project_pin() {
    let d = Dev::short();
    let world = forge::world().change(8, "feat", |c| c);
    let stand = d.w.serve(world.clone());
    forge::rows_answered(&d.w);
    d.w.stub(DOCKER_BIN, &forge_docker(&d));
    fs::create_dir_all(d.t().join("fx")).unwrap();
    forge::on_record(&d.w, "elsewhere");
    let sock = d.dev_behind(&[]);
    assert_eq!(
        comment_8(&sock),
        Err("Outcome(Unread(Inconsistent), None)".to_string())
    );
    write(d.t().join("fx/letgo"), "go\n");
    assert_eq!(d.dev_ended(), "0", "{}", read(d.t().join("calls/dev.out")));
    assert!(world.wrote().is_empty(), "{:?}", world.wrote());

    for f in ["fx/letgo", "calls/dev.rc", "calls/dev.out"] {
        let _ = fs::remove_file(d.t().join(f));
    }
    forge::on_record(&d.w, world.project_id().as_str());
    let sock = d.dev_behind(&[]);
    assert_eq!(comment_8(&sock), Ok(()));
    write(d.t().join("fx/letgo"), "go\n");
    assert_eq!(d.dev_ended(), "0", "{}", read(d.t().join("calls/dev.out")));
    assert_eq!(world.wrote().len(), 1, "{:?}", world.wrote());
    let calls = forge::forge_calls(&stand.site);
    assert!(calls.iter().any(|c| c.write.is_some()), "{calls:?}");
    forge::all_as_the_session(&calls);
}

const COMMENT_8: &str = "change comment 8 --body-file -";

/// Runs `with` on a socket that passes one call on to `sock` as it is, and
/// gives what it gave beside the bytes of the supervisor's reply. A client
/// reads an end it cannot make out as the supervisor's own `unread`, so only
/// the bytes tell the two apart.
fn overheard<T>(sock: &Path, with: impl FnOnce(&Path) -> T) -> (T, Vec<u8>) {
    use std::io::{Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use tehas_forge_supervise::wire;
    let dir = tehas_core::testdir::TestDir::short();
    let tap = dir.join("tap.sock");
    let listener = UnixListener::bind(&tap).expect("binds");
    let on = sock.to_path_buf();
    let passed = std::thread::spawn(move || {
        let (mut client, _) = listener.accept().expect("a client");
        let ask = wire::read_ask(&mut client).expect("a frame");
        let mut up = UnixStream::connect(on).expect("forge.sock answers");
        up.write_all(&wire::encode(&ask)).expect("written");
        let mut head = [0; 4];
        up.read_exact(&mut head).expect("a head");
        let len = usize::try_from(u32::from_be_bytes(head)).expect("fits");
        let mut reply = [&head[..], &vec![0; len]].concat();
        up.read_exact(&mut reply[4..]).expect("a body");
        client.write_all(&reply).expect("written");
        reply
    });
    let got = with(&tap);
    (got, passed.join().expect("one call passed"))
}

/// tehas-forge in an App-token session's container: a comment on a change is
/// held to the project's id on record, and the pin's refusal, which comes as
/// a bare outcome, ends 5 with nothing written. Under the site's own id it is
/// written, as the session.
#[test]
fn an_app_token_sessions_container_comments_on_a_change_with_tehas_forge() {
    let d = Dev::short();
    let world = forge::world().change(8, "feat", |c| c);
    let stand = d.w.serve(world.clone());
    forge::rows_answered(&d.w);
    d.w.stub(DOCKER_BIN, &forge_docker(&d));
    fs::create_dir_all(d.t().join("fx")).unwrap();
    forge::on_record(&d.w, "elsewhere");
    let sock = d.dev_behind(&[]);
    let ((status, out, err), reply) =
        overheard(&sock, |tap| forge::forge(tap, COMMENT_8, &[], "Done."));
    // The supervisor's own word, and not an end the client could not read.
    use tehas_forge_supervise::wire;
    let pin = wire::Reply::Outcome(tehas_adapter_api::PIN_REFUSED, None);
    assert_eq!(reply, wire::reply(&pin));
    assert_eq!((status, out.as_str()), (5, ""));
    assert_eq!(
        err,
        "tehas-forge: change comment: unread inconsistent: may have been written, and its end is not known: the answer does not agree with itself. Read before you ask again\n"
    );
    write(d.t().join("fx/letgo"), "go\n");
    assert_eq!(d.dev_ended(), "0", "{}", read(d.t().join("calls/dev.out")));
    assert!(world.wrote().is_empty(), "{:?}", world.wrote());

    for f in ["fx/letgo", "calls/dev.rc", "calls/dev.out"] {
        let _ = fs::remove_file(d.t().join(f));
    }
    forge::on_record(&d.w, world.project_id().as_str());
    let sock = d.dev_behind(&[]);
    let posted: tehas_ports::Posted<tehas_ports::CommentId> =
        forge::data(forge::forge(&sock, COMMENT_8, &[], "Done."));
    assert!(!posted.id.as_str().is_empty());
    write(d.t().join("fx/letgo"), "go\n");
    assert_eq!(d.dev_ended(), "0", "{}", read(d.t().join("calls/dev.out")));
    assert_eq!(world.wrote().len(), 1, "{:?}", world.wrote());
    forge::all_as_the_session(&forge::forge_calls(&stand.site));
}

/// On a read-only instance a session's write is asked of the site all the
/// same: no part of the host refuses it, and what refuses it is the session's
/// token, which may not write there. So the refusal comes typed in an answer
/// of the site: `forbidden` for the token, and `read-only` for a project that
/// is archived.
#[test]
fn a_read_only_instances_session_write_is_refused_by_the_sites_answer() {
    use tehas_ports::fake::{CodeHostOp, Fault, Op};
    let d = Dev::short();
    d.w.minimal(&[ALIAS, "TEHAS_READ_ONLY=on"]);
    let world = forge::world().change(8, "feat", |c| c).archived();
    let op = Op::CodeHost(CodeHostOp::CommentChange);
    let stand =
        d.w.serve_with(world.clone(), |f| f.on(op, Fault::Forbidden).times(1));
    forge::rows_answered(&d.w);
    d.w.stub(DOCKER_BIN, &forge_docker(&d));
    fs::create_dir_all(d.t().join("fx")).unwrap();
    // The mark of a token made on a read-only instance, which may write
    // nothing: beside the session's and beside the one the supervisor lends,
    // for the token command hands on neither without it.
    for dir in [TokenDir::Session, TokenDir::Lend] {
        write(d.w.at().token_dir(dir).join("token.read-only"), "");
    }
    let sock = d.dev_behind(&[]);
    for line in [
        "forbidden: this actor may not do this",
        "refused read-only: read-only: nothing was written",
    ] {
        let (status, out, err) = forge::forge(&sock, COMMENT_8, &[], "Done.");
        assert_eq!((status, out.as_str()), (9, ""));
        assert_eq!(err, format!("tehas-forge: change comment: {line}\n"));
    }
    write(d.t().join("fx/letgo"), "go\n");
    assert_eq!(d.dev_ended(), "0", "{}", read(d.t().join("calls/dev.out")));
    let calls = forge::forge_calls(&stand.site);
    let asked = calls.iter().filter(|c| c.op == op).count();
    assert_eq!(asked, 2, "{calls:?}");
    assert!(world.wrote().is_empty(), "{:?}", world.wrote());
}
