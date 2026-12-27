//! Laws: `git.status` reads the work tree's bytes as they are, with no
//! filter, and still reads a fresh clone as git checked it out: a text
//! file that differs from its blob only by CRLF line ends or an expanded
//! `$Id$` is unchanged. Each law clones a source repository as an
//! adopter would.

use super::*;
use std::path::PathBuf;
use std::process::Command;
use tehas_core::testing::GIT_BIN;

/// A source repository whose one commit holds `files` and, when given,
/// a `.gitattributes` of `attributes`, cloned with the `-c` settings of
/// `options`: the directory, the clone and the commit.
fn fresh(
    attributes: Option<&str>,
    files: &[(&str, &[u8])],
    options: &[&str],
) -> (tempfile::TempDir, PathBuf, String) {
    fresh_on("", attributes, files, options)
}

/// [`fresh`], cloned under a host config of `host`, as a host's own
/// `~/.gitconfig` is read when the clone is made.
fn fresh_on(
    host: &str,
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
    let config = dir.path().join("host.gitconfig");
    std::fs::write(&config, host).expect("a config");
    let made = Command::new(GIT_BIN)
        .arg("-C")
        .arg(dir.path())
        .args(&args)
        .env("GIT_CONFIG_GLOBAL", &config)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("EMAIL", tehas_core::testing::EMAIL)
        .output()
        .expect("git runs");
    assert!(made.status.success(), "{made:?}");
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

/// A filter as git-lfs installs one in a host's config: the blob holds
/// a pointer, the work tree the data.
const FAKE_FILTER: &str =
    "[filter \"fake\"]\n\tsmudge = sed s/POINTER/REALDATA/\n\tclean = sed s/REALDATA/POINTER/\n";

/// Sets the mtime of the clone's index to that of the file at `path`,
/// `later` after it: the index written after the file, or, with no
/// time between, in the same tick.
fn stamp_index(clone: &Path, path: &str, later: std::time::Duration) {
    let at = std::fs::metadata(clone.join(path)).expect("the file");
    let index = std::fs::File::options()
        .write(true)
        .open(clone.join(".git/index"))
        .expect("the index");
    let mtime = at.modified().expect("an mtime") + later;
    index.set_modified(mtime).expect("the mtime set");
}

/// Law: a file checked out through a filter the host's config names
/// reads unchanged on a fresh clone, as git reads it, though its bytes
/// are not its blob's; an edit to it reads modified. The index is
/// stamped a second after the file, as when it is written in a later
/// tick: written in the same tick, the entry is racy and its file is
/// hashed.
#[test]
fn a_file_checked_out_through_a_filter_reads_unchanged_until_edited() {
    let pointer: &[u8] = b"POINTER oid 123\n";
    let attributes = Some("*.bin filter=fake\n");
    let (_dir, c, run) = fresh_on(FAKE_FILTER, attributes, &[("a.bin", pointer)], &[]);
    assert_eq!(read(&c, "a.bin"), b"REALDATA oid 123\n");
    stamp_index(&c, "a.bin", std::time::Duration::from_secs(1));
    clean_then_modified(&c, &run, "a.bin");
}

/// Law: a binary blob, its NUL at byte 4000, reads modified when its
/// file gains a CR before each LF or one long expanded `$Id$`, though
/// either pushes the NUL out of the file's first 8000 bytes.
#[test]
fn a_binary_blob_whose_file_gains_crs_or_a_long_id_reads_modified() {
    let crs = [b"\n".repeat(4000), b"\0tail\n".to_vec()].concat();
    let id = [b"$Id$".to_vec(), b"a".repeat(3996), b"\0x".to_vec()].concat();
    let (_dir, c, run) = fresh(None, &[("a.bin", &crs), ("b.bin", &id)], &[]);
    assert_eq!(changes(&c, &run), []);
    let crs = [b"\r\n".repeat(4000), b"\0tail\n".to_vec()].concat();
    std::fs::write(c.join("a.bin"), crs).expect("a file");
    let long = [b"$Id: ".to_vec(), b"A".repeat(8000), b" $".to_vec()].concat();
    let id = [long, b"a".repeat(3996), b"\0x".to_vec()].concat();
    std::fs::write(c.join("b.bin"), id).expect("a file");
    let both = [("a.bin", "modified"), ("b.bin", "modified")];
    assert_eq!(changes(&c, &run), both.map(|(p, k)| (p.to_string(), k)));
}

/// Law: a blob with CRLF line ends whose file is rewritten with LF, and
/// a blob with an expanded `$Id$` whose file holds `$Id$`, read
/// unchanged: line ends and `$Id$` are read the same way on both sides.
#[test]
fn a_crlf_blob_rewritten_with_lf_reads_unchanged() {
    let files: &[(&str, &[u8])] = &[("a.txt", b"one\r\ntwo\r\n"), ("b.txt", b"$Id: 12 $\n")];
    let (_dir, c, run) = fresh(None, files, &[]);
    std::fs::write(c.join("a.txt"), LINES).expect("a file");
    std::fs::write(c.join("b.txt"), "$Id$\n").expect("a file");
    assert_eq!(changes(&c, &run), []);
}

/// Law: a file `*.bat text eol=crlf ident` checks out with CRLF and its
/// `$Id$` expanded, both at once, and reads unchanged on a fresh clone;
/// a real change of it reads modified.
#[test]
fn a_file_checked_out_with_crlf_and_its_id_expanded_reads_unchanged() {
    let attributes = Some("*.bat text eol=crlf ident\n");
    let (_dir, c, run) = fresh(attributes, &[("a.bat", b"$Id$\nline\n")], &[]);
    let bytes = read(&c, "a.bat");
    assert!(bytes.starts_with(b"$Id: ") && bytes.ends_with(b"\r\nline\r\n"));
    clean_then_modified(&c, &run, "a.bat");
}

/// Law: an initialised submodule of a fresh clone does not read
/// deleted: a submodule is not read.
#[test]
fn an_initialised_submodule_does_not_read_deleted() {
    let dir = tempfile::tempdir().expect("a directory");
    let (sub, src) = (dir.path().join("sub"), dir.path().join("src"));
    for repo in [&sub, &src] {
        std::fs::create_dir(repo).expect("a directory");
        git(repo, &["init", "-q", "-b", "main"]);
        write(repo, "a.txt", "a\n");
        git(repo, &["add", "-A"]);
        git(repo, &["commit", "-q", "-m", "The one"]);
    }
    let url = sub.display().to_string();
    let file = ["-c", "protocol.file.allow=always"];
    git(
        &src,
        &[&file[..], &["submodule", "add", "-q", &url, "m"]].concat(),
    );
    git(&src, &["commit", "-q", "-m", "The two"]);
    let clone = ["clone", "-q", "--recurse-submodules", "src", "c"];
    git(dir.path(), &[&file[..], &clone[..]].concat());
    let c = dir.path().join("c");
    assert!(c.join("m/a.txt").is_file());
    let run = git(&c, &["rev-parse", "HEAD"]);
    assert_eq!(changes(&c, &run), []);
}

/// The 20 bytes of a hash written in hex.
fn raw_id(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(&hex[at..at + 2], 16).expect("hex"))
        .collect()
}

