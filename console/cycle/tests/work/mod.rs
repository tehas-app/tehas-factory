//! What the tests of `tehas work` share, as test/work_lib.sh does for the
//! shell tests: `tehas work` through the console, which execs the tehas-cycle
//! beside it, against stub docker and curl, with a denied recorder standing
//! where gh did, the real store and a scratch
//! acme/widget whose default branch is main. A stub docker records the words
//! of each run, one per line, in `calls/docker.args.<pid>` and ends at once,
//! so no cycle runs; it answers --capabilities from `$T/caps.json`.
//!
//! The world starts as work_lib.sh leaves it: the minimal instance with a host
//! alias, a slice of 8 GiB with nothing in it, a runner of result schema 5 and
//! nothing on record. Fixtures are files under `$T` and `$T/fx`, named as the
//! stubs read them (the comments of the stubs say which); each stub records
//! its calls in `calls/<name>`. Each test is one world, so what a shell case
//! inherited from the case before it, a test makes itself.

use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::cell::{Cell, RefCell};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Once};
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, State, TokenDir};
use tehas_core::testdir::TestDir;
use tehas_core::testing::{copy_exe, link_exe, write_exe, DOCKER_BIN, EMAIL, RESOLVER};
use tehas_ports::fake::{
    Call as PortCall, FakeSite, Fault, Faulty, Gate, Op as PortOp, TicketsOp, World as FakeWorld,
    Wrote as PortWrote,
};
use tehas_ports::{
    Actor, Body as PortBody, Caller, Depth, Relation, Scope, Site as SitePort, Write as PortWrite,
};

#[path = "../docker_args/mod.rs"]
mod docker_args;
pub use docker_args::*;

/// The settings of a minimal valid instance (T_MINIMAL).
#[allow(dead_code)] // each test file uses a part of this module
pub const MINIMAL: &[&str] = &[
    "TEHAS_ADAPTER_APP_ID=1",
    "TEHAS_REPO=acme/widget",
    "TEHAS_ALLOWED_LABELERS=alice",
    "PI_ENSEMBLE_SUBAGENT_MODEL=test-model",
    "PI_ENSEMBLE_SUBAGENT_PROVIDER=test-provider",
];

/// The commit a scratch store is initialised with (T_COMMIT).
#[allow(dead_code)] // each test file uses a part of this module
pub const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// The runner inside the sandbox image.
#[allow(dead_code)] // each test file uses a part of this module
pub const RUNNER: &str = "/opt/pi-rukas/bin/pi-rukas-headless";

/// Where GitHub keeps an issue's images and its files.
#[allow(dead_code)] // each test file uses a part of this module
pub const A: &str = "https://github.com/user-attachments/assets";
#[allow(dead_code)] // each test file uses a part of this module
pub const F: &str = "https://github.com/user-attachments/files";

/// The first bytes of an image of each kind, as GitHub would hand one out.
#[allow(dead_code)] // each test file uses a part of this module
pub const PNG: &[u8] = b"\x89PNG\r\n\x1a\nPNGDATA";
#[allow(dead_code)] // each test file uses a part of this module
pub const JPG: &[u8] = b"\xff\xd8\xff\xe0JPGDATA";
#[allow(dead_code)] // each test file uses a part of this module
pub const GIF: &[u8] = b"GIF89aGIFDATA";
#[allow(dead_code)] // each test file uses a part of this module
pub const WEBP: &[u8] = b"RIFF\x10\x00\x00\x00WEBPVP8 ";

/// What is told of what the docker stub says for a push check the sandbox refused.
#[allow(dead_code)] // each test file uses a part of this module
pub const PUSH_TOLD: &str = "read from remote repository (rest hidden)";

/// What the cycle's container is given (AGENTS.md rule 4): its variables, by
/// name, in the order the shell tests list them.
#[allow(dead_code)] // each test file uses a part of this module
pub const WANT: &str = "GIT_CONFIG_COUNT
GIT_CONFIG_KEY_0
GIT_CONFIG_KEY_1
GIT_CONFIG_KEY_2
GIT_CONFIG_KEY_3
GIT_CONFIG_VALUE_0
GIT_CONFIG_VALUE_1
GIT_CONFIG_VALUE_2
GIT_CONFIG_VALUE_3
GIT_TERMINAL_PROMPT
CBM_CACHE_DIR
PI_ENSEMBLE_CYCLE_DEADLINE
PI_ENSEMBLE_HANDOFF_CHANNEL
PI_ENSEMBLE_HANDOFF_TIMEOUT_MS
PI_ENSEMBLE_INTEGRATION_VERIFY_TIMEOUT_MS
PI_ENSEMBLE_LEAN_DIRECT_LAND
PI_ENSEMBLE_LEAN_MERGE
PI_ENSEMBLE_MAX_WORKSTREAMS
PI_ENSEMBLE_SANDBOX_MODE
PI_ENSEMBLE_SPAWN_TIMEOUT_MS
PI_ENSEMBLE_SUBAGENT_MODEL
PI_ENSEMBLE_SUBAGENT_PROVIDER
PI_ENSEMBLE_VERIFY_CONCURRENCY
PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS
PI_ENSEMBLE_VERIFY_TIMEOUT_MS
PI_ENSEMBLE_WORKSPACE_ROOT";

/// Alive until docker stop is called, then gone with 137, as a container is.
#[allow(dead_code)] // each test file uses a part of this module
pub const HOLD: &str = r#""$nap" 60 >/dev/null 2>&1 & echo $! >"$T/sleeper.pid""#;
#[allow(dead_code)] // each test file uses a part of this module
pub const GONE: &str = "wait; exit 137";

/// The logins whose user ids install.sh records (T_LOGINS).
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

/// The old record files the store replaced, as <dir>, <prefix>, <suffix>
/// under the home (t_old_state). No case leaves one.
const OLD_STATE: &[(Under, &str, &str)] = &[
    (Under::Cycles, "", ".taken"),
    (Under::Cycles, "", ".by"),
    (Under::Cycles, "", ".requeued"),
    (Under::Cycles, "", ".rukas"),
    (Under::Cycles, "", ".image"),
    (Under::Cycles, "", ".settings"),
    (Under::Cycles, "", ".branch"),
    (Under::Cycles, "", ".approved.json"),
    (Under::Cycles, "", ".approved.json.new"),
    (Under::Cycles, "", ".park"),
    (Under::Cycles, "", ".park.new"),
    (Under::Cycles, "", ".quiet"),
    (Under::Cycles, "plan-", ".history.jsonl"),
    (Under::State, "park-", ".id"),
    (Under::State, "park-", ".json"),
    (Under::State, "plan-", ".json"),
    (Under::State, "plan-", ".json.new"),
    (Under::State, "plan-", ".json.brief"),
    (Under::State, "plan-", ".json.answer"),
    (Under::State, "plan-", ".json.answer.new"),
    (Under::State, "plan-", ".json.keep"),
    (Under::State, "plan-", ".turn"),
    (Under::State, "plan-", ".history.jsonl"),
];

/// A directory of `OLD_STATE`.
#[derive(Clone, Copy)]
enum Under {
    Cycles,
    State,
}

impl Under {
    fn dir(self, home: &Home) -> PathBuf {
        match self {
            Under::Cycles => home.cycles_dir(),
            Under::State => home.state_dir(),
        }
    }
}

/// The console of the cycle, in place of the program a host has beside the
/// script. It records its words and keeps the two lines beside its file as the
/// console does (console/src/now.rs), read from the log given with --progress.
/// `$T/now.step` and `$T/now.text` are two lines of a case's own, copied
/// instead of the log; `$T/now.off` means no now file at all; `$T/now.wait`
/// waits up to ten seconds for a step-started line in the log. A size verb
/// goes to the real console.
const CONSOLE: &str = r#"[ "${1:-}" != size ] || exec "$T/console-bin" "$@"
# As the real console, it finishes its pass when the end of the cycle stops it.
trap 'exit 0' TERM
: >"$T/console.up"
prev=
for a in "$@"; do
  case $prev in
    --progress) log=$a ;;
    --now) now=$a ;;
  esac
  prev=$a
done
[ -n "${now:-}" ] || exit 0
[ -e "$T/now.off" ] && exit 0
i=0
while [ -e "$T/now.wait" ] && [ "$i" -lt 200 ] && ! grep -qs step-started "${log:-}"; do
  command -p sleep 0.05
  i=$((i + 1))
done
if [ -e "$T/now.step" ] || [ -e "$T/now.text" ]; then
  step=$(cat "$T/now.step" 2>/dev/null)
  text=$(cat "$T/now.text" 2>/dev/null)
elif [ -f "$log" ]; then
  step=$(jq -r -s "$(cat "$T/now.step.jq")" "$log" 2>/dev/null)
  text=$(jq -r -s "$(cat "$T/now.text.jq")" "$log" 2>/dev/null)
else
  exit 0
fi
printf '%s\n%s\n' "$step" "$text" >"$now.new"
mv "$now.new" "$now""#;

/// The two reads of the log above: one per line, its stable lines only.
const NOW_STEP_JQ: &str = r#"[.[] | objects | select(.v == 1 and (.unstable // false) == false)
  | select(.kind == "step-started") | .event.step | strings] | last // ""
"#;
const NOW_TEXT_JQ: &str = r#"[.[] | objects | select(.v == 1 and (.unstable // false) == false)
  | select(.kind == "log") | .message | strings
  | [.[] | split("\u000a") | .[0]]
  | map(select(. != "" and (startswith("pi-rukas:driver-event") | not))) | last // ""
"#;

/// The cycle clock, which the watch asks through TEHAS_WATCH_CLOCK. With no
/// files it counts on with the wall clock from the mark of tehas work's own
/// start. `$T/clock.now` is one reading per call of `clock now`, in order,
/// and a call past the last reading fails the stub rather than answer empty;
/// the check of such a case is measured on those same readings, never on
/// the wall clock: a case that names the cycle clock decides the verdict by
/// itself, however loaded the runner is (#3476). `$T/clock.check` is the word
/// `clock check` answers with whatever else is in the files. Any other verb
/// goes to the real program beside it.
const CLOCK: &str = r#"case "$1 $2" in
  "clock mark") date +%s >"$3"; date +%s >"$T/clock.start" ;;
  "clock now")
    if [ -e "$T/clock.now" ]; then
      n=$(cat "$T/clock.n" 2>/dev/null || echo 0); n=$((n + 1))
      reading=$(sed -n "${n}p" "$T/clock.now")
      [ -n "$reading" ] || { echo "clock stub: no reading number $n" >&2; exit 3; }
      echo "$n" >"$T/clock.n"; echo "$reading"
    else
      date +%s
    fi ;;
  "clock check"*)
    echo "$*" >>"$T/clock.calls"
    if [ -e "$T/clock.check" ]; then cat "$T/clock.check"; exit 0; fi
    limit=0 stall=0 since=0 prev=""
    for a in "$@"; do
      case $prev in --limit) limit=$a ;; --stall) stall=$a ;; --since) since=$a ;; esac
      prev=$a
    done
    if [ -e "$T/clock.now" ]; then
      # The readings a case gives are the cycle clock: the check is measured
      # on that same clock, on the last reading `clock now` printed, so the
      # wall clock never answers for a cycle whose clock a case has named.
      n=$(cat "$T/clock.n" 2>/dev/null || echo 1)
      now=$(sed -n "${n}p" "$T/clock.now")
      start=$(sed -n '1p' "$T/clock.now")
    else
      now=$(date +%s); start=$(cat "$T/clock.start" 2>/dev/null || echo "$now")
    fi
    [ $((now - start)) -le "$limit" ] || { echo over; exit 2; }
    [ $((now - since)) -lt "$stall" ] || { echo stalled; exit 1; }
    echo ok ;;
  *) exec "$0.real" "$@" ;;
esac
exit 0"#;

/// The stub docker. `$T/docker.info` answers info, `$T/image.inspect`,
/// `$T/image.labels` and `$T/image.label` the image's reads, and `$T/cid` is
/// written to a cid file, refused when one is there already. What the
/// container of a cycle does is `$T/container.sh`. The variables CAPS_RC,
/// PUSH_RC, PUSH_SAYS, INSTALL_RC and INSTALL_SAYS, and the files push-hangs, push-slow, push-log-shut,
/// install-slow, caps-held, caps-slow, image-held, rm-slow, rm-fails, not-started, docker-silent, stop-hangs and
/// kill-hangs, change how a verb answers; not-started holds the seconds until it fails.
/// `$T/containers` holds the names of the containers that are there.
const DOCKER: &str = r#"# Holds its verb until the case lets it go, a minute at most.
slow() {
  : >"$T/slow-began"
  for _ in $(seq 600); do [ -e "$T/slow-goes-on" ] && return 0; command -p sleep 0.1; done
}
if [ "$1" = info ]; then cat "$T/docker.info"; exit; fi
if [ "$1" = ps ]; then
  [ ! -e "$T/docker-silent" ] || exit 1
  cat "$T/containers" 2>/dev/null; exit 0
