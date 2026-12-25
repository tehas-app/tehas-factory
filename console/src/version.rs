//! `tehas version`, or `tehas --version`: the release and the commit this host
//! runs, on one line. The release is read as `tehas api` reads it, so the two
//! agree; before `tehas setup` has run there is none to read, and the
//! installed tree says its own. It loads no settings, so a host that is not set up can say it too.
//!
//! Exit: 0 printed, also when something is not known; 1 neither TEHAS_HOME
//! nor HOME is set; 64 an argument.

use crate::api::{split_version, version_text};
use crate::platform::{checkout_now, commit_of, installed, Checkout};
use std::path::Path;
use tehas_core::exit;

pub fn main(given: &[String]) -> u8 {
    if !given.is_empty() {
        eprintln!("usage: tehas version");
        return exit::USAGE;
    }
    let Some(home) = crate::console::home() else {
        eprintln!("tehas version: neither TEHAS_HOME nor HOME is set");
        return exit::FAILED;
    };
    tehas_core::outln!("{}", line(Path::new(&home)));
    exit::OK
}

/// install.sh writes a commit for a checkout and the bare tag for a release.
fn line(home: &Path) -> String {
    let file = home.join("docs/version.txt");
    // The release's installer leaves its tree at `current`, which names its
    // release and commit itself, and writes no version file. A file that is
    // there and cannot be read is no missing setup.
    let missing = match std::fs::File::open(&file) {
        Ok(_) => None,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some("tehas setup has not run yet"),
        Err(_) => Some("docs/version.txt of this host cannot be read"),
    };
    if let Some(why) = missing {
        if let Some(release) = installed(home).filter(|v| tehas_core::version::is_tag(v)) {
            let commit = commit_of(home, &release).map(|c| short(&c));
            return format!(
                "tehas {release} ({}), {why}",
                commit.as_deref().unwrap_or("commit not known"),
            );
        }
    }
    let (release, commit) = split_version(&version_text(&file));
    let from = match &commit {
        Some(commit) => from_checkout(commit, checkout_now(home)),
        None => String::new(),
    };
    let commit = commit.or_else(|| Some(short(&commit_of(home, release.as_deref()?)?)));
    format!(
        "tehas {} ({}){from}",
        release.as_deref().unwrap_or("release not known"),
        commit.as_deref().unwrap_or("commit not known"),
    )
}

fn from_checkout(installed: &str, now: Option<Checkout>) -> String {
    let Some(now) = now else {
        return ", from a checkout whose state is not known".to_string();
    };
    let at = match now.head.starts_with(installed) {
        true => String::new(),
        false => format!(" now at {}", short(&now.head)),
    };
    let on = now.on.as_deref().unwrap_or("no branch or tag");
    let changes = match now.changed {
        Some(true) => " with changes of its own",
        Some(false) => " with no changes of its own",
        None => ", its own changes not known",
    };
    format!(", from a checkout{at} on {on}{changes}")
}

fn short(commit: &str) -> String {
    commit.chars().take(7).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_git_does_not_say_of_a_checkout_is_not_known() {
        assert_eq!(
            from_checkout("cb6912a", None),
            ", from a checkout whose state is not known"
        );
        let now = Checkout {
            head: "cb6912a0".into(),
            on: None,
            changed: None,
        };
        assert_eq!(
            from_checkout("cb6912a", Some(now)),
            ", from a checkout on no branch or tag, its own changes not known"
        );
    }
}
