//! The files a plugin's runs left under `~/tehas/plugins/<name>/` that the
//! gate reads (docs/specs/2026-11-21-plugins.md, "Runs"), and what
//! `tehas plugin` reads of the state store's `plugin_runs`.
//!
//! - `view/`: the last good refresh's files, with `view/_tehas/commit` the
//!   plugin's commit it ran at and `view/_tehas/version` the digest of its
//!   files.
//! - `hooks/<pr>.verdict.json`: a hook's end, its verdict read.

use super::prepare;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tehas_core::grammar::commit_id;

/// `view/`: the files of the last good refresh, which the gate serves.
pub fn view(home: &Path, name: &str) -> PathBuf {
    prepare::dir(home, name).join("view")
}

/// `_tehas/commit` in a view: the plugin's commit the refresh that made it
/// ran at, put in with the view's rename. The gate serves no path of `/_`.
pub fn view_commit(view: &Path) -> PathBuf {
    view.join("_tehas").join("commit")
}

/// `_tehas/version` in a view: [`digest`] of its files, put in with the
/// view's rename.
fn view_version_file(view: &Path) -> PathBuf {
    view.join("_tehas").join("version")
}

/// The hex digits of a view's version.
const VERSION_LEN: usize = 16;

/// The most entries and bytes of a refresh's out, as the tar reader takes
/// it (docs/specs/2026-11-21-plugins-security.md).
const MADE_ENTRIES: usize = 5000;
const MADE_BYTES: u64 = 256 << 20;

/// The version of the files of the view at `view` the gate serves, every
/// regular file whose first segment does not start with `_`: the sha256 of
/// one line `<path> NUL <sha256 of its bytes> LF` for each, sorted by the
/// bytes of its path, `/` between segments, its first [`VERSION_LEN`]
/// lower-case hex digits. A link is not served, so not counted. More than
/// [`MADE_ENTRIES`] entries or [`MADE_BYTES`] bytes is an error, and so is
/// a file of another name too, whose bytes could change after, or any
/// other kind of entry. No file is opened through a link or left waiting.
fn digest(view: &Path) -> std::io::Result<String> {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let (mut entries, mut left) = (0, MADE_BYTES);
    let mut files = Vec::new();
    let mut todo = vec![(view.to_path_buf(), Vec::new())];
    while let Some((dir, rel)) = todo.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            entries += 1;
            if entries > MADE_ENTRIES {
                return Err(std::io::Error::other(format!(
                    "the view has more than {MADE_ENTRIES} entries"
                )));
            }
            let name = entry.file_name();
            let name = name.as_encoded_bytes();
            if rel.is_empty() && name.starts_with(b"_") {
                continue;
            }
            let mut path = rel.clone();
            if !path.is_empty() {
                path.push(b'/');
            }
            path.extend_from_slice(name);
            let kind = entry.file_type()?;
            let refused = |why: &str| {
                let shown = String::from_utf8_lossy(&path).into_owned();
                std::io::Error::other(format!("{shown} {why}"))
            };
            if kind.is_dir() {
                todo.push((entry.path(), path));
            } else if kind.is_file() {
                let too_big = || {
                    std::io::Error::other(format!(
                        "the view has more than {} MiB",
                        MADE_BYTES >> 20
                    ))
                };
                let file = std::fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                    .open(entry.path())?;
                let meta = file.metadata()?;
                if !meta.is_file() {
                    return Err(refused("is not a file"));
                }
                if meta.nlink() > 1 {
                    return Err(refused("has another name"));
                }
                if meta.len() > left {
                    return Err(too_big());
                }
                let mut sum = Sha256::new();
                let read = std::io::copy(&mut file.take(left + 1), &mut sum)?;
                left = left.checked_sub(read).ok_or_else(too_big)?;
                let hex = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
                files.push((path, hex));
            } else if !kind.is_symlink() {
                return Err(refused("is not a file or a directory"));
            }
        }
    }
    Ok(digest_of(files))
}

/// [`digest`] of the files' paths and the sha256 of each one's bytes.
fn digest_of(mut files: Vec<(Vec<u8>, String)>) -> String {
    use sha2::{Digest, Sha256};
    files.sort();
    let mut sum = Sha256::new();
    for (path, hex) in &files {
        sum.update(path);
        sum.update([0]);
        sum.update(hex.as_bytes());
        sum.update(b"\n");
    }
    let hex: String = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    hex[..VERSION_LEN].to_string()
}