fi
# Its name is its id. The folder it has is this factory's, but where `other` names one.
if [ "$1" = inspect ]; then
  n=${!#}; i=${n#tehas-*-}
  echo "$n"; if [ -e "$T/other" ]; then cat "$T/other"; else echo "$T/home/tehas/work/widget-${i%%-*}"; fi; exit 0
fi
case " $* " in *" --capabilities "*)
  printf "%s\n" "$*" >>"$T/calls/docker.caps"
  [ ! -e "$T/caps.json" ] || cat "$T/caps.json"
  [ ! -e "$T/caps-held" ] || command -p sleep 60 &
  [ ! -e "$T/caps-slow" ] || slow
  exit "${CAPS_RC:-0}" ;;
esac
if [ "$1" = image ]; then
  [ ! -e "$T/image-held" ] || command -p sleep 60 &
  case " $* " in *"{{.Id}}"*) cat "$T/image.inspect" ;; *"{{json .Config.Labels}}"*) cat "$T/image.labels" ;; *) cat "$T/image.label" ;; esac 2>/dev/null
  exit
fi
printf "%s\n" "$@" >"$T/calls/docker.args.$$"
printf '%s\n' "GH_TOKEN=${GH_TOKEN:-none}" >>"$T/calls/docker.env"
# The same line beside the call it belongs to, so a law can ask what one
# named client carried (tehas-app/tehas-factory#5087).
printf '%s\n' "GH_TOKEN=${GH_TOKEN:-none}" >>"$T/calls/docker.env.$$"
# The start's question to the image about its credential helper: recorded,
# and $T/helper.absent makes the image answer that it lacks the file
# (tehas-app/tehas-factory#5087).
case " $* " in
  *"-x /usr/local/bin/tehas-git-credential "*)
    [ ! -e "$T/helper.absent" ] || exit 3
    exit 0 ;;
  # What gh is in the image: the answer in $T/image.gh, no switch without one.
  *" -c [ -x /opt/tehas/forge/cli-switch "*) exit "$(cat "$T/image.gh" 2>/dev/null || echo 3)" ;;
esac
prev=""
for a in "$@"; do
  if [ "$prev" = --cidfile ]; then
    [ ! -e "$a" ] || { echo "docker: container ID file found" >&2; exit 125; }
    cat "$T/cid" >"$a"
    [ ! -e "$T/not-started" ] || { command -p sleep "$(cat "$T/not-started")"; echo "docker: Error response from daemon: failed to create task" >&2; exit 125; }
  fi
  prev=$a
done
case " $* " in
  *"pi-rukas-headless work-lean "*)
    [ -e "$T/container.sh" ] || cp "$T/container-default" "$T/container.sh"
    . "$T/container.sh" ;;
  *" push --dry-run "*)
    [ ! -e "$T/push-hangs" ] || exec "$(command -pv sleep)" 300
    [ ! -e "$T/push-slow" ] || slow
    [ ! -e "$T/push-log-shut" ] || "$(command -pv chmod)" 000 /proc/self/fd/2
    [ "${PUSH_RC:-0}" != 125 ] || { echo "docker: Error response from daemon: failed to create task" >&2; exit 125; }
    [ "${PUSH_RC:-0}" = 0 ] || { printf '%s\n' "${PUSH_SAYS:-fatal: could not read from remote repository}" >&2; exit "$PUSH_RC"; } ;;
  *" --entrypoint bash "*)
    [ ! -e "$T/install-slow" ] || slow
    [ -z "${INSTALL_SAYS:-}" ] || echo "$INSTALL_SAYS" >&2
    exit "${INSTALL_RC:-0}" ;;
  " rm -f "*)
    [ ! -e "$T/rm-slow" ] || slow
    [ ! -e "$T/rm-fails" ] || { echo "cannot remove container" >&2; exit 1; }
    [ ! -e "$T/containers" ] || { sed -i "/^$3\$/d" "$T/containers"; echo "$3"; } ;;
  " stop "*)
    [ ! -e "$T/stop-hangs" ] || exec "$(command -pv sleep)" 300
    kill "$(cat "$T/sleeper.pid" 2>/dev/null)" 2>/dev/null ;;
  " kill "*)
    [ ! -e "$T/kill-hangs" ] || exec "$(command -pv sleep)" 30
    kill "$(cat "$T/sleeper.pid" 2>/dev/null)" 2>/dev/null ;;
  " pause "* | " unpause "*) printf "%s\n" "$1" >>"$T/calls/docker.freeze" ;;
esac"#;

/// What docker_hangs puts before DOCKER: the run of the container is a client
/// that ignores TERM and never ends while `$T/client-hangs` names a sleep.
const DOCKER_HANGS: &str = r#"nap=$(cat "$T/client-hangs" 2>/dev/null)
case "$*" in
  *"pi-rukas-headless work-lean "*)
    [ -z "$nap" ] || { echo "$$" >"$T/client-hangs.pid"; trap '' TERM; exec "$nap" 300; } ;;
esac
"#;

/// The container of a cycle that named none: one NDJSON line of its log, so
/// the stream is not the empty one of a container that never came up, and no
/// result: as a lean run that ended before its runner wrote one, the cycle
/// keeps the ending of a runner that said nothing about the issue. A lean run
/// says its steps in its log, never in a step-started line; a case that wants
/// a step names one itself.
const CONTAINER_DEFAULT: &str = r#"nap=$(command -pv sleep)
progress() { printf "%s\n" "$1" >&2; }
progress '{"v":1,"kind":"log","message":"cycle"}'
exit 0
"#;

/// The head of a container a case names: `says <status> [cap]` writes the
/// result to standard output, `says2 <status> <cap> <failure>` with a failure
/// too, `progress <line>` one line of the NDJSON. The error file of its log
/// goes first, so a case reads only what its own run wrote there.
const CONTAINER_HEAD: &str = r#"nap=$(command -pv sleep)
c=$T/home/tehas/logs; b=7; rm -f "$c"/work-$b-*.jsonl.err
says2() { echo "{\"schemaVersion\":5,\"buildCommit\":null,\"exitCode\":10,\"issues\":[{\"issue\":7,\"status\":\"$1\",\"cap\":\"${2:-}\",\"failedStep\":\"develop\",\"branch\":\"feature/issue-7-x\",\"steps\":[{\"step\":\"explore\"},{\"step\":\"develop\"}],\"usage\":{\"input\":5,\"output\":2,\"cacheRead\":1,\"turns\":3,\"dispatches\":2,\"byRole\":{}},\"failure\":${3:-null},\"exitCode\":10}]}"; }
says() { says2 "$1" "${2:-}"; }
progress() { printf "%s\n" "$1" >&2; }
looked() { rm -f "$live"; for _ in $(seq 2400); do [ ! -s "$live" ] || return 0; "$nap" 0.05; done; }
"#;

/// The runner's machine-readable flag, named once.
const JSON_FLAG: &str = "--json";

/// The stub curl: it hands out `fx/net/<address, with _ for
/// every other character>`; `<name>.rc` is an exit status to fail with. The
/// header given on standard input goes to `calls/curl-headers`, a config file
/// of a model request to `calls/curl-config`.
const CURL: &str = r#"out="" url="" max=0 header=0 conf=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out=$2; shift ;;
    --max-filesize) max=$2; shift ;;
    -H) header=1; shift ;;
    -K) conf=$2; shift ;;
    https://*) url=$1 ;;
  esac
  shift
