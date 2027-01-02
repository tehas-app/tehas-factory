//! kani-shard: the share of the Kani harnesses that one runner of the
//! release gate's proofs job checks. It reads the `kani-list.json` that
//! `cargo kani list --format json` writes and prints the names of shard
//! `<index>` of `<count>`, for `--exact --harness`. A list that
//! is not the proofs of the sources (`tree`), each as often, is refused, and so
//! are sources whose proofs are not the ones the repository names (`named`).
//!
//! kani-shard prints a line for each run of `cargo kani` that checks the shard
//! (`runs`): two beside each other where the machine has the memory, else one.
//! The line has how many proofs the run checks at once, the minutes that one
//! of them may take, and their names.
//!
//! kani-ran: whether the runs of that shard checked what they were given. It
//! reads what each `cargo kani` wrote (`ran`): each proof of the shard ran, once,
//! and ended SUCCESSFUL.
//!
//! The heavy proofs run together on the first shard, whose runner has the
//! memory for it. The others are sorted and dealt out in turn over the shards
//! after it, or stay on the first when it is the only one, so every harness is
//! in exactly one shard and the harnesses of one module spread over the later
//! ones. A list that does not add up to its own totals is refused, and so are a
//! list without a group of heavy proofs and a shard with no harness: a harness
//! left out would pass unchecked.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

mod named;
mod ran;
mod runs;
mod tree;

pub use named::FILE;
pub use runs::{free, plan};
pub use tree::Proof;

/// The table proofs on a person's session, a cycle's of the scope rule (K4), and
/// a cycle's two others of the writes on the code host, by the start of their
/// names: the proofs that take more than 6 GiB of memory each are all among
/// them. A new proof that takes more belongs here.
const HEAVY: [&str; 6] = [
    "proofs::harnesses::k3_cycle_code_host_writes",
    "proofs::harnesses::k4_cycle_",
    "proofs::harnesses::k5_cycle_code_host_writes",
    "proofs::harnesses::k3_person_",
    "proofs::harnesses::k4_person_",
    "proofs::harnesses::k5_person_",
];

/// The memory, in GiB, that a proof without a row in `MEASURED` takes at most.
const LIGHT: u64 = 6;

/// Every proof that `HEAVY` names, and the largest beside them, with the
/// memory each took at its peak, in GiB, rounded up.
const MEASURED: [(&str, u64); 51] = [
    ("proofs::harnesses::k4_person_code_host", 27),
    ("proofs::harnesses::k4_person_ticket_writes", 26),
    ("proofs::harnesses::k4_person_code_host_writes", 22),
    ("proofs::harnesses::k4_person_tickets", 17),
    ("proofs::harnesses::k4_person_blueprints", 13),
    ("proofs::harnesses::k4_cycle_code_host_writes", 11),
    ("proofs::harnesses::k4_cycle_ticket_writes", 11),
    ("proofs::harnesses::k4_person_blueprint_writes", 11),
    ("proofs::harnesses::k4_cycle_blueprint_writes", 10),
    ("proofs::harnesses::k4_cycle_blueprints", 10),
    ("proofs::harnesses::k4_cycle_board", 10),
    ("proofs::harnesses::k4_cycle_code_host", 10),
    ("proofs::harnesses::k4_cycle_credential", 10),
    ("proofs::harnesses::k4_cycle_identity", 10),
    ("proofs::harnesses::k4_cycle_mint", 10),
    ("proofs::harnesses::k4_cycle_runs", 10),
    ("proofs::harnesses::k4_cycle_site", 10),
    ("proofs::harnesses::k4_cycle_tickets", 10),
    ("proofs::harnesses::k3_person_code_host", 9),
    ("proofs::harnesses::k3_person_ticket_writes", 9),
    ("proofs::harnesses::k4_person_runs", 9),
    ("proofs::harnesses::k5_person_code_host", 9),
    ("proofs::harnesses::k5_person_ticket_writes", 9),
    ("proofs::harnesses::k3_cycle_code_host_writes", 7),
    ("proofs::harnesses::k3_person_code_host_writes", 7),
    ("proofs::harnesses::k4_person_identity", 7),
    ("proofs::harnesses::k5_person_code_host_writes", 7),
    ("proofs::harnesses::k3_person_tickets", 6),
    ("proofs::harnesses::k4_person_site", 6),
    ("proofs::harnesses::k4_turn_code_host_writes", 6),
    ("proofs::harnesses::k5_cycle_code_host_writes", 6),
    ("proofs::harnesses::k5_person_tickets", 6),
    ("proofs::harnesses::k3_person_blueprints", 4),
    ("proofs::harnesses::k5_person_blueprints", 4),
    ("proofs::harnesses::k3_person_blueprint_writes", 3),
    ("proofs::harnesses::k5_person_blueprint_writes", 3),
    ("proofs::harnesses::k5_person_runs", 3),
    ("proofs::harnesses::k3_person_identity", 2),
    ("proofs::harnesses::k3_person_runs", 2),
    ("proofs::harnesses::k5_person_identity", 2),
    ("proofs::harnesses::k3_person_board", 1),
    ("proofs::harnesses::k3_person_credential", 1),
    ("proofs::harnesses::k3_person_mint", 1),
    ("proofs::harnesses::k3_person_site", 1),
    ("proofs::harnesses::k4_person_board", 1),
    ("proofs::harnesses::k4_person_credential", 1),
    ("proofs::harnesses::k4_person_mint", 1),
    ("proofs::harnesses::k5_person_board", 1),
    ("proofs::harnesses::k5_person_credential", 1),
    ("proofs::harnesses::k5_person_mint", 1),
    ("proofs::harnesses::k5_person_site", 1),
];

