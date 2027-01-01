//! The operator: it runs every plugin on wasmtime, under limits
//! (docs/specs/2026-11-25-plugins-2.0.0-operator.md, parts 1 and 1.4).
//!
//! - `limits`: a run's memory, time and fuel, and the cause a run is
//!   trapped for.
//! - `deadline`: the deadline of a host call (H2), which epoch and fuel do
//!   not reach, and the cap on a run's calls left running past it.
//! - `imports`: every host function of the world, each linked under its
//!   deadline and run through it.
//! - `files`: the run's real files, answered from the narrow view core
//!   prepared and the run's own directories.
//! - `lines`: the run's log lines, held to the caps of part 1.4.
//! - `module`: the module engine of part 1.1: the `wasm` and `run` rows,
//!   which answer only the modules the ask carried, each an instance of
//!   the run's own store, and part 1.1's audit of a module's bytes.
//! - `channel`: the run's `git` and `model` ports, its channel to core:
//!   one request frame out and its answer back for each call, in the
//!   codec of `tehas_core::plugin::channel`.
//! - `hostfns`: the `fs`, `log`, `git` and `model` host functions, each
//!   linked through `imports` over the ports of `tehas_plugin_api`.
//! - `slots`: the cap on runs at once.
//! - `run`: the operator itself, one store and one instance for each run,
//!   and the exports a run's body calls.
//! - `rundirs`: each run's own directories under the operator's directory,
//!   made new at 0700 for the run and taken away by handle when the run
//!   ends, and the kept directory one plugin's runs share between them.
//! - `cases`: the runner of a plugin's tests on the world `plugin-test`
//!   and the fakes, which the program's `test` (src/main.rs) runs for
//!   `tehas plugin test`.
//! - `vet`: the vetting of part 3 the program's `vet` answers for
//!   `tehas plugin check` and `tehas plugin review`: the parse through
//!   the engine every JavaScript of a plugin is loaded into, and part
//!   1.1's audit of each module.
//! - `service`: the door every ask of a run passes: the peer check, the
//!   cap at the door, the keyed ask, and the run through `run` with the
//!   `wasm` and `run` rows of `module`. The program's `service` command
//!   answers it on the socket systemd hands.
//! - `ask`: how the chain reads one ask of the operator: the one way its
//!   ending becomes a gate's reading, and the asker's side of the door's
//!   wire.
//!
//! The laws are in `tests/it/limits.rs`, `tests/it/fs_laws.rs`,
//! `tests/it/log_laws.rs`, `tests/it/git_laws.rs` and `tests/it/model_laws.rs`, on
//! WAT components, in `tests/it/vet_laws.rs`, in `tests/it/nofollow_laws.rs`
//! and `tests/it/walk_laws.rs` for the opens that follow no link (the
//! fallback walk stands in a binary of its own, its switch being one of
//! the whole process), in `tests/it/rundir_laws.rs` for the run directories
//! the door places, and in `tests/it/service_laws.rs` and `tests/it/ask_laws.rs`
//! for the door and the gate's reading of one ask.

// The chain names these of core's door from one place; today only the
// crate's own laws name them, and with the testing feature off the
// module stands no code of its own worth a release program's bytes.
#[cfg(any(test, feature = "testing"))]
pub mod ask;
pub mod cases;
mod channel;
mod compile;
mod deadline;
mod engine;
mod files;
#[cfg(any(feature = "fuzzing", test))]
#[doc(hidden)]
pub mod fuzz;
mod hostfns;
mod imports;
mod limits;
mod lines;
pub mod module;
mod run;
pub mod rundirs;
pub mod service;
mod slots;
pub mod vet;
pub mod wasi;

pub use channel::CoreChannel;
pub use deadline::{CALLS, FS_CALL, GIT_CALL, MODEL_CALL};
pub use files::{Files, Roots, RUN_TOTAL, WRITE_CAP};
pub use hostfns::{add_fs, add_git, add_log, add_model};
pub use imports::{Imports, HOST_CALLS};
pub use limits::{Limits, MAX_TIME, MEMORY};
pub use lines::{Lines, LINE_MAX, TOTAL_MAX};
pub use module::{add_run, add_wasm, Entries};
pub use run::{Ended, Exports, Operator, RUNS};
pub use tehas_core::plugin::door::Cause;

use std::os::fd::AsFd;

use rustix::fs::{self as rfs, AtFlags, StatxFlags};

