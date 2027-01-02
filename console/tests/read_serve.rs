//! `tehasbot read serve`: what it refuses, the container it starts, and that
//! its two parts live and end together (docs/specs/2026-12-24-read-interface.md,
//! "The shape of it"). No container is started: a stub docker records what it
//! would be given. A run through the command has a stub for the part on the
//! host too, as the real one would open the interface's own port.

mod common;

use common::{has, lacks, Run, World, DOCKER_BIN};
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::fd::OwnedFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Once};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tehas_core::home::{Socket, State};
use tehas_core::read_folder::{alive_text, ReadFile, ReadFolder, Written};
use tehas_core::read_front::{Caller, LINE, SOCKET};
use tehas_core::read_keys;
use tehas_core::snapshot::SESSIONS_SHAPE;
use tehas_core::testing::write_exe;
use tehas_core::time::{iso, now};
use tehas_ops::read_serve;
use tehas_ops::read_serve::look::{Bad, Clock, Looks};
use tehas_ops::read_serve::masked;
use tehas_ops::read_serve::switch::Switch;

/// For what must come: long, so that a busy machine is no failure.
const COMES: Duration = Duration::from_secs(20);

/// `$T/order` has a word for each start of a part and each call of docker.
/// `run` ends at once with the status in `$T/ends`, 0 without one. A removal
/// says when the part on the host is still there.
const DOCKER: &str = r#"echo "$1" >>"$T/order"
case "$1" in
info) cat "$T/processors" ;;
ps) if [ -e "$T/ps.fails" ]; then exit 1; fi; if [ -e "$T/left" ]; then echo tehas-read; fi ;;
rm) if [ -s "$T/front.pid" ] && kill -0 "$(cat "$T/front.pid")" 2>/dev/null; then echo "front lives" >>"$T/order"; fi ;;
run)
  printf '%s\n' "$@" >"$T/run.words"
  printf '%s' "${TEHAS_MCP_MASK-none}" >"$T/mask.seen"
  if [ -e "$T/ends" ]; then exit "$(cat "$T/ends")"; fi ;;
esac"#;

/// The part on the host without a port: it says which of some names it was
/// given, makes its socket's name and stays.
const FRONT: &str = r#"echo front >>"$T/order"
echo "$*" >"$T/front.words"
: >"$T/front.names"
for name in HOME TEHAS_HOME TEHAS_INSTANCE_DIR TEHAS_MCP_KEYS TEHAS_MCP_MASK SOME_MODEL_TOKEN; do
  if [ -n "${!name+x}" ]; then echo "$name" >>"$T/front.names"; fi
done
if [ -e "$T/front.ends" ]; then exit "$(cat "$T/front.ends")"; fi
echo $$ >"$T/front.pid"
: >"$5/front.sock"
exec sleep 300"#;

fn digest() -> String {
    format!("sha256:{}", "a".repeat(64))
}

struct Host(World);

impl Host {
    fn new(name: &str) -> Host {
        Host::of(World::new(name))
    }

