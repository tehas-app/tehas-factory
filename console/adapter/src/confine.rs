//! The fence of the child host (design DS4 3.2 step 3, tehas-factory
//! #5200): what a child puts up over itself before it starts any thread,
//! so that every thread of it inherits all three layers and the runtime
//! opens under the fence.
//!
//! The layers, in order: `no_new_privs`, so nothing this process runs
//! gains a privilege; then the Landlock rule set, which allows reading
//! the program's own `libexec/adapter/` (the component, the route table
//! and the documents beside them) and writing the child's own socket
//! directory, and nothing else may open; then a small seccomp filter
//! that refuses a new Unix socket (`socket` and `socketpair` of
//! `AF_UNIX`: the child's one socket is bound already and is only
//! accepted on), `execve`, `execveat`, `ptrace`, `process_vm_readv`,
//! `process_vm_writev`, `pidfd_getfd` and `io_uring_setup`. Core dumps
//! go off with it, as the host's unit has `LimitCORE=0`.
//!
//! A kernel that does not give a layer does not stop the child: it goes
//! on and says so, and the ready line carries the word `unconfined`. A
//! failure that is not the kernel's absence is the child's to stop on.
//!
//! The child's caller prints the line; [`ready_line`] owns its words.

use std::collections::BTreeMap;
use std::path::Path;

/// The domain the seccomp filter refuses a new socket of: `AF_UNIX`, as
/// every Linux domain header names it.
const AF_UNIX: u64 = 1;
/// The error the filter answers a refused call with: `EPERM`, as every
/// errno header names it. A refusal reads as the kernel's own "not
/// permitted", which no caller takes for an answer.
const EPERM: u32 = 1;

/// What the fence of one child gave: the layers its kernel did not give,
/// by name, in the order fenced.
#[derive(Clone, Debug)]
pub struct Fenced {
    /// The layers the kernel refused, by name: `no_new_privs`,
    /// `landlock`, `seccomp`.
    pub missing: Vec<&'static str>,
}

impl Fenced {
    /// Whether every layer stands.
    pub fn confined(&self) -> bool {
        self.missing.is_empty()
    }
}

/// The one line a child prints when it is ready: `ready <directory>`,
/// with the word `unconfined` after it where the kernel gave the child
/// no layer it was asked to take (DS4 3.2). The caller reads this line
/// before it sends a byte, and `tehas setup` prints a line about it.
pub fn ready_line(dir: &Path, fenced: &Fenced) -> String {
    if fenced.confined() {
        format!("ready {}\n", dir.display())
    } else {
        format!("ready {} unconfined\n", dir.display())
    }
}

/// Raise the fence over this process, before any thread of the child is
/// started and before the runtime opens: no_new_privs, core dumps off,
/// the Landlock rule set over `read` (readable whole) and `write`
/// (writable whole), then the seccomp filter. Err is a failure the
/// child stops on; a kernel that gives no layer is named in the
/// [`Fenced`] and the child goes on and says so.
pub fn fence(read: &Path, write: &Path) -> Result<Fenced, String> {
    let mut missing = Vec::new();
    // A prctl of every kernel that runs this program: where it does not
    // answer, say so rather than stop the read.
    if rustix::thread::set_no_new_privs(true).is_err() {
        missing.push("no_new_privs");
    }
    core_dumps_off()?;
    // The child's folder must go with the child: removing the folder
    // itself is a RemoveDir of its parent, so the parent lends that one
    // right and no other (empty folders of this account alone, never a
    // file, never a rename).
    let parent = write.parent().unwrap_or(write);
    landlock(read, write, parent, &mut missing)?;
    seccomp(&mut missing)?;
    Ok(Fenced { missing })
}

/// Core dumps off, as the unit's `LimitCORE=0`: lowering the limit is
/// always the process's to do, so a refusal is no kernel's absence.
fn core_dumps_off() -> Result<(), String> {
    use rustix::process::{getrlimit, setrlimit, Resource, Rlimit};
    let off = Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    if getrlimit(Resource::Core) == off {
        return Ok(());
    }
    setrlimit(Resource::Core, off).map_err(|why| format!("core dumps will not go off: {why}"))
}

