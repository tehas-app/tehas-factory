//! The same link-refusal table as the no-follow laws, run with the
//! fallback walk forced on: every open then goes one part at a time
//! through the walk of `open_dirs`, where `openat2` is what the normal
//! path leans on. The force is a switch of the whole process, so this
//! table stands in a test binary of its own: a law of another file must
//! never answer while the walk is forced, and none may race the switch.

#[path = "it/links/mod.rs"]
mod links;

use std::fs;

use links::{ask, refuse_a_link_at, World, OUTSIDE};
use tehas_operator::Files;
use tehas_plugin_api::bindings::tehas::plugin::types::Error;
use tehas_plugin_api::port::Fs;

/// The same table with openat2 forced off: the walk one part at a time
/// refuses what the open refuses.
#[test]
fn the_fallback_walk_refuses_what_openat2_refuses() {
    walk_on(|| {
        for step in ["a", "a/b", "a/b/c.txt"] {
            refuse_a_link_at(step);
        }
    });
}

/// A mount between the parts crosses onto another mount: openat2
/// refuses it with `NO_XDEV` and the fallback walk must refuse it too,
/// judged by the mount id check. Making a mount without privilege is
/// what the host may refuse: when it does, the law says so and the
/// walk's own mount id check stands its unit law in `src`.
#[test]
fn a_mount_between_the_parts_is_refused_by_the_walk_too() {
    let world = World::new();
    let from = world.keep.path().join("elsewhere");
    fs::create_dir_all(&from).expect("the other side");
    fs::write(from.join("c.txt"), OUTSIDE).expect("a file on the other side");
    let at = world.out().join("a/b/mnt");
    fs::create_dir_all(&at).expect("the mount point");
    if let Err(e) = rustix::mount::mount_bind(from.as_os_str(), at.as_os_str()) {
        eprintln!(
            "skipped: the host refused an unprivileged mount ({e}); \
             the walk's mount check stands its unit law in src"
        );
        return;
    }
    let walked = walk_on(|| {
        let mut files = world.files();
        files.read(&ask("/out/a/b/mnt/c.txt"))
    });
    let _ = rustix::mount::unmount(at.as_os_str(), rustix::mount::UnmountFlags::DETACH);
    match walked {
        Ok(bytes) => panic!(
            "the walk crossed a mount and answered {} bytes",
            bytes.len()
        ),
        Err(Error::Missing(_)) | Err(Error::Refused(_)) => {}
        Err(why) => panic!("the walk answered the mount crossing otherwise: {why:?}"),
    }
}

/// A file bind mounted over the last part of a written path: openat2
/// refuses the crossing with NO_XDEV and the forced walk refuses it by
/// mount identity, so the write never reaches the file outside. It
/// answers the refusal a read of the same path answers. Making the
/// mount without privilege is what the host may refuse: when it does,
/// the law says so.
#[test]
fn a_bind_mount_over_a_written_last_part_is_refused_by_the_write_too() {
    let world = World::new();
    let from = world.keep.path().join("write-side");
    fs::write(&from, OUTSIDE).expect("a file on the other side");
    let at = world.out().join("a/b/w");
    fs::write(&at, b"the real file").expect("the file the mount covers");
    if let Err(e) = rustix::mount::mount_bind(from.as_os_str(), at.as_os_str()) {
        eprintln!(
            "skipped: the host refused an unprivileged mount ({e}); \
             the write's mount check stands with the walk's laws in src"
        );
        return;
    }
    let mut files = world.files();
    let read = files.read(&ask("/out/a/b/w"));
    let plain = files.write(&ask("/out/a/b/w"), b"probe".to_vec());
    let forced = walk_on(|| {
        let mut files = world.files();
        files.write(&ask("/out/a/b/w"), b"probe".to_vec())
    });
    let _ = rustix::mount::unmount(at.as_os_str(), rustix::mount::UnmountFlags::DETACH);
    for (mode, answer) in [("openat2", plain), ("the walk", forced)] {
        match answer {
            Ok(()) => {
                panic!("the write crossed a mount under {mode} and overwrote the file outside")
            }
            Err(Error::Missing(_)) => {}
            Err(why) => {
                panic!("the write answered the mount crossing under {mode} otherwise: {why:?}")
            }
        }
    }
    assert!(
        matches!(read, Err(Error::Missing(_))),
        "the write did not answer the crossing as a read of the path does: read {read:?}"
    );
    assert_eq!(
        fs::read(&from).expect("the file outside stands"),
        OUTSIDE,
        "a write came through the mount"
    );
}