    fn of(world: World) -> Host {
        let host = Host(world);
        host.0.stub(DOCKER_BIN, DOCKER);
        host.0.stub("timedatectl", r#"cat "$T/clock""#);
        fs::write(host.at("clock"), "yes\n").unwrap();
        fs::write(host.at("processors"), "32\n").unwrap();
        host.front(FRONT);
        let pins = format!("CADDY_VERSION=2.8.4\nCADDY_DIGEST={}\n", digest());
        host.0.home_file("versions.env", &pins);
        host.switch("on");
        host
    }

    /// `TEHAS_READ_SERVER` for the runs from here on.
    fn switch(&self, word: &str) {
        self.0.env("TEHAS_READ_SERVER", word);
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.t().join(name)
    }

    fn seen(&self, name: &str) -> String {
        fs::read_to_string(self.at(name)).unwrap_or_default()
    }

    /// The folder of the socket between the two parts.
    fn door(&self) -> PathBuf {
        self.0.at().socket_dir(Socket::ReadFront)
    }

    /// The program install.sh puts in the home.
    fn front(&self, body: &str) {
        // The health run's question is no start.
        let asked = "[ \"$1\" != probe ] || exit 1";
        let text = format!(
            "#!/bin/bash\n{asked}\nT='{}'\n{body}\n",
            self.0.t().display()
        );
        write_exe(self.0.home.join("libexec/tehas-read"), text).unwrap();
    }

    /// A file of the account that runs the factory.
    fn own(&self, rel: &str, text: &str) -> PathBuf {
        let file = self.at("home").join(rel);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        file
    }

    fn serve(&self) -> Run {
        for name in ["order", "front.pid", "run.words"] {
            let _ = fs::remove_file(self.at(name));
        }
        // Each program of the run has its output on 9 too, so this waits for the
        // last one: a question for the clock can outlive the command, and its
        // stand-in would write into the folder of a test that is over.
        let run = self.0.sh("\"$T/tree/bin/tehasbot\" read serve 9>&1");
        assert_eq!(self.0.unfinished(), [], "a stand-in was left");
        run
    }

    /// It ended with this status and these words, and no part was started.
    #[track_caller]
    fn refuses(&self, status: i32, words: &str) {
        let run = self.serve();
        assert_eq!(run.rc, status, "{}", run.out);
        has(&run.out, words);
        let order = self.seen("order");
        lacks(&order, "front");
        lacks(&order, "run");
    }

    #[track_caller]
    fn starts(&self) -> Run {
        let run = self.serve();
        has(&self.seen("order"), "run");
        run
    }
}

fn mode(path: &Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

// --- what the container is given --------------------------------------------

// The container is a security boundary: these are all the arguments it gets.
// An empty folder lies over the tickets, which no route reads.
// A change here widens or narrows what a reader from outside can reach.
#[test]
fn the_container_has_no_network_and_four_folders_read_only_and_nothing_else() {
    let host = Host::new("read-serve-args");
    host.0
        .minimal(&["PI_ENSEMBLE_HOST_ALIASES=gpu1:192.0.2.10"]);
    host.own(
        ".pi/agent/models.json",
        "{\"providers\":{\"test-provider\":{\"baseUrl\":\"http://models.lan:8086/v1\",\"apiKey\":\"unused\"}}}\n",
    );
    host.own(".gitconfig", "[user]\n\temail = bot@example.com\n");
    host.starts();
    let user = rustix::process::geteuid().as_raw();
    let group = rustix::process::getegid().as_raw();
    let (home, door) = (host.0.home.display(), host.door());
    let (live, door) = (host.0.live.display(), door.display());
    let want = format!(
        "run --rm --init --interactive --name tehas-read --user {user}:{group} --network none --read-only \
         --cap-drop ALL --security-opt no-new-privileges:true --memory 256m --memory-swap 256m --pids-limit 128 \
         --cpus 2 --log-opt max-size=10m --log-opt max-file=2 \
         -v {live}:/tehas/live:ro -v {home}/mcp:/tehas/mcp:ro \
         -v {home}/logs:/tehas/logs:ro -v {home}/read:/tehas/read:ro \
         --tmpfs /tehas/mcp/tickets:ro,noexec,nosuid,nodev,size=4k \
         -v {home}/libexec/tehas-read:/tehas-read:ro \
         -v {door}:/run/tehas/front:ro \
         -e TEHAS_MCP_MASK --entrypoint /tehas-read caddy@{} \
         serve --home /tehas --front /run/tehas/front/front.sock \
         --private gpu1 --private 192.0.2.10 --private models.lan --private bot@example.com",
        digest()
    );
    let given = host.seen("run.words");
    assert_eq!(given.lines().collect::<Vec<_>>().join(" "), want);
    // Each folder was made here, or Docker makes it as root.
    let made = ["mcp", "mcp/tickets", "read"].map(|name| host.0.home.join(name));
    for folder in made.iter().chain([&host.door()]) {
        assert_eq!(mode(folder), 0o700, "{folder:?}");
    }
}

#[test]
fn a_host_with_two_processors_gives_one_and_without_a_number_it_does_not_start() {
    let host = Host::new("read-serve-cpus");
    fs::write(host.at("processors"), "2\n").unwrap();
    host.starts();
    has(&host.seen("run.words"), "--cpus\n1\n");
    for none in ["", "0\n", "many\n"] {
        fs::write(host.at("processors"), none).unwrap();
        host.refuses(1, "how many processors");
    }
}

/// The harm: with no number for its user the container runs as root.
#[test]
fn without_the_accounts_numbers_it_does_not_start() {
    let host = Host::new("read-serve-user");
    host.0.stub("id", "exit 1");
    host.refuses(1, "who runs this");
}

/// The harm: any account of the host reads a secret in the list of processes,
/// or a log shows it because the server was not told of it.
#[test]
fn the_secret_values_reach_the_container_as_sums_by_name_and_are_counted() {
    let host = Host::new("read-serve-sums");
    let (literal, token) = ("Qw8rTy3uIo1pAs6dFgH2", "Zx5cVb7nMm2Lk4JhQ9Tr");
    host.starts();
    let none = host.seen("mask.seen").split(' ').count();
    host.own(
        ".pi/agent/models.json",
        &format!("{{\"providers\":{{\"p\":{{\"apiKey\":\"{literal}\"}}}}}}\n"),
    );
    host.0.env("SOME_MODEL_TOKEN", token);
    let run = host.starts();
    // The files are named for the health run, and nothing of what is in them.
    let masked = fs::read_to_string(host.0.at().state(State::ReadMasked)).unwrap();
    has(&masked, ".pi/agent/models.json");
    lacks(&masked, literal);
    let sums = host.seen("mask.seen");
    assert_eq!(sums.split(' ').count(), none + 2);
    has(&run.out, &format!("hides {} secret values", none + 1));
    let words = host.seen("run.words");
    for secret in [literal, token, &sums] {
        lacks(&words, secret);
        lacks(&run.out, secret);
    }
}

// --- the setting ---------------------------------------------------------------

/// The harm: a factory that was only updated has a new port open, or one that
/// was switched off keeps it.
#[test]
fn it_is_off_unless_told_and_takes_away_a_container_that_was_left() {
    let host = Host::new("read-serve-off");
    for off in ["", "off", "0"] {
        host.switch(off);
        let run = host.serve();
        assert_eq!((run.rc, run.out.as_str()), (0, ""), "{off:?}");
        assert_eq!(host.seen("order"), "rm\n", "{off:?}");
    }
    host.0.set_env(&[]);
    let run = host.serve();
    assert_eq!((run.rc, run.out.as_str()), (0, ""), "not set");
    assert_eq!(host.seen("order"), "rm\n", "not set");
    assert!(!host.0.home.join("read").exists());
    host.switch("1");
    host.starts();
}

/// The harm: the setting is taken to off while the server runs, and the port
/// stays open until the next start of the machine. With 0 the unit stays
/// stopped.
#[test]
fn a_setting_taken_to_off_while_it_runs_closes_the_port_with_0() {
    let both = Both::new();
    both.host.own(".config/tehas/env", "TEHAS_READ_SERVER=on\n");
    let account = both.host.at("home");
    let run = both.start_with(looks(|| Ok(())).while_on(Switch::of(&account, &account)));
    let (front, docker, _held) = both.serves();
    assert!(!run.is_finished());
    both.host
        .own(".config/tehas/env", "TEHAS_READ_SERVER=off\n");
    until("the end", || run.is_finished().then_some(()));
    assert_eq!(run.join().unwrap(), 0);
    assert!(refuses(both.at));
    assert!(!is_there(&front) && !is_there(&docker));
}

/// The same through the command, and while it waits for the clock with the port
/// shut.
#[test]
fn the_command_reads_the_setting_again_and_ends_with_0() {
    let host = Host::new("read-serve-taken-off");
    let off = r#"echo TEHAS_READ_SERVER=off >"$T/home/.config/tehas/env""#;
    let stays = r#"case "$1" in
rm) if [ -e "$T/made" ]; then : >"$T/gone"; fi ;;
run) : >"$T/made"; while [ -d "$T" ] && [ ! -e "$T/gone" ]; do sleep 0.02; done ;;
esac"#;
    host.0.stub(DOCKER_BIN, &format!("{DOCKER}\n{stays}"));
    // The server has the setting in its own environment too, which does not count.
    let gone = r#": >"$T/home/.config/tehas/env""#;
    for off in [off, gone] {
        let _ = fs::remove_file(host.at("made"));
        let _ = fs::remove_file(host.at("gone"));
        host.own(".config/tehas/env", "TEHAS_READ_SERVER=on\n");
        // After the start's own look and before the first one with the port open.
        host.front(&format!("{off}\n{FRONT}"));
        let run = host.starts();
        assert_eq!(run.rc, 0, "{off}: {}", run.out);
        has(&run.out, "TEHAS_READ_SERVER is off now");
    }

    host.own(".config/tehas/env", "TEHAS_READ_SERVER=on\n");
    host.0.stub("timedatectl", &format!("{off}; echo no"));
    let run = host.serve();
    assert_eq!(run.rc, 0, "{}", run.out);
    has(&run.out, "TEHAS_READ_SERVER is off now");
    lacks(&host.seen("order"), "front");
}

/// Whether a start with these texts in the two files opens the port, None where it
/// does not come so far, and what a server that runs says of the same texts. The
/// start is that of the unit: the lines of host/env.sh that read the two files, and
/// the command.
fn start_and_look(host: &Host, env: &str, instance: &str) -> (Option<bool>, bool) {
    const NAME: &str = "TEHAS_READ_SERVER";
    let start = r#"{ set -a; . "$HOME/.config/tehas/env"; set +a
. "$T_ROOT/lib/config.sh"; tehas_load || true; } && exec "$T/tree/bin/tehasbot" read serve"#;
    host.own(".config/tehas/env", &format!("{NAME}=on\n"));
    host.0.minimal(&[]);
    let switch = Switch::of(&host.at("home"), &host.at("instance"));
    assert!(!switch.is_off());
    let of = |text: &str| text.replace('X', NAME);
    fs::write(host.at("home/.config/tehas/env"), of(env)).unwrap();
    host.0.minimal(&[&of(instance)]);
    for left in ["order", "front.pid"] {
        let _ = fs::remove_file(host.at(left));
    }
    let run = host.0.sh(start);
    let order = host.seen("order");
    let opens = match order.contains("run\n") {
        true => Some(true),
        false => (run.rc == 0 && order == "rm\n").then_some(false),
    };
    (opens, switch.is_off())
}

/// The harm: a text is off for a start, and the port of the running server stays
/// open; or it is on, and the port closes. Where a start does not come so far the
/// port stays.
#[track_caller]
fn read_alike(name: &str, texts: &[(&str, &str)]) {
    let host = Host::new(name);
    host.switch("");
    let mut seen = [0; 3];
    for (env, instance) in texts {
        let (opens, is_off) = start_and_look(&host, env, instance);
        assert_eq!(
            is_off,
            opens == Some(false),
            "{env:?} {instance:?} {opens:?}"
        );
        seen[opens.map_or(2, usize::from)] += 1;
    }
    // Each answer was there, or the list holds little.
    assert!(seen.iter().all(|n| *n > 0), "{seen:?}");
}

