//! What the commands that ask the forge share: the instance's repository, and
//! the bound of one call of gh.
//!
//! The repository is `TEHAS_REPO`, `owner/name`, as `lib/config.sh` exports it.

use std::env;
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
