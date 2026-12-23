//! forge.sock of a planning turn's and a dev session's container, seen
//! from the laws of console/tests/dev.rs and plan_turns.rs: a stand-in of the container's client that writes only
//! the frames `wire::encode` makes, the bytes the container's own client
//! writes, and the waits around a command that serves it.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::{Duration, Instant};

use tehas_adapter_api::frame::{Body, Item};
use tehas_adapter_api::sockets::Port;
use tehas_adapter_api::typed::{decode, encode};
use tehas_core::home::TokenDir;
use tehas_forge_supervise::wire::{self, Ask};
use tehas_ports::fake::{Call, FakeSite, Faulty, World as FakeWorld};
use tehas_ports::{self as p, Actor, Scope};

use crate::common::World;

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

    /// The end of one call: its `{ok}` or its outcome's words.
    pub fn ask(&mut self, port: Port, method: &str, args: Item) -> Body {
        let ask = Ask {
            port,
            method: method.to_string(),
            args,
        };
        self.0.write_all(&wire::encode(&ask)).expect("written");
        loop {
            let mut head = [0u8; 4];
            self.0.read_exact(&mut head).expect("a reply");
            let mut bytes = vec![0u8; u32::from_be_bytes(head) as usize];
            self.0.read_exact(&mut bytes).expect("a whole reply");
            let (body, _) = Body::read(&bytes, 0, 0).expect("a body");
            if !body.has("chunk") {
                return body;
            }
        }
    }

    /// The text of #7, as the blueprints port reads it.
    pub fn read_7(&mut self) -> Result<String, String> {
        let n = p::BlueprintNo::new(7).expect("no zero");
        let args = encode(&(n, p::Depth::Cut { notes: 0 })).expect("encodes");
        let end = self.ask(Port::Blueprints, "blueprint", args);
        match end.get("ok") {
            Some(item) => {
                let got: p::Got<p::Blueprint> = decode(&item).map_err(|e| format!("{e:?}"))?;
                got.map(|b| b.body.trim_end().to_string())
                    .map_err(|o| format!("{o:?}"))
            }
            None => Err(end.text("outcome").unwrap_or("none").to_string()),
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
