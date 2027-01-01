//! Executables a test writes and then runs. Cargo runs a crate's tests as
//! threads of one process, and a fork in any thread copies every open
//! descriptor of the process. A script the test process holds open for writing
//! can be copied that way into a child that holds it until its own exec, and
//! the kernel refuses to exec a file open for writing: ETXTBSY. So the test
//! process never opens the executable itself. It writes the body to a file
//! beside it that is never run, and `install` makes the executable in a child
//! of its own, which no thread of the test process forks from.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// The programs no test may reach without a stub of its own. A harness puts
/// a stub of each first on PATH that records the call and fails.
pub const DENIED: [&str; 5] = ["docker", "gh", "systemctl", "curl", "ssh"];

/// The name of the systemctl program the tests stub and read the calls of.
/// One owner here; both harnesses re-export it, a case says `SYSTEMCTL_BIN`.
pub const SYSTEMCTL_BIN: &str = "systemctl";

/// What this repository asks of systemctl: the one table of the words that a
/// stand-in takes. The real one refuses any other command and option before it
/// asks systemd, and a stand-in that takes them hides that a call was never
/// answered. The law in console/xtask/tests/systemctl.rs holds it to the real one.
pub const SYSTEMCTL_COMMANDS: [&str; 10] = [
    "daemon-reload",
    "disable",
    "enable",
    "is-active",
    "list-units",
    "restart",
    "show",
    "start",
    "stop",
    "try-restart",
];
/// Its options, as a pattern of the shell. `-p` has a word after it.
pub const SYSTEMCTL_OPTIONS: [&str; 9] = [
    "--user",
    "--now",
    "--no-block",
    "--failed",
    "--plain",
    "--no-legend",
    "--value",
    "--state=*",
    "-p",
];

/// The front of a stand-in's script: it ends with 1 and the real one's words on a
/// call that the real one refuses. With no command the units are listed.
fn wrong_words_end_it() -> String {
    let (commands, options) = (SYSTEMCTL_COMMANDS.join("|"), SYSTEMCTL_OPTIONS.join("|"));
    format!(
        "tehas_v= tehas_p=
for tehas_w; do
  if [ -n \"$tehas_p\" ]; then tehas_p=; continue; fi
  case $tehas_w in
    {options}) [ \"$tehas_w\" != -p ] || tehas_p=1 ;;
    -*) echo \"${{0##*/}}: unrecognized option '$tehas_w'\" >&2; exit 1 ;;
    {commands}) tehas_v=1 ;;
    *) [ -n \"$tehas_v\" ] || {{ echo \"Unknown command verb '$tehas_w'\" >&2; exit 1; }} ;;
  esac
done
"
    )
}

/// `body` with [`wrong_words_end_it`] behind its first line, for a script of the
/// shell that is a stand-in.
fn with_the_table(body: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(body).ok()?;
    let (first, rest) = text.split_once('\n')?;
    let is_shell = first.starts_with("#!") && first.ends_with("sh");
    is_shell.then(|| format!("{first}\n{}{rest}", wrong_words_end_it()).into_bytes())
}

/// The name of the docker program the tests stub and read the calls of.
/// One owner here; a case says `DOCKER_BIN`.
pub const DOCKER_BIN: &str = "docker";

/// The json flag of the pi-rukas runner. One owner here; the test files
/// that need it import it directly, a case says `PIRUKAS_JSON`.
pub const PIRUKAS_JSON: &str = "--json";

/// The outside programs a test stubs to fail and record, to show that a
/// command that must reach nothing called none of them.
pub const UNREACHED: [&str; 3] = ["gh", "docker", GIT_BIN];

/// The name of the git program the tests run directly and stub.
/// One owner here; the update harness re-exports it, every other test
/// imports it from here.
pub const GIT_BIN: &str = "git";

/// The code of a Rust file that ships: `text` without its items for tests
/// alone, wherever they stand, so a law that reads our sources sees the code
/// behind a test module too. An item for tests begins at a line's start with
/// `#[cfg(test)]` or `#[cfg(all(test, ..))]`, its docs and other attributes
/// around that, and ends as rustfmt ends it. One inside another item stays: a
/// law sees too much then, and never too little.
/// The law in console/xtask/tests/product_code.rs holds this to a parser.
pub fn product_code(text: &str) -> String {
    let mut kept = String::with_capacity(text.len());
    let mut lines = text.split_inclusive('\n');
    while let Some(line) = lines.next() {
        if !["#[cfg(test)]", "#[cfg(all(test,"]
            .iter()
            .any(|begins| line.starts_with(begins))
        {
            kept.push_str(line);
            continue;
        }
        // Its docs, comments and attributes in front.
        while let Some(whole) = kept.strip_suffix('\n') {
            let at = whole.rfind('\n').map_or(0, |at| at + 1);
            if !["//", "#["].iter().any(|b| whole[at..].starts_with(b)) {
                break;
            }
            kept.truncate(at);
        }
        let ended = |l: &str| l.ends_with([';', '}']);
        // Its other attributes and comments, then its first line.
        let first = lines
            .by_ref()
            .find(|l| !l.starts_with("#[") && !l.starts_with("//"));
        if first.is_none_or(|l| ended(l.trim_end())) {
            continue;
        }
        // Brackets alone: a line of a long text can begin with one too.
        let last = |l: &str| ended(l) && l.chars().all(|c| "})];".contains(c));
        lines.by_ref().find(|l| last(l.trim_end_matches('\n')));
    }
    kept
}

