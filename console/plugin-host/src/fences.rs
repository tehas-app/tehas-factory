//! Whether the running processes of the instance's plugin units have the
//! protections their units name. The unit's text and what `systemctl show`
//! says of it are no proof: a drop in of a container's image is read after
//! the unit, and systemd starts a service without its own network where the
//! host gives none. So the process itself is read, from two sides.
//!
//! From outside, by the login user ([`looks`]), who is not root. `status`,
//! `mountinfo` and the files under `net` of another account's process read
//! for everyone; the link `ns/net` that root compares does not. The kernel
//! makes the files under `net` once for each network, so one file number
//! there is one network, and another number another one: that is compared
//! with process 1's, as root compares the links. The names of the interfaces
//! say nothing: the kernel puts fallback tunnels (`sit0`, `tunl0`) into
//! every new network while their module is loaded.
//!
//! From inside, by the operator at its start and before each job ([`own`]).
//! Process 1 is hidden from it, so it asks what counts: whether its network
//! has anything to reach the outside by. An interface that is neither the
//! loopback nor one of those fallback tunnels is one, up or not and with an
//! address or without: a container's own has none until its first lease. An
//! address or a route that is not the loopback's is one too, on any.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::time::Duration;

use tehas_core::plugin::{supervise, unit};

/// Where the kernel tells of its processes.
pub const PROC: &str = "/proc";

/// The status the operator ends with when its own protections do not hold,
/// or cannot be seen. Its unit does not start it again on this one.
pub const NOT_HELD: u8 = 77;

/// The status systemd gives a service whose mounts the host refused.
const NO_MOUNTS: u8 = 226;

/// What a host needs to give a service what its unit names, for the line a
/// person reads.
pub const NESTING: &str = "a container gives them once it allows nesting (security.nesting=true in LXD and Incus) and is started again";

/// Where process 1 of a container writes which kind it is, for everyone to
/// read, in [`RUN`]. A plain host has no such file.
const CONTAINER: &str = "systemd/container";
const RUN: &str = "/run";

/// The tests' stand-in for [`RUN`], named as `BOOTSTRAP_ETC` is, since the
/// settings load lets no unknown `TEHAS_` name through. Only a build with
/// debug assertions reads it, so no release does.
const TEST_RUN: &str = "BOOTSTRAP_RUN";

/// Whether this host is a container, which alone can be allowed to nest.
pub fn in_container() -> bool {
    in_container_in(&|name| std::env::var_os(name))
}

/// [`in_container`] over the variables `get` gives.
pub fn in_container_in(get: &dyn Fn(&str) -> Option<OsString>) -> bool {
    let test_run = cfg!(debug_assertions).then(|| get(TEST_RUN)).flatten();
    let run = test_run.unwrap_or_else(|| RUN.into());
    Path::new(&run).join(CONTAINER).exists()
}

/// The interfaces the kernel puts into every new network while their
/// modules are loaded, with no address (its `net_has_fallback_tunnels`).
const FALLBACK_TUNNELS: [&str; 9] = [
    "tunl0", "gre0", "gretap0", "erspan0", "ip_vti0", "sit0", "ip6tnl0", "ip6gre0", "ip6_vti0",
];

/// The kernel keeps this much of a program's name.
const COMM_MAX: usize = 15;

/// The names the units use for what is read here.
const NO_NEW_PRIVILEGES: &str = "NoNewPrivileges";
const PRIVATE_NETWORK: &str = "PrivateNetwork";
const PROTECT_PROC: &str = "ProtectProc";
const PROTECT_KERNEL_TUNABLES: &str = "ProtectKernelTunables";
const PROTECT_CONTROL_GROUPS: &str = "ProtectControlGroups";

/// What one look at a unit's process found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Seen {
    /// The protections that count were read on the process.
    Held,
    /// These are not in force on it, by the names the unit uses.
    Missing {
        names: Vec<&'static str>,
        /// systemd has the unit with every one of them, so the host did not
        /// give them, or the process is older than the unit's text: writing
        /// the unit again changes nothing.
        named: bool,
    },
    /// The operator ended at its start, as its protections did not hold or
    /// the host refused systemd its mounts.
    /// `named` as above.
    Stopped { named: bool },
    /// The adapter host is down, as the host refused systemd its mounts: in a
    /// container root's step ran before the program was there, or not since
    /// the container began to refuse.
    Refused,
    /// The unit has no process, so there is nothing to protect.
    NotRunning,
    /// Nothing can be said: systemd or the kernel did not answer, or the
    /// process is not, or no longer, the unit's program.
    NoAnswer,
}