/// The memory, in GiB, that `name` takes at its peak.
fn size(name: &str) -> u64 {
    MEASURED.iter().find(|m| m.0 == name).map_or(LIGHT, |m| m.1)
}

/// The proofs of the sources of the checkout at `root`, which its list names,
/// each of them and no other.
pub fn sources(root: &Path) -> Result<Vec<Proof>, String> {
    let tree = tree::of(&root.join("console"))?;
    let list = std::fs::read_to_string(root.join(FILE)).map_err(|e| format!("{FILE}: {e}"))?;
    named::held(&list, &tree)?;
    Ok(tree)
}

/// The names of shard `index` (1-based) of `count`, from the text of a
/// `kani-list.json` that lists the proofs of the sources, `tree`, and no other.
pub fn shard(
    list: &str,
    tree: &[Proof],
    index: usize,
    count: usize,
) -> Result<Vec<String>, String> {
    of_the_tree(list, tree)?;
    deal(list, index, count, &HEAVY)
}

/// Holds `outs`, what each run of `cargo kani` wrote as it checked a shard, to
/// the run's proofs: each ran, once, and ended SUCCESSFUL. Says how many they are.
pub fn ran(
    list: &str,
    tree: &[Proof],
    index: usize,
    count: usize,
    outs: &[String],
) -> Result<usize, String> {
    let names = shard(list, tree, index, count)?;
    // A name that two crates hold runs in both.
    let all: Vec<String> = listed(list)?.into_iter().map(|(_, n)| n).collect();
    let (mut count, mut wrong) = (0, Vec::new());
    for (names, out) in runs::given(names, outs.len())?.iter().zip(outs) {
        let want: Vec<String> = all.iter().filter(|n| names.contains(n)).cloned().collect();
        wrong.extend(ran::held(&want, out).err());
        count += want.len();
    }
    if wrong.is_empty() {
        Ok(count)
    } else {
        Err(wrong.join("\n"))
    }
}

/// Refuses a list that misses a proof of the sources, or has one they do not.
fn of_the_tree(list: &str, tree: &[Proof]) -> Result<(), String> {
    let count = |proofs: &[Proof]| {
        let mut n: BTreeMap<Proof, usize> = BTreeMap::new();
        for p in proofs {
            *n.entry(p.clone()).or_default() += 1;
        }
        n
    };
    let (kani, tree) = (count(&listed(list)?), count(tree));
    let mut wrong = Vec::new();
    for p in kani.keys().chain(tree.keys()).collect::<BTreeSet<_>>() {
        let of = |n: &BTreeMap<Proof, usize>| n.get(p).copied().unwrap_or(0);
        if of(&kani) != of(&tree) {
            wrong.push(format!(
                "{} of {}: {} in the sources, {} in Kani's list",
                p.1,
                p.0,
                of(&tree),
                of(&kani)
            ));
        }
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("\n"))
    }
}

