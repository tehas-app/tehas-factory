//! The read-only MCP server's command: `tehasbot mcp serve` runs the program
//! in its container, `tehas mcp key` prints a new key. What each does for a
//! person is in console/src/usage/mcp.txt.
//!
//!   console tehas|tehasbot mcp serve
//!   console tehas|tehasbot mcp key
//!
//! serve runs under `console run`; key needs no settings. The
//! container is a security boundary: its arguments are pinned by
//! console/tests/mcp.rs, and keys reach it by name, never in an argument.
//!
//! Exit: see console/src/usage/mcp.txt.

use std::env;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use tehas_core::call;
use tehas_core::file::base64url;
use tehas_core::home::{Home, Socket};
use tehas_core::mask;
use tehas_core::models;
use tehas_core::settings;

/// The program that runs the containers of both servers.
pub(crate) const DOCKER: &str = "docker";
const NAME: &str = "tehas-mcp";
/// The port the container publishes on TEHAS_HOST_ADDR.
pub const PORT: u16 = 8082;
const MASQUERADE: &str = "com.docker.network.bridge.enable_ip_masquerade";

fn say(line: &str) {
    eprintln!("tehas: {line}");
}

fn setting(name: &str) -> String {
    env::var_os(name).map_or(String::new(), |v| v.to_string_lossy().into_owned())
}

/// A command's standard output as `$(...)` keeps it, with its standard error
/// left to the caller. None when it could not start or did not succeed.
pub(crate) fn stdout_of(program: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args);
    let ran = call::read(cmd, call::SITE_BOUND);
    eprint!("{}", ran.err);
    ran.printed()
}

/// 32 random bytes, base64url without padding.
fn key() -> u8 {
    let mut bytes = [0u8; 32];
    match File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut bytes)) {
        Ok(()) => {
            tehas_core::outln!("{}", base64url(&bytes));
            0
        }
        Err(e) => {
            say(&format!("could not read /dev/urandom: {e}"));
            1
        }
    }
}

/// Whether the setting holds a key, by the rule the server reads its lists
/// with. It stops at a bad one, naming the setting and the key's place, never
/// the key.
fn holds_key(name: &str, value: &str) -> Result<bool, String> {
    tehas_core::grammar::mcp_keys(value, name).map(|keys| !keys.is_empty())
}

/// Each list is checked where it is written, so a bad key is named by its own
/// setting and place.
fn check_keys(full: &str, dashboard: &str) -> Result<(), String> {
    let full = holds_key("TEHAS_MCP_KEYS", full)?;
    let dashboard = holds_key("TEHAS_MCP_DASHBOARD_KEYS", dashboard)?;
    if full || dashboard {
        Ok(())
    } else {
        Err("TEHAS_MCP_KEYS and TEHAS_MCP_DASHBOARD_KEYS are both empty: give at least one key in either (tehas mcp key makes one)".to_string())
    }
}

/// The version the server states: the first line of the file, in the
/// characters a version has.
fn version(file: &[u8]) -> String {
    let line = file.split(|b| *b == b'\n').next().unwrap_or_default();
    let kept: String = line
        .iter()
        .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'+' | b'-'))
        .map(|b| char::from(*b))
        .collect();
    if kept.is_empty() {
        "unknown".to_string()
    } else {
        kept
    }
}

/// A network made by hand under this name is used only if it lets nothing out.
fn network() -> Result<(), String> {
    let format = format!("{{{{index .Options \"{MASQUERADE}\"}}}}");
    // What docker says of a network that is not there yet is no news.
    let mut inspect = Command::new("docker");
    inspect.args(["network", "inspect", "--format", &format, NAME]);
    let seen = call::read(inspect, call::SITE_BOUND).printed();
    match seen.as_deref() {
        Some("false") => Ok(()),
        Some(_) => Err(format!(
            "the network {NAME} lets the container out (masquerade is not false): remove it and start again"
        )),
        None => Command::new("docker")
            .args(["network", "create", "--driver", "bridge", "-o"])
            .arg(format!("{MASQUERADE}=false"))
            .arg(NAME)
            .stdout(Stdio::null())
            .status()
            .ok()
            .filter(|status| status.success())
            .map(|_| ())
            .ok_or(format!("could not make the network {NAME}")),
    }
}

