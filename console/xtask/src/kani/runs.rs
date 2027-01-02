//! The runs of `cargo kani` that check a shard. Kani starts its proofs in an
//! order of its own, and the longest one began half an hour into its shard. So
//! the largest proofs, which are the longest too, are a run of their own that
//! starts first, and the others run beside it, where the machine has the memory
//! for both.

/// The proofs that take the most memory, all at once in the first run.
const LARGEST: [&str; 4] = [
    "proofs::harnesses::k4_person_code_host",
    "proofs::harnesses::k4_person_ticket_writes",
    "proofs::harnesses::k4_person_code_host_writes",
    "proofs::harnesses::k4_person_tickets",
];

/// How many of a run's proofs are checked at once, the most first: the first
/// number whose largest proofs fit the free memory is taken.
const STEPS: [usize; 3] = [8, 6, 4];

/// The memory, in GiB, that is left over beside the largest proofs.
const SPARE: u64 = 20;

/// The minutes one proof of a run may take before Kani ends it, so that one
/// that hangs is red by its name long before the limit of the whole job. Six
/// release gates of 30 December to 1 January took at most 40 for one of the
/// largest, 11 for another heavy one and 3 for any else.
const LONGEST: u64 = 90;
const LONG: u64 = 30;
const SHORT: u64 = 10;

/// One run of `cargo kani`: its proofs, and how many it checks at once.
#[derive(Debug, PartialEq, Eq)]
pub struct Run {
    pub jobs: usize,
    pub names: Vec<String>,
}

impl Run {
    /// The minutes that each of its proofs may take. Kani has one limit for a
    /// run, so the longest of its proofs says it.
    pub fn minutes(&self) -> u64 {
        let of = |name: &String| {
            if LARGEST.contains(&name.as_str()) {
                LONGEST
            } else if super::HEAVY.iter().any(|h| name.starts_with(h)) {
                LONG
            } else {
                SHORT
            }
        };
        self.names.iter().map(of).max().unwrap_or(SHORT)
    }
}

/// The runs of the shard `names` on a machine with `free` GiB of memory left:
/// two where both fit, else one, of four at once where nothing more fits.
pub fn plan(names: Vec<String>, free: u64) -> Vec<Run> {
    if let Some((first, rest)) = split(&names) {
        let largest = most(&first, LARGEST.len());
        let fits = |jobs: &usize| largest + most(&rest, *jobs) + SPARE <= free;
        if let Some(jobs) = STEPS.into_iter().find(fits) {
            let run = |jobs, names| Run { jobs, names };
            return vec![run(LARGEST.len(), first), run(jobs, rest)];
        }
    }
    let jobs = STEPS
        .into_iter()
        .find(|jobs| most(&names, *jobs) + SPARE <= free)
        .unwrap_or(4);
    vec![Run { jobs, names }]
}

/// The largest proofs of a shard and the others, if it has both.
fn split(names: &[String]) -> Option<(Vec<String>, Vec<String>)> {
    let (first, rest): (Vec<String>, Vec<String>) =
        names.iter().cloned().partition(|n| LARGEST.contains(&&**n));
    (!first.is_empty() && !rest.is_empty()).then_some((first, rest))
}

/// The memory, in GiB, of the `jobs` largest of `names`. Kani picks the order
/// itself, so any of them can meet.
fn most(names: &[String], jobs: usize) -> u64 {
    let mut sizes: Vec<u64> = names.iter().map(|n| super::size(n)).collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    sizes.iter().take(jobs).sum()
}

/// The proofs that each of `count` runs of the shard `names` was given.
pub fn given(names: Vec<String>, count: usize) -> Result<Vec<Vec<String>>, String> {
    match (count, split(&names)) {
        (1, _) => Ok(vec![names]),
        (2, Some((first, rest))) => Ok(vec![first, rest]),
        _ => Err(format!("{count} outputs, and no such number of runs")),
    }
}

