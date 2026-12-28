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
use std::sync::Once;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tehas_core::features::TEST_VAR;
use tehas_core::home::Socket;
use tehas_core::read_front::{Caller, LINE, SOCKET};
use tehas_core::testing::write_exe;
use tehas_ops::read_serve;

/// For what must come: long, so that a busy machine is no failure.
const COMES: Duration = Duration::from_secs(20);

/// `$T/order` has a word for each start of a part and each call of docker.
/// `run` ends at once with the status in `$T/ends`, 0 without one. A removal
/// says when the part on the host is still there.
const DOCKER: &str = r#"echo "$1" >>"$T/order"
case "$1" in
info) cat "$T/processors" ;;
ps) if [ -e "$T/left" ]; then echo tehas-read; fi ;;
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
        fs::write(host.at("processors"), "32\n").unwrap();
        host.front(FRONT);
        let pins = format!("CADDY_VERSION=2.8.4\nCADDY_DIGEST={}\n", digest());
        host.0.home_file("versions.env", &pins);
        // The interface is still being built: a test names it.
        host.0.env(TEST_VAR, "read-interface");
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
        let text = format!("#!/bin/bash\nT='{}'\n{body}\n", self.0.t().display());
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
        self.0.sh("\"$T/tree/bin/tehasbot\" read serve")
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
        "run --rm --init --name tehas-read --user {user}:{group} --network none --read-only \
         --cap-drop ALL --security-opt no-new-privileges:true --memory 256m --pids-limit 128 \
         --cpus 2 --log-opt max-size=10m --log-opt max-file=2 \
         -v {live}:/tehas/live:ro -v {home}/mcp:/tehas/mcp:ro \
         -v {home}/logs:/tehas/logs:ro -v {home}/read:/tehas/read:ro \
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
    let made = ["mcp", "read"].map(|name| host.0.home.join(name));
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
    assert!(!host.0.home.join("read").exists());
    host.switch("1");
    host.starts();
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
    host.refuses(78, "TEHAS_HOST_ADDR");
    host.0.minimal(&[]);
    host.0.home_file("versions.env", "");
    host.refuses(1, "run install.sh");
    fs::remove_file(host.0.home.join("libexec/tehas-read")).unwrap();
    host.refuses(1, "run install.sh");
}

/// The harm: a container that was left serves the port in place of the new one,
/// with the old mask.
#[test]
fn a_container_that_was_left_is_gone_before_the_front_starts() {
    let host = Host::new("read-serve-left");
    fs::write(host.at("left"), "").unwrap();
    host.refuses(1, "could not remove the container tehas-read");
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

/// The two parts with the real front, ended by the thread's end.
struct Both {
    host: Host,
    _kept: OwnedFd,
    at: SocketAddr,
}

impl Both {
    fn new() -> Both {
        let host = Host::of(World::short());
        host.0.stub(DOCKER_BIN, STAYS);
        host.front(&format!(
            "echo $$ >\"$T/front.pid\"\nexec '{}' \"$@\"",
            front_binary().display()
        ));
        let folder = host.door();
        fs::create_dir_all(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
        let (kept, at) = own_port();
        Both {
            host,
            _kept: kept,
            at,
        }
    }

    fn start(&self) -> JoinHandle<u8> {
        for name in ["front.pid", "run.pid"] {
            let _ = fs::remove_file(self.host.at(name));
        }
        let run = read_serve::Run {
            home: self.host.0.home.display().to_string(),
            user: "1:1".to_string(),
            digest: digest(),
            cpus: "1".to_string(),
            private: vec![],
            sums: "none".to_string(),
        };
        let docker = self.host.at("bin").join(DOCKER_BIN).display().to_string();
        let at = self.at;
        thread::spawn(move || read_serve::run(&run, at, &docker))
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
/// it has a certificate and no key, opens its port and knows nobody. The harm:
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
    let made = host.0.tehas("read-cert", &["make"]);
    assert_eq!(made.rc, 0, "{}", made.out);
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
