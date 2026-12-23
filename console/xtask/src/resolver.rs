//! resolver-check: the tests that ask the machine's resolver or reach a
//! host off the machine (tehas-app/tehas-factory#5771). It runs `cargo
//! nextest run --locked` with the arguments given under strace, which notes
//! each process started, each datagram sent and each connect, and names
//! every test whose processes sent a question of the name service or
//! connected to an address off the machine: the program and what it asked.
//! A test gives the programs it starts the tests' resolver
//! (`tehas_core::testing::RESOLVER`) and git a mail address
//! (`tehas_core::testing::EMAIL`), and so asks nothing.
//!
//! A question sent outside every test, by cargo or nextest, is said and
//! does not fail the check. A connect to port 0 sends nothing: the system's
//! resolver makes one to order the addresses of an answer.
//!
//! Exit: 1 when a test asked; else nextest's own code; 69 when strace
//! cannot be run.

use std::collections::{BTreeMap, HashMap};
use std::io::BufRead;
use std::process::{Command, ExitCode};

/// What strace notes: the starts of processes and programs, what is sent
/// over a socket that names no peer, and every connect.
const TRACED: &str = "trace=connect,sendto,sendmmsg,execve,clone,clone3,fork,vfork";

/// `resolver-check [nextest argument...]`: the tests of this workspace,
/// wherever it is run from.
pub fn run(args: &[String]) -> ExitCode {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../Cargo.toml");
    let dir = std::env::temp_dir().join(format!("resolver-check-{}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("xtask: resolver-check: {}: {e}", dir.display());
        return ExitCode::from(1);
    }
    let file = dir.join("trace");
    let ran = Command::new("strace")
        .args(["-f", "-qq", "-xx", "-s", "512", "-e", TRACED, "-o"])
        .arg(&file)
        .args(["cargo", "nextest", "run", "--locked", "--manifest-path"])
        .arg(&manifest)
        .args(args)
        .status();
    let read = std::fs::File::open(&file).map(std::io::BufReader::new);
    let mut trace = Trace::default();
    if let Ok(read) = read {
        for line in read.split(b'\n').map_while(Result::ok) {
            trace.line(&String::from_utf8_lossy(&line));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    let status = match ran {
        Ok(status) => status,
        Err(e) => {
            eprintln!("xtask: resolver-check: strace cannot be run: {e}");
            return ExitCode::from(69);
        }
    };
    let mut asked = false;
    for ((test, program, what), n) in &trace.found {
        match test {
            Some(test) => {
                asked = true;
                eprintln!("resolver-check: {test}: {program} {what} ({n})");
            }
            None => eprintln!("resolver-check: outside the tests: {program} {what} ({n})"),
        }
    }
    if asked {
        eprintln!("resolver-check: a test asked the machine's resolver or reached off the machine");
        return ExitCode::from(1);
    }
    eprintln!("resolver-check: no test asked the machine's resolver or reached off the machine");
    ExitCode::from(status.code().map_or(1, |c| u8::try_from(c).unwrap_or(1)))
}

/// What one test, or no test, asked: the test, the program, what it did.
type Key = (Option<String>, String, String);

/// The processes of a trace read so far, and what they asked.
#[derive(Default)]
struct Trace {
    parent: HashMap<u32, u32>,
    program: HashMap<u32, String>,
    test: HashMap<u32, String>,
    /// The line at which a process last started a program.
    started: HashMap<u32, u64>,
    /// A call not yet ended, with the line it began at.
    open: HashMap<u32, (String, u64)>,
    at: u64,
    found: BTreeMap<Key, u64>,
}

impl Trace {
    /// One line of `strace -f -xx`: `<pid> <call>`, or a part of one.
    fn line(&mut self, line: &str) {
        let Some((pid, rest)) = line.split_once(' ') else {
            return;
        };
        let Ok(pid) = pid.parse::<u32>() else {
            return;
        };
        let rest = rest.trim_start();
        self.at += 1;
        if let Some(begun) = rest.strip_suffix("<unfinished ...>") {
            self.open.insert(pid, (begun.to_string(), self.at));
            return;
        }
        let (call, began) = match rest.strip_prefix("<... ") {
            Some(resumed) => {
                let tail = resumed.split_once("resumed>").map_or("", |(_, t)| t);
                let (head, began) = self.open.remove(&pid).unwrap_or_default();
                (format!("{head}{tail}"), began)
            }
            None => (rest.to_string(), self.at),
        };
        let name = call.split('(').next().unwrap_or("");
        match name {
            "clone" | "clone3" | "fork" | "vfork" => self.forked(pid, &call, began),
            "execve" => self.started(pid, &call),
            "connect" => self.connected(pid, &call),
            "sendto" | "sendmmsg" => {
                for bytes in quoted(&call) {
                    if let Some(name) = question(&bytes) {
                        self.note(pid, format!("asks {name}"));
                    }
                }
            }
            _ => {}
        }
    }

    /// A new process: what an old one of its number left goes, unless the
    /// child started its program before its parent's call ended.
    fn forked(&mut self, pid: u32, call: &str, began: u64) {
        let Some(child) = result(call).and_then(|r| u32::try_from(r).ok()) else {
            return;
        };
        self.parent.insert(child, pid);
        if self.started.get(&child).is_none_or(|&at| at < began) {
            self.program.remove(&child);
            self.test.remove(&child);
        }
    }

    /// A program started: its name and first words, and the test it runs
    /// when nextest started it for one.
    fn started(&mut self, pid: u32, call: &str) {
        if result(call) != Some(0) {
            return;
        }
        let words: Vec<String> = quoted(call)
            .iter()
            .map(|b| String::from_utf8_lossy(b).into_owned())
            .collect();
        let Some(path) = words.first() else {
            return;
        };
        let base = path.rsplit('/').next().unwrap_or(path);
        let binary = without_hash(base);
        // The first word after the path is the argument list's own first.
        let said: Vec<&str> = words.iter().skip(2).take(3).map(String::as_str).collect();
        let program = [binary, &said.join(" ")].join(" ").trim().to_string();
        self.program
            .insert(pid, program.chars().take(120).collect());
        self.started.insert(pid, self.at);
        match words.iter().position(|w| w == "--exact") {
            Some(i) => {
                let name = words.get(i + 1).map_or("", String::as_str);
                self.test.insert(pid, format!("{binary} {name}"));
            }
            None => {
                self.test.remove(&pid);
            }
        }
    }

    /// A connect to an address off the machine on a port that sends.
    fn connected(&mut self, pid: u32, call: &str) {
        let Some(port) = between(call, "_port=htons(", ")").and_then(|p| p.parse::<u16>().ok())
        else {
            return;
        };
        let at = quoted(call)
            .into_iter()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
            .next()
            .unwrap_or_default();
        let local = at.starts_with("127.") || at == "::1" || at.starts_with("::ffff:127.");
        if port == 0 || at.is_empty() || local {
            return;
        }
        let what = if port == 53 {
            format!("connects to the resolver at {at}")
        } else {
            format!("connects to {at} port {port}")
        };
        self.note(pid, what);
    }

    fn note(&mut self, pid: u32, what: String) {
        let test = self.up(&self.test, pid).map(str::to_string);
        let program = self.up(&self.program, pid).unwrap_or("?").to_string();
        *self.found.entry((test, program, what)).or_default() += 1;
    }

    /// What `pid` or its nearest forebear holds in `table`.
    fn up<'a>(&self, table: &'a HashMap<u32, String>, mut pid: u32) -> Option<&'a str> {
        for _ in 0..100_000 {
            if let Some(v) = table.get(&pid) {
                return Some(v);
            }
            pid = *self.parent.get(&pid)?;
        }
        None
    }
}

/// The number a call returned: the digits after its last `= `.
fn result(call: &str) -> Option<i64> {
    let (_, tail) = call.rsplit_once("= ")?;
    tail.split_whitespace().next()?.parse().ok()
}

/// The text between `open` and the next `close`.
fn between<'a>(text: &'a str, open: &str, close: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(open)?;
    rest.split_once(close).map(|(inner, _)| inner)
}