/// The refresh's last step: writes `_tehas/commit` and `_tehas/version`
/// into `made`, the new view, and renames it to `view/` in place of the
/// one before. `made` is beside `view/`, on the same file system. Returns
/// the version. `made` is the plugin's out: a `_tehas` that is not a
/// directory, a stamp already in it, a made over the tar reader's limits,
/// a file of more than one name or an entry of another kind is refused
/// before anything is written.
pub fn put_view(home: &Path, name: &str, made: &Path, commit: &str) -> std::io::Result<String> {
    let own = made.join("_tehas");
    let there = match std::fs::symlink_metadata(&own) {
        Ok(m) if !m.is_dir() => return Err(std::io::Error::other("_tehas is not a directory")),
        Ok(_) => true,
        Err(_) => false,
    };
    for stamp in [view_commit(made), view_version_file(made)] {
        if there && std::fs::symlink_metadata(&stamp).is_ok() {
            return Err(std::io::Error::other(format!(
                "{} is already in the view",
                stamp.strip_prefix(made).unwrap_or(&stamp).display()
            )));
        }
    }
    let version = digest(made)?;
    if !there {
        std::fs::create_dir(&own)?;
    }
    let stamp = |at: PathBuf, text: String| {
        use std::io::Write;
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(at)?
            .write_all(text.as_bytes())
    };
    stamp(view_commit(made), format!("{commit}\n"))?;
    stamp(view_version_file(made), format!("{version}\n"))?;
    let view = view(home, name);
    if std::fs::symlink_metadata(&view).is_ok() {
        let old = view.with_file_name("view.old");
        if std::fs::symlink_metadata(&old).is_ok() {
            std::fs::remove_dir_all(&old)?;
        }
        std::fs::rename(&view, &old)?;
        std::fs::rename(made, &view)?;
        std::fs::remove_dir_all(&old)?;
    } else {
        std::fs::rename(made, &view)?;
    }
    Ok(version)
}

/// At most 64 bytes of the regular file at `at`; a link, a directory or
/// any other kind reads as none.
fn stamp_text(at: &Path) -> Option<String> {
    use std::io::Read;
    use std::os::unix::fs::OpenOptionsExt;
    if !std::fs::symlink_metadata(at).ok()?.is_file() {
        return None;
    }
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(at)
        .ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    file.take(64).read_to_string(&mut text).ok()?;
    Some(text)
}

/// The version `view/` says, if it says one.
pub fn view_version(home: &Path, name: &str) -> Option<String> {
    let text = stamp_text(&view_version_file(&view(home, name)))?;
    let v = text.trim_end_matches('\n');
    let hex = v.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    (v.len() == VERSION_LEN && hex).then(|| v.to_string())
}

/// The commit `view/` was made at, if it says one.
pub fn view_made_at(home: &Path, name: &str) -> Option<String> {
    let text = stamp_text(&view_commit(&view(home, name)))?;
    let c = text.trim();
    commit_id(c).then(|| c.to_string())
}

/// After `tehas update` read the plugin at `pin`: a view not made at the
/// pin goes. `was` is the commit of the state before.
pub fn forget_view(home: &Path, name: &str, was: Option<&str>, pin: &str) -> std::io::Result<bool> {
    let view = view(home, name);
    let there = std::fs::symlink_metadata(&view).is_ok();
    let stale = was != Some(pin) || (there && view_made_at(home, name).as_deref() != Some(pin));
    if !stale || !there {
        return Ok(false);
    }
    std::fs::remove_dir_all(&view)?;
    Ok(true)
}

/// The end of the hook on `pr`, which the gate's page of it reads.
pub fn verdict(home: &Path, name: &str, pr: u64) -> PathBuf {
    prepare::dir(home, name)
        .join("hooks")
        .join(format!("{pr}.verdict.json"))
}