/// Who mends what was seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cure {
    /// Root's step, which writes the unit and its drop in again.
    RootsStep,
    /// The host, which did not give what the unit names.
    Host,
}

/// The ways out for a person, on a host that is a container or not: a factory
/// whose plugins are on can go without them, and one whose plugins are off
/// does already.
pub fn ways_out(plugins: bool, container: bool) -> String {
    let host = match container {
        true => NESTING,
        false => "this is no container, so the unit's own log says what stands in the way",
    };
    match plugins {
        true => format!("{host}; the other way is to run without plugins, with TEHAS_PLUGIN off"),
        false => host.to_string(),
    }
}

impl Seen {
    /// The cure what was seen waits for, or None where nothing is wrong or
    /// nothing was seen. An operator that ended at its start waits for none
    /// on a host whose plugins are off: that is one of the ways out. The
    /// adapter host is waited for on every host; root's step has fewer lines
    /// for it in a `container` alone.
    pub fn cure(&self, plugins: bool, container: bool) -> Option<Cure> {
        let named = match self {
            Seen::Refused => !container,
            Seen::Missing { named, .. } => *named,
            Seen::Stopped { named } if plugins => *named,
            _ => return None,
        };
        Some(match named {
            true => Cure::Host,
            false => Cure::RootsStep,
        })
    }
}

/// One unit and what was seen of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Look {
    pub unit: String,
    pub seen: Seen,
    /// Of `ProtectProc`, `ProtectKernelTunables` and `ProtectControlGroups`,
    /// the ones the process's mounts do not show. They are said and decide
    /// nothing. None where the mounts were not read.
    pub mounts: Option<Vec<&'static str>>,
}

/// The adapter host and the operator of the instance directory, by the
/// records under `records`; empty where no record names it. `systemd` is
/// the reader of systemd and `proc` the kernel's tree.
pub fn looks(records: &Path, instance: &Path, systemd: &Path, proc: &Path) -> Vec<Look> {
    let look = |unit: Option<String>, program: &str, private_network| {
        unit.map(|unit| seen(systemd, proc, unit, program, private_network))
    };
    [
        look(unit::ad_unit(records, instance), "tehas-adapter", false),
        look(unit::op_unit(records, instance), "tehas-operator", true),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// What the main process of `unit` has. The process is asked of systemd
/// before the read and after it: one that ended meanwhile, and whose number
/// another program may have by then, says nothing of the unit.
fn seen(systemd: &Path, proc: &Path, unit: String, program: &str, private_network: bool) -> Look {
    let none = |unit, seen| Look {
        unit,
        seen,
        mounts: None,
    };
    let Some(shown) = Shown::of(systemd, &unit) else {
        return none(unit, Seen::NoAnswer);
    };
    let named = shown.no_new_privileges && (!private_network || shown.private_network);
    if shown.pid == 0 {
        let seen = match (private_network, shown.status) {
            (true, Some(NOT_HELD | NO_MOUNTS)) => Seen::Stopped { named },
            (false, Some(NO_MOUNTS)) => Seen::Refused,
            _ => Seen::NotRunning,
        };
        return none(unit, seen);
    }
    let pid = shown.pid.to_string();
    let process = proc.join(&pid);
    let status = fs::read_to_string(process.join("status")).ok();
    let mounts = fs::read_to_string(process.join("mountinfo")).ok();
    let net = private_network.then(|| own_network(proc, &pid));
    if Shown::of(systemd, &unit).map(|again| again.pid) != Some(shown.pid) {
        return none(unit, Seen::NoAnswer);
    }
    let seen = match judge(status.as_deref(), net, program) {
        Judged::Held => Seen::Held,
        Judged::NoAnswer => return none(unit, Seen::NoAnswer),
        Judged::Missing(names) => Seen::Missing {
            named: names.iter().all(|name| match *name {
                PRIVATE_NETWORK => shown.private_network,
                _ => shown.no_new_privileges,
            }),
            names,
        },
    };
    Look {
        unit,
        seen,
        mounts: mounts.as_deref().and_then(mounts_without),
    }
}

/// Whether the process has another network than process 1, by the number of
/// one file the kernel makes for each network. None where either does not
/// answer, or the two are not of one tree and so not comparable.
fn own_network(proc: &Path, pid: &str) -> Option<bool> {
    let of = |pid: &str| fs::metadata(proc.join(pid).join("net/dev")).ok();
    let (own, first) = (of(pid)?, of("1")?);
    (own.dev() == first.dev()).then(|| own.ino() != first.ino())
}

enum Judged {
    Held,
    Missing(Vec<&'static str>),
    NoAnswer,
}

/// The judgement of what was read: `net` is None for a unit that shares the
/// network, and Some(None) where that did not answer. Until systemd has set
/// everything up and started the program, the process has another name, and
/// what it has by then is not what the program gets. A protection that was
/// read as missing is said though the other did not answer.
fn judge(status: Option<&str>, net: Option<Option<bool>>, program: &str) -> Judged {
    let name = &program[..program.len().min(COMM_MAX)];
    if status.and_then(|s| field(s, "Name")) != Some(name) {
        return Judged::NoAnswer;
    }
    let privileges = status.and_then(no_new_privileges);
    let network = net.unwrap_or(Some(true));
    let missing: Vec<&'static str> = [(privileges, NO_NEW_PRIVILEGES), (network, PRIVATE_NETWORK)]
        .into_iter()
        .filter(|(held, _)| *held == Some(false))
        .map(|(_, name)| name)
        .collect();
    if !missing.is_empty() {
        Judged::Missing(missing)
    } else if privileges.is_none() || network.is_none() {
        Judged::NoAnswer
    } else {
        Judged::Held
    }
}

fn field<'a>(status: &'a str, name: &str) -> Option<&'a str> {
    status
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(':'))
        .map(str::trim)
}

