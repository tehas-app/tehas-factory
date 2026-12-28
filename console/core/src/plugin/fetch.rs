//! The commands of a plugin's fetch as data
//! (docs/specs/2026-11-21-plugins-security.md, "The build"): the fetch of the
//! pinned commit over https only and the reads of a file at the commit.

/// The manifest at the root of a plugin's repository.
pub const MANIFEST: &str = "tehas-plugin.json";
/// The seconds a fetch may take.
pub const FETCH_LIMIT: u32 = 600;

/// The seconds the question for a version's tag may take. All of an update's
/// are asked side by side, so it is the time of them together. An account for
/// a question is made before it, in a time of its own.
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

const PROGRAM: &str = "git";

/// git with an end: the arguments of `timeout`, then git's own.
fn timed(limit: u32, args: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out = vec![limit.to_string(), PROGRAM.to_string()];
    out.extend(args);
    out
}

/// The address space of a git that reads a pack a stranger made. The largest
/// pack the limits of `tehas plugin take` allow needs about half of it.
pub const TAKE_MEMORY: u64 = 512 << 20;

/// Holds all that the largest pack of a take unpacks to: a smaller one makes
/// git work out a chain of deltas again for each object it drops. The
/// operator's reads of a store have it too, or what take reads in seconds
/// takes them minutes.
pub const CACHE: [&str; 2] = ["-c", "core.deltaBaseCacheLimit=256m"];

/// git on a repository with an end and a memory limit, its words the same on
/// every host: the arguments of `timeout`.
pub fn bounded(limit: u64, repo: &str, args: &[&str]) -> Vec<String> {
    let mut out = vec![limit.to_string()];
    out.extend(["env", "LC_ALL=C", "prlimit", "--core=0"].map(str::to_string));
    out.push(format!("--as={TAKE_MEMORY}"));
    out.push(PROGRAM.to_string());
    // Files are streamed, not held.
    let streamed = ["-c", "core.bigFileThreshold=1m"];
    out.extend(git(repo, &[&streamed[..], &CACHE, args].concat()));
    out
}

/// `git` with the repository and its config, then `args`. The repository is
/// named, not looked for: with `-C`, git goes on upward from a damaged one
/// and works in a person's repository that holds the home.
pub fn git(repo: &str, args: &[&str]) -> Vec<String> {
    let mut out = vec![format!("--git-dir={repo}")];
    out.extend(config());
    out.extend(args.iter().map(|a| a.to_string()));
    out
}

/// The fetch of one commit and nothing else in `limit` seconds, into a ref
/// that keeps it: the arguments of `timeout`.
pub fn fetch(repo: &str, url: &str, commit: &str, limit: u32) -> Vec<String> {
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
    timed(limit, git(repo, &args))
}

/// The clean-up of a repository in `limit` seconds: the arguments of
/// `timeout`, which ends git and what git started by one signal, so that git
/// takes its unfinished files away itself.
pub fn gc(repo: &str, limit: u32) -> Vec<String> {
    let args = [&CACHE[..], &["gc", "--prune=now", "--quiet"]].concat();
    timed(limit, git(repo, &args))
}

/// The question which commit the tag of a version names: the arguments of
/// `timeout`. It stands in no repository.
pub fn tag(url: &str, tag: &str) -> Vec<String> {
    let ask = ["ls-remote", "--quiet", url].map(str::to_string);
    let refs = super::version_pin::refs(tag);
    timed(TAG_LIMIT, config().chain(ask).chain(refs))
}

/// The question which releases a repository has: every tag of it.
pub fn tags(url: &str) -> Vec<String> {
    let ask = ["ls-remote", "--quiet", "--tags", url].map(str::to_string);
    timed(TAG_LIMIT, config().chain(ask))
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
        let repo = "/h/plugins/floorplan/repo.git";
        let got = fetch(repo, "https://h.example/p", C, FETCH_LIMIT).join(" ");
        assert_eq!(
            got,
            format!(
                "600 git --git-dir=/h/plugins/floorplan/repo.git -c protocol.allow=never -c protocol.https.allow=always -c http.followRedirects=false -c core.hooksPath=/dev/null -c fetch.recurseSubmodules=false fetch --quiet --no-tags --no-recurse-submodules --depth=1 https://h.example/p +{C}:refs/tehas/{C}"
            )
        );
    }
}