/// The newest run of `runs` (the store's `plugin-runs --no-calls`, newest
/// first) and the tokens of the runs that started at or after `since`.
pub fn last_and_today(runs: &[Value], since: i64) -> (Option<Value>, u64) {
    let last = runs.first().map(|r| {
        json!({
            "kind": r["kind"],
            "trigger": r["trigger"],
            "start": r["start"],
            "end": r["end"],
            "result": r["result"],
            "tokens": r["tokens"],
        })
    });
    let today = runs
        .iter()
        .filter(|r| r["start"].as_i64().is_some_and(|s| s >= since))
        .filter_map(|r| r["tokens"].as_u64())
        .sum();
    (last, today)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_run_and_the_tokens_of_today() {
        let runs = [
            json!({"kind": "refresh", "trigger": "timer", "start": 200, "end": 260, "result": "done", "tokens": 30, "by": "timer"}),
            json!({"kind": "hook", "trigger": "cycle", "start": 150, "end": null, "result": null, "tokens": 5}),
            json!({"kind": "refresh", "trigger": "host", "start": 50, "end": 60, "result": "failed", "tokens": 100}),
        ];
        let (last, today) = last_and_today(&runs, 100);
        assert_eq!(
            last,
            Some(
                json!({"kind": "refresh", "trigger": "timer", "start": 200, "end": 260, "result": "done", "tokens": 30})
            )
        );
        assert_eq!(today, 35);
        assert_eq!(last_and_today(&[], 0), (None, 0));
    }

    fn write(dir: &Path, files: &[(&str, &[u8])]) {
        for (path, bytes) in files {
            let at = dir.join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, bytes).unwrap();
        }
    }

    #[test]
    fn the_digest_is_of_every_served_path_and_its_bytes() {
        let t = tehas_core::testdir::TestDir::new("runs-digest");
        let files: [(&str, &[u8]); 4] = [
            ("index.html", b"<p>map</p>"),
            ("map/app.js", b"console.log(1)"),
            ("map/a b.css", b"p{}"),
            ("img/x.png", &[0, 255, 1]),
        ];
        let (a, b) = (t.join("a"), t.join("b"));
        write(&a, &files);
        let mut back = files;
        back.reverse();
        write(&b, &back);
        let v = digest(&a).unwrap();
        assert_eq!(v.len(), 16);
        assert!(
            v.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')),
            "{v}"
        );
        assert_eq!(digest(&a).unwrap(), v);
        assert_eq!(digest(&b).unwrap(), v);
        // The order the files are listed in does not count.
        let mut lines = vec![
            (b"b".to_vec(), "2".to_string()),
            (b"a".to_vec(), "1".to_string()),
        ];
        let one = digest_of(lines.clone());
        lines.reverse();
        assert_eq!(digest_of(lines), one);
        // What the gate does not serve does not count.
        write(&a, &[("_tehas/commit", b"c\n"), ("_kit/island.js", b"i()")]);
        assert_eq!(digest(&a).unwrap(), v);
        // Any byte does, and any path.
        write(&a, &[("map/app.js", b"console.log(2)")]);
        assert_ne!(digest(&a).unwrap(), v);
        write(&a, &[("map/app.js", b"console.log(1)")]);
        assert_eq!(digest(&a).unwrap(), v);
        std::fs::rename(a.join("map/app.js"), a.join("map/app2.js")).unwrap();
        assert_ne!(digest(&a).unwrap(), v);
        std::fs::rename(a.join("map/app2.js"), a.join("app.js")).unwrap();
        assert_ne!(digest(&a).unwrap(), v);
        // An empty file is a file.
        write(&b, &[("empty", b"")]);
        assert_ne!(digest(&b).unwrap(), v);
    }

    #[test]
    fn a_view_is_put_in_place_with_its_commit_and_version() {
        let home = tehas_core::testdir::TestDir::new("runs-put");
        let made = prepare::dir(&home, "floorplan").join("view.made");
        write(&made, &[("index.html", b"<p>1</p>")]);
        let v1 = put_view(&home, "floorplan", &made, "c1").unwrap();
        assert!(!made.exists());
        assert_eq!(
            view_version(&home, "floorplan").as_deref(),
            Some(v1.as_str())
        );
        assert_eq!(digest(&view(&home, "floorplan")).unwrap(), v1);
        let commit = std::fs::read_to_string(view_commit(&view(&home, "floorplan"))).unwrap();
        assert_eq!(commit, "c1\n");
        write(&made, &[("index.html", b"<p>2</p>")]);
        let v2 = put_view(&home, "floorplan", &made, "c1").unwrap();
        assert_ne!(v1, v2);
        assert_eq!(
            view_version(&home, "floorplan").as_deref(),
            Some(v2.as_str())
        );
        let read = std::fs::read(view(&home, "floorplan").join("index.html")).unwrap();
        assert_eq!(read, b"<p>2</p>");
        // A version that does not read as one is none.
        std::fs::write(view(&home, "floorplan").join("_tehas/version"), "ABC\n").unwrap();
        assert_eq!(view_version(&home, "floorplan"), None);
        std::fs::remove_file(view(&home, "floorplan").join("_tehas/version")).unwrap();
        assert_eq!(view_version(&home, "floorplan"), None);
    }

    /// A home with a view of `<p>1</p>` in place and a file outside it.
    fn home_with_view(name: &str) -> (tehas_core::testdir::TestDir, PathBuf, PathBuf, String) {
        let home = tehas_core::testdir::TestDir::new(name);
        let made = prepare::dir(&home, "floorplan").join("view.made");
        write(&made, &[("index.html", b"<p>1</p>")]);
        let v1 = put_view(&home, "floorplan", &made, "c1").unwrap();
        let outside = home.join("victim.txt");
        std::fs::write(&outside, "precious\n").unwrap();
        write(&made, &[("index.html", b"<p>2</p>")]);
        (home, made, outside, v1)
    }

    fn view_unchanged(home: &Path, v1: &str) {
        let read = std::fs::read(view(home, "floorplan").join("index.html")).unwrap();
        assert_eq!(read, b"<p>1</p>");
        assert_eq!(view_version(home, "floorplan").as_deref(), Some(v1));
    }

    #[test]
    fn a_stamp_already_in_made_is_refused_and_nothing_is_written() {
        for leaf in ["version", "commit"] {
            let (home, made, outside, v1) = home_with_view(&format!("runs-link-{leaf}"));
            std::fs::create_dir_all(made.join("_tehas")).unwrap();
            std::os::unix::fs::symlink(&outside, made.join("_tehas").join(leaf)).unwrap();
            let e = put_view(&home, "floorplan", &made, "c2").unwrap_err();
            assert!(e.to_string().contains(leaf), "{e}");
            assert_eq!(std::fs::read_to_string(&outside).unwrap(), "precious\n");
            view_unchanged(&home, &v1);
        }
        let (home, made, _, v1) = home_with_view("runs-plain-version");
        write(&made, &[("_tehas/version", b"0123456789abcdef\n")]);
        let e = put_view(&home, "floorplan", &made, "c2").unwrap_err();
        assert!(e.to_string().contains("version"), "{e}");
        view_unchanged(&home, &v1);
    }

    #[test]
    fn a_made_over_the_tar_reader_s_limits_is_refused() {
        let (home, made, _, v1) = home_with_view("runs-cap-entries");
        for i in 1..MADE_ENTRIES {
            std::fs::write(made.join(format!("f{i}")), "").unwrap();
        }
        assert_eq!(digest(&made).map(|v| v.len()).ok(), Some(VERSION_LEN));
        std::fs::write(made.join("one-more"), "").unwrap();
        let e = put_view(&home, "floorplan", &made, "c2").unwrap_err();
        assert!(e.to_string().contains("entries"), "{e}");
        assert!(!made.join("_tehas").exists());
        view_unchanged(&home, &v1);
        let (home, made, _, v1) = home_with_view("runs-cap-bytes");
        let big = std::fs::File::create(made.join("big.bin")).unwrap();
        big.set_len(MADE_BYTES).unwrap();
        let e = put_view(&home, "floorplan", &made, "c2").unwrap_err();
        assert!(e.to_string().contains("MiB"), "{e}");
        assert!(!made.join("_tehas").exists());
        view_unchanged(&home, &v1);
    }

    #[test]
    fn a_hard_linked_file_in_made_is_refused_naming_it() {
        let (home, made, outside, v1) = home_with_view("runs-hard-link");
        std::fs::create_dir_all(made.join("map")).unwrap();
        std::fs::hard_link(&outside, made.join("map/app.js")).unwrap();
        let e = put_view(&home, "floorplan", &made, "c2").unwrap_err();
        assert!(e.to_string().contains("map/app.js"), "{e}");
        assert!(!made.join("_tehas").exists());
        view_unchanged(&home, &v1);
    }

    #[test]
    fn a_fifo_in_made_is_refused_and_not_waited_on() {
        let (home, made, _, v1) = home_with_view("runs-fifo");
        let pipe = made.join("pipe");
        let made_it = std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap();
        assert!(made_it.success());
        let (tx, rx) = std::sync::mpsc::channel();
        let at = home.to_path_buf();
        let from = made.clone();
        std::thread::spawn(move || {
            let _ = tx.send(put_view(&at, "floorplan", &from, "c2").map_err(|e| e.to_string()));
        });
        let got = rx.recv_timeout(std::time::Duration::from_secs(10));
        let e = got.expect("put_view waited on a fifo").unwrap_err();
        assert!(e.contains("pipe"), "{e}");
        view_unchanged(&home, &v1);
    }

    #[test]
    fn a_stamp_that_is_not_a_regular_file_reads_as_none() {
        let (home, _, outside, _) = home_with_view("runs-read-link");
        let stamps = view(&home, "floorplan").join("_tehas");
        std::fs::write(&outside, "fedcba9876543210\n").unwrap();
        std::fs::remove_file(stamps.join("version")).unwrap();
        std::os::unix::fs::symlink(&outside, stamps.join("version")).unwrap();
        assert_eq!(view_version(&home, "floorplan"), None);
        std::fs::remove_file(stamps.join("version")).unwrap();
        std::fs::create_dir(stamps.join("version")).unwrap();
        assert_eq!(view_version(&home, "floorplan"), None);
        let c = "0123456789012345678901234567890123456789";
        std::fs::write(&outside, format!("{c}\n")).unwrap();
        std::fs::remove_file(stamps.join("commit")).unwrap();
        std::os::unix::fs::symlink(&outside, stamps.join("commit")).unwrap();
        assert_eq!(view_made_at(&home, "floorplan"), None);
        std::fs::remove_file(stamps.join("commit")).unwrap();
        std::fs::write(stamps.join("commit"), format!("{c}\n")).unwrap();
        assert_eq!(view_made_at(&home, "floorplan").as_deref(), Some(c));
    }
}
