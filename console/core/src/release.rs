//! Where releases of tehas come from and the key that signs them, built into
//! the program from host/versions.env and host/release/minisign.pub. A host
//! never takes either from what an earlier release left on it: a versions.env
//! or a key file there is written by the release it describes, so trusting it
//! would let one release choose every later one. The instance may name another
//! repository with TEHAS_RELEASE_REPO; the key stays the built-in one.

use crate::version;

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

/// The first tag packed under both names. A tag at or past it gets the new
/// `tehas-factory-<tag>-linux-<arch>.tar.gz` beside the older name; an older
/// tag keeps the older file alone. The rule landed after this tag was cut, so
/// its release was published with the older file alone: see [`FIRST_READ`].
pub const FIRST_NEW: &str = "v2.2.0-alpha.7";

/// The first tag whose published release holds the file under the new name.
pub const FIRST_READ: &str = "v2.2.0-alpha.8";

/// One package of a release: the names that the pack writes, the signature
/// says and a reader asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// The tarball. Its sum is this with `.sha256`, its signature this with
    /// `.minisig`.
    pub file: String,
    /// The one folder that everything in the tarball is under.
    pub top: String,
    /// The trusted comment of its signature, whole.
    pub comment: String,
}

fn named(word: &str, tag: &str, arch: &str) -> Package {
    let top = format!("{word}-{tag}");
    let file = format!("{top}-linux-{arch}.tar.gz");
    let comment = format!("{word} {tag} {file}");
    Package { file, top, comment }
}

/// The package under the older name, which every release through 2.2 has.
pub fn old_package(tag: &str, arch: &str) -> Package {
    named("tehas", tag, arch)
}

/// The package under the new name.
pub fn new_package(tag: &str, arch: &str) -> Package {
    named("tehas-factory", tag, arch)
}

/// Whether a tag is packed under both names.
pub fn packs_both(tag: &str) -> bool {
    version::at_least(tag, FIRST_NEW)
}

/// The package an update reads of a release. The tag alone says which, so a
/// file that is missing is never looked for under the other name.
/// host/release/get goes by a rule of its own: it hands the files to the
/// installer of the tag, and those published in 2.2 know the older name alone.
pub fn package(tag: &str, arch: &str) -> Package {
    if version::at_least(tag, FIRST_READ) {
        new_package(tag, arch)
    } else {
        old_package(tag, arch)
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
    fn tags_compare_as_tags_for_the_first_release_under_the_new_name() {
        assert_eq!(FIRST_NEW, "v2.2.0-alpha.7");
        assert!(packs_both("v2.2.0-alpha.7"));
        // The alpha cut before it stays on the old file alone.
        assert!(!packs_both("v2.2.0-alpha.6"));
        // The number is a number: ten follows nine, and is not sorted before
        // six as text would put it.
        assert!(packs_both("v2.2.0-alpha.9"));
        assert!(packs_both("v2.2.0-alpha.10"));
        assert!(!packs_both("v2.2.0-alpha.5"));
        // alpha, beta, rc, final, in that order, and the parts of the base too.
        assert!(packs_both("v2.2.0"));
        assert!(packs_both("v2.2.0-beta.0"));
        assert!(packs_both("v2.2.0-rc.1"));
        assert!(!packs_both("v2.1.999"));
        assert!(!packs_both("v2.1.999-rc.9"));
        assert!(packs_both("v2.10.0-alpha.0"));
        assert!(packs_both("v10.0.0-alpha.0"));
        assert!(!packs_both("v0.0.1"));
    }

    #[test]
    fn a_tag_whose_release_has_the_new_file_is_read_by_it_and_an_older_one_by_the_old() {
        // v2.2.0-alpha.7 was published with the older file alone.
        for tag in [
            "v0.9.0",
            "v1.4.1",
            "v2.0.1",
            "v2.1.4",
            "v2.1.999",
            "v2.2.0-alpha.1",
            "v2.2.0-alpha.7",
        ] {
            assert_eq!(package(tag, "x86_64"), old_package(tag, "x86_64"), "{tag}");
        }
        for tag in [
            "v2.2.0-alpha.8",
            "v2.2.0-alpha.16",
            "v2.2.0-beta.1",
            "v2.2.0-rc.1",
            "v2.2.0",
            "v2.3.0-alpha.1",
            "v2.10.0",
            "v3.0.0",
        ] {
            assert_eq!(package(tag, "x86_64"), new_package(tag, "x86_64"), "{tag}");
            assert!(packs_both(tag), "{tag}: a reader asks for what is packed");
        }
        assert_eq!(
            package("v2.1.4", "x86_64"),
            Package {
                file: "tehas-v2.1.4-linux-x86_64.tar.gz".into(),
                top: "tehas-v2.1.4".into(),
                comment: "tehas v2.1.4 tehas-v2.1.4-linux-x86_64.tar.gz".into(),
            }
        );
        assert_eq!(
            package("v2.3.0", "x86_64"),
            Package {
                file: "tehas-factory-v2.3.0-linux-x86_64.tar.gz".into(),
                top: "tehas-factory-v2.3.0".into(),
                comment: "tehas-factory v2.3.0 tehas-factory-v2.3.0-linux-x86_64.tar.gz".into(),
            }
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