/// The memory left, in whole GiB, by the text of `/proc/meminfo`.
pub fn free(meminfo: &str) -> Option<u64> {
    let kib = meminfo
        .lines()
        .find_map(|l| l.strip_prefix("MemAvailable:"))?;
    let kib: u64 = kib.trim().strip_suffix(" kB")?.parse().ok()?;
    Some(kib / (1024 * 1024))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use tehas_core::testdir::TestDir;

    fn names(of: &[&str]) -> Vec<String> {
        of.iter().map(|n| n.to_string()).collect()
    }

    fn five() -> Vec<String> {
        let mut five = names(&LARGEST);
        five.insert(2, "proofs::harnesses::k4_person_site".to_string());
        five
    }

    /// The number at once and the count of proofs of each run.
    fn shape(names: Vec<String>, free: u64) -> Vec<(usize, usize)> {
        let plan = plan(names, free);
        plan.iter().map(|r| (r.jobs, r.names.len())).collect()
    }

    #[test]
    fn more_run_at_once_the_more_memory_is_free() {
        // Ten light proofs beside the four largest.
        let light: Vec<String> = (0..10).map(|n| format!("a::p{n}")).collect();
        let all = [names(&LARGEST), light.clone()].concat();
        let largest = most(&names(&LARGEST), 4);
        for (free, want) in [
            (largest + 6 * 8 + 20, vec![(4, 4), (8, 10)]),
            (largest + 6 * 8 + 19, vec![(4, 4), (6, 10)]),
            (largest + 6 * 4 + 20, vec![(4, 4), (4, 10)]),
            // No room for two runs: one, with as many as fit.
            (largest + 6 * 4 + 19, vec![(6, 14)]),
            (largest + 6 * 2 + 20, vec![(6, 14)]),
            (largest + 6 * 2 + 19, vec![(4, 14)]),
            (0, vec![(4, 14)]),
        ] {
            assert_eq!(shape(all.clone(), free), want, "{free}");
        }
        // A shard without the largest is one run.
        for (free, jobs) in [(68, 8), (67, 6), (56, 6), (55, 4), (0, 4)] {
            assert_eq!(shape(light.clone(), free), [(jobs, 10)], "{free}");
        }
        assert_eq!(shape(names(&LARGEST), 400), [(8, 4)]);
        let two = plan(five(), 400);
        assert_eq!(two[0].names, names(&LARGEST));
        assert_eq!(two[1].names, names(&["proofs::harnesses::k4_person_site"]));
    }

    #[test]
    fn a_proof_gets_the_minutes_of_its_run() {
        let minutes = |names: Vec<String>| Run { jobs: 4, names }.minutes();
        assert_eq!(minutes(names(&["a::one", "slice::proofs::two"])), 10);
        let heavy = "proofs::harnesses::k4_person_site";
        assert_eq!(minutes(names(&["a::one", heavy])), 30);
        let both: Vec<u64> = plan(five(), 400).iter().map(Run::minutes).collect();
        assert_eq!(both, [90, 30]);
        // All in one run, where the memory is short.
        assert_eq!(plan(five(), 0)[0].minutes(), 90);
    }

    #[test]
    fn as_many_outputs_as_runs_are_read() {
        assert_eq!(given(five(), 1), Ok(vec![five()]));
        let two: Vec<_> = plan(five(), 400).into_iter().map(|r| r.names).collect();
        assert_eq!(given(five(), 2), Ok(two));
        for n in [0, 3] {
            assert!(given(five(), n).is_err(), "{n}");
        }
        assert!(given(names(&["a::one"]), 2).is_err());
    }

    #[test]
    fn the_free_memory_is_read() {
        let text = |kib: &str| format!("MemTotal:  259 kB\nMemAvailable:   {kib}\nBuffers: 1 kB\n");
        assert_eq!(free(&text("157286400 kB")), Some(150));
        assert_eq!(free(&text("157286399 kB")), Some(149));
        for bad in ["", "many kB", "157286400"] {
            assert_eq!(free(&text(bad)), None, "{bad}");
        }
        assert_eq!(free("MemTotal: 1 kB\n"), None);
        assert!(free(&std::fs::read_to_string("/proc/meminfo").unwrap()).is_some());
    }

    /// The gate's step that runs the proofs, as the runner gets it.
    fn step() -> String {
        let gate = include_str!("../../../../.github/workflows/release-gate.yml");
        let (_, step) = gate.split_once("      - name: the proofs\n").unwrap();
        let (_, run) = step.split_once("        run: |\n").unwrap();
        run.lines()
            .take_while(|l| l.is_empty() || l.starts_with("          "))
            .map(|l| format!("{}\n", l.get(10..).unwrap_or("")))
            .collect()
    }

    /// Stands in for cargo. Each of the two runs waits until the other has
    /// begun, so runs one after the other end 9; a proof named in FAILS fails.
    const CARGO: &str = r#"#!/usr/bin/env bash
case " $* " in
*' list '*) exit 0 ;;
*' kani-shard '*) [ "$FAILS" != shard ] || exit 65; printf '4 90 a::one a::two\n6 10 b::three\n' ;;
*' kani-ran '*) shift "$(($# - 2))"; cat "$1" >"$SEEN/out1"; cat "$2" >"$SEEN/out2"
  [ "$FAILS" != ran ] || exit 65 ;;
