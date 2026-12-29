//! How many test programs run at once: as many as the CPUs, the free memory and
//! the room for the tests' scratch each allow. In a cycle's container the
//! scratch is a tmpfs of half the memory ceiling, so what the tests write there
//! is memory too, and the container's own ceiling is far under the host's.

use std::path::Path;

const MIB: u64 = 1 << 20;

/// What one program takes, its scratch in it: 2,427 MiB were measured with 6 at
/// once, cargo's own in it, and a part more for a run that falls out worse.
const MEMORY: u64 = 512 * MIB;

/// The scratch of one alone, most of it copies of the built programs, and a part
/// more for a run that falls out worse: 2,249 MiB were measured with 4 at once
/// and 6,689 with 14. In 3,000 MiB, the scratch of a cycle on a host of 32 GB,
/// 9 at once ran out of room, and 4 took no longer than 14 do elsewhere.
const SCRATCH: u64 = 700 * MIB;

/// How many programs run at once, and why.
#[derive(Debug, PartialEq, Eq)]
pub struct Places {
    pub at_once: usize,
    pub why: String,
}

/// The places of a roster whose tests write to `temp`, as things stand now.
/// `asked` is a person's number, which counts as it is.
pub fn now(asked: Option<usize>, temp: &Path) -> Places {
    let cpus = std::thread::available_parallelism().map_or(1, usize::from);
    let groups = Path::new("/sys/fs/cgroup");
    let memory = free_memory(Path::new("/proc"), groups);
    match asked {
        Some(at_once) => Places {
            at_once,
            why: "as asked".into(),
        },
        None => {
            let mut places = places(cpus, memory, free_room(temp));
            places.why += ceiling_unknown(groups);
            places
        }
    }
}

/// Twice as many programs as there are CPUs, since most tests wait for much of
/// their time, or fewer where the memory or the room is short. One runs always.
/// What could not be read bounds nothing, and the words say so.
fn places(cpus: usize, memory: Option<u64>, room: Option<u64>) -> Places {
    let hold = |free: Option<u64>, each: u64| {
        free.map(|f| usize::try_from(f / each).unwrap_or(usize::MAX))
    };
    let by_cpus = cpus * 2;
    let bounds = [hold(memory, MEMORY), hold(room, SCRATCH)];
    let at_once = bounds
        .iter()
        .flatten()
        .fold(by_cpus, |a, b| a.min(*b))
        .max(1);
    let words = |free: Option<u64>, n: Option<usize>| match (free, n) {
        (Some(free), Some(n)) => format!("{} MiB for {n}", free / MIB),
        _ => "not known".to_string(),
    };
    Places {
        at_once,
        why: format!(
            "{cpus} CPUs for {by_cpus}, free memory {}, room for scratch {}",
            words(memory, bounds[0]),
            words(room, bounds[1])
        ),
    }
}

/// The words for a machine whose control groups are not those of cgroup v2:
/// their files have other names, which are not read here.
fn ceiling_unknown(groups: &Path) -> &'static str {
    match groups.join("cgroup.controllers").exists() {
        true => "",
        false => ", a container's own memory ceiling not known (no cgroup v2)",
    }
}

/// The bytes that new processes can have: the least of what the host has and
/// what each control group above this process leaves (cgroup v2).
fn free_memory(proc: &Path, groups: &Path) -> Option<u64> {
    let host = std::fs::read_to_string(proc.join("meminfo"))
        .ok()
        .and_then(|text| field(&text, "MemAvailable:"))
        .map(|kib| kib * 1024);
    let own = std::fs::read_to_string(proc.join("self/cgroup")).unwrap_or_default();
    let own = own
        .lines()
        .find_map(|l| l.strip_prefix("0::/"))
        .unwrap_or("");
    let own = groups.join(own);
    let above = own.ancestors().take_while(|g| g.starts_with(groups));
    above.filter_map(left_in).chain(host).min()
}

/// What a control group leaves of its ceiling. The files it has read can go
/// when a process needs the room; those of a tmpfs cannot, and are not among
/// the lists of files here.
fn left_in(group: &Path) -> Option<u64> {
    let read = |name: &str| std::fs::read_to_string(group.join(name)).unwrap_or_default();
    let number = |name: &str| read(name).trim().parse::<u64>().ok();
    let ceiling = [number("memory.max"), number("memory.high")];
    let ceiling = ceiling.into_iter().flatten().min()?;
    let stat = read("memory.stat");
    let files = ["active_file", "inactive_file"];
    let files: u64 = files.iter().filter_map(|f| field(&stat, f)).sum();
    let held = number("memory.current")?.saturating_sub(files);
    Some(ceiling.saturating_sub(held))
}

/// The number after `name` at the start of a line.
fn field(text: &str, name: &str) -> Option<u64> {
    let of = |l: &str| {
        let mut words = l.split_whitespace();
        (words.next() == Some(name)).then(|| words.next()?.parse().ok())?
    };
    text.lines().find_map(of)
}