/// Give this process no more open files than most hosts give one, and make a
/// folder below `dir` that is deeper than that: a removal that holds a file open
/// for each folder on its way down does not come to its end.
pub fn deeper_than_open_files(dir: &Path) {
    let me = std::process::id().to_string();
    let set = Command::new("prlimit")
        .args(["--pid", &me, "--nofile=1024:"])
        .status();
    assert!(set.unwrap().success());
    std::fs::create_dir_all(dir.join("a/".repeat(1500))).unwrap();
}

/// What keeps the system's settings from git. A harness gives it to the programs
/// that it starts, whose home is the test's own.
pub const NO_SYSTEM: (&str, &str) = ("GIT_CONFIG_NOSYSTEM", "1");

/// The settings of no machine: neither the system's nor the user's.
const NO_SETTINGS: [(&str, &str); 3] = [
    NO_SYSTEM,
    ("GIT_CONFIG_GLOBAL", "/dev/null"),
    ("GIT_ATTR_NOSYSTEM", "1"),
];

/// What whoever starts the tests may have set for a git of their own, a hook's
/// among them: it would name another repository, template or setting.
const NOT_OURS: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_TEMPLATE_DIR",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
];

/// The user's own lists, which git reads from their home also without settings.
const NO_LISTS: [&str; 4] = [
    "-c",
    "core.excludesFile=/dev/null",
    "-c",
    "core.attributesFile=/dev/null",
];

/// git as every test starts it, with none of the machine's settings. A filter,
/// a signature, a hook or a template that they name would run in the test or
/// stand in its repository: the sandbox image names git-lfs
/// (tehas-app/tehas-factory#6124). A test about such a setting names its own
/// after this. `console/xtask/tests/git_tests.rs` is red for a test that starts
/// git another way.
pub fn git() -> Command {
    let mut git = Command::new(GIT_BIN);
    git.args(NO_LISTS).envs(NO_SETTINGS);
    for name in NOT_OURS {
        git.env_remove(name);
    }
    git
}

/// One command on the repository at `repo`, with no config but its
/// own: its standard output, trimmed.
#[cfg(test)]
pub(crate) fn named_git(repo: &Path, args: &[&str]) -> String {
    let out = git()
        .arg("-C")
        .arg(repo)
        .args(args)
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid")
        .output()
        .expect("the command runs");
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .expect("text")
        .trim()
        .to_string()
}

/// The tests' resolver (`TEHAS_TEST_RESOLVER` of tehas-adapter-api's
/// names) a test gives every program it starts and every process that
/// asks the direct path's names itself: each name answers this address of
/// the documentation range at once, so no test asks the machine's
/// resolver. The served fakes answer every call, so nothing dials it.
pub const RESOLVER: &str = "192.0.2.1";

/// The mail address git takes where no setting names one, given as
/// `EMAIL` to the git a test runs and to the programs it starts: without
/// it git asks the machine's resolver for the host's own name.
pub const EMAIL: &str = "tests@example.com";

/// The bash a harness's law runs in a run's environment: what it gives its
/// programs as `resolver` (the variable of the tests' resolver) and as
/// `EMAIL`, "unset" for one not given. [`asks_nothing`] reads the answer.
pub fn given(resolver: &str) -> String {
    format!("printf '%s|%s' \"${{{resolver}-unset}}\" \"${{EMAIL-unset}}\"")
}

/// Panics unless `out`, what [`given`] printed, names [`RESOLVER`] and
/// [`EMAIL`]: a harness whose runs give both asks the machine's resolver
/// nothing (tehas-app/tehas-factory#5771).
pub fn asks_nothing(out: &str) {
    let (resolver, email) = out.split_once('|').expect("two words");
    assert_eq!(resolver, RESOLVER, "the run's tests' resolver");
    assert!(resolver.parse::<std::net::IpAddr>().is_ok(), "{resolver}");
    assert_eq!(email, EMAIL, "the run's EMAIL");
}

/// The clone in `dir` names programs in its settings that each leave the file
/// `marker`: a file system monitor and the hooks that a fetch, a checkout and a
/// merge run.
pub fn names_programs(dir: &Path, marker: &Path) -> io::Result<()> {
    let git = dir.join(".git");
    let touch = format!("touch '{}'", marker.display());
    let config = git.join("config");
    let text = fs::read_to_string(&config)?;
    fs::write(
        config,
        format!("{text}[core]\n\tfsmonitor = \"{touch}; false\"\n"),
    )?;
    fs::create_dir_all(git.join("hooks"))?;
    for hook in ["reference-transaction", "post-checkout", "post-merge"] {
        write_exe(
            git.join("hooks").join(hook),
            format!("#!/bin/sh\n{touch}\n"),
        )?;
    }
    Ok(())
}

