//! `tehasbot read serve`: the read interface's server, run by its unit
//! (docs/specs/2026-12-24-read-interface.md, "The shape of it").
//!
//! It starts two parts and is there while both are: `tehas-read front` on the
//! host, which has the port, and `tehas-read serve` in a container without a
//! network. When one ends, the other is ended too. What the container says of
//! its requests is written down here ([`keeper`]).
//!
//! The container is a security boundary: every argument of it is [`run_args`]
//! and pinned below and in console/tests/read_serve.rs.
//!
//! The port opens on a state that a look calls good ([`look`]). It is looked at
//! each minute, and a bad state closes the port. So does the setting once it is
//! off ([`switch`]).
//!
//! Exit: 0 it is off or was switched off since, 78 what a new start does not mend, 64 another word, 1 all
//! else: the two parts do not end by themselves, and a new start waits for the
//! clock.

mod book;
pub(crate) mod keeper;
pub mod look;
pub mod masked;
pub mod switch;
pub(crate) mod tidy;

use std::env;
use std::fs;
use std::io;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use rustix::fd::{AsFd, OwnedFd};
use rustix::io::Errno;
use rustix::net::{connect, socket_with, AddressFamily, SocketAddrUnix, SocketFlags, SocketType};
use rustix::process::{pidfd_open, Pid, PidfdFlags};
use tehas_core::exit;
use tehas_core::home::{Home, Socket};
use tehas_core::read_folder::ReadFolder;
use tehas_core::read_front::{MOUNT, PORT, SOCKET};
use tehas_core::{mask, sandbox, settings, time};

use crate::{mcp, read_cert};
use keeper::Keeping;
use look::{Clock, Looks, Mounted, Watching};
use switch::Switch;

const NAME: &str = "tehas-read";
/// How long a container whose output has ended has to end itself.
const ENDS_WITHIN: Duration = Duration::from_secs(5);
/// Where the container has the four folders, under their names in the home.
const HOME_MOUNT: &str = "/tehas";
/// The folder of the runs' snapshot, and in it that of the tickets.
const RUNS: &str = "mcp";
const TICKETS: &str = "tickets";
/// How long the front may take until its socket is there.
const FRONT_WITHIN: Duration = Duration::from_secs(10);
/// How long the container is removed again and again until its client has
/// ended. The client is killed then.
const REMOVED_WITHIN: Duration = Duration::from_secs(30);

fn say(line: &str) {
    eprintln!("tehas: {line}");
}

/// Why it did not start, with the exit status.
type Refused = (u8, String);

fn failed(why: String) -> Refused {
    (exit::FAILED, why)
}

fn unusable(why: String) -> Refused {
    (exit::SETTINGS, why)
}

/// What the container is started from.
pub struct Run {
    pub home: String,
    pub user: String,
    pub digest: String,
    pub cpus: String,
    /// The names of this host that the mask hides.
    pub private: Vec<String>,
    /// The sums of the secret values it hides: by name, never an argument.
    pub sums: String,
    /// The files that both were made from, as they were then.
    pub settings: masked::Changes,
    /// Writes them down: [`masked::note`], but for a test that has no full disk.
    pub note: masked::Note,
}

/// The four folders that the container reads, by their names in the home.
fn folders(home: &str) -> [PathBuf; 4] {
    let layout = Home::of_text(home);
    let named = |name: &str| PathBuf::from(format!("{home}/{name}"));
    [
        layout.live_dir(),
        named(RUNS),
        named("logs"),
        layout.read_dir(),
    ]
}