/// The Landlock rule set: `read` may be read whole, `write` may be
/// written whole, and nothing else may open. A kernel without Landlock
/// leaves the child unconfined, said; a rule the kernel refuses over a
/// folder that is there is a fault of this program's, not of the kernel.
fn landlock(
    read: &Path,
    write: &Path,
    parent: &Path,
    missing: &mut Vec<&'static str>,
) -> Result<(), String> {
    use landlock::{
        make_bitflags, path_beneath_rules, AccessFs, CompatLevel, Compatible, Ruleset, RulesetAttr,
        RulesetCreatedAttr, RulesetStatus,
    };
    let reads = make_bitflags!(AccessFs::{ ReadFile | ReadDir });
    // The write folder is the child's own: it writes there, makes and
    // removes its entries, and reads the folder to take it away when it
    // ends. No symlink, no cross-folder rename: the child renames
    // nothing it did not make in that folder, and links serve it nothing.
    let writes = make_bitflags!(AccessFs::{
        ReadDir | WriteFile | Truncate | RemoveDir | RemoveFile | MakeDir | MakeReg
    });
    // The one right the parent lends: the child's own folder may be
    // removed, which is a RemoveDir of the parent. Nothing else: no
    // file leaves the parent, and no entry of it renames.
    let release = make_bitflags!(AccessFs::{ RemoveDir });
    let status = Ruleset::default()
        .set_compatibility(CompatLevel::BestEffort)
        .handle_access(reads | writes | release)
        .map_err(|why| format!("the Landlock rule set will not handle its accesses: {why}"))?
        .create()
        .map_err(|why| format!("the Landlock rule set will not create: {why}"))?
        .add_rules(path_beneath_rules([read], reads))
        .map_err(|why| format!("the read folder {} takes no rule: {why}", read.display()))?
        .add_rules(path_beneath_rules([write], writes))
        .map_err(|why| format!("the write folder {} takes no rule: {why}", write.display()))?
        .add_rules(path_beneath_rules([parent], release))
        .map_err(|why| {
            format!(
                "the parent folder {} takes no rule: {why}",
                parent.display()
            )
        })?
        .restrict_self()
        .map_err(|why| format!("the Landlock rule set will not stand: {why}"))?;
    match status.ruleset {
        RulesetStatus::FullyEnforced => {}
        // Unenforced is the kernel not knowing Landlock at all;
        // PartiallyEnforced is a kernel older than the rights asked. The
        // child goes on and says it.
        _ => missing.push("landlock"),
    }
    Ok(())
}

/// The socket and socketpair of the two arches the appliance runs on,
/// and the syscalls refused whole. The names, in the tables' order:
/// socket, socketpair (of AF_UNIX), execve, ptrace, process_vm_readv,
/// process_vm_writev, execveat, io_uring_setup, pidfd_getfd. Numbers of
/// the same tables the crate itself compiles its JSON front end from.
#[cfg(target_arch = "x86_64")]
fn refused() -> Option<(seccompiler::TargetArch, [i64; 2], [i64; 7])> {
    Some((
        seccompiler::TargetArch::x86_64,
        [41, 53],
        [59, 101, 310, 311, 322, 425, 438],
    ))
}

/// As for x86_64.
#[cfg(target_arch = "aarch64")]
fn refused() -> Option<(seccompiler::TargetArch, [i64; 2], [i64; 7])> {
    Some((
        seccompiler::TargetArch::aarch64,
        [198, 199],
        [221, 117, 270, 271, 281, 425, 438],
    ))
}

/// The appliance runs no other arch: an unknown one gets no filter, and
/// the child says so as it says it of a kernel without one.
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
fn refused() -> Option<(seccompiler::TargetArch, [i64; 2], [i64; 7])> {
    None
}

/// The small seccomp filter. Its default action is to pass: it refuses
/// the few and leaves the runtime its ordinary working syscalls. A
/// kernel that refuses the filter itself (no seccomp, or the sysctl that
/// disallows it) leaves the child unconfined, said; any other refusal
/// is a fault to stop on.
fn seccomp(missing: &mut Vec<&'static str>) -> Result<(), String> {
    use seccompiler::{
        SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter, SeccompRule,
    };
    let Some((arch, unix_pair, plain)) = refused() else {
        missing.push("seccomp");
        return Ok(());
    };
    let mut rules: BTreeMap<i64, Vec<SeccompRule>> = BTreeMap::new();
    let unix = SeccompCondition::new(0, SeccompCmpArgLen::Dword, SeccompCmpOp::Eq, AF_UNIX)
        .map_err(|why| format!("the AF_UNIX condition does not build: {why}"))?;
    for nr in unix_pair {
        let rule = SeccompRule::new(vec![unix.clone()])
            .map_err(|why| format!("the Unix socket rule does not build: {why}"))?;
        rules.insert(nr, vec![rule]);
    }
    for nr in plain {
        // An empty rule matches the call whatever its arguments.
        rules.insert(nr, Vec::new());
    }
    let filter = SeccompFilter::new(
        rules,
        SeccompAction::Allow,
        SeccompAction::Errno(EPERM),
        arch,
    )
    .map_err(|why| format!("the seccomp filter does not compile: {why}"))?;
    let program: seccompiler::BpfProgram = filter
        .try_into()
        .map_err(|why| format!("the seccomp filter does not compile: {why}"))?;
    match seccompiler::apply_filter(&program) {
        Ok(()) => Ok(()),
        Err(seccompiler::Error::Prctl(why)) | Err(seccompiler::Error::Seccomp(why))
            if matches!(why.raw_os_error(), Some(lib::ENOSYS) | Some(lib::EACCES)) =>
        {
            missing.push("seccomp");
            Ok(())
        }
        Err(why) => Err(format!("the seccomp filter will not stand: {why}")),
    }
}