/// Make `path` an executable (mode 0755) that holds `body`. A script of the name
/// [`SYSTEMCTL_BIN`] refuses what the real one refuses ([`SYSTEMCTL_COMMANDS`]).
pub fn write_exe(path: impl AsRef<Path>, body: impl AsRef<[u8]>) -> io::Result<()> {
    let path = path.as_ref();
    let body_file = beside(path);
    let body = body.as_ref();
    let is_stand_in = path.file_name().is_some_and(|name| name == SYSTEMCTL_BIN);
    let guarded = is_stand_in.then(|| with_the_table(body)).flatten();
    fs::write(&body_file, guarded.as_deref().unwrap_or(body))?;
    let made = install(&body_file, path);
    let _ = fs::remove_file(&body_file);
    made
}

/// Make `to` an executable copy of the program `from`.
pub fn copy_exe(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    install(from.as_ref(), to.as_ref())
}

/// Make `<dir>/gh` the stub gh of a case: `body` is the shell after the
/// shebang. The name has one owner here, as the names above; the script of
/// the case stays with the case, and the count of places that run gh asks
/// this one.
pub fn stub_gh(dir: impl AsRef<Path>, body: impl AsRef<str>) -> io::Result<PathBuf> {
    let gh = dir.as_ref().join("gh");
    write_exe(&gh, format!("#!/bin/sh\n{}\n", body.as_ref()))?;
    Ok(gh)
}

/// Make `to` the program `from` as a hard link, or, where no link can be made
/// (another file system), a link of one copy this process shares, kept under
/// the test directories' root, or in the folder of [`share_exes`]. A link is safe while cargo builds: cargo and
/// its linker write a rebuilt program as a new file, so a link keeps the
/// program it named. A rewrite of `to` replaces it and leaves `from` as it
/// was: `install` unlinks the file it writes over.
pub fn link_exe(from: impl AsRef<Path>, to: impl AsRef<Path>) -> io::Result<()> {
    let (from, to) = (from.as_ref(), to.as_ref());
    let _ = fs::remove_file(to);
    if fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    // Another file system: one copy this process shares, linked from there,
    // so a host with many tests at once holds each program once per process.
    let _held = crate::testdir::ROOT
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dir = std::env::var_os(SHARED_EXE).map_or_else(
        || crate::testdir::root().join(crate::testdir::SHARED),
        PathBuf::from,
    );
    let shared = one_copy(from, &dir)?;
    fs::hard_link(&shared, to).or_else(|_| install(from, to))
}

/// Names the folder that a run of a test program shares its programs in.
const SHARED_EXE: &str = "TEHAS_TEST_SHARED_EXE";

/// `run`, a test program that a test starts, keeps the copies of [`link_exe`] in `dir`
/// with every other run that is given it. A test that starts itself a dozen times would
/// else hold each program a dozen times, and fill the scratch that all tests share.
pub fn share_exes(run: &mut Command, dir: &crate::testdir::TestDir) {
    run.env(SHARED_EXE, dir.path());
}

/// The one copy of `from` in `dir`, made by the first that asks: the others wait for it.
/// Nobody may write in it: a test that wrote over its link in place would change the
/// program of every test beside it, and is refused here instead.
fn one_copy(from: &Path, dir: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let shared = dir.join(from.to_string_lossy().replace('/', "%"));
    let _held = crate::lock::Held::take(fs::File::create(dir.join(".lock"))?)?;
    if !shared.is_file() {
        install_as("0555", from, &shared)?;
    }
    Ok(shared)
}

fn beside(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map_or_else(Default::default, |n| n.to_string_lossy());
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.{}-{n}.body", std::process::id()))
}

fn install(from: &Path, to: &Path) -> io::Result<()> {
    install_as("0755", from, to)
}

fn install_as(mode: &str, from: &Path, to: &Path) -> io::Result<()> {
    let out = Command::new("install")
        .arg("-m")
        .arg(mode)
        .arg(from)
        .arg(to)
        .output()?;
    if out.status.success() {
        return Ok(());
    }
    Err(io::Error::other(format!(
        "install {} {}: {}",
        from.display(),
        to.display(),
        String::from_utf8_lossy(&out.stderr).trim()
    )))
}

/// The folder of the stand-ins that refuse for the tools of the machine: docker,
/// systemctl and incus.
const NO_TOOLS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/host-tools");

/// Where a test program keeps the PATH that it was started with.
const HOST_PATH: &str = "TEHAS_TEST_HOST_PATH";

/// Where a program is looked for that was started without a PATH.
const NO_PATH: &str = "/bin:/usr/bin";

/// Places of the machine on every PATH, whatever its own was.
const MACHINES: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";