/// A test binary's name without the hash cargo gives it.
fn without_hash(base: &str) -> &str {
    match base.rsplit_once('-') {
        Some((name, hash)) if hash.len() == 16 && hash.bytes().all(|b| b.is_ascii_hexdigit()) => {
            name
        }
        _ => base,
    }
}

/// The bytes of every string strace wrote with `-xx`: `"\x61\x62"`.
fn quoted(call: &str) -> Vec<Vec<u8>> {
    let mut found = Vec::new();
    let mut rest = call;
    while let Some(i) = rest.find("\"\\x") {
        rest = &rest[i + 1..];
        let mut bytes = Vec::new();
        while let Some(hex) = rest.strip_prefix("\\x") {
            let Some(b) = hex.get(..2).and_then(|h| u8::from_str_radix(h, 16).ok()) else {
                break;
            };
            bytes.push(b);
            rest = &hex[2..];
        }
        if rest.starts_with('"') {
            found.push(bytes);
        }
    }
    found
}

/// The name a datagram asks of the name service, with the kind of record,
/// when it is one question: a header, one name of plain labels, a type.
fn question(bytes: &[u8]) -> Option<String> {
    let header = bytes.get(..12)?;
    if header[2] & 0x80 != 0 || header[4..6] != [0, 1] {
        return None;
    }
    let mut labels = Vec::new();
    let mut i = 12;
    loop {
        let n = usize::from(*bytes.get(i)?);
        if n == 0 {
            break;
        }
        let label = bytes.get(i + 1..i + 1 + n)?;
        if !label
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(b))
        {
            return None;
        }
        labels.push(String::from_utf8_lossy(label).into_owned());
        i += n + 1;
    }
    let kind = bytes.get(i + 1..i + 3)?;
    let kind = match u16::from_be_bytes([kind[0], kind[1]]) {
        1 => "A".to_string(),
        28 => "AAAA".to_string(),
        other => format!("type {other}"),
    };
    (!labels.is_empty()).then(|| format!("{} {kind}", labels.join(".")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text` as strace -xx writes a string.
    fn x(text: &[u8]) -> String {
        let hex: String = text.iter().map(|b| format!("\\x{b:02x}")).collect();
        format!("\"{hex}\"")
    }

    /// The question of `name`'s A record as a resolver sends it.
    fn ask(name: &str) -> Vec<u8> {
        let mut q = vec![0x12, 0x34, 0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in name.split('.') {
            q.push(label.len() as u8);
            q.extend_from_slice(label.as_bytes());
        }
        q.extend_from_slice(&[0, 0, 1, 0, 1]);
        q
    }

    fn exec(pid: u32, path: &str, args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| x(a.as_bytes())).collect();
        format!(
            "{pid} execve({}, [{}], 0x7ffd /* 9 vars */) = 0",
            x(path.as_bytes()),
            args.join(", ")
        )
    }

    fn read(lines: &[String]) -> Vec<(Key, u64)> {
        let mut t = Trace::default();
        for l in lines {
            t.line(l);
        }
        t.found.into_iter().collect()
    }

    /// The test nextest ran with --exact is named with the program of its
    /// child that sent the question, and the name it asked.
    #[test]
    fn a_question_a_program_of_a_test_sent_names_the_test_and_the_program() {
        let found = read(&[
            exec(10, "/t/deps/status-0123456789abcdef", &["/t/deps/status-0123456789abcdef", "--exact", "a_case", "--nocapture"]),
            "10 clone3({flags=CLONE_VM|CLONE_VFORK, exit_signal=SIGCHLD}, 88) = 11".to_string(),
            exec(11, "/h/console-bin", &["/h/console-bin", "status", "--json"]),
            "11 clone(child_stack=0x7f, flags=CLONE_VM|CLONE_THREAD) = 12".to_string(),
            "12 connect(5, {sa_family=AF_INET, sin_port=htons(53), sin_addr=inet_addr(\"\\x31\\x32\\x37\\x2e\\x30\\x2e\\x30\\x2e\\x35\\x33\")}, 16) = 0".to_string(),
            format!("12 sendmmsg(5, [{{msg_hdr={{msg_name=NULL, msg_namelen=0, msg_iov=[{{iov_base={}, iov_len=32}}], msg_iovlen=1}}, msg_len=32}}], 1, MSG_NOSIGNAL) = 1", x(&ask("api.github.com"))),
        ]);
        assert_eq!(
            found,
            [(
                (
                    Some("status a_case".to_string()),
                    "console-bin status --json".to_string(),
                    "asks api.github.com A".to_string()
                ),
                1
            )]
        );
    }

    /// A child that starts its program before its parent's call to make
    /// it ends, as vfork does, keeps that program.
    #[test]
    fn a_child_that_starts_before_its_parent_s_call_ends_keeps_its_program() {
        let found = read(&[
            exec(
                10,
                "/t/deps/plan-0123456789abcdef",
                &["/t/deps/plan-0123456789abcdef", "--exact", "b_case"],
            ),
            "10 vfork( <unfinished ...>".to_string(),
            exec(11, "/usr/bin/getent", &["getent", "hosts", "forge.example"]),
            "10 <... vfork resumed>)            = 11".to_string(),
            format!(
                "11 sendto(4, {}, 33, MSG_NOSIGNAL, NULL, 0) = 33",
                x(&ask("forge.example"))
            ),
        ]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0 .0.as_deref(), Some("plan b_case"));
        assert_eq!(found[0].0 .1, "getent hosts forge.example");
        assert_eq!(found[0].0 .2, "asks forge.example A");
    }

    /// A connect to port 0 or to the machine itself sends nothing off it;
    /// one to a host off the machine is named with the address and port.
    #[test]
    fn only_a_connect_off_the_machine_that_sends_is_named() {
        let to = |at: &str, port: u16| {
            format!(
                "20 connect(3, {{sa_family=AF_INET, sin_port=htons({port}), sin_addr=inet_addr({})}}, 16) = 0",
                x(at.as_bytes())
            )
        };
        let found = read(&[
            exec(
                20,
                "/t/deps/update-0123456789abcdef",
                &["/t/deps/update-0123456789abcdef", "--exact", "c"],
            ),
            to("185.199.108.133", 0),
            to("127.0.0.1", 8080),
            to("140.82.121.4", 443),
        ]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0 .2, "connects to 140.82.121.4 port 443");
    }

    /// Bytes that are no single question, such as a frame of a served
    /// socket, ask nothing; a trace with no question finds nothing.
    #[test]
    fn bytes_that_are_no_question_ask_nothing() {
        assert_eq!(question(b"{\"api\":1}"), None);
        let mut answer = ask("api.github.com");
        answer[2] |= 0x80;
        assert_eq!(question(&answer), None);
        let found = read(&[
            exec(
                30,
                "/t/deps/dispatch_poll-0123456789abcdef",
                &["/t/deps/dispatch_poll-0123456789abcdef", "--exact", "d"],
            ),
            format!("30 sendto(7, {}, 9, 0, NULL, 0) = 9", x(b"{\"api\":1}")),
        ]);
        assert!(found.is_empty(), "{found:?}");
    }
}
