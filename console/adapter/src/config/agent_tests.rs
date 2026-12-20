//! The laws of the host's reading of the agent's uid: the socket stands
//! where that uid was named and nowhere else, a word that is no uid
//! stops the host at the load, and a child is told no agent at all.

use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A directory of a law, removed when the law lets go of it.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl std::ops::Deref for Temp {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

fn temp() -> Temp {
    let dir = std::env::temp_dir().join(format!(
        "agc-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .expect("a temporary directory");
    Temp(dir)
}

/// The uid this process runs as, standing for the host's own user.
fn own() -> u32 {
    rustix::process::geteuid().as_raw()
}

/// A passwd with this process's uid on one row, so the load names an
/// account for the host's own user.
fn passwd() -> String {
    format!("tehas-user:x:{0}:{0}::/nowhere:/bin/sh\n", own())
}

/// The layout the bootstrap makes, laid down in `run` under the id, and
/// the lookup of the five names the load asks, as the laws of
/// [`super::load`] give them.
fn happy(run: &Path, id: &str) -> impl Fn(&str) -> Option<String> {
    let sock = run.join(id).join("sock");
    fs::DirBuilder::new()
        .mode(0o700)
        .recursive(true)
        .create(&sock)
        .expect("the socket directory");
    let instance = run.join("instance");
    fs::create_dir(&instance).expect("the instance directory");
    let record = run.join("record");
    fs::write(&record, format!("{}\n", instance.display())).expect("the record");
    let (sock, record, run_dir, component, login) = (
        sock.display().to_string(),
        record.display().to_string(),
        run.join(id).display().to_string(),
        run.join("adapter.wasm").display().to_string(),
        own().to_string(),
    );
    move |name| match name {
        SOCK_DIR => Some(sock.clone()),
        INSTANCE_RECORD => Some(record.clone()),
        RUN => Some(run_dir.clone()),
        COMPONENT => Some(component.clone()),
        LOGIN_UID => Some(login.clone()),
        _ => None,
    }
}

/// The agent's socket stands where the unit named its uid, and nowhere
/// else: the uid read as given and the folder of the agent's own taken as
/// `agent` under the run directory; the setting unset, or of spaces
/// alone, the host is told no agent socket at all.
#[test]
fn the_host_holds_an_agent_socket_where_the_unit_named_the_uid() {
    let run = temp();
    let cfg = load(&happy(&run, "0a1b2c3d"), own(), &passwd(), "").expect("the host loads");
    assert_eq!(cfg.agent, None, "unset: no agent socket stands");
    let run = temp();
    let inner = happy(&run, "0a1b2c3d");
    let lookup = |name: &str| {
        if name == AGENT_UID {
            Some("4012".to_string())
        } else {
            inner(name)
        }
    };
    let cfg = load(&lookup, own(), &passwd(), "").expect("the host loads");
    let agent = cfg.agent.expect("the unit named the uid");
    assert_eq!(agent.uid, 4012);
    assert_eq!(agent.dir, run.join("0a1b2c3d").join("agent"));
    // The host's own reading of its environment holds the setting of
    // spaces alone for unset, as every other setting's does.
    assert_eq!(setting(&|_| Some(" \t ".to_string()), AGENT_UID), None);
}

/// The agent's uid may be the login user's own: the host loads, and each
/// socket keeps its own check, the group's on the five and the uid's on
/// the agent's.
#[test]
fn the_agents_uid_may_be_the_login_users_own() {
    let run = temp();
    let inner = happy(&run, "0a1b2c3d");
    let lookup = |name: &str| match name {
        AGENT_UID => Some(own().to_string()),
        _ => inner(name),
    };
    let cfg = load(&lookup, own(), &passwd(), "").expect("the host loads");
    assert_eq!(cfg.agent.expect("the unit named the uid").uid, own());
    let crate::peer::Peer::Login {
        login_uid,
        group_gid,
        ..
    } = cfg.peer
    else {
        panic!("the five are the login user's");
    };
    let sock = fs::metadata(&cfg.sock_dir).expect("the socket directory");
    assert_eq!(login_uid, own());
    assert_eq!(group_gid, std::os::unix::fs::MetadataExt::gid(&sock));
}

/// A word of the agent's uid that is no uid stops the host at the load,
/// before it binds, fetches or writes anything, and names the setting:
/// never is such a word read as unset, which would bind no socket where
/// one was asked for.
#[test]
fn an_agent_uid_that_is_no_uid_stops_the_host() {
    let passwd = passwd();
    for word in ["40x", "-3", "zebra", ""] {
        let run = temp();
        let inner = happy(&run, "0a1b2c3d");
        let lookup = |name: &str| {
            if name == AGENT_UID {
                Some(word.to_string())
            } else {
                inner(name)
            }
        };
        let why = load(&lookup, own(), &passwd, "").expect_err(&format!("{word:?} is no uid"));
        assert!(why.contains(AGENT_UID), "{word:?}: {why}");
    }
}

/// The child is told no agent: its peer is the account that started it,
/// its sockets are the folders of its own, and no agent socket stands in
/// any of them.
#[test]
fn a_child_is_told_no_agent() {
    let dir = temp();
    fs::set_permissions(&*dir, std::fs::Permissions::from_mode(0o700)).expect("mode 700");
    let args = crate::config::ChildArgs {
        socket: tehas_adapter_api::sockets::Socket::Console,
        projects: vec![tehas_ports::RepoName::new("acme/widgets").expect("a name")],
        dir: dir.to_path_buf(),
    };
    let cfg = child(&args, own()).expect("the child stands");
    assert_eq!(cfg.agent, None, "no unit names an agent to a child");
}

// The host's own reading of its environment, `from_env`, in a child of
// this law's binary: the setting is refused there as here, and a value
// that is no UTF-8 stops the host rather than reading as unset.

/// What the child run of [`agent_env_in_a_child`] is to find: `refused`,
/// `none` or `bound`.
const CHILD: &str = "TEHAS_ADAPTER_LAW_AGENT_ENV";

/// The real `from_env`, in a child process this law's binary runs with an
/// environment of its own: the layout it needs, the agent's uid as `word`
/// gives it and nothing else. The child cannot race any other law, and
/// the reading it runs is the host's own, reader and all.
fn from_env_of(word: Option<OsString>, want: &str) {
    let run = temp();
    let id = "0a1b2c3d";
    let sock = run.join(id).join("sock");
    fs::create_dir_all(&sock).expect("the socket directory");
    let instance = run.join("instance");
    fs::create_dir(&instance).expect("the instance directory");
    let record = run.join("record");
    fs::write(&record, format!("{}\n", instance.display())).expect("the record");
    let own = rustix::process::geteuid().as_raw().to_string();
    let mut cmd = std::process::Command::new(std::env::current_exe().expect("the law's binary"));
    cmd.env_clear()
        .args(["--exact", "config::agent_tests::agent_env_in_a_child"])
        .env(CHILD, want)
        .env(SOCK_DIR, &sock)
        .env(INSTANCE_RECORD, &record)
        .env(RUN, run.join(id))
        .env(COMPONENT, run.join("adapter.wasm"))
        .env(LOGIN_UID, &own);
    if let Some(word) = &word {
        cmd.env(AGENT_UID, word);
    }
    let out = cmd.output().expect("the child runs");
    let told = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && told.contains("1 passed"),
        "{word:?} is {want}: {told}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The real reading: a word of the agent's uid that is no uid is refused
/// and names the setting, a value that is no UTF-8 stops the host rather
/// than read as unset, unset is no socket, and a uid is taken as given.
#[test]
fn the_real_reading_refuses_an_agent_uid_it_cannot_read() {
    from_env_of(Some(OsString::from("zebra")), "refused");
    from_env_of(Some(OsString::from_vec(vec![0xff, 0xfe])), "refused");
    from_env_of(None, "none");
    from_env_of(Some(OsString::from("4012")), "bound");
}

/// The child run of [`from_env_of`]: nothing unless [`CHILD`] is set.
#[test]
fn agent_env_in_a_child() {
    let Some(want) = std::env::var_os(CHILD) else {
        return;
    };
    let got = from_env(rustix::process::geteuid().as_raw());
    if want == "refused" {
        let why = match got {
            Err(why) => why,
            Ok(cfg) => panic!("{AGENT_UID} is read as {:?}", cfg.agent),
        };
        assert!(why.contains(AGENT_UID), "{why}");
    } else if want == "none" {
        let cfg = got.expect("the host loads");
        assert_eq!(cfg.agent, None, "unset is no agent socket");
    } else {
        let cfg = got.expect("the host loads");
        let agent = cfg.agent.expect("the unit named the uid");
        assert_eq!(agent.uid, 4012);
        assert!(agent.dir.ends_with("agent"), "the folder of its own");
    }
}
