//! The laws that hold a time against a time. A busy machine makes them red, so
//! the roster runs their programs alone, one test after another, before all
//! others, and says so of each by its name.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::lean::{Case, Outcome, Target};

pub struct Law {
    pub package: &'static str,
    /// The test target it is in. None for a test of the package's own library:
    /// a roster runs test targets alone, and scripts/verify.sh runs that one.
    pub target: Option<&'static str>,
    pub name: &'static str,
}

/// The group `timed-laws` of console/.config/nextest.toml, which keeps the same
/// laws apart in the gate. A test holds the two against each other.
pub const LAWS: &[Law] = &[
    Law {
        package: "tehas-core",
        target: None,
        name: "secret::tests::a_long_run_of_token_starts_is_read_in_time",
    },
    Law {
        package: "tehas-core",
        target: None,
        name: "plugin::vetted::tests::a_large_list_merges_and_checks_in_n_log_n",
    },
    Law {
        package: "tehas-core",
        target: Some("page_bound"),
        name: "every_page_at_the_cap_is_vetted_in_bounded_time_and_memory",
    },
    Law {
        package: "tehas-adapter",
        target: None,
        name: "host::answer_tests::a_closer_of_fifty_thousand_keys_is_settled_within_two_seconds",
    },
    Law {
        package: "tehas-adapter-api",
        target: None,
        name: "lend::tests::a_full_watch_reads_a_large_answer_in_one_pass",
    },
    Law {
        package: "tehas-adapter-api",
        target: Some("graphql_laws"),
        name: "a_text_of_many_nested_searches_is_made_and_held_in_bounded_time",
    },
    Law {
        package: "tehas-adapter-api",
        target: Some("graphql_laws"),
        name: "a_text_of_many_searches_of_distinct_variables_is_made_in_bounded_time",
    },
    Law {
        package: "tehas-plugin",
        target: Some("gate_bound"),
        name: "every_page_at_the_cap_is_kept_in_bounded_time_and_memory",
    },
    Law {
        package: "tehas-mcp",
        target: None,
        name:
            "read::serve::tests::the_server_ends_when_its_socket_is_gone_and_not_when_it_comes_back",
    },
    Law {
        package: "tehas-mcp",
        target: Some("read_front"),
        name: "a_client_that_takes_nothing_is_out_two_seconds_after_the_server",
    },
    Law {
        package: "tehas-mcp",
        target: Some("read_front"),
        name: "the_kernel_offers_the_last_bytes_for_ten_seconds",
    },
    Law {
        package: "tehas-mcp",
        target: Some("read_front"),
        name: "with_no_descriptor_left_it_rests_and_goes_on",
    },
];

/// The targets that hold one.
pub fn targets() -> BTreeSet<&'static str> {
    LAWS.iter().filter_map(|l| l.target).collect()
}