#[test]
fn the_running_server_reads_plain_lines_as_a_start_does() {
    read_alike(
        "read-serve-lines",
        &[
            ("X=on\n", ""),
            ("X=1\n", ""),
            ("X='on' # open\n", ""),
            ("X=off\n", ""),
            ("X=0", ""),
            ("X=off # closed for now\n", ""),
            ("X=off#closed\n", ""),
            ("X=\"off\";\n", ""),
            ("X=on; X=off\n", ""),
            ("X=on\nexport X=off\n", ""),
            ("X=on\nX=\n", ""),
            ("X=on\nX=o\\\nff\n", ""),
            ("X=off\r\n", ""),
            ("X=yes\n", ""),
            ("X=on\n", "X="),
            ("X=on\n", "X=off # closed"),
            ("", "X=on"),
            ("X=off\nOTHER=on\n", "X=$OTHER"),
            ("X=off\n", "X=on # open"),
            ("", ""),
        ],
    );
}

#[test]
fn the_running_server_reads_what_only_a_shell_can_as_a_start_does() {
    read_alike(
        "read-serve-shell",
        &[
            ("X=on\nexport \"X=off\"\n", ""),
            ("X=on\nexport OTHER=1 \\\nX=off\n", ""),
            ("X=on\nunset \"X\"\n", ""),
            ("X=off\nif false; then\nX=on\nfi\n", ""),
            ("X=off\nopen() {\nX=on\n}\n", ""),
            ("X=off\ncat <<E\nX=on\nE\n", ""),
            ("X=on\nif true; then\nX=off\nfi\n", ""),
            ("OTHER=off\nX=$OTHER\n", ""),
            ("X=$(echo on)\n", ""),
            ("X=on\nX=off true\n", ""),
            ("X=(on)\n", ""),
            ("X=o\nX+=n\n", ""),
            ("X=on\ndeclare +x X\n", ""),
            ("X=off\nfalse\n", ""),
            ("X=off\nset -e\nfalse\n", ""),
            ("X=off\nif\n", ""),
            ("X=off\n", "[ -e /nowhere ]"),
            ("X=on\nset -- 1 2 3\n", "X=off"),
            ("X=off\nexit 0\n", ""),
            ("X=off\nexec 3>/dev/null\n", ""),
            ("X=on\n", "X=off\nexec 3>/dev/null"),
        ],
    );
}

/// The same for texts that nobody chose.
#[test]
fn the_running_server_reads_any_text_as_a_start_does() {
    const PARTS: [&str; 28] = [
        "X=on", "X=off", "X=1", "X=0", "X=", "X", "Y=1", "Y='a b'", "export", "unset", "declare",
        "true", "false", "\n", "\n", "\n", "\n", ";", " ", " ", " ", "#", "\\\n", "\"", "'", "&&",
        "||", "$Y",
    ];
    let mut state: u64 = 5939;
    let mut any = |below: usize| {
        // SplitMix64.
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % below as u64) as usize
    };
    let texts: Vec<[String; 2]> = (0..60)
        .map(|n| {
            let length = 2 + any(8);
            let text: String = (0..length).map(|_| PARTS[any(PARTS.len())]).collect();
            match n % 4 {
                0 => ["X=on\n".to_string(), text],
                _ => ["X=on\n".to_string() + &text, String::new()],
            }
        })
        .collect();
    let texts: Vec<(&str, &str)> = texts.iter().map(|[a, b]| (&a[..], &b[..])).collect();
    read_alike("read-serve-any", &texts);
}

