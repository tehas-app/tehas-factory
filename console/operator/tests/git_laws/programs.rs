//! Laws: no program that the clone's own config names runs for any row.
//! Each law makes two clones alike to the byte, gives one of them a
//! setting that names a script, and calls every row on both: the script
//! never writes its marker, and each row answers the same on both.

use super::*;
use std::path::PathBuf;
use std::time::SystemTime;
use tehas_core::testing::write_exe;

/// A clone made for these laws: a root commit, a second, and three on
/// top whose headers carry a forged signature of each kind git checks.
/// A tracked `.gitattributes` names the filter `tracked` for `src/a.rs`
/// and the diff driver `tracked` for it and `README`, which no config
/// defines until a law does. The work
/// tree changes `README` and every tracked file is touched after the
/// index, so git reads each again to tell whether it changed.
struct Made {
    dir: tempfile::TempDir,
    root: String,
    run: String,
    readme: String,
    secret: String,
}

impl Made {
    fn clone(&self) -> PathBuf {
        self.dir.path().join("c")
    }
}

const TRACKED: [&str; 5] = [".gitattributes", "README", "src/a.rs", ".env", "lazy.txt"];

/// The forged signatures, one of each kind: OpenPGP, SSH and X.509.
const SIGNATURES: [(&str, &str); 3] = [
    (
        "-----BEGIN PGP SIGNATURE-----",
        "-----END PGP SIGNATURE-----",
    ),
    (
        "-----BEGIN SSH SIGNATURE-----",
        "-----END SSH SIGNATURE-----",
    ),
    (
        "-----BEGIN SIGNED MESSAGE-----",
        "-----END SIGNED MESSAGE-----",
    ),
];

fn made() -> Made {
    let dir = tempfile::tempdir().expect("a directory");
    let at = dir.path().join("c");
    std::fs::create_dir(&at).expect("a directory");
    git(&at, &["init", "-q", "-b", "main"]);
    write(
        &at,
        ".gitattributes",
        "*.rs filter=tracked diff=tracked\nREADME diff=tracked\n",
    );
    write(&at, "README", "hello\n");
    write(&at, "src/a.rs", "fn a() {}\n");
    write(&at, ".env", &format!("{SECRET} token=1\n"));
    git(&at, &["add", "-A"]);
    git(&at, &["commit", "-q", "-m", "The root"]);
    let root = git(&at, &["rev-parse", "HEAD"]);
    let secret = git(&at, &["rev-parse", "HEAD:.env"]);
    write(&at, "README", "hello again\n");
    write(&at, "lazy.txt", "fetched lazily\n");
    git(&at, &["add", "-A"]);
    git(&at, &["commit", "-q", "-m", "The second"]);
    let readme = git(&at, &["rev-parse", "HEAD:README"]);
    let tree = git(&at, &["rev-parse", "HEAD^{tree}"]);
    let mut parent = git(&at, &["rev-parse", "HEAD"]);
    for (begin, end) in SIGNATURES {
        let text = format!(
            "tree {tree}\nparent {parent}\n\
             author Law Author <law@example.invalid> 1765000000 +0000\n\
             committer Law Author <law@example.invalid> 1765000000 +0000\n\
             gpgsig {begin}\n \n c2lnbmVk\n {end}\n\nSigned\n"
        );
        let file = dir.path().join("commit");
        std::fs::write(&file, text).expect("a commit");
        let path = file.display().to_string();
        parent = git(&at, &["hash-object", "-t", "commit", "-w", &path]);
    }
    git(&at, &["update-ref", "refs/heads/main", &parent]);
    git(&at, &["update-ref", "refs/remotes/origin/main", &parent]);
    git(
        &at,
        &[
            "symbolic-ref",
            "refs/remotes/origin/HEAD",
            "refs/remotes/origin/main",
        ],
    );
    write(&at, "README", "hello, changed\n");
    let later = SystemTime::now() + Duration::from_secs(3600);
    for path in TRACKED {
        std::fs::File::options()
            .write(true)
            .open(at.join(path))
            .and_then(|f| f.set_modified(later))
            .expect("touched");
    }
    Made {
        dir,
        root,
        run: parent,
        readme,
        secret,
    }
}

