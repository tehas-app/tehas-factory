//! The table of refused links, and the run it is asked of. The no-follow laws
//! ask it as a host opens files, and the walk laws with the fallback walk
//! forced on, each in a test program of its own.

use std::fs;
use std::os::unix::fs as unix_fs;
use std::path::PathBuf;

use tehas_operator::{Files, Roots};
use tehas_plugin_api::bindings::tehas::plugin::fs::Kind;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::budget::Budget;
use tehas_plugin_api::grant::{Grants, RunPath};
use tehas_plugin_api::port::Fs;

/// The bytes that mark the sentinel and what stands in for the real
/// entries: no answer of the port may carry them.
pub const OUTSIDE: &[u8] = b"OUTSIDE_SENTINEL";

/// A `World` the port answers from: the run's `/out` tree at
/// `a/b/c.txt`, the given issue `12`, and outside every root a sentinel
/// file and a sentinel directory with a file of its own.
pub struct World {
    pub keep: tempfile::TempDir,
    roots: Roots,
}

impl World {
    pub fn new() -> World {
        let keep = tempfile::tempdir().expect("a place for the run and what stands beside it");
        let at = |name: &str| keep.path().join(name);
        fs::write(at("sentinel"), OUTSIDE).expect("the sentinel file");
        fs::create_dir_all(at("linked")).expect("the sentinel directory");
        fs::write(at("linked").join("c.txt"), OUTSIDE).expect("a file in the sentinel directory");
        let out = at("once/out");
        fs::create_dir_all(out.join("a/b")).expect("the run's tree");
        fs::write(out.join("a/b/c.txt"), b"the file").expect("the real file");
        fs::write(out.join("a/b/plain"), b"plain").expect("a plain file");
        let given = at("given");
        fs::create_dir_all(given.join("12")).expect("the given issue");
        let roots = Roots {
            given: Some(given),
            ..Roots::new(out)
        };
        World { keep, roots }
    }

    pub fn files(&self) -> Files {
        Files::new(self.roots.clone(), Budget::new(&Grants::default()))
    }

    pub fn out(&self) -> PathBuf {
        self.roots.out.clone()
    }

    pub fn sentinel(&self) -> PathBuf {
        self.keep.path().join("sentinel")
    }

    pub fn linked(&self) -> PathBuf {
        self.keep.path().join("linked")
    }
}

/// One run path, parsed for the laws.
pub fn ask(text: &str) -> RunPath {
    RunPath::parse(text).expect("a run path")
}

/// A link at `step` of `a/b/c.txt` under `/out`: at a directory step it
/// points at the sentinel directory, at the last step at the sentinel
/// file. Every call of the port answers on the path; none comes through
/// the link, and the sentinel and its directory come through untouched.
pub fn refuse_a_link_at(step: &str) {
    let deep = step != "a/b/c.txt";
    let world = World::new();
    let at = world.out().join(step);
    if deep {
        fs::remove_dir_all(&at).expect("the step is free for the link");
        unix_fs::symlink(world.linked(), &at).expect("the link at the step");
    } else {
        fs::remove_file(&at).expect("the step is free for the link");
        unix_fs::symlink(world.sentinel(), &at).expect("the link at the step");
    }
    let mut files = world.files();
    let read = files.read(&ask("/out/a/b/c.txt"));
    let stat = files.stat(&ask("/out/a/b/c.txt"));
    let listed = files.list(&ask("/out/a"), true);
    let written = files.write(&ask("/out/a/b/c.txt"), b"probe".to_vec());
    let removed = files.remove(&ask("/out/a/b/c.txt"));
    let text = format!("{read:?} {stat:?} {listed:?} {written:?} {removed:?}");
    assert!(
        !text.contains("OUTSIDE"),
        "a call came through the link at {step}: {text}"
    );
    assert!(
        read.is_err(),
        "a read answered through the link at {step}: {read:?}"
    );
    assert!(
        written.is_err(),
        "a write landed through the link at {step}: {written:?}"
    );
    if deep {
        // A link on the way is not a directory on the way either: no
        // call answers as what stands behind the link.
        assert!(
            stat.is_err(),
            "a stat answered through the link at {step}: {stat:?}"
        );
        assert!(
            removed.is_err(),
            "a remove came through the link at {step}: {removed:?}"
        );
        if let Ok(entries) = &listed {
            for entry in entries {
                assert!(
                    !entry.path.starts_with("/out/a/b/"),
                    "a listing entered through the link at {step}: {}",
                    entry.path
                );
                assert!(
                    step == "a/b",
                    "a listing entered the link at {step}: {}",
                    entry.path
                );
            }
        }
    } else {
        // The link at the last step answers as the link it is, and the
        // remove that takes the link takes the link alone.
        match &stat {
            Ok(stat) => assert_eq!(
                stat.kind,
                Kind::Other,
                "the link was not named a link: {stat:?}"
            ),
            Err(why) => assert!(
                matches!(why, Error::Missing(_) | Error::Refused(_)),
                "the link's stat: {stat:?}"
            ),
        }
    }
    assert_eq!(
        fs::read(world.sentinel()).expect("the sentinel file stays"),
        OUTSIDE,
        "a call wrote through the link at {step}"
    );
    let mut left: Vec<String> = fs::read_dir(world.linked())
        .expect("the sentinel directory stays")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    left.sort();
    assert_eq!(
        left,
        ["c.txt"],
        "a call left or took something beyond the link at {step}"
    );
    assert_eq!(
        fs::read(world.linked().join("c.txt")).expect("the sentinel file in it"),
        OUTSIDE,
        "a call wrote through the link at {step}"
    );
}