/// The free bytes of the file system `dir` is on.
fn free_room(dir: &Path) -> Option<u64> {
    let of = rustix::fs::statvfs(dir).ok()?;
    Some(of.f_bavail * of.f_frsize)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;

    const GIB: u64 = 1024 * MIB;

    #[test]
    fn the_least_of_cpus_memory_and_room_counts() {
        let at_once = |cpus, memory, room| places(cpus, memory, room).at_once;
        assert_eq!(at_once(3, Some(60 * GIB), Some(60 * GIB)), 6);
        assert_eq!(at_once(15, Some(60 * GIB), Some(60 * GIB)), 30);
        // Few CPUs' worth of memory, then of room, on a host with many CPUs.
        assert_eq!(at_once(15, Some(4 * MEMORY + 1), Some(60 * GIB)), 4);
        assert_eq!(at_once(15, Some(60 * GIB), Some(5 * SCRATCH + 1)), 5);
        assert_eq!(at_once(15, Some(1), Some(1)), 1);
        assert_eq!(at_once(3, None, None), 6);
        let why = places(3, Some(4 * MEMORY), None).why;
        assert!(
            why.contains("3 CPUs for 6") && why.contains("MiB for 4"),
            "{why}"
        );
        assert!(why.ends_with("not known"), "{why}");
    }

    /// The room of a cycle's scratch on a host of 32 GB, and one with plenty.
    #[test]
    fn the_scratch_of_a_small_host_holds_what_was_measured() {
        let at_once = |tmp| places(7, Some(2 * tmp), Some(tmp)).at_once;
        assert_eq!(at_once(2_997 * MIB), 4);
        assert_eq!(at_once(12 * GIB), 14);
    }

    #[test]
    fn a_number_asked_for_counts_as_it_is() {
        assert_eq!(now(Some(77), Path::new("/")).at_once, 77);
        assert!(now(None, Path::new("/")).at_once >= 1);
    }

    /// A container sees the host's memory in /proc/meminfo and its own ceiling
    /// in its control group alone.
    #[test]
    fn free_memory_is_held_to_every_ceiling_above_the_process() {
        let d = TestDir::new("lean-memory");
        let put = |file: &str, text: &str| {
            let at = d.join(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        };
        let free = || free_memory(&d.join("proc"), &d.join("cg"));
        assert_eq!(free(), None);
        put(
            "proc/meminfo",
            "MemTotal: 99 kB\nMemFree: 1 kB\nMemAvailable: 67108864 kB\n",
        );
        assert_eq!(free(), Some(64 * GIB), "no control group");
        put("proc/self/cgroup", "0::/pod/own\n");
        put("cg/pod/own/memory.max", "max\n");
        put("cg/pod/own/memory.current", "4096\n");
        assert_eq!(free(), Some(64 * GIB), "a group with no ceiling");

        put("cg/pod/memory.max", &format!("{}\n", 16 * GIB));
        put("cg/pod/memory.current", &format!("{}\n", 6 * GIB));
        put(
            "cg/pod/memory.stat",
            &format!(
                "file {}\nshmem {}\ninactive_file {}\nactive_file {}\n",
                5 * GIB,
                GIB,
                3 * GIB,
                GIB
            ),
        );
        assert_eq!(
            free(),
            Some(14 * GIB),
            "a tmpfs's files are held, read ones are not"
        );
        put("cg/pod/own/memory.high", &format!("{}\n", 2 * GIB));
        assert_eq!(free(), Some(2 * GIB - 4096), "the nearer ceiling is lower");

        // In a container the group is the root of what it sees.
        put("proc/self/cgroup", "0::/\n");
        put("cg/memory.max", &format!("{GIB}\n"));
        put("cg/memory.current", "0\n");
        assert_eq!(free(), Some(GIB));
    }

    #[test]
    fn a_machine_without_cgroup_v2_has_its_ceiling_called_unknown() {
        let d = TestDir::new("lean-cgroup");
        std::fs::create_dir(d.join("memory")).unwrap();
        assert!(ceiling_unknown(&d).contains("not known"));
        std::fs::write(d.join("cgroup.controllers"), "memory\n").unwrap();
        assert_eq!(ceiling_unknown(&d), "");
    }

    #[test]
    fn this_machine_s_memory_and_room_are_read() {
        assert!(free_memory(Path::new("/proc"), Path::new("/sys/fs/cgroup")).is_some());
        // In bytes: the count of blocks alone would be far less. The bound is
        // small, since other tests fill the same room.
        assert!(free_room(&std::env::temp_dir()).unwrap() > 64 * MIB);
        let d = TestDir::new("lean-room");
        assert_eq!(free_room(&d.join("missing")), None);
    }
}
