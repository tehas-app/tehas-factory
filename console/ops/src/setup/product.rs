//! The product checkout setup finds: fetched and fast-forwarded to origin, or
//! left as it is with the reason named. A checkout `tehas state unpack` brought
//! from another host is as old as that host left it, and the gates would run
//! on that. Nothing here stops the run: setup's status is what it was.

use super::{status_of, tool, Vars};
use std::process::{Command, Stdio};
use tehas_core::git_call::{self, At};

fn git(vars: &Vars, work: &str) -> Command {
    let mut cmd = git_call::by(|git| tool(vars, git), At::Checkout(work.as_ref()));
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    cmd
}

/// What git said on standard output when it succeeded, or nothing.
fn asked(vars: &Vars, work: &str, words: &[&str]) -> String {
    match git(vars, work)
        .args(words)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        Ok(done) if done.status.success() => String::from_utf8_lossy(&done.stdout)
            .trim_end_matches('\n')
            .to_string(),
        _ => String::new(),
    }
}

fn quiet(cmd: &mut Command) -> u8 {
    status_of(
        cmd.stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status(),
    )
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(12)]
}

fn left(work: &str, why: &str) -> String {
    format!(
        "no fast-forward of the product checkout {work} ({why}); the checkout was left as it is"
    )
}

/// The line to tell. Fast-forward only, on the branch the checkout is on: local
/// work, a rewritten origin or a fetch that cannot run is for a person.
pub(super) fn fast_forward(vars: &Vars, work: &str) -> String {
    // Not a checkout of its own: git would find the one of a directory above.
    if asked(vars, work, &["rev-parse", "--git-dir"]) != ".git" {
        return left(work, "git cannot read it as a checkout");
    }
    let branch = asked(vars, work, &["symbolic-ref", "--quiet", "--short", "HEAD"]);
    if branch.is_empty() {
        return left(work, "it is not on a branch");
    }
    // Full ids: an abbreviation taken either side of the fetch can differ.
    let head = asked(vars, work, &["rev-parse", "--quiet", "--verify", "HEAD"]);
    if head.is_empty() {
        return left(work, &format!("branch {branch} has no commit yet"));
    }
    if !asked(vars, work, &["status", "--porcelain"]).is_empty() {
        return left(work, "it has local changes");
    }
    // The fetch is a git call that needs the credential: it goes through
    // the one host function, which asks the token road first and names
    // the factory's helper and the vouched directory in the call itself.
    let rc = match super::the_factory_git(vars, super::FactoryGit::Fetch { work }) {
        Ok(ran) => ran.rc(),
        Err(why) => return left(work, &why),
    };
    match rc {
        0 => {}
        124 => {
            return left(
                work,
                &format!(
                    "the fetch from origin gave no answer in {}s",
                    super::FETCH_LIMIT
                ),
            )
        }
        rc => return left(work, &format!("could not fetch from origin, git exit {rc}")),
    }
    let remote_ref = format!("refs/remotes/origin/{branch}");
    let remote = asked(
        vars,
        work,
        &["rev-parse", "--quiet", "--verify", &remote_ref],
    );
    if remote.is_empty() {
        return left(work, &format!("origin has no branch {branch}"));
    }
    if head == remote {
        return format!(
            "the product checkout {work} is up to date at {}",
            short(&head)
        );
    }
    let ancestor =
        quiet(git(vars, work).args(["merge-base", "--is-ancestor", "HEAD", &remote_ref]));
    if ancestor != 0 {
        return left(
            work,
            &format!(
                "it cannot fast-forward to origin/{branch} at {}: it has commits of its own, or origin/{branch} was rewritten",
                short(&remote)
            ),
        );
    }
    if quiet(git(vars, work).args(["merge", "--quiet", "--ff-only", &remote_ref])) != 0 {
        return left(work, "the fast-forward failed");
    }
    format!(
        "fast-forwarded the product checkout {work} {} -> {}",
        short(&head),
        short(&remote)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::{Path, PathBuf};

    const GH: &str = "https://github.com/acme/widget.git";
    const GUARD: &str =
        "the origin of the checkout is /no/such/origin, not https://github.com/acme/widget";

    /// The real git of the test host, kept out of the GIT_ stem so the
    /// neutral call carries it.
    fn real_git() -> String {
        std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|dir| dir.join(tehas_core::testing::GIT_BIN))
            .find(|p| p.is_file())
            .and_then(|p| p.to_str().map(str::to_string))
            .expect("the test runs where a real git does")
    }

    /// The settings of the run: the road reads its home and App's name
    /// here. The road's git is a thin stub: the fetch answers with
    /// nothing (the laws move the remote's head by hand, as a fetched
    /// head would stand), and every other call rides the real git, so
    /// the guard of the origin reads the real config of the checkout,
    /// rewritten or not (tehas-app/tehas-factory#5560).
    fn vars_at(home: &Path) -> Vars {
        let bin = home.join("bin");
        fs::create_dir_all(&bin).unwrap();
        tehas_core::testing::write_exe(
            bin.join(tehas_core::testing::GIT_BIN),
            "#!/bin/sh\ncase \" $* \" in\n  *\" fetch \"*) exit 0;;\nesac\nexec \"$REAL_GIT\" \"$@\"\n",
        )
        .unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let mut vars = Vars::new([(b"PATH".to_vec(), path.into_bytes())]);
        vars.set("TEHAS_HOME", home.to_str().unwrap());
        vars.set("TEHAS_REPO", "acme/widget");
        vars.set("TEHAS_ADAPTER_APP_ID", "77");
        vars.set("REAL_GIT", real_git());
        // git takes its mail address from here and never asks the machine
        // for the host's name.
        vars.set("EMAIL", tehas_core::testing::EMAIL);
        vars
    }

    /// The App's folder as the token command keeps it, the command of the
    /// home answering from what stands there, and the helper the road
    /// asks for.
    fn plant_read(home: &Path) {
        let dir = tehas_core::home::Home::new(home.to_path_buf())
            .token_dir(tehas_core::home::TokenDir::App);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("user"), "x-access-token\n").unwrap();
        fs::write(dir.join("token"), "ghs_planted\n").unwrap();
        fs::write(
            dir.join("token.expires"),
            format!("{}\n", tehas_core::time::now() + 3600),
        )
        .unwrap();
        fs::create_dir_all(home.join("bin")).unwrap();
        tehas_core::testing::write_exe(
            home.join("bin/tehasbot"),
            format!(
                "#!/bin/sh\nd={}\nif [ \"$(cat \"$d/token.expires\")\" -le \"$(date +%s)\" ]; then echo 'the kept token has reached its time' >&2; exit 1; fi\ncat \"$d/token\"\n",
                dir.display()
            ),
        )
        .unwrap();
        let helper = home.join("sandbox/tehas-git-credential");
        fs::create_dir_all(helper.parent().unwrap()).unwrap();
        tehas_core::testing::write_exe(helper, "#!/bin/sh\necho helper\n").unwrap();
    }

    fn run(dir: &Path, words: &[&str]) {
        let done = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(words)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(done.status.success(), "{words:?}");
    }

    fn head(v: &Vars, work: &Path) -> String {
        asked(v, work.to_str().unwrap(), &["rev-parse", "HEAD"])
    }

    /// A clone at `<home>/repos/widget` of a bare origin one ahead, and
    /// the tree that pushes to it. The checkout keeps the honest github
    /// address of its origin: the fetch is answered by the stub of
    /// [`vars_at`], and the remote's head is moved here by hand, as the
    /// fetched head would stand after a real fetch of the pushed two.
    fn behind(home: &Path) -> (PathBuf, PathBuf) {
        let src = home.join("src");
        let origin = home.join("origin/acme/widget.git");
        let work = home.join("repos/widget");
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(home.join("repos")).unwrap();
        run(&src, &["init", "-q", "--initial-branch=main"]);
        fs::write(src.join("a"), "a\n").unwrap();
        run(&src, &["add", "-A"]);
        run(&src, &["commit", "-qm", "one"]);
        let o = origin.to_str().unwrap();
        run(home, &["clone", "-q", "--bare", src.to_str().unwrap(), o]);
        run(home, &["clone", "-q", o, work.to_str().unwrap()]);
        run(&work, &["remote", "set-url", "origin", GH]);
        fs::write(src.join("a"), "b\n").unwrap();
        run(&src, &["commit", "-qam", "two"]);
        run(&src, &["push", "-q", o, "main"]);
        // The objects a real fetch would have brought, asked of the
        // bare path by hand, and then the remote's head as the fetch
        // would leave it standing.
        run(&work, &["fetch", "-q", o, "main"]);
        let two = out(&src, &["rev-parse", "HEAD"]);
        run(&work, &["update-ref", "refs/remotes/origin/main", &two]);
        (work, src)
    }

    /// What a real git said on standard output, failing the law if it
    /// said nothing.
    fn out(dir: &Path, words: &[&str]) -> String {
        let done = Command::new(tehas_core::testing::GIT_BIN)
            .arg("-C")
            .arg(dir)
            .args(words)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        assert!(done.status.success(), "{words:?}");
        String::from_utf8_lossy(&done.stdout).trim().to_string()
    }

    fn scratch(name: &str) -> tehas_core::testdir::TestDir {
        tehas_core::testdir::TestDir::new(&format!("setup-product-{name}"))
    }

    #[test]
    fn a_checkout_behind_origin_moves_to_its_head_and_a_second_run_changes_nothing() {
        let d = scratch("behind");
        let (work, src) = behind(d.path());
        plant_read(d.path());
        let v = vars_at(d.path());
        let w = work.to_str().unwrap();
        let (from, to) = (head(&v, &work), head(&v, &src));
        assert_ne!(from, to);
        assert_eq!(
            fast_forward(&v, w),
            format!(
                "fast-forwarded the product checkout {w} {} -> {}",
                &from[..12],
                &to[..12]
            )
        );
        assert_eq!(head(&v, &work), to);
        let count = asked(&v, w, &["rev-list", "--count", "--all"]);
        assert_eq!(
            fast_forward(&v, w),
            format!("the product checkout {w} is up to date at {}", &to[..12])
        );
        assert_eq!(head(&v, &work), to);
        assert_eq!(asked(&v, w, &["rev-list", "--count", "--all"]), count);
    }

    #[test]
    fn a_checkout_with_commits_of_its_own_is_left_and_named() {
        let d = scratch("own");
        let (work, _) = behind(d.path());
        plant_read(d.path());
        let v = vars_at(d.path());
        run(&work, &["commit", "-q", "--allow-empty", "-m", "local"]);
        let before = head(&v, &work);
        let w = work.to_str().unwrap();
        let said = fast_forward(&v, w);
        assert!(
            said.starts_with(&format!("no fast-forward of the product checkout {w} (it cannot fast-forward to origin/main at ")),
            "{said}"
        );
        assert!(said.ends_with("; the checkout was left as it is"), "{said}");
        assert_eq!(head(&v, &work), before);
    }

    #[test]
    fn local_changes_a_detached_head_and_a_fetch_that_fails_are_left() {
        let d = scratch("left");
        let (work, _) = behind(d.path());
        plant_read(d.path());
        let v = vars_at(d.path());
        let w = work.to_str().unwrap();
        let before = head(&v, &work);
        fs::write(work.join("a"), "edited\n").unwrap();
        assert_eq!(fast_forward(&v, w), left(w, "it has local changes"));
        run(&work, &["checkout", "-q", "--", "a"]);
        run(&work, &["checkout", "-q", "--detach"]);
        assert_eq!(fast_forward(&v, w), left(w, "it is not on a branch"));
        run(&work, &["checkout", "-q", "main"]);
        run(&work, &["remote", "set-url", "origin", "/no/such/origin"]);
        let said = fast_forward(&v, w);
        assert!(
            said.contains(GUARD),
            "the refusal names both addresses: {said}"
        );
        run(&work, &["remote", "set-url", "origin", GH]);
        // A rewrite of the origin is seen by the guard, not only by the
        // transport that rides it: the read of the origin is the very
        // address the fetch would take (tehas-app/tehas-factory#5560).
        run(&work, &["config", "url./no/such/origin.insteadOf", GH]);
        let said = fast_forward(&v, w);
        assert!(said.contains(GUARD), "the guard sees the rewrite: {said}");
        assert_eq!(head(&v, &work), before);
        let none = d.join("none");
        fs::create_dir_all(none.join(".git")).unwrap();
        let n = none.to_str().unwrap();
        assert_eq!(
            fast_forward(&v, n),
            left(n, "git cannot read it as a checkout")
        );
    }

    #[test]
    fn no_program_of_the_checkout_is_run() {
        let d = scratch("monitor");
        let (work, _) = behind(d.path());
        plant_read(d.path());
        let v = vars_at(d.path());
        // The stub answers the fetch, so its words are looked at.
        let words = d.path().join("fetch-words");
        let stub = d.path().join("bin").join(tehas_core::testing::GIT_BIN);
        let text = fs::read_to_string(&stub).unwrap();
        let told = format!("*) echo \"$*\" >{}; exit 0;;", words.display());
        assert!(text.contains("*) exit 0;;"));
        tehas_core::testing::write_exe(&stub, text.replace("*) exit 0;;", &told)).unwrap();
        let marker = d.path().join("ran");
        tehas_core::testing::names_programs(&work, &marker).unwrap();
        // git itself runs it.
        run(&work, &["status", "--porcelain"]);
        assert!(marker.exists(), "the fixture's programs do not run");
        fs::remove_file(&marker).unwrap();
        let before = head(&v, &work);
        let said = fast_forward(&v, work.to_str().unwrap());
        assert_ne!(head(&v, &work), before, "{said}");
        assert!(!marker.exists(), "a program of the checkout ran");
        let words = fs::read_to_string(&words).unwrap();
        let pins = tehas_core::git_pins::PINS.join(" ");
        assert!(words.contains(&pins), "{words}");
    }

    /// The law of the road before the git: a kept token past its time
    /// answers nothing to the token command, the fetch does not start,
    /// and a checkout that the fetch would move stays where it is. The
    /// fetch has no token of its own: the command's refusal is the road's.
    #[test]
    fn an_expired_token_leaves_the_checkout_as_it_is() {
        let d = scratch("expired");
        let (work, _) = behind(d.path());
        plant_read(d.path());
        let dir = tehas_core::home::Home::new(d.path().to_path_buf())
            .token_dir(tehas_core::home::TokenDir::App);
        fs::write(dir.join("token.expires"), "1\n").unwrap();
        let v = vars_at(d.path());
        let w = work.to_str().unwrap();
        let before = head(&v, &work);
        let said = fast_forward(&v, w);
        assert!(
            said.contains("gave the factory's git no token")
                && said.contains("the kept token has reached its time"),
            "the refusal of the road is said beside the left: {said}"
        );
        assert_eq!(head(&v, &work), before);
    }
}
