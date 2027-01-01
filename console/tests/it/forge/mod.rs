//! forge.sock of a planning turn's and a dev session's container, seen
//! from the laws of console/tests/it/dev.rs and plan_turns.rs: a stand-in of the container's client that writes only
//! the frames `wire::encode` makes, the bytes the container's own client
//! writes, and the waits around a command that serves it.

use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use tehas_adapter_api::frame::Item;
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::{decode, encode};
use tehas_core::home::TokenDir;
use tehas_forge_supervise::wire::{self, Ask, Reply};
use tehas_ports::fake::{Call, FakeSite, Faulty, World as FakeWorld};
use tehas_ports::{self as p, Actor, Scope};

use crate::common::World;

#[path = "../../../cycle/tests/forge_client/mod.rs"]
mod forge_client;

pub use forge_client::{data, forge};

/// The text of #7 in the world the laws serve.
pub const TEXT: &str = "Fix it.";

/// The world the laws serve: #7 with its text.
pub fn world() -> FakeWorld {
    FakeWorld::new()
        .named("acme/widget")
        .ticket(7, |t| t.text(TEXT).raw(TEXT))
}

/// The token command of the home answers each row with the token its kept
/// folder holds, as the real one keeps it: a session's road reads its
/// whole token back from there. The secrets of the lend's and of the
/// session's token are returned: the supervisor's calls carry the first,
/// and the container holds the second.
pub fn rows_answered(w: &World) -> [String; 2] {
    let dir = |d: TokenDir| w.at().token_dir(d).join("token");
    // The lend's token stands kept as the session's does, under its own
    // secret.
    let (session, lend) = (dir(TokenDir::Session), dir(TokenDir::Lend));
    std::fs::create_dir_all(lend.parent().expect("a folder")).expect("made");
    for name in ["user", "token.expires"] {
        std::fs::copy(session.with_file_name(name), lend.with_file_name(name)).expect("kept");
    }
    std::fs::write(&lend, "ghs_lend\n").expect("kept");
    let program = w.home.join("bin/tehasbot");
    std::fs::write(
        &program,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"$T/calls/tehasbot\"\n\
             case \" $* \" in *\" --session \"*) cat '{}' ;; *\" --lend \"*) cat '{}' ;; *) cat '{}' ;; esac\n",
            dir(TokenDir::Session).display(),
            dir(TokenDir::Lend).display(),
            dir(TokenDir::App).display()
        ),
    )
    .expect("written");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).expect("mode");
    [TokenDir::Lend, TokenDir::Session].map(|row| {
        let secret = std::fs::read_to_string(dir(row)).expect("kept");
        let secret = secret.trim().to_string();
        assert!(secret.len() > 4, "a secret to look for");
        secret
    })
}

/// The home's state store answers `id` as the project's id on record.
pub fn on_record(w: &World, id: &str) {
    let store = w.home.join("libexec/store");
    std::fs::create_dir_all(store.parent().expect("a folder")).expect("made");
    tehas_core::testing::write_exe(
        &store,
        format!(
            "#!/bin/sh\necho '{{\"api\":1,\"ok\":true,\"verb\":\"project-pin\",\"id\":\"{id}\"}}'\n"
        ),
    )
    .expect("written");
}

/// Whether a process of the job in `pid`, a job of its own, is still there
/// after `secs`. What is left is killed.
pub fn left_behind(pid: &str, secs: u64) -> bool {
    let job = format!("-{}", pid.trim());
    let kill = |signal: &str| {
        let sent = std::process::Command::new("kill")
            .args([signal, "--", &job])
            .stderr(std::process::Stdio::null())
            .status();
        sent.expect("kill runs").success()
    };
    let until = Instant::now() + Duration::from_secs(secs);
    while kill("-0") {
        if Instant::now() >= until {
            kill("-KILL");
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// The stand-in of the container's client.
pub struct Client(UnixStream);

impl Client {
    pub fn connect(path: &Path) -> Client {
        let stream = UnixStream::connect(path).expect("forge.sock answers");
        stream
            .set_read_timeout(Some(Duration::from_secs(120)))
            .expect("a timeout");
        Client(stream)
    }

    /// The end of one call.
    pub fn ask(&mut self, port: Port, method: &str, args: Item) -> Reply {
        let ask = Ask {
            port,
            method: method.to_string(),
            args,
        };
        self.0.write_all(&wire::encode(&ask)).expect("written");
        loop {
            match wire::read_reply(&mut self.0).expect("a reply") {
                Reply::Chunk(_) => {}
                end => return end,
            }
        }
    }

    /// The text of #7, as the blueprints port reads it.
    pub fn read_7(&mut self) -> Result<String, String> {
        let n = p::BlueprintNo::new(7).expect("no zero");
        let args = encode(&(n, p::Depth::Cut { notes: 0 })).expect("encodes");
        match self.ask(Port::Blueprints, "blueprint", args) {
            Reply::Answer(item) => {
                let got: p::Got<p::Blueprint> = decode(&item).map_err(|e| format!("{e:?}"))?;
                got.map(|b| b.body.trim_end().to_string())
                    .map_err(|o| format!("{o:?}"))
            }
            other => Err(format!("{other:?}")),
        }
    }
}

/// Waits until `sock` answers, for at most `secs`: true where it does.
pub fn answers_within(sock: &Path, secs: u64) -> bool {
    let until = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < until {
        if UnixStream::connect(sock).is_ok() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// Waits until `file` stands, for at most `secs`: true where it does.
pub fn stands_within(file: &Path, secs: u64) -> bool {
    let until = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < until {
        if file.is_file() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

/// The calls the site was asked by forge.sock's caller name.
pub fn forge_calls(site: &Faulty<FakeSite>) -> Vec<Call> {
    site.asked()
        .into_iter()
        .filter(|c| c.caller.as_str() == "forge")
        .collect()
}

/// Every call of forge.sock went out as the session, `Ours(Session)`, and
/// one of them read #7.
pub fn all_as_the_session(calls: &[Call]) {
    assert!(!calls.is_empty(), "forge.sock asked the site nothing");
    for call in calls {
        assert_eq!(call.by, Actor::Ours(Scope::Session), "{call:?}");
    }
}

/// Every file under `dir`, at any depth, as text, one after another.
pub fn all_files(dir: &Path) -> String {
    let mut out = String::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.is_dir() {
            out.push_str(&all_files(&p));
        } else if meta.is_file() {
            out.push_str(&String::from_utf8_lossy(
                &std::fs::read(&p).unwrap_or_default(),
            ));
        }
    }
    out
}

/// The line a docker stub adds to record the marks its environment
/// carries, the cycles' and the dispatcher's, one name a line.
pub const MARKS_SEEN: &str =
    "env | sed -n 's/^\\(TEHAS_[A-Z]*_MARK\\)=.*/\\1/p' >>\"$T/calls/marks.seen\"";
