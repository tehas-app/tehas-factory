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

/// Every other setting the host reads from its environment is unset where
/// its value is spaces alone, as before.
#[test]
fn the_other_settings_of_spaces_alone_read_as_unset() {
    let spaces = |_: &str| Some(" \t".to_string());
    for name in [REPO, RUN, COMPONENT, SOCK_DIR, LOGIN_UID, CREDENTIALS] {
        assert_eq!(setting(&spaces, name), None, "{name}");
    }
    let given = |_: &str| Some("x".to_string());
    assert_eq!(setting(&given, REPO).as_deref(), Some("x"));
}