/// A directory bind mounted midway of a written path: the write refuses
/// at the mount as the read does, in both modes, and makes nothing
/// outside. Making the mount without privilege is what the host may
/// refuse: when it does, the law says so.
#[test]
fn a_bind_mount_behind_a_written_middle_part_is_refused_by_the_write_too() {
    let world = World::new();
    let from = world.keep.path().join("write-under");
    fs::create_dir_all(&from).expect("the other side");
    let at = world.out().join("a/m");
    fs::create_dir_all(&at).expect("the mount point");
    if let Err(e) = rustix::mount::mount_bind(from.as_os_str(), at.as_os_str()) {
        eprintln!(
            "skipped: the host refused an unprivileged mount ({e}); \
             the write's mount check stands with the walk's laws in src"
        );
        return;
    }
    let plain = world
        .files()
        .write(&ask("/out/a/m/new.txt"), b"probe".to_vec());
    let forced = walk_on(|| {
        let mut files = world.files();
        files.write(&ask("/out/a/m/new.txt"), b"probe".to_vec())
    });
    let _ = rustix::mount::unmount(at.as_os_str(), rustix::mount::UnmountFlags::DETACH);
    for (mode, answer) in [("openat2", plain), ("the walk", forced)] {
        match answer {
            Ok(()) => panic!("the write crossed a mount under {mode} and made a file outside"),
            Err(Error::Missing(_)) => {}
            Err(why) => {
                panic!("the write answered the mount crossing under {mode} otherwise: {why:?}")
            }
        }
    }
    assert!(
        !from.join("new.txt").exists(),
        "a write made a file on another mount"
    );
}

/// A mount that stands elsewhere in the run's directories is not on the
/// way of the write: the path reads as it did, so the answer is not
/// that the file is missing. The count of the set cannot enter the
/// mount and fails closed, which is a fault of the host's side. Making
/// the mount without privilege is what the host may refuse: when it
/// does, the law says so.
#[test]
fn a_write_beside_a_bind_mount_says_that_the_count_failed() {
    let world = World::new();
    let from = world.keep.path().join("beside");
    fs::create_dir_all(&from).expect("the other side");
    let at = world.out().join("a/m");
    fs::create_dir_all(&at).expect("the mount point");
    if let Err(e) = rustix::mount::mount_bind(from.as_os_str(), at.as_os_str()) {
        eprintln!("skipped: the host refused an unprivileged mount ({e})");
        return;
    }
    let plain = world
        .files()
        .write(&ask("/out/a/b/new.txt"), b"probe".to_vec());
    let forced = walk_on(|| {
        let mut files = world.files();
        files.write(&ask("/out/a/b/new.txt"), b"probe".to_vec())
    });
    let _ = rustix::mount::unmount(at.as_os_str(), rustix::mount::UnmountFlags::DETACH);
    for (mode, answer) in [("openat2", plain), ("the walk", forced)] {
        assert!(
            matches!(&answer, Err(Error::Unavailable(why)) if why.contains("could not count")),
            "a write beside a mount answered otherwise under {mode}: {answer:?}"
        );
    }
    assert!(
        !world.out().join("a/b/new.txt").exists(),
        "a refused write left its file"
    );
}