/// Made here, so Docker does not make it as root. The snapshot in it is
/// private: it holds what the agents saw.
pub(crate) fn snapshot_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir)
        .and_then(|()| fs::set_permissions(dir, fs::Permissions::from_mode(0o700)))
        .map_err(|e| format!("could not make {}: {e}", dir.display()))
}

/// The host's folder of the server's own adapter socket, beside the
/// caller sockets, where its one socket takes a connection of this
/// account: the container is then given that folder, read only, and
/// nothing of the folder the other four stand in. The folder is the
/// instance's bootstrap's to make, so a start before the host ever ran,
/// and an account the host does not admit on its socket, leave the mount
/// out and say so: the answers then carry no links, as they do with no
/// adapter host. The container's program carries this account's own uid
/// and gid and no other group; the socket's mode lets in its group and
/// others alike, so a connection made here is what it can make there.
fn adapter_folder(home: &str) -> Option<String> {
    let lookup = tehas_core::features::env_lookup;
    if !tehas_core::features::adapter_installed_in(&lookup, Some(Path::new(home))) {
        return None;
    }
    let dir = match tehas_core::features::adapter_sock_dir(&lookup) {
        Ok(Some(dir)) => dir,
        Ok(None) => return None,
        Err(why) => {
            say(&why);
            return None;
        }
    };
    let folder = Path::new(&dir)
        .parent()?
        .join(tehas_adapter_api::sockets::MCP_DIR);
    if std::os::unix::net::UnixStream::connect(
        folder.join(tehas_adapter_api::sockets::Socket::Mcp.name()),
    )
    .is_err()
    {
        say(&format!(
            "{} does not answer the server's socket: the answers carry no links to issues and pull requests",
            folder.display()
        ));
        return None;
    }
    Some(folder.display().to_string())
}