/// The harm: a second reading of the setting parts from the one that a start
/// and the running server share. The other files that name it are the lists of all
/// settings and features, which the load reads.
#[test]
fn the_setting_is_read_in_one_place() {
    fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if path.is_dir() && !["target", "tests"].contains(&name) {
                sources(&path, found);
            } else if path.extension().is_some_and(|end| end == "rs") {
                found.push(path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    sources(root, &mut files);
    let naming = |word: &str| {
        let mut found: Vec<String> = files
            .iter()
            // Tests alone, which name the features of a release's frozen list.
            .filter(|file| **file != root.join("xtask/src/relied/tests.rs"))
            .filter(|file| {
                let text = fs::read_to_string(file).unwrap();
                let product = tehas_core::testing::product_code(&text);
                let is_code = |line: &&str| !line.trim_start().starts_with("//");
                product
                    .lines()
                    .filter(is_code)
                    .any(|line| line.contains(word))
            })
            .map(|file| file.strip_prefix(root).unwrap().display().to_string())
            .collect();
        found.sort();
        found
    };
    assert_eq!(
        naming("\"TEHAS_READ_SERVER\""),
        [
            "core/src/features.rs",
            "core/src/settings/load.rs",
            "core/src/settings/rules.rs",
            "ops/src/read_serve/switch.rs"
        ]
    );
    assert_eq!(naming("\"read-interface\""), ["core/src/features.rs"]);
    // Nobody looks for the line in a text.
    assert_eq!(naming("TEHAS_READ_SERVER="), Vec::<String>::new());
}

#[test]
fn a_word_that_is_no_switch_is_78_and_named() {
    let host = Host::new("read-serve-word");
    host.switch("yes");
    host.refuses(78, "TEHAS_READ_SERVER");
}

/// The harm: an update takes the port of a gate that worked, or a server that
/// never comes up is started again every five seconds.
#[test]
fn a_gate_on_the_port_keeps_it_and_both_settings_are_named() {
    let host = Host::new("read-serve-gate");
    host.0.minimal(&["TEHAS_PLUGIN_GATE_ADDR=127.0.0.1:8083"]);
    host.refuses(78, "TEHAS_READ_SERVER is on and TEHAS_PLUGIN_GATE_ADDR");
    assert_eq!(host.seen("order"), "", "docker was asked");
    host.0.minimal(&["TEHAS_PLUGIN_GATE_ADDR=127.0.0.1:8095"]);
    host.starts();
}

/// Each line of the unit's service, comments left out. The harms: a flood at the
/// port takes the factory's processor and memory; a start that cannot work is
/// made every five seconds; a stop leaves a part that has the port.
#[test]
fn the_unit_has_its_bounds_and_ends_every_part() {
    let file = common::root().join("host/systemd/tehas-read.service");
    let unit = fs::read_to_string(file).unwrap();
    let (_, service) = unit.split_once("[Service]\n").unwrap();
    let (service, install) = service.split_once("\n[Install]\n").unwrap();
    let mut lines: Vec<&str> = service
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    lines.sort_unstable();
    let want = [
        "CPUQuota=50%",
        "ExecStart=/bin/bash -c \". %h/tehas/env.sh && exec %h/tehas/bin/tehasbot read serve\"",
        "MemoryMax=256M",
        "NoNewPrivileges=yes",
        "Restart=on-failure",
        "RestartPreventExitStatus=78",
        "RestartSec=5",
    ];
    assert_eq!(lines, want);
    assert_eq!(install, "WantedBy=default.target\n");
}

// --- what it refuses ---------------------------------------------------------

/// The harm: both doors show a secret alike, because its file was passed over
/// without a word.
#[test]
fn a_file_of_secrets_that_cannot_be_read_is_78_and_named() {
    let host = Host::new("read-serve-source");
    let file = host.own(".pi/agent/models.json", "{\"providers\": {");
    host.refuses(78, "models.json holds secrets and cannot be read");
    fs::remove_file(file).unwrap();
    host.starts();
}

/// The harm: a taken container talks to a program of the host.
#[test]
fn a_socket_in_a_folder_of_the_container_is_78_and_named() {
    let host = Host::of(World::short());
    for folder in ["live", "mcp", "logs", "read"] {
        let folder = host.0.home.join(folder);
        fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("s");
        let _listener = UnixListener::bind(&socket).unwrap();
        host.refuses(78, &format!("{socket:?} is a socket"));
        fs::remove_file(&socket).unwrap();
    }
    host.starts();
}

#[test]
fn an_address_that_is_none_is_78_and_a_program_or_a_pin_that_is_missing_is_1() {
    let host = Host::new("read-serve-missing");
    host.0.minimal(&["TEHAS_HOST_ADDR=factory.lan"]);
    // Harm: the journal kept the value, and a secret can stand there by mistake.
    host.refuses(78, "TEHAS_HOST_ADDR is not an address");
    host.0.minimal(&[]);
    host.0.home_file("versions.env", "");
    host.refuses(1, "run install.sh");
    fs::remove_file(host.0.home.join("libexec/tehas-read")).unwrap();
    // Such a server is started again and again. The way back to an older version
    // must see that it was started.
    fs::remove_dir(host.door()).unwrap();
    host.refuses(1, "run install.sh");
    assert!(host.door().is_dir());
}

/// The harm: the server that runs has the old mask, a second start that ended at once
/// has written down the new settings, and nobody is told.
#[test]
fn a_start_that_ends_leaves_what_the_server_before_it_wrote_down() {
    let host = Host::new("read-serve-again");
    let known = || fs::read_to_string(host.0.at().state(State::ReadMasked)).ok();
    fs::write(host.at("left"), "").unwrap();
    host.refuses(1, "could not remove the container tehas-read");
    assert_eq!(known(), None);
    fs::remove_file(host.at("left")).unwrap();
    host.starts();
    let first = known();
    assert!(first.is_some());
    host.own(".pi/agent/models.json", "{\"providers\": {}}");
    fs::write(host.at("left"), "").unwrap();
    host.refuses(1, "could not remove the container tehas-read");
    assert_eq!(known(), first);
    fs::remove_file(host.at("left")).unwrap();
    host.starts();
    assert_ne!(known(), first);
}

/// The harm: a server runs whose mask nobody can check later, for a reason that a
/// person has to mend.
#[test]
fn a_start_that_cannot_write_what_its_mask_is_made_from_starts_no_part() {
    let host = Host::new("read-serve-no-note");
    // No file can take the place of a folder that holds one.
    let note = host.0.at().state(State::ReadMasked);
    fs::create_dir_all(note.join("held")).unwrap();
    host.refuses(1, "could not write what the mask is made from");
}

/// The harm: a container that was left serves the port in place of the new one,
/// with the old mask.
#[test]
fn a_container_that_was_left_is_gone_before_the_front_starts() {
    let host = Host::new("read-serve-left");
    fs::write(host.at("left"), "").unwrap();
    host.refuses(1, "could not remove the container tehas-read");
    // Nothing in the list of a docker that failed is not "none left".
    fs::write(host.at("ps.fails"), "").unwrap();
    host.refuses(1, "docker does not list its containers");
    fs::remove_file(host.at("ps.fails")).unwrap();
    fs::remove_file(host.at("left")).unwrap();
    host.starts();
    let order = host.seen("order");
    let order: Vec<&str> = order.lines().collect();
    assert_eq!(order, ["info", "rm", "ps", "front", "run", "rm"]);
    let calls = host.0.calls(DOCKER_BIN);
    has(&calls, "rm -f tehas-read\n");
    has(&calls, "ps -a --filter name=^/?tehas-read$ --format");
}

/// The harm: the part that takes every stranger's bytes holds the keys of the
/// factory in its environment.
#[test]
fn the_part_on_the_host_gets_its_words_and_no_setting() {
    let host = Host::new("read-serve-env");
    host.0.env("SOME_MODEL_TOKEN", "Zx5cVb7nMm2Lk4JhQ9Tr");
    host.starts();
    assert_eq!(host.seen("front.names"), "");
    let words = host.seen("front.words");
    let folder = host.door();
    let start = format!(
        "front --listen 127.0.0.1:8083 --folder {} --parent ",
        folder.display()
    );
    has(&words, &start);
}

// --- the look before the start ------------------------------------------------

const HOUR: i64 = 3600;

impl Host {
    fn read(&self) -> ReadFolder {
        ReadFolder::of(&self.0.at())
    }

    fn put_time(&self, at: i64) {
        let folder = self.read();
        let locked = folder.lock(COMES).unwrap();
        locked
            .write(ReadFile::Alive, alive_text(at).as_bytes())
            .unwrap();
    }

    /// The certificate and a key, made as a person makes them.
    fn with_a_key(name: &str) -> (Host, String) {
        let host = Host::new(name);
        host.done("read-cert", &["make"]);
        let words = ["make", "--name", "north", "--rights", "status", "--json"];
        let made = host.done("read-key", &words);
        let (_, key) = made.split_once("\"key\":\"").unwrap();
        (host, key.split('"').next().unwrap().to_string())
    }

    #[track_caller]
    fn done(&self, verb: &str, words: &[&str]) -> String {
        let run = self.0.tehas(verb, words);
        assert_eq!(run.rc, 0, "{verb} {words:?}");
        run.out
    }

    fn opens(&self, key: &str) -> bool {
        let header = format!("Bearer {key}");
        read_keys::check(&self.read(), Some(&header), now()).is_ok()
    }

    /// Whether a line of a private key of the folder stands in `text`.
    fn shows_a_private_key(&self, text: &str) -> bool {
        let file = fs::read_to_string(self.read().path(ReadFile::Current)).unwrap();
        let key = file.split("-----END PRIVATE KEY").next().unwrap();
        let mut lines = key.lines().skip(1).filter(|l| l.len() > 16).peekable();
        assert!(lines.peek().is_some());
        lines.any(|line| text.contains(line)) || text.contains("PRIVATE KEY")
    }
}

/// The harm: a factory that is switched on before it has a key does not start,
/// or has a key that nobody made.
#[test]
fn a_new_factory_starts_with_a_certificate_and_no_key() {
    let host = Host::new("read-serve-first");
    let run = host.starts();
    has(&run.out, "the read interface's first certificate is made");
    let current = fs::read(host.read().path(ReadFile::Current)).unwrap();
    assert!(!host.shows_a_private_key(&run.out));
    assert!(!host.shows_a_private_key(&host.seen("run.words")));
    assert!(!host.read().path(ReadFile::Keys).exists());
    has(&host.done("read-key", &["list"]), "no keys");
    // It is made once.
    lacks(&host.starts().out, "first certificate");
    let again = fs::read(host.read().path(ReadFile::Current)).unwrap();
    assert!(current == again, "the certificate was made anew");
}

/// The harm: every reader is locked out without a word.
#[test]
fn a_broken_certificate_is_78_and_stays_as_it_is() {
    let host = Host::new("read-serve-broken");
    host.starts();
    let path = host.read().path(ReadFile::Current);
    let half = fs::read(&path).unwrap()[..200].to_vec();
    fs::write(&path, &half).unwrap();
    host.refuses(78, "make a new one (tehas read-cert make)");
    assert!(fs::read(&path).unwrap() == half);
}

/// The harm: a machine that was restored takes old keys before a person has
/// come.
#[test]
fn an_old_state_keeps_the_port_shut_until_a_person_confirms_it() {
    let (host, key) = Host::with_a_key("read-serve-old");
    let old = now() - 2 * HOUR;
    host.put_time(old);
    host.refuses(78, "tehas read confirm");
    assert_eq!(host.read().written(), Written::At(old));
    has(&host.done("read", &["confirm"]), "confirmed");
    host.starts();
    assert!(host.opens(&key));
}

/// The harm: a key that was taken out is good again after a restore, though the
/// written steps were run.
#[test]
fn after_a_restore_the_steps_shut_out_the_old_keys_and_the_port_opens() {
    let (host, key) = Host::with_a_key("read-serve-restore");
    let old_pin = host.done("read-cert", &["show"]);
    host.put_time(now() - 2 * HOUR);
    host.refuses(78, "tehas help read-cert");
    host.done("read-key", &["remove", "--all"]);
    host.done("read-cert", &["make", "--replace"]);
    // The switch is not done.
    let run = host.0.tehas("read", &["confirm"]);
    assert_eq!(run.rc, 1, "{}", run.out);
    has(&run.out, "tehas read-cert switch --to ");
    let (_, pin) = run.out.split_once("--to ").unwrap();
    let pin = &pin[..64];
    lacks(&old_pin, pin);
    host.done("read-cert", &["switch", "--to", pin]);
    host.done("read", &["confirm"]);
    host.starts();
    assert!(!host.opens(&key));
}

/// The harm: the machine makes its own fresh time, or a certificate, and takes
/// old keys.
#[test]
fn with_keys_and_no_time_the_port_stays_shut_and_nothing_is_made() {
    let (host, _) = Host::with_a_key("read-serve-gone");
    let files = [ReadFile::Alive, ReadFile::Current].map(|file| host.read().path(file));
    for file in &files {
        fs::remove_file(file).unwrap();
    }
    host.refuses(78, "no written time");
    for file in &files {
        assert!(!file.exists(), "{file:?}");
    }
    host.put_time(now() + 20);
    host.starts();
}

/// The harm: a folder that stood open to every account is closed without a
/// word, and what was read or put there is trusted.
#[test]
fn a_folder_of_the_keys_that_others_can_open_is_78_and_not_mended() {
    let (host, _) = Host::with_a_key("read-serve-open");
    let folder = host.read().dir().to_path_buf();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o777)).unwrap();
    host.refuses(78, "the port stays shut");
    assert_eq!(mode(&folder), 0o777);
}