/// The PATH `given` to a test program with [`NO_TOOLS`] before every place of the
/// machine, and what of it is the machine's. In a test program that a test starts,
/// `machine` is the machine's PATH: what stands before the first place of that one is
/// the test's own, a stand-in for docker perhaps, and stays in front. None where the
/// folder is on it already.
fn behind_no_tools(
    given: Option<OsString>,
    machine: Option<OsString>,
) -> Option<(OsString, OsString)> {
    let given = given.unwrap_or_else(|| NO_PATH.into());
    let dirs = std::env::split_paths(&given).collect::<Vec<_>>();
    let none = Path::new(NO_TOOLS);
    if dirs.iter().any(|dir| dir == none) {
        return None;
    }
    let own = machine.map_or(0, |machine| {
        let theirs = std::env::split_paths(&machine)
            .chain(std::env::split_paths(MACHINES))
            .collect::<Vec<_>>();
        let first = dirs.iter().position(|dir| theirs.contains(dir));
        first.unwrap_or(dirs.len())
    });
    let (own, theirs) = dirs.split_at(own);
    let all = own.iter().map(PathBuf::as_path);
    let all = all.chain([none]).chain(theirs.iter().map(PathBuf::as_path));
    let path = std::env::join_paths(all).ok()?;
    Some((std::env::join_paths(theirs).ok()?, path))
}

/// The tool `name` of the machine itself, for a law about the real one, which says so by
/// this call. None where the machine has none.
pub fn tool_of_the_machine(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os(HOST_PATH)?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|at| crate::file::runnable(at))
}

/// A test program has none of the machine's settings of git in its environment,
/// before its first thread is there: the product's git that a test calls runs in
/// this process, and what a test starts without another environment has them of it.
/// The same for the machine's docker, systemctl and incus: a test that forgot its
/// stand-in deleted images and started a factory's poll where there was one to hit.
#[used]
#[link_section = ".init_array"]
static SETTINGS: extern "C" fn() = {
    extern "C" fn settings() {
        if is_harness() {
            for (name, value) in NO_SETTINGS {
                std::env::set_var(name, value);
            }
            for name in NOT_OURS {
                std::env::remove_var(name);
            }
            if let Some((host, path)) =
                behind_no_tools(std::env::var_os("PATH"), std::env::var_os(HOST_PATH))
            {
                std::env::set_var(HOST_PATH, host);
                std::env::set_var("PATH", path);
            }
        }
    }
    settings
};

/// Whether this process is a test program: `<crate>-<16 hex digits>`, as cargo
/// names one alone. The kernel says after it that the file is gone, where it is.
fn is_harness() -> bool {
    std::env::current_exe().is_ok_and(|exe| {
        let name = exe.file_name().map(|n| n.to_string_lossy().into_owned());
        name.as_deref()
            .map(|n| n.trim_end_matches(" (deleted)"))
            .and_then(|n| n.rsplit_once('-'))
            .is_some_and(|(_, id)| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit()))
    })
}

/// A test program reads a plugin's code in a process apart as the shipped
/// programs do, and is itself the reader it starts
/// (`crate::plugin::apart`). Its `main` is the test harness's, so it is
/// asked before that. The programs cargo builds beside the tests ask in
/// their own `main` and are left to it.
#[cfg(feature = "parsers")]
#[used]
#[link_section = ".init_array"]
static READER: extern "C" fn() = {
    extern "C" fn reader() {
        if let Some(rc) = is_harness().then(crate::plugin::apart::asked).flatten() {
            std::process::exit(rc.into());
        }
    }
    reader
};

/// The processor time this thread has used so far, for a law on how fast work
/// is. A thread that waits for a processor uses none, so a busy machine adds
/// nothing to what a law reads. What the work gives to another thread or to a
/// program is not in it: a law on such work wants another measure.
pub fn processor_time() -> std::time::Duration {
    let stat = fs::read_to_string("/proc/thread-self/schedstat").expect("the thread's time");
    let nanos = stat.split(' ').next().and_then(|n| n.parse().ok());
    std::time::Duration::from_nanos(nanos.expect("a count of nanoseconds"))
}

/// The kernel's folder of a process whose protections hold, made at `at`: a
/// network of its own with a host's fallback tunnel in it. For a law that
/// starts the operator's program, which looks at itself before it serves,
/// on a host whose tests share the host's network.
pub fn held_process(at: &std::path::Path) {
    std::fs::create_dir_all(at.join("net")).expect("the process's folder");
    for (file, text) in [
        ("status", "Name:\ttehas-operator\nNoNewPrivs:\t1\n"),
        ("net/dev", "head\nhead\n    lo: 0\n  sit0: 0\n"),
        (
            "net/fib_trie",
            "Local:\n  |-- 127.0.0.1\n     /32 host LOCAL\n",
        ),
        ("net/if_inet6", ""),
        ("net/ipv6_route", ""),
    ] {
        std::fs::write(at.join(file), text).expect("the process's file");
    }
}

/// Each character that [`crate::text::hidden`] names, and `value` with it
/// between each two characters.
pub fn spread(value: &str) -> Vec<(char, String)> {
    let named = ('\0'..=char::MAX).filter(|c| crate::text::hidden(*c));
    named.map(|c| (c, spread_by(value, c))).collect()
}