fn no_new_privileges(status: &str) -> Option<bool> {
    match field(status, "NoNewPrivs")? {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// The protections of `/proc` and `/sys` that a `mountinfo` does not show:
/// `/proc` that hides other accounts' processes, and `/proc/sys` and
/// `/sys/fs/cgroup` read only. The mount that covers a path is the last one
/// of the deepest place above it. None for a text that has no `/proc`.
fn mounts_without(mountinfo: &str) -> Option<Vec<&'static str>> {
    // `<id> <parent> <dev> <root> <place> <options> <more>* - <type> <source> <options>`
    let mounts: Vec<(&str, &str, &str)> = mountinfo
        .lines()
        .filter_map(|line| {
            let (mount, system) = line.split_once(" - ")?;
            let mut words = mount.split(' ').skip(4);
            Some((words.next()?, words.next()?, system.split(' ').nth(2)?))
        })
        .collect();
    let covers = |path: &str| {
        Path::new(path).ancestors().find_map(|above| {
            mounts
                .iter()
                .rev()
                .find(|(place, _, _)| Path::new(place) == above)
        })
    };
    let has = |options: &str, any: &[&str]| options.split(',').any(|o| any.contains(&o));
    let read_only = |path: &str| covers(path).is_some_and(|(_, own, _)| has(own, &["ro"]));
    let proc = mounts.iter().rev().find(|(place, _, _)| *place == PROC)?;
    let held = [
        (
            has(proc.2, &["hidepid=invisible", "hidepid=2"]),
            PROTECT_PROC,
        ),
        (read_only("/proc/sys"), PROTECT_KERNEL_TUNABLES),
        (read_only("/sys/fs/cgroup"), PROTECT_CONTROL_GROUPS),
    ];
    Some(
        held.iter()
            .filter(|(held, _)| !held)
            .map(|(_, name)| *name)
            .collect(),
    )
}

/// What systemd has of a unit.
struct Shown {
    /// The main process, 0 for none.
    pid: u32,
    /// The status its last main process ended with.
    status: Option<u8>,
    no_new_privileges: bool,
    private_network: bool,
}

impl Shown {
    /// None where systemd does not answer with a main process.
    fn of(systemd: &Path, unit: &str) -> Option<Shown> {
        let names = [
            "MainPID",
            "ExecMainStatus",
            NO_NEW_PRIVILEGES,
            PRIVATE_NETWORK,
        ];
        let shown = supervise::shown(systemd, unit, &names)?;
        let value = |name: &str| {
            shown
                .lines()
                .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
        };
        Some(Shown {
            pid: value("MainPID")?.parse().ok()?,
            status: value("ExecMainStatus").and_then(|v| v.parse().ok()),
            no_new_privileges: value(NO_NEW_PRIVILEGES) == Some("yes"),
            private_network: value(PRIVATE_NETWORK) == Some("yes"),
        })
    }
}

/// The operator's look at itself, at its start and before each job, as a
/// network that is not its own may change under it: `process` is the
/// kernel's folder of this process. Err is the one line that says why it
/// takes none. What does not read is no proof, so it is refused as well,
/// once a second look a moment later did not read either: a refusal ends
/// every run, and one moment without a free descriptor is no reason for
/// that. What was read and is not in force is refused at once.
///
/// It does not tell a network of its own from a container's that has the
/// loopback alone. The look from outside does.
pub fn own(process: &Path) -> Result<(), String> {
    own_by(process, &|file| fs::read_to_string(file))
}

/// How long the second look waits after one that did not read.
const SECOND_LOOK: Duration = Duration::from_millis(100);

fn own_by(process: &Path, read: &dyn Fn(&Path) -> io::Result<String>) -> Result<(), String> {
    let missing = missing(process, read).or_else(|_| {
        std::thread::sleep(SECOND_LOOK);
        missing(process, read)
    });
    let missing = missing.map_err(|why| {
        format!("the protections of this process cannot be seen, so it takes no job: {why}")
    })?;
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!(
        "{} not in force on this process, so it takes no job: {NESTING}",
        match missing[..] {
            [one] => format!("{one} is"),
            _ => format!("{} are", missing.join(" and ")),
        }
    ))
}

