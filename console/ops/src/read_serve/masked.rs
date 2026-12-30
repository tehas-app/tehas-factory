//! What the read server's mask was made from. It is made once, as the server
//! starts, so a secret or a name that is added later is shown until the next
//! start. The start writes down the time of the last change of each file, and the
//! health run compares.
//!
//! The time is that of the file's place in its folder too (`ctime`): a file that
//! was written long ago and is moved to its place now has changed now. It is
//! compared for being the same and not for being later, as a clock can be set back.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use tehas_core::file::{write_atomic, Temp};
use tehas_core::home::{Home, State};
use tehas_core::mask;

const AGAIN: &str = "restart the unit tehas-read.service";

/// Each file that is there, with its last change.
pub type Changes = BTreeMap<PathBuf, String>;

fn changes(files: &[PathBuf]) -> Changes {
    let change = |file: &PathBuf| match fs::metadata(file) {
        Ok(is) => Some(format!("{}.{:09}", is.ctime(), is.ctime_nsec())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => Some(e.kind().to_string()),
    };
    let of = |file: &PathBuf| Some((file.clone(), change(file)?));
    files.iter().filter_map(of).collect()
}

/// Taken before the mask is made: a file that changes in between is then said to
/// have changed, and not passed over. What the unit's shell loaded into the
/// environment was read a moment before, and a change in that moment is not seen.
pub(super) fn now(account: &Path, instance: &Path) -> Changes {
    changes(&mask::sources(account, instance))
}

/// Written when no server before this one is left, for it is this one's.
pub(super) fn note(home: &Home, settings: &Changes) -> io::Result<()> {
    let text = serde_json::to_vec(settings)?;
    let path = home.state(State::ReadMasked);
    path.parent().map_or(Ok(()), fs::create_dir_all)?;
    write_atomic(&path, &text, 0o600, &Temp::Pid)
}

/// What the health file says of the mask of the server that runs. None when it hides
/// all that the files have now, and when none runs. A file that is gone has nothing
/// left to hide.
///
/// The health file is served to anyone. So no file is named, for its path has the
/// name of the account, and nothing is said of what a log may show.
pub(crate) fn health(home: &Home, account: &Path, instance: &Path) -> Option<String> {
    if !super::may_listen(home.root()) {
        return None;
    }
    let text = fs::read(home.state(State::ReadMasked)).ok();
    let then: Option<Changes> = text.and_then(|text| serde_json::from_slice(&text).ok());
    let Some(then) = then else {
        return Some(format!(
            "it is not known with which settings the read server started: {AGAIN}"
        ));
    };
    let has_changed = now(account, instance)
        .iter()
        .any(|(file, change)| then.get(file) != Some(change));
    has_changed.then(|| {
        format!("the read server runs with older settings than this host has now: {AGAIN}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use tehas_core::home::Socket;
    use tehas_core::read_front::SOCKET;
    use tehas_core::testdir::TestDir;

    /// The harm: a key that is added today stands in the logs that readers get, and
    /// nothing tells the operator to start the server again.
    #[test]
    fn a_source_that_changed_after_the_start_is_told_until_the_next_start() {
        let dir = TestDir::short();
        let home = Home::new(dir.path());
        let (account, instance) = (dir.path().join("a"), dir.path().join("i"));
        let env = account.join(".config/tehas/env");
        let models = account.join(".pi/agent/models.json");
        let own = instance.join("instance.env");
        for file in [&env, &models, &own] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
        }
        fs::write(&env, "A=1\n").unwrap();
        fs::write(&own, "B=1\n").unwrap();
        let why = || health(&home, &account, &instance);
        assert_eq!(why(), None, "no server runs");
        let folder = home.socket_dir(Socket::ReadFront);
        fs::create_dir_all(&folder).unwrap();
        let _listener = UnixListener::bind(folder.join(SOCKET)).unwrap();
        assert!(why()
            .unwrap()
            .starts_with("it is not known with which settings"));
        let start = || note(&home, &now(&account, &instance)).unwrap();
        start();
        assert_eq!(why(), None);
        // A file moved to its place keeps the time at which it was written.
        let old = dir.path().join("old");
        fs::write(&old, "{}").unwrap();
        let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1);
        let file = fs::File::options().write(true).open(&old).unwrap();
        file.set_modified(long_ago).unwrap();
        fs::rename(&old, &models).unwrap();
        // Anyone can read it, so no path stands in it.
        let changed =
            "the read server runs with older settings than this host has now: restart the unit tehas-read.service";
        assert!(!changed.contains('/'));
        assert_eq!(why().unwrap(), changed);
        start();
        assert_eq!(why(), None);
        fs::write(&own, "B=2\n").unwrap();
        assert_eq!(why().unwrap(), changed);
        start();
        assert_eq!(why(), None);
        // New words with the date of the old ones, as a copy that keeps dates.
        let dated = fs::metadata(&env).unwrap().modified().unwrap();
        fs::write(&env, "A=2\n").unwrap();
        let file = fs::File::options().write(true).open(&env).unwrap();
        file.set_modified(dated).unwrap();
        assert_eq!(why().unwrap(), changed);
        start();
        fs::remove_file(&own).unwrap();
        // One that holds no word of the mask.
        fs::write(account.join(".config/tehas/instance-dir"), "/i").unwrap();
        assert_eq!(why(), None);
        // A file that cannot be looked at is not one that is gone.
        let folder = models.parent().unwrap();
        fs::remove_dir_all(folder).unwrap();
        assert_eq!(why(), None);
        fs::write(folder, "").unwrap();
        assert_eq!(why().unwrap(), changed);
    }
}