/// `value` with `c` between each two of its characters.
pub fn spread_by(value: &str, c: char) -> String {
    let letters: Vec<String> = value.chars().map(String::from).collect();
    letters.join(&c.to_string())
}

/// Whether `out` shows no character of `line` at a place where `than` hides
/// it. Both are `line` with stretches replaced: by stars, or by one of `names`.
/// White space tells nothing and may be shown.
///
/// The two are read beside the line, one character at a time, in every way they
/// can be read, so the answer is no only when no reading of them is without
/// such a place.
pub fn shows_no_more(line: &str, out: &str, than: &str, names: &[&str]) -> bool {
    let read = |s: &str| s.chars().collect::<Vec<char>>();
    let (out, than) = (read(out), read(than));
    let mut names: Vec<Vec<char>> = names.iter().map(|name| read(name)).collect();
    names.push(read("***"));
    // How far a text is read, and whether what was read last is a name that
    // stands for the characters to come.
    type At = (usize, bool);
    let named = |s: &[char], from: At| -> Vec<At> {
        let mut all = vec![from];
        let mut i = 0;
        while i < all.len() {
            let at = all[i].0;
            for name in names.iter().filter(|name| s[at..].starts_with(name)) {
                let next = (at + name.len(), true);
                if !all.contains(&next) {
                    all.push(next);
                }
            }
            i += 1;
        }
        all
    };
    let grown = |found: &BTreeSet<(At, At)>| -> BTreeSet<(At, At)> {
        let both = |(a, b): &(At, At)| {
            let (a, b) = (named(&out, *a), named(&than, *b));
            a.into_iter()
                .flat_map(move |a| b.clone().into_iter().map(move |b| (a, b)))
                .collect::<Vec<_>>()
        };
        found.iter().flat_map(both).collect()
    };
    let mut found = grown(&BTreeSet::from([((0, false), (0, false))]));
    for c in line.chars() {
        let mut next = BTreeSet::new();
        for ((a, a_named), (b, b_named)) in found {
            let shown = out.get(a) == Some(&c);
            let shown_there = than.get(b) == Some(&c);
            if a_named {
                if b_named {
                    next.insert(((a, true), (b, true)));
                }
                if shown_there {
                    next.insert(((a, true), (b + 1, false)));
                }
            }
            if shown && shown_there {
                next.insert(((a + 1, false), (b + 1, false)));
            }
            if shown && b_named && c.is_whitespace() {
                next.insert(((a + 1, false), (b, true)));
            }
        }
        found = grown(&next);
    }
    found
        .iter()
        .any(|((a, _), (b, _))| *a == out.len() && *b == than.len())
}

/// The same for an `out` that was cut at a length, `than` being whole: what
/// stands behind the cut counts as hidden. The cut can stand inside a name.
pub fn cut_shows_no_more(line: &str, out: &str, than: &str, names: &[&str]) -> bool {
    let begun = names.iter().chain(&["***"]).flat_map(|name| {
        let ends = name.char_indices().skip(1).map(|(end, _)| &name[..end]);
        ends.filter_map(|part| out.strip_suffix(part))
    });
    let hidden = std::iter::once(out).chain(begun);
    shows_no_more(line, out, than, names)
        || hidden
            .map(|out| format!("{out}***"))
            .any(|out| shows_no_more(line, &out, than, names))
}