/// Every argument the container gets. A change here widens or narrows what a
/// reader from outside can reach.
pub fn run_args(run: &Run) -> Vec<String> {
    let home = Home::of_text(&run.home);
    let mut args: Vec<String> = [
        "run",
        "--rm",
        "--init",
        // Its input tells it which log may be given, see `keeper`.
        "--interactive",
        "--name",
        NAME,
        "--user",
        &run.user,
        "--network",
        "none",
        "--read-only",
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges:true",
        "--memory",
        "256m",
        // Without it docker gives as much swap beside it.
        "--memory-swap",
        "256m",
        "--pids-limit",
        "128",
        "--cpus",
        &run.cpus,
        "--log-opt",
        "max-size=10m",
        "--log-opt",
        "max-file=2",
    ]
    .map(str::to_string)
    .to_vec();
    for (folder, name) in folders(&run.home)
        .iter()
        .zip(["live", RUNS, "logs", "read"])
    {
        args.push("-v".to_string());
        args.push(format!("{}:{HOME_MOUNT}/{name}:ro", folder.display()));
    }
    // An empty folder over the tickets, with their bodies: no route reads them.
    args.push("--tmpfs".to_string());
    args.push(format!(
        "{HOME_MOUNT}/{RUNS}/{TICKETS}:ro,noexec,nosuid,nodev,size=4k"
    ));
    args.extend(
        [
            "-v",
            &format!("{}/libexec/tehas-read:/tehas-read:ro", run.home),
            "-v",
            &format!(
                "{}:{MOUNT}:ro",
                home.socket_dir(Socket::ReadFront).display()
            ),
            "-e",
            "TEHAS_MCP_MASK",
            "--entrypoint",
            "/tehas-read",
            &format!("caddy@{}", run.digest),
            "serve",
            "--home",
            HOME_MOUNT,
            "--front",
            &format!("{MOUNT}/{SOCKET}"),
        ]
        .map(str::to_string),
    );
    for name in &run.private {
        args.push("--private".to_string());
        args.push(name.clone());
    }
    args
}

/// At most two processors, and at most half of the host's.
fn cpus(of_host: u32) -> String {
    format!("{}", f64::from(of_host.min(4)) / 2.0)
}

/// Docker's own count: this process may itself be bound to fewer.
fn processors(docker: &str) -> Result<u32, Refused> {
    mcp::stdout_of(docker, &["info", "--format", "{{.NCPU}}"])
        .and_then(|count| count.trim().parse().ok())
        .filter(|count| *count > 0)
        .ok_or(failed(
            "docker does not say how many processors it has".to_string(),
        ))
}

/// Whether the folders may be given to the container. Read only does not close
/// a socket or a named pipe: it can connect to the one and write into the
/// other. So one of either refuses them, by its name, and so does a folder
/// that cannot be looked through.
///
/// Links are not followed, but for the folders themselves: they lead nowhere
/// else in the container.
pub fn holds_no_socket(folders: &[PathBuf]) -> Result<(), String> {
    let mut left = folders.to_vec();
    while let Some(folder) = left.pop() {
        let unread = |e: io::Error| format!("could not look through {folder:?}: {e}");
        for entry in match fs::read_dir(&folder) {
            Ok(entries) => entries,
            // Gone since it was named: a workspace's log, a rotated file.
            Err(e) if e.kind() == io::ErrorKind::NotFound && !folders.contains(&folder) => continue,
            Err(e) => return Err(unread(e)),
        } {
            let entry = entry.map_err(unread)?;
            let kind = match entry.file_type() {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                kind => kind.map_err(unread)?,
            };
            if kind.is_dir() {
                left.push(entry.path());
            } else if kind.is_socket() || kind.is_fifo() {
                let what = if kind.is_fifo() {
                    "named pipe"
                } else {
                    "socket"
                };
                return Err(format!(
                    "{:?} is a {what}, which the read server's container could use: remove it",
                    entry.path()
                ));
            }
        }
    }
    Ok(())
}

/// The account the container runs as. Without its two numbers it would run as
/// root.
fn user() -> Result<String, Refused> {
    let user = sandbox::user();
    let number = |id: &str| id.parse::<u32>().is_ok();
    match user.split_once(':') {
        Some((id, group)) if number(id) && number(group) => Ok(user),
        _ => Err(failed("id does not say who runs this".to_string())),
    }
}

/// The address the front listens on.
fn listen(addr: &str) -> Result<SocketAddr, Refused> {
    let host = addr.trim_start_matches('[').trim_end_matches(']');
    let ip = match host {
        "" => IpAddr::V4(Ipv4Addr::LOCALHOST),
        host => host.parse().map_err(|_| {
            unusable(format!(
                "{} is not an address",
                tehas_core::settings::named("TEHAS_HOST_ADDR", addr)
            ))
        })?,
    };
    Ok(SocketAddr::new(ip, PORT))
}

