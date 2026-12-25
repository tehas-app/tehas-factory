//! kani-shard: the share of the Kani harnesses that one runner of the
//! release gate's proofs job checks. It reads the `kani-list.json` that
//! `cargo kani list --format json` writes and prints the names of shard
//! `<index>` of `<count>`, one per line, for `--exact --harness`.
//!
//! The heavy proofs run together on the first shard, whose runner has the
//! memory for it. The others are sorted and dealt out in turn over the shards
//! after it, or stay on the first when it is the only one, so every harness is
//! in exactly one shard and the harnesses of one module spread over the later
//! ones. A list that does not add up to its own totals is refused, and so are a
//! list without a group of heavy proofs and a shard with no harness: a harness
//! left out would pass unchecked.

use std::collections::BTreeSet;

/// The table proofs on a person's session, a cycle's of the scope rule (K4), and
/// a cycle's two others of the writes on the code host, by the start of their
/// names: the
/// proofs that take more than 6 GB of memory each are all among them. A new
/// proof that takes more belongs here.
const HEAVY: [&str; 6] = [
    "proofs::harnesses::k3_cycle_code_host_writes",
    "proofs::harnesses::k4_cycle_",
    "proofs::harnesses::k5_cycle_code_host_writes",
    "proofs::harnesses::k3_person_",
    "proofs::harnesses::k4_person_",
    "proofs::harnesses::k5_person_",
];

/// The names of shard `index` (1-based) of `count`, from the text of a
/// `kani-list.json`.
pub fn shard(list: &str, index: usize, count: usize) -> Result<Vec<String>, String> {
    deal(list, index, count, &HEAVY)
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
    let v: serde_json::Value =
        serde_json::from_str(list).map_err(|e| format!("not a kani list: {e}"))?;
    let mut names = BTreeSet::new();
    let mut listed = 0;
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
                names.insert(n.to_string());
                listed += 1;
            }
        }
        total += v
            .get("totals")
            .and_then(|t| t.get(kind))
            .and_then(|t| t.as_u64())
            .ok_or_else(|| format!("the list has no total of {kind}"))?;
    }
    if listed != total {
        return Err(format!(
            "the list names {listed} harnesses, its totals say {total}"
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

    /// The size, in GB, above which a proof is heavy.
    const LIGHT_GB: u32 = 6;

    /// The largest proofs, with the memory each took at its peak, in GB.
    const MEASURED: [(&str, u32); 26] = [
        ("proofs::harnesses::k4_person_ticket_writes", 25),
        ("proofs::harnesses::k4_person_code_host", 23),
        ("proofs::harnesses::k4_person_code_host_writes", 21),
        ("proofs::harnesses::k4_person_tickets", 12),
        ("proofs::harnesses::k4_person_blueprint_writes", 11),
        ("proofs::harnesses::k4_person_blueprints", 10),
        ("proofs::harnesses::k4_person_runs", 9),
        ("proofs::harnesses::k5_person_ticket_writes", 8),
        ("proofs::harnesses::k3_person_ticket_writes", 8),
        ("proofs::harnesses::k5_person_code_host", 7),
        ("proofs::harnesses::k3_person_code_host", 7),
        ("proofs::harnesses::k4_cycle_code_host_writes", 12),
        ("proofs::harnesses::k4_cycle_blueprint_writes", 11),
        ("proofs::harnesses::k4_cycle_ticket_writes", 11),
        ("proofs::harnesses::k4_cycle_blueprints", 10),
        ("proofs::harnesses::k4_cycle_board", 10),
        ("proofs::harnesses::k4_cycle_code_host", 10),
        ("proofs::harnesses::k4_cycle_credential", 10),
        ("proofs::harnesses::k4_cycle_identity", 10),
        ("proofs::harnesses::k4_cycle_mint", 10),
        ("proofs::harnesses::k4_cycle_runs", 10),
        ("proofs::harnesses::k4_cycle_site", 10),
        ("proofs::harnesses::k4_cycle_tickets", 10),
        ("proofs::harnesses::k3_cycle_code_host_writes", 7),
        ("proofs::harnesses::k5_cycle_code_host_writes", 7),
        ("proofs::harnesses::k4_turn_code_host_writes", 6),
    ];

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

    /// Every table proof that forge-supervise/src/proofs.rs names.
    fn table() -> Vec<String> {
        include_str!("../../forge-supervise/src/proofs.rs")
            .lines()
            .filter_map(|l| l.trim().strip_suffix(';')?.split_once(" = "))
            .map(|(names, _)| names.split(' ').collect::<Vec<_>>())
            .filter(|n| n.len() == 3 && n.iter().all(|n| n.starts_with('k')))
            .flatten()
            .map(|n| format!("proofs::harnesses::{n}"))
            .collect()
    }

    #[test]
    fn the_real_heavy_proofs_exist_and_the_table_is_shared_out_once() {
        let names = table();
        // Three properties, of three sessions on twelve ports.
        assert_eq!(names.len(), 3 * 3 * 12, "{names:?}");
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let l = list(&[("forge-supervise/src/proofs.rs", &refs)], refs.len());
        let (one, two) = (shard(&l, 1, 2).unwrap(), shard(&l, 2, 2).unwrap());
        let mut all = [one.clone(), two.clone()].concat();
        all.sort();
        let mut want = names.clone();
        want.sort();
        assert_eq!(all, want);
        for (n, gb) in MEASURED {
            assert!(names.iter().any(|x| x == n), "no proof {n}");
            assert!(
                gb <= LIGHT_GB || !two.iter().any(|x| x == n),
                "{n}: {gb} GB"
            );
        }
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