/// What the roster says of the laws on time, from the tests of each target.
pub fn said(runs: &[(Target, Vec<Case>)]) -> String {
    let mut s = String::from("lean-roster: laws on time, one after another with no other test:\n");
    for law in LAWS {
        let (package, name) = (law.package, law.name);
        let _ = match law.target {
            None => writeln!(
                s,
                "  {package} {name}: in no test target, so not in a roster"
            ),
            Some(target) => {
                let of = |t: &Target| t.package == package && t.target == target;
                let cases = runs.iter().filter(|(t, _)| of(t)).flat_map(|(_, c)| c);
                let word = match cases.into_iter().find(|c| c.name == name) {
                    Some(c) if c.outcome == Outcome::Passed => "passed",
                    Some(c) if c.outcome == Outcome::Failed => "FAILED",
                    Some(_) => "ignored",
                    None => "did not run",
                };
                writeln!(s, "  {package}::{target} {name}: {word}")
            }
        };
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lean, workspace};
    use std::path::Path;

    /// The tests of the group `timed-laws`, as (package, test), from the text
    /// of nextest's settings. It knows the few words the group is written in
    /// and panics at any other, so that none is passed over.
    fn group(toml: &str) -> BTreeSet<(String, String)> {
        let parts = toml.split("[[profile.default.overrides]]").skip(1);
        let own: Vec<&str> = parts
            .filter(|p| p.contains("test-group = \"timed-laws\""))
            .collect();
        let named = toml.matches("\"timed-laws\"").count();
        assert_eq!(own.len(), named, "the group is named outside an override");
        let mut all = BTreeSet::new();
        for part in own {
            let filter = part.split("\"\"\"").nth(1).expect("a filter of its own");
            let mut package = None;
            let mut rest = filter;
            loop {
                rest = rest.trim_start_matches(|c: char| c.is_whitespace() || "()|&".contains(c));
                if rest.is_empty() {
                    break;
                }
                let (word, after) = rest.split_once('(').expect("a word with its brackets");
                let (of, after) = after.split_once(')').expect("a closed bracket");
                match (word, of.strip_prefix('=')) {
                    ("package", None) => package = Some(of),
                    ("test", Some(name)) => {
                        let package = package.expect("a package before its tests");
                        all.insert((package.to_string(), name.to_string()));
                    }
                    _ => panic!("cannot read {word}({of})"),
                }
                rest = after;
            }
        }
        all
    }

    #[test]
    fn the_laws_are_those_the_gate_keeps_apart() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let toml = std::fs::read_to_string(root.join("console/.config/nextest.toml")).unwrap();
        let ours: BTreeSet<(String, String)> = LAWS
            .iter()
            .map(|l| (l.package.to_string(), l.name.to_string()))
            .collect();
        assert_eq!(
            ours,
            group(&toml),
            "LAWS against console/.config/nextest.toml"
        );

        let json = workspace::cargo_metadata(&root).expect("cargo metadata answers");
        let all = workspace::test_targets(&json).expect("the test targets are read");
        for l in LAWS {
            let law = format!("fn {}()", l.name.rsplit("::").next().unwrap());
            let holds = all.iter().filter(|(package, _, file)| {
                let mut files = lean::module_files(&root.join(file));
                files.insert(root.join(file));
                let read = |f| std::fs::read_to_string(f).unwrap_or_default();
                package == l.package && files.iter().any(|f| read(f).contains(&law))
            });
            let holds: Vec<&str> = holds.map(|(_, target, _)| &**target).collect();
            assert_eq!(holds, Vec::from_iter(l.target), "the targets of {}", l.name);
        }
    }

    #[test]
    fn the_group_is_read_whole_or_not_at_all() {
        let of = |filter: &str| {
            format!(
                "[[profile.default.overrides]]\nfilter = \"\"\"\n{filter}\n\"\"\"\n\
                 test-group = \"timed-laws\"\n"
            )
        };
        let one = of("(package(a) & test(=x::y))\n| (package(b) & (test(=p) | test(=q)))");
        let two = "[[profile.default.overrides]]\nfilter = \"\"\"\npackage(z) & test(=z)\n\"\"\"\n";
        let want = [("a", "x::y"), ("b", "p"), ("b", "q"), ("c", "r")];
        let want: Vec<(String, String)> = want.map(|(p, t)| (p.into(), t.into())).into();
        let text = one + two + &of("package(c) & test(=r)");
        assert_eq!(Vec::from_iter(group(&text)), want);
        for filter in [
            "package(a) & test(~x)",
            "package(a) & binary(b)",
            "not test(=x)",
        ] {
            let text = of(filter);
            assert!(
                std::panic::catch_unwind(|| group(&text)).is_err(),
                "{filter}"
            );
        }
    }

    #[test]
    fn each_law_is_named_with_how_it_went_or_that_it_did_not_run() {
        let target = Target {
            package: "tehas-adapter-api".into(),
            target: "graphql_laws".into(),
            file: String::new(),
        };
        let of: Vec<usize> = (0..LAWS.len())
            .filter(|at| LAWS[*at].target == Some("graphql_laws"))
            .collect();
        let case = Case {
            name: LAWS[of[0]].name.into(),
            outcome: Outcome::Failed,
        };
        let said = said(&[(target, vec![case])]);
        let lines: Vec<&str> = said.lines().skip(1).collect();
        assert_eq!(lines.len(), LAWS.len(), "{said}");
        for (line, law) in lines.iter().zip(LAWS) {
            assert!(
                line.contains(law.package) && line.contains(law.name),
                "{line}"
            );
        }
        assert!(lines[0].ends_with("not in a roster") && lines[1].ends_with("not in a roster"));
        assert!(lines[of[0]].ends_with(": FAILED"), "{said}");
        assert!(lines[of[1]].ends_with(": did not run"), "{said}");
    }
}
