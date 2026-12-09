//! Laws: `git.status` reads the work tree's bytes as they are, with no
//! filter, and still reads a fresh clone as git checked it out: a text
//! file that differs from its blob only by CRLF line ends or an expanded
//! `$Id$` is unchanged. Each law clones a source repository as an
//! adopter would.

use super::*;
use std::path::PathBuf;

/// A source repository whose one commit holds `files` and, when given,
/// a `.gitattributes` of `attributes`, cloned with the `-c` settings of
/// `options`: the directory, the clone and the commit.
fn fresh(
    attributes: Option<&str>,
    files: &[(&str, &[u8])],
    options: &[&str],
) -> (tempfile::TempDir, PathBuf, String) {
    let dir = tempfile::tempdir().expect("a directory");
    let src = dir.path().join("src");
    std::fs::create_dir(&src).expect("a directory");
    git(&src, &["init", "-q", "-b", "main"]);
    if let Some(text) = attributes {
        write(&src, ".gitattributes", text);
    }
    for (path, bytes) in files {
        std::fs::write(src.join(path), bytes).expect("a file");
    }
    git(&src, &["add", "-A"]);
    git(&src, &["commit", "-q", "-m", "The one"]);
    let mut args = vec!["clone", "-q"];
    for option in options {
        args.extend(["-c", option]);
    }
    args.extend(["src", "c"]);
    git(dir.path(), &args);
    let clone = dir.path().join("c");
    let run = git(&clone, &["rev-parse", "HEAD"]);
    (dir, clone, run)
}

/// `git.status` on the clone for a run of `run`: each path and its kind.
fn changes(clone: &Path, run: &str) -> Vec<(String, &'static str)> {
    law(core_on(clone, run, &[]), |e| {
        Ok(status(e)
            .expect("the changes")
            .into_iter()
            .map(|c| {
                let kind = match c.kind {
                    ChangeKind::Added => "added",
                    ChangeKind::Modified => "modified",
                    ChangeKind::Deleted => "deleted",
                    ChangeKind::Renamed => "renamed",
                    ChangeKind::Other => "other",
                };
                (c.path, kind)
            })
            .collect())
    })
}

fn read(clone: &Path, path: &str) -> Vec<u8> {
    std::fs::read(clone.join(path)).expect("the file")
}

/// The clone reads unchanged, and a real change of `path` reads modified.
fn clean_then_modified(clone: &Path, run: &str, path: &str) {
    assert_eq!(changes(clone, run), []);
    std::fs::write(clone.join(path), "other\r\nbytes\r\n").expect("a file");
    assert_eq!(changes(clone, run), [(path.to_string(), "modified")]);
}

const LINES: &[u8] = b"one\ntwo\n";

/// Law: a file `*.bat text eol=crlf` checks out with CRLF reads
/// unchanged on a fresh clone; a real change of it reads modified.
#[test]
fn a_file_checked_out_with_crlf_reads_unchanged() {
    let (_dir, c, run) = fresh(Some("*.bat text eol=crlf\n"), &[("a.bat", LINES)], &[]);
    assert_eq!(read(&c, "a.bat"), b"one\r\ntwo\r\n");
    clean_then_modified(&c, &run, "a.bat");
}

/// Law: a file `* ident` checks out with its `$Id$` expanded reads
/// unchanged on a fresh clone; a real change of it reads modified.
#[test]
fn a_file_checked_out_with_its_id_expanded_reads_unchanged() {
    let (_dir, c, run) = fresh(Some("* ident\n"), &[("b.txt", b"$Id$\nline\n")], &[]);
    assert!(read(&c, "b.txt").starts_with(b"$Id: "));
    clean_then_modified(&c, &run, "b.txt");
}

/// Law: a clone made with `core.autocrlf=true` reads unchanged, though
/// every text file checks out with CRLF; a real change reads modified.
#[test]
fn a_clone_made_with_autocrlf_reads_unchanged() {
    let (_dir, c, run) = fresh(None, &[("a.txt", LINES)], &["core.autocrlf=true"]);
    assert_eq!(read(&c, "a.txt"), b"one\r\ntwo\r\n");
    clean_then_modified(&c, &run, "a.txt");
}

/// Law: a clone with `* text=auto` reads unchanged; a real change reads
/// modified.
#[test]
fn a_clone_with_text_auto_reads_unchanged() {
    let (_dir, c, run) = fresh(Some("* text=auto\n"), &[("a.txt", LINES)], &[]);
    clean_then_modified(&c, &run, "a.txt");
}

