//! The commands of a plugin's fetch as data
//! (docs/specs/2026-11-21-plugins-security.md, "The build"): the fetch of the
//! pinned commit over https only and the reads of a file at the commit.

/// The manifest at the root of a plugin's repository.
pub const MANIFEST: &str = "tehas-plugin.json";
/// The seconds a fetch may take.
pub const FETCH_LIMIT: u32 = 600;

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

/// `git` with the repository and its config, then `args`.
pub fn git(repo: &str, args: &[&str]) -> Vec<String> {
    let mut out = vec!["-C".to_string(), repo.to_string()];
    for c in GIT_CONFIG {
        out.push("-c".to_string());
        out.push(c.to_string());
    }
    out.extend(args.iter().map(|a| a.to_string()));
    out
}

/// The fetch of one commit and nothing else, into a ref that keeps it: the
/// arguments of `timeout`.
pub fn fetch(repo: &str, url: &str, commit: &str) -> Vec<String> {
    let refspec = format!("+{commit}:{}", keep_ref(commit));
    let mut out = vec![FETCH_LIMIT.to_string(), "git".to_string()];
    out.extend(git(
        repo,
        &[
            "fetch",
            "--quiet",
            "--no-tags",
            "--no-recurse-submodules",
            "--depth=1",
            url,
            &refspec,
        ],
    ));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = "0123456789abcdef0123456789abcdef01234567";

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