/// What a stand-in for docker says to [`crate::left_containers::ours`]: the container it is
/// asked for has the folder `folder` of the host, in the shell's words, and its name stands
/// for its id. It goes in front of the stand-in's own lines.
pub fn docker_shows(folder: &str) -> String {
    format!("[ \"$1\" != inspect ] || {{ for n; do :; done; printf '%s\\n%s\\n' \"$n\" \"{folder}\"; exit 0; }}\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ships_stands_behind_a_test_item_too() {
        let text = "fn a() {}\n\n/// Docs.\n// Why.\n#[cfg(test)]\n#[doc(hidden)]\nuse x::{\n    y,\n};\n#[cfg(test)]\nmod near;\nfn b(\n    n: u8,\n) {}\n#[cfg(test)]\nmod tests {\n    fn c() {\n    }\n    const D: &str = r#\"{[\n]}\"#;\n}\n#[cfg(not(test))]\nfn d() {}\n#[cfg(all(test, unix))]\nfn e(\n    n: u8,\n) -> u8 {\n    n\n}\nfn f() {}\n#[cfg(test)]\nmod last {}";
        assert_eq!(
            product_code(text),
            "fn a() {}\n\nfn b(\n    n: u8,\n) {}\n#[cfg(not(test))]\nfn d() {}\nfn f() {}\n"
        );
    }
    use crate::testdir::TestDir;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    /// What a test starts by the name of a tool of the machine is the stand-in that
    /// refuses. A law about the real one gets it by asking for it.
    #[test]
    fn a_test_program_does_not_reach_the_tools_of_the_machine() {
        for tool in [DOCKER_BIN, SYSTEMCTL_BIN, "incus"] {
            let out = Command::new(tool).arg("--version").output().unwrap();
            assert_eq!(out.status.code(), Some(127), "{tool}");
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(
                said.starts_with(&format!("{tool}: not for a test")),
                "{said}"
            );
        }
        for tool in [DOCKER_BIN, SYSTEMCTL_BIN, "incus"] {
            // Not every machine has them.
            let real = tool_of_the_machine(tool);
            assert!(!real.is_some_and(|at| at.starts_with(NO_TOOLS)), "{tool}");
        }
        let sh = tool_of_the_machine("sh").expect("every machine has a shell");
        assert!(sh.is_absolute() && !sh.starts_with(NO_TOOLS));
        assert_eq!(tool_of_the_machine("no-such-tool-of-tehas"), None);
    }

    /// This test program once more, for the one test `law`.
    fn again(law: &str) -> Command {
        let mut me = Command::new(std::env::current_exe().unwrap());
        me.args(["--exact", law]);
        me
    }

    /// A stand-in of a test's own wins, also in a test program that the test starts with a
    /// PATH of its own, on which our folder is not. A tool without one is refused there too.
    #[test]
    fn a_tests_own_stand_in_wins_in_a_test_program_that_it_starts() {
        const INSIDE: &str = "OWN_STAND_IN_OF_A_TEST";
        let law = "testing::tests::a_tests_own_stand_in_wins_in_a_test_program_that_it_starts";
        if std::env::var_os(INSIDE).is_some() {
            let said = |tool: &str| {
                let out = Command::new(tool).arg("start").output().unwrap();
                let words = String::from_utf8(out.stdout).unwrap();
                (out.status.code(), words)
            };
            assert_eq!(said(SYSTEMCTL_BIN), (Some(0), "own start\n".into()));
            assert_eq!(said(DOCKER_BIN), (Some(127), String::new()));
            return;
        }
        let d = TestDir::new("testing-own-stand-in");
        write_exe(d.join(SYSTEMCTL_BIN), "#!/bin/sh\necho \"own $*\"\n").unwrap();
        let path = format!("{}:/usr/bin:/bin", d.path().display());
        let out = again(law)
            .env(INSIDE, "1")
            .env("PATH", path)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success() && said.contains("1 passed"), "{said}");
    }

    /// The folder of the stand-ins goes before every place of the machine on a PATH that
    /// lacks it, whatever else a test program was started with, but behind what a test
    /// put in front for the program that it starts. It is not put on one twice.
    #[test]
    fn the_stand_ins_go_before_each_path_that_lacks_them() {
        let behind = |given: Option<&str>, machine: Option<&str>| {
            behind_no_tools(given.map(OsString::from), machine.map(OsString::from))
                .map(|(host, path)| (host.into_string().unwrap(), path.into_string().unwrap()))
        };
        let put =
            |own: &str, host: &str| Some((host.to_string(), format!("{own}{NO_TOOLS}:{host}")));
        assert_eq!(behind(Some("/a:/b"), None), put("", "/a:/b"));
        assert_eq!(behind(None, None), put("", NO_PATH));
        assert_eq!(behind(Some(&format!("{NO_TOOLS}:/a")), None), None);
        assert_eq!(behind(Some(&format!("/own:{NO_TOOLS}:/a")), None), None);
        // A test that starts one with stubs of its own, before the machine's places.
        let machine = Some("/home/me/bin:/usr/bin");
        assert_eq!(
            behind(Some("/stubs:/usr/bin:/bin"), machine),
            put("/stubs:", "/usr/bin:/bin")
        );
        assert_eq!(
            behind(Some("/stubs:/home/me/bin:/bin"), machine),
            put("/stubs:", "/home/me/bin:/bin")
        );
        assert_eq!(
            behind(Some("/stubs:/bin"), Some("/other")),
            put("/stubs:", "/bin")
        );
        assert_eq!(
            behind(Some("/usr/bin:/bin"), machine),
            put("", "/usr/bin:/bin")
        );

        let law = "testing::tests::a_test_program_does_not_reach_the_tools_of_the_machine";
        for path in [Some("/usr/bin:/bin"), None] {
            let mut me = again(law);
            me.env_remove("PATH");
            // Left over from another program, it says nothing of this one's PATH.
            me.env(HOST_PATH, format!("{NO_TOOLS}:/of/another"));
            if let Some(path) = path {
                me.env("PATH", path);
            }
            let out = me.output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(
                out.status.success() && said.contains("1 passed"),
                "{path:?}: {said}"
            );
        }
    }

    /// The test starts itself in the environment of a machine with settings, and
    /// looks there: what a test program starts with is not what it was given.
    #[test]
    fn a_test_program_has_none_of_the_machines_settings() {
        const INSIDE: &str = "SETTINGS_OF_A_MACHINE";
        if std::env::var_os(INSIDE).is_some() {
            for (name, value) in NO_SETTINGS {
                assert_eq!(std::env::var(name).as_deref(), Ok(value), "{name}");
            }
            for name in NOT_OURS {
                assert_eq!(std::env::var_os(name), None, "{name}");
            }
            return;
        }
        let mut me = Command::new(std::env::current_exe().unwrap());
        me.args([
            "--exact",
            "testing::tests::a_test_program_has_none_of_the_machines_settings",
        ]);
        me.env(INSIDE, "1");
        for name in NO_SETTINGS.map(|(name, _)| name).iter().chain(&NOT_OURS) {
            me.env(name, "/of/the/machine");
        }
        let out = me.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{said}");
        assert!(said.contains("1 passed"), "{said}");
    }

    /// The user's list of files to ignore and their attributes are no settings:
    /// git reads them beside its settings.
    #[test]
    fn the_shared_git_reads_no_list_of_the_users() {
        let d = TestDir::new("testing-lists");
        let lists = d.join("home/git");
        fs::create_dir_all(&lists).unwrap();
        fs::write(lists.join("ignore"), "*.txt\n").unwrap();
        fs::write(lists.join("attributes"), "*.txt text eol=crlf\n").unwrap();
        let repo = d.join("repo");
        let asked = |mut git: Command, args: &[&str]| {
            git.arg("-C").arg(&repo).args(args);
            git.env("XDG_CONFIG_HOME", d.join("home"));
            let out = git.output().unwrap();
            assert!(out.status.success(), "{args:?}");
            String::from_utf8(out.stdout).unwrap()
        };
        fs::create_dir(&repo).unwrap();
        asked(git(), &["init", "-q"]);
        fs::write(repo.join("a.txt"), "a\n").unwrap();
        let ignored = ["status", "--porcelain", "--ignored"];
        let eol = ["check-attr", "eol", "a.txt"];
        // Without the shared maker's words the lists are read.
        let bare = || {
            let mut bare = Command::new(GIT_BIN);
            bare.envs(NO_SETTINGS);
            bare
        };
        assert_eq!(asked(bare(), &ignored), "!! a.txt\n");
        assert_eq!(asked(bare(), &eol), "a.txt: eol: crlf\n");
        assert_eq!(asked(git(), &ignored), "?? a.txt\n");
        assert_eq!(asked(git(), &eol), "a.txt: eol: unspecified\n");
    }

    /// The shared maker names each itself: the settings that a test program has from its
    /// start would hide it if it did not, and a test may change those.
    #[test]
    fn the_shared_maker_names_no_settings_of_the_machine() {
        let made = git();
        for (name, value) in NO_SETTINGS {
            let held = made.get_envs().find(|(n, _)| *n == name);
            assert_eq!(held, Some((name.as_ref(), Some(value.as_ref()))));
        }
    }

    #[test]
    fn a_written_exe_runs_while_other_threads_fork() {
        let d = TestDir::new("write-exe");
        let stop = Arc::new(AtomicBool::new(false));
        let forks: Vec<_> = (0..32)
            .map(|_| {
                let stop = Arc::clone(&stop);
                std::thread::spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let _ = Command::new("true").status();
                    }
                })
            })
            .collect();
        let mut failed = Vec::new();
        for i in 0..200 {
            let p = d.join(format!("s{i}"));
            write_exe(&p, format!("#!/bin/sh\nexit {}\n", i % 7)).unwrap();
            match Command::new(&p).status() {
                Ok(s) if s.code() == Some(i % 7) => {}
                other => failed.push(format!("{i}: {other:?}")),
            }
        }
        stop.store(true, Ordering::Relaxed);
        for f in forks {
            f.join().unwrap();
        }
        assert!(failed.is_empty(), "runs that failed: {failed:?}");
        let left: Vec<_> = fs::read_dir(d.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".body"))
            .collect();
        assert!(left.is_empty(), "body files left: {left:?}");
    }

    #[test]
    fn a_copied_exe_runs_and_a_rewrite_replaces_it() {
        let d = TestDir::new("copy-exe");
        let a = d.join("a");
        write_exe(&a, "#!/bin/sh\necho one\n").unwrap();
        let b = d.join("b");
        copy_exe(&a, &b).unwrap();
        let out = Command::new(&b).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "one\n");
        write_exe(&b, "#!/bin/sh\necho two\n").unwrap();
        let out = Command::new(&b).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "two\n");
    }

    #[test]
    fn a_linked_exe_shares_one_copy_and_a_rewrite_leaves_it() {
        let d = TestDir::new("link-exe");
        let src = d.join("src");
        write_exe(&src, "#!/bin/sh\necho one\n").unwrap();
        let (a, b) = (d.join("a"), d.join("b"));
        link_exe(&src, &a).unwrap();
        link_exe(&src, &b).unwrap();
        use std::os::unix::fs::MetadataExt;
        assert_eq!(
            fs::metadata(&a).unwrap().ino(),
            fs::metadata(&b).unwrap().ino()
        );
        assert!(fs::metadata(&a).unwrap().nlink() >= 3);
        write_exe(&b, "#!/bin/sh\necho two\n").unwrap();
        let run = |p: &Path| {
            String::from_utf8_lossy(&Command::new(p).output().unwrap().stdout).into_owned()
        };
        assert_eq!(run(&a), "one\n");
        assert_eq!(run(&b), "two\n");
    }

    #[test]
    fn a_shared_program_runs_and_takes_no_write_in_place() {
        let d = TestDir::new("shared-exe-write");
        let (src, link) = (d.join("src"), d.join("link"));
        write_exe(&src, "#!/bin/sh\necho one\n").unwrap();
        let shared = one_copy(&src, &d.join("shared")).unwrap();
        fs::hard_link(&shared, &link).unwrap();
        let wrote = fs::write(&link, "#!/bin/sh\necho two\n").map_err(|e| e.kind());
        assert_eq!(wrote, Err(io::ErrorKind::PermissionDenied));
        let out = Command::new(&link).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "one\n");
    }

    /// Set where this test runs itself: the source of the copy.
    const ONE_COPY: &str = "TEHAS_TEST_ONE_COPY";

    #[test]
    fn the_runs_that_a_test_starts_share_one_copy_of_a_program() {
        if let Some(from) = std::env::var_os(ONE_COPY) {
            let dir = std::env::var_os(SHARED_EXE).expect("the folder of the test");
            let one = one_copy(Path::new(&from), Path::new(&dir)).unwrap();
            use std::os::unix::fs::MetadataExt;
            let its = fs::metadata(&one).unwrap();
            crate::outln!("COPY {} {}", its.ino(), its.len());
            return;
        }
        let (d, shared) = (TestDir::new("one-copy"), TestDir::new("one-copy-shared"));
        let from = d.join("program");
        fs::write(&from, vec![b'x'; 8 << 20]).unwrap();
        let runs: Vec<_> = (0..8)
            .map(|_| {
                let mut run = Command::new(std::env::current_exe().unwrap());
                let name =
                    "testing::tests::the_runs_that_a_test_starts_share_one_copy_of_a_program";
                run.args(["--exact", name, "--nocapture"]);
                run.env(ONE_COPY, &from)
                    .stdout(std::process::Stdio::piped());
                share_exes(&mut run, &shared);
                run.spawn().unwrap()
            })
            .collect();
        let copies: BTreeSet<String> = runs
            .into_iter()
            .map(|run| {
                let out = run.wait_with_output().unwrap();
                let said = String::from_utf8_lossy(&out.stdout).into_owned();
                assert!(out.status.success(), "{said}");
                let copy = said.split_once("COPY ").expect("a copy").1;
                copy.lines().next().unwrap().to_string()
            })
            .collect();
        assert_eq!(copies.len(), 1, "{copies:?}");
        let whole = format!(" {}", 8 << 20);
        assert!(copies.iter().all(|c| c.ends_with(&whole)), "{copies:?}");
    }

    #[test]
    fn a_missing_source_is_an_error_with_the_reason() {
        let d = TestDir::new("copy-exe-missing");
        let e = copy_exe(d.join("none"), d.join("b")).unwrap_err();
        assert!(e.to_string().contains("install"), "{e}");
        assert!(!d.join("b").exists());
    }

    #[test]
    fn a_text_shows_more_where_another_hides_and_nowhere_else() {
        let names = ["[host]"];
        for (line, out, than) in [
            ("a b c", "a b c", "a b c"),
            ("a b c", "a *** c", "a b c"),
            ("a b c", "a ***", "a *** c"),
            ("a b c", "a *** c", "a [host] c"),
            ("a b b", "a b ***", "a b ***"),
            ("a [b] c", "a [b] c", "a [b] c"),
            ("a *** c", "a *** c", "a *** c"),
            ("a b c", "*** ***", "***"),
            ("", "", ""),
        ] {
            assert!(shows_no_more(line, out, than, &names), "{out:?} {than:?}");
        }
        for (line, out, than) in [
            ("a b c", "a b c", "a *** c"),
            // The same characters, at another place.
            ("9w=9w c", "***=9w c", "9w=*** c"),
            ("a [b] c", "a [b] c", "a [host] c"),
            ("a !- c", "a *** c", "*** !- c"),
            // No reading of the line at all.
            ("a b c", "a x c", "a b c"),
        ] {
            assert!(!shows_no_more(line, out, than, &names), "{out:?} {than:?}");
        }
    }

    #[test]
    fn a_cut_text_is_read_as_far_as_it_goes() {
        let names = ["[host]"];
        for (line, out, than) in [
            ("a b c", "a b", "a b c"),
            ("a b c", "a *", "a *** c"),
            ("a b c", "a [ho", "a [host] c"),
            ("a b c", "a ***", "a *** c"),
            ("a b", "a****", "a******"),
            ("a b c", "", "a b c"),
        ] {
            let holds = cut_shows_no_more(line, out, than, &names);
            assert!(holds, "{out:?} {than:?}");
        }
        for (line, out, than) in [
            ("a b c", "a b", "a *** c"),
            ("9w=9w c", "***=9w", "9w=*** c"),
            ("a b c", "a c", "a b c"),
        ] {
            let holds = cut_shows_no_more(line, out, than, &names);
            assert!(!holds, "{out:?} {than:?}");
        }
    }
}