/// Whether it is to run, for what the setting says ([`switch::given`]). The gate of
/// the plugins keeps the port when its address names it, as an update must not
/// begin to refuse a setting that worked.
fn is_on(said: Option<bool>, gate: &str) -> Result<bool, Refused> {
    match said {
        Some(false) => return Ok(false),
        Some(true) => {}
        None => {
            return Err(unusable(
                "TEHAS_READ_SERVER is on or off (in ~/.config/tehas/env)".to_string(),
            ))
        }
    }
    if gate
        .rsplit_once(':')
        .and_then(|(_, port)| port.parse().ok())
        == Some(PORT)
    {
        return Err(unusable(format!(
            "TEHAS_READ_SERVER is on and TEHAS_PLUGIN_GATE_ADDR names the read server's port {PORT}: give the gate another port, or set TEHAS_READ_SERVER to off"
        )));
    }
    Ok(true)
}

fn prepare(home: &str, docker: &str) -> Result<Run, Refused> {
    if let Some(file) = mask::unreadable_sources().first() {
        return Err(unusable(format!(
            "{} holds secrets and cannot be read, so a log could show them",
            file.display()
        )));
    }
    // Before all that a new start can mend: the way back to an older version
    // knows by this folder that a server may run (update/back.rs).
    let door = Home::new(home).socket_dir(Socket::ReadFront);
    mcp::snapshot_dir(&door).map_err(failed)?;
    let program = front_program(home);
    if !tehas_core::file::runnable(&program) {
        return Err(failed(format!("no {}: run install.sh", program.display())));
    }
    let digest = mcp::image(home).map_err(failed)?;
    let [live, runs, logs, read] = folders(home);
    // Made here, so Docker does not make one as root.
    for open in [&live, &logs] {
        fs::create_dir_all(open)
            .map_err(|e| failed(format!("could not make {}: {e}", open.display())))?;
    }
    // The second too: Docker cannot make the place for a mount in a folder that
    // it has mounted read only.
    for private in [&runs, &runs.join(TICKETS)] {
        mcp::snapshot_dir(private).map_err(failed)?;
    }
    // One that is there is not mended: what stood open may have been read, and
    // the look refuses it.
    if fs::symlink_metadata(&read).is_err() {
        mcp::snapshot_dir(&read).map_err(failed)?;
    }
    // Before the mask is made, see `masked`.
    let set = |name: &str| PathBuf::from(env::var(name).unwrap_or_default());
    let settings = masked::now(&set("HOME"), &set("TEHAS_INSTANCE_DIR"));
    let (private, sums) = mcp::masked().map_err(failed)?;
    say(&format!(
        "the read server hides {} secret values and {} names of this host",
        mask::values_in(&sums),
        private.len()
    ));
    Ok(Run {
        home: home.to_string(),
        user: user()?,
        digest,
        cpus: cpus(processors(docker)?),
        private,
        sums,
        settings,
        note: masked::note,
    })
}

fn front_program(home: &str) -> PathBuf {
    Path::new(home).join("libexec/tehas-read")
}

