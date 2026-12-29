//! What a run says of a git that needs more memory than one call has, or that
//! ended in another way than a rebase does.

use super::*;

/// The remote's file `m`, which the branch changes at its end and main then at its
/// start, with `text` between.
fn both_change(w: &World, text: &str) {
    w.remote_commit("m", &format!("a{text}z"), "base");
    w.kept("feature/issue-7", &[("m", &format!("a{text}y"))]);
    w.remote_commit("m", &format!("b{text}z"), "later");
}

/// The run's answer. It pushed nothing, left nothing of its own, and the workspace
/// stands where it stood.
fn refused(w: &World, git: &Path) -> String {
    let got = finish(&w.plan(), &mut w.live(git), &mut w.ports());
    assert!(!w.remote_has("finish/issue-7"), "{}", got.why);
    assert!(w.drafts().is_empty());
    assert_eq!(w.left(), Vec::<String>::new());
    assert!(w.head_of("feature/issue-7").is_some());
    got.why
}

/// A merge that git has another git make, for a name of the host's config: one that
/// ended before it was done is no conflict either.
#[test]
fn a_merge_beside_the_rebase_that_met_its_memory_is_no_conflict() {
    let w = World::new("memory-driver");
    let text = "\n".repeat(32 << 20);
    both_change(&w, &text);
    let git = nameless_git(&w.dir);
    let config = "[merge \"text\"]\ndriver = false\n[merge]\ndefault = text\n";
    fs::write(w.dir.join("config"), config).unwrap();
    let with = w.dir.join("with-config");
    let script = format!(
        "#!/bin/sh\nexport GIT_CONFIG_GLOBAL='{}'\nexec '{}' \"$@\"\n",
        w.dir.join("config").display(),
        git.display()
    );
    write_exe(&with, script).unwrap();
    says_its_memory(&refused(&w, &with));
}

const MORE: &str = "the branch needs more memory than a finish has: git asked for ";

fn says_its_memory(why: &str) {
    assert!(why.starts_with(MORE), "{why}");
    for part in [
        "one call of it may hold ",
        " MiB. ",
        "\"Taking work out of a kept workspace\" of the troubleshooting page",
        "The workspace stays",
    ] {
        assert!(why.contains(part), "{why}");
    }
}

#[test]
fn a_rebase_that_needs_more_memory_than_a_call_has_is_ended() {
    let w = World::new("memory-rebase");
    both_change(&w, &"\n".repeat(32 << 20));
    says_its_memory(&refused(&w, &nameless_git(&w.dir)));
}

#[test]
fn a_checkout_that_needs_more_memory_than_a_call_has_is_ended() {
    let w = World::new("memory-checkout");
    let ids = "$Id$".repeat(12 << 20) + "\n";
    w.kept("feature/issue-7", &[("big", &ids)]);
    let attributes = "big ident working-tree-encoding=UTF-32\n";
    fs::write(w.workspace.join(".gitattributes"), attributes).unwrap();
    git_in(&w.workspace, &["add", ".gitattributes"]);
    git_in(&w.workspace, &["commit", "-qm", "attributes"]);
    git_in(&w.workspace, &["checkout", "-q", "--detach", "origin/main"]);
    says_its_memory(&refused(&w, &nameless_git(&w.dir)));
}

/// A long text that both sides changed is ordinary work.
#[test]
fn a_large_file_that_both_sides_changed_is_merged() {
    let w = World::new("memory-honest");
    let line = |n: u32| format!("{n:08} a line of a long file\n");
    both_change(&w, &(0..500_000).map(line).collect::<String>());
    let git = nameless_git(&w.dir);
    let got = finish(&w.plan(), &mut w.live(&git), &mut w.ports());
    assert_eq!(got.why, "");
}

/// Only files with two sides are a conflict.
#[test]
fn a_rebase_that_ended_in_another_way_is_no_conflict() {
    for end in ["exit 1", "exit 128", "kill -KILL $$"] {
        let w = World::new("rebase-end");
        both_change(&w, "\n1\n2\n3\n4\n5\n6\n");
        let real = nameless_git(&w.dir);
        let git = w.dir.join("ends");
        let text = format!(
            "#!/bin/sh\ncase \" $* \" in *' rebase '*) {end};; esac\nexec '{}' \"$@\"\n",
            real.display()
        );
        write_exe(&git, text).unwrap();
        let want = "the rebase onto origin/main failed";
        assert_eq!(refused(&w, &git), want, "{end}");
    }
}