done
case "$conf" in
  /proc/*/fd/*) cat "$conf" >>"$T/calls/curl-config" ;;
  -) cat >>"$T/calls/curl-config" ;;
esac
key=$(printf %s "$url" | tr -c "A-Za-z0-9" _)
[ "$header" = 1 ] && { printf "%s " "$url"; cat; } >>"$T/calls/curl-headers"
[ -f "$T/fx/net/$key.rc" ] && exit "$(cat "$T/fx/net/$key.rc")"
[ -f "$T/fx/net/$key" ] || exit 22
[ -n "$out" ] || { cat "$T/fx/net/$key"; exit 0; }
[ "$(stat -c %s "$T/fx/net/$key")" -le "$max" ] || exit 63
cp "$T/fx/net/$key" "$out"
printf application/octet-stream
exit 0"#;

/// The checkout of this source: lib/ comes from it.
pub fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

mod strict;

/// The programs of the workspace tehas work runs besides tehas-cycle.
struct Programs {
    store: PathBuf,
    console: PathBuf,
    attach: PathBuf,
}

/// The store, the console and the attachment checker of this build: above the
/// harness when the workspace built them, built once here otherwise.
fn programs() -> Programs {
    fn above(name: &str) -> Option<PathBuf> {
        let exe = std::env::current_exe().unwrap();
        exe.ancestors()
            .skip(1)
            .map(|dir| dir.join(name))
            .find(|p| p.is_file())
    }
    fn found() -> Option<Programs> {
        Some(Programs {
            store: above("store")?,
            console: above("console")?,
            attach: above("attach")?,
        })
    }
    if let Some(p) = found() {
        return p;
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
            .args(["-p", "store", "-p", "console", "-p", "attach"])
            .args((!cfg!(debug_assertions)).then_some("--release"))
            .output()
            .expect("cargo");
        assert!(
            out.status.success(),
            "the programs did not build: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    });
    found().expect("the programs of this build are above the test binary")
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

/// The user id of this process, as `id -u` says it.
fn euid() -> String {
    let out = Command::new("id").arg("-u").output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The end of one run: its exit status and what it printed, both streams.
#[derive(Debug)]
pub struct Run {
    pub rc: i32,
    pub out: String,
}

/// The issue site the attachment checker reads #7 through on an instance
/// the adapter host serves: the ports' fake behind served sockets, as the
/// laws of the served read drive it (console/attach, laws from #5262). A
/// law records the issue with `issue_is`; every later run then asks the
/// site where the checker reads the issue for its images. Until one does,
/// nothing is served and the checker answers its callers as on a host
/// without the adapter host.
struct Site {
    /// What the site holds of #7. The served host of a run answers from a
    /// clone of it, so the world can go on holding the issue for the next
    /// law and the next run.
    world: FakeWorld,
    /// The served hosts alive for this test: each holds its socket directory
    /// open until the test ends.
    served: RefCell<Vec<Served>>,
    /// Whether a law recorded an issue: the switch of the served branch.
    on: Cell<bool>,
    /// Calls the served site answers with a fault, as the laws of the
    /// served read fault the fake (console/attach, the `Faulty` wrapper).
    faults: RefCell<Vec<(tehas_ports::fake::Op, tehas_ports::fake::Fault)>>,
    /// What the laws taught to `net` and `net_rc`, in the order they were
    /// taught: a link with its bytes, or a link whose fetch ends with the
    /// host's word. The served fetch answers over the sockets now, not the
    /// curl stub, so the teaching seeds the fake's store as well (see
    /// `seed_store_files`).
    net: RefCell<Vec<(String, Option<Vec<u8>>)>>,
    /// Whether the served site refuses a call that brings no token, and a
    /// write whose token's row may not make it (`Strict`).
    strict: Cell<bool>,
    /// The faulty site of every run this world's served branch stood: the
    /// socket-observing laws read their cap ladders and asked logs back
    /// from here.
    built: RefCell<Vec<Arc<Faulty<FakeSite>>>>,
}

impl Site {
    fn new() -> Site {
        Site {
            world: FakeWorld::new(),
            served: RefCell::new(vec![]),
            on: Cell::new(false),
            faults: RefCell::new(vec![]),
            net: RefCell::new(vec![]),
            strict: Cell::new(false),
            built: RefCell::new(vec![]),
        }
    }
}

/// What one `serve` binds: the served sockets, the fake world they answer
/// from, and the faulty site in front of that world. Held by an `Arc` so
/// the sockets stay open as long as any view of the stand holds one.
struct Keep {
    world: FakeWorld,
    site: Arc<Faulty<FakeSite>>,
    served: Served,
}

/// The served path of a test, as the plan record for the lane names it:
/// the fake world a run's port calls are answered from, and the faulty
/// site in front of it, for arming faults and reading the asked log. The
/// harness's World keeps a view of its own, so the sockets live for the
/// whole test even when the case drops this one.
pub struct Stand {
    /// What the served site answers from.
    pub world: FakeWorld,
    /// The faulty site behind the sockets.
    pub site: Arc<Faulty<FakeSite>>,
    _keep: Arc<Keep>,
}

#[allow(dead_code)] // each test file uses a part of this module
/// One host with issue #7 of acme/widget, as work_lib.sh leaves it.
pub struct World {
    t: TestDir,
    /// `~/tehas` of the host.
    pub home: PathBuf,
    /// The fixtures of gh and curl.
    pub fx: PathBuf,
    /// The tree of the script, with the console stub and tehas-cycle in
    /// `libexec/` and lib/ beside it.
    pub tree: PathBuf,
    /// The product repository.
    pub upstream: PathBuf,
    /// The host's checkout of it.
    pub checkout: PathBuf,
    /// The workspace of #7 on the host.
    pub ws: PathBuf,
    /// The path every cycle has its workspace at inside its container.
    pub inside: PathBuf,
    /// The runner's runs of #7.
    pub runs: PathBuf,
    /// The cycle's own state on the host, `<ws>.state`.
    pub state: PathBuf,
    /// The host's directory of the code index.
    pub hostindex: PathBuf,
    /// The attachments of the cycle, `<ws>.images`.
    pub imgs: PathBuf,
    /// The manifest of a start, as the host keeps it.
    pub kept: PathBuf,
    pub live: PathBuf,
    pub cid_file: PathBuf,
    pub oom_file: PathBuf,
    pub forks_file: PathBuf,
    pub result_file: PathBuf,
    pub progress_file: PathBuf,
    /// The id of the container of the slice: `a` 64 times.
    pub cid: String,
    /// The sandbox image of this account.
    pub image: String,
    bash: String,
    console: PathBuf,
    env: RefCell<Vec<(String, String)>>,
    always: RefCell<Vec<(String, String)>>,
    instance_on: Cell<bool>,
    /// Set by the closed door: every approval the case puts on record then
    /// names driver classic in its input, so the case meets the refusal of
    /// a record that names the old driver.
    classic_pin: Cell<bool>,
    /// Set when a case leaves the driver unnamed in the instance file: the
    /// load gives the setting its rule default, and a record that names no
    /// driver follows it.
    no_driver_line: Cell<bool>,
    record: RefCell<Value>,
    site: Site,
    /// The served path, once a law calls serve: the sockets, the fake
    /// world behind them and the faulty site in front of that.
    serving: RefCell<Option<Arc<Keep>>>,
}

#[allow(dead_code)] // each test file uses a part of this module
impl World {
    /// The two roads of the site's own file store, as these laws name
    /// them: a link of one is a file the site holds and lists as its own,
    /// a link of any other site is not the site's. The fake takes the
    /// names from the caller, the ports keep no supplier name of their
    /// own.
    pub const SITE_STORES: &'static [&'static str] = &[
        "https://github.com/user-attachments/",
        "https://user-images.githubusercontent.com/",
    ];

    pub fn new(name: &str) -> World {
        World::at(TestDir::new(&format!("work-{name}")))
    }

    /// A world under a short folder of its own, `TestDir::short`, not under
    /// `$TMPDIR`: for a law that serves the cycle's forge.sock, whose path
    /// under the home must fit the 107 bytes a socket binds at whatever
    /// `$TMPDIR` is.
    pub fn short() -> World {
        World::at(TestDir::short())
    }

    fn at(t: TestDir) -> World {
        let home = t.join("home/tehas");
        let tree = t.join("tree");
        for d in ["bin", "calls", "deny", "tmp", "fx/net", "tree/libexec"] {
            fs::create_dir_all(t.join(d)).unwrap();
        }
        fs::create_dir_all(&home).unwrap();
        std::os::unix::fs::symlink(root().join("lib"), tree.join("lib")).unwrap();
        let p = programs();
        link_exe(&p.store, t.join("store-bin")).unwrap();
        link_exe(&p.attach, t.join("attach-bin")).unwrap();
        link_exe(&p.console, t.join("console-bin")).unwrap();
        let ws = home.join("work/widget-7");
        let mut state = ws.clone().into_os_string();
        state.push(".state");
        let mut imgs = ws.clone().into_os_string();
        imgs.push(".images");
        let cycles = Home::new(&home).cycles_dir();
        let w = World {
            fx: t.join("fx"),
            upstream: t.join("git/acme/widget"),
            checkout: home.join("repos/widget"),
            inside: home.join("work/widget"),
            runs: t.join("home/.pi/agent/ensemble-runs/issue-7"),
            state: PathBuf::from(state),
            imgs: PathBuf::from(imgs),
            hostindex: Home::new(&home).state(State::CodeIndex),
            kept: cycles.join("7.manifest.json"),
            live: Home::new(&home).live_dir(),
            cid_file: cycles.join("7.cid"),
            oom_file: cycles.join("7.oom"),
            forks_file: cycles.join("7.forks"),
            result_file: cycles.join("7.result.json"),
            progress_file: cycles.join("7.progress.json"),
            cid: slice_id('a'),
            image: format!("tehas/pi-rukas:uid{}", euid()),
            ws,
            home,
            tree,
            bash: which("bash"),
            console: t.join("console-bin"),
            t,
            env: RefCell::new(vec![]),
            always: RefCell::new(vec![]),
            instance_on: Cell::new(false),
            classic_pin: Cell::new(false),
            no_driver_line: Cell::new(false),
            record: RefCell::new(Value::Null),
            site: Site::new(),
            serving: RefCell::new(None),
        };
        for name in tehas_core::testing::DENIED {
            write_exe(
                w.t.join("deny").join(name),
                format!(
                    "#!{}\necho \"{name} $*\" >>\"$T/denied\"\necho \"no stub stands in for {name}\" >&2\nexit 97\n",
                    w.bash
                ),
            )
            .unwrap();
        }
        w.stub("nproc", "echo 16");
        w.env_always("TEHAS_WATCH_TICK", "0.1");
        w.env_always("TEHAS_CONSOLE_CMD", &w.console.to_string_lossy());
        let libexec = w.tree.join("libexec");
        w.fs("now.step.jq", NOW_STEP_JQ);
        w.fs("now.text.jq", NOW_TEXT_JQ);
        w.stub_at(&libexec.join("console"), "console", CONSOLE);
        w.stub_at(&libexec.join("tehas-cycle"), "tehas-cycle", CLOCK);
        w.env_always(
            "TEHAS_WATCH_CLOCK",
            &libexec.join("tehas-cycle").to_string_lossy(),
        );
        link_exe(
            env!("CARGO_BIN_EXE_tehas-cycle"),
            libexec.join("tehas-cycle.real"),
        )
        .unwrap();
        // The renewer of the cycle's token, which tehas work starts from its home.
        fs::create_dir_all(w.home.join("libexec")).unwrap();
        write_exe(
            w.home.join("libexec/tehas-cycle"),
            // Written whole, then put in place: a reader sees all of it or
            // none.
            format!(
                "#!{}\nprintf '%s\\n' \"$*\" >\"$T/renew.calls.$$\" && mv \"$T/renew.calls.$$\" \"$T/renew.calls\"\n",
                w.bash
            ),
        )
        .unwrap();
        // tehas work as bin/tehas runs it: through `console run`, with the
        // directory of the program as libexec.
        write_exe(
            libexec.join("work"),
            format!(
                "#!{}\nexec \"{}\" run \"$(cd \"${{0%/*}}\" && pwd)\" \"$EUID\" \"$BASH\" tehas work \"$@\"\n",
                w.bash,
                w.console.display()
            ),
        )
        .unwrap();
        // The product names its gate in .pi/verify-cmd, a tracked file of its
        // one commit; the checkout's worktree holds an untracked file of its
        // own, which decides nothing.
        fs::create_dir_all(w.upstream.join(".pi")).unwrap();
        git(&["init", "-q", "-b", "main"], &w.upstream);
        fs::write(w.upstream.join(".pi/verify-cmd"), "scripts/verify.sh\n").unwrap();
        git(&["add", "-f", "--", ".pi/verify-cmd"], &w.upstream);
        w.commit_upstream("first", None);
        let out = tehas_core::testing::git()
            .args(["clone", "-q"])
            .arg(&w.upstream)
            .arg(&w.checkout)
            .env("EMAIL", EMAIL)
            .output()
            .unwrap();
        assert!(out.status.success(), "git clone: {out:?}");
        fs::write(w.checkout.join("one.txt"), "placeholder\n").unwrap();
        w.docker_stub("");
        w.fs("container-default", CONTAINER_DEFAULT);
        w.fs(
            "home/.gitconfig",
            "[user]\n\tname = Test Bot\n\temail = bot@example.com\n",
        );
        w.caps_good();
        w.fs(
            "home/.pi/agent/settings.json",
            "{\"retry\":{\"maxRetries\":10,\"baseDelayMs\":5000,\"maxAgentDelayMs\":120000,\"provider\":{\"timeoutMs\":600000,\"maxRetries\":8,\"maxRetryDelayMs\":60000}}}\n",
        );
        w.fs("home/.pi/agent/models.json", "{\"providers\":{}}\n");
        w.stub("systemctl", r#"cat "$T/slice.show""#);
        w.stub("journalctl", r#"cat "$T/kernel.log""#);
        w.slice_good();
        let mut first: Vec<&str> = MINIMAL.to_vec();
        first.push("PI_ENSEMBLE_HOST_ALIASES=models:192.0.2.9");
        w.instance(&first);
        w.env_ok();
        w.store_home();
        w
    }

    /// The scratch root, `$T` of the stubs.
    pub fn t(&self) -> &Path {
        &self.t
    }

    /// A path under the scratch root.
    pub fn path(&self, rel: &str) -> PathBuf {
        self.t.join(rel)
    }

    /// The program the cases run as `$work`: tehas work as bin/tehas runs it.
    pub fn work_cmd(&self) -> PathBuf {
        self.tree.join("libexec/work")
    }

    /// The mounts of a cycle given nothing of the issue, as the shell tests
    /// list them: one `<host>:<container>[:ro]` per line.
    pub fn mounts_off(&self) -> String {
        let (ws, state) = (self.ws.display(), self.state.display());
        let token = Home::new(&self.home).token_dir(TokenDir::Cycle);
        let token = token.display();
        let pi = self.t.join("home/.pi/agent");
        let pi = pi.display();
        format!(
            "{ws}:{inside}
{runs}:/home/vscode/.pi/agent/ensemble-runs
{state}/cache:/home/vscode/.tehas-cache
{state}/memory:/home/vscode/.vipune
{state}/sessions:/home/vscode/.pi/agent/sessions
{pi}/mcp.json:/home/vscode/.pi/agent/mcp.json:ro
{state}/models.json:/home/vscode/.pi/agent/models.json:ro
{pi}/settings.json:/home/vscode/.pi/agent/settings.json:ro
{token}:/run/tehas/adapter:ro
{state}/forge:/run/tehas/forge:ro
{state}/relay:/run/tehas/relay",
            inside = self.inside.display(),
            runs = self.runs.display(),
        )
    }

    // --- Files and stubs --------------------------------------------------

    /// A file under the scratch root, with these bytes.
    pub fn fs(&self, rel: &str, text: impl AsRef<[u8]>) {
        let p = self.t.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    /// A file under the scratch root that is there, empty.
    pub fn touch(&self, rel: &str) {
        self.fs(rel, "");
    }

    /// A file under the scratch root, taken away.
    pub fn rm(&self, rel: &str) {
        let p = self.t.join(rel);
        if p.is_dir() && !p.is_symlink() {
            let _ = fs::remove_dir_all(p);
        } else {
            let _ = fs::remove_file(p);
        }
    }

    /// What a file under the scratch root holds, "" for none.
    pub fn read(&self, rel: &str) -> String {
        fs::read_to_string(self.t.join(rel)).unwrap_or_default()
    }

    /// A file under the home, with these bytes.
    pub fn home_file(&self, rel: impl AsRef<Path>, text: impl AsRef<[u8]>) {
        let p = self.home.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    /// A fixture under `fx/`.
    pub fn fx(&self, rel: &str, text: impl AsRef<[u8]>) {
        self.fs(&format!("fx/{rel}"), text);
    }

    /// A stub program on the PATH of a run, recording its arguments in
    /// `calls/<name>` before its body runs. A body that starts with `#!` is
    /// the whole program.
    pub fn stub(&self, name: &str, body: &str) {
        self.stub_at(&self.t.join("bin").join(name), name, body);
    }

    fn stub_at(&self, path: &Path, name: &str, body: &str) {
        let text = if body.starts_with("#!") {
            body.to_string()
        } else {
            format!(
                "#!{}\nprintf '%s\\n' \"$*\" >>\"$T/calls/{name}\"\n{body}\n",
                self.bash
            )
        };
        write_exe(path, text).unwrap();
    }

    /// The stub curl: it hands out what `net` wrote. A served law that
    /// fetches the files an issue links stands its own fetch on this stub;
    /// the code host itself is answered by the fake, never by a stub.
    pub fn stub_curl(&self) {
        self.stub("curl", CURL);
    }

    /// Something GitHub would hand out at `url`: the curl stub keeps it for
    /// the roads that still run curl, and the fake's store holds it under
    /// the link for the served fetch that crosses the sockets.
    pub fn net(&self, url: &str, bytes: impl AsRef<[u8]>) {
        let bytes = bytes.as_ref().to_vec();
        self.fx(&format!("net/{}", net_key(url)), bytes.clone());
        self.site
            .net
            .borrow_mut()
            .push((url.to_string(), Some(bytes)));
    }

    /// The fetch of `url` ends with `rc`: the curl stub says the rc, and
    /// the served fetch of the link ends with the host's word.
    pub fn net_rc(&self, url: &str, rc: i32) {
        self.fx(&format!("net/{}.rc", net_key(url)), format!("{rc}\n"));
        self.site.net.borrow_mut().push((url.to_string(), None));
    }

    /// The stub docker, with `before` ahead of its ordinary body.
    fn docker_stub(&self, before: &str) {
        self.stub(DOCKER_BIN, &format!("{before}{DOCKER}"));
    }

    /// The same docker, but the run of the cycle's container, the one given a
    /// --cidfile, ends only once `file` is there, at most 20 seconds on. A
    /// console that must end on its own, before the end of the cycle stops it,
    /// makes the file.
    pub fn docker_runs_until(&self, file: &Path) {
        self.docker_stub(&format!(
            "case \" $* \" in \" run \"*\" --cidfile \"*) i=0; while [ ! -e '{}' ] && [ $i -lt 400 ]; do sleep 0.05; i=$((i + 1)); done ;; esac\n",
            file.display()
        ));
    }

    /// The same docker, but the run of the container is a client that never
    /// ends and ignores TERM, as the attached `docker run` of a wedged dockerd
    /// is. Every other verb answers as before.
    pub fn docker_hangs(&self) {
        self.fs("client-hangs", format!("{}\n", which("sleep")));
        self.docker_stub(DOCKER_HANGS);
    }

    /// What the container of the cycle does: a bash body after the helpers
    /// `says`, `says2`, `progress` and `looked`. "" is one line of progress and an
    /// end. `looked` waits until the watch has written the list of the running
    /// cycles anew, two minutes at most. The watch writes it once before its first
    /// look and then in each look, after it has read the container's counts:
    /// `looked; looked` waits for a look.
    pub fn container(&self, body: &str) {
        let body = if body.is_empty() {
            "progress cycle; exit 0"
        } else {
            body
        };
        let live = self.live.join("running.json");
        self.fs(
            "container.sh",
            format!("live='{}'\n{CONTAINER_HEAD}{body}\n", live.display()),
        );
    }

    /// Makes the container go on, after what it does already, until the console
    /// has kept `step`, thirty seconds at most. The console is a process of its
    /// own and nothing else waits for it: a container that ends at once can be
    /// gone before a busy machine has started it.
    pub fn container_waits_for_step(&self, step: &str) {
        let file = self.path("container.sh");
        let body = fs::read_to_string(&file).unwrap();
        let now = Home::new(&self.home).live_console_now(7);
        self.fs(
            "container.sh",
            format!(
                r#"{body}i=0
until [ "$(command -p head -n 1 '{}' 2>/dev/null)" = '{step}' ] || [ "$i" -ge 600 ]; do
  command -p sleep 0.05
  i=$((i + 1))
done
"#,
                now.display()
            ),
        );
    }

    /// The answer to --capabilities of a runner at `version`, with the verbs
    /// and features given as JSON text, on the contracts the tests read.
    fn caps_at(&self, version: &str, verbs: &str, features: &str) {
        let verbs: Value = serde_json::from_str(verbs).unwrap();
        let features: Value = serde_json::from_str(features).unwrap();
        let mut inputs: Vec<Value> = ["SANDBOX_MODE", "WORKSPACE_ROOT"]
            .iter()
            .map(|n| json!({"name": format!("PI_ENSEMBLE_{n}"), "scope": "sandbox"}))
            .collect();
        inputs.extend(
            [
                "MAX_WORKSTREAMS",
                "VERIFY_TIMEOUT_MS",
                "INTEGRATION_VERIFY_TIMEOUT_MS",
                "VERIFY_SUITE_TIMEOUT_MS",
                "SUBAGENT_MODEL",
                "SUBAGENT_PROVIDER",
                "MODEL_<ROLE>",
                "PROVIDER_<ROLE>",
                "EXTRA_IMAGE_DIRS",
                "COMMENT_RETENTION",
                "HANDOFF_CHANNEL",
                "HANDOFF_TIMEOUT_MS",
                "CYCLE_DEADLINE",
                "VERIFY_CONCURRENCY",
                "SPAWN_TIMEOUT_MS",
                "LEAN_DIRECT_LAND",
                "LEAN_MERGE",
            ]
            .iter()
            .map(|n| json!({"name": format!("PI_ENSEMBLE_{n}"), "scope": "cycle"})),
        );
        inputs.push(json!({"name": "PI_ENSEMBLE_SUBAGENT_MODE", "scope": "internal"}));
        self.set_caps(&json!({
            "schemaVersion": 3, "version": version, "commit": null,
            "contracts": {"exitCodes": {"version": 2}, "resultSchema": {"version": 5},
                "ndjson": {"version": 1, "stable": {"version": 1}}},
            "verbs": verbs,
            "inputs": inputs,
            "features": features
        }));
    }

    /// What a runner at pi-rukas 2.2.0 answers to --capabilities, cut to what
    /// the tests use: the lean verb with its flags, the old
    /// verb still listed beside it for the reader, and the lean feature
    /// names beside the old ones.
    pub fn caps_good(&self) {
        self.caps_at(
            "2.2.0",
            &format!(
                r#"{{"work-lean": {{"flags": ["{JSON_FLAG}", "--base", "--merge", "--spec-intake",
                    "--verify-full", "--verify-test", "--verify-roster", "--test-dir",
                    "--test-glob", "--timeout", "--unprepared"]}},
                  "work-classic": {{"flags": ["--restart", "--continue-pr", "{JSON_FLAG}", "--timeout"]}}}}"#
            ),
            r#"{"resultFromMemory": true, "cycleDeadline": true, "handoffChannel": true,
                "restartClearsAttention": true, "workLeanResultSchema": 5,
                "leanDeadline": true, "leanHandoffHost": true}"#,
        );
    }

    /// The answer of an image that knows nothing of lean: the old verb
    /// alone, on a version before the lean floor.
    pub fn caps_classic(&self) {
        self.caps_at(
            "0.12.80",
            &format!(
                r#"{{"work-classic": {{"flags": ["--restart", "{JSON_FLAG}", "--timeout"]}}}}"#
            ),
            r#"{"resultFromMemory": true, "cycleDeadline": true,
                "handoffChannel": true, "restartClearsAttention": true}"#,
        );
    }

    /// The runner's answer to --capabilities.
    pub fn caps(&self) -> Value {
        serde_json::from_str(&self.read("caps.json")).unwrap_or(Value::Null)
    }

    /// The runner answers --capabilities with this.
    pub fn set_caps(&self, v: &Value) {
        self.fs("caps.json", format!("{v}\n"));
    }

    /// The runner's answer, changed.
    pub fn caps_edit(&self, change: impl FnOnce(&mut Value)) {
        let mut v = self.caps();
        change(&mut v);
        self.set_caps(&v);
    }

    /// The product with a lockfile, for which a start runs an install in the sandbox.
    pub fn lockfile(&self) {
        fs::create_dir_all(self.upstream.join("extension")).unwrap();
        fs::write(self.upstream.join("extension/bun.lock"), "{}\n").unwrap();
        git_out(&self.upstream, &["add", "-f", "--", "extension/bun.lock"]);
        commit(&self.upstream, "lock", None);
        let from = self.upstream.to_string_lossy();
        let main = "+refs/heads/main:refs/remotes/origin/main";
        git_out(&self.checkout, &["fetch", "-q", &from, main]);
    }

    /// The flag a runner that can continue a pull request adds to the verb.
    pub fn caps_continue(&self) {
        self.caps_edit(|v| {
            v["verbs"]["work-lean"]["flags"]
                .as_array_mut()
                .unwrap()
                .push(json!("--continue-pr"))
        });
    }

    /// What the sandbox image says about its own pi-rukas: `<commit>|<reads>`.
    /// "none" is an image that carries no label.
    pub fn reads_image(&self, reads: &str) {
        self.rm("image.label");
        if reads != "none" {
            self.fs("image.label", format!("{}|{reads}\n", img_commit()));
        }
    }

    // --- The slice ---------------------------------------------------------

    /// A host with the root step done: the slice loaded from its file with
    /// 8 GiB, so a container's ceiling is 2048m, Docker on the systemd driver
    /// and cgroup v2, and nothing in the slice.
    pub fn slice_good(&self) {
        self.fs(
            "slice.show",
            "FragmentPath=/etc/systemd/system/tehas.slice\nActiveState=active\nMemoryMax=8589934592\n",
        );
        self.fs("docker.info", "systemd 2\n");
        self.fs("cid", format!("{}\n", self.cid));
        self.slice_state("0.00", "");
    }

    /// The scratch cgroup tree, again: the controllers and the slice's
    /// pressure, full and some averages over 60 seconds ("" is 0.00).
    pub fn slice_state(&self, full: &str, some: &str) {
        let some = if some.is_empty() { "0.00" } else { some };
        self.rm("cgroup");
        self.fs(
            "cgroup/cgroup.controllers",
            "cpuset cpu io memory hugetlb pids rdma misc\n",
        );
        self.fs(
            "cgroup/tehas.slice/memory.pressure",
            format!(
                "some avg10=0.00 avg60={some} avg300=0.00 total=0\nfull avg10=0.00 avg60={full} avg300=0.00 total=0\n"
            ),
        );
    }

    /// A container of the slice: its anonymous and slab bytes, its
    /// memory.low and its count of OOM kills.
    pub fn slice_child(&self, id: &str, anon: u64, slab: u64, low: &str, oom_kill: u64) {
        let dir = format!("cgroup/tehas.slice/docker-{id}.scope");
        self.fs(
            &format!("{dir}/memory.stat"),
            format!(
                "anon {anon}\nfile 0\nkernel {slab}\nkernel_stack 0\nshmem 0\nslab_reclaimable {slab}\nslab_unreclaimable 0\n"
            ),
        );
        self.fs(&format!("{dir}/memory.low"), format!("{low}\n"));
        self.fs(
            &format!("{dir}/memory.events"),
            format!("low 0\nhigh 0\nmax 0\noom 0\noom_kill {oom_kill}\noom_group_kill 0\n"),
        );
    }

    // --- The instance and the environment ----------------------------------

    /// instance.env, as given, and the factory as its GitHub App unless the
    /// login is kept already (t_instance). The driver of the runs is written
    /// in too: the load gives a setting its default when the instance names
    /// none, whatever the environment holds, so the file is where a run's
    /// driver is truly said.
    pub fn instance(&self, lines: &[&str]) {
        let dir = self.t.join("instance");
        fs::create_dir_all(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let kept: Vec<&str> = lines
            .iter()
            .copied()
            .filter(|l| !l.starts_with("TEHAS_DRIVER="))
            .collect();
        let mut text = kept.join("\n");
        if let Some(line) = self.driver_line() {
            if !kept.is_empty() {
                text.push('\n');
            }
            text.push_str(&line);
            text.push('\n');
        }
        fs::write(dir.join("instance.env"), text).unwrap();
        self.instance_on.set(true);
        if !Home::new(&self.home).state(State::BotLogin).exists() {
            self.app_world("tehas-bot");
        }
    }

    /// The minimal instance and these settings after it.
    pub fn minimal(&self, more: &[&str]) {
        let mut all: Vec<&str> = MINIMAL.to_vec();
        all.extend_from_slice(more);
        self.instance(&all);
    }

    /// The factory as the GitHub App `<slug>[bot]`, with its tokens.
    pub fn app_world(&self, slug: &str) {
        let until = tehas_core::time::now() + 86400;
        let home = Home::new(&self.home);
        for (dir, token) in [
            (TokenDir::App, "app"),
            (TokenDir::Cycle, "cycle"),
            (TokenDir::Session, "session"),
            (TokenDir::Lend, "lend"),
        ] {
            let dir = home.token_dir(dir);
            self.home_file(dir.join("user"), "tehas-bot[bot]\n");
            self.home_file(dir.join("token"), format!("ghs_{token}\n"));
            self.home_file(dir.join("token.expires"), format!("{until}\n"));
        }
        self.home_file(home.state(State::BotLogin), format!("{slug}[bot]\n"));
    }

    /// A variable of every later run, as T_ENV+= is. A name given again
    /// replaces its value. Changing the driver changes the instance file too,
    /// which is where the load reads it from.
    pub fn env(&self, k: &str, v: &str) {
        {
            let mut e = self.env.borrow_mut();
            e.retain(|(n, _)| n != k);
            e.push((k.into(), v.into()));
        }
        if k == "TEHAS_DRIVER" {
            self.rewrite_driver();
        }
    }

    /// The driver of the runs, as the instance file states it: the lean
    /// default of the harness. None when the case leaves the driver unnamed
    /// and lets the load's rule default answer.
    fn driver_line(&self) -> Option<String> {
        if self.no_driver_line.get() {
            return None;
        }
        let held = self.env.borrow();
        let word = held
            .iter()
            .find(|(n, _)| n == "TEHAS_DRIVER")
            .map_or("lean", |(_, v)| v.as_str());
        Some(format!("TEHAS_DRIVER={word}"))
    }

    /// The instance file, its driver line replaced by the runs' present one.
    fn rewrite_driver(&self) {
        let file = self.t.join("instance/instance.env");
        let Ok(text) = fs::read_to_string(&file) else {
            return;
        };
        let kept: Vec<&str> = text
            .lines()
            .filter(|l| !l.starts_with("TEHAS_DRIVER="))
            .collect();
        let mut next = kept.join("\n");
        if let Some(line) = self.driver_line() {
            if !kept.is_empty() {
                next.push('\n');
            }
            next.push_str(&line);
            next.push('\n');
        }
        fs::write(&file, next).unwrap();
    }

    /// The instance leaves the driver unnamed: the load gives the setting
    /// its rule default of lean, which is how a record that names no driver
    /// runs the one driver with no environment line at all.
    pub fn instance_default_driver(&self) {
        self.no_driver_line.set(true);
        self.env_unset("TEHAS_DRIVER");
        self.rewrite_driver();
    }

    /// A variable of the runs taken away.
    pub fn env_unset(&self, k: &str) {
        self.env.borrow_mut().retain(|(n, _)| n != k);
    }

    /// The variables of the runs are those of env_ok alone: the cgroup root
    /// and the lean default the harness now runs by.
    pub fn env_ok(&self) {
        let root = self.t.join("cgroup").to_string_lossy().into_owned();
        *self.env.borrow_mut() = vec![
            ("TEHAS_CGROUP_ROOT".into(), root),
            ("TEHAS_DRIVER".into(), "lean".into()),
        ];
        self.rewrite_driver();
    }

    /// The record door, closed since 2.4: an approval of #7 whose record names
    /// the driver that was, and every later approval of the case names it
    /// too. The only start that reads such a record is the refusal, which
    /// says that line and starts nothing. The stub answers the issue
    /// with the body the approval holds the hash of, so the read of the
    /// text holds its words to the record.
    pub fn classic_record(&self) {
        self.classic_pin.set(true);
        if !Home::new(&self.home).state_dir().join("tehas.db").exists() {
            self.store_db();
        }
        self.issue_is("Words.", "", "");
        let at = 1_700_000_000 + self.attempt(7) as i64;
        self.approve(7, "alice", "approved", at, &[]);
        // The dispatcher claims the row off the record before the unit's
        // start reads it: a start follows an approval that has run, and an
        // unused row leaves the driver to the environment.
        self.started(7, &[]);
    }

    /// A variable of every run, whatever env says (T_ENV_ALWAYS).
    pub fn env_always(&self, k: &str, v: &str) {
        let mut e = self.always.borrow_mut();
        e.retain(|(n, _)| n != k);
        e.push((k.into(), v.into()));
    }

    // --- Runs ----------------------------------------------------------------

    /// Teach the fake's store what the laws taught for the curl stub: the
    /// bytes a law wrote under a link stand as the file the site's store
    /// keeps, and a link taught with an rc ends its fetch with the host's
    /// word. The served fetch crosses the console socket now, so the
    /// answer it reads must be the answer the law taught; one place here,
    /// not law by law. Called where a run takes its world: `command` for
    /// the `issue_is` path and `serve_with` for the stood stands.
    fn seed_store_files(&self, fake: &FakeWorld) {
        for (url, bytes) in self.site.net.borrow().iter() {
            match bytes {
                Some(bytes) => {
                    fake.give_store_bytes(url, bytes.clone());
                }
                None => {
                    fake.fail_store_file(url);
                }
            }
        }
    }

    fn command(&self, program: &Path) -> Command {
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
            .env("T_ROOT", root())
            .env("CARGO_TARGET_DIR", self.t.join("target"))
            .env("TEHAS_SETTINGS_CMD", &self.console)
            .env("TEHAS_TEST_STORE_ANSWERS", self.t.join("store-answers"))
            .env("TMPDIR", self.t.join("tmp"))
            // No run asks the machine's resolver: every name of the direct
            // path answers one address at once, and git has a mail address.
            .env(tehas_adapter_api::names::TEST_RESOLVER, RESOLVER)
            .env("EMAIL", EMAIL)
            // The slice check of every run waits long enough for a slow
            // machine; the bound has its laws elsewhere.
            .env("TEHAS_SLICE_WAIT", "120");
        if self.instance_on.get() {
            c.env("TEHAS_INSTANCE_DIR", self.t.join("instance"));
        }
        c.envs(self.env.borrow().iter().map(|(k, v)| (k, v)))
            .envs(self.always.borrow().iter().map(|(k, v)| (k, v)));
        if self.site.on.get() {
            // A site for this run: the attachment checker reads the issue
            // for its images as the tickets port of this fake answers it
            // (the served read of console/attach/src/take.rs).
            let world = self.site.world.clone();
            self.seed_store_files(&world);
            let faults = self.site.faults.borrow().clone();
            let mut faulty = tehas_ports::fake::Faulty::new(FakeSite::new(&world));
            for (op, fault) in faults {
                faulty = faulty.on(op, fault);
            }
            // Every run's site stands behind the faulty wrapper: its
            // record of caps and of asked calls is what the laws that
            // observe the socket read back.
            let faulty = Arc::new(faulty);
            self.site.built.borrow_mut().push(faulty.clone());
            let site: Arc<dyn tehas_ports::Site> = faulty;
            let served = if self.site.strict.get() {
                strict::served(site, "acme/widget", world.project_id())
            } else {
                Served::temp(site)
            }
            .expect("the sockets bind");
            let (name, dir) = served.env();
            let dir = dir.to_path_buf();
            self.site.served.borrow_mut().push(served);
            c.env(name, dir);
            // The adapter joins the features a case named rather than
            // taking their place: a law that names `lean` keeps it.
            let have = self
                .env
                .borrow()
                .iter()
                .chain(self.always.borrow().iter())
                .rev()
                .find(|(k, _)| k == tehas_core::features::TEST_VAR)
                .map(|(_, v)| v.clone());
            let names = match have {
                Some(have) if have.split_whitespace().any(|n| n == "adapter") => have,
                Some(have) => format!("{have} adapter"),
                None => "adapter".to_string(),
            };
            c.env(tehas_core::features::TEST_VAR, names);
        }
        c
    }

    /// `tehas work <words>`, as bin/tehas runs it.
    pub fn work(&self, words: &[&str]) -> Run {
        let mut c = self.command(&self.work_cmd());
        c.args(words);
        run(c)
    }

    /// Mounts with the workspace's name in place of the name that the clone of a start has
    /// until its container is about to run.
    pub fn of_the_clone(&self, mounts: Vec<String>) -> Vec<String> {
        let clone = format!("{}.starting.", self.ws.display());
        let one = |m: String| match m.strip_prefix(&clone).and_then(|r| r.split_once(':')) {
            Some((_, inside)) => format!("{}:{inside}", self.ws.display()),
            None => m,
        };
        mounts.into_iter().map(one).collect()
    }

    /// The real console.
    pub fn console_path(&self) -> &Path {
        &self.console
    }

    /// `tehas work 7`.
    pub fn work7(&self) -> Run {
        self.work(&["7"])
    }

    /// `tehasbot cycle 7` from the unit: the supervisor, the tehas work of
    /// `work7` under it, and its report.
    pub fn cycle7(&self) -> Run {
        self.cycle7_cleaned_by("true")
    }

    /// The same, with the real console that cleans after it.
    pub fn cycle7_cleaned(&self) -> Run {
        self.cycle7_cleaned_by(&self.console.to_string_lossy())
    }

    fn cycle7_cleaned_by(&self, console: &str) -> Run {
        let mut c = self.command(Path::new(env!("CARGO_BIN_EXE_tehas-cycle")));
        c.args(["cycle", "7", "--work"])
            .arg(self.work_cmd())
            .args(["--status-cmd", "true", "--console", console])
            .env("TEHAS_REPO", "acme/widget")
            .env("TEHAS_ALLOWED_LABELERS", "alice")
            .env("TEHAS_WORK_DIR", &self.inside)
            .env("TEHAS_ANALYTICS", "off")
            .env("TEHAS_CYCLE_RETRY_WAIT", "0")
            .env("TEHAS_CYCLE_FROM", "unit");
        run(c)
    }

    /// `tehasbot push-probe`, as the unit the poll starts runs it.
    pub fn push_probe_cmd(&self, words: &[&str]) -> Command {
        let mut c = self.command(&self.console);
        c.args(["run", &self.tree.join("libexec").to_string_lossy(), &euid()])
            .args([&self.bash, "tehasbot", "push-probe"])
            .args(words)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        c
    }

    pub fn push_probe(&self) -> Run {
        run(self.push_probe_cmd(&[]))
    }

    /// The site's #7 carries these marks from here on.
    pub fn marked(&self, marks: &[tehas_ports::State]) {
        self.site.world.clone().ticket(7, |mut t| {
            for m in marks {
                t = t.mark(tehas_ports::Mark::State(*m));
            }
            t
        });
    }

    /// The site holds the bot's open pull request 50 of `branch`, which
    /// closes #7 and is being refreshed.
    pub fn refreshing_50(&self, branch: &str) {
        self.site.world.clone().change(50, branch, |c| {
            c.body("Fixes #7")
                .mark(tehas_ports::Mark::State(tehas_ports::State::Refreshing))
        });
    }

    /// A bash snippet in the environment of a run (t_run).
    pub fn sh(&self, snippet: &str) -> Run {
        let mut c = self.command(Path::new(&self.bash));
        c.args(["-c", snippet]);
        run(c)
    }

    /// What a stub was called with, one call per line.
    pub fn calls(&self, name: &str) -> String {
        self.read(&format!("calls/{name}"))
    }

    /// The runs take the operator's ports rather than the gh on the PATH:
    /// the harness sets no stub variable any more (tehas-app/tehas-factory#5222),
    /// and this clear keeps a run whose site is on (issue_is) through the
    /// preflight (tehas-cycle/src/main.rs) even against a case that names the
    /// variable itself, so its writes reach the fake, where `notes` reads
    /// them. It stays until tehas-app/tehas-factory#5522 changes the relay
    /// of the cycle: while a case can still name the variable, only this
    /// clear answers for the site, and the laws that use it prove what the
    /// fake took, the notes it recorded for the run and nothing else.
    pub fn writes_to_site(&self) {
        self.env("TEHAS_TEST_GH_STUB", "");
    }

    /// A person answered: the mark of #7 that waits for one is off.
    pub fn answered(&self) {
        use tehas_ports::{Actor, Caller, Mark, Scope, Site, State};
        let site = tehas_ports::fake::FakeSite::new(&self.site.world);
        let by = Actor::Ours(Scope::Full);
        let mut writes = site.ticket_writes(&by, Caller::new("person")).unwrap();
        let key = self.site.world.key(7);
        writes
            .unmark(&key, &Mark::State(State::NeedsPerson))
            .unwrap();
    }

    /// The served site answers calls of `op` with `fault`, as the laws of
    /// the served read fault the fake (console/attach/src/take_tests.rs):
    /// a law whose stub once refused a read faults the port that answers
    /// that read instead. The faulted code host stands here, not behind an
    /// answering stub: the stub gh that answered such laws left with
    /// tehas-app/tehas-factory#5222, and the roads of the programs
    /// themselves to gh fall under tehas-app/tehas-factory#5522.
    pub fn site_refuses(&self, op: tehas_ports::fake::Op, fault: tehas_ports::fake::Fault) {
        self.site.faults.borrow_mut().push((op, fault));
    }

    /// The served site refuses from now on as GitHub does: a call with no
    /// token, and a write the token's row may not make.
    pub fn site_is_strict(&self) {
        self.site.strict.set(true);
    }

    /// Carry the ready mark on the site's #7 too, with its label event:
    /// where a law's judged read must resolve the label before it weighs
    /// the history (console/src/label.rs, `Credit::Not(Why::LabelGone)`),
    /// a law seeds it here.
    pub fn ready_marked(&self, login: &str) {
        let ready = tehas_core::credit::GrantLabel::Ready.name();
        // The table carries tehas:ready as the approve act, and the judged
        // read asks for that mark. Its event names the login with the id
        // state/accounts records for it: a listed login under another id is
        // doubted, and a doubted account credits nobody.
        let mark = tehas_ports::Mark::Act(tehas_ports::Act::Approve);
        let mut by = tehas_ports::Account::new(
            tehas_ports::Realm::CodeHost,
            tehas_ports::Login::new(login),
            tehas_ports::AccountKind::Person,
        );
        by.id = Some(tehas_ports::AccountId::new(uid(login).to_string()));
        let mut e = tehas_ports::TicketEvent::new(tehas_ports::Happened::Marked(mark.clone()));
        e.by = Some(by);
        e.at = Some(tehas_ports::At::new(1_760_000_000));
        e.event_id = Some(tehas_ports::EventId::new(format!("LE_ready_{login}")));
        e.mark_id = Some(tehas_ports::MarkId::new("LA_act:approve"));
        self.site
            .world
            .clone()
            .ticket(7, |t| t.mark(mark).seeded(e));
        // The pin on record holds the id the fake mints for that name:
        // the judged read refuses a label whose pin names another id.
        self.home_file(
            Home::new(&self.home).state(State::LabelPins),
            format!("{ready}\tLA_act:approve\n"),
        );
    }

    /// The bodies of the notes the site took on issue 7, oldest first: the
    /// comments a start said, recorded as writes of the tickets port on the
    /// fake (console/attach, the served read). A law that used to read a
    /// comment out of the gh calls reads its words here.
    pub fn notes(&self) -> String {
        self.site
            .world
            .wrote()
            .into_iter()
            .filter_map(|w| match w.what {
                tehas_ports::Write::TicketNote {
                    ticket: tehas_ports::TicketKey::Number(n),
                    body: tehas_ports::Body::Text(t),
                    ..
                } if n.get() == 7 => Some(t),
                _ => None,
            })
            .collect::<Vec<String>>()
            .join("\n")
    }

    /// What the site took of the runs, in order.
    pub fn site_wrote(&self) -> Vec<tehas_ports::Write> {
        self.site
            .world
            .wrote()
            .into_iter()
            .map(|w| w.what)
            .collect()
    }

    /// The calls are forgotten.
    pub fn clear_calls(&self) {
        self.rm("calls");
        fs::create_dir_all(self.t.join("calls")).unwrap();
    }

    /// The words of the docker calls whose words hold one line equal to
    /// `line`: of the first such call by the name of its file.
    fn docker_call(&self, lines: &[&str]) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.t.join("calls"))
            .map(|d| {
                d.flatten()
                    .map(|e| e.file_name().to_string_lossy().into_owned())
                    .filter(|n| n.starts_with("docker.args."))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        for n in names {
            let text = self.calls(&n);
            let words: Vec<String> = text.lines().map(String::from).collect();
            if words.iter().any(|w| lines.contains(&w.as_str())) {
                return words;
            }
        }
        vec![]
    }

    /// The words of the docker call that starts the cycle.
    pub fn cycle_args(&self) -> Vec<String> {
        self.docker_call(&["pi-rukas-headless", RUNNER])
    }

    /// The words of the docker call that installs the product before the
    /// cycle: the one whose script starts with set -e.
    pub fn install_args(&self) -> Vec<String> {
        self.docker_call(&["set -e"])
    }

    /// The words of the docker call that checks the push before the cycle:
    /// the one that pushes the preflight refspec, found by what it is, not
    /// by its place. The helper question of the start asks the image with
    /// its own `--entrypoint sh` run (tehas-app/tehas-factory#5087), and
    /// stands before the check; the refspec line belongs to the check alone.
    pub fn preflight_args(&self) -> Vec<String> {
        self.docker_call(&["HEAD:refs/heads/tehas-preflight"])
    }

    /// The values that follow `flag` in the cycle's words, e.g. every -v.
    pub fn after(&self, flag: &str) -> Vec<String> {
        security_of(&self.cycle_args(), flag)
    }

    /// The fault of a sandbox that cannot push, compact, "" for none.
    pub fn push_fault_file(&self) -> String {
        fs::read_to_string(Home::new(&self.home).state(State::PushFault))
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .map(|v| v.to_string())
            .unwrap_or_default()
    }

    /// The three fields of the fault as three lines: whether `at` is the form
    /// a host writes, the account and git's own line; "" for no fault.
    pub fn push_fault_parts(&self) -> String {
        let Ok(text) = fs::read_to_string(Home::new(&self.home).state(State::PushFault)) else {
            return String::new();
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            return String::new();
        };
        let at =
            regex::Regex::new(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}Z$").unwrap();
        let ok = v["at"].as_str().is_some_and(|a| at.is_match(a));
        format!("{ok}\n{}\n{}", text_of(&v["login"]), text_of(&v["line"]))
    }

    /// The account the factory acts as.
    pub fn cycle_account(&self) -> String {
        fs::read_to_string(Home::new(&self.home).state(State::BotLogin))
            .unwrap_or_default()
            .trim_end()
            .to_string()
    }

    /// The store of the runs records each call in `calls/store` and is the
    /// real store, except that it refuses the end of a push fault with `rc`
    /// and `line` (the store's busy line for ""), or takes it for 0.
    pub fn push_fault_store(&self, rc: i32, line: &str) {
        let line = if line.is_empty() {
            "store: busy #7: the database is locked"
        } else {
            line
        };
        let bin = self.home.join("libexec/store");
        let _ = fs::remove_file(&bin);
        self.rm("calls/store");
        let calls = self.t.join("calls/store");
        write_exe(
            &bin,
            format!(
                "#!/usr/bin/env bash\nprintf '%s\\n' \"$*\" >>{}\ncase \" $* \" in *\" --status push-fault \"*)\n  [ {rc} = 0 ] || {{ printf '%s\\n' {} >&2; exit {rc}; }}\nesac\nexec {} \"$@\"\n",
                sh_quote(&calls.to_string_lossy()),
                sh_quote(line),
                sh_quote(&self.t.join("store-bin").to_string_lossy()),
            ),
        )
        .unwrap();
    }

    /// The word of the end of issue `n` on record, read from the database
    /// read-only; "skipped" without sqlite3.
    pub fn push_fault_ended(&self, n: u64) -> String {
        let out = Command::new("sqlite3")
            .args(["-cmd", ".mode list"])
            .arg(Home::new(&self.home).state(State::StoreDb))
            .arg(format!("select status from endings where issue={n};"))
            .stderr(Stdio::null())
            .output();
        match out {
            Err(_) => "skipped".into(),
            Ok(o) => String::from_utf8_lossy(&o.stdout).trim_end().to_string(),
        }
    }

    /// What the store of the runs was asked, one call per line.
    pub fn store_lines(&self) -> String {
        self.calls("store")
    }

    // --- Resets ------------------------------------------------------------

    /// What a case of the shell file left goes before the next: the calls,
    /// the live cycles, the container's body and its sleeper, the logs of #7
    /// and the host's push fault, and a fresh store with no attempt.
    pub fn fresh(&self) {
        self.clear_calls();
        let _ = fs::remove_dir_all(self.live.join("cycles"));
        for f in ["sleeper.pid", "container.sh", "now.wait", "client-hangs"] {
            self.rm(f);
        }
        remove_like(&self.home.join("logs"), "work-7-*");
        let _ = fs::remove_file(Home::new(&self.home).state(State::PushFault));
        self.store_home();
        self.env_unset("TEHAS_CYCLE_ATTEMPT");
    }

    fn images_reset(&self, logs: bool) {
        self.rm("fx");
        self.clear_calls();
        let _ = fs::remove_dir_all(self.home.join("work"));
        if logs {
            let _ = fs::remove_dir_all(self.home.join("logs"));
        }
        let _ = fs::remove_file(&self.kept);
        let _ = fs::remove_file(Home::new(&self.home).state(State::PushFault));
        self.rm("container.sh");
        self.store_home();
        fs::create_dir_all(self.fx.join("net")).unwrap();
        self.slice_good();
        self.reads_image("1");
        self.env_ok();
    }

    /// The instance that gives the cycle the issue's images, these settings
    /// after it, on a host with nothing of a start before.
    pub fn images_on(&self, more: &[&str]) {
        self.images_reset(false);
        let mut all = vec!["TEHAS_WORK_IMAGES=1"];
        all.extend_from_slice(more);
        self.minimal(&all);
    }

    /// The same instance with nothing given to the cycle.
    pub fn images_off(&self) {
        self.images_reset(true);
        self.minimal(&["TEHAS_WORK_IMAGES=0"]);
    }

    // --- GitHub ------------------------------------------------------------

    /// Issue 7 as the site holds it: open, with `body`, the author's
    /// association (OWNER for "") and a title when one is given
    /// ("The issue" otherwise). From now on the runs of this world read
    /// the issue on the site, over the adapter host's sockets.
    pub fn issue_is(&self, body: &str, association: &str, title: &str) {
        let who = if association.is_empty() {
            "OWNER"
        } else {
            association
        };
        let relation = match who {
            "OWNER" => Relation::Owner,
            "MEMBER" => Relation::Member,
            "COLLABORATOR" => Relation::Collaborator,
            _ => Relation::Outside,
        };
        let title = if title.is_empty() { "The issue" } else { title };
        self.site
            .world
            .clone()
            .relation("author", relation)
            .ticket(7, |t| {
                t.title(title)
                    .text(body)
                    .raw(body)
                    .author("author")
                    .listed_of_text(Self::SITE_STORES)
            });
        // The evidence of the installed adapter host: the program every
        // release install leaves in the home's libexec
        // (tehas_core::features::adapter_installed_in).
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        fs::create_dir_all(self.home.join("libexec")).unwrap();
        fs::write(self.home.join("libexec/tehas-adapter"), "").unwrap();
        self.site.on.set(true);
    }

    /// The site's repository is private from here on: its code host says so
    /// to every read of its facts.
    pub fn site_private(&self) {
        self.site.world.clone().private();
    }

    /// jq -c `filter` of the cycle's manifest, or what jq says.
    pub fn manifest(&self, filter: &str) -> String {
        let mut c = Command::new("jq");
        c.args(["-c", filter]).arg(self.imgs.join("manifest.json"));
        let out = c.output().unwrap();
        let mut s = String::from_utf8_lossy(&out.stdout).into_owned();
        s.push_str(&String::from_utf8_lossy(&out.stderr));
        s.trim_end_matches('\n').to_string()
    }

    // --- The product -------------------------------------------------------

    /// A commit of the product, writing `file` with `line` when one is given.
    /// The instance's cycles start from `branch`, and their work lands there.
    pub fn land_on(&self, branch: &str) {
        let file = self.t.join("instance/instance.env");
        let text = fs::read_to_string(&file).unwrap();
        let text = format!("{}\nTEHAS_BRANCH={branch}\n", text.trim_end());
        fs::write(&file, text).unwrap();
    }

    pub fn commit_upstream(&self, subject: &str, file: Option<(&str, &str)>) {
        commit(&self.upstream, subject, file);
    }

    /// The checkout fetches every branch of the product.
    pub fn fetched(&self) {
        git(
            &[
                "fetch",
                "-q",
                &self.upstream.to_string_lossy(),
                "+refs/heads/*:refs/remotes/origin/*",
            ],
            &self.checkout,
        );
    }

    // --- The store ---------------------------------------------------------

    fn store_cmd(&self, args: &[&str], now: Option<i64>, lock: Option<u64>) -> Run {
        let mut c = match lock {
            Some(n) => {
                fs::create_dir_all(Home::new(&self.home).cycles_dir()).unwrap();
                let mut c = Command::new("flock");
                c.args(["-w", "5"])
                    .arg(Home::new(&self.home).cycle_note(n, "lock"))
                    .arg(self.t.join("store-bin"));
                c
            }
            None => Command::new(self.t.join("store-bin")),
        };
        c.env_clear()
            .env("PATH", std::env::var("PATH").unwrap_or_default())
            .env("HOME", self.t.join("home"))
            .env("TEHAS_HOME", &self.home)
            .args(args);
        if let Some(at) = now {
            c.env("TEHAS_STORE_TEST_NOW", at.to_string());
        }
        let out = c.output().unwrap();
        Run {
            rc: out.status.code().unwrap_or(-1),
            out: format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            )
            .trim_end()
            .to_string(),
        }
    }

    fn store_must(&self, args: &[&str], now: Option<i64>, lock: Option<u64>) -> Value {
        let out = self.store_cmd(args, now, lock);
        assert_eq!(out.rc, 0, "the store refused {args:?}: {}", out.out);
        serde_json::from_str(&out.out).unwrap_or(Value::Null)
    }

    /// A verb of the real store against this home.
    pub fn store(&self, args: &[&str]) -> Run {
        self.store_cmd(args, None, None)
    }

    /// A verb of the real store; its answer, or a panic.
    pub fn store_ok(&self, args: &[&str]) -> Value {
        self.store_must(args, None, None)
    }

    /// What the store has on record, through a read verb.
    pub fn row(&self, args: &[&str]) -> Value {
        self.store_ok(args)
    }

    /// A fresh database, made by the store's own init (t_store_db).
    pub fn store_db(&self) {
        for f in ["tehas.db", "tehas.db-wal", "tehas.db-shm"] {
            let _ = fs::remove_file(Home::new(&self.home).state_dir().join(f));
        }
        fs::create_dir_all(Home::new(&self.home).state_dir()).unwrap();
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

    /// The real store and the attachment checker in the home's libexec, a
    /// fresh database, no answers of store_answers and the account ids
    /// install.sh records (t_store_home). The pins of tehas labels hold the
    /// ready label to the one id the judged read answers for it, as
    /// `console label allowed` judges the label of a run by hand on.
    pub fn store_home(&self) {
        let libexec = self.home.join("libexec");
        fs::create_dir_all(&libexec).unwrap();
        for f in ["store-answers", "store-answers.n", "calls/store"] {
            self.rm(f);
        }
        place(&self.t.join("store-bin"), &libexec.join("store"));
        self.store_db();
        place(&self.t.join("attach-bin"), &libexec.join("attach"));
        let ids: String = LOGINS.iter().map(|l| format!("{l} {}\n", uid(l))).collect();
        self.home_file(Home::new(&self.home).state(State::AccountIds), ids);
        self.home_file(
            Home::new(&self.home).state(State::LabelPins),
            "tehas:ready\tLA_ready\n",
        );
    }

    /// The store of a run answers a call whose arguments begin with `args`
    /// with `rc` and `line`, for its first `times` calls (all for 0).
    pub fn store_answers(&self, args: &str, rc: i32, line: &str, times: u32) {
        let times = if times == 0 {
            String::new()
        } else {
            format!("|{times}")
        };
        self.fs("store-answers", format!("{args}|{rc}|{line}{times}\n"));
        self.rm("store-answers.n");
    }

    /// How many calls the answer matched.
    pub fn store_answered(&self) -> u64 {
        self.read("store-answers.n").trim().parse().unwrap_or(0)
    }

    /// An approval of issue `n` on record, as the dispatcher records it: the
    /// body hash of "Words." unless `extra` gives one, tehas:ready for a
    /// label and a millwright (t_approve).
    pub fn approve(&self, n: u64, by: &str, how: &str, at: i64, extra: &[&str]) {
        // The closed door: while a case pins the old driver, the row names
        // it in its input, the way every start's row names one. An
        // input file given by the case is rewritten in place; without one
        // the row gets a file of its own.
        let pin_path = if self.classic_pin.get() && !extra.contains(&"--input-file") {
            let file = self.t.join("classic-input.json");
            fs::write(&file, json!({"links": [], "driver": "classic"}).to_string()).unwrap();
            Some(file.to_string_lossy().into_owned())
        } else {
            None
        };
        let (ns, ats) = (n.to_string(), at.to_string());
        let mut a = vec![
            "approval-record",
            &ns,
            "--at",
            &ats,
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
        // The dispatcher claims a person's approval from its event, so the
        // row holds the event's proof; a retry row rests on a root, which
        // the claim reads from the store, so the seed stands one a minute
        // before it.
        if how == "approved" && !extra.contains(&"--event-id") {
            a.extend(["--event-id", "LE_1", "--label-id", "LA_1"]);
        }
        let root = (at - 60).to_string();
        if how == "outage-retry" && !extra.contains(&"--rests-issue-at") {
            self.approve(n, by, "approved", at - 60, &[]);
            a.extend(["--rests-issue-at", &root]);
        }
        a.extend_from_slice(extra);
        if let Some(p) = &pin_path {
            a.extend(["--input-file", p.as_str()]);
        } else if self.classic_pin.get() {
            let i = extra
                .iter()
                .position(|x| *x == "--input-file")
                .unwrap_or_default();
            let p = Path::new(extra[i + 1]);
            let mut v: Value = fs::read_to_string(p)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_else(|| json!({"links": []}));
            v["driver"] = json!("classic");
            fs::write(p, v.to_string()).unwrap();
        }
        self.store_ok(&a);
    }

    /// A cycle start of issue `n` on record, made under the issue's lock
    /// (t_started).
    pub fn started(&self, n: u64, extra: &[&str]) {
        self.started_at(n, None, extra);
    }

    /// The same at this time.
    pub fn started_at(&self, n: u64, now: Option<i64>, extra: &[&str]) {
        let s = n.to_string();
        let mut a = vec!["cycle-start", &s];
        a.extend_from_slice(extra);
        self.store_must(&a, now, Some(n));
    }

    /// The attempt on record for `n`, 0 for none.
    pub fn attempt(&self, n: u64) -> u64 {
        self.row(&["cycle-show", &n.to_string()])["cycle"]["attempt"]
            .as_u64()
            .unwrap_or(0)
    }

    /// A cycle of `n` on record that has ended (cycle-end `args`, status
    /// failed unless given), on `by`'s approval of `how`, by hand for "-".
    pub fn ended(&self, n: u64, by: &str, how: &str, args: &[&str]) {
        let a = self.attempt(n);
        if by == "-" {
            self.started(n, &["--by-hand"]);
        } else {
            self.approve(n, by, how, 1_700_000_000 + a as i64, &[]);
            self.started(n, &[]);
        }
        let (s, next) = (n.to_string(), (a + 1).to_string());
        let mut e = vec!["cycle-end", &s, "--attempt", &next];
        if !args.contains(&"--status") {
            e.extend(["--status", "failed"]);
        }
        e.extend_from_slice(args);
        self.store_must(&e, None, Some(n));
    }

    /// A cycle of `n` as the live view shows it: started by hand `started`
    /// seconds ago, its heartbeat `updated` seconds ago with `step`, and, when
    /// not running, its end then with `status` (t_live).
    pub fn live_cycle(
        &self,
        n: u64,
        running: bool,
        status: &str,
        step: &str,
        started: i64,
        updated: i64,
    ) {
        let now = tehas_core::time::now() as i64;
        self.started_at(n, Some(now - started), &["--by-hand"]);
        let a = self.attempt(n).to_string();
        let s = n.to_string();
        let state = if running { "--running" } else { "--ended" };
        self.store_must(
            &[
                "cycle-heartbeat",
                &s,
                state,
                "--status",
                status,
                "--step",
                step,
            ],
            Some(now - updated),
            None,
        );
        if !running {
            self.store_must(
                &[
                    "cycle-end",
                    &s,
                    "--attempt",
                    &a,
                    "--status",
                    status,
                    "--step",
                    step,
                ],
                Some(now - updated),
                Some(n),
            );
        }
    }

    /// On a fresh store, the approval `j` describes in the shape approval-view
    /// gives it, used by a start of `n`: with the person's approval it rests
    /// on (`rests_on`), and the refreshes' (`refreshes`) starts it counts, as
    /// ended starts before it (t_record).
    pub fn record_on(&self, n: u64, j: &Value) {
        self.store_db();
        let how = j["how"].as_str().unwrap_or_default().to_string();
        let mut at = epoch(j["at"].as_str().unwrap_or_default());
        let mut last = 0i64;
        let used = |by: &str, how: &str, at: i64, extra: &[&str]| -> i64 {
            let a = self.attempt(n);
            self.approve(n, by, how, at, extra);
            self.started(n, &[]);
            let (s, next) = (n.to_string(), (a + 1).to_string());
            self.store_must(
                &["cycle-end", &s, "--attempt", &next, "--status", "handoff"],
                None,
                Some(n),
            );
            at
        };
        let base = &j["rests_on"];
        if matches!(how.as_str(), "millwright" | "refresh") && base.is_object() {
            last = used(
                &text_of(&base["by"]),
                &text_of(&base["how"]),
                epoch(&text_of(&base["at"])),
                &["--body-sha", &text_of(&base["body_sha256"])],
            );
            if how == "refresh" {
                let head = "a".repeat(40);
                for _ in 1..j["refreshes"].as_i64().unwrap_or(1) {
                    last = used(
                        &text_of(&j["by"]),
                        "refresh",
                        last + 10,
                        &["--refresh-pr", "50", "--refresh-head", &head],
                    );
                }
            }
        }
        if at <= last {
            at = last + 10;
        }
        let mut input =
            json!({"links": j.get("links").cloned().filter(|v| !v.is_null()).unwrap_or(json!([]))});
        for k in ["retry_context", "driver", "last_edit"] {
            if let Some(v) = j.get(k) {
                input[k] = v.clone();
            }
        }
        if self.classic_pin.get() {
            input["driver"] = json!("classic");
        }
        if how == "refresh" {
            input["refresh_of"] = j.get("refresh_of").cloned().unwrap_or(Value::Null);
        }
        let file = self.t.join("record-input.json");
        fs::write(&file, input.to_string()).unwrap();
        let at_num = at;
        let (s, at, file) = (n.to_string(), at.to_string(), file.to_string_lossy());
        let by = text_of(&j["by"]);
        let sum = text_of(&j["body_sha256"]);
        let mut a = vec![
            "approval-record",
            &s,
            "--at",
            &at,
            "--by",
            &by,
            "--how",
            &how,
            "--body-sha",
            &sum,
            "--input-file",
            &file,
        ];
        if matches!(how.as_str(), "approved" | "millwright") {
            a.extend(["--label", "tehas:ready"]);
        }
        let title = text_of(&j["title_sha256"]);
        if !title.is_empty() {
            a.extend(["--title-sha", &title]);
        }
        let pr = j["refresh_of"]["pr"]
            .as_i64()
            .map_or("50".to_string(), |p| p.to_string());
        let head = j["refresh_of"]["head_sha"]
            .as_str()
            .map_or("a".repeat(40), String::from);
        if how == "refresh" {
            a.extend(["--refresh-pr", &pr, "--refresh-head", &head]);
        }
        // The row holds the proof the claim gives it; a retry row rests on a
        // root, which the claim reads from the store.
        if how == "approved" {
            a.extend(["--event-id", "LE_1", "--label-id", "LA_1"]);
        }
        let root = (at_num - 60).to_string();
        if how == "outage-retry" {
            self.approve(n, &by, "approved", at_num - 60, &[]);
            a.extend(["--rests-issue-at", &root]);
        }
        self.store_ok(&a);
        self.started(n, &[]);
    }

    /// The approval of the start of #7 this world holds (record_json).
    pub fn record(&self) -> Value {
        self.record.borrow().clone()
    }

    /// The approval of #7 put on a fresh store with a start that used it
    /// (record_put).
    pub fn record_put(&self) {
        let j = self.record();
        self.record_on(7, &j);
    }

    /// The approval of a start: by `by`, of `body`, with `links`, by label on
    /// 2026-10-14 (record_is).
    pub fn record_is(&self, by: &str, body: &str, links: &[&str]) {
        *self.record.borrow_mut() = json!({"at": "2026-10-14T00:00:00Z", "by": by, "how": "approved",
            "body_sha256": body_sha256(body), "links": links});
        self.record_put();
    }

    /// The approval changed, and put again (record_edit).
    pub fn record_edit(&self, change: impl FnOnce(&mut Value)) {
        change(&mut self.record.borrow_mut());
        self.record_put();
    }

    /// The approval binds the title's hash too (record_binds_title).
    pub fn record_binds_title(&self, title: &str) {
        let sum = title_sha256(title);
        self.record_edit(|v| v["title_sha256"] = json!(sum));
    }

    /// A run as tehasbot cycle makes it by hand: its start on record, and
    /// tehas work given its attempt.
    pub fn under_cycle(&self) {
        self.started(7, &["--by-hand"]);
        let a = self.attempt(7).to_string();
        self.env("TEHAS_CYCLE_ATTEMPT", &a);
    }

    // --- The served path ----------------------------------------------------

    /// The served path: this world's later runs answer their port calls
    /// from `site`, over served sockets, with no faults armed.
    pub fn serve(&self, site: FakeWorld) -> Stand {
        self.serve_with(site, |f| f)
    }

    /// The served path with the faults `faults` arms on the site in
    /// front of the fake. To change the faults between runs, call this
    /// again with the same world: the new stand takes the place of the
    /// old one. What it does is what
    /// `console/dispatch/tests/it/dispatch_adapter_reads.rs` does by hand:
    /// the served sockets and their environment pair onto every later
    /// run, the adapter feature, the empty home file the feature check
    /// reads, and no gh of its own on the PATH: the denied recorder of the
    /// harness is the first gh a run can meet.
    pub fn serve_with(
        &self,
        fake: FakeWorld,
        faults: impl FnOnce(Faulty<FakeSite>) -> Faulty<FakeSite>,
    ) -> Stand {
        self.seed_store_files(&fake);
        let site = Arc::new(faults(Faulty::new(FakeSite::new(&fake))));
        let keep = Arc::new(Keep {
            world: fake,
            served: Served::temp(site.clone()).expect("the sockets bind"),
            site,
        });
        let (name, dir) = keep.served.env();
        self.env(name, &dir.to_string_lossy());
        // The stub branch must be off or the adapter branch never opens:
        // the feature check reads a set stub variable as the stub being
        // the instance's GitHub voice.
        self.env(tehas_core::features::GH_STUB_VAR, "");
        // The adapter joins the features a case named rather than taking
        // their place, as the served branch of command does.
        let have = self
            .env
            .borrow()
            .iter()
            .chain(self.always.borrow().iter())
            .rev()
            .find(|(k, _)| k == tehas_core::features::TEST_VAR)
            .map(|(_, v)| v.clone());
        let names = match have {
            Some(have) if have.split_whitespace().any(|n| n == "adapter") => have,
            Some(have) => format!("{have} adapter"),
            None => "adapter".to_string(),
        };
        self.env(tehas_core::features::TEST_VAR, &names);
        // The feature check reads this file; no program stands behind it.
        self.home_file("libexec/tehas-adapter", "");
        // This stand is the site of every later run: the world the issue
        // fixture serves, if one was made, answers no more.
        self.site.on.set(false);
        *self.serving.borrow_mut() = Some(keep.clone());
        Stand {
            world: keep.world.clone(),
            site: keep.site.clone(),
            _keep: keep,
        }
    }

    /// The stand this world serves, as its last serve left it.
    fn serving(&self) -> Arc<Keep> {
        self.serving
            .borrow()
            .clone()
            .expect("this world serves nothing: call serve first")
    }

    /// What the served fake holds written: every write its handles made,
    /// oldest first, each with the account it came by. A law that armed the
    /// site per run (issue_is, writes_to_site) and never stood one reads the
    /// same record off the world those runs answered from.
    pub fn writes(&self) -> Vec<PortWrote> {
        match self.serving.borrow().as_ref() {
            Some(keep) => keep.world.wrote(),
            None => self.site.world.wrote(),
        }
    }

    /// The calls the served site was asked: one entry per handle call,
    /// in the order they came, over the whole life of the stand.
    pub fn asked(&self) -> Vec<PortCall> {
        self.serving().site.asked()
    }

    /// How many times the served site was asked `op`.
    pub fn port_calls(&self, op: PortOp) -> u32 {
        self.serving().site.calls(op)
    }

    /// How many times any site this world stood was asked `op`: the sites
    /// of the `issue_is` runs and the stood stand alike. A law that
    /// observes the served fetch over the sockets reads its asks here.
    pub fn site_calls(&self, op: PortOp) -> u32 {
        self.site
            .built
            .borrow()
            .iter()
            .map(|s| s.calls(op))
            .sum::<u32>()
            + self
                .serving
                .borrow()
                .as_ref()
                .map(|keep| keep.site.calls(op))
                .unwrap_or(0)
    }

    /// The `most` each fetch of this world's sites was asked with, oldest
    /// first: the cap ladder the served fetch crosses the socket with, as
    /// the faulty wrapper records it.
    pub fn site_fetch_caps(&self) -> Vec<u64> {
        let mut caps: Vec<u64> = self
            .site
            .built
            .borrow()
            .iter()
            .flat_map(|s| s.fetch_caps())
            .collect();
        if let Some(keep) = self.serving.borrow().as_ref() {
            caps.extend(keep.site.fetch_caps());
        }
        caps
    }

    /// The calls every site this world stood was asked, over the whole
    /// life of the world: what crossed the sockets, by whom.
    pub fn site_asked(&self) -> Vec<PortCall> {
        self.site
            .built
            .borrow()
            .iter()
            .flat_map(|s| s.asked())
            .collect()
    }

    /// The denied recorder holds no line: no stub stood in for a
    /// program a run asked. The world's end says it; a law may say it
    /// itself, and a law on the served path must ask for nothing there.
    pub fn denied_nothing(&self) {
        let denied = self.read("denied");
        assert!(denied.is_empty(), "no stub stands in for:\n{denied}");
    }

    /// A bash snippet in the environment of a run, started and left to
    /// the law: the child is the caller's to wait for.
    pub fn sh_spawn(&self, snippet: &str) -> std::process::Child {
        let mut c = self.command(Path::new(&self.bash));
        c.args(["-c", snippet])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        c.spawn().unwrap()
    }

    // --- The refresh of a pull request --------------------------------------

    /// A start on the approval of a refresh of pull request 50 at `head`, as
    /// the dispatcher records it, of an issue with no text.
    pub fn refresh_start(&self, head: &str) {
        fs::create_dir_all(self.fx.join("net")).unwrap();
        fs::create_dir_all(Home::new(&self.home).cycles_dir()).unwrap();
        self.issue_is("", "NONE", "");
        self.store_db();
        let input = self.t.join("refresh-input.json");
        let v = json!({"links": [], "refresh_of": {"pr": 50, "head_sha": head, "branch": "main"}});
        fs::write(&input, v.to_string()).unwrap();
        self.approve(
            7,
            "alice",
            "refresh",
            epoch("2026-10-01T00:00:00Z"),
            &[
                "--body-sha",
                &body_sha256(""),
                "--input-file",
                &input.to_string_lossy(),
                "--refresh-pr",
                "50",
                "--refresh-head",
                head,
            ],
        );
        self.started(7, &[]);
    }

    /// The note a start leaves the park of a refresh that conflicts, compact;
    /// "" for none.
    pub fn refresh_conflict(&self) -> String {
        fs::read_to_string(Home::new(&self.home).cycle_note(7, "refresh-conflict"))
            .map(|s| serde_json::from_str::<Value>(&s).unwrap().to_string())
            .unwrap_or_default()
    }
}

impl Drop for World {
    fn drop(&mut self) {
        for f in ["sleeper.pid", "client-hangs.pid"] {
            if let Ok(pid) = fs::read_to_string(self.t.join(f)) {
                let _ = Command::new("kill")
                    .args(["-KILL", pid.trim()])
                    .stderr(Stdio::null())
                    .status();
            }
        }
        if std::thread::panicking() {
            return;
        }
        self.denied_nothing();
        let mut left = vec![];
        let home = Home::new(&self.home);
        for (under, start, end) in OLD_STATE {
            let dir = under.dir(&home);
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for e in entries.flatten() {
                let f = e.file_name().to_string_lossy().into_owned();
                if f.starts_with(start) && f.ends_with(end) && f.len() >= start.len() + end.len() {
                    left.push(dir.join(f));
                }
            }
        }
        if let Ok(entries) = fs::read_dir(home.cycles_dir()) {
            for e in entries.flatten() {
                let f = e.file_name().to_string_lossy().into_owned();
                if f.ends_with(".history.jsonl")
                    && f.starts_with(|c: char| ('1'..='9').contains(&c))
                {
                    left.push(home.cycles_dir().join(f));
                }
            }
        }
        assert!(left.is_empty(), "an old record file is there: {left:?}");
    }
}

fn git(args: &[&str], dir: &Path) {
    let out = tehas_core::testing::git()
        .args(args)
        .current_dir(dir)
        .env("EMAIL", EMAIL)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
}

#[allow(dead_code)] // each test file uses a part of this module
/// What git says in `dir`, its last newline gone; a panic when it fails.
pub fn git_out(dir: &Path, args: &[&str]) -> String {
    let out = tehas_core::testing::git()
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("EMAIL", EMAIL)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout)
        .trim_end_matches('\n')
        .to_string()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The exit status of git in `dir`.
pub fn git_rc(dir: &Path, args: &[&str]) -> i32 {
    tehas_core::testing::git()
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap()
        .code()
        .unwrap_or(-1)
}

#[allow(dead_code)] // each test file uses a part of this module
/// A commit in `dir` as user t, writing `file` with `line` when one is given.
pub fn commit(dir: &Path, subject: &str, file: Option<(&str, &str)>) {
    if let Some((f, line)) = file {
        fs::write(dir.join(f), format!("{line}\n")).unwrap();
        git(&["add", "-f", "--", f], dir);
    }
    git(
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "--allow-empty",
            "-m",
            subject,
        ],
        dir,
    );
}

/// Remove the entries of `dir` named `pattern`, or starting with it when it
/// ends in `*`.
fn remove_like(dir: &Path, pattern: &str) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let hit = match pattern.strip_suffix('*') {
            Some(start) => name.starts_with(start),
            None => name == pattern,
        };
        if hit {
            let p = e.path();
            if p.is_dir() && !p.is_symlink() {
                let _ = fs::remove_dir_all(&p);
            } else {
                let _ = fs::remove_file(&p);
            }
        }
    }
}

/// A string as itself, any other value as its JSON, null as "".
fn text_of(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

/// A word in single quotes, for a stub's body.
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// The name curl's stub keeps an address under.
fn net_key(url: &str) -> String {
    url.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

#[allow(dead_code)] // each test file uses a part of this module
/// The commit the sandbox image's label names: `c` 40 times.
pub fn img_commit() -> String {
    "c".repeat(40)
}

#[allow(dead_code)] // each test file uses a part of this module
/// The hash of a body as the dispatcher records it and tehas work compares
/// it: its carriage returns gone. Written here apart from the Rust under test.
pub fn body_sha256(body: &str) -> String {
    format!("{:x}", Sha256::digest(body.replace('\r', "").as_bytes()))
}

#[allow(dead_code)] // each test file uses a part of this module
/// The hash of a title: its carriage returns and line ends gone.
pub fn title_sha256(title: &str) -> String {
    let t = title.replace(['\r', '\n'], "");
    format!("{:x}", Sha256::digest(t.as_bytes()))
}

#[allow(dead_code)] // each test file uses a part of this module
/// The sha256 of the body `Words.`, which an approval is recorded against.
pub fn wsum() -> String {
    format!("{:x}", Sha256::digest(b"Words."))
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
/// A container id: the digit 64 times.
pub fn slice_id(digit: char) -> String {
    std::iter::repeat_n(digit, 64).collect()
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
/// The security options as the manual's table gives them, one
/// `<option>|<value>` per row.
pub fn security_doc_rows() -> Vec<String> {
    let tmpfs = security_tmpfs().replace("size=1024m", "size=<half of --memory>m");
    vec![
        "--cap-drop|ALL".into(),
        "--cap-add|CHOWN".into(),
        "--cap-add|FOWNER".into(),
        "--security-opt|no-new-privileges:true".into(),
        format!("--tmpfs|{tmpfs}"),
    ]
}

// --- Runs and assertions ------------------------------------------------------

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

/// Nothing at `p`, not even a dangling link, as `find p -maxdepth 0` finds
/// none.
#[allow(dead_code)] // each test file uses a part of this module
pub fn absent(p: &Path) -> bool {
    fs::symlink_metadata(p).is_err()
}

// --- The laws of the served path --------------------------------------------

/// The fake world a served law serves: acme/widget with issue #7 read
/// through the tickets port.
fn served_issue() -> FakeWorld {
    FakeWorld::new().named("acme/widget").ticket(7, |t| {
        t.title("An issue")
            .text("The text of it.")
            .raw("The text of it.")
            .author("author")
    })
}

/// `attach issue 7` in the environment of a run: the read asks the served
/// site, and asks it nothing else, so the calls the laws read back are the
/// read's own.
fn attach_read(dir: &str) -> String {
    format!(
        "\"$T/attach-bin\" issue 7 \"$T/{dir}\" --repo acme/widget \
         --images 0 --attach \"$T/attach-bin\""
    )
}

#[test]
fn the_served_path_answers_from_the_fake() {
    let w = World::new("serve-answers");
    let _stand = w.serve(served_issue());
    let r = w.sh(&attach_read("out-read"));
    assert_eq!(r.rc, 0, "the served read ended otherwise: {}", r.out);
    assert!(r.out.contains("\"ok\":true"), "the answer: {}", r.out);
    assert_eq!(w.port_calls(PortOp::Tickets(TicketsOp::Ticket)), 1);
    w.denied_nothing();
}

#[test]
fn the_denied_recorder_stays_silent_on_a_served_call() {
    let w = World::new("serve-denied");
    let _stand = w.serve(served_issue());
    let r = w.sh(&attach_read("out-deny"));
    assert_eq!(r.rc, 0, "the served read ended otherwise: {}", r.out);
    w.denied_nothing();
    // The stub gh is off the PATH: the denied recorder is the first gh,
    // and a run that asked GitHub would leave its line.
    assert!(absent(&w.t().join("bin/gh")));
    let r = w.sh("command -v gh");
    assert_eq!(r.rc, 0, "no command of that name is on the PATH: {}", r.out);
    assert!(
        r.out.trim().ends_with("deny/gh"),
        "the recorder is the first gh: {}",
        r.out.trim()
    );
}

#[test]
fn the_asked_log_holds_one_call_in_order() {
    let w = World::new("serve-asked");
    let stand = w.serve(served_issue());
    let mut tickets = stand
        .site
        .tickets(&Actor::Ours(Scope::Full), Caller::new("law"))
        .expect("the tickets handle opens");
    let key = stand.world.key(7);
    tickets
        .ticket(&key, Depth::Cut { notes: 0 }, None)
        .expect("the read answers");
    let mut writes = stand
        .site
        .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("law"))
        .expect("the writes handle opens");
    writes
        .note(&key, "A note from the law.", &[])
        .expect("the note is taken");
    let asked = w.asked();
    assert_eq!(asked.len(), 2, "the asked log: {asked:?}");
    assert!(matches!(asked[0].op, PortOp::Tickets(TicketsOp::Ticket)));
    assert!(matches!(asked[1].op, PortOp::Tickets(TicketsOp::Note)));
    assert!(asked[0].sent && asked[1].sent);
    w.denied_nothing();
}

#[test]
fn the_held_call_arrives_and_opens() {
    let w = World::new("serve-held");
    let gate = Gate::new();
    let _stand = w.serve_with(served_issue(), |f| {
        f.on(PortOp::Tickets(TicketsOp::Ticket), Fault::Held(gate))
    });
    let mut child = w.sh_spawn(&attach_read("out-held"));
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        gate.arrived();
        let _ = tx.send(());
    });
    rx.recv_timeout(std::time::Duration::from_secs(60))
        .expect("the held call never arrived");
    gate.open();
    let status = child.wait().unwrap();
    assert!(status.success(), "the read did not answer after the gate");
    assert_eq!(w.port_calls(PortOp::Tickets(TicketsOp::Ticket)), 1);
    w.denied_nothing();
}

#[test]
fn the_read_backs_hold_what_the_served_site_saw() {
    let w = World::new("serve-backs");
    let stand = w.serve(served_issue());
    let mut writes = stand
        .site
        .ticket_writes(&Actor::Ours(Scope::Full), Caller::new("law"))
        .expect("the writes handle opens");
    let key = stand.world.key(7);
    let text = "The note the law wrote.";
    writes.note(&key, text, &[]).expect("the note is taken");
    let wrote = w.writes();
    assert_eq!(wrote.len(), 1, "the writes: {wrote:?}");
    assert!(
        matches!(
            &wrote[0].what,
            PortWrite::TicketNote { ticket, body, .. }
                if ticket == &key && *body == PortBody::Text(text.to_string())
        ),
        "the write: {:?}",
        wrote[0].what
    );
    let asked = w.asked();
    assert_eq!(asked.len(), 1, "the asked log: {asked:?}");
    assert!(
        matches!(
            &asked[0].write,
            Some(PortWrite::TicketNote { body, .. })
                if *body == PortBody::Text("The note the law wrote.".to_string())
        ),
        "the call's write: {:?}",
        asked[0].write
    );
    assert_eq!(w.port_calls(PortOp::Tickets(TicketsOp::Note)), 1);
    w.denied_nothing();
}
