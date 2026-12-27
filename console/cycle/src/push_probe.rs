//! `tehas-cycle push-probe`: ask the sandbox whether it can push, for no issue.
//!
//! While `state/push-fault.json` stands the poll starts no cycle and no
//! refresh, so no start is there to find out that the push works again. The
//! poll starts this in its place, as tehas-push-probe.service. The poll never
//! holds a token: this asks for the cycle's own, as a start does.
//!
//! The container is a start's push check (`sandbox::push_check`): the same
//! network, security options, mount of the cycle's two credential files, and
//! dry run. It differs in three things. Its tree is a clone of one commit made
//! for the probe, never the workspace of an issue. It is given no model key and
//! no setting of the runner. It has a name, so what a killed probe left running
//! can be removed.
//!
//! A pass takes the fault off, unless a start wrote one after this began. A
//! refusal writes it fresh, and the poll's wait begins again. A host that could
//! not ask leaves the file as it is and exits 78, and the poll asks again.
//!
//! TERM, INT and HUP remove the container and the tree. A probe killed outright
//! cannot: its unit's ExecStopPost runs `tehasbot push-probe --clean`, and the
//! next probe removes them too. The tree holds no credential.

use crate::index::remove_container;
use crate::work::app_token;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tehas_core::exit;
use tehas_core::home::{Home, State, TokenDir};
use tehas_core::sandbox::{self, Kind};
use tehas_core::slice;
use tehas_core::time;

/// How long the container may take to push nothing, as for a start's check.
const WAIT: u64 = 300;

fn var(name: &str) -> String {
    env::var(name).unwrap_or_default()
}

/// The fault on file, told apart from one written later: every writer renames
/// a new file over it.
fn on_file(home: &Path) -> Option<(u64, i64, i64)> {
    let m = fs::symlink_metadata(home.join(sandbox::PUSH_FAULT)).ok()?;
    Some((m.ino(), m.mtime(), m.mtime_nsec()))
}

/// The signal that came, and what ends the container once one did.
struct Stop {
    came: Arc<AtomicUsize>,
    over: Arc<AtomicBool>,
    guard: Option<thread::JoinHandle<()>>,
}

impl Stop {
    fn listen() -> std::io::Result<Stop> {
        let came = Arc::new(AtomicUsize::new(0));
        let over = Arc::new(AtomicBool::new(false));
        for sig in [SIGTERM, SIGINT, SIGHUP] {
            signal_hook::flag::register_usize(sig, Arc::clone(&came), sig as usize)?;
        }
        let (seen, done) = (Arc::clone(&came), Arc::clone(&over));
        // Again until the probe is over: a container made after the first
        // removal is removed too.
        let guard = thread::spawn(move || {
            while !done.load(Ordering::SeqCst) {
                if seen.load(Ordering::SeqCst) != 0 {
                    remove_container(sandbox::PUSH_PROBE);
                }
                thread::sleep(Duration::from_millis(200));
            }
        });
        Ok(Stop {
            came,
            over,
            guard: Some(guard),
        })
    }

    fn signal(&self) -> Option<usize> {
        Some(self.came.load(Ordering::SeqCst)).filter(|s| *s != 0)
    }
}

impl Drop for Stop {
    fn drop(&mut self) {
        self.over.store(true, Ordering::SeqCst);
        if let Some(g) = self.guard.take() {
            let _ = g.join();
        }
    }
}