/// Every row, called on the clone at `path` with arguments that reach
/// the forged commits, the root, the work tree and each blob: each
/// answer as text.
fn answers(m: &Made, path: &Path) -> Vec<String> {
    law(core_on(path, &m.run, &[]), |e| {
        Ok(vec![
            format!("{:?}", head(e)),
            format!("{:?}", default_branch(e)),
            format!("{:?}", diff(e, &m.root, "HEAD")),
            format!("{:?}", diff(e, "HEAD~1", "HEAD")),
            format!("{:?}", show(e, "HEAD", "README")),
            format!("{:?}", show(e, "HEAD", "lazy.txt")),
            format!("{:?}", tree(e, "HEAD", "")),
            format!("{:?}", blob(e, &m.readme)),
            format!("{:?}", blob(e, &m.secret)),
            format!("{:?}", is_ancestor(e, &m.root, "HEAD")),
            format!("{:?}", status(e)),
            format!("{:?}", log(e, "HEAD", None, LOG_MAX)),
            format!("{:?}", log(e, "HEAD", Some("README"), 5)),
            format!("{:?}", files(e, "HEAD")),
        ])
    })
}

/// The script a setting names: it writes a line to `marker` and fails.
struct Script {
    path: String,
    marker: PathBuf,
}

fn script(at: &Path) -> Script {
    let marker = at.join("marker");
    let path = at.join("program.sh");
    let body = format!(
        "#!/bin/sh\necho \"$0 $*\" >> '{}'\nexit 1\n",
        marker.display()
    );
    write_exe(&path, body).expect("the script");
    Script {
        path: path.display().to_string(),
        marker,
    }
}

/// The law for one setting: `set` gives it to the clone, with the
/// script's path and a scratch directory outside the clone; no row runs
/// the script and each answers as on a clone without it.
fn never_runs(set: impl Fn(&Path, &str, &Path)) {
    never_runs_on(made, set);
}

fn never_runs_on(make: impl Fn() -> Made, set: impl Fn(&Path, &str, &Path)) {
    let plain = make();
    let hostile = make();
    assert_eq!(plain.run, hostile.run, "the two clones are alike");
    let scratch = tempfile::tempdir().expect("a directory");
    let s = script(scratch.path());
    set(&hostile.clone(), &s.path, scratch.path());
    let want = answers(&plain, &plain.clone());
    let got = answers(&hostile, &hostile.clone());
    let ran = std::fs::read_to_string(&s.marker).unwrap_or_default();
    assert!(ran.is_empty(), "the clone's program ran: {ran}");
    assert_eq!(got, want);
}

/// A clone whose `lazy.txt` blob is gone from its objects, as in a
/// partial clone that would fetch it from its promisor remote.
fn made_lazy() -> Made {
    let m = made();
    let at = m.clone();
    let sha = git(&at, &["rev-parse", "HEAD:lazy.txt"]);
    let object = at.join(".git/objects").join(&sha[..2]).join(&sha[2..]);
    std::fs::remove_file(object).expect("the blob removed");
    m
}

/// The clone's settings for a partial clone whose promisor is at `url`.
fn promisor(c: &Path, url: &str) {
    git(c, &["config", "core.repositoryformatversion", "1"]);
    git(c, &["config", "extensions.partialClone", "origin"]);
    git(c, &["config", "remote.origin.url", url]);
    git(c, &["config", "remote.origin.promisor", "true"]);
    // git asks for the credential before it connects, so a helper or an
    // askPass the pins miss runs though the address never resolves.
    git(c, &["config", "http.proactiveAuth", "basic"]);
}

fn info_attributes(c: &Path, text: &str) {
    let info = c.join(".git/info");
    std::fs::create_dir_all(&info).expect("a directory");
    std::fs::write(info.join("attributes"), text).expect("the attributes");
}

/// Law: a clean filter named by `.git/info/attributes` never runs.
#[test]
fn a_clean_filter_named_by_the_info_attributes_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "filter.x.clean", p]);
        info_attributes(c, "* filter=x\n");
    });
}