/// The two errno numbers the kernel answers a kernel without seccomp
/// with, as the raw values every Linux errno header gives: 38 and 13.
mod lib {
    pub const ENOSYS: i32 = 38;
    pub const EACCES: i32 = 13;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use std::os::unix::fs::DirBuilderExt;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// The one line of a confined child, and the same line with the
    /// word the caller and `tehas setup` read when the kernel gave the
    /// child no layer.
    #[test]
    fn a_kernel_without_the_fence_is_said() {
        let dir = Path::new("/run/user/2002/ta.abc123");
        assert_eq!(
            ready_line(
                dir,
                &Fenced {
                    missing: Vec::new()
                }
            ),
            "ready /run/user/2002/ta.abc123\n"
        );
        for missing in [
            vec!["landlock"],
            vec!["seccomp"],
            vec!["no_new_privs", "landlock", "seccomp"],
        ] {
            assert_eq!(
                ready_line(
                    dir,
                    &Fenced {
                        missing: missing.clone()
                    }
                ),
                "ready /run/user/2002/ta.abc123 unconfined\n",
                "the kernel that gave no {missing:?} is said"
            );
        }
    }

    static NEXT: AtomicU32 = AtomicU32::new(0);

    /// A short temporary directory of a law.
    fn temp(tag: &str) -> PathBuf {
        let base = if std::env::temp_dir().as_os_str().len() + 40 < 107 {
            std::env::temp_dir()
        } else {
            PathBuf::from("/tmp")
        };
        let dir = base.join(format!(
            "cf-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .expect("a directory");
        dir
    }

    /// What the fenced child answers, one token per check it ran.
    struct Ran {
        code: i32,
        said: String,
    }

    /// The fenced law, run by this very binary: the marker tells the
    /// child process to fence itself, then to try what the fence must
    /// refuse. Each token says a check the fence held; a missing layer
    /// is said and its checks are not claimed.
    const MARK: &str = "TEHAS_ADAPTER_CONFINE_LAW";

    /// Run the fenced body in a fresh process and take its code and
    /// what it said. The name is that of the law, which runs the body.
    fn fenced_child(name: &str, read: &Path, write: &Path, outside_file: &Path) -> Ran {
        let mut child =
            std::process::Command::new(std::env::current_exe().expect("the test binary"))
                .arg("--exact")
                .arg(format!("confine::tests::{name}"))
                .arg("--nocapture")
                .env(MARK, "1")
                .env("LAW_READ", read)
                .env("LAW_WRITE", write)
                .env("LAW_OUTSIDE", outside_file)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .expect("the fenced child starts");
        let mut said = String::new();
        let _ = child
            .stdout
            .take()
            .expect("stdout")
            .read_to_string(&mut said);
        Ran {
            code: child
                .wait()
                .expect("the fenced child ends")
                .code()
                .unwrap_or(-1),
            said,
        }
    }

    /// The body, run by the fenced child before its harness does
    /// anything else of that law: fence, then try. 3 is a fence that
    /// will not stand at all; the other codes name the check that
    /// failed, so the parent's own line says what went wrong.
    fn fenced_body() -> i32 {
        // The law's own watchdog, not a thread of the child: it stands
        // outside the fence so the parent is never left waiting on a
        // child that hangs inside it.
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(60));
            tehas_core::outln!("watchdog");
            std::process::exit(11);
        });
        let read = PathBuf::from(std::env::var("LAW_READ").expect("the read folder"));
        let write = PathBuf::from(std::env::var("LAW_WRITE").expect("the write folder"));
        let outside = PathBuf::from(std::env::var("LAW_OUTSIDE").expect("the outside file"));
        let fenced = match fence(&read, &write) {
            Ok(fenced) => fenced,
            Err(why) => {
                tehas_core::outln!("fence-fault {why}");
                return 3;
            }
        };
        for layer in &fenced.missing {
            tehas_core::outln!("missing {layer}");
        }
        // The read folder stays openable: the component lives there.
        if std::fs::File::open(read.join("component")).is_err() {
            tehas_core::outln!("read-fault");
            return 4;
        }
        // Nothing else may open at all: neither to read nor to write.
        if std::fs::File::open(&outside).is_ok() {
            tehas_core::outln!("outside-open-allowed");
            return 5;
        }
        tehas_core::outln!("outside-refused");
        if std::fs::write(&outside, b"after ready").is_ok() {
            tehas_core::outln!("outside-write-allowed");
            return 6;
        }
        tehas_core::outln!("outside-write-refused");
        // The child's own folder may be written and taken away.
        let made = write.join("made");
        if std::fs::write(&made, b"1").is_err() || std::fs::remove_file(&made).is_err() {
            tehas_core::outln!("write-folder-fault");
            return 7;
        }
        tehas_core::outln!("write-folder-open");
        // A thread started under the fence inherits it, and the runtime
        // opens under it: the engine and a component read their files
        // and map their memory with no other door.
        let out = outside.clone();
        let late = write.join("late.sock");
        let thread = std::thread::spawn(move || {
            std::fs::File::open(&out).is_err()
                && std::os::unix::net::UnixListener::bind(&late).is_err()
        });
        // And no new Unix socket for this thread either: its one socket
        // was bound before the fence and is only accepted on.
        if std::os::unix::net::UnixListener::bind(write.join("late2.sock")).is_ok() {
            tehas_core::outln!("late-socket-allowed");
            return 8;
        }
        tehas_core::outln!("late-socket-refused");
        if !thread.join().expect("the fenced thread ends") {
            tehas_core::outln!("thread-unfenced");
            return 9;
        }
        tehas_core::outln!("thread-fenced");
        if let Err(why) = open_runtime_under_fence() {
            tehas_core::outln!("runtime-fault {why}");
            return 10;
        }
        tehas_core::outln!("runtime-opened");
        0
    }

    /// The runtime opened under the fence: the engine made and one
    /// component read and compiled, as `host::Runtime::open` does, with
    /// no file but the fence's own read folder within reach.
    fn open_runtime_under_fence() -> Result<(), String> {
        let mut config = wasmtime::Config::new();
        config.wasm_component_model(true);
        let engine = wasmtime::Engine::new(&config).map_err(|why| why.to_string())?;
        let bytes = wat::parse_str("(component)").map_err(|why| why.to_string())?;
        wasmtime::component::Component::new(&engine, bytes).map_err(|why| why.to_string())?;
        Ok(())
    }

    /// What a child says of the fence is what its kernel gave it, and
    /// what the fence refused it refused whole. A file asked for after
    /// ready is refused whole, a thread of after the fence is fenced,
    /// and no new Unix socket opens after the child's own.
    fn fenced_law(name: &str) {
        let read = temp("r");
        let write = temp("w");
        let outside_dir = temp("o");
        std::fs::write(read.join("component"), b"cmp").expect("the component file");
        let outside = outside_dir.join("asked");
        std::fs::write(&outside, b"after ready").expect("the outside file");
        let ran = fenced_child(name, &read, &write, &outside);
        assert_eq!(ran.code, 0, "the fenced child said:\n{}", ran.said);
        if !ran.said.contains("missing landlock") {
            assert!(ran.said.contains("outside-refused"), "{}", ran.said);
            assert!(
                ran.said.contains("outside-write-refused"),
                "a file asked for after ready is refused whole: {}",
                ran.said
            );
            assert!(ran.said.contains("write-folder-open"), "{}", ran.said);
        }
        if !ran.said.contains("missing seccomp") {
            assert!(
                ran.said.contains("late-socket-refused"),
                "no new Unix socket after the child's own: {}",
                ran.said
            );
            assert!(
                ran.said.contains("thread-fenced"),
                "every thread of the fenced child is fenced: {}",
                ran.said
            );
        }
        assert!(
            ran.said.contains("runtime-opened"),
            "the runtime opened under the fence: {}",
            ran.said
        );
        let _ = std::fs::remove_dir_all(&read);
        let _ = std::fs::remove_dir_all(&write);
        let _ = std::fs::remove_dir_all(&outside_dir);
    }

    /// A file asked for after the child said ready is refused whole:
    /// the fence stands, and nothing of it opens.
    #[test]
    fn a_child_opens_no_file_after_ready() {
        if std::env::var_os(MARK).is_some() {
            std::process::exit(fenced_body());
        }
        fenced_law("a_child_opens_no_file_after_ready");
    }

    /// The fence is up before any thread, and every thread the child
    /// starts under it inherits all three layers.
    #[test]
    fn every_thread_of_a_child_is_fenced() {
        if std::env::var_os(MARK).is_some() {
            std::process::exit(fenced_body());
        }
        fenced_law("every_thread_of_a_child_is_fenced");
    }

    /// The child's one Unix socket is bound before the fence and only
    /// accepted on after it: no new Unix socket opens after its own.
    #[test]
    fn a_child_opens_no_unix_socket_after_its_own() {
        if std::env::var_os(MARK).is_some() {
            std::process::exit(fenced_body());
        }
        fenced_law("a_child_opens_no_unix_socket_after_its_own");
    }
}