/// Law: a change made only of line endings reads unchanged, though git
/// itself calls the file modified: a text file rewritten with CRLF is
/// the file it was.
#[test]
fn a_change_made_only_of_line_endings_reads_unchanged() {
    let (_dir, c, run) = fresh(None, &[("a.txt", LINES)], &[]);
    std::fs::write(c.join("a.txt"), "one\r\ntwo\r\n").expect("a file");
    assert_eq!(changes(&c, &run), []);
}

/// Law: a binary file, one with a NUL byte, is compared as it is: one
/// that differs from its blob only by CR bytes reads modified.
#[test]
fn a_binary_file_differing_only_in_cr_bytes_reads_modified() {
    let (_dir, c, run) = fresh(None, &[("a.bin", b"a\0b\nc\n")], &[]);
    assert_eq!(changes(&c, &run), []);
    std::fs::write(c.join("a.bin"), b"a\0b\r\nc\r\n").expect("a file");
    assert_eq!(changes(&c, &run), [("a.bin".to_string(), "modified")]);
}

/// Law: what the index marks and the kind of each entry are read as git
/// reads them. A symbolic link reads unchanged until its target
/// changes; a name git would quote is hashed whole; a file the index
/// marks skip-worktree or assume-unchanged reads as the index holds it;
/// a FIFO in a file's place reads modified and is never opened; a file
/// reached through a directory made a symbolic link reads deleted; an
/// unmerged path reads other.
#[test]
fn the_index_marks_and_each_kind_of_entry_are_read_as_git_reads_them() {
    let files: &[(&str, &[u8])] = &[
        ("\"q\\.txt", b"quoted\n"),
        ("keep.txt", b"keep\n"),
        ("held.txt", b"held\n"),
        ("fifo.txt", b"fifo\n"),
        ("both.txt", b"both\n"),
    ];
    let (dir, c, _) = fresh(None, files, &[]);
    std::fs::create_dir(c.join("sub")).expect("a directory");
    write(&c, "sub/x.txt", "x\n");
    std::os::unix::fs::symlink("keep.txt", c.join("link")).expect("a link");
    git(&c, &["add", "-A"]);
    git(&c, &["commit", "-q", "-m", "The two"]);
    let run = git(&c, &["rev-parse", "HEAD"]);
    assert_eq!(changes(&c, &run), []);
    git(&c, &["update-index", "--skip-worktree", "keep.txt"]);
    git(&c, &["update-index", "--assume-unchanged", "held.txt"]);
    write(&c, "keep.txt", "changed\n");
    write(&c, "held.txt", "changed\n");
    std::fs::remove_file(c.join("fifo.txt")).expect("removed");
    let made = Command::new("mkfifo")
        .arg(c.join("fifo.txt"))
        .status()
        .expect("mkfifo runs");
    assert!(made.success());
    let moved = dir.path().join("moved");
    std::fs::rename(c.join("sub"), &moved).expect("moved");
    std::os::unix::fs::symlink(&moved, c.join("sub")).expect("a link");
    let blob = git(&c, &["rev-parse", "HEAD:both.txt"]);
    git(&c, &["update-index", "--force-remove", "both.txt"]);
    let mut info = Command::new(GIT_BIN)
        .arg("-C")
        .arg(&c)
        .args(["update-index", "--index-info"])
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("git runs");
    let stages = format!("100644 {blob} 1\tboth.txt\n100644 {blob} 2\tboth.txt\n");
    info.stdin
        .take()
        .expect("a pipe")
        .write_all(stages.as_bytes())
        .expect("the stages");
    assert!(info.wait().expect("git ends").success());
    let want = |link: &'static str| {
        let mut all = vec![
            ("both.txt".to_string(), "other"),
            ("fifo.txt".to_string(), "modified"),
            ("sub/x.txt".to_string(), "deleted"),
        ];
        if !link.is_empty() {
            all.insert(2, ("link".to_string(), link));
        }
        all
    };
    assert_eq!(changes(&c, &run), want(""));
    std::fs::remove_file(c.join("link")).expect("removed");
    std::os::unix::fs::symlink("held.txt", c.join("link")).expect("a link");
    assert_eq!(changes(&c, &run), want("modified"));
}