/// Law: a clean filter named by the clone's `core.attributesFile` alone
/// never runs.
#[test]
fn a_clean_filter_named_by_the_attributes_file_never_runs() {
    never_runs(|c, p, scratch| {
        let attrs = scratch.join("attrs");
        std::fs::write(&attrs, "README filter=x\n").expect("the attributes");
        git(c, &["config", "filter.x.clean", p]);
        git(
            c,
            &[
                "config",
                "core.attributesFile",
                &attrs.display().to_string(),
            ],
        );
    });
}

/// Law: a clean filter named by a tracked `.gitattributes` never runs.
#[test]
fn a_clean_filter_named_by_a_tracked_attributes_file_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "filter.tracked.clean", p]);
    });
}

/// Law: a smudge filter never runs.
#[test]
fn a_smudge_filter_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "filter.tracked.smudge", p]);
    });
}

/// Law: a process filter never runs, nor one that is required.
#[test]
fn a_process_filter_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "filter.tracked.process", p]);
        git(c, &["config", "filter.tracked.required", "true"]);
    });
}

/// Law: a filter whose name has a `=` never runs.
#[test]
fn a_filter_named_with_an_equals_sign_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "filter.a=b.clean", p]);
        info_attributes(c, "* filter=a=b\n");
    });
}

/// Law: a filter that a file the clone's config includes defines only
/// now and then, while another process rewrites the file, never runs,
/// however many times `git.status` reads the work tree.
#[test]
fn a_filter_the_config_defines_while_status_runs_never_runs() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let m = made();
    let c = m.clone();
    let scratch = tempfile::tempdir().expect("a directory");
    let s = script(scratch.path());
    let file = scratch.path().join("flipped");
    std::fs::write(&file, "").expect("the included file");
    git(&c, &["config", "include.path", &file.display().to_string()]);
    info_attributes(&c, "* filter=z\n");
    let defined = format!("[filter \"z\"]\n\tclean = {}\n", s.path);
    let stop = Arc::new(AtomicBool::new(false));
    let flipper = {
        let stop = Arc::clone(&stop);
        thread::spawn(move || {
            for on in [true, false].into_iter().cycle() {
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                let text = if on { defined.as_str() } else { "" };
                let _ = std::fs::write(&file, text);
                thread::sleep(Duration::from_millis(1));
            }
        })
    };
    law(core_on(&c, &m.run, &[]), |e| {
        for _ in 0..100 {
            let _ = status(e);
        }
        Ok(())
    });
    stop.store(true, Ordering::Relaxed);
    flipper.join().expect("the flipper ends");
    let ran = std::fs::read_to_string(&s.marker).unwrap_or_default();
    assert!(ran.is_empty(), "the clone's program ran: {ran}");
}

/// Law: a text conversion never runs.
#[test]
fn a_text_conversion_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "diff.tracked.textconv", p]);
    });
}

/// Law: a diff driver's command never runs.
#[test]
fn a_diff_drivers_command_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "diff.tracked.command", p]);
    });
}

/// Law: an external diff never runs.
#[test]
fn an_external_diff_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "diff.external", p]);
    });
}

/// Law: with `log.showSignature`, no OpenPGP checker runs for a forged
/// signature.
#[test]
fn the_gpg_program_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "log.showSignature", "true"]);
        git(c, &["config", "gpg.program", p]);
        git(c, &["config", "gpg.openpgp.program", p]);
    });
}

/// Law: with `log.showSignature`, no SSH checker runs.
#[test]
fn the_gpg_ssh_program_never_runs() {
    never_runs(|c, p, scratch| {
        let signers = scratch.join("signers");
        std::fs::write(&signers, "").expect("a file");
        git(c, &["config", "log.showSignature", "true"]);
        git(c, &["config", "gpg.ssh.program", p]);
        let signers = signers.display().to_string();
        git(c, &["config", "gpg.ssh.allowedSignersFile", &signers]);
    });
}

/// Law: with `log.showSignature`, no X.509 checker runs.
#[test]
fn the_gpg_x509_program_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "log.showSignature", "true"]);
        git(c, &["config", "gpg.x509.program", p]);
    });
}

