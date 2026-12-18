//! Where releases of tehas come from and the key that signs them, built into
//! the program from host/versions.env and host/release/minisign.pub. A host
//! never takes either from what an earlier release left on it: a versions.env
//! or a key file there is written by the release it describes, so trusting it
//! would let one release choose every later one. The instance may name another
//! repository with TEHAS_RELEASE_REPO; the key stays the built-in one.

const VERSIONS: &str = include_str!("../../../host/versions.env");

/// The minisign public key every release is signed with.
pub const KEY: &str = include_str!("../../../host/release/minisign.pub");

/// owner/name on GitHub, each half of safe characters.
pub fn repo_ok(repo: &str) -> bool {
    crate::settings::rules::is_repo(repo)
}

/// The repository built in: the last TEHAS_RELEASE_REPO line of host/versions.env.
pub fn pinned_repo() -> &'static str {
    VERSIONS
        .lines()
        .filter_map(|l| l.strip_prefix("TEHAS_RELEASE_REPO="))
        .next_back()
        .unwrap_or("")
}

/// The instance's setting when it has one, else the built-in repository.
pub fn repo_of(setting: &str) -> &str {
    if setting.is_empty() {
        pinned_repo()
    } else {
        setting
    }
}

/// The repository's name before 2.0. GitHub redirects it to the new one until
/// the old name is reused, so an instance that still names it is read as it is.
pub const FORMER_REPO: &str = "tehas-app/tehas";

/// What still names the repository an update reads from.
pub enum Holder<'a> {
    /// The instance's TEHAS_RELEASE_REPO.
    Setting,
    /// The remote origin of the platform checkout at this path.
    Origin(&'a str),
}

/// What an update says when it reads from the former name.
pub fn moved(repo: &str, holder: Holder) -> Option<String> {
    moved_on(repo, holder, &crate::plugin::hosts::shipped().listed())
}

/// [`moved`], with the hosts the release's file names as `hosts`: the old
/// name answers through a redirect only where GitHub serves it, so with a
/// second host in the file the notice says no redirect
/// (tehas-app/tehas-factory#5087).
fn moved_on(repo: &str, holder: Holder, hosts: &[&str]) -> Option<String> {
    repo.eq_ignore_ascii_case(FORMER_REPO).then(|| {
        let (named, fix) = match holder {
            Holder::Setting => (
                "TEHAS_RELEASE_REPO".to_string(),
                "remove the line or name the new one",
            ),
            Holder::Origin(checkout) => (
                format!("the remote origin of {checkout}"),
                "set its URL to the new one",
            ),
        };
        let redirect = if hosts.len() == 1 && hosts[0] == "github.com" {
            ", which works only while GitHub redirects it"
        } else {
            ""
        };
        format!(
            "the repository {FORMER_REPO} is now {}; {named} still names the old one{redirect}: {fix}",
            pinned_repo()
        )
    })
}

/// owner/name of a remote on a host the release names, as git writes
/// its URL. The parser of this reading now stands in the hosts file's
/// reader (tehas-app/tehas-factory#5087): what is left here is the
/// release's own word for it, and the release's tests of remote
/// readings keep their run through this wrapper.
pub fn on_github(url: &str) -> Option<String> {
    crate::plugin::hosts::shipped().project_of(url)
}

