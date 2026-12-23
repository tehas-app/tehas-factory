//! The commands of a plugin's fetch as data
//! (docs/specs/2026-11-21-plugins-security.md, "The build"): the fetch of the
//! pinned commit over https only and the reads of a file at the commit.

/// The manifest at the root of a plugin's repository.
pub const MANIFEST: &str = "tehas-plugin.json";
/// The seconds a fetch may take.
pub const FETCH_LIMIT: u32 = 600;

/// The seconds the question for a version's tag may take. All of an update's
/// are asked side by side, so it is the time of them together.
pub const TAG_LIMIT: u32 = 10;

/// What every git command of a plugin's repository is given: https only, no
/// redirect to another address, no hook, no submodule.
pub const GIT_CONFIG: [&str; 5] = [
    "protocol.allow=never",
    "protocol.https.allow=always",
    "http.followRedirects=false",
    "core.hooksPath=/dev/null",
    "fetch.recurseSubmodules=false",
];

/// The ref that keeps a fetched commit.
pub fn keep_ref(commit: &str) -> String {
    format!("refs/tehas/{commit}")
}

/// [`GIT_CONFIG`] as options of git.
fn config() -> impl Iterator<Item = String> {
    let pair = |c: &str| ["-c".to_string(), c.to_string()];
    GIT_CONFIG.into_iter().flat_map(pair)
}

/// git with an end: the arguments of `timeout`, then git's own.
fn timed(limit: u32, args: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out = vec![limit.to_string(), "git".to_string()];
    out.extend(args);
    out
}

/// `git` with the repository and its config, then `args`.
pub fn git(repo: &str, args: &[&str]) -> Vec<String> {
    let mut out = vec!["-C".to_string(), repo.to_string()];
    out.extend(config());
    out.extend(args.iter().map(|a| a.to_string()));
    out
}

/// The fetch of one commit and nothing else, into a ref that keeps it: the
/// arguments of `timeout`.
pub fn fetch(repo: &str, url: &str, commit: &str) -> Vec<String> {
    let refspec = format!("+{commit}:{}", keep_ref(commit));
    let args = [
        "fetch",
        "--quiet",
        "--no-tags",
        "--no-recurse-submodules",
        "--depth=1",
        url,
        &refspec,
    ];
    timed(FETCH_LIMIT, git(repo, &args))
}

/// The question which commit the tag of a version names: the arguments of
/// `timeout`. It stands in no repository.
pub fn tag(url: &str, tag: &str) -> Vec<String> {
    let ask = ["ls-remote", "--quiet", url].map(str::to_string);
    let refs = super::version_pin::refs(tag);
    timed(TAG_LIMIT, config().chain(ask).chain(refs))
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn the_question_for_a_tag_is_over_https_alone_and_has_an_end() {
        assert_eq!(
            tag("https://h.example/x", "v1.2.0").join(" "),
            "10 git -c protocol.allow=never -c protocol.https.allow=always \
             -c http.followRedirects=false -c core.hooksPath=/dev/null \
             -c fetch.recurseSubmodules=false ls-remote --quiet https://h.example/x \
             refs/tags/v1.2.0 refs/tags/v1.2.0^{} HEAD"
        );
    }

    #[test]
    fn the_fetch_takes_one_commit_over_https_with_no_hook_or_submodule() {
        let got = fetch("/h/plugins/floorplan/repo.git", "https://h.example/p", C).join(" ");
        assert_eq!(
            got,
            format!(
                "600 git -C /h/plugins/floorplan/repo.git -c protocol.allow=never -c protocol.https.allow=always -c http.followRedirects=false -c core.hooksPath=/dev/null -c fetch.recurseSubmodules=false fetch --quiet --no-tags --no-recurse-submodules --depth=1 https://h.example/p +{C}:refs/tehas/{C}"
            )
        );
    }
}