/// Law: no file system monitor runs.
#[test]
fn a_file_system_monitor_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "core.fsmonitor", p]);
    });
}

/// Law: no hook of the clone's hooks directory runs.
#[test]
fn a_hook_never_runs() {
    never_runs(|c, p, scratch| {
        let hooks = scratch.join("hooks");
        std::fs::create_dir(&hooks).expect("a directory");
        for name in [
            "post-index-change",
            "reference-transaction",
            "pre-auto-gc",
            "post-checkout",
            "fsmonitor-watchman",
            "pre-commit",
        ] {
            let body = format!("#!/bin/sh\nexec '{p}' \"$@\"\n");
            write_exe(hooks.join(name), body).expect("a hook");
            write_exe(
                c.join(".git/hooks").join(name),
                format!("#!/bin/sh\nexec '{p}'\n"),
            )
            .expect("a hook");
        }
        git(
            c,
            &["config", "core.hooksPath", &hooks.display().to_string()],
        );
    });
}

/// Law: no credential helper runs, for the lazy fetch of a partial clone
/// either.
#[test]
fn a_credential_helper_never_runs() {
    never_runs_on(made_lazy, |c, p, _| {
        promisor(c, "https://example.invalid/x");
        git(c, &["config", "credential.helper", &format!("!{p}")]);
    });
}

/// Law: no pager runs.
#[test]
fn a_pager_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "core.pager", p]);
        git(c, &["config", "pager.log", p]);
        git(c, &["config", "pager.diff", p]);
    });
}

/// Law: no editor runs.
#[test]
fn an_editor_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "core.editor", p]);
    });
}

/// Law: no sequence editor runs.
#[test]
fn a_sequence_editor_never_runs() {
    never_runs(|c, p, _| {
        git(c, &["config", "sequence.editor", p]);
    });
}

/// Law: no prompt program runs, for a lazy fetch either.
#[test]
fn an_ask_pass_never_runs() {
    never_runs_on(made_lazy, |c, p, _| {
        promisor(c, "https://example.invalid/x");
        git(c, &["config", "core.askPass", p]);
    });
}

/// Law: the lazy fetch of a partial clone runs no SSH command, though the
/// clone allows SSH.
#[test]
fn the_ssh_command_of_a_lazy_fetch_never_runs() {
    never_runs_on(made_lazy, |c, p, _| {
        promisor(c, "ssh://example.invalid/x");
        git(c, &["config", "protocol.ssh.allow", "always"]);
        git(c, &["config", "core.sshCommand", p]);
    });
}

/// Law: the lazy fetch of a partial clone runs no `ext::` command, though
/// the clone allows the transport.
#[test]
fn an_ext_transport_never_runs() {
    never_runs_on(made_lazy, |c, p, _| {
        promisor(c, &format!("ext::{p} %S"));
        git(c, &["config", "protocol.allow", "always"]);
        git(c, &["config", "protocol.ext.allow", "always"]);
    });
}

/// Law: the lazy fetch of a partial clone runs no git proxy.
#[test]
fn a_git_proxy_never_runs() {
    never_runs_on(made_lazy, |c, p, _| {
        promisor(c, "git://example.invalid/x");
        git(c, &["config", "protocol.git.allow", "always"]);
        git(c, &["config", "core.gitProxy", p]);
    });
}

/// The settings of every other law at once, in a file `include` makes
/// the clone's config read.
fn included(c: &Path, p: &str, scratch: &Path, include: &dyn Fn(&Path, &str)) {
    let file = scratch.join("included");
    let sc = scratch.display();
    let text = format!(
        "[filter \"x\"]\n\tclean = {p}\n\tprocess = {p}\n\
         [filter \"tracked\"]\n\tclean = {p}\n\
         [diff \"tracked\"]\n\ttextconv = {p}\n\tcommand = {p}\n\
         [diff]\n\texternal = {p}\n\
         [log]\n\tshowSignature = true\n\tshowRoot = false\n\
         [gpg]\n\tprogram = {p}\n\
         [core]\n\tfsmonitor = {p}\n\tpager = {p}\n\thooksPath = {sc}\n\
         \tattributesFile = {sc}/attrs\n\tsshCommand = {p}\n\
         [protocol]\n\tallow = always\n"
    );
    std::fs::write(&file, text).expect("the included file");
    std::fs::write(scratch.join("attrs"), "* filter=x\n").expect("the attributes");
    info_attributes(c, "* filter=x\n");
    promisor(c, "ssh://example.invalid/x");
    include(c, &file.display().to_string());
}

