//! What the commands that ask GitHub share: the instance's repository, the gh a
//! run calls, and the bound of one call.
//!
//! The repository is `TEHAS_REPO`, `owner/name`, as `lib/config.sh` exports it.
//! With `TEHAS_HOME` set the program is the instance's `$TEHAS_HOME/shim/gh`
//! and nothing else, so a write is the shim's write, with the bot's token and
//! the line in `state/adapter-writes.log`: a home whose shim cannot be run is a
//! stop that names the shim, never the unlogged gh of `PATH` (#3694). With no
//! home set it is gh found on `PATH`, where `host/env.sh` puts that shim first
//! anyway.

use std::env;
use std::path::Path;
use std::time::Duration;

/// The longest repository path part accepted. Its own bound and not
/// `lib/config.sh`'s rule: that checks the characters of `owner/name` and bounds
/// no length, and the label ceiling of the adapter is no rule about a
/// repository. A longer setting is a setting that cannot name one.
const REPO_PART_MAX: usize = 100;

/// The bound of one call of gh: the thirty seconds the dispatcher's reads give
/// it, so the two readers of one issue wait the same time for an answer. The
/// same number is in `console/dispatch/src/read/run.rs`; both are 30 and
/// neither reads the other's.
pub const CALL_BOUND: Duration = Duration::from_secs(30);

/// Whether a repository is `owner/name`: the shape `lib/config.sh` checks the
/// setting for, under a ceiling of its own for a part. A setting that is
/// no repository is no repository to ask, which is the 78 of a run that cannot
/// reach GitHub and never a request aimed at something else.
pub fn repo_shaped(repo: &str) -> bool {
    tehas_core::settings::rules::is_repo(repo) && repo.split('/').all(|p| p.len() <= REPO_PART_MAX)
}

/// `TEHAS_REPO`, trimmed: the repository of the instance, or None when the name
/// is unset, empty, or nothing but space. Nothing here asks GitHub, runs a
/// program or writes a file.
pub fn repo() -> Option<String> {
    match env::var("TEHAS_REPO") {
        Ok(v) => {
            let v = v.trim();
            (!v.is_empty()).then(|| v.to_string())
        }
        Err(_) => None,
    }
}

pub use tehas_core::file::runnable;

/// Where `program` may be run, as `command -v` answers: the first directory of
/// `path` that holds it, or None.
fn which(program: &str, path: &str) -> Option<String> {
    path.split(':').find_map(|dir| {
        let p = Path::new(dir).join(program);
        runnable(&p).then(|| p.display().to_string())
    })
}

/// `TEHAS_HOME` is set, but the instance's shim of the asked program cannot
/// be run: it is no file, or a file no one may run. A run asks GitHub only
/// through the shim, so this stops the run naming the path; it is never the
/// gh of `PATH`, which would reach GitHub past the bot's token and the write
/// log the poll's cost record reads, unmeasured and exit 0 (#3694, hard rule
/// 2).
#[derive(Debug, PartialEq, Eq)]
pub struct MissingShim(String);

impl MissingShim {
    /// The path of the shim that cannot be run.
    pub fn shim(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for MissingShim {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} cannot be run: with TEHAS_HOME set a run asks GitHub only through the instance's shim",
            self.0
        )
    }
}