/// What the check runs, or why this host cannot ask. The credential files are
/// written by the token command, in the folder every start uses.
fn words(home: &Path, console: &str, place: &Path) -> Result<Vec<String>, String> {
    let image = var("PI_ENSEMBLE_IMAGE");
    if image.is_empty() {
        return Err("PI_ENSEMBLE_IMAGE names no sandbox image".into());
    }
    if sandbox::image_holds_helper(&image) == Ok(false) {
        return Err(format!(
            "the sandbox image {image} is older than this host: it carries no {}; build it with {}",
            sandbox::CREDENTIAL_HELPER,
            home.join("sandbox/build.sh").display()
        ));
    }
    tehas_core::settings::checkout()?;
    let branch = tehas_core::settings::branch()?;
    let load = slice::Load::from_env();
    let taken = sandbox::take(&slice::Host::here(), &load, "the slice", "a probe")?;
    let network = sandbox::network(&var("PI_ENSEMBLE_HOST_ALIASES"))?;
    let wd = var("TEHAS_WORK_DIR");
    let who = sandbox::Identity {
        tree: &wd,
        name: "",
        email: "",
    };
    let vars = sandbox::env_options(Kind::Cycle, &who, &[], &[])?;
    let tree = place.join("tree").to_string_lossy().into_owned();
    fs::create_dir_all(place).map_err(|e| format!("{}: {e}", place.display()))?;
    if !sandbox::clone(&var("TEHAS_WORK_REPO"), &tree, &branch, 1) {
        return Err("the checkout could not be cloned".into());
    }
    app_token(console)?;
    let credentials = Home::new(home)
        .token_dir(TokenDir::Cycle)
        .to_string_lossy()
        .into_owned();
    let mut words = sandbox::push_check(
        &taken.security,
        &sandbox::user(),
        &vars,
        &network,
        &sandbox::CheckMounts {
            tree: &wd,
            host: &tree,
            credentials: &credentials,
        },
        &image,
    );
    // After `docker run`.
    words.splice(2..2, ["--name", sandbox::PUSH_PROBE].map(String::from));
    Ok(words)
}

fn not_asked(why: &str) -> u8 {
    eprintln!(
        "tehasbot push-probe: WARN: the sandbox could not be asked whether it can push: {}: the push fault stays as it is",
        tehas_core::mask::mask(why)
    );
    exit::SETTINGS
}

fn ask(home: &Path, console: &str, place: &Path, stop: &Stop) -> (u8, String) {
    let before = on_file(home);
    let words = match words(home, console, place) {
        Ok(w) => w,
        Err(why) => return (not_asked(&why), String::new()),
    };
    if stop.signal().is_some() {
        return (exit::SETTINGS, String::new());
    }
    let wait = var("TEHAS_PREFLIGHT_WAIT").parse().unwrap_or(WAIT);
    let said = sandbox::probe_push(&words, Duration::from_secs(wait), &place.join("log"));
    // A push that a stop cut short was not refused.
    if stop.signal().is_some() {
        return (exit::SETTINGS, String::new());
    }
    if !said.ran {
        return (not_asked(&said.line), String::new());
    }
    if said.ok {
        if on_file(home) != before {
            let line = "the sandbox can push, but the push fault changed meanwhile: it stays";
            return (exit::OK, line.into());
        }
        sandbox::write_push_fault(home, "", 0, "");
        let line = "the sandbox can push: no push fault stands";
        return (exit::OK, line.into());
    }
    let login = tehas_core::settings::bot_login(home).unwrap_or_default();
    sandbox::write_push_fault(home, &said.line, time::now(), &login);
    let line = format!("the sandbox cannot push: {}", said.line);
    (exit::NO, line)
}

/// Remove the container and the tree of a probe that ended, however it did,
/// under the lock its caller holds.
pub fn clean(home: &Path) {
    remove_container(sandbox::PUSH_PROBE);
    let _ = fs::remove_dir_all(Home::new(home).state(State::PushProbe));
}

/// The probe, under the lock its caller holds.
pub fn run(home: &Path, console: &str) -> u8 {
    let stop = match Stop::listen() {
        Ok(s) => s,
        Err(e) => return not_asked(&format!("cannot listen for signals: {e}")),
    };
    // What a killed probe left.
    clean(home);
    let place = Home::new(home).state(State::PushProbe);
    let (rc, line) = ask(home, console, &place, &stop);
    clean(home);
    // After the clean-up: a reader that has gone ends the program here.
    if !line.is_empty() {
        tehas_core::outln!("tehasbot push-probe: {line}");
    }
    match stop.signal() {
        Some(sig) => 128 + sig as u8,
        None => rc,
    }
}