/// The protections this process is without, by what was read; Err where that
/// is nothing and something did not read.
fn missing(
    process: &Path,
    read: &dyn Fn(&Path) -> io::Result<String>,
) -> Result<Vec<&'static str>, String> {
    let status = read(&process.join("status")).map_err(|e| format!("status: {e}"))?;
    let privileges = no_new_privileges(&status).ok_or("status: no NoNewPrivs line")?;
    let reaches = match reaches(process, read) {
        Err(why) if privileges => return Err(format!("net: {why}")),
        read => read.unwrap_or(false),
    };
    Ok(
        [(privileges, NO_NEW_PRIVILEGES), (!reaches, PRIVATE_NETWORK)]
            .into_iter()
            .filter(|(held, _)| !held)
            .map(|(_, name)| name)
            .collect(),
    )
}

/// Whether the network of the process has an interface of its own beside the
/// loopback and the fallback tunnels, or an address or a route that is not
/// the loopback's. The first one found is the answer, whatever else does not
/// read. The kernel lists the IPv4 ones of every table in `fib_trie`, a leaf
/// a line. A kernel without IPv6 has neither of the two files of that; any
/// other fault is one.
fn reaches(process: &Path, read: &dyn Fn(&Path) -> io::Result<String>) -> io::Result<bool> {
    let net = process.join("net");
    // Two lines of headings, then `<name>: <numbers>`. A line of another
    // form is taken for an interface this does not know.
    let other = read(&net.join("dev"))?
        .lines()
        .skip(2)
        .map(|line| line.split(':').next().unwrap_or(line).trim())
        .any(|name| name != "lo" && !FALLBACK_TUNNELS.contains(&name));
    if other {
        return Ok(true);
    }
    let four = read(&net.join("fib_trie"))?
        .lines()
        .filter_map(|line| line.trim_start().strip_prefix("|-- "))
        .any(|leaf| !leaf.starts_with("127."));
    let six = |file: &str| match read(&net.join(file)) {
        Ok(text) => Ok(text
            .lines()
            .filter_map(|line| line.split_whitespace().last())
            .any(|device| device != "lo")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    };
    Ok(four || six("if_inet6")? || six("ipv6_route")?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;
    use tehas_core::testing::{write_exe, SYSTEMCTL_BIN};

    const UNIT: &str = "tehas-op-0a1b2c3d.service";
    const NAMED: &str = "echo ExecMainStatus=0; echo NoNewPrivileges=yes; echo PrivateNetwork=yes";
    /// Every new network of a host with the tunnels' modules lists these.
    const TUNNELS: &str = "Inter-|   Receive  |  Transmit\n face |bytes |bytes\n    lo: 0 0\n  sit0: 0 0\n tunl0: 0 0\nip6tnl0: 0 0\n";

    fn status(name: &str, privileges: &str) -> String {
        format!("Name:\t{name}\nUmask:\t0077\nNoNewPrivs:\t{privileges}\nSeccomp:\t2\n")
    }

    /// The kernel's tree with process 1 and process 41, the operator, which
    /// has process 1's network or one of its own; and a systemd that runs
    /// `body`.
    struct World(TestDir);

    impl World {
        fn new(name: &str, privileges: &str, own: bool) -> World {
            let d = TestDir::new(name);
            for pid in ["1", "41"] {
                fs::create_dir_all(d.join("proc").join(pid).join("net")).unwrap();
            }
            let (first, dev) = (d.join("proc/1/net/dev"), d.join("proc/41/net/dev"));
            fs::write(&first, TUNNELS).unwrap();
            match own {
                true => fs::write(&dev, TUNNELS).unwrap(),
                false => fs::hard_link(&first, &dev).unwrap(),
            }
            fs::write(
                d.join("proc/41/status"),
                status("tehas-operator", privileges),
            )
            .unwrap();
            World(d)
        }
        fn look(&self, body: &str) -> Look {
            let systemd = self.0.join(SYSTEMCTL_BIN);
            let _ = fs::remove_file(self.0.join("asked"));
            write_exe(&systemd, format!("#!/bin/sh\n{body}\n")).unwrap();
            let proc = self.0.join("proc");
            seen(&systemd, &proc, UNIT.to_string(), "tehas-operator", true)
        }
    }

    /// The adapter host whose mounts the host refused is down and waits for
    /// root's step in a container, with plugins or without, and for the host
    /// elsewhere. It is not the operator, which
    /// ended for its protections: it never does.
    #[test]
    fn an_adapter_host_whose_mounts_were_refused_waits_for_roots_step() {
        let w = World::new("fences-refused", "1", true);
        let systemd = w.0.join(SYSTEMCTL_BIN);
        for (status, found) in [
            (226, Seen::Refused),
            (77, Seen::NotRunning),
            (0, Seen::NotRunning),
        ] {
            let body = format!("echo MainPID=0; echo ExecMainStatus={status}; {NAMED}");
            write_exe(&systemd, format!("#!/bin/sh\n{body}\n")).unwrap();
            let proc = w.0.join("proc");
            let look = seen(&systemd, &proc, UNIT.to_string(), "tehas-adapter", false);
            assert_eq!(look.seen, found, "{status}");
        }
        for plugins in [true, false] {
            assert_eq!(Seen::Refused.cure(plugins, true), Some(Cure::RootsStep));
            assert_eq!(Seen::Refused.cure(plugins, false), Some(Cure::Host));
            assert!(ways_out(plugins, true).contains("nesting"));
            assert!(!ways_out(plugins, false).contains("nesting"));
            for container in [true, false] {
                let ways = ways_out(plugins, container);
                assert_eq!(ways.contains("TEHAS_PLUGIN off"), plugins, "{ways}");
            }
        }
    }

    fn missing(names: &[&'static str], named: bool) -> Seen {
        Seen::Missing {
            names: names.to_vec(),
            named,
        }
    }

    /// Its own network holds though the kernel put its fallback tunnels in
    /// it, and process 1's does not, whatever interfaces either lists.
    #[test]
    fn the_operator_holds_in_a_network_of_its_own_with_fallback_tunnels() {
        let run = format!("echo MainPID=41; {NAMED}");
        assert_eq!(
            World::new("fences-own", "1", true).look(&run).seen,
            Seen::Held
        );
        assert_eq!(
            World::new("fences-shared", "1", false).look(&run).seen,
            missing(&["PrivateNetwork"], true)
        );
    }

    /// systemd has the protections and the process has not: no new text of
    /// the unit helps. Where systemd has one of them not, it does.
    #[test]
    fn what_systemd_has_of_the_unit_tells_the_two_cures_apart() {
        let w = World::new("fences-named", "0", false);
        let both = ["NoNewPrivileges", "PrivateNetwork"];
        assert_eq!(
            w.look(&format!("echo MainPID=41; {NAMED}")).seen,
            missing(&both, true)
        );
        for body in [
            "echo MainPID=41",
            "echo MainPID=41; echo NoNewPrivileges=yes; echo PrivateNetwork=no",
            "echo MainPID=41; echo NoNewPrivileges=no; echo PrivateNetwork=yes",
        ] {
            assert_eq!(w.look(body).seen, missing(&both, false), "{body}");
        }
        for (body, seen) in [
            (
                "echo NoNewPrivileges=yes; echo PrivateNetwork=yes",
                Seen::Stopped { named: true },
            ),
            ("echo PrivateNetwork=yes", Seen::Stopped { named: false }),
        ] {
            for status in [77, 226] {
                let shown = format!("echo MainPID=0; echo ExecMainStatus={status}; {body}");
                assert_eq!(w.look(&shown).seen, seen, "{status}");
            }
        }
        // It has the privileges and not the network.
        for status in [77, 226] {
            let shown = format!(
                "echo MainPID=0; echo ExecMainStatus={status}; \
                 echo NoNewPrivileges=yes; echo PrivateNetwork=no"
            );
            assert_eq!(
                w.look(&shown).seen,
                Seen::Stopped { named: false },
                "{status}"
            );
        }
        assert_eq!(
            w.look("echo MainPID=0; echo ExecMainStatus=78").seen,
            Seen::NotRunning
        );
        for (named, cure) in [(true, Cure::Host), (false, Cure::RootsStep)] {
            assert_eq!(missing(&both, named).cure(false, true), Some(cure));
            assert_eq!(Seen::Stopped { named }.cure(true, true), Some(cure));
            assert_eq!(Seen::Stopped { named }.cure(false, true), None);
        }
    }

    /// What did not read is never good: not the network of either process,
    /// and not the privileges.
    #[test]
    fn what_does_not_read_is_never_held() {
        for gone in [
            "proc/1/net/dev",
            "proc/41/net/dev",
            "proc/41/status",
            "proc/1",
        ] {
            let w = World::new("fences-unread", "1", true);
            let gone = w.0.join(gone);
            match gone.is_dir() {
                true => fs::remove_dir_all(&gone).unwrap(),
                false => fs::remove_file(&gone).unwrap(),
            }
            let look = w.look(&format!("echo MainPID=41; {NAMED}"));
            assert_eq!(look.seen, Seen::NoAnswer, "{}", gone.display());
        }
        // Two numbers of two trees say nothing of each other.
        let w = World::new("fences-trees", "1", true);
        let dev = w.0.join("proc/1/net/dev");
        fs::remove_file(&dev).unwrap();
        std::os::unix::fs::symlink("/proc/self/net/dev", &dev).unwrap();
        let look = w.look(&format!("echo MainPID=41; {NAMED}"));
        assert_eq!(look.seen, Seen::NoAnswer);
        // What was read as missing is said though the network did not answer.
        let w = World::new("fences-half", "0", true);
        fs::remove_file(w.0.join("proc/1/net/dev")).unwrap();
        assert_eq!(
            w.look(&format!("echo MainPID=41; {NAMED}")).seen,
            missing(&["NoNewPrivileges"], true)
        );
    }

    #[test]
    fn the_adapter_hosts_network_is_not_asked() {
        let of = |privileges| {
            judge(
                Some(&status("tehas-adapter", privileges)),
                None,
                "tehas-adapter",
            )
        };
        assert!(matches!(of("1"), Judged::Held));
        assert!(matches!(of("0"), Judged::Missing(names) if names == ["NoNewPrivileges"]));
    }

    /// systemd's own process before it starts the program, another program
    /// under the number, and a status that is not whole say nothing.
    #[test]
    fn a_process_that_is_not_the_units_program_says_nothing() {
        for text in [
            Some(status("(operator)", "0")),
            Some(status("bash", "0")),
            Some("Name:\ttehas-operator\n".to_string()),
            Some(String::new()),
            None,
        ] {
            let of = judge(text.as_deref(), Some(Some(true)), "tehas-operator");
            assert!(matches!(of, Judged::NoAnswer), "{text:?}");
        }
    }

    /// A process that ends while it is read is no answer: systemd names
    /// another, or none, when it is asked again.
    #[test]
    fn a_process_that_ends_while_it_is_read_says_nothing() {
        let w = World::new("fences-pid", "0", false);
        let asked = w.0.join("asked");
        let asked = asked.display();
        for then in ["echo MainPID=42", "echo MainPID=0", "exit 1"] {
            assert_eq!(
                w.look(&format!(
                    "[ -e '{asked}' ] && {{ {then}; exit; }}\n: >'{asked}'\necho MainPID=41"
                ))
                .seen,
                Seen::NoAnswer,
                "{then}"
            );
        }
        assert_eq!(w.look("echo MainPID=0").seen, Seen::NotRunning);
        for silent in ["exit 1", "echo MainPID=", "echo ActiveState=active"] {
            assert_eq!(w.look(silent).seen, Seen::NoAnswer, "{silent}");
        }
    }

    /// The mounts of a service as systemd 259 makes them, each of the three
    /// protections with its line, and the same without it.
    #[test]
    fn the_mounts_show_the_protections_of_proc_and_sys() {
        let all = "300 299 259:2 / / ro,nosuid shared:1 master:1 - ext4 /dev/sda1 rw\n\
                   308 300 0:60 / /proc rw,nosuid shared:9 - proc proc rw,hidepid=invisible\n\
                   309 308 0:60 /sys /proc/sys ro,nosuid shared:9 - proc proc rw,hidepid=invisible\n\
                   310 300 0:22 / /sys ro,nosuid shared:7 - sysfs sysfs rw\n\
                   311 310 0:26 / /sys/fs/cgroup ro,nosuid shared:8 - cgroup2 cgroup2 rw\n";
        assert_eq!(mounts_without(all), Some(vec![]));
        for (from, to, name) in [
            (
                " /proc rw,nosuid shared:9 - proc proc rw,hidepid=invisible",
                " /proc rw,nosuid shared:9 - proc proc rw",
                "ProtectProc",
            ),
            ("/proc/sys ro", "/proc/sys rw", "ProtectKernelTunables"),
            (
                "/sys/fs/cgroup ro",
                "/sys/fs/cgroup rw",
                "ProtectControlGroups",
            ),
        ] {
            let text = all.replace(from, to);
            assert_ne!(text, all);
            assert_eq!(mounts_without(&text), Some(vec![name]));
        }
        // With no mount of its own a path has what the one above it has.
        let above: String = all
            .lines()
            .filter(|l| !l.contains("/proc/sys") && !l.contains("cgroup"))
            .map(|l| format!("{l}\n"))
            .collect();
        assert_eq!(mounts_without(&above), Some(vec!["ProtectKernelTunables"]));
        for silent in ["", "no mounts here\n"] {
            assert_eq!(mounts_without(silent), None);
        }
    }

    const LO: &str = "Main:\n  +-- 0.0.0.0/0 3 0 5\n     |-- 127.0.0.0\n        /8 host LOCAL\n     |-- 127.0.0.1\n        /32 host LOCAL\n";
    const LO6: &str = "00000000000000000000000000000001 01 80 10 80       lo\n";
    const ROUTE6: &str = "00000000000000000000000000000000 00 00000000000000000000000000000000 00 00000000000000000000000000000000 ffffffff 00000001 00000000 00200200       lo\n";

    /// The folder of a process that looks at itself.
    fn inside(name: &str, privileges: &str) -> TestDir {
        let d = TestDir::new(name);
        fs::create_dir_all(d.join("net")).unwrap();
        for (file, text) in [
            ("status", status("tehas-operator", privileges).as_str()),
            ("net/dev", TUNNELS),
            ("net/fib_trie", LO),
            ("net/if_inet6", LO6),
            ("net/ipv6_route", ROUTE6),
        ] {
            fs::write(d.join(file), text).unwrap();
        }
        d
    }

    /// From inside too a network of its own holds with fallback tunnels in
    /// it, before the loopback is up as after, and on a kernel without IPv6.
    #[test]
    fn the_operator_takes_jobs_in_a_network_that_reaches_nothing() {
        let d = inside("fences-self", "1");
        assert_eq!(own(d.path()), Ok(()));
        let tunnels: String = FALLBACK_TUNNELS
            .iter()
            .map(|name| format!("{name}: 0 0\n"))
            .collect();
        fs::write(
            d.join("net/dev"),
            format!("head\nhead\n    lo: 0 0\n{tunnels}"),
        )
        .unwrap();
        assert_eq!(own(d.path()), Ok(()));
        fs::write(d.join("net/fib_trie"), "").unwrap();
        fs::write(d.join("net/if_inet6"), "").unwrap();
        assert_eq!(own(d.path()), Ok(()));
        fs::remove_file(d.join("net/if_inet6")).unwrap();
        fs::remove_file(d.join("net/ipv6_route")).unwrap();
        assert_eq!(own(d.path()), Ok(()));
    }

    /// One address or one route that is not the loopback's is a network
    /// that reaches something, a tunnel's own among them. So is one other
    /// interface with neither, as a container's is before its first lease.
    #[test]
    fn the_operator_takes_no_job_where_it_reaches_anything_or_cannot_tell() {
        let eth6 = LO6.replace("lo", "eth0");
        let sit6 = ROUTE6.replace("lo", "sit0");
        let leaf = format!("{LO}     |-- 192.0.2.7\n        /32 host LOCAL\n");
        let eth0 = format!("{TUNNELS}  eth0: 0 0\n");
        let sit1 = format!("{TUNNELS}  sit1: 0 0\n");
        let default = format!("{LO}  |-- 0.0.0.0\n     /0 universe UNICAST\n");
        for (file, text) in [
            ("net/fib_trie", leaf.as_str()),
            ("net/fib_trie", &default),
            ("net/if_inet6", &eth6),
            ("net/ipv6_route", &sit6),
            ("net/dev", &eth0),
            ("net/dev", &sit1),
        ] {
            let d = inside("fences-reach", "1");
            fs::write(d.join(file), text).unwrap();
            let why = own(d.path()).unwrap_err();
            assert!(why.starts_with("PrivateNetwork is not in force"), "{why}");
            assert!(why.contains("nesting") && !why.contains("TEHAS_PLUGIN"));
        }
        let why = own(inside("fences-privs", "0").path()).unwrap_err();
        assert!(why.starts_with("NoNewPrivileges is not in force"), "{why}");
        for gone in ["status", "net/dev", "net/fib_trie"] {
            let d = inside("fences-blind", "1");
            fs::remove_file(d.join(gone)).unwrap();
            let why = own(d.path()).unwrap_err();
            assert!(why.contains("cannot be seen"), "{gone}: {why}");
        }
    }

    /// One read that fails is tried once more, two are not. An interface that
    /// was read is the answer at once, though the read after it fails.
    #[test]
    fn a_read_that_fails_once_ends_no_run_and_an_interface_that_was_read_does() {
        let look = |d: &TestDir, faults: usize, at: &str| {
            let reads = std::cell::RefCell::new(Vec::new());
            let left = std::cell::Cell::new(faults);
            let got = own_by(d.path(), &|file| {
                reads.borrow_mut().push(file.to_path_buf());
                if left.get() > 0 && file.ends_with(at) {
                    left.set(left.get() - 1);
                    return Err(io::Error::from_raw_os_error(24));
                }
                fs::read_to_string(file)
            });
            let devs = reads.borrow().iter().filter(|f| f.ends_with("dev")).count();
            (got, devs)
        };
        let held = inside("fences-once", "1");
        for at in ["status", "net/dev", "net/fib_trie", "net/if_inet6"] {
            // The second look is a moment later, as what kept the first from
            // reading may need one to pass.
            let from = std::time::Instant::now();
            assert_eq!(look(&held, 1, at).0, Ok(()), "{at}");
            assert!(from.elapsed() >= SECOND_LOOK, "{at}");
            let why = look(&held, 2, at).0.unwrap_err();
            assert!(why.contains("cannot be seen"), "{at}: {why}");
        }
        let foreign = inside("fences-once-eth0", "1");
        fs::write(foreign.join("net/dev"), format!("{TUNNELS}  eth0: 0 0\n")).unwrap();
        for faults in [0, 1] {
            let (got, devs) = look(&foreign, faults, "net/fib_trie");
            assert!(got.unwrap_err().starts_with("PrivateNetwork is not"));
            assert_eq!(devs, 1, "an interface that was read is looked at once");
        }
        let (got, devs) = look(&inside("fences-once-privs", "0"), 1, "net/dev");
        assert!(got.unwrap_err().starts_with("NoNewPrivileges is not"));
        assert_eq!(devs, 1);
    }

    /// The numbers the look from outside compares are the kernel's own: a
    /// process and itself have one network.
    #[test]
    fn a_process_of_this_network_has_this_networks_number() {
        let of = |pid: &str| fs::metadata(format!("{PROC}/{pid}/net/dev")).unwrap().ino();
        let mut child = std::process::Command::new("sleep")
            .arg("60")
            .spawn()
            .unwrap();
        let (own, its) = (of("self"), of(&child.id().to_string()));
        child.kill().unwrap();
        child.wait().unwrap();
        assert_eq!(own, its);
    }

    #[test]
    fn no_record_of_the_instance_is_no_look() {
        let d = TestDir::new("fences-none");
        let none = Path::new("/nonexistent");
        assert_eq!(looks(d.path(), Path::new("/srv/a"), none, none), []);
    }
}