fn remove_container() {
    let _ = Command::new(DOCKER)
        .args(["rm", "-f", NAME])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

struct Run {
    home: String,
    addr: String,
    user: String,
    digest: String,
    version: String,
    private: Vec<String>,
    /// The sums of the secret values the host masks, given to the container by
    /// name as the keys are: the server masks them and never holds them.
    sums: String,
    /// TEHAS_MCP_CHECKOUT: the shared clone the git tools read, read only.
    checkout: Option<String>,
    /// The host's folder of the server's own adapter socket, mounted read
    /// only with its one socket. None where the host has made none or its
    /// socket does not answer this account: the answers then carry no
    /// links, as they do with no adapter host.
    adapter: Option<String>,
}

/// Where the server finds the shared checkout.
const CHECKOUT_MOUNT: &str = "/checkout";
/// Where the server finds `Socket::McpFetch`: a connection asks for a fetch
/// of the checkout.
const FETCH_MOUNT: &str = "/run/tehas/fetch";
/// Where the server finds the folder of its own adapter socket: the one
/// socket made for it, and the names that lead there given as words.
const ADAPTER_MOUNT: &str = "/run/tehas/adapter";

/// Every argument the container gets. A change here widens or narrows what a
/// caller on the internet can reach.
fn run_args(run: &Run) -> Vec<String> {
    let home = &run.home;
    // Joined as text, as the mounts always were.
    let layout = Home::of_text(home);
    let mut args: Vec<String> = [
        "run",
        "--rm",
        "--init",
        "--name",
        NAME,
        "--user",
        &run.user,
        "--network",
        NAME,
        "--read-only",
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges:true",
        "--memory",
        "256m",
        "--pids-limit",
        "64",
        "--log-opt",
        "max-size=10m",
        "--log-opt",
        "max-file=2",
        "-p",
        &format!("{}:{PORT}:{PORT}", run.addr),
        "-v",
        &format!("{}:/live:ro", layout.live_dir().display()),
        "-v",
        &format!("{home}/mcp:/sessions:ro"),
        "-v",
        &format!("{home}/logs:/logs:ro"),
        "-v",
        &format!("{home}/libexec/tehas-mcp:/tehas-mcp:ro"),
    ]
    .map(str::to_string)
    .to_vec();
    // A unix socket on a read-only mount still takes a connection, and a
    // connection is the whole request: the server writes nothing to the host.
    if let Some(dir) = &run.checkout {
        args.push("-v".to_string());
        args.push(format!("{dir}:{CHECKOUT_MOUNT}:ro"));
        args.push("-v".to_string());
        args.push(format!(
            "{}:{FETCH_MOUNT}:ro",
            layout.socket_dir(Socket::McpFetch).display()
        ));
    }
    // The folder itself is mounted, never a path above it: the five
    // caller sockets stay out of the container's reach.
    if let Some(dir) = &run.adapter {
        args.push("-v".to_string());
        args.push(format!("{dir}:{ADAPTER_MOUNT}:ro"));
    }
    args.extend(
        [
            "-e",
            "TEHAS_MCP_KEYS",
            "-e",
            "TEHAS_MCP_DASHBOARD_KEYS",
            "-e",
            "TEHAS_MCP_MASK",
            "--entrypoint",
            "/tehas-mcp",
            &format!("caddy@{}", run.digest),
            "--live",
            "/live",
            "--sessions",
            "/sessions",
            "--logs",
            "/logs",
            "--listen",
            &format!("0.0.0.0:{PORT}"),
            "--server-version",
            &run.version,
        ]
        .map(str::to_string),
    );
    if run.checkout.is_some() {
        args.push("--checkout".to_string());
        args.push(CHECKOUT_MOUNT.to_string());
        args.push("--checkout-fetch".to_string());
        args.push(format!("{FETCH_MOUNT}/fetch.sock"));
    }
    // The names that lead to the links are words of the command, never
    // an environment value: no token and no home come with them.
    if run.adapter.is_some() {
        args.push("--adapter-dir".to_string());
        args.push(ADAPTER_MOUNT.to_string());
    }
    for name in &run.private {
        args.push("--private".to_string());
        args.push(name.clone());
    }
    args
}

/// The digest of the image a server runs in, as install.sh wrote it.
pub(crate) fn image(home: &str) -> Result<String, String> {
    let versions = fs::read(format!("{home}/versions.env")).unwrap_or_default();
    tehas_core::egress::caddy_digest(&String::from_utf8_lossy(&versions))
        .map(str::to_string)
        .ok_or(format!(
            "no CADDY_DIGEST in {home}/versions.env: run install.sh"
        ))
}

/// What a server's mask is told of this host: its private names, and the sums
/// of its secret values with a fresh salt.
pub(crate) fn masked() -> Result<(Vec<String>, String), String> {
    let mut salt = [0u8; 16];
    File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut salt))
        .map_err(|e| format!("could not read /dev/urandom: {e}"))?;
    // Standard error stays the command's, as git's complaint about a broken
    // configuration says more than an empty name.
    let email = tehas_core::git_call::global("user.email", Stdio::inherit());
    Ok((
        mask::host_names(&models::host_path(), &email),
        mask::sums_line(&salt),
    ))
}

fn prepare(home: &str) -> Result<Run, (u8, String)> {
    let fail = |line: String| (1, line);
    check_keys(
        &setting("TEHAS_MCP_KEYS"),
        &setting("TEHAS_MCP_DASHBOARD_KEYS"),
    )
    .map_err(|line| (78, line))?;
    // The server says whether the path is a whole clone; what is refused here
    // is refused before Docker is asked anything or makes an empty one as root.
    let checkout = Some(setting("TEHAS_MCP_CHECKOUT")).filter(|d| !d.is_empty());
    if let Some(dir) = &checkout {
        if !Path::new(dir).is_dir() {
            return Err((
                78,
                format!(
                    "{} is no directory",
                    tehas_core::settings::folder("TEHAS_MCP_CHECKOUT", dir)
                ),
            ));
        }
        if let Some(why) = crate::checkout::of_a_container(home, dir) {
            return Err((78, why));
        }
    }
    let bin = format!("{home}/libexec/tehas-mcp");
    if !tehas_core::file::runnable(Path::new(&bin)) {
        return Err(fail(format!("no {bin}: run install.sh")));
    }
    let digest = image(home).map_err(fail)?;
    let version = version(&fs::read(format!("{home}/docs/version.txt")).unwrap_or_default());
    let (private, sums) = masked().map_err(fail)?;
    network().map_err(fail)?;
    snapshot_dir(&Path::new(home).join("mcp")).map_err(fail)?;
    if checkout.is_some() {
        // Made here, so Docker never makes it as root.
        snapshot_dir(&Home::new(home).socket_dir(Socket::McpFetch)).map_err(fail)?;
    }
    let id = |flag: &str| stdout_of("id", &[flag]).unwrap_or_default();
    let addr = setting("TEHAS_HOST_ADDR");
    Ok(Run {
        home: home.to_string(),
        addr: if addr.is_empty() {
            "127.0.0.1".to_string()
        } else {
            addr
        },
        user: format!("{}:{}", id("-u"), id("-g")),
        digest,
        version,
        private,
        sums,
        checkout,
        adapter: adapter_folder(home),
    })
}