/// The harm: a stolen key that was taken out is good again with an old list.
#[test]
fn an_old_list_is_put_right_at_the_start_and_one_without_its_log_is_78() {
    let (host, key) = Host::with_a_key("read-serve-list");
    let list = host.read().path(ReadFile::Keys);
    let old = fs::read(&list).unwrap();
    host.done("read-key", &["remove", "--all"]);
    fs::write(&list, &old).unwrap();
    assert!(host.opens(&key));
    host.starts();
    assert!(!host.opens(&key));

    fs::write(&list, &old).unwrap();
    fs::remove_file(host.read().log_dir().join("keys.log")).unwrap();
    host.refuses(78, "tehas read-key list");
    assert!(!host.opens(&key));
}

/// The harm: a machine that starts before its clock is right stays without the
/// interface, or compares with a wrong time.
#[test]
fn it_waits_for_the_clock_with_the_port_shut() {
    let host = Host::new("read-serve-clock");
    // The clock is right from the fourth question on.
    host.0.stub(
        "timedatectl",
        r#"echo asked >>"$T/asked"
if [ "$(wc -l <"$T/asked")" -ge 4 ]; then echo yes; exit; fi
echo no
if [ -e "$T/front.pid" ]; then echo early >"$T/early"; fi"#,
    );
    let run = host.starts();
    has(&run.out, "until the system says that its clock is");
    assert!(host.seen("asked").lines().count() >= 4);
    assert!(!host.at("early").exists());
}

// --- how it ends --------------------------------------------------------------

/// The harm: systemd starts again and again what a start does not mend, or
/// leaves off what it does.
#[test]
fn a_78_of_either_part_is_passed_on_and_all_else_is_1() {
    let host = Host::new("read-serve-status");
    for (ends, status) in [("78", 78), ("0", 1), ("137", 1)] {
        fs::write(host.at("ends"), ends).unwrap();
        let run = host.starts();
        assert_eq!(run.rc, status, "{}", run.out);
        has(&run.out, "the read server's container ended");
    }
    for (ends, status) in [("78", 78), ("0", 1), ("3", 1)] {
        fs::write(host.at("front.ends"), ends).unwrap();
        let run = host.serve();
        assert_eq!(run.rc, status, "{}", run.out);
        has(&run.out, "the part on the host did not start");
        lacks(&host.seen("order"), "run");
    }
}

// --- the real part on the host --------------------------------------------------

/// The container's stand-in stays until it is removed. It can be removed only
/// some time after its start, as a container that is still being made has no
/// name yet.
const STAYS: &str = r#"#!/bin/bash
case "$1" in
rm) if [ -e "$T/made" ]; then : >"$T/gone"; fi ;;
run)
  rm -f "$T/made" "$T/gone"
  echo $$ >"$T/run.pid.new"; mv "$T/run.pid.new" "$T/run.pid"
  sleep 0.4
  : >"$T/made"
  while [ -d "$T" ] && [ ! -e "$T/gone" ]; do sleep 0.02; done
  exit 137 ;;
esac"#;

fn front_binary() -> PathBuf {
    static BUILT: Once = Once::new();
    common::built("tehas-mcp", &BUILT).with_file_name("tehas-read")
}

/// A port of 127.0.0.1 that no one else is given while the value lives. The
/// front can still take it: neither socket listens before it does.
fn own_port() -> (OwnedFd, SocketAddr) {
    use rustix::net::{sockopt, AddressFamily, SocketType};
    let kept = rustix::net::socket(AddressFamily::INET, SocketType::STREAM, None).unwrap();
    sockopt::set_socket_reuseaddr(&kept, true).unwrap();
    rustix::net::bind(&kept, &SocketAddr::from((Ipv4Addr::LOCALHOST, 0))).unwrap();
    let at = SocketAddr::try_from(rustix::net::getsockname(&kept).unwrap()).unwrap();
    assert_ne!(at.port(), tehas_core::read_front::PORT);
    (kept, at)
}

fn until<T>(what: &str, mut seen: impl FnMut() -> Option<T>) -> T {
    let from = Instant::now();
    loop {
        if let Some(found) = seen() {
            return found;
        }
        assert!(from.elapsed() < COMES, "{what} did not come");
        thread::sleep(Duration::from_millis(5));
    }
}

fn refuses(at: SocketAddr) -> bool {
    TcpStream::connect(at).is_err_and(|e| e.kind() == ErrorKind::ConnectionRefused)
}

fn is_there(pid: &str) -> bool {
    Path::new("/proc").join(pid.trim()).exists()
}

fn kill(pid: &str) {
    let ended = Command::new("kill").args(["-KILL", pid.trim()]).status();
    assert!(ended.unwrap().success());
}

/// Looks without a pause to speak of, each of which finds what `look` says.
fn looks(look: impl FnMut() -> Result<(), Bad> + Send + 'static) -> Looks {
    Looks {
        every: Duration::from_millis(20),
        apart: Duration::from_millis(1),
        look: Box::new(look),
    }
}

/// The two parts with the real front, ended by the thread's end.
struct Both {
    host: Host,
    _kept: OwnedFd,
    at: SocketAddr,
}