/// The repository releases are read from on this run: TEHAS_RELEASE_REPO, else
/// the built-in one. None when the setting is not owner/name.
pub fn repo() -> Option<String> {
    let setting = std::env::var("TEHAS_RELEASE_REPO").unwrap_or_default();
    let repo = repo_of(&setting);
    repo_ok(repo).then(|| repo.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_repository_is_owner_and_name() {
        assert!(repo_ok(pinned_repo()), "{}", pinned_repo());
    }

    #[test]
    fn the_built_in_key_is_a_minisign_public_key() {
        let mut lines = KEY.lines();
        assert!(lines
            .next()
            .is_some_and(|l| l.starts_with("untrusted comment: minisign public key")));
        assert!(lines.next().is_some_and(|l| l.starts_with("RW")));
    }

    #[test]
    fn the_instance_setting_wins_and_nothing_else_is_read() {
        assert_eq!(repo_of("someone/fork"), "someone/fork");
        assert_eq!(repo_of(""), pinned_repo());
    }

    #[test]
    fn the_built_in_repository_is_tehas_factory_and_only_the_former_name_is_said_to_have_moved() {
        assert_eq!(pinned_repo(), "tehas-app/tehas-factory");
        assert_eq!(FORMER_REPO, "tehas-app/tehas");
        assert!(repo_ok(FORMER_REPO));
        let said = moved("Tehas-App/tehas", Holder::Setting).unwrap();
        assert_eq!(
            said,
            "the repository tehas-app/tehas is now tehas-app/tehas-factory; TEHAS_RELEASE_REPO still names the old one, which works only while GitHub redirects it: remove the line or name the new one"
        );
        let said = moved("tehas-app/TEHAS", Holder::Origin("/h/tehas/platform")).unwrap();
        assert_eq!(
            said,
            "the repository tehas-app/tehas is now tehas-app/tehas-factory; the remote origin of /h/tehas/platform still names the old one, which works only while GitHub redirects it: set its URL to the new one"
        );
        for other in [
            "tehas-app/tehas-factory",
            "tehas-app/tehas-industry",
            "someone/tehas",
            "",
        ] {
            assert_eq!(moved(other, Holder::Setting), None, "{other}");
            assert_eq!(moved(other, Holder::Origin("/p")), None, "{other}");
        }
    }

    #[test]
    fn a_second_host_in_the_file_keeps_the_redirect_out_of_the_notice() {
        // The shipped file names one host, so the word above keeps the
        // redirect; with a second host the release may answer elsewhere.
        assert_eq!(crate::plugin::hosts::shipped().listed(), ["github.com"]);
        let said = moved_on(
            "tehas-app/tehas",
            Holder::Setting,
            &["github.com", "gitlab.com"],
        )
        .unwrap();
        assert!(
            !said.contains("GitHub"),
            "the notice must not speak of a redirect by GitHub: {said}"
        );
        assert_eq!(
            said,
            "the repository tehas-app/tehas is now tehas-app/tehas-factory; TEHAS_RELEASE_REPO still names the old one: remove the line or name the new one"
        );
    }

    #[test]
    fn a_remote_on_github_is_read_as_owner_and_name() {
        for (url, repo) in [
            ("https://github.com/o/n.git", "o/n"),
            ("https://github.com/o/n", "o/n"),
            ("https://github.com/o/n/", "o/n"),
            ("https://x-access-token:t@GitHub.com/o/n.git", "o/n"),
            ("http://github.com/o/n.git", "o/n"),
            ("git@github.com:o/n.git", "o/n"),
            ("git@github.com:/o/n.git", "o/n"),
            ("github.com:o/n", "o/n"),
            ("ssh://git@github.com/o/n.git", "o/n"),
            ("ssh://git@github.com:22/o/n", "o/n"),
            ("git://github.com/o/n.git\n", "o/n"),
        ] {
            assert_eq!(on_github(url).as_deref(), Some(repo), "{url}");
        }
        for url in [
            "",
            "/srv/git/o/n.git",
            "../origin",
            "file:///srv/o/n.git",
            "https://gitlab.com/o/n.git",
            "https://github.com.evil/o/n.git",
            "git@example.org:o/n.git",
            "https://github.com/o/n/x",
            "https://github.com/o",
        ] {
            assert_eq!(on_github(url), None, "{url}");
        }
    }

    #[test]
    fn a_repository_is_owner_and_name() {
        for good in ["a/b", "tehas-app/tehas-factory", "A_1/b.c-d"] {
            assert!(repo_ok(good), "{good}");
        }
        for bad in ["", "a", "a/", "/b", "a/b/c", "a b/c", "a/b;c"] {
            assert!(!repo_ok(bad), "{bad}");
        }
    }
}