fn quiet(docker: &str, words: &[&str]) -> bool {
    Command::new(docker)
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

/// A container of this name that was left. It must be gone before the front
/// has a socket, or it would serve the port.
fn no_container(docker: &str) -> Result<(), Refused> {
    quiet(docker, &["rm", "-f", NAME]);
    let filter = format!("name=^/?{NAME}$");
    let left = mcp::stdout_of(
        docker,
        &["ps", "-a", "--filter", &filter, "--format", "{{.Names}}"],
    );
    match left.as_deref() {
        Some("") => Ok(()),
        Some(_) => Err(failed(format!("could not remove the container {NAME}"))),
        None => Err(failed("docker does not list its containers".to_string())),
    }
}

/// A part that is ended with the value.
struct Part(Child);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Part {
    /// Its exit status once it has ended, 1 for one that a signal ended.
    fn status(&mut self) -> Option<u8> {
        let status = self.0.try_wait().ok()??;
        let code = status.code().and_then(|code| u8::try_from(code).ok());
        Some(code.unwrap_or(exit::FAILED))
    }

    /// Something to wait on, ready when it has ended.
    fn handle(&self) -> Result<OwnedFd, Refused> {
        pidfd_open(Pid::from_child(&self.0), PidfdFlags::empty())
            .map_err(|e| failed(format!("could not watch a part: {e}")))
    }
}

/// The front, once its socket is there. It ends with the thread that calls
/// this, so call it from one that stays.
fn start_front(run: &Run, listen: SocketAddr) -> Result<Part, Refused> {
    let folder = Home::new(&run.home).socket_dir(Socket::ReadFront);
    let socket = folder.join(SOCKET);
    match fs::remove_file(&socket) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(failed(format!(
                "could not remove {}: {e}",
                socket.display()
            )))
        }
        _ => {}
    }
    let front = Command::new(front_program(&run.home))
        .args(["front", "--listen", &listen.to_string(), "--folder"])
        .arg(&folder)
        .args(["--parent", &std::process::id().to_string()])
        // It needs none of the settings and none of the keys among them.
        .env_clear()
        .stdin(Stdio::null())
        .spawn()
        .map_err(|e| failed(format!("could not start the front: {e}")))?;
    let mut front = Part(front);
    let from = Instant::now();
    while fs::symlink_metadata(&socket).is_err() {
        if let Some(status) = front.status() {
            let status = passed([Some(status), None]);
            return Err((status, "the part on the host did not start".to_string()));
        }
        if from.elapsed() > FRONT_WITHIN {
            return Err(failed("the part on the host has no socket".to_string()));
        }
        thread::sleep(Duration::from_millis(10));
    }
    Ok(front)
}

/// Whether the read interface is switched on for this program.
pub fn is_switched_on() -> bool {
    switch::given() == Some(true)
}

/// Whether a read server may listen in this home, asked at the socket of its
/// part on the host. The name that an ended one leaves answers nobody. What
/// cannot be asked is not known, and counts as one that does.
///
/// It connects to nobody: the part on the host takes who connects for the container,
/// opens the port, and ends when that one has gone. So the question comes from a socket
/// of another type, which the system refuses in one way while somebody has the name and
/// in another when nobody does. It waits for no one either, so a server that is stuck
/// does not hold up an update or the poll's health run.
pub(crate) fn may_listen(home: &Path) -> bool {
    let door = Home::new(home).socket_dir(Socket::ReadFront).join(SOCKET);
    // A path that is too long for a socket is no server's either.
    let Ok(door) = SocketAddrUnix::new(door) else {
        return false;
    };
    let flags = SocketFlags::CLOEXEC | SocketFlags::NONBLOCK;
    let refused = socket_with(AddressFamily::UNIX, SocketType::DGRAM, flags, None)
        .and_then(|asks| connect(&asks, &door));
    !matches!(
        refused,
        Err(Errno::NOENT | Errno::CONNREFUSED | Errno::NOTDIR)
    )
}

/// The health run's look at the server.
pub(crate) struct Served {
    pub installed: bool,
    /// Why it does not answer, when it does not.
    pub silent: Option<String>,
    /// Why a log may show what the host hides.
    pub unmasked: Option<String>,
}

/// The program asks and knows its own certificate. It bounds itself at 2 s, and
/// `timeout` bounds the program.
pub(crate) fn served(home: &Path, addr: &str) -> Served {
    let account = |name: &str| PathBuf::from(env::var(name).unwrap_or_default());
    let unmasked = masked::health(
        &Home::new(home),
        &account("HOME"),
        &account("TEHAS_INSTANCE_DIR"),
    );
    let program = home.join("libexec/tehas-read");
    if !tehas_core::file::runnable(&program) {
        return Served {
            installed: false,
            silent: Some("libexec/tehas-read is not there: run install.sh".to_string()),
            unmasked,
        };
    }
    let silent = match mcp::probe_addr(addr, PORT) {
        None => Some("TEHAS_HOST_ADDR names no address".to_string()),
        Some(at) => asked(&program, home, at).map(|why| {
            format!("the read server does not answer on {at}: {why}: see the journal of tehas-read.service")
        }),
    };
    Served {
        installed: true,
        silent,
        unmasked,
    }
}