/// A bind mounted entry answers a stat as it answers a read: by
/// refusal, in both modes. The open of the handle is what judges; the
/// name is not looked up again to answer what stands across a mount
/// the open would not cross. Making the mount without privilege is
/// what the host may refuse: when it does, the law says so.
#[test]
fn a_bind_mounted_entry_is_refused_by_stat_too() {
    let world = World::new();
    let from_dir = world.keep.path().join("stat-side");
    fs::create_dir_all(&from_dir).expect("the other side");
    fs::write(from_dir.join("in"), OUTSIDE).expect("a file on the other side");
    let at_dir = world.out().join("a/b/mnt");
    fs::create_dir_all(&at_dir).expect("the mount point");
    if let Err(e) = rustix::mount::mount_bind(from_dir.as_os_str(), at_dir.as_os_str()) {
        eprintln!(
            "skipped: the host refused an unprivileged mount ({e}); \
             the stat's mount rule stands with the walk's laws in src"
        );
        return;
    }
    let from_file = world.keep.path().join("stat-file");
    fs::write(&from_file, OUTSIDE).expect("a file for the last-part mount");
    let at_file = world.out().join("a/b/s");
    fs::write(&at_file, b"the real file").expect("the file the mount covers");
    if let Err(e) = rustix::mount::mount_bind(from_file.as_os_str(), at_file.as_os_str()) {
        let _ = rustix::mount::unmount(at_dir.as_os_str(), rustix::mount::UnmountFlags::DETACH);
        eprintln!(
            "skipped: the host refused an unprivileged mount ({e}); \
             the stat's mount rule stands with the walk's laws in src"
        );
        return;
    }
    let mut files = world.files();
    let plain = (
        files.stat(&ask("/out/a/b/mnt")),
        files.stat(&ask("/out/a/b/s")),
    );
    let forced = walk_on(|| {
        let mut files = world.files();
        (
            files.stat(&ask("/out/a/b/mnt")),
            files.stat(&ask("/out/a/b/s")),
        )
    });
    let _ = rustix::mount::unmount(at_dir.as_os_str(), rustix::mount::UnmountFlags::DETACH);
    let _ = rustix::mount::unmount(at_file.as_os_str(), rustix::mount::UnmountFlags::DETACH);
    for (mode, answers) in [("openat2", plain), ("the walk", forced)] {
        for (name, answer) in [("/out/a/b/mnt", answers.0), ("/out/a/b/s", answers.1)] {
            match answer {
                Ok(stat) => {
                    panic!("a stat answered the mounted entry {name} under {mode}: {stat:?}")
                }
                Err(Error::Missing(_)) | Err(Error::Refused(_)) => {}
                Err(why) => {
                    panic!("the stat of {name} answered the mount otherwise under {mode}: {why:?}")
                }
            }
        }
    }
}

/// The laws that force the walk answer one at a time: the switch is one
/// for the whole process, so each law holds this lock across its whole
/// call and none answers while another has the walk forced.
static WALK_SWITCH: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A file bind mounted over the last part of a walked path: openat2
/// refuses the crossing with NO_XDEV, and the last open of the forced
/// walk must refuse it too, judged by mount identity like every step
/// before it. Making the mount without privilege is what the host may
/// refuse: when it does, the law says so.
#[test]
fn a_bind_mount_over_the_last_part_is_refused_by_the_walk_too() {
    let world = World::new();
    let from = world.keep.path().join("last-side");
    fs::write(&from, OUTSIDE).expect("a file on the other side");
    let at = world.out().join("a/b/f");
    fs::write(&at, b"the real file").expect("the file the mount covers");
    if let Err(e) = rustix::mount::mount_bind(from.as_os_str(), at.as_os_str()) {
        eprintln!(
            "skipped: the host refused an unprivileged mount ({e}); \
             the walk's mount check stands its unit law in src"
        );
        return;
    }
    let walked = walk_on(|| {
        let mut files = world.files();
        files.read(&ask("/out/a/b/f"))
    });
    let _ = rustix::mount::unmount(at.as_os_str(), rustix::mount::UnmountFlags::DETACH);
    match walked {
        Ok(bytes) => panic!(
            "the walk crossed a mount at the last part and answered {} bytes",
            bytes.len()
        ),
        Err(Error::Missing(_)) | Err(Error::Refused(_)) => {}
        Err(why) => panic!("the walk answered the last-part mount otherwise: {why:?}"),
    }
}

/// The walk forced on for one call, alone in the process.
fn walk_on<T>(f: impl FnOnce() -> T) -> T {
    let _alone = WALK_SWITCH
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    struct WalkOn;
    impl Drop for WalkOn {
        fn drop(&mut self) {
            Files::force_fallback_walk(false);
        }
    }
    Files::force_fallback_walk(true);
    let _walk = WalkOn;
    f()
}