/// What the health page says of the server: off, or on and whether it is
/// installed and answers.
#[derive(Debug, PartialEq)]
pub enum Liveness {
    Off,
    NotInstalled,
    Answers,
    Silent(String),
}

/// The health page's look at the server, with no key: `TEHAS_MCP` as the
/// settings gave it, the binary install.sh puts in libexec/, and a `POST /mcp`
/// to <addr>:<port>. A server that is up refuses a request with no key with
/// 401 before it reads a byte of the body, so a 401 is the one answer that
/// says the server is there; a proxy's 502 or a stranger's 200 is not it.
/// Connecting and the answer are each bounded at <bound>.
pub fn liveness(home: &Path, on: &str, addr: &str, port: u16, bound: Duration) -> Liveness {
    match on {
        "" | "0" => return Liveness::Off,
        "1" => {}
        _ => return Liveness::Silent("TEHAS_MCP is not 0 or 1".to_string()),
    }
    if !tehas_core::file::runnable(&home.join("libexec/tehas-mcp")) {
        return Liveness::NotInstalled;
    }
    let target = probe_addr(addr, port);
    let Some(target) = target else {
        return Liveness::Silent(format!(
            "{} names no address",
            tehas_core::settings::named("TEHAS_HOST_ADDR", addr)
        ));
    };
    match status_of(target, bound) {
        Ok(401) => Liveness::Answers,
        Ok(status) => Liveness::Silent(format!("POST /mcp on {target} answered {status}")),
        Err(e) => Liveness::Silent(format!("POST /mcp on {target}: {e}")),
    }
}

/// Where the published port is reached from this host: TEHAS_HOST_ADDR, the
/// loopback when it is empty, and the loopback too for an address of every
/// interface, which is no address to connect to.
pub(crate) fn probe_addr(addr: &str, port: u16) -> Option<SocketAddr> {
    let host = addr.trim_start_matches('[').trim_end_matches(']');
    match host.parse::<IpAddr>() {
        Ok(ip) if ip == IpAddr::V4(Ipv4Addr::UNSPECIFIED) => {
            Some(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port))
        }
        Ok(ip) if ip == IpAddr::V6(Ipv6Addr::UNSPECIFIED) => {
            Some(SocketAddr::new(Ipv6Addr::LOCALHOST.into(), port))
        }
        Ok(ip) => Some(SocketAddr::new(ip, port)),
        Err(_) if host.is_empty() => Some(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), port)),
        Err(_) => (host, port).to_socket_addrs().ok()?.next(),
    }
}