/// Law: a file the clone's `include.path` names sets nothing that runs a
/// program: the pinned settings win over it.
#[test]
fn an_included_config_runs_no_program() {
    never_runs_on(made_lazy, |c, p, scratch| {
        included(c, p, scratch, &|c, file| {
            git(c, &["config", "include.path", file]);
        })
    });
}

/// Law: the same for a file a conditional `includeIf` names.
#[test]
fn a_conditionally_included_config_runs_no_program() {
    never_runs_on(made_lazy, |c, p, scratch| {
        included(c, p, scratch, &|c, file| {
            let key = format!("includeIf.gitdir:{}/.git.path", c.display());
            git(c, &["config", &key, file]);
        })
    });
}

/// A clone whose root commit holds the left-out `.env` and `top.txt`;
/// the second removes `.env` and adds the kept `notes.txt` with the same
/// bytes.
fn rooted() -> (tempfile::TempDir, String, String, String) {
    let dir = tempfile::tempdir().expect("a directory");
    let at = dir.path();
    git(at, &["init", "-q", "-b", "main"]);
    write(at, ".env", "the same bytes\n");
    write(at, "top.txt", "top\n");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The root"]);
    let root = git(at, &["rev-parse", "HEAD"]);
    let blob = git(at, &["rev-parse", "HEAD:.env"]);
    std::fs::remove_file(at.join(".env")).expect("removed");
    write(at, "notes.txt", "the same bytes\n");
    git(at, &["add", "-A"]);
    git(at, &["commit", "-q", "-m", "The second"]);
    let run = git(at, &["rev-parse", "HEAD"]);
    (dir, root, run, blob)
}

/// Law: the root commit lists its paths in `git.log`, and its left-out
/// paths refuse a blob in `git.blob`, whatever the clone's own
/// `log.showRoot`.
#[test]
fn the_root_commit_lists_its_paths_whatever_the_clone_sets() {
    let (dir, root, run, secret) = rooted();
    for show_root in [None, Some("false"), Some("true")] {
        if let Some(v) = show_root {
            git(dir.path(), &["config", "log.showRoot", v]);
        }
        law(core_on(dir.path(), &run, &[]), |e| {
            let commits = log(e, "HEAD", None, 5).expect("a log");
            let first = commits.iter().find(|c| c.sha == root).expect("the root");
            assert_eq!(first.paths, ["top.txt"], "{show_root:?}");
            assert_eq!(named(&blob(e, &secret)), "refused", "{show_root:?}");
            Ok(())
        });
    }
}

/// Law: on a clone with no work tree, `git.status` is answered missing,
/// "the clone has no work tree", and the git directory is never read as
/// a work tree; every other row answers from the objects as on the
/// clone it was made from.
#[test]
fn a_clone_with_no_work_tree_has_no_status() {
    let m = made();
    let bare = m.dir.path().join("bare.git");
    let from = m.clone().display().to_string();
    git(
        m.dir.path(),
        &["clone", "-q", "--bare", "--no-local", &from, "bare.git"],
    );
    let with = answers(&m, &m.clone());
    let without = answers(&m, &bare);
    law(core_on(&bare, &m.run, &[]), |e| {
        match status(e) {
            Err(Error::Missing(why)) => assert!(why.contains("no work tree"), "{why}"),
            other => panic!("a bare clone's status answered {other:?}"),
        }
        Ok(())
    });
    for (i, (a, b)) in with.iter().zip(&without).enumerate() {
        // The default branch is the origin's, which a bare clone of it
        // does not name, and the status is the work tree's.
        if i == 1 || i == 10 {
            continue;
        }
        assert_eq!(a, b, "row {i}");
    }
}