/// Why the server at `at` does not answer. None when it does.
fn asked(program: &Path, home: &Path, at: SocketAddr) -> Option<String> {
    let mut asks = crate::store::bounded("1", "4", program);
    // As the front: it reads what another program on the port says, and needs none
    // of the settings and none of the keys among them.
    let path = env::var_os("PATH").unwrap_or_default();
    asks.env_clear().env("PATH", path);
    asks.arg("probe").arg("--home").arg(home);
    let asks = asks.args(["--at", &at.to_string()]).stdin(Stdio::null());
    let out = match asks.stderr(Stdio::null()).output() {
        Ok(out) if out.status.success() => return None,
        Ok(out) => out,
        Err(e) => return Some(format!("it could not be asked: {e}")),
    };
    let why = String::from_utf8_lossy(&out.stdout).trim().to_string();
    Some(if why.is_empty() {
        format!("the question ended with {}", out.status)
    } else {
        why
    })
}

/// The status of the whole from those of the two parts.
fn passed(parts: [Option<u8>; 2]) -> u8 {
    if parts.contains(&Some(exit::SETTINGS)) {
        exit::SETTINGS
    } else {
        exit::FAILED
    }
}

/// What comes before the port: the look, and then the first certificate. An old
/// state is seen before anything is written.
fn ready(home: &str, looks: &mut Looks) -> Result<(), Refused> {
    looks.opens()?;
    let folder = ReadFolder::of(&Home::new(home));
    if let Some(pin) = read_cert::first(&folder, time::now())? {
        say(&format!(
            "the read interface's first certificate is made: give its pin to each reader, {pin}"
        ));
    }
    Ok(())
}

/// Start both parts, wait until one ends or two of the `looks` close the port,
/// and end what is left. The four folders are there.
pub fn run(run: &Run, listen: SocketAddr, docker: &str, looks: Looks) -> u8 {
    match both(run, listen, docker, looks) {
        Ok(status) => status,
        Err((status, why)) => {
            say(&why);
            status
        }
    }
}

fn both(run: &Run, listen: SocketAddr, docker: &str, looks: Looks) -> Result<u8, Refused> {
    // Before the container can have one of them.
    let mounted = Mounted::of(&folders(&run.home))
        .map_err(|e| failed(format!("could not look at a folder of the container: {e}")))?;
    no_container(docker)?;
    // Before anybody can find the server: what one before it said is no longer so.
    keeper::note(&Home::new(&run.home), time::now(), None);
    // Nor earlier: a start that ends before this leaves the server before it running.
    let home = Home::new(&run.home);
    masked::or_none(&home, (run.note)(&home, &run.settings))
        .map_err(|e| failed(format!("could not write what the mask is made from: {e}")))?
        .iter()
        .for_each(|why| say(why));
    let mut front = start_front(run, listen)?;
    let client = Command::new(docker)
        .args(run_args(run))
        .env("TEHAS_MCP_MASK", &run.sums)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| failed(format!("could not run docker: {e}")))?;
    let mut client = Part(client);
    let (says, hears) = (client.0.stdout.take(), client.0.stdin.take());
    let keeping = says
        .zip(hears)
        .ok_or_else(|| io::Error::other("the container has no output"))
        .and_then(|(says, hears)| Keeping::start(Home::new(&run.home), says, hears))
        .map_err(|e| failed(format!("nobody could write down who reads a log: {e}")));
    let looking = looks
        .each_minute(mounted)
        .map_err(|e| failed(format!("could not look at the state while it runs: {e}")));
    let watched = looking.as_ref().map_err(Clone::clone).and_then(|looking| {
        let keeping = keeping.as_ref().map_err(Clone::clone)?;
        wait_for_one(&front.handle()?, &client.handle()?, looking, keeping)
    });
    let mut ended = [front.status(), client.status()];
    let is_silent = keeping.as_ref().is_ok_and(|k| is_ready(k, Duration::ZERO));
    let shut = looking.as_ref().ok().and_then(Watching::found);
    match (ended, &shut) {
        ([Some(_), _], _) => say("the part on the host ended"),
        ([None, Some(_)], _) => say("the read server's container ended"),
        ([None, None], Some((_, why))) => say(why),
        ([None, None], None) if is_silent => {
            say("the read server's container says nothing any more, so nobody could write down who reads a log");
        }
        ([None, None], None) => say("the two parts could not be watched"),
    }
    // The port first.
    drop(front);
    ended[1] = end_container(docker, &mut client);
    drop(looking);
    if let Ok(keeping) = keeping {
        keeping.end();
    }
    watched?;
    Ok(match shut {
        Some((exit::OK, _)) => exit::OK,
        Some((status, _)) => passed([Some(status), ended[0]]),
        None => passed(ended),
    })
}

