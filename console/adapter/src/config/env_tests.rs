//! The laws of the host's own reading of its environment: the upstream's
//! two settings reach their reader as the environment gives them, and
//! every example of them is taken or refused through that reading as it
//! is by the reader alone.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

include!("../egress/config/examples.rs");

/// Where systemd puts the unit's credentials.
const CREDENTIALS: &str = "CREDENTIALS_DIRECTORY";

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A directory of a law, removed when the law lets go of it.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A credentials directory holding the long lived client certificate of
/// the fixtures and its key, under the ids the unit loads them by.
fn credentials() -> Temp {
    let dir = std::env::temp_dir().join(format!(
        "env-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir_all(&dir).expect("a temporary directory");
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/upstream");
    for (id, name) in [
        ("upstream-cert", "client-long.pem"),
        ("upstream-key", "client-long-key.pem"),
    ] {
        fs::copy(fixtures.join(name), dir.join(id)).expect("the credential is written");
    }
    Temp(dir)
}

/// The host's reading of an environment that holds `upstream` and `pins`
/// and the credentials in `dir`, as `from_env` reads it: the environment
/// is a law's own, never the process's, so no other law sees it.
fn through_the_host(
    upstream: Option<&str>,
    pins: &str,
    dir: &Path,
) -> Result<Option<crate::egress::config::Upstream>, String> {
    let dir = dir.display().to_string();
    let var = |name: &str| match name {
        UPSTREAM => upstream.map(str::to_string),
        UPSTREAM_SPKI => Some(pins.to_string()),
        CREDENTIALS => Some(dir.clone()),
        _ => None,
    };
    crate::egress::config::load(&|name| setting(&var, name))
}

/// Every example of the upstream settings, read by the host from its
/// environment: taken or refused as the table says. A value of spaces,
/// tabs, line ends or no break spaces alone is refused, never the direct
/// path: that is unset, empty or `direct` alone.
#[test]
fn the_host_reads_the_upstream_settings_as_they_are() {
    let dir = credentials();
    for (name, value, taken) in EXAMPLES {
        let got = if *name == UPSTREAM {
            through_the_host(Some(value), PIN_A, &dir.0)
        } else {
            through_the_host(Some("https://upstream.test"), value, &dir.0)
        };
        if *taken {
            assert!(
                matches!(got, Ok(Some(_))),
                "{name} {value:?} is taken: {got:?}"
            );
        } else {
            let why = got.expect_err(&format!("{name} {value:?} is refused"));
            assert!(why.contains(name), "{value:?}: {why}");
        }
    }
    for value in ["\n", "\t", "\u{a0}", " \t\r\n"] {
        let why = through_the_host(Some(value), PIN_A, &dir.0)
            .expect_err(&format!("{UPSTREAM} {value:?} is refused"));
        assert!(why.contains(UPSTREAM), "{value:?}: {why}");
    }
    for value in [None, Some("")] {
        let got = through_the_host(value, PIN_A, &dir.0);
        assert!(matches!(got, Ok(None)), "{value:?} is direct: {got:?}");
    }
}

/// Every setting the host reads from its environment except the upstream,
/// its pinned keys and the socket directory is unset where its value is
/// spaces alone, as before. Those three are read as they are, so their own
/// readers refuse such a value by name.
#[test]
fn the_other_settings_of_spaces_alone_read_as_unset() {
    let spaces = |_: &str| Some(" \t".to_string());
    for name in [REPO, RUN, COMPONENT, LOGIN_UID, CREDENTIALS] {
        assert_eq!(setting(&spaces, name), None, "{name}");
    }
    assert_eq!(
        setting(&spaces, SOCK_DIR).as_deref(),
        Some(" \t"),
        "the socket directory reaches its reader as it is"
    );
    let given = |_: &str| Some("x".to_string());
    assert_eq!(setting(&given, REPO).as_deref(), Some("x"));
}

/// What the child run of [`from_env_in_a_child`] is to find: `refused` or
/// `direct`. Unset, as in every other run, that law asks nothing.
const CHILD: &str = "TEHAS_ADAPTER_LAW_FROM_ENV";

/// The real `from_env`, in a child process this law's binary runs with
/// an environment of its own: the layout `from_env` needs, the upstream
/// as `upstream` gives it and nothing else. The child cannot race any
/// other law, and the reading it runs is the host's own, reader and all.
fn from_env_of(upstream: Option<&str>, want: &str) {
    let dir = credentials();
    let sock = dir.0.join("id-one").join("sock");
    fs::create_dir_all(&sock).expect("the socket directory");
    let instance = dir.0.join("instance");
    fs::create_dir(&instance).expect("the instance directory");
    let record = dir.0.join("record");
    fs::write(&record, format!("{}\n", instance.display())).expect("the record");
    let own = rustix::process::geteuid().as_raw().to_string();
    let mut cmd = std::process::Command::new(std::env::current_exe().expect("the law's binary"));
    cmd.env_clear()
        .args(["--exact", "config::env_tests::from_env_in_a_child"])
        .env(CHILD, want)
        .env(SOCK_DIR, &sock)
        .env(INSTANCE_RECORD, &record)
        .env(RUN, dir.0.join("id-one"))
        .env(COMPONENT, dir.0.join("adapter.wasm"))
        .env(LOGIN_UID, &own);
    if let Some(value) = upstream {
        cmd.env(UPSTREAM, value);
    }
    let out = cmd.output().expect("the child runs");
    let told = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && told.contains("1 passed"),
        "{upstream:?} is {want}: {told}{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// The host's own reading of its environment, `from_env` with its own
/// reader, refuses an upstream of spaces, a line end or a no break space
/// alone and names the setting, never its value: read as unset, it would
/// be the direct path. Unset or empty is the direct path.
#[test]
fn the_real_reading_refuses_an_upstream_of_spaces_alone() {
    for value in ["   ", "\n", "\u{a0}"] {
        from_env_of(Some(value), "refused");
    }
    for value in [None, Some("")] {
        from_env_of(value, "direct");
    }
}

/// The child run of [`from_env_of`]: nothing unless [`CHILD`] is set.
#[test]
fn from_env_in_a_child() {
    let Some(want) = std::env::var_os(CHILD) else {
        return;
    };
    let got = from_env(rustix::process::geteuid().as_raw());
    if want == "refused" {
        let value = std::env::var(UPSTREAM).expect("the upstream is set");
        let why = match got {
            Err(why) => why,
            Ok(cfg) => panic!("{UPSTREAM} {value:?} is read as {:?}", cfg.upstream),
        };
        assert!(why.contains(UPSTREAM), "{value:?}: {why}");
        assert!(!why.contains(&value), "{value:?} is told: {why}");
    } else {
        let cfg = got.expect("the host loads");
        assert!(cfg.upstream.is_none(), "direct: {:?}", cfg.upstream);
    }
}
