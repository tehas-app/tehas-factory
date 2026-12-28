//! forge.sock bound, served and ended: the one place a program that runs a
//! supervisor (the cycle's tehas-cycle) binds the socket in its folder,
//! starts the edge on a thread of its own and ends it. The socket's reads
//! and the calls upstream stay in `crate::edge`.
//!
//! The folder is the container's mount source, made 0700 by the sandbox
//! before the container starts. It is taken on no trust: a link is not
//! followed, and a folder another account owns, or one its group or others
//! may reach, is refused. The socket is bound under a short name in a stage
//! folder beside the folder, never inside it, given 0600 there and only then
//! moved into place: the container never sees the stage, nor a socket with
//! the mode the umask gave it. A socket left by a supervisor that is gone is
//! replaced; one a live supervisor answers, and anything that is not a
//! socket (a link, a file), is refused and left as it stands.

use std::io::{self, ErrorKind};
use std::os::unix::fs::{DirBuilderExt, FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::edge::{self, Edge};

/// The socket's name in its folder.
pub const SOCKET: &str = "forge.sock";

/// The longest path a socket binds at, in bytes: a socket address holds 108,
/// the last a zero.
pub const PATH_MAX: usize = 107;

/// The stage beside the folder, as short as a name can be.
const STAGE: &str = ".fs";

/// How often the end looks whether the accept loop has stopped.
const LOOK: Duration = Duration::from_millis(20);

/// The socket's path in `dir`, where it fits the bound of a socket's
/// address; the one line of why not, where it does not.
pub fn path_in(dir: &Path) -> Result<PathBuf, String> {
    path_of(dir, SOCKET)
}

fn path_of(dir: &Path, name: &str) -> Result<PathBuf, String> {
    let path = dir.join(name);
    let len = path.as_os_str().len();
    if len > PATH_MAX {
        return Err(format!(
            "the path of {name}, {}, is {len} bytes, past the {PATH_MAX} a socket binds at",
            path.display()
        ));
    }
    Ok(path)
}

fn refused(kind: ErrorKind, why: String) -> io::Error {
    io::Error::new(kind, why)
}

/// forge.sock bound in `dir`, 0600, with no group or others on the folder.
///
/// The parent of `dir` must belong to this supervisor alone: the stage has
/// a fixed name there, and one left there is removed, so of two that bind at
/// once under one parent the one can remove the other's. A caller gives the
/// folder `forge` of its session's state. A cycle, a planning turn and a dev
/// session each hold their state by their lock.
pub fn bind(dir: &Path) -> io::Result<UnixListener> {
    bind_as(dir, SOCKET)
}

/// [`bind`] for a socket of another name, by the same rules.
pub fn bind_as(dir: &Path, name: &str) -> io::Result<UnixListener> {
    let path = path_of(dir, name).map_err(|why| refused(ErrorKind::InvalidInput, why))?;
    let meta = std::fs::symlink_metadata(dir)?;
    if !meta.file_type().is_dir() {
        return Err(refused(
            ErrorKind::PermissionDenied,
            format!(
                "{} is not a folder, and a link is not followed",
                dir.display()
            ),
        ));
    }
    let parent = dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let stage = parent.join(STAGE);
    if std::fs::symlink_metadata(&stage).is_ok() {
        // Left by a supervisor that stopped mid bind: a link is removed
        // as a link alone.
        std::fs::remove_dir_all(&stage).or_else(|_| std::fs::remove_file(&stage))?;
    }
    std::fs::DirBuilder::new().mode(0o700).create(&stage)?;
    let bound = bind_staged(dir, &meta, &path, &stage);
    let _ = std::fs::remove_dir_all(&stage);
    bound
}

/// Whether a folder of `mode` owned by `uid` may hold the socket of the
/// user `own`: its own, and no group or others on it.
pub fn judge(mode: u32, uid: u32, own: u32) -> Result<(), &'static str> {
    if uid != own {
        return Err("is not owned by this user");
    }
    if mode & 0o077 != 0 {
        return Err("may be reached by its group or by others");
    }
    Ok(())
}

fn bind_staged(
    dir: &Path,
    meta: &std::fs::Metadata,
    path: &Path,
    stage: &Path,
) -> io::Result<UnixListener> {
    // The stage was made by this process: its owner is this process's user.
    let own = std::fs::symlink_metadata(stage)?.uid();
    judge(meta.mode(), meta.uid(), own).map_err(|why| {
        refused(
            ErrorKind::PermissionDenied,
            format!("{} {why}", dir.display()),
        )
    })?;
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if !meta.file_type().is_socket() {
            return Err(refused(
                ErrorKind::AlreadyExists,
                format!("{} is not a socket, and is left alone", path.display()),
            ));
        }
        // A socket a live supervisor answers is not this one's to unlink.
        if UnixStream::connect(path).is_ok() {
            return Err(refused(
                ErrorKind::AddrInUse,
                format!("a live supervisor answers {}", path.display()),
            ));
        }
        std::fs::remove_file(path)?;
    }
    let staged = stage.join("0");
    let listener = UnixListener::bind(&staged)?;
    std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o600))?;
    std::fs::rename(&staged, path)?;
    Ok(listener)
}

/// A supervisor serving its socket on a thread of its own.
pub struct Running {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<io::Result<()>>,
    path: PathBuf,
}

/// The edge `edge` served on `listener`, bound at `path`, until ended.
pub fn serve(listener: UnixListener, edge: Edge, path: PathBuf) -> Running {
    let stop = Arc::new(AtomicBool::new(false));
    let (flag, edge) = (stop.clone(), Arc::new(edge));
    let thread = std::thread::spawn(move || edge::serve(&listener, &edge, &flag));
    Running { stop, thread, path }
}

impl Running {
    /// Where the socket stands.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Told to stop: no connection is taken from now on, and each served
    /// one ends at its next frame.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// Stopped, its accept loop waited for until `by` at the latest, and its
    /// socket unlinked. A call in flight ends on its own thread within its
    /// bound, or with the process. True where the loop ended in time.
    pub fn end(self, by: Instant) -> bool {
        self.stop();
        while !self.thread.is_finished() && Instant::now() < by {
            std::thread::sleep(LOOK);
        }
        let ended = self.thread.is_finished();
        if ended {
            let _ = self.thread.join();
        }
        if std::fs::symlink_metadata(&self.path).is_ok_and(|m| m.file_type().is_socket()) {
            let _ = std::fs::remove_file(&self.path);
        }
        ended
    }
}

#[cfg(test)]
mod tests;