fn deal(list: &str, index: usize, count: usize, heavy: &[&str]) -> Result<Vec<String>, String> {
    if count == 0 || index == 0 || index > count {
        return Err(format!("no shard {index} of {count}"));
    }
    let names = harnesses(list)?;
    if let Some(gone) = heavy
        .iter()
        .find(|h| !names.iter().any(|n| n.starts_with(**h)))
    {
        return Err(format!("the list has no {gone}..., which HEAVY names"));
    }
    let (first, rest): (Vec<String>, Vec<String>) = names
        .into_iter()
        .partition(|n| count == 1 || heavy.iter().any(|h| n.starts_with(h)));
    let mine: Vec<String> = if index == 1 {
        first
    } else {
        rest.into_iter()
            .skip(index - 2)
            .step_by(count - 1)
            .collect()
    };
    if mine.is_empty() {
        return Err(format!("shard {index} of {count} has no harness"));
    }
    Ok(mine)
}

/// Every harness the list names, sorted, each once. Two crates can hold a
/// harness of the same path; `--exact --harness` checks both.
fn harnesses(list: &str) -> Result<BTreeSet<String>, String> {
    Ok(listed(list)?.into_iter().map(|(_, n)| n).collect())
}

/// Every harness the list names, with its file, as often as it is there.
fn listed(list: &str) -> Result<Vec<Proof>, String> {
    let v: serde_json::Value =
        serde_json::from_str(list).map_err(|e| format!("not a kani list: {e}"))?;
    let mut names = Vec::new();
    let mut total = 0;
    for kind in ["standard-harnesses", "contract-harnesses"] {
        let files = v
            .get(kind)
            .and_then(|f| f.as_object())
            .ok_or_else(|| format!("the list has no {kind}"))?;
        for (file, ns) in files {
            let ns = ns
                .as_array()
                .ok_or_else(|| format!("{kind} of {file} is not a list"))?;
            for n in ns {
                let n = n
                    .as_str()
                    .filter(|n| !n.is_empty())
                    .ok_or_else(|| format!("a harness of {file} has no name"))?;
                names.push((file.clone(), n.to_string()));
            }
        }
        total += v
            .get("totals")
            .and_then(|t| t.get(kind))
            .and_then(|t| t.as_u64())
            .ok_or_else(|| format!("the list has no total of {kind}"))?;
    }
    if names.len() as u64 != total {
        return Err(format!(
            "the list names {} harnesses, its totals say {total}",
            names.len()
        ));
    }
    if names.is_empty() {
        return Err("the list has no harness".to_string());
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(std: &[(&str, &[&str])], total: usize) -> String {
        let files: serde_json::Map<String, serde_json::Value> = std
            .iter()
            .map(|(f, ns)| (f.to_string(), serde_json::json!(ns)))
            .collect();
        serde_json::json!({
            "kani-version": "0.68.0",
            "file-version": "0.1",
            "standard-harnesses": files,
            "contract-harnesses": {},
            "contracts": [],
            "totals": {"standard-harnesses": total, "contract-harnesses": 0, "functions-under-contract": 0},
        })
        .to_string()
    }

    fn seven() -> String {
        list(
            &[
                ("core/src/slice.rs", &["slice::b", "slice::a", "slice::c"]),
                ("attach/src/zip.rs", &["zip::a", "zip::b"]),
                ("dispatch/src/place.rs", &["place::a", "place::b"]),
            ],
            7,
        )
    }

    #[test]
    fn the_shards_hold_every_harness_once() {
        let l = seven();
        for count in 1..=7 {
            let mut all: Vec<String> = (1..=count)
                .flat_map(|i| deal(&l, i, count, &["place::a"]).unwrap())
                .collect();
            all.sort();
            let want: Vec<String> = harnesses(&l).unwrap().into_iter().collect();
            assert_eq!(all, want, "{count} shards");
        }
    }

    #[test]
    fn a_module_spreads_over_the_later_shards() {
        let l = seven();
        let h = ["place::a"];
        // The others, sorted: place::b slice::a slice::b slice::c zip::a zip::b
        assert_eq!(deal(&l, 1, 3, &h).unwrap(), ["place::a"]);
        assert_eq!(
            deal(&l, 2, 3, &h).unwrap(),
            ["place::b", "slice::b", "zip::a"]
        );
        assert_eq!(
            deal(&l, 3, 3, &h).unwrap(),
            ["slice::a", "slice::c", "zip::b"]
        );
    }

    #[test]
    fn the_heavy_proofs_run_together_on_the_first_shard() {
        let l = seven();
        let h = ["slice::", "zip::a"];
        assert_eq!(
            deal(&l, 1, 2, &h).unwrap(),
            ["slice::a", "slice::b", "slice::c", "zip::a"]
        );
        assert_eq!(
            deal(&l, 2, 2, &h).unwrap(),
            ["place::a", "place::b", "zip::b"]
        );
        assert_eq!(deal(&l, 1, 1, &h).unwrap().len(), 7);
    }

    #[test]
    fn a_list_without_a_heavy_proof_is_refused() {
        let l = seven();
        for i in [1, 2] {
            assert_eq!(
                deal(&l, i, 2, &["slice::renamed"]),
                Err("the list has no slice::renamed..., which HEAVY names".to_string())
            );
        }
    }

    /// The proofs of this workspace's sources.
    fn sources() -> Vec<Proof> {
        tree::of(&Path::new(env!("CARGO_MANIFEST_DIR")).join("..")).unwrap()
    }

    #[test]
    fn the_proofs_of_the_sources_are_the_ones_the_repository_names() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        assert_eq!(
            super::sources(&root).unwrap_or_else(|e| panic!("{e}")),
            sources()
        );
    }

    /// The list Kani writes of `proofs`.
    fn list_of(proofs: &[Proof]) -> String {
        let mut files: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (file, name) in proofs {
            files.entry(file).or_default().push(name);
        }
        let files: Vec<(&str, &[&str])> = files.iter().map(|(f, n)| (*f, &n[..])).collect();
        list(&files, proofs.len())
    }

    #[test]
    fn every_proof_of_the_sources_is_in_one_shard_and_the_heavy_ones_in_the_first() {
        let tree = sources();
        let l = list_of(&tree);
        let (one, two) = (
            shard(&l, &tree, 1, 2).unwrap(),
            shard(&l, &tree, 2, 2).unwrap(),
        );
        let mut all = [one, two.clone()].concat();
        all.sort();
        let mut want: Vec<String> = tree.into_iter().map(|(_, n)| n).collect();
        want.sort();
        want.dedup();
        assert_eq!(all, want);
        for (n, gib) in MEASURED {
            assert!(want.iter().any(|x| x == n), "no proof {n}");
            assert!(
                gib <= super::LIGHT || !two.iter().any(|x| x == n),
                "{n}: {gib} GiB"
            );
        }
    }

    /// A proof with no row counts as light, so a heavy one needs its row.
    #[test]
    fn every_proof_that_is_named_heavy_is_measured() {
        let heavy: Vec<String> = sources()
            .into_iter()
            .map(|(_, n)| n)
            .filter(|n| HEAVY.iter().any(|h| n.starts_with(h)))
            .collect();
        assert!(!heavy.is_empty());
        for n in heavy {
            assert!(
                MEASURED.iter().any(|m| m.0 == n),
                "{n} is named in HEAVY and has no row in MEASURED"
            );
        }
    }

    /// What the largest proofs that can meet take: Kani picks the order.
    fn most(plan: &[runs::Run]) -> u64 {
        let of = |r: &runs::Run| {
            let mut sizes: Vec<u64> = r.names.iter().map(|n| size(n)).collect();
            sizes.sort_unstable_by(|a, b| b.cmp(a));
            sizes.iter().take(r.jobs).sum::<u64>()
        };
        plan.iter().map(of).sum()
    }

    #[test]
    fn the_largest_proofs_that_can_meet_fit_the_free_memory() {
        let tree = sources();
        let l = list_of(&tree);
        for index in [1, 2] {
            let names = shard(&l, &tree, index, 2).unwrap();
            for free in 0..400 {
                let plan = plan(names.clone(), free);
                // The least there is: four at once, whatever is free.
                let least = plan.len() == 1 && plan[0].jobs == 4;
                assert!(
                    least || most(&plan) + 20 <= free,
                    "shard {index}: {} GiB of {free}",
                    most(&plan)
                );
            }
        }
    }

    #[test]
    fn the_manual_names_the_memory_each_way_asks_for() {
        let page = include_str!("../../../host/docs/operating.md");
        let page = page.split_whitespace().collect::<Vec<_>>().join(" ");
        let tree = sources();
        let l = list_of(&tree);
        for (index, free, jobs, says) in [
            (1, 180, &[4, 6][..], "180 GiB or more free, six"),
            (1, 160, &[4, 4], "160 GiB or more, four"),
            (1, 100, &[4], "100 GiB is the least"),
            (2, 70, &[8], "70 GiB or more free it checks eight"),
            (2, 30, &[4], "30 GiB is the least"),
        ] {
            assert!(page.contains(says), "operating.md does not say: {says}");
            let plan = plan(shard(&l, &tree, index, 2).unwrap(), free);
            let got: Vec<usize> = plan.iter().map(|r| r.jobs).collect();
            assert_eq!(got, jobs, "shard {index} with {free} GiB");
            assert!(most(&plan) <= free, "shard {index}: {free} GiB");
        }
    }

    #[test]
    fn a_list_that_is_not_the_sources_is_refused_by_name() {
        let tree = sources();
        assert_eq!(of_the_tree(&list_of(&tree), &tree), Ok(()));
        let (file, name) = tree[0].clone();
        let less = list_of(&tree[1..]);
        for (index, count) in [(1, 1), (1, 2), (2, 2)] {
            assert_eq!(
                shard(&less, &tree, index, count),
                Err(format!(
                    "{name} of {file}: 1 in the sources, 0 in Kani's list"
                ))
            );
        }
        assert_eq!(
            shard(&list_of(&tree), &tree[1..], 1, 2),
            Err(format!(
                "{name} of {file}: 0 in the sources, 1 in Kani's list"
            ))
        );
        let mut twice = tree.clone();
        twice.push(tree[0].clone());
        assert_eq!(
            shard(&list_of(&twice), &tree, 1, 2),
            Err(format!(
                "{name} of {file}: 1 in the sources, 2 in Kani's list"
            ))
        );
    }

    /// What Kani writes when it runs `names`, one after the other.
    fn output(names: &[String]) -> String {
        let mut out = String::new();
        for n in names {
            out += &format!("Thread 0: Checking harness {n}...\nThread 0: \n");
            out += "VERIFICATION RESULT:\nVERIFICATION:- SUCCESSFUL\n";
        }
        let n = names.len();
        out + &format!("Complete - {n} successfully verified harnesses, 0 failures, {n} total.\n")
    }

    #[test]
    fn a_shard_is_held_to_what_ran() {
        let tree = sources();
        let l = list_of(&tree);
        let mut counted = 0;
        for index in [1, 2] {
            let names = shard(&l, &tree, index, 2).unwrap();
            let n = ran(&l, &tree, index, 2, &[output(&names)]).unwrap();
            assert_eq!(n, names.len());
            counted += n;
            let why = ran(&l, &tree, index, 2, &[output(&names[1..])]).unwrap_err();
            assert!(
                why.starts_with(&format!("{} did not run\n", names[0])),
                "{why}"
            );
        }
        assert_eq!(counted, tree.len());
    }

    #[test]
    fn a_shard_of_two_runs_is_held_to_both() {
        let tree = sources();
        let l = list_of(&tree);
        let names = shard(&l, &tree, 1, 2).unwrap();
        let two = runs::given(names.clone(), 2).unwrap();
        let mut all = two.concat();
        all.sort();
        assert_eq!((two.len(), &all), (2, &names));
        let outs: Vec<String> = two.iter().map(|r| output(r)).collect();
        assert_eq!(ran(&l, &tree, 1, 2, &outs), Ok(names.len()));
        // A proof short in the second, and the outputs the wrong way round.
        let short = [outs[0].clone(), output(&two[1][1..])];
        let why = ran(&l, &tree, 1, 2, &short).unwrap_err();
        assert!(
            why.starts_with(&format!("{} did not run\n", two[1][0])),
            "{why}"
        );
        let turned = [outs[1].clone(), outs[0].clone()];
        assert!(ran(&l, &tree, 1, 2, &turned).is_err());
    }

    #[test]
    fn a_name_that_two_crates_hold_runs_in_both() {
        let tree: Vec<Proof> = ["a/src/p.rs", "b/src/p.rs"]
            .map(|f| (f.to_string(), "p::x".to_string()))
            .into();
        let l = list_of(&tree);
        let twice = output(&["p::x".to_string(), "p::x".to_string()]);
        let want: Vec<String> = listed(&l).unwrap().into_iter().map(|(_, n)| n).collect();
        assert_eq!(ran::held(&want, &twice), Ok(()));
        assert_eq!(deal(&l, 1, 1, &[]).unwrap(), ["p::x"]);
    }

    #[test]
    fn contract_harnesses_are_shared_out_too() {
        let l = serde_json::json!({
            "standard-harnesses": {"a.rs": ["a::x"]},
            "contract-harnesses": {"b.rs": ["b::y"]},
            "totals": {"standard-harnesses": 1, "contract-harnesses": 1},
        })
        .to_string();
        assert_eq!(deal(&l, 1, 2, &["a::"]).unwrap(), ["a::x"]);
        assert_eq!(deal(&l, 2, 2, &["a::"]).unwrap(), ["b::y"]);
    }

    #[test]
    fn a_name_in_two_crates_is_given_once() {
        let l = list(&[("a/src/m.rs", &["m::x"]), ("b/src/m.rs", &["m::x"])], 2);
        assert_eq!(deal(&l, 1, 1, &[]).unwrap(), ["m::x"]);
    }

    #[test]
    fn a_shard_out_of_range_is_refused() {
        let l = seven();
        for (i, n) in [(0, 2), (3, 2), (1, 0)] {
            assert_eq!(deal(&l, i, n, &[]), Err(format!("no shard {i} of {n}")));
        }
    }

    #[test]
    fn an_empty_shard_is_refused() {
        let l = list(&[("a.rs", &["a::x", "a::y"])], 2);
        assert_eq!(
            deal(&l, 3, 3, &["a::x"]),
            Err("shard 3 of 3 has no harness".to_string())
        );
    }

    #[test]
    fn a_list_that_does_not_add_up_is_refused() {
        let l = list(&[("a.rs", &["a::x"])], 2);
        assert_eq!(
            deal(&l, 1, 1, &[]),
            Err("the list names 1 harnesses, its totals say 2".to_string())
        );
    }

    #[test]
    fn a_broken_list_is_refused() {
        assert!(deal("{", 1, 1, &[])
            .unwrap_err()
            .starts_with("not a kani list"));
        assert_eq!(
            deal("{}", 1, 1, &[]),
            Err("the list has no standard-harnesses".to_string())
        );
        let l = list(&[], 0);
        assert_eq!(
            deal(&l, 1, 1, &[]),
            Err("the list has no harness".to_string())
        );
        let l = serde_json::json!({
            "standard-harnesses": {"a.rs": [""]},
            "contract-harnesses": {},
            "totals": {"standard-harnesses": 1, "contract-harnesses": 0},
        })
        .to_string();
        assert_eq!(
            deal(&l, 1, 1, &[]),
            Err("a harness of a.rs has no name".to_string())
        );
    }
}