/// The status of the answer to one `POST /mcp` with no key and no body.
fn status_of(target: SocketAddr, bound: Duration) -> Result<u16, String> {
    let mut stream = TcpStream::connect_timeout(&target, bound).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + bound;
    let _ = stream.set_write_timeout(Some(bound));
    stream
        .write_all(
            b"POST /mcp HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        )
        .map_err(|e| e.to_string())?;
    let mut head = Vec::new();
    let mut chunk = [0u8; 256];
    while !head.windows(2).any(|w| w == b"\r\n") && head.len() < 1024 {
        let left = deadline
            .checked_duration_since(Instant::now())
            .filter(|d| !d.is_zero())
            .ok_or_else(|| format!("no answer within {} s", bound.as_secs()))?;
        let _ = stream.set_read_timeout(Some(left));
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => head.extend_from_slice(&chunk[..n]),
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Err(format!("no answer within {} s", bound.as_secs()));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    let line = head.split(|b| *b == b'\r').next().unwrap_or_default();
    let line = String::from_utf8_lossy(line);
    let mut words = line.split(' ');
    match (
        words.next(),
        words.next().and_then(|s| s.parse::<u16>().ok()),
    ) {
        (Some(proto), Some(status)) if proto.starts_with("HTTP/1.") => Ok(status),
        _ if head.is_empty() => Err("the connection closed with no answer".to_string()),
        _ => Err("the answer is not HTTP".to_string()),
    }
}

fn serve() -> u8 {
    // A run that skipped the load must not read as a server turned off.
    if let Err(rc) = settings::require(&["TEHAS_HOME", "TEHAS_INSTANCE_DIR"]) {
        return rc;
    }
    match setting("TEHAS_MCP").as_str() {
        "" | "0" => {
            remove_container();
            return 0;
        }
        "1" => {}
        _ => {
            say("TEHAS_MCP is 0 or 1 (in ~/.config/tehas/env)");
            return 78;
        }
    }
    let run = match prepare(&setting("TEHAS_HOME")) {
        Ok(run) => run,
        Err((rc, line)) => {
            say(&line);
            return rc;
        }
    };
    // To who runs it. A client is told nothing: one could break on a word more.
    say("deprecated: the MCP server leaves the factory in 3.0; what takes its place is on the manual's page /contract, \"Deprecated: the MCP server\"");
    remove_container();
    if run.checkout.is_some() {
        // The socket that takes the server's requests for a fetch. A host
        // where it cannot start still serves the checkout as it is, and each
        // answer's `fetch` says how old it is.
        let started = Command::new("systemctl")
            .args(["--user", "start", "tehas-mcp-fetch.socket"])
            .status()
            .is_ok_and(|s| s.success());
        if !started {
            say(
                "tehas-mcp-fetch.socket did not start: the checkout is not fetched on a connection",
            );
        }
    }
    let error = Command::new("docker")
        .args(run_args(&run))
        .env("TEHAS_MCP_MASK", &run.sums)
        .exec();
    say(&format!("could not run docker: {error}"));
    127
}

/// `serve` or `key`, alone, or 64 with the usage.
pub fn words(given: &[String]) -> Result<&str, u8> {
    match given {
        [verb] if verb == "serve" || verb == "key" || verb == "fetch" => Ok(verb),
        _ => {
            eprintln!("usage: tehasbot mcp serve | fetch | tehas mcp key");
            Err(64)
        }
    }
}

pub fn main(given: &[String]) -> u8 {
    match words(given) {
        Ok("serve") => serve(),
        Ok("fetch") => {
            if let Err(rc) = settings::require(&["TEHAS_HOME"]) {
                return rc;
            }
            crate::checkout::main(&setting("TEHAS_HOME"), &setting("TEHAS_MCP_CHECKOUT"))
        }
        Ok(_) => key(),
        Err(rc) => rc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "abcdefghijklmnopqrstuvwxyz012345";

    /// What is asked before a front starts is answered whole or not at all.
    #[test]
    fn a_question_before_a_start_has_what_was_printed_or_none() {
        let sh = |script: &str| stdout_of("sh", &["-c", script]);
        assert_eq!(sh("echo false; echo"), Some("false".to_string()));
        assert_eq!(sh("true"), Some(String::new()));
        assert_eq!(sh("echo false; exit 1"), None);
        assert_eq!(stdout_of("/no/such/docker", &[]), None);
    }

    #[test]
    fn serve_and_key_take_no_other_word() {
        let w = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(words(&w(&["serve"])), Ok("serve"));
        assert_eq!(words(&w(&["key"])), Ok("key"));
        assert_eq!(words(&w(&["fetch"])), Ok("fetch"));
        for bad in [
            &[][..],
            &["nope"],
            &["key", "--bogus-flag"],
            &["serve", "x"],
            &["key", "key"],
        ] {
            assert_eq!(words(&w(bad)), Err(64), "{bad:?}");
        }
    }

    #[test]
    fn a_key_is_the_url_safe_alphabet_with_no_padding() {
        assert_eq!(base64url(b""), "");
        assert_eq!(base64url(b"f"), "Zg");
        assert_eq!(base64url(b"fo"), "Zm8");
        assert_eq!(base64url(b"foo"), "Zm9v");
        assert_eq!(base64url(&[0xfb, 0xff, 0xfe]), "-__-");
        assert_eq!(base64url(&[0; 32]).len(), 43);
    }

    #[test]
    fn keys_are_read_in_words_as_the_server_reads_them() {
        assert_eq!(holds_key("X", ""), Ok(false));
        assert_eq!(holds_key("X", " \t "), Ok(false));
        assert_eq!(holds_key("X", KEY), Ok(true));
        assert_eq!(holds_key("X", &format!("{KEY}\t {KEY}")), Ok(true));
        // Every line is read, and any whitespace parts two keys.
        assert_eq!(holds_key("X", &format!("\n{KEY}")), Ok(true));
        assert_eq!(holds_key("X", &format!("{KEY}\x0b{KEY}")), Ok(true));
        assert!(holds_key("X", &format!("{KEY}\nshort")).is_err());
    }

    #[test]
    fn a_made_key_is_one_the_server_takes() {
        let made = base64url(&[0xff; 32]);
        assert_eq!(holds_key("X", &made), Ok(true));
        assert_eq!(holds_key("X", &base64url(&[0; 32])), Ok(true));
    }

    #[test]
    fn a_bad_key_is_named_by_setting_and_place_and_not_by_value() {
        let bad = format!("{KEY} {}+", &KEY[..31]);
        let said = holds_key("TEHAS_MCP_KEYS", &bad).unwrap_err();
        assert_eq!(
            said,
            "TEHAS_MCP_KEYS: key 2 is not at least 32 characters of A-Za-z0-9_-"
        );
        assert!(check_keys("", "").unwrap_err().contains("both empty"));
        assert!(check_keys(KEY, "x")
            .unwrap_err()
            .starts_with("TEHAS_MCP_DASHBOARD_KEYS: key 1"));
        assert_eq!(check_keys("", KEY), Ok(()));
    }

    #[test]
    fn the_version_keeps_its_characters_of_the_first_line() {
        assert_eq!(version(b"v0.7.30+abc1234\nnext\n"), "v0.7.30+abc1234");
        assert_eq!(version(b"v1 (x)/2\n"), "v1x2");
        assert_eq!(version(b""), "unknown");
        assert_eq!(version(b"//\n"), "unknown");
    }

    #[test]
    fn no_argument_of_the_container_holds_a_key_or_a_mount_beyond_the_four() {
        let args = run_args(&Run {
            home: "/h".to_string(),
            addr: "127.0.0.1".to_string(),
            user: "1:2".to_string(),
            digest: "sha256:x".to_string(),
            version: "v1".to_string(),
            private: vec!["gpu1".to_string()],
            sums: "salt 9:abcd:sum".to_string(),
            checkout: None,
            adapter: None,
        });
        let mounts: Vec<&String> = args
            .iter()
            .zip(args.iter().skip(1))
            .filter(|(flag, _)| *flag == "-v")
            .map(|(_, mount)| mount)
            .collect();
        assert_eq!(
            mounts,
            [
                "/h/live:/live:ro",
                "/h/mcp:/sessions:ro",
                "/h/logs:/logs:ro",
                "/h/libexec/tehas-mcp:/tehas-mcp:ro"
            ]
        );
        assert_eq!(args[args.len() - 2..], ["--private", "gpu1"]);
        // The sums go by name, never in an argument.
        assert!(args.iter().any(|a| a == "TEHAS_MCP_MASK"));
        assert!(!args.iter().any(|a| a.contains("abcd")));
    }

    /// Docker keeps what the server prints in a file of its own on the host,
    /// bounded as the egress proxy's is.
    #[test]
    fn the_log_docker_keeps_of_the_server_is_bounded() {
        let args = run_args(&Run {
            home: "/h".to_string(),
            addr: "127.0.0.1".to_string(),
            user: "1:2".to_string(),
            digest: "sha256:x".to_string(),
            version: "v1".to_string(),
            private: vec![],
            sums: String::new(),
            checkout: None,
            adapter: None,
        });
        // After the image a word is the server's, not Docker's.
        let image = args.iter().position(|a| a == "caddy@sha256:x").unwrap();
        let bounds: Vec<&str> = args[..image]
            .windows(2)
            .filter(|pair| pair[0] == "--log-opt")
            .map(|pair| pair[1].as_str())
            .collect();
        assert_eq!(bounds, ["max-size=10m", "max-file=2"]);
    }

    // The container's arguments with the shared checkout, against
    // test/fixtures/argv/mcp-checkout, one word a line. Its mount and its flag
    // come after the server's own (#2692), and taking out exactly the two
    // pairs gives the plain list. To write the file again:
    //   TEHAS_TEST_ARGV_RECORD=1 cargo test --locked -p tehas-ops mcp_checkout_argv
    #[test]
    fn mcp_checkout_argv_is_pinned_and_adds_only_the_checkout() {
        let run = |checkout: Option<&str>| {
            run_args(&Run {
                home: "/h".to_string(),
                addr: "127.0.0.1".to_string(),
                user: "1:2".to_string(),
                digest: "sha256:x".to_string(),
                version: "v1".to_string(),
                private: vec![],
                sums: String::new(),
                checkout: checkout.map(str::to_string),
                adapter: None,
            })
        };
        let with = run(Some("/srv/checkout/p"));
        let got: String = with.iter().map(|a| format!("{a}\n")).collect();
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../test/fixtures/argv/mcp-checkout"
        );
        if std::env::var_os("TEHAS_TEST_ARGV_RECORD").is_some() {
            fs::write(file, &got).unwrap();
        }
        let want = fs::read_to_string(file).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(got, want, "{file}");
        let mut without = with.clone();
        for value in [
            "/srv/checkout/p:/checkout:ro",
            "/h/run/mcp-fetch:/run/tehas/fetch:ro",
            "/checkout",
            "/run/tehas/fetch/fetch.sock",
        ] {
            let at = without.iter().position(|w| w == value).unwrap();
            assert!(
                matches!(
                    without[at - 1].as_str(),
                    "-v" | "--checkout" | "--checkout-fetch"
                ),
                "{value}"
            );
            without.drain(at - 1..=at);
        }
        assert_eq!(without, run(None));
    }

    // The container's arguments with the folder of the server's own
    // adapter socket, against test/fixtures/argv/mcp-adapter, one word a
    // line. Its mount and its word come after the checkout's, and taking
    // out the two pairs gives the plain list (#5606). To write the file
    // again:
    //   TEHAS_TEST_ARGV_RECORD=1 cargo test --locked -p tehas-ops mcp_adapter_argv
    #[test]
    fn mcp_adapter_argv_is_pinned_and_adds_only_the_folder() {
        let run = |adapter: Option<&str>| {
            run_args(&Run {
                home: "/h".to_string(),
                addr: "127.0.0.1".to_string(),
                user: "1:2".to_string(),
                digest: "sha256:x".to_string(),
                version: "v1".to_string(),
                private: vec![],
                sums: String::new(),
                checkout: None,
                adapter: adapter.map(str::to_string),
            })
        };
        let folder = "/var/lib/tehas/cafe0000/mcp";
        let with = run(Some(folder));
        let got: String = with.iter().map(|a| format!("{a}\n")).collect();
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../test/fixtures/argv/mcp-adapter"
        );
        if std::env::var_os("TEHAS_TEST_ARGV_RECORD").is_some() {
            fs::write(file, &got).unwrap();
        }
        let want = fs::read_to_string(file).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(got, want, "{file}");
        // Nothing goes by value that could name a secret: the environment
        // keeps its three names and gains none.
        assert_eq!(with.iter().filter(|a| *a == "-e").count(), 3);
        let mut without = with.clone();
        for value in [
            format!("{folder}:{ADAPTER_MOUNT}:ro"),
            ADAPTER_MOUNT.to_string(),
        ] {
            let at = without.iter().position(|w| *w == value).unwrap();
            assert!(
                matches!(without[at - 1].as_str(), "-v" | "--adapter-dir"),
                "{value}"
            );
            without.drain(at - 1..=at);
        }
        assert_eq!(without, run(None));
    }

    /// A home with the binary install.sh puts in libexec/.
    fn installed(name: &str) -> tehas_core::testdir::TestDir {
        let home = tehas_core::testdir::TestDir::new(&format!("mcp-live-{name}"));
        fs::create_dir_all(home.join("libexec")).unwrap();
        let bin = home.join("libexec/tehas-mcp");
        tehas_core::testing::write_exe(&bin, "").unwrap();
        home
    }

    /// A server on the loopback that reads one request and answers <said>,
    /// or holds the connection open and says nothing when it is None.
    fn server(said: Option<&'static str>) -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut c, _) = listener.accept().unwrap();
            let mut buf = [0u8; 512];
            let _ = c.read(&mut buf);
            match said {
                Some(text) => {
                    let _ = c.write_all(text.as_bytes());
                }
                None => std::thread::sleep(Duration::from_secs(120)),
            }
        });
        port
    }

    fn look(home: &Path, port: u16) -> Liveness {
        liveness(home, "1", "127.0.0.1", port, Duration::from_millis(500))
    }

    #[test]
    fn a_server_that_is_off_is_not_probed() {
        let home = tehas_core::testdir::TestDir::new("mcp-live-off");
        assert_eq!(liveness(&home, "", "", 1, Duration::ZERO), Liveness::Off);
        assert_eq!(liveness(&home, "0", "", 1, Duration::ZERO), Liveness::Off);
        assert_eq!(
            liveness(&home, "yes", "", 1, Duration::ZERO),
            Liveness::Silent("TEHAS_MCP is not 0 or 1".to_string())
        );
    }

    #[test]
    fn a_server_on_with_no_binary_is_not_installed() {
        let home = tehas_core::testdir::TestDir::new("mcp-live-none");
        assert_eq!(look(&home, 1), Liveness::NotInstalled);
    }

    #[test]
    fn a_401_to_no_key_is_a_server_that_answers() {
        let home = installed("401");
        let port = server(Some(
            "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Bearer\r\nContent-Length: 0\r\n\r\n",
        ));
        assert_eq!(look(&home, port), Liveness::Answers);
    }

    #[test]
    fn any_other_answer_is_not_the_server() {
        let home = installed("502");
        let port = server(Some("HTTP/1.1 502 Bad Gateway\r\n\r\n"));
        assert_eq!(
            look(&home, port),
            Liveness::Silent(format!("POST /mcp on 127.0.0.1:{port} answered 502"))
        );
        let port = server(Some("SSH-2.0-OpenSSH\r\n"));
        assert_eq!(
            look(&home, port),
            Liveness::Silent(format!(
                "POST /mcp on 127.0.0.1:{port}: the answer is not HTTP"
            ))
        );
        let port = server(Some(""));
        assert_eq!(
            look(&home, port),
            Liveness::Silent(format!(
                "POST /mcp on 127.0.0.1:{port}: the connection closed with no answer"
            ))
        );
    }

    #[test]
    fn a_stopped_or_silent_server_does_not_answer() {
        let home = installed("stopped");
        let port = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        match look(&home, port) {
            Liveness::Silent(why) => {
                assert!(
                    why.starts_with(&format!("POST /mcp on 127.0.0.1:{port}: ")),
                    "{why}"
                );
            }
            other => panic!("{other:?}"),
        }
        let port = server(None);
        let started = Instant::now();
        assert_eq!(
            liveness(&home, "1", "", port, Duration::from_secs(1)),
            Liveness::Silent(format!(
                "POST /mcp on 127.0.0.1:{port}: no answer within 1 s"
            ))
        );
        // Its own second and not the server's two minutes.
        assert!(started.elapsed() < Duration::from_secs(60));
    }

    #[test]
    fn the_probe_reaches_the_address_the_port_is_published_on() {
        let at = |a: &str| probe_addr(a, 8082).map(|s| s.to_string());
        assert_eq!(at("").as_deref(), Some("127.0.0.1:8082"));
        assert_eq!(at("0.0.0.0").as_deref(), Some("127.0.0.1:8082"));
        assert_eq!(at("::").as_deref(), Some("[::1]:8082"));
        assert_eq!(at("192.0.2.9").as_deref(), Some("192.0.2.9:8082"));
        assert_eq!(at("fe80::1").as_deref(), Some("[fe80::1]:8082"));
    }
}