/// Law: an entry is trusted by its stat data, as git's stat cache is,
/// unless it is racy: its file's mtime is at or after the index's own.
/// The index here holds the old id with the stat data of the file
/// rewritten at the same size, as when the file is rewritten in the same
/// tick the index is written. Trusted, it reads as the index holds it;
/// racy, its file is hashed and reads modified.
#[test]
fn a_racy_entry_is_hashed_not_trusted() {
    let (_dir, c, run) = fresh(None, &[("a.txt", b"aaaa\n")], &[]);
    let old = raw_id(&git(&c, &["rev-parse", "HEAD:a.txt"]));
    write(&c, "a.txt", "bbbb\n");
    git(&c, &["-c", "index.skipHash=true", "add", "a.txt"]);
    let new = raw_id(&git(&c, &["rev-parse", ":a.txt"]));
    let index = c.join(".git/index");
    let mut bytes = std::fs::read(&index).expect("the index");
    let at = bytes.windows(20).position(|w| w == new).expect("the id");
    bytes[at..at + 20].copy_from_slice(&old);
    std::fs::write(&index, bytes).expect("the index");
    stamp_index(&c, "a.txt", std::time::Duration::from_secs(1));
    assert_eq!(changes(&c, &run), []);
    stamp_index(&c, "a.txt", std::time::Duration::ZERO);
    assert_eq!(changes(&c, &run), [("a.txt".to_string(), "modified")]);
}