/// Until a part has ended, the keeper has, or the looks have found the state bad.
/// Without the keeper the server would refuse every log until its next start.
fn wait_for_one(
    front: &OwnedFd,
    client: &OwnedFd,
    looking: &Watching,
    keeping: &Keeping,
) -> Result<(), Refused> {
    let mut any = [
        PollFd::new(front, PollFlags::IN),
        PollFd::new(client, PollFlags::IN),
        PollFd::new(looking, PollFlags::IN),
        PollFd::new(keeping, PollFlags::IN),
    ];
    loop {
        match poll(&mut any, None) {
            // A container that ends closes its output first: its own status counts.
            Ok(_) if any[..3].iter().all(|part| part.revents().is_empty()) => {
                let within = Timespec::try_from(ENDS_WITHIN).ok();
                let _ = poll(&mut any[..3], within.as_ref());
                return Ok(());
            }
            Ok(_) => return Ok(()),
            Err(Errno::INTR) => {}
            Err(e) => return Err(failed(format!("could not wait: {e}"))),
        }
    }
}

fn is_ready(what: &impl AsFd, within: Duration) -> bool {
    let mut one = [PollFd::new(what, PollFlags::IN)];
    let within = Timespec::try_from(within).unwrap_or_default();
    poll(&mut one, Some(&within)).is_ok_and(|n| n > 0)
}