/// The program of a run. With `home` set it is the instance's shim of
/// `program` and nothing else: a home whose shim cannot be run is
/// [MissingShim], not the `program` of `PATH`. With no home set it is
/// `program` of `PATH`. The caller names the program: the host's word for it
/// belongs to the GitHub adapter. The shim is named rather than inherited
/// from an ambient `PATH`, because it is the program that takes the bot's
/// token and keeps the write log the poll's cost record reads (#649).
pub fn gh_program(
    home: Option<&str>,
    path: &str,
    program: &str,
) -> Result<Option<String>, MissingShim> {
    // The word is a name, not a path: Path::join drops the shim's directory
    // for a program holding a path separator, which would run past the shim.
    debug_assert!(
        !program.is_empty() && !program.contains('/'),
        "the program of a run is a word, not a path: {program}"
    );
    if let Some(home) = home.filter(|h| !h.is_empty()) {
        let shim = Path::new(home).join("shim").join(program);
        if !runnable(&shim) {
            return Err(MissingShim(shim.display().to_string()));
        }
        return Ok(Some(shim.display().to_string()));
    }
    Ok(which(program, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_program_must_be_a_file_of_path_that_may_be_run() {
        // The name a host runs is its instance's shim or the plain program of
        // PATH: a directory that holds no prog, a name that is a directory, and
        // a file no one may run are all "no prog". The case names its program
        // itself: the word is the caller's, and this checks that the locator
        // honours it.
        let word = "prog";
        let dir = scratch("path");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let gh = bin.join(word);
        let empty = dir.join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        // PATH is a list of directories, so the case builds one that holds the
        // program and one that holds nothing, and asks them in both orders.
        let both = |first: &str, second: &str| {
            format!(
                "{}:{}",
                dir.join(first).display(),
                dir.join(second).display()
            )
        };
        let here = gh.display().to_string();
        // No prog of this case is run: it asks only what the mode makes of it.
        tehas_core::testing::write_exe(&gh, "#!/bin/sh\nexit 0\n").unwrap();
        assert_eq!(
            which(word, &both("bin", "empty")).as_deref(),
            Some(here.as_str())
        );
        assert_eq!(
            which(word, &both("empty", "bin")).as_deref(),
            Some(here.as_str()),
            "a prog of a later directory"
        );
        std::fs::remove_file(&gh).unwrap();
        std::fs::create_dir_all(&gh).unwrap();
        assert_eq!(
            which(word, &both("bin", "empty")),
            None,
            "a directory is no prog"
        );
        std::fs::remove_dir_all(&gh).unwrap();
        std::fs::write(&gh, "not a program\n").unwrap();
        assert_eq!(
            which(word, &both("bin", "empty")),
            None,
            "a file no one may run is no prog"
        );
        std::fs::set_permissions(&gh, PermissionsExt::from_mode(0o700)).unwrap();
        assert!(
            which(word, &both("bin", "empty")).is_some(),
            "a prog of its owner alone is prog"
        );
        assert_eq!(which(word, ""), None, "an empty PATH holds no prog");
        assert_eq!(
            which(word, &dir.join("nowhere").display().to_string()),
            None
        );
    }

    #[test]
    fn the_instance_shim_is_the_program_when_it_is_installed() {
        // The shim of the instance takes the bot's token and keeps the write log
        // the poll's cost record reads, so a run that reached gh by name alone
        // would write unmeasured and exit 0. With a home set the shim is the
        // only program, and with no home set the prog of PATH answers.
        let word = "prog";
        let dir = scratch("shim");
        let shim = dir.join("shim");
        std::fs::create_dir_all(&shim).unwrap();
        let gh = shim.join(word);
        // No prog of this case is run: it asks only what the mode makes of it.
        tehas_core::testing::write_exe(&gh, "#!/bin/sh\nexit 0\n").unwrap();
        let home = dir.display().to_string();
        let named = gh.display().to_string();
        // A stripped PATH: only the shim can be the program.
        assert_eq!(gh_program(Some(&home), "", word), Ok(Some(named.clone())));
        // A PATH that holds its own prog changes nothing: the shim still wins.
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        tehas_core::testing::write_exe(bin.join(word), "#!/bin/sh\nexit 0\n").unwrap();
        let path = bin.display().to_string();
        assert_eq!(gh_program(Some(&home), &path, word), Ok(Some(named)));
    }

    #[test]
    fn a_home_whose_shim_cannot_be_run_stops_naming_the_shim() {
        // The bug this case pins: with TEHAS_HOME set and the instance's shim
        // unrunnable, the run took the gh of PATH and reached GitHub past the
        // bot's token and the write log, unmeasured and exit 0. It is now a
        // stop that names the shim, and no working gh of PATH is consulted
        // (#3694, hard rule 2).
        let word = "prog";
        let dir = scratch("stop");
        let home_dir = dir.join("home");
        std::fs::create_dir_all(home_dir.join("shim")).unwrap();
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        tehas_core::testing::write_exe(bin.join(word), "#!/bin/sh\nexit 0\n").unwrap();
        let home = home_dir.display().to_string();
        let path = bin.display().to_string();
        let named = home_dir.join("shim").join(word).display().to_string();
        let file = home_dir.join("shim").join(word);
        // The shim is no file at all.
        assert_eq!(
            gh_program(Some(&home), &path, word),
            Err(MissingShim(named.clone())),
            "no shim file"
        );
        // The shim is there but no one may run it.
        std::fs::write(&file, "#!/bin/sh\nexit 0\n").unwrap();
        assert_eq!(
            gh_program(Some(&home), &path, word),
            Err(MissingShim(named.clone())),
            "a shim no one may run"
        );
        // The shim is a directory.
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir_all(&file).unwrap();
        assert_eq!(
            gh_program(Some(&home), &path, word),
            Err(MissingShim(named.clone())),
            "a directory is no shim"
        );
        // The word of the stop names the shim it refused to fall back from.
        let why = gh_program(Some(&home), &path, word)
            .unwrap_err()
            .to_string();
        assert!(why.contains(&named), "the stop names the shim: {why}");
    }

    #[test]
    fn with_no_home_set_the_gh_of_path_still_answers() {
        // The stop does not touch this path: with no home, or with
        // TEHAS_HOME set empty, the search is the gh of PATH, as before.
        let word = "prog";
        let dir = scratch("nohome");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        tehas_core::testing::write_exe(bin.join(word), "#!/bin/sh\nexit 0\n").unwrap();
        let here = bin.join(word).display().to_string();
        let path = bin.display().to_string();
        assert_eq!(
            gh_program(None, &path, word),
            Ok(Some(here.clone())),
            "no home: PATH decides"
        );
        assert_eq!(
            gh_program(Some(""), &path, word),
            Ok(Some(here)),
            "an empty home is no home"
        );
        assert_eq!(
            gh_program(None, "", word),
            Ok(None),
            "an empty PATH holds no gh"
        );
    }

    #[test]
    fn a_repository_is_owner_and_name_under_the_ceiling() {
        let wide = format!("acme/{}", "w".repeat(REPO_PART_MAX));
        let wider = format!("acme/{}", "w".repeat(REPO_PART_MAX + 1));
        for (given, ok) in [
            ("acme/widget", true),
            ("acme-widget/example.product", true),
            ("acme/widget/extra", false),
            ("acme/", false),
            ("/widget", false),
            ("widget", false),
            ("acme/wid get", false),
            ("acme/..%2fetc", false),
            ("", false),
            (wide.as_str(), true),
            (wider.as_str(), false),
        ] {
            assert_eq!(repo_shaped(given), ok, "{given:?}");
        }
    }

    fn scratch(name: &str) -> tehas_core::testdir::TestDir {
        tehas_core::testdir::TestDir::new(&format!("forge-{name}"))
    }
}