impl Both {
    fn new() -> Both {
        Both::of(Host::of(World::short()), STAYS)
    }

    fn of(host: Host, docker: &str) -> Both {
        host.0.stub(DOCKER_BIN, docker);
        host.front(&format!(
            "echo $$ >\"$T/front.pid\"\nexec '{}' \"$@\"",
            front_binary().display()
        ));
        let folder = host.door();
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        for name in ["live", "mcp", "logs", "read"] {
            let folder = host.0.home.join(name);
            fs::create_dir_all(&folder).unwrap();
            fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let (kept, at) = own_port();
        Both {
            host,
            _kept: kept,
            at,
        }
    }

    fn start(&self) -> JoinHandle<u8> {
        self.start_with(looks(|| Ok(())))
    }

    fn start_with(&self, looks: Looks) -> JoinHandle<u8> {
        self.start_noting(looks, masked::note)
    }

    fn start_noting(&self, looks: Looks, note: masked::Note) -> JoinHandle<u8> {
        for name in ["front.pid", "run.pid"] {
            let _ = fs::remove_file(self.host.at(name));
        }
        let run = read_serve::Run {
            home: self.host.0.home.display().to_string(),
            user: "1:1".to_string(),
            digest: digest(),
            cpus: "1".to_string(),
            private: vec![],
            sums: tehas_core::mask::sums_line_of(&[], &[7; 16]),
            settings: Default::default(),
            note,
        };
        let docker = self.host.at("bin").join(DOCKER_BIN).display().to_string();
        let at = self.at;
        thread::spawn(move || read_serve::run(&run, at, &docker, looks))
    }

    /// The process ids of the part on the host and of docker's client, once a
    /// client of the port has reached the server, which the test plays. Its
    /// connections stay open.
    fn serves(&self) -> (String, String, Vec<UnixStream>) {
        let door = self.host.door().join(SOCKET);
        let connect = || UnixStream::connect(&door).ok();
        let mut server = until("the front's socket", connect);
        let spare = until("the front's socket", connect);
        let mut client = until("the open port", || TcpStream::connect(self.at).ok());
        client.write_all(b"ask").unwrap();
        server.set_read_timeout(Some(COMES)).unwrap();
        let mut line = [0; LINE];
        server.read_exact(&mut line).unwrap();
        let from = Caller::read(&line).unwrap().address();
        assert_eq!(from, Ipv4Addr::LOCALHOST);
        let mut asked = [0; 3];
        server.read_exact(&mut asked).unwrap();
        assert_eq!(&asked, b"ask");
        let docker = until("the container's client", || {
            fs::read_to_string(self.host.at("run.pid")).ok()
        });
        (self.host.seen("front.pid"), docker, vec![server, spare])
    }
}

/// The harm: a port that takes connections with nobody behind it, or a
/// container that nobody watches.
#[test]
fn when_one_part_dies_the_other_is_ended_and_both_come_back() {
    let both = Both::new();
    // The container dies, and its connections seem to stay.
    let run = both.start();
    let (front, docker, _held) = both.serves();
    kill(&docker);
    assert_eq!(run.join().unwrap(), 1);
    assert!(!is_there(&front), "the part on the host lives on");
    assert!(refuses(both.at));

    // The part on the host dies while the container is still being made.
    let run = both.start();
    let (front, docker, _held) = both.serves();
    kill(&front);
    assert_eq!(run.join().unwrap(), 1);
    assert!(both.host.at("gone").exists(), "the container was left");
    assert!(!is_there(&docker), "the container's client lives on");
    assert!(refuses(both.at));

    let run = both.start();
    let (front, _, _held) = both.serves();
    kill(&front);
    run.join().unwrap();
}

/// The harm: on a full disk nobody can read the factory, or the server that runs is
/// judged by the note of the one before it.
#[test]
fn without_room_for_its_note_it_serves_and_the_older_note_is_gone() {
    let both = Both::new();
    let note = both.host.0.at().state(State::ReadMasked);
    let run = both.start();
    let (_, docker, _held) = both.serves();
    assert!(note.exists());
    kill(&docker);
    assert_eq!(run.join().unwrap(), 1);

    let run = both.start_noting(looks(|| Ok(())), |_, _| Err(ErrorKind::StorageFull.into()));
    let (_, docker, _held) = both.serves();
    assert!(!note.exists());
    kill(&docker);
    assert_eq!(run.join().unwrap(), 1);

    let run = both.start_noting(looks(|| Ok(())), |_, _| {
        Err(ErrorKind::PermissionDenied.into())
    });
    // One that serves all the same is a red here, and no wait without an end.
    until("the end of the command", || run.is_finished().then_some(()));
    assert_eq!(run.join().unwrap(), 1);
    assert!(!both.host.at("front.pid").exists(), "a part was started");
    assert!(refuses(both.at));
}

/// The harm: a start without end while another program has the port.
#[test]
fn a_port_that_is_taken_is_78_and_starts_no_container() {
    let both = Both::new();
    let taken = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let both = Both {
        at: taken.local_addr().unwrap(),
        ..both
    };
    assert_eq!(both.start().join().unwrap(), 78);
    assert!(!both.host.at("run.pid").exists());
}

// --- both real parts --------------------------------------------------------------

/// `run` starts the container's program as this process, with the folders of
/// its mounts in their places in the arguments. The rest is [`DOCKER`]'s.
const RUNS_IT: &str = r#"case "$1" in
info) echo 2 ;;
run)
  mounts=() given=("$@")
  for ((i = 0; i < ${#given[@]}; i++)); do
    [ "${given[i]}" != -v ] || mounts+=("${given[i + 1]}")
    [ "${given[i]}" != serve ] || break
  done
  words=()
  for word in "${given[@]:i}"; do
    if [ "$word" = /tehas ]; then word=$T/home/tehas; fi
    for mount in "${mounts[@]}"; do
      IFS=: read -r from to _ <<<"$mount"
      if [[ $word == "$to"/* ]]; then word=$from${word#"$to"}; fi
    done
    words+=("$word")
  done
  exec env -i TEHAS_MCP_MASK="$TEHAS_MCP_MASK" "$(cat "$T/program")" "${words[@]}" ;;
esac"#;

/// What an HTTPS client gets, and the status on a line of its own.
fn ask(more: &[&str]) -> String {
    let out = Command::new("curl")
        .args(["-sSk", "--noproxy", "*", "--max-time", "20"])
        .args(["-w", "\n%{http_code}"])
        .args(more)
        .output()
        .unwrap();
    let said = [out.stdout, out.stderr].concat();
    String::from_utf8_lossy(&said).into_owned()
}

/// The whole of it in a new folder, through the command and both real programs:
/// it makes its certificate, has no key, opens its port and knows nobody. The harm:
/// the first start waits for a key, or without one lets everyone read.
#[test]
fn in_a_new_folder_with_no_key_it_starts_and_refuses_everything() {
    let host = Host::of(World::short());
    let program = front_binary().display().to_string();
    host.0.stub(DOCKER_BIN, RUNS_IT);
    fs::write(host.at("program"), &program).unwrap();
    // The command names the interface's own port. A test never opens that one.
    let (_kept, at) = own_port();
    host.front(&format!(
        "echo $$ >\"$T/front.pid\"\n[ \"$3\" = 127.0.0.1:8083 ] || exit 99\nexec '{program}' \"${{@:1:2}}\" {at} \"${{@:4}}\""
    ));
    let front = host.at("front.pid");
    let asked = thread::spawn(move || {
        until("the open port", || TcpStream::connect(at).ok());
        let key = format!("Authorization: Bearer {}", "k".repeat(43));
        let mut said = Vec::new();
        for route in ["status", "issues", "nothing"] {
            let url = format!("https://{at}/v1/{route}");
            said.extend([ask(&[&url]), ask(&["-H", &key, &url])]);
        }
        kill(&fs::read_to_string(front).unwrap());
        said
    });
    let run = host.serve();
    for said in asked.join().unwrap() {
        assert!(said.ends_with("\n401"), "{said}\n{}", run.out);
        has(&said, "no-key");
    }
    assert_eq!(run.rc, 1, "{}", run.out);
    assert!(refuses(at));
    assert!(!host.0.home.join("read/keys.json").exists());
}

// --- the look while it runs ------------------------------------------------------

fn is_bad(why: &str) -> Result<(), Bad> {
    Err(Bad::State(why.to_string()))
}

/// The harm: a command at work, which one look can catch, takes the interface
/// from every reader.
#[test]
fn one_bad_look_closes_nothing_and_two_close_the_port_with_78() {
    let both = Both::new();
    let count = Arc::new(AtomicUsize::new(0));
    let (shut, seen) = (Arc::new(AtomicUsize::new(0)), count.clone());
    let is_shut = shut.clone();
    let run = both.start_with(looks(move || {
        let n = seen.fetch_add(1, Ordering::SeqCst);
        if n % 2 == 0 || is_shut.load(Ordering::SeqCst) > 0 {
            is_bad("a bad look")
        } else {
            Ok(())
        }
    }));
    let (front, docker, _held) = both.serves();
    let from = count.load(Ordering::SeqCst);
    until("ten more looks", || {
        (count.load(Ordering::SeqCst) > from + 10).then_some(())
    });
    assert!(!run.is_finished(), "one bad look ended it");
    TcpStream::connect(both.at).unwrap();

    shut.store(1, Ordering::SeqCst);
    assert_eq!(run.join().unwrap(), 78);
    assert!(refuses(both.at));
    assert!(!is_there(&front) && !is_there(&docker));
}

/// The harm: a machine that was saved with its memory wakes with the port open
/// and takes old keys.
#[test]
fn a_clock_that_jumps_while_it_runs_closes_the_port_and_writes_no_time() {
    let both = Both::new();
    both.host.done("read-cert", &["make"]);
    let begun = now();
    let ahead = Arc::new(AtomicI64::new(60));
    let jump = ahead.clone();
    let clock = Clock {
        now: Box::new(move || begun + jump.load(Ordering::SeqCst)),
        synchronised: Box::new(|| true),
    };
    let home = both.host.0.home.display().to_string();
    let run = both.start_with(Looks {
        every: Duration::from_millis(20),
        apart: Duration::from_millis(1),
        ..Looks::of(&home, clock)
    });
    let (_front, _docker, _held) = both.serves();
    let written = |at: i64| (both.host.read().written() == Written::At(at)).then_some(());
    until("the written time", || written(begun + 60));
    ahead.store(120, Ordering::SeqCst);
    until("the next written time", || written(begun + 120));
    assert!(!run.is_finished());

    ahead.store(120 + 2 * HOUR, Ordering::SeqCst);
    // A port that stays open is a red here, and no wait without an end.
    until("the end of the command", || run.is_finished().then_some(()));
    assert_eq!(run.join().unwrap(), 78);
    assert!(refuses(both.at));
    assert_eq!(both.host.read().written(), Written::At(begun + 120));
}

/// The harm: a health run while the container still starts is taken for the container.
/// The port opens with nobody behind it, and a second later the start is over.
#[test]
fn a_health_run_during_a_start_opens_no_port_and_ends_nothing() {
    let both = Both::new();
    let run = both.start_with(looks(|| Ok(())));
    let door = both.host.door().join(SOCKET);
    until("the front's socket", || door.exists().then_some(()));
    let health = both.host.0.sh("\"$T/tree/bin/tehasbot\" health");
    let said = fs::read_to_string(both.host.0.at().live(tehas_core::home::Live::Health));
    let said: serde_json::Value = serde_json::from_str(&said.expect(&health.out)).unwrap();
    assert_eq!(said["checks"]["read"]["on"], true, "it did not ask: {said}");
    // Longer than the front waits for a server that has gone.
    thread::sleep(Duration::from_millis(1500));
    assert!(refuses(both.at), "the port is open with nobody behind it");
    assert!(!run.is_finished(), "the start is over");
    let (front, _, _held) = both.serves();
    kill(&front);
    run.join().unwrap();
}

/// The harm: a container that died leaves the port open for as long as a look
/// waits for a lock or a disk.
#[test]
fn a_look_that_takes_long_does_not_delay_the_watch() {
    let both = Both::new();
    let (hold, held) = mpsc::channel::<()>();
    let (tell, looking) = mpsc::channel();
    let run = both.start_with(looks(move || {
        let _ = tell.send(());
        let _ = held.recv();
        Ok(())
    }));
    let (front, docker, _held) = both.serves();
    looking.recv_timeout(COMES).unwrap();
    until("the container", || {
        both.host.at("made").exists().then_some(())
    });
    kill(&docker);
    until("the end", || run.is_finished().then_some(()));
    assert_eq!(run.join().unwrap(), 1);
    assert!(!is_there(&front));
    assert!(refuses(both.at));
    drop(hold);
}

// --- the whole of it, but for docker -----------------------------------------------

/// The container's stand-in is the real server, on the same home.
const SERVES: &str = r#"#!/bin/bash
case "$1" in
rm) if [ -s "$T/run.pid" ]; then kill -KILL "$(cat "$T/run.pid")" 2>/dev/null; fi ;;
run)
  echo $$ >"$T/run.pid"
  exec "$(cat "$T/server")" serve --home "$(cat "$T/home.name")" --front "$(cat "$T/door.name")" ;;
esac"#;

/// The words of [`SERVES`] and [`PINNED`].
fn serves_from(host: &Host, door: &Path) {
    let texts = [
        ("server", front_binary()),
        ("home.name", host.0.home.clone()),
        ("door.name", door.to_path_buf()),
    ];
    for (name, path) in texts {
        fs::write(host.at(name), path.display().to_string()).unwrap();
    }
}

/// The answer to a request, by curl, empty without one. The header goes to it
/// on its input.
fn answer_of(at: SocketAddr, header: Option<&str>) -> String {
    answer_at(at, "/v1/status", header)
}

fn answer_at(at: SocketAddr, address: &str, header: Option<&str>) -> String {
    let mut curl = Command::new("curl")
        .args(["-q", "-s", "-k", "--noproxy", "*", "--max-time", "10"])
        .args(["-K", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut asked = format!("url = \"https://{at}{address}\"\n");
    if let Some(header) = header {
        asked.push_str(&format!("header = \"Authorization: Bearer {header}\"\n"));
    }
    let mut input = curl.stdin.take().unwrap();
    input.write_all(asked.as_bytes()).unwrap();
    drop(input);
    let out = curl.wait_with_output().unwrap();
    String::from_utf8(out.stdout).unwrap()
}

/// The harm: a factory that was only just switched on answers someone.
#[test]
fn a_new_factory_refuses_every_request_until_a_key_is_made() {
    let host = Host::of(World::short());
    host.starts();
    serves_from(&host, &host.door().join(SOCKET));
    let both = Both::of(host, SERVES);
    let run = both.start();
    let refusal = include_str!("../../api/read-problem.no-key.json");
    let refusal: serde_json::Value = serde_json::from_str(refusal).unwrap();
    let is_refused = |header: Option<&str>| {
        let answer: serde_json::Value =
            serde_json::from_str(&answer_of(both.at, header)).unwrap_or_default();
        answer == refusal
    };
    until("the first answer", || is_refused(None).then_some(()));
    let nobodys = format!("{}0a1b2c3d_{}", read_keys::PREFIX, "x".repeat(43));
    for header in ["", "x", &nobodys] {
        assert!(is_refused(Some(header)));
    }
    // So the refusal is not what every request gets.
    let words = ["make", "--name", "north", "--rights", "status", "--json"];
    let made = both.host.done("read-key", &words);
    let (_, key) = made.split_once("\"key\":\"").unwrap();
    let answer = answer_of(both.at, key.split('"').next());
    assert!(!answer.is_empty() && !answer.contains("no-key"));
    kill(&both.host.seen("run.pid"));
    assert_eq!(run.join().unwrap(), 1);
}

/// The harm: nobody hears the container any more, every log is refused until a
/// person comes, and nothing says so. A new start mends it.
#[test]
fn a_container_that_says_nothing_any_more_is_started_anew() {
    let quiet = STAYS.replace("sleep 0.4", "exec >&-; sleep 0.4");
    let both = Both::of(Host::of(World::short()), &quiet);
    let run = both.start();
    until("the end", || run.is_finished().then_some(()));
    assert_eq!(run.join().unwrap(), 1);
    assert!(refuses(both.at));
    assert!(!is_there(&both.host.seen("front.pid")));
}

/// The harm: a log goes out, and nobody can say later which key read it. Through
/// both real programs: the server asks on its output and hears on its input.
#[test]
fn a_log_is_given_only_when_it_is_written_down_who_reads_it() {
    let host = Host::of(World::short());
    host.starts();
    serves_from(&host, &host.door().join(SOCKET));
    let home = host.0.home.clone();
    let both = Both::of(host, SERVES);
    let name = "work-7-261021-100000.jsonl.err";
    fs::write(home.join("logs").join(name), "a line of it\n").unwrap();
    let t = iso(now() - 600);
    let head =
        serde_json::json!({"api": 1, "days": 30, "generatedAt": t, "sessions": SESSIONS_SHAPE});
    let run = serde_json::json!({"id": "work-7-1792485967", "kind": "work", "issue": 7,
        "started": t, "logs": [{"word": "err", "name": name, "bytes": 1}]});
    fs::write(home.join("mcp/sessions.jsonl"), format!("{head}\n{run}\n")).unwrap();
    let words = [
        "make",
        "--name",
        "north",
        "--rights",
        "logs,events",
        "--json",
    ];
    let made = both.host.done("read-key", &words);
    let made: serde_json::Value =
        serde_json::from_str(&made[made.find('{').unwrap()..=made.rfind('}').unwrap()]).unwrap();
    let (id, key) = (made["id"].as_str().unwrap(), made["key"].as_str());

    let runs = both.start();
    let log = || answer_at(both.at, "/v1/runs/work-7-1792485967/logs/err", key);
    until("the log", || log().contains("a line of it").then_some(()));
    let kept = fs::read_dir(home.join("read-log")).unwrap();
    let kept = kept.map(|e| e.unwrap().path());
    let is_day = |p: &PathBuf| p.to_string_lossy().contains("/access-2");
    let kept: Vec<PathBuf> = kept.filter(is_day).collect();
    let line = fs::read_to_string(&kept[0]).unwrap();
    has(
        &line,
        &format!("\"key\":\"{id}\",\"run\":\"work-7-1792485967\",\"file\":\"err\""),
    );
    assert_eq!((line.lines().count(), mode(&kept[0])), (1, 0o600));
    kill(&both.host.seen("run.pid"));
    runs.join().unwrap();

    // It cannot be written: no log, and the other route goes on.
    fs::set_permissions(&kept[0], fs::Permissions::from_mode(0o644)).unwrap();
    let runs = both.start();
    let refused = until("a refusal", || Some(log()).filter(|said| !said.is_empty()));
    has(&refused, ":no-source\"");
    has(&refused, "\"source\":\"read-log\"");
    lacks(&answer_at(both.at, "/v1/decisions", key), "read-log");
    kill(&both.host.seen("run.pid"));
    assert_eq!(runs.join().unwrap(), 1);
}

// --- another folder in the place of one that the container has ----------------------

/// As [`SERVES`], but it holds the home and not its name, as a mount does.
const PINNED: &str = r#"#!/bin/bash
case "$1" in
rm) if [ -s "$T/run.pid" ]; then kill -KILL "$(cat "$T/run.pid")" 2>/dev/null; fi ;;
run)
  echo $$ >"$T/run.pid"
  cd "$(cat "$T/home.name")" || exit 9
  exec "$(cat "$T/server")" serve --home /proc/self/cwd --front "/proc/self/cwd/$(cat "$T/door.name")" ;;
esac"#;

fn copied(from: &Path, to: &Path) {
    let done = Command::new("cp").arg("-a").args([from, to]).status();
    assert!(done.unwrap().success());
}

/// The harm: a key that is taken out goes on reading, for the server has a
/// folder that no command changes any more.
#[test]
fn a_home_put_in_the_place_of_the_servers_closes_the_port() {
    let host = Host::of(World::short());
    host.starts();
    let words = ["make", "--name", "north", "--rights", "status", "--json"];
    let made = host.done("read-key", &words);
    let (_, key) = made.split_once("\"key\":\"").unwrap();
    let key = key.split('"').next().unwrap();
    let door = host.door().join(SOCKET);
    serves_from(&host, door.strip_prefix(&host.0.home).unwrap());
    let both = Both::of(host, PINNED);
    let home = both.host.0.home.clone();
    let run = both.start_with(Looks {
        every: Duration::from_millis(100),
        ..Looks::of(&home.display().to_string(), Clock::of_host())
    });
    let is_good = || {
        let answer = answer_of(both.at, Some(key));
        !answer.is_empty() && !answer.contains("no-key")
    };
    until("the first answer", || is_good().then_some(()));

    let (copy, aside) = (home.with_extension("copy"), home.with_extension("aside"));
    copied(&home, &copy);
    fs::rename(&home, &aside).unwrap();
    fs::rename(&copy, &home).unwrap();
    both.host.done("read-key", &["remove", "--all"]);
    until("the end of the key", || (!is_good()).then_some(()));
    // A new start mends it.
    assert_eq!(run.join().unwrap(), 1);
    assert!(refuses(both.at));
}

/// The harm: a folder that is changed after the look and before the mount is
/// taken for the one that was looked at.
#[test]
fn a_folder_changed_while_the_parts_start_closes_the_port() {
    let both = Both::new();
    let read = both.host.0.home.join("read");
    // The part on the host starts before the container.
    both.host.front(&format!(
        "echo $$ >\"$T/front.pid\"\nmv '{0}' '{0}.aside' && mkdir -m 700 '{0}'\nexec '{1}' \"$@\"",
        read.display(),
        front_binary().display()
    ));
    let run = both.start();
    until("the end", || run.is_finished().then_some(()));
    assert_eq!(run.join().unwrap(), 1);
    assert!(refuses(both.at));
}

/// The harm: what came into a folder after the start's look is looked at a
/// minute later.
#[test]
fn it_looks_as_soon_as_the_container_starts() {
    let both = Both::new();
    let run = both.start_with(Looks {
        every: Duration::from_secs(3600),
        ..looks(|| is_bad("a bad look"))
    });
    until("the end", || run.is_finished().then_some(()));
    assert_eq!(run.join().unwrap(), 78);
}