/// Remove the container until its client has ended, and its status. Once is
/// not enough: one that is still being made has no name yet, and would start
/// after its removal.
fn end_container(docker: &str, client: &mut Part) -> Option<u8> {
    let from = Instant::now();
    loop {
        let status = client.status();
        quiet(docker, &["rm", "-f", NAME]);
        if status.is_some() || from.elapsed() > REMOVED_WITHIN {
            return status;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn serve() -> u8 {
    // A run that skipped the load must not read as a server with no secrets.
    if let Err(rc) = settings::require(&["HOME", "TEHAS_HOME", "TEHAS_INSTANCE_DIR"]) {
        return rc;
    }
    let docker = mcp::DOCKER;
    let set = |name: &str| env::var(name).unwrap_or_default();
    match is_on(switch::given(), &set("TEHAS_PLUGIN_GATE_ADDR")) {
        Ok(true) => {}
        Ok(false) => {
            quiet(docker, &["rm", "-f", NAME]);
            return 0;
        }
        Err((status, why)) => {
            say(&why);
            return status;
        }
    }
    let home = set("TEHAS_HOME");
    let files = Switch::of(
        Path::new(&set("HOME")),
        Path::new(&set("TEHAS_INSTANCE_DIR")),
    );
    let mut looks = Looks::of(&home, Clock::of_host()).while_on(files);
    let prepared = listen(&set("TEHAS_HOST_ADDR")).and_then(|at| {
        let made = prepare(&home, docker)?;
        ready(&home, &mut looks)?;
        Ok((made, at))
    });
    match prepared {
        Ok((made, at)) => run(&made, at, docker, looks),
        Err((status, why)) => {
            say(&why);
            status
        }
    }
}

/// `serve` alone, or 64 with the usage.
pub fn words(given: &[String]) -> Result<(), u8> {
    match given {
        [verb] if verb == "serve" => Ok(()),
        _ => {
            eprintln!("usage: tehasbot read serve");
            Err(exit::USAGE)
        }
    }
}

pub fn main(given: &[String]) -> u8 {
    match words(given) {
        Ok(()) => serve(),
        Err(rc) => rc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use tehas_core::read_front::FOLDER_MODE;
    use tehas_core::testdir::TestDir;

    #[test]
    fn at_most_two_processors_and_half_of_the_hosts() {
        let given = [1, 2, 3, 4, 5, 32].map(cpus);
        assert_eq!(given, ["0.5", "1", "1.5", "2", "2", "2"]);
    }

    /// The harm: the health file says that a server answers which nobody asked.
    #[test]
    fn the_health_run_asks_the_program_and_gives_its_words() {
        let dir = TestDir::new("read-served");
        let home = dir.path();
        let looks = || served(home, "192.0.2.9");
        let missing = looks();
        assert!(!missing.installed && missing.silent.unwrap().contains("run install.sh"));
        fs::create_dir_all(home.join("libexec")).unwrap();
        let program = |body: &str| {
            let text = format!(
                "#!/bin/sh\necho \"$@ ${{HOME-no home}}\" >{0}/words\n{body}\n",
                home.display()
            );
            tehas_core::testing::write_exe(home.join("libexec/tehas-read"), text).unwrap();
        };
        program("exit 0");
        let well = looks();
        assert_eq!((well.installed, well.silent), (true, None));
        assert_eq!(
            fs::read_to_string(home.join("words")).unwrap(),
            format!(
                "probe --home {} --at 192.0.2.9:8083 no home\n",
                home.display()
            )
        );
        for (body, why) in [
            ("echo it is refused; exit 1", ": it is refused: see"),
            ("exit 78", ": the question ended with exit status: 78: see"),
        ] {
            program(body);
            let silent = looks().silent.unwrap();
            assert!(silent.contains(why), "{silent}");
        }
        let nowhere = served(home, "no address").silent.unwrap();
        assert!(nowhere.contains("names no address"), "{nowhere}");
    }

    #[test]
    fn it_listens_on_the_hosts_address_or_the_loopback() {
        let at = |addr: &str| listen(addr).map(|at| at.to_string()).map_err(|e| e.0);
        assert_eq!(at(""), Ok("127.0.0.1:8083".to_string()));
        assert_eq!(at("192.0.2.9"), Ok("192.0.2.9:8083".to_string()));
        assert_eq!(at("2001:db8::9"), Ok("[2001:db8::9]:8083".to_string()));
        assert_eq!(at("[2001:db8::9]"), Ok("[2001:db8::9]:8083".to_string()));
        assert_eq!(at("factory.lan"), Err(78));
    }

    #[test]
    fn a_78_of_either_part_is_passed_on_and_all_else_is_1() {
        assert_eq!(passed([Some(78), None]), 78);
        assert_eq!(passed([None, Some(78)]), 78);
        assert_eq!(passed([Some(1), Some(78)]), 78);
        for ended in [
            [Some(0), None],
            [None, Some(137)],
            [Some(1), Some(0)],
            [None; 2],
        ] {
            assert_eq!(passed(ended), 1, "{ended:?}");
        }
    }

    #[test]
    fn it_is_off_unless_told_and_a_gate_on_its_port_keeps_it() {
        let on = |word: &str, gate: &str| is_on(switch::is_on(word), gate).map_err(|e| e.0);
        assert_eq!(on("", ""), Ok(false));
        assert_eq!(on("0", "127.0.0.1:8083"), Ok(false));
        assert_eq!(on("1", ""), Ok(true));
        assert_eq!(on("yes", ""), Err(78));
        for (gate, is_free) in [
            ("127.0.0.1:8083", false),
            ("192.0.2.2:8083", false),
            ("[::1]:8083", false),
            ("127.0.0.1:8095", true),
            ("[::8083]:8095", true),
        ] {
            assert_eq!(on("1", gate).is_ok(), is_free, "{gate}");
        }
    }

    /// The harm: a socket that cannot be asked counts as no server, so the way
    /// back installs a version that leaves the port open, and the health file
    /// says nothing.
    #[test]
    fn a_server_that_cannot_be_asked_counts_as_one_that_listens() {
        let dir = TestDir::short();
        assert!(!may_listen(dir.path()));
        let folder = Home::new(dir.path()).socket_dir(Socket::ReadFront);
        fs::create_dir_all(&folder).unwrap();
        assert!(!may_listen(dir.path()));
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o000)).unwrap();
        let listens = may_listen(dir.path());
        fs::set_permissions(&folder, fs::Permissions::from_mode(FOLDER_MODE)).unwrap();
        if rustix::process::geteuid().is_root() {
            eprintln!("SKIPPED: root can look into every folder");
            return;
        }
        assert!(listens);
    }

    /// The harm: the question takes a place at the part on the host, which counts who
    /// connects as the container.
    #[test]
    fn asking_whether_a_server_listens_connects_to_nobody() {
        let dir = TestDir::short();
        let folder = Home::new(dir.path()).socket_dir(Socket::ReadFront);
        fs::create_dir_all(&folder).unwrap();
        let door = UnixListener::bind(folder.join(SOCKET)).unwrap();
        door.set_nonblocking(true).unwrap();
        assert!(may_listen(dir.path()));
        let came = door.accept().map(|_| ()).map_err(|e| e.kind());
        assert_eq!(came, Err(io::ErrorKind::WouldBlock));
        // The name that an ended one leaves is nobody's.
        drop(door);
        assert!(folder.join(SOCKET).exists());
        assert!(!may_listen(dir.path()));
    }

    /// The harm: a server that is stuck holds up the health run, and an update,
    /// for good.
    #[test]
    fn a_server_that_takes_no_connection_counts_as_one_and_is_not_waited_for() {
        let dir = TestDir::short();
        let folder = Home::new(dir.path()).socket_dir(Socket::ReadFront);
        fs::create_dir_all(&folder).unwrap();
        let stuck = UnixListener::bind(folder.join(SOCKET)).unwrap();
        rustix::net::listen(&stuck, 0).unwrap();
        let _waits = UnixStream::connect(folder.join(SOCKET)).unwrap();
        let (tell, told) = std::sync::mpsc::channel();
        let home = dir.path().to_path_buf();
        thread::spawn(move || tell.send(may_listen(&home)));
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(true));
    }

    #[test]
    fn it_takes_serve_and_no_other_word() {
        let words =
            |given: &[&str]| super::words(&given.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        assert_eq!(words(&["serve"]), Ok(()));
        for bad in [&[][..], &["confirm"], &["serve", "x"]] {
            assert_eq!(words(bad), Err(64), "{bad:?}");
        }
    }

    /// The harm: a taken container writes to the host, or talks to a program
    /// there, through a folder that it has read only.
    #[test]
    fn a_socket_or_a_pipe_anywhere_in_the_folders_is_named() {
        let dir = TestDir::new("read-four");
        let folders = ["live", "logs"].map(|name| dir.join(name));
        fs::create_dir_all(folders[1].join("17/a")).unwrap();
        fs::create_dir_all(&folders[0]).unwrap();
        fs::write(folders[1].join("17/a/run.log"), "x").unwrap();
        // A link leads nowhere in the container.
        let outside = dir.join("outside");
        let _listener = UnixListener::bind(&outside).unwrap();
        std::os::unix::fs::symlink(&outside, folders[0].join("link")).unwrap();
        std::os::unix::fs::symlink(&dir, folders[0].join("up")).unwrap();
        assert_eq!(holds_no_socket(&folders), Ok(()));

        let socket = folders[1].join("17/a/s");
        let listener = UnixListener::bind(&socket).unwrap();
        let said = holds_no_socket(&folders).unwrap_err();
        assert!(said.contains("17/a/s\" is a socket"), "{said}");
        drop(listener);
        fs::remove_file(&socket).unwrap();

        let made = Command::new("mkfifo").arg(folders[0].join("p")).status();
        assert!(made.unwrap().success());
        let said = holds_no_socket(&folders).unwrap_err();
        assert!(said.contains("/p\" is a named pipe"), "{said}");
    }

    #[test]
    fn a_folder_that_is_missing_or_cannot_be_looked_through_is_named() {
        let dir = TestDir::new("read-shut");
        let folders = [dir.join("logs")];
        assert!(holds_no_socket(&folders).unwrap_err().contains("logs"));
        let shut = folders[0].join("17");
        fs::create_dir_all(&shut).unwrap();
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap();
        let found = holds_no_socket(&folders);
        fs::set_permissions(&shut, fs::Permissions::from_mode(FOLDER_MODE)).unwrap();
        if rustix::process::geteuid().is_root() {
            eprintln!("SKIPPED: root can look through every folder");
            return;
        }
        assert!(found.unwrap_err().contains("logs/17"));
    }
}