/// What mount an opened descriptor stands on, as every walk of this
/// crate tells a step that stays under its root from one that crosses:
/// the mount id from `statx` where the kernel sets `STATX_MNT_ID`, and
/// the device number where it does not. The walks that hold to this
/// one rule are the opens under a run's roots in `files` and the
/// cleaning of the run directories in `rundirs`: neither enters a
/// directory that stands on another mount, and a kernel that gives no
/// mount id sees only another device.
#[derive(PartialEq, Eq)]
struct Mount {
    /// The kernel's mount id, when it answers one.
    mnt: Option<u64>,
    /// The device the entry stands on.
    dev: u64,
}

/// The mount identity of an open descriptor: `statx` asks for the
/// mount id by handle, and a kernel that sets no `STATX_MNT_ID` in its
/// mask leaves the device number as the only answer.
fn mount_of<Fd: AsFd>(fd: &Fd) -> rustix::io::Result<Mount> {
    let stat = rfs::fstat(fd)?;
    let mnt = match rfs::statx(fd, "", AtFlags::EMPTY_PATH, StatxFlags::MNT_ID) {
        Ok(shown) if shown.stx_mask & StatxFlags::MNT_ID.bits() != 0 => Some(shown.stx_mnt_id),
        _ => None,
    };
    Ok(Mount {
        mnt,
        dev: stat.st_dev,
    })
}

/// The walks' own `NO_XDEV`: a step answering on another mount than
/// the directory it was opened from is a mount the open would cross,
/// which openat2 refuses and every walk that stands in for it must
/// refuse too. With a mount id for both sides it is the id that
/// answers, so a bind mount from the same filesystem is seen; where
/// the kernel gives none, only another device is.
fn stays_on_root(root: &Mount, step: &Mount) -> rustix::io::Result<()> {
    match (root.mnt, step.mnt) {
        (Some(root_mnt), Some(step_mnt)) => {
            if root_mnt != step_mnt {
                return Err(rustix::io::Errno::XDEV);
            }
        }
        _ => {
            if root.dev != step.dev {
                return Err(rustix::io::Errno::XDEV);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The walks' own mount check, on the numbers stubbed: one device
    /// is walked, another is refused by the errno that names a
    /// crossing. (A mount made without privilege is what the host will
    /// not give; the laws of the whole walks with a mount stand in
    /// `walk_laws.rs` and `rundir_laws.rs`, where they say so when the
    /// host refuses to mount, and they run where a user namespace lets
    /// it be made.)
    #[test]
    fn the_walk_refuses_a_step_on_another_device() {
        let root = Mount { mnt: None, dev: 7 };
        assert!(
            stays_on_root(&root, &Mount { mnt: None, dev: 7 }).is_ok(),
            "one device must be walked"
        );
        let err = stays_on_root(&root, &Mount { mnt: None, dev: 9 })
            .expect_err("a mount must not be walked into");
        assert_eq!(
            err,
            rustix::io::Errno::XDEV,
            "the refusal must name the crossing"
        );
    }

    /// Where the kernel answers `STATX_MNT_ID`, the mount id is what
    /// answers: a bind mount from the same filesystem is refused, and
    /// a deeper directory of one mount is walked. Without an id on one
    /// side the device number stands alone again.
    #[test]
    fn the_walk_refuses_a_bind_mount_of_the_same_device() {
        let root = Mount {
            mnt: Some(3),
            dev: 7,
        };
        assert!(
            stays_on_root(
                &root,
                &Mount {
                    mnt: Some(3),
                    dev: 7
                }
            )
            .is_ok(),
            "one mount must be walked"
        );
        let err = stays_on_root(
            &root,
            &Mount {
                mnt: Some(9),
                dev: 7,
            },
        )
        .expect_err("a bind mount of the same device must not be walked into");
        assert_eq!(
            err,
            rustix::io::Errno::XDEV,
            "the refusal must name the crossing"
        );
        // A step whose kernel gives no id is held to the device only.
        assert!(
            stays_on_root(&root, &Mount { mnt: None, dev: 7 }).is_ok(),
            "a step of no mount id on the same device must be walked"
        );
        assert_eq!(
            stays_on_root(&root, &Mount { mnt: None, dev: 9 })
                .expect_err("a step of no mount id on another device must not be walked"),
            rustix::io::Errno::XDEV,
            "the refusal must name the crossing"
        );
    }
}
