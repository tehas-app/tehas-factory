//! The exit status of a socket-bind failure: a lasting fault stays stopped,
//! while a shortage can be cleared by the unit's restart.

use std::io::{Error, ErrorKind};

/// The process status of a bind error. A folder or socket fault that needs
/// an operator keeps 78; every other error lets the unit start the host again.
pub(crate) fn exit_status(why: &Error) -> i32 {
    match why.kind() {
        ErrorKind::PermissionDenied | ErrorKind::AlreadyExists | ErrorKind::InvalidInput => 78,
        _ => 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    use rustix::io::Errno;
    use tehas_adapter_api::sockets;

    fn errno_error(errno: Errno) -> Error {
        Error::from_raw_os_error(errno.raw_os_error())
    }

    /// A fresh socket folder that its group may write to.
    fn group_writable_folder() -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "tehas-adapter-bind-laws-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&dir).expect("the socket folder is made");
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o770))
            .expect("the group may write the folder");
        dir
    }

    #[test]
    fn a_group_writable_socket_folder_keeps_78() {
        let dir = group_writable_folder();
        let why = sockets::bind(&dir)
            .err()
            .expect("a group-writable folder is refused");
        let kind = why.kind();
        let status = exit_status(&why);
        std::fs::remove_dir_all(dir).expect("the socket folder is removed");
        assert_eq!(kind, ErrorKind::PermissionDenied);
        assert_eq!(status, 78);
    }

    #[test]
    fn a_live_host_keeps_78() {
        let why = errno_error(Errno::EXIST);
        assert_eq!(why.kind(), ErrorKind::AlreadyExists);
        assert_eq!(exit_status(&why), 78);
    }

    #[test]
    fn an_overlong_socket_path_keeps_78() {
        let why = errno_error(Errno::INVAL);
        assert_eq!(why.kind(), ErrorKind::InvalidInput);
        assert_eq!(exit_status(&why), 78);
    }

    #[test]
    fn a_full_disk_restarts_with_1() {
        let why = errno_error(Errno::NOSPC);
        assert_eq!(exit_status(&why), 1);
    }

    #[test]
    fn too_many_open_files_in_the_process_restarts_with_1() {
        let why = errno_error(Errno::MFILE);
        assert_eq!(exit_status(&why), 1);
    }

    #[test]
    fn too_many_open_files_in_the_system_restarts_with_1() {
        let why = errno_error(Errno::NFILE);
        assert_eq!(exit_status(&why), 1);
    }

    #[test]
    fn no_memory_restarts_with_1() {
        let why = errno_error(Errno::NOMEM);
        assert_eq!(exit_status(&why), 1);
    }
}