*' --exact '*)
  me=1 other=2; case " $* " in *' b::three '*) me=2 other=1 ;; esac
  echo "$*" >"$SEEN/began$me"
  for _ in $(seq 200); do [ ! -e "$SEEN/began$other" ] || break; sleep 0.05; done
  [ -e "$SEEN/began$other" ] || exit 9
  echo "Complete - run $me"
  [ "$FAILS" != "$me" ] || exit 1 ;;
*) echo "not expected: $*" >&2; exit 64 ;;
esac
"#;

    fn run_step(fails: &str) -> (bool, TestDir) {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new("xtask-kani-step");
        let bin = dir.join("bin");
        std::fs::create_dir(&bin).unwrap();
        let cargo = bin.join("cargo");
        std::fs::write(&cargo, CARGO).unwrap();
        std::fs::set_permissions(&cargo, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(dir.join("step"), step()).unwrap();
        let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
        let vars = [
            ("SHARD", "1"),
            ("SHARDS", "2"),
            ("KANI_CRATES", "x y"),
            ("GLIBC_TUNABLES", ""),
            ("FAILS", fails),
            ("PATH", &path),
        ];
        let out = Command::new("bash")
            .args(["-e", "step"])
            .current_dir(&*dir)
            .envs(vars)
            .env("RUNNER_TEMP", &*dir)
            .env("SEEN", &*dir)
            .output()
            .unwrap();
        (out.status.success(), dir)
    }

    fn read(dir: &TestDir, name: &str) -> String {
        std::fs::read_to_string(dir.join(name)).unwrap_or_default()
    }

    #[test]
    fn the_gate_runs_them_side_by_side_and_reads_what_each_wrote() {
        let (good, seen) = run_step("nothing");
        assert!(good);
        let (one, two) = (read(&seen, "began1"), read(&seen, "began2"));
        assert!(
            one.contains("--harness a::one --harness a::two -j 4 "),
            "{one}"
        );
        assert!(two.contains("--harness b::three -j 6 "), "{two}");
        // Each proof has the limit of its run, in minutes.
        for (said, limit) in [(&one, "90m"), (&two, "10m")] {
            let limit = format!(" -Z unstable-options --harness-timeout {limit} ");
            assert!(said.contains(&limit), "{said}");
        }
        assert_eq!(read(&seen, "out1"), "Complete - run 1\n");
        assert_eq!(read(&seen, "out2"), "Complete - run 2\n");
        // They do not build in one folder.
        let folder = |s: &str| {
            let (_, rest) = s.split_once("--target-dir ").unwrap();
            rest.split(' ').next().unwrap().to_string()
        };
        assert_ne!(folder(&one), folder(&two));
    }

    #[test]
    fn the_gate_is_red_when_either_run_or_the_count_fails() {
        for fails in ["1", "2", "ran", "shard"] {
            let (good, seen) = run_step(fails);
            assert!(!good, "{fails}");
            // The count is read all the same: it says which proofs did not end.
            assert_eq!(seen.join("out2").exists(), fails != "shard", "{fails}");
        }
    }
}
