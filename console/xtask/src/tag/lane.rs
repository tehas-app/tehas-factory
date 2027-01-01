//! The release gate on the speed lane: `.github/workflows/release-gate.yml`,
//! run on a `[self-hosted, speedlane]` runner. A run gates the commit its
//! input names, and its title says which (`release-gate <commit>`): the run's
//! own head is the branch it was started on, which can be another commit.
//!
//! tag-release trusts a green run on the exact commit it tags, started from
//! the branch it tags: main for a release candidate or a final. A run
//! started from another branch ran that branch's copy of the workflow, which
//! may gate nothing, so it never counts. Nor does one whose copy, at the run's
//! own head, is another blob than the one of the commit it gates: the branch
//! may have moved on, or another ref may have its name. The release workflow asks the same
//! before it builds, and takes every run that counts here: tests/gated holds
//! the cases of both. With no run that counts, it starts one with `gh workflow run`
//! from the branch it tags and waits for it, up to a bound.
//!
//! An alpha or a beta needs no Kani proofs and no property tests at their
//! larger number: its run is started with `proofs=false` and titled
//! `release-gate <commit> without proofs`. Such a run gates only an alpha
//! or a beta; any other release needs a run with both.

use serde_json::Value;

pub const WORKFLOW: &str = "release-gate.yml";

/// One run of the workflow, as `gh run list --json` gives it.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub id: u64,
    pub title: String,
    /// The branch the run was started from, by its short name.
    pub branch: String,
    /// The commit the run was started on: its workflow file is that one's.
    pub head: String,
    pub status: String,
    pub conclusion: String,
    pub url: String,
}

/// The title of a run that gates `commit`, with the proofs and the property
/// tests at their larger number or without them. A release candidate or a
/// final takes only the first, so a run started before the property tests
/// joined the gate never gates one.
pub fn title(commit: &str, proofs: bool) -> String {
    if proofs {
        format!("release-gate {commit} with proofs and property tests")
    } else {
        format!("release-gate {commit} without proofs")
    }
}

/// The fields `parse` reads.
pub const FIELDS: &str = "databaseId,displayTitle,headBranch,headSha,status,conclusion,url";

/// The runs of `gh run list --json FIELDS`. None when the text is not a list
/// of them.
pub fn parse(json: &str) -> Option<Vec<Run>> {
    let v: Value = serde_json::from_str(json).ok()?;
    let text = |r: &Value, k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    v.as_array()?
        .iter()
        .map(|r| {
            Some(Run {
                id: r.get("databaseId")?.as_u64()?,
                title: text(r, "displayTitle"),
                branch: text(r, "headBranch"),
                head: text(r, "headSha"),
                status: text(r, "status"),
                conclusion: text(r, "conclusion"),
                url: text(r, "url"),
            })
        })
        .collect()
}

/// What the runs say of one commit.
#[derive(Debug, PartialEq)]
pub enum Verdict {
    /// A run passed: its URL.
    Green(String),
    /// A run has not ended: its URL.
    Running(String),
    /// Every run that ended failed: the newest one's URL.
    Red(String),
    /// None ran the commit's own workflow file: the newest one's URL.
    Other(String),
    /// The same, but the file of this one could not be read.
    Unread(String),
    /// No run gates the commit.
    Missing,
}

/// The verdict of the runs that gate `commit`, are newer than `after` and
/// were started from the branch `from`, the one tag-release tags and starts
/// its own run from. With `proofs`, a run without them does not
/// count. `same` says whether the workflow file at a run's head is the one of
/// `commit`, None when it cannot be read; every run is asked for its own, and
/// one with another file does not count. A run's status and conclusion are its
/// newest attempt's, so a red run whose failed jobs passed on a rerun is green.
pub fn judge(
    runs: &[Run],
    commit: &str,
    after: u64,
    proofs: bool,
    from: &str,
    same: impl Fn(&str) -> Option<bool>,
) -> Verdict {
    let full = title(commit, true);
    let bare = title(commit, false);
    let mut all: Vec<(&Run, Option<bool>)> = runs
        .iter()
        .filter(|r| r.id > after && (r.title == full || (!proofs && r.title == bare)))
        .filter(|r| r.branch == from)
        .map(|r| (r, same(&r.head)))
        .collect();
    all.sort_by_key(|(r, _)| std::cmp::Reverse(r.id));
    let with = |file: Option<bool>| all.iter().filter(move |(_, f)| *f == file);
    let mine: Vec<&Run> = with(Some(true)).map(|(r, _)| *r).collect();
    if let Some(r) = mine
        .iter()
        .find(|r| r.status == "completed" && r.conclusion == "success")
    {
        return Verdict::Green(r.url.clone());
    }
    if let Some(r) = mine.iter().find(|r| r.status != "completed") {
        return Verdict::Running(r.url.clone());
    }
    if let Some(r) = mine.first() {
        return Verdict::Red(r.url.clone());
    }
    if let Some((r, _)) = with(None).next() {
        return Verdict::Unread(r.url.clone());
    }
    match all.first() {
        Some((r, _)) => Verdict::Other(r.url.clone()),
        None => Verdict::Missing,
    }
}

/// How the lane ended for the commit.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// A green run: its URL.
    Green(String),
    /// The run it started or waited on failed: its URL.
    Red(String),
    /// The run it started ran another workflow file than the commit's.
    Other(String),
    /// The workflow file of the run it started could not be read.
    Unread(String),
    /// The bound passed first; the URL of a run seen, if any.
    TimedOut(Option<String>),
    /// gh could not list the runs.
    NoList,
    /// gh could not start a run.
    NoStart,
}

/// The lane for one commit: `judge` says what the runs newer than one of them
/// say of it ([`judge`]), `list` gives the workflow's runs, `start` starts one, `wait` waits between looks and says false once the bound has passed.
/// A green run already there is taken at once; one that has not ended is
/// waited for; with neither (none, or only red ones, or ones with another
/// workflow file) a run is started and
/// waited for. A run it waited for that fails is the answer: it starts no
/// second one, nor does it wait for one that cannot count, as when the branch
/// got another workflow file before the start.
pub fn gate(
    judge: impl Fn(&[Run], u64) -> Verdict,
    mut list: impl FnMut() -> Option<Vec<Run>>,
    start: impl FnOnce() -> bool,
    mut wait: impl FnMut() -> bool,
    mut say: impl FnMut(&str),
) -> Outcome {
    let Some(runs) = list() else {
        return Outcome::NoList;
    };
    let mut after = 0;
    let mut seen = None;
    match judge(&runs, 0) {
        Verdict::Green(url) => return Outcome::Green(url),
        Verdict::Running(url) => {
            say(&format!("waiting for the release gate: {url}"));
            seen = Some(url);
        }
        unfit => {
            match unfit {
                Verdict::Other(url) => say(&format!(
                    "{url} does not count: it ran another {WORKFLOW} than the commit's"
                )),
                Verdict::Unread(url) => say(&format!(
                    "{url} does not count: the {WORKFLOW} it ran cannot be read"
                )),
                _ => {}
            }
            // Only runs started after this one count from here.
            after = runs.iter().map(|r| r.id).max().unwrap_or(0);
            if !start() {
                return Outcome::NoStart;
            }
            say("started the release gate on the speedlane runner");
        }
    }
    loop {
        if !wait() {
            return Outcome::TimedOut(seen);
        }
        let Some(runs) = list() else {
            return Outcome::NoList;
        };
        match judge(&runs, after) {
            Verdict::Green(url) => return Outcome::Green(url),
            Verdict::Red(url) => return Outcome::Red(url),
            Verdict::Other(url) => return Outcome::Other(url),
            Verdict::Unread(url) => return Outcome::Unread(url),
            Verdict::Running(url) => {
                if seen.as_deref() != Some(url.as_str()) {
                    say(&format!("waiting for the release gate: {url}"));
                    seen = Some(url);
                }
            }
            Verdict::Missing => {}
        }
    }
}

/// Which run counts for which tag, here and in the release workflow.
#[cfg(test)]
#[path = "../../tests/gated/mod.rs"]
mod gated;

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = "1111111111111111111111111111111111111111";
    const OTHER: &str = "2222222222222222222222222222222222222222";

    /// A run started from main, as tag-release starts it for a release.
    const MAIN: &str = "main";

    #[test]
    fn a_run_counts_here_only_when_the_release_workflow_takes_it() {
        for case in &gated::CASES {
            let (release, stage) = case.tag.split_once('-').unwrap_or((case.tag, ""));
            let own = crate::tag::prerelease_branch(release);
            assert!(case.on == "main" || case.on == own, "{case:?}");
            let run = Run {
                title: case.title.replace("{}", C),
                branch: case.branch.into(),
                ..run(4, C, case.status, case.conclusion)
            };
            let stage = stage.split('.').next().and_then(crate::tag::Pre::parse);
            let proofs = crate::tag::needs_proofs(stage);
            let said = judge(&[run], C, 0, proofs, case.on, |_| case.file);
            let green = said == Verdict::Green("u4".into());
            assert_eq!(green, case.tool, "{case:?}");
            assert!(case.job || !case.tool, "tagged and then refused: {case:?}");
        }
        assert_eq!(title("{}", true), gated::FULL);
        assert_eq!(title("{}", false), gated::BARE);
    }

    /// The verdict on runs that all ran the commit's own workflow file, but one
    /// started on `another` or on `unread`.
    fn judged(runs: &[Run], commit: &str, after: u64, proofs: bool, from: &str) -> Verdict {
        judge(runs, commit, after, proofs, from, |head| match head {
            "another" => Some(false),
            "unread" => None,
            _ => Some(true),
        })
    }

    fn run(id: u64, commit: &str, status: &str, conclusion: &str) -> Run {
        Run {
            id,
            title: title(commit, true),
            branch: "main".into(),
            head: C.into(),
            status: status.into(),
            conclusion: conclusion.into(),
            url: format!("u{id}"),
        }
    }

    #[test]
    fn the_runs_are_read_from_their_json() {
        let json = format!(
            r#"[{{"databaseId":7,"displayTitle":"{}","headBranch":"main","headSha":"{C}","status":"in_progress","conclusion":"","url":"https://x/7"}}]"#,
            title(C, true)
        );
        assert_eq!(
            parse(&json),
            Some(vec![Run {
                id: 7,
                title: title(C, true),
                branch: "main".into(),
                head: C.into(),
                status: "in_progress".into(),
                conclusion: String::new(),
                url: "https://x/7".into(),
            }])
        );
        assert_eq!(parse("[]"), Some(vec![]));
        assert_eq!(parse("not json"), None);
        assert_eq!(parse(r#"[{"displayTitle":"x"}]"#), None);
    }

    #[test]
    fn only_runs_on_the_exact_commit_count() {
        let green_other = [run(5, OTHER, "completed", "success")];
        assert_eq!(judged(&green_other, C, 0, true, MAIN), Verdict::Missing);
        // A title that only starts with the commit is another one.
        let mut prefix = run(6, C, "completed", "success");
        prefix.title = format!("release-gate {}", &C[..12]);
        assert_eq!(judged(&[prefix], C, 0, true, MAIN), Verdict::Missing);
        let runs = [
            run(3, C, "completed", "failure"),
            run(4, C, "completed", "success"),
            run(5, OTHER, "in_progress", ""),
        ];
        assert_eq!(judged(&runs, C, 0, true, MAIN), Verdict::Green("u4".into()));
        assert_eq!(judged(&runs, C, 4, true, MAIN), Verdict::Missing);
        let runs = [run(3, C, "completed", "failure"), run(4, C, "queued", "")];
        assert_eq!(
            judged(&runs, C, 0, true, MAIN),
            Verdict::Running("u4".into())
        );
        let runs = [
            run(3, C, "completed", "failure"),
            run(4, C, "completed", "cancelled"),
        ];
        assert_eq!(judged(&runs, C, 0, true, MAIN), Verdict::Red("u4".into()));
    }

    #[test]
    fn a_run_without_proofs_gates_only_a_release_that_needs_none() {
        let mut bare = run(4, C, "completed", "success");
        bare.title = title(C, false);
        assert_eq!(bare.title, format!("release-gate {C} without proofs"));
        assert_eq!(
            judged(&[bare.clone()], C, 0, false, MAIN),
            Verdict::Green("u4".into())
        );
        assert_eq!(judged(&[bare.clone()], C, 0, true, MAIN), Verdict::Missing);
        // A run with the proofs gates either.
        let full = run(5, C, "completed", "success");
        assert_eq!(
            judged(&[full], C, 0, false, MAIN),
            Verdict::Green("u5".into())
        );
        let mut running = run(6, C, "in_progress", "");
        running.title = title(C, false);
        assert_eq!(judged(&[bare, running], C, 0, true, MAIN), Verdict::Missing);
        // A green run titled the old way (the bare commit, before the
        // property tests joined the title) ran no property test at its
        // larger number, so it gates no release that needs them.
        let mut old = run(7, C, "completed", "success");
        old.title = format!("release-gate {C}");
        assert_eq!(judged(&[old], C, 0, true, MAIN), Verdict::Missing);
    }

    /// The lane over a list of answers to `list`, one per look; `wait` says
    /// false after `polls` waits. The calls: "list", "start", "wait".
    fn lane(answers: Vec<Option<Vec<Run>>>, starts: bool, polls: usize) -> (Outcome, Vec<String>) {
        let calls = std::cell::RefCell::new(Vec::new());
        let mut answers = answers.into_iter();
        let mut waited = 0;
        let out = gate(
            |runs, after| judged(runs, C, after, true, MAIN),
            || {
                calls.borrow_mut().push("list".to_string());
                answers.next().unwrap_or(Some(vec![]))
            },
            || {
                calls.borrow_mut().push("start".to_string());
                starts
            },
            || {
                calls.borrow_mut().push("wait".to_string());
                waited += 1;
                waited <= polls
            },
            |_| {},
        );
        (out, calls.into_inner())
    }

    #[test]
    fn a_green_run_on_the_commit_is_taken_without_a_start() {
        let (out, calls) = lane(vec![Some(vec![run(4, C, "completed", "success")])], true, 9);
        assert_eq!(out, Outcome::Green("u4".into()));
        assert_eq!(calls, ["list"]);
    }

    #[test]
    fn a_missing_or_red_run_starts_one_and_waits_for_it() {
        let (out, calls) = lane(
            vec![
                Some(vec![
                    run(4, C, "completed", "failure"),
                    run(5, OTHER, "completed", "success"),
                ]),
                Some(vec![run(4, C, "completed", "failure")]),
                Some(vec![
                    run(4, C, "completed", "failure"),
                    run(6, C, "in_progress", ""),
                ]),
                Some(vec![run(6, C, "completed", "success")]),
            ],
            true,
            9,
        );
        assert_eq!(out, Outcome::Green("u6".into()));
        assert_eq!(
            calls,
            ["list", "start", "wait", "list", "wait", "list", "wait", "list"]
        );

        let (out, _) = lane(
            vec![Some(vec![]), Some(vec![run(6, C, "completed", "failure")])],
            true,
            9,
        );
        assert_eq!(out, Outcome::Red("u6".into()));
    }

    #[test]
    fn a_running_one_is_waited_for_and_its_failure_is_the_answer() {
        let (out, calls) = lane(
            vec![
                Some(vec![run(4, C, "queued", "")]),
                Some(vec![run(4, C, "completed", "failure")]),
            ],
            true,
            9,
        );
        assert_eq!(out, Outcome::Red("u4".into()));
        assert!(!calls.contains(&"start".to_string()));
    }

    #[test]
    fn a_run_started_from_another_branch_is_refused() {
        // A run started from a side branch ran that branch's workflow file,
        // which can be green and gate nothing.
        let side = |id, status: &str, conclusion: &str| Run {
            branch: "feature".into(),
            ..run(id, C, status, conclusion)
        };
        let green = [side(5, "completed", "success")];
        assert_eq!(judged(&green, C, 0, true, MAIN), Verdict::Missing);
        let going = side(6, "in_progress", "");
        assert_eq!(judged(&[going], C, 0, true, MAIN), Verdict::Missing);
        let main = run(5, C, "completed", "success");
        assert_eq!(
            judged(&[main], C, 0, true, MAIN),
            Verdict::Green("u5".into())
        );
        // A prerelease tagged on its own branch takes the runs started there.
        let on_v23 = Run {
            branch: "v2.3".into(),
            ..run(7, C, "completed", "success")
        };
        assert_eq!(
            judged(&[on_v23], C, 0, true, "v2.3"),
            Verdict::Green("u7".into())
        );
        // The lane starts a run of its own beside a green side-branch run.
        let (out, calls) = lane(
            vec![
                Some(green.to_vec()),
                Some(vec![green[0].clone(), run(8, C, "completed", "success")]),
            ],
            true,
            9,
        );
        assert_eq!(out, Outcome::Green("u8".into()));
        assert_eq!(calls, ["list", "start", "wait", "list"]);
    }

    #[test]
    fn a_run_with_another_workflow_file_never_counts_and_is_not_waited_for() {
        let on = |id, head: &str, status: &str, conclusion: &str| Run {
            head: head.into(),
            ..run(id, C, status, conclusion)
        };
        let green = |id, head: &str| on(id, head, "completed", "success");
        let judged = |runs: &[Run]| judged(runs, C, 0, true, MAIN);
        assert_eq!(judged(&[green(5, "another")]), Verdict::Other("u5".into()));
        assert_eq!(judged(&[green(5, "unread")]), Verdict::Unread("u5".into()));
        let both = [green(5, "unread"), green(6, "another")];
        assert_eq!(judged(&both), Verdict::Unread("u5".into()));
        let going = on(7, "another", "in_progress", "");
        let alone = std::slice::from_ref(&going);
        assert_eq!(judged(alone), Verdict::Other("u7".into()));
        // Every run is looked at, not the newest alone.
        let mut all = both.to_vec();
        all.push(green(4, C));
        assert_eq!(judged(&all), Verdict::Green("u4".into()));
        // One that is there is passed over, and one is started and taken.
        for there in ["another", "unread"] {
            let there = green(5, there);
            let after = vec![there.clone(), run(8, C, "completed", "success")];
            let (out, calls) = lane(vec![Some(vec![there]), Some(after)], true, 9);
            assert_eq!(out, Outcome::Green("u8".into()));
            assert_eq!(calls, ["list", "start", "wait", "list"]);
        }
        // The branch got another file before the start: that is the answer.
        let own = on(8, "unread", "queued", "");
        for (own, want) in [
            (going, Outcome::Other("u7".into())),
            (own, Outcome::Unread("u8".into())),
        ] {
            let (out, calls) = lane(vec![Some(vec![]), Some(vec![own])], true, 9);
            assert_eq!(out, want);
            assert_eq!(calls, ["list", "start", "wait", "list"]);
        }
    }

    #[test]
    fn a_red_run_whose_failed_jobs_pass_on_a_rerun_is_taken() {
        // tehas-app/tehas-factory#5766: `gh run rerun <run> --failed` runs
        // the red jobs again in the same run, under the same id and title;
        // the run's status and conclusion are its newest attempt's.
        let red = [run(4, C, "completed", "failure")];
        assert_eq!(judged(&red, C, 0, true, MAIN), Verdict::Red("u4".into()));
        let rerun = [run(4, C, "in_progress", "")];
        assert_eq!(
            judged(&rerun, C, 0, true, MAIN),
            Verdict::Running("u4".into())
        );
        // The rerun going is waited for, and no run is started.
        let (out, calls) = lane(
            vec![
                Some(vec![run(4, C, "in_progress", "")]),
                Some(vec![run(4, C, "completed", "success")]),
            ],
            true,
            9,
        );
        assert_eq!(out, Outcome::Green("u4".into()));
        assert_eq!(calls, ["list", "wait", "list"]);
    }

    const GATE: &str = include_str!("../../../../.github/workflows/release-gate.yml");
    const VERIFY: &str = include_str!("../../../../.github/workflows/verify.yml");
    const RELEASE: &str = include_str!("../../../../.github/workflows/release.yml");
    const FUZZ: &str = include_str!("../../../../.github/workflows/fuzz.yml");
    const VERIFY_SH: &str = include_str!("../../../../scripts/verify.sh");

    #[test]
    fn the_release_gate_workflow_is_the_one_this_reads() {
        // The title of each kind of run is read from `title`, so the name
        // the workflow writes and the name `judge` accepts cannot drift.
        let suffix = |proofs: bool| {
            title("c", proofs)
                .strip_prefix("release-gate c")
                .expect("a title names the commit")
                .to_string()
        };
        assert!(GATE.contains(&format!(
            "\nrun-name: release-gate ${{{{ inputs.commit }}}}${{{{ inputs.proofs && '{}' || '{}' }}}}\n",
            suffix(true),
            suffix(false)
        )));
        // A run without the proofs skips the proofs and the property tests
        // at their larger number, and nothing else.
        assert!(GATE.contains("\n      proofs:\n        description:"));
        assert!(GATE.contains("        type: boolean\n        default: true\n"));
        let gated: Vec<String> = jobs(GATE)
            .into_iter()
            .filter(|(_, b)| b.contains("    if: inputs.proofs\n"))
            .map(|(j, _)| j.to_string())
            .collect();
        assert_eq!(gated, ["properties", "proofs"]);
        assert!(GATE.contains("\n  workflow_dispatch:\n"));
        assert!(GATE.contains("runs-on: [self-hosted, speedlane]\n"));
        assert!(!GATE.contains("tehas]"));
        for step in [
            "run: scripts/verify.sh\n",
            "TEHAS_TEST_JOBS=",
            "TEHAS_TEST_MEMORY_MAX=",
            "host/sandbox/build.sh\n",
            "vipune search",
        ] {
            assert!(GATE.contains(step), "{step}");
        }
        // The tag is still pushed by tag-release: the gate pushes nothing.
        assert!(GATE.contains("permissions:\n  contents: read\n"));
    }

    /// The text of one named job of a workflow.
    fn job(text: &str, name: &str) -> String {
        jobs(text)
            .into_iter()
            .find(|(n, _)| *n == name)
            .unwrap_or_else(|| panic!("the workflow has no {name} job"))
            .1
    }

    #[test]
    fn the_property_tests_run_at_their_larger_number_in_the_release_gate() {
        let body = job(GATE, "properties");
        assert!(
            body.contains("    if: inputs.proofs\n"),
            "skipped as the proofs are, for an alpha or a beta"
        );
        assert!(body.contains("ref: ${{ inputs.commit }}\n"));
        // The job checks that the checkout is the gated commit (the line is
        // quoted without its program word: a named git here would be one
        // more counted place of the git-argv check).
        assert!(body.contains("rev-parse HEAD)\" = \"$COMMIT\"\n"));
        assert!(body.contains("runs-on: ubuntu-24.04\n"), "a hosted runner");
        assert!(!body.contains("self-hosted"));
        assert!(
            body.contains("TEHAS_PROPERTY_RUNS: larger\n"),
            "the job asks for the larger number"
        );
        assert!(body.contains("node --test test/*_props_test.mjs"));
        // The job keeps the run's output and looks, per file, for the line
        // fast_check.mjs writes when it runs the larger number: a commit
        // whose fast_check.mjs ignores the variable cannot pass under a
        // title that names the property tests. The step is fail closed:
        // the pipeline's status is kept, and the per file loop stops the
        // job when a file wrote no line.
        assert!(body.contains("tehas property tests:"));
        assert!(
            body.contains("set -o pipefail\n"),
            "the step keeps the pipeline's failure"
        );
        assert!(
            body.contains("ran no property at its larger number\" >&2\n              exit 1\n"),
            "the per file loop stops the job when a file wrote no line"
        );
        // The glob must miss no property test, and no property may run
        // beside check(). The guard is check() of fast_check.mjs itself:
        // it names every field the raw runner reads from the global
        // settings, so none of them reaches a run, and it counts the run
        // back and refuses one that ran less than asked. The view is the
        // early message: the helper keeps the raw fast-check module
        // private and exports a frozen view in which its own assert,
        // check, configureGlobal, resetConfigureGlobal,
        // readConfigureGlobal and installGlobalPlugin throw, so a test
        // file that reaches for a raw runner or the global state gets a
        // message at once. This law is the other half: it names every
        // importer. A file imports the helper
        // when its WHOLE TEXT holds a quoted specifier ending in
        // fast_check.mjs, whatever the line layout, so a multi line
        // import or dynamic import() cannot hide. The text ban on the
        // runner call forms stays as a cheap early message too.
        // Exceptions and skips compare the path RELATIVE to test/,
        // exactly, so a file in a subfolder can never take one, and they
        // name exactly what the ban skips. What the ban matches is a
        // bare substring held in the file's WHOLE TEXT, its comments
        // included: the text vendor/fast-check anywhere, quoted or not,
        // and the runner call forms. It is a text match, not a parse of
        // the file's imports:
        // "fast_check.mjs" (skipped): the helper, the one file that owns
        // the raw module and calls it, inside check().
        // "fast_check_test.mjs" (excepted): the helper's own test. It
        // imports the raw vendored module to tamper with the module's
        // global settings and to prove the view passes every other member
        // through identical. The vendored-import ban skips it, and the
        // walk skips the folder "vendor/" (the vendored sources
        // themselves). So the ban reaches every file outside these three.
        // "vendor_test.mjs" (excepted): it hashes the vendored bytes and
        // reads fc only for the version stamp, so it runs no property to
        // name. It keeps the vendored-import ban, and the law adds that
        // its helper import is the default import only, so it cannot
        // reach check() through a named import.
        let dir = repo_root().join("test");
        let mut found = 0;
        for path in test_mjs_files() {
            let rel = path
                .strip_prefix(&dir)
                .expect("under test/")
                .to_string_lossy()
                .to_string();
            if rel == "fast_check.mjs" {
                continue; // the helper: it owns the raw module
            }
            let text = std::fs::read_to_string(&path).expect("a test file");
            if rel != "fast_check_test.mjs" {
                assert!(
                    !text.contains("vendor/fast-check")
                        && !text.contains("fc.assert(")
                        && !text.contains("fc.check(")
                        && !text.contains(".assert(fc."),
                    "{rel:?} imports the vendored fast-check or calls it beside check()"
                );
            }
            if rel == "vendor_test.mjs" {
                assert!(
                    !text
                        .replace("import fc from \"./fast_check.mjs\"", "")
                        .contains("fast_check.mjs"),
                    "vendor_test.mjs must hold only the default import of the helper: \
                     a named or namespace import could reach check()"
                );
            }
            let imports_helper = text.contains("fast_check.mjs\"")
                || text.contains("fast_check.mjs'")
                || text.contains("fast_check.mjs`");
            if !imports_helper || rel == "fast_check_test.mjs" || rel == "vendor_test.mjs" {
                continue;
            }
            assert!(
                rel.ends_with("_props_test.mjs") && path.parent() == Some(dir.as_path()),
                "{rel:?} imports fast_check.mjs, so it is a property test: named \
                 *_props_test.mjs and directly in test/, or the properties job's glob misses it"
            );
            found += 1;
        }
        assert!(found > 0, "the property test files are there to be found");
        // Both sides name the same variable.
        let fast =
            std::fs::read_to_string(dir.join("fast_check.mjs")).expect("test/fast_check.mjs");
        assert!(
            fast.contains("TEHAS_PROPERTY_RUNS"),
            "the workflow's variable is the one check() reads"
        );
    }

    #[test]
    fn the_proofs_run_last_behind_every_other_job() {
        // std4 §7: in the release gate the proofs jobs depend on every
        // other job, so a quick failure reports first and no proof minute
        // is spent on a commit that fails anyway. The ids come from the
        // file, so the law holds when a job joins or leaves the run.
        let body = job(GATE, "proofs");
        let needs: Vec<&str> = body
            .lines()
            .find_map(|l| {
                let rest = l.trim().strip_prefix("needs: [")?;
                rest.strip_suffix(']')
            })
            .into_iter()
            .flat_map(|s| s.split(','))
            .map(str::trim)
            .collect();
        let want: Vec<&str> = jobs(GATE)
            .into_iter()
            .map(|(n, _)| n)
            .filter(|n| *n != "proofs")
            .collect();
        assert_eq!(needs, want, "the proofs wait for every other job");
    }

    #[test]
    fn each_part_of_the_gate_on_the_lane_is_a_job_that_reruns_alone() {
        // tehas-app/tehas-factory#5766: `gh run rerun --failed` runs again
        // only the red jobs, so a red image build does not run
        // scripts/verify.sh again. Each job stands alone: it needs no other,
        // checks the commit, checks it out and sets up its own tools.
        assert!(jobs(GATE).iter().all(|(n, _)| *n != "gate"));
        let verify_sh = "run: scripts/verify.sh\n";
        let laws = "bash scripts/pinworld-laws.sh \"$stage\"\n";
        let build = "host/sandbox/build.sh\n";
        let smoke = "vipune search";
        let kept = "actions/upload-artifact@";
        let lane = |name: &str, has: &[&str], lacks: &[&str]| {
            let body = job(GATE, name);
            assert!(
                body.contains("    runs-on: [self-hosted, speedlane]\n"),
                "{name}"
            );
            assert!(!body.contains("    needs:"), "{name} waits for another job");
            for line in [
                "[[ $COMMIT =~ ^[0-9a-f]{40}$ ]] || ",
                "ref: ${{ inputs.commit }}\n",
                "persist-credentials: false\n",
                "rev-parse HEAD)\" = \"$COMMIT\"\n",
            ]
            .iter()
            .chain(has)
            {
                assert!(body.contains(line), "{name}: {line}");
            }
            for other in lacks {
                assert!(!body.contains(other), "{name} also runs {other}");
            }
            body
        };
        let verify = lane(
            "verify",
            &[verify_sh, "TEHAS_TEST_JOBS=", kept],
            &[laws, build, smoke],
        );
        let adapter = lane(
            "adapter",
            &["adapter-component --root . ", laws],
            &[verify_sh, build, smoke, kept],
        );
        lane("image", &[build, smoke], &[verify_sh, laws, kept]);
        // The full log of a red verify is kept by attempt, so the log of a
        // rerun does not meet the one of the attempt before it.
        assert!(verify.contains("          name: verify-log-${{ github.run_attempt }}\n"));
        // A tool both jobs set up is set up the same way in both.
        let step = |body: &str, name: &str| {
            let at = body
                .find(&format!("      - name: {name}\n"))
                .unwrap_or_else(|| panic!("no step {name}"));
            let rest = &body[at + 1..];
            rest[..rest.find("\n      - ").unwrap_or(rest.len())].to_string()
        };
        for name in [
            "cargo-nextest at the pinned version",
            "the cargo build kept between runs",
        ] {
            assert_eq!(step(&verify, name), step(&adapter, name), "{name}");
        }
    }

    /// The text of the step `name` of verify.yml, as its runner gets it.
    fn step_of_verify(name: &str) -> &'static str {
        VERIFY
            .split_once(&format!("      - name: {name}\n"))
            .and_then(|(_, rest)| rest.split_once("        run: |\n"))
            .and_then(|(_, rest)| rest.split_once("      - name: "))
            .expect("the step")
            .0
    }

    /// Run a step for `runner` with the programs `tools` before all others: whether
    /// it went well, and what it said.
    fn run_step(
        home: &std::path::Path,
        step: &str,
        runner: &str,
        tools: &[(&str, &str)],
    ) -> (bool, String) {
        use std::os::unix::fs::PermissionsExt;
        for (tool, body) in tools {
            let at = home.join(tool);
            std::fs::write(&at, format!("#!/bin/bash\n{body}\n")).unwrap();
            std::fs::set_permissions(&at, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let said = std::process::Command::new("bash")
            .args(["-e", "-c", step])
            .env("PATH", format!("{}:/usr/bin:/bin", home.display()))
            .env("HOME", home)
            .env("RUNNER_NAME", runner)
            .env("RUNNER_TEMP", home)
            .env("CARGO_TARGET_DIR", home.join("target"))
            .env("GITHUB_ENV", home.join("env"))
            .output()
            .unwrap();
        let out = String::from_utf8(said.stdout).unwrap();
        (said.status.success(), out)
    }

    /// The step of the kept build over a disk of `empty` GiB with `kept` of them
    /// free beside the build of two toolchains: whether it went well, whether that
    /// build is still there, and what it said. The build of another runner stays.
    fn step_on_a_disk(kept: u32, empty: u32) -> (bool, bool, String) {
        let d = tehas_core::testdir::TestDir::new("kept-build");
        let builds = d.join(".cache/tehas-target");
        let made = [
            "runner-a/host-1.0-",
            "runner-a/host-0.9-",
            "runner-b/host-1.0-",
        ];
        for dir in made {
            std::fs::create_dir_all(builds.join(dir).join("debug")).unwrap();
        }
        // The disk of the build alone, in KiB, once the old temp folders are gone.
        let df = format!(
            r#"[ "$*" = "--output=avail -k {builds}/runner-a/host-1.0-" ] && [ -e {home}/cleaned ] || exit 1
[ -e {builds}/runner-a/host-0.9- ] && free={kept} || free={empty}
echo Avail; echo $((free * 1048576))"#,
            builds = builds.display(),
            home = d.path().display(),
        );
        let find = format!(
            "[[ \"$*\" != *-exec* ]] || : >{}/cleaned",
            d.path().display()
        );
        let tools = [
            ("df", df.as_str()),
            ("rustc", "printf 'host: host\\nrelease: 1.0\\n'"),
            ("find", find.as_str()),
        ];
        let step = step_of_verify("the cargo build kept between runs");
        let (ok, said) = run_step(d.path(), step, "runner-a", &tools);
        let named = std::fs::read_to_string(d.join("env")).unwrap_or_default();
        let dir = builds.join(made[0]);
        let want = format!("CARGO_TARGET_DIR={}\n", dir.display());
        assert_eq!(named == want, ok, "{named}");
        assert!(builds.join(made[2]).join("debug").exists());
        let stay = [made[0], made[1]].map(|dir| builds.join(dir).join("debug").exists());
        assert_eq!(stay[0], stay[1], "one toolchain's build alone went");
        (ok, stay[0], said)
    }

    #[test]
    fn a_run_starts_with_room_or_from_empty_or_not_at_all() {
        assert!(matches!(step_on_a_disk(30, 120), (true, true, _)));
        let (ok, stays, said) = step_on_a_disk(29, 40);
        assert!(ok && !stays, "{said}");
        assert!(said.contains("29 GiB free, under 30"), "{said}");
        let (ok, _, said) = step_on_a_disk(29, 29);
        assert!(!ok, "{said}");
        assert!(
            said.contains("has 29 GiB free for the build and a run needs 30"),
            "{said}"
        );
        let (ok, _, said) = step_on_a_disk(3, 16);
        assert!(!ok, "{said}");
        let error = "::error title=the runner has no room::runner runner-a has 16 GiB free";
        assert!(said.contains(error), "{said}");
        // A runner without a name would take the builds of all.
        let d = tehas_core::testdir::TestDir::new("kept-build-no-name");
        let other = d.join(".cache/tehas-target/runner-b");
        std::fs::create_dir_all(&other).unwrap();
        let step = step_of_verify("the cargo build kept between runs");
        let (ok, _) = run_step(d.path(), step, "", &[("df", "echo Avail; echo 1")]);
        assert!(!ok && other.exists());
    }

    #[test]
    fn a_red_on_a_full_disk_names_the_runner() {
        let name = "whether the runner's disk was full";
        let step = step_of_verify(name);
        let head = VERIFY
            .split_once(&format!("      - name: {name}\n"))
            .unwrap();
        assert!(head.0.contains("      - name: scripts/verify.sh\n"));
        assert!(head
            .1
            .split_once("run: |")
            .unwrap()
            .0
            .contains("if: failure()\n"));
        let d = tehas_core::testdir::TestDir::new("full-disk");
        let said = |mib: u32| {
            let target = d.join("target");
            let asked = format!("--output=avail -k {}", target.display());
            let df = format!(
                "[ \"$*\" = \"{asked}\" ] || exit 1\necho Avail; echo {}",
                mib * 1024
            );
            let (ok, said) = run_step(d.path(), step, "runner-a", &[("df", df.as_str())]);
            assert!(ok, "{said}");
            said
        };
        let full = "::error title=the runner's disk is full::runner runner-a has 2047 MiB free";
        assert!(said(2047).starts_with(full));
        assert_eq!(said(2048), "2048 MiB free\n");
        std::fs::create_dir(d.join("verify-logs")).unwrap();
        std::fs::write(d.join("verify-logs/a.log"), "x\nNo space left on device\n").unwrap();
        assert!(said(9000).starts_with("::error title=a step found no room::"));
    }

    #[test]
    fn express_batches_go_to_the_lane_and_the_rest_stay() {
        assert!(VERIFY.contains(
            "runs-on: ${{ (startsWith(github.head_ref, 'choo-choore-') || startsWith(github.head_ref, 'epic-express-')) && fromJSON('[\"self-hosted\", \"speedlane\"]') || fromJSON('[\"self-hosted\", \"forge\"]') }}\n"
        ));
        // The release job runs on a clean hosted runner, never in the lane.
        assert!(RELEASE.contains("runs-on: ubuntu-24.04\n"));
        assert!(!RELEASE.contains("self-hosted"));
    }

    /// The repository root, two levels above this crate. The release's
    /// files are read from the working tree, so the laws hold over a pull
    /// request that carries them.
    fn repo_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    /// Every *.mjs file under test/, walked recursively, test/vendor/
    /// excluded as a folder: the files the property test naming law is
    /// about, so none hides in a subfolder of test/.
    fn test_mjs_files() -> Vec<std::path::PathBuf> {
        let root = repo_root().join("test");
        let vendor = root.join("vendor");
        let mut files = Vec::new();
        let mut stack = vec![root];
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).expect("test/ holds the tests") {
                let path = entry.expect("an entry").path();
                if path == vendor {
                    continue;
                }
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "mjs") {
                    files.push(path);
                }
            }
        }
        files.sort();
        files
    }

    /// The release ships one default entry, the GitHub adapter's, and it
    /// agrees with `api/adapter/component.pin` and the blessed list.
    #[test]
    fn the_release_ships_one_default_entry_for_the_github_adapter() {
        let bytes = std::fs::read(repo_root().join("api/plugins-default"))
            .expect("the release carries api/plugins-default");
        let d = tehas_core::plugin::vetted::parse_defaults(&bytes)
            .expect("the release's default entries parse");
        assert_eq!(d.api, 1);
        assert_eq!(d.entries.len(), 1, "the release ships one entry");
        let d = &d.entries[0];
        assert_eq!(d.plugin, "github");
        assert_eq!(d.list_serial, 1);
        let e = &d.entry;
        assert_eq!(e.repo, "tehas-app/tehas-plugin-github");
        let pin_text = std::fs::read_to_string(repo_root().join("api/adapter/component.pin"))
            .expect("the release carries api/adapter/component.pin");
        let pin =
            tehas_core::features::AdapterPin::parse(&pin_text).expect("the adapter pin parses");
        assert_eq!(e.commit, pin.commit, "the entry names the pin's commit");
        assert_eq!(
            e.version,
            pin.tag
                .strip_prefix('v')
                .expect("the pin's tag carries its v"),
            "the entry's version is the pin's tag without the v"
        );
        assert_eq!(e.wasm.len(), 1, "the adapter carries one module");
        assert_eq!(
            e.wasm["dist/wasm/adapter.wasm"].sha256, pin.component,
            "the module hash is the pin's component-sha256"
        );
        assert!(e.blessed, "the adapter entry is blessed");
        let text = std::fs::read_to_string(repo_root().join("api/plugins-blessed"))
            .expect("the release carries api/plugins-blessed");
        let blessing = tehas_core::plugin::vetted::Blessing::from_list(&text)
            .expect("the blessed list parses");
        assert!(
            blessing.names("1473691140"),
            "the blessed list names the adapter's repository"
        );
    }

    /// The release repoints the adapter's default entry and its pin to
    /// the one published candidate: the pin names the plugin release
    /// v2.2.0-beta.2 at its commit, the pin's asset hash is that release's
    /// published asset digest, and the default entry names the same
    /// release, by the tag without its v and by that commit. The two
    /// files name one release or the release does not ship (tehas-app/tehas-factory#4792).
    #[test]
    fn the_release_repoints_the_default_adapter_to_the_published_candidate() {
        const TAG: &str = "v2.2.0-beta.2";
        const COMMIT: &str = "e772be733a052f19b820e7e67fde3b7e7f5df6ae";
        const ASSET: &str = "cd6b8f11abbfa45f982fb790015fda753b2b2640cd94ddce746d44921ef9e154";
        let pin_text = std::fs::read_to_string(repo_root().join("api/adapter/component.pin"))
            .expect("the release carries api/adapter/component.pin");
        let pin =
            tehas_core::features::AdapterPin::parse(&pin_text).expect("the adapter pin parses");
        assert_eq!(pin.tag, TAG, "the pin names the published candidate");
        assert_eq!(pin.commit, COMMIT, "the pin names the candidate's commit");
        assert_eq!(
            pin.asset, ASSET,
            "the pin's asset hash is the published asset's digest"
        );
        let bytes = std::fs::read(repo_root().join("api/plugins-default"))
            .expect("the release carries api/plugins-default");
        let d = tehas_core::plugin::vetted::parse_defaults(&bytes)
            .expect("the release's default entries parse");
        let e = &d
            .entries
            .iter()
            .find(|d| d.plugin == "github")
            .expect("the release ships the adapter's entry")
            .entry;
        assert_eq!(
            e.version,
            TAG.strip_prefix('v').expect("a tag carries its v"),
            "the entry names the candidate's version"
        );
        assert_eq!(e.commit, COMMIT, "the entry names the candidate's commit");
    }

    /// When the adapter's pin names a FINAL release, the default entry
    /// names that same release and nothing else: the version is the
    /// pin's tag without the v and carries no alpha, beta or rc suffix,
    /// the file's serial is at least 1, and the entry carries a made-at
    /// time as an ISO date, the vetted state and the blessed mark. While
    /// the pin names a prerelease the final branch waits, and fires the
    /// day the swap of pin and entry to the real release lands, so the
    /// swap is law-driven: no half of it can land without the other.
    #[test]
    fn a_final_pin_holds_the_default_entry_to_the_same_release() {
        let pin_text = std::fs::read_to_string(repo_root().join("api/adapter/component.pin"))
            .expect("the release carries api/adapter/component.pin");
        let pin =
            tehas_core::features::AdapterPin::parse(&pin_text).expect("the adapter pin parses");
        if tehas_core::version::is_prerelease(&pin.tag) {
            // A prerelease pin covers nothing yet: the entry may name the
            // same prerelease, which the entry law above already holds.
            return;
        }
        let bytes = std::fs::read(repo_root().join("api/plugins-default"))
            .expect("the release carries api/plugins-default");
        let d = tehas_core::plugin::vetted::parse_defaults(&bytes)
            .expect("the release's default entries parse");
        let d = d
            .entries
            .iter()
            .find(|d| d.plugin == "github")
            .expect("the release ships the adapter's entry");
        let want = pin.tag.strip_prefix('v').expect("a tag carries its v");
        assert_eq!(
            d.entry.version, want,
            "a final pin's release is the entry's version, with no suffix"
        );
        assert!(
            !d.entry.version.contains('-'),
            "the entry names the final release, not a prerelease of it"
        );
        assert!(d.list_serial >= 1, "the entry carries a serial");
        assert!(
            tehas_core::time::from_iso(&d.entry.at).is_some(),
            "the entry carries a non null expiry as an ISO date: {}",
            d.entry.at
        );
        assert_eq!(
            d.entry.state,
            tehas_core::plugin::vetted::Word::Vetted,
            "the shipped entry of a final release is vetted"
        );
        assert!(
            d.entry.blessed,
            "the shipped entry of a final release is blessed"
        );
    }

    /// The release binds the default entry's repository. Its one fetch of
    /// the plugin package is the checkout's own command, called by the
    /// component job of the page: the command takes the entry plugin's
    /// package of the pinned tag off the release site by a plain transfer
    /// of its release download URL, and that address names the repository
    /// the entry names. On the page no line fetches a release the other
    /// way, with the release tool, unless it names the same repository by
    /// that tool's own repository flag. Comment lines carry no fetch, and
    /// every URL of a line it reads counts, not the first of it: a good
    /// URL beside a second one fails, as does a good URL written only in
    /// a comment.
    #[test]
    fn the_release_fetches_the_default_entry_from_the_repository_it_names() {
        let bytes = std::fs::read(repo_root().join("api/plugins-default"))
            .expect("the release carries api/plugins-default");
        let d = tehas_core::plugin::vetted::parse_defaults(&bytes)
            .expect("the release's default entries parse");
        assert!(!d.entries.is_empty(), "the release ships a default entry");
        let repo = &d.entries[0].entry.repo;
        let plugin = &d.entries[0].plugin;
        // The release's fetch of the package is the command the component
        // job calls, and the command names the entry: its plugin, its
        // repository, and the release site the package comes from. The
        // package is taken by a plain transfer of its release download
        // URL, whose address names the entry's repository, the pinned tag
        // and the asset name; the release tool stays out of it.
        assert!(
            RELEASE.contains("cargo xtask adapter-fetch"),
            "the release fetches the component through the checkout's command"
        );
        let fetch = std::fs::read_to_string(repo_root().join("console/xtask/src/adapter_fetch.rs"))
            .expect("the fetch command is in the tree");
        let want_plugin = format!("const PLUGIN: &str = \"{plugin}\"");
        let want_repo = format!("const PLUGIN_REPO: &str = \"{repo}\"");
        for what in [
            want_plugin.as_str(),
            want_repo.as_str(),
            "Command::new(\"curl\")",
            "\"https://github.com/{PLUGIN_REPO}/releases/download/{tag}/{asset}\"",
            ".arg(\"-fsSL\")",
            "--retry",
            "--retry-all-errors",
            "entry::package_of(PLUGIN",
        ] {
            assert!(
                fetch.contains(what),
                "the fetch command does not name {what}"
            );
        }
        assert!(
            !fetch.contains("Command::new(\"gh\")"),
            "the fetch command spawns the release tool again"
        );
        const DOWNLOAD: &str = "/releases/download/";
        let mut fetched: Vec<&str> = Vec::new();
        for line in RELEASE.lines() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            if line.contains("gh release download") {
                let names_it = ["-R ", "-R", "--repo ", "--repo="]
                    .into_iter()
                    .any(|flag| line.contains(&format!("{flag}{repo}")));
                assert!(
                    names_it,
                    "a line fetches a release with gh release download and does not name {repo}: {line}"
                );
            }
            if !line.contains(".plugin.tgz") {
                continue;
            }
            let mut rest = line;
            while let Some(at) = rest.find("https://github.com/") {
                rest = &rest[at + "https://github.com/".len()..];
                if let Some((owner_repo, _)) = rest.split_once(DOWNLOAD) {
                    fetched.push(owner_repo);
                }
            }
        }
        // The page fetches no package line itself: the release's one fetch
        // of the entry's package is the command above. Any line the page
        // adds must name the entry's repository, the command included.
        for owner_repo in &fetched {
            assert_eq!(
                repo, owner_repo,
                "the entry names the repository the release fetches the plugin package from"
            );
        }
    }

    #[test]
    fn the_release_blessed_list_parses() {
        let text = std::fs::read_to_string(repo_root().join("api/plugins-blessed"))
            .expect("the release carries api/plugins-blessed");
        tehas_core::plugin::vetted::Blessing::from_list(&text).expect("the blessed list parses");
    }

    #[test]
    fn the_release_packs_the_plugin_lists_and_publishes_no_copy_of_its_own() {
        // The lists are packed with api/, the tarball's signature covers them.
        let list = std::fs::read_to_string(repo_root().join("lib/release.list"))
            .expect("lib/release.list");
        let extra = crate::pack::release_list(&list, "extra");
        assert!(extra.iter().any(|e| e == "api"), "api/ is not packed");
        // The header says where they are, and names no loose copy.
        let (header, _) = RELEASE
            .split_once("\nname: release\n")
            .expect("the workflow's name");
        for f in ["api/plugins-default", "api/plugins-blessed"] {
            assert!(header.contains(f), "the header does not name {f}");
        }
        for f in ["plugins-default", "plugins-blessed"] {
            assert!(
                !header.contains(&format!("{f}.minisig")),
                "the header names {f}.minisig"
            );
            assert!(
                !RELEASE.contains(&format!("$DIST/{f}")),
                "the release publishes {f} beside the tarball"
            );
        }
        assert!(
            !RELEASE.contains("- name: the plugin lists"),
            "a step publishes the plugin lists"
        );
    }

    /// The jobs of a workflow: each one's name and text.
    fn jobs(text: &str) -> Vec<(&str, String)> {
        let body = text.split_once("\njobs:\n").map_or("", |(_, b)| b);
        let mut out: Vec<(&str, String)> = Vec::new();
        for line in body.lines() {
            match line.strip_prefix("  ").and_then(|l| l.strip_suffix(':')) {
                Some(name) if !name.starts_with(' ') => out.push((name, String::new())),
                _ => {
                    if let Some((_, job)) = out.last_mut() {
                        job.push_str(line);
                        job.push('\n');
                    }
                }
            }
        }
        out
    }

    #[test]
    fn every_ci_run_of_the_gate_runs_every_step() {
        for (name, text) in [("release-gate", GATE), ("verify", VERIFY)] {
            for (job, body) in jobs(text) {
                if body.contains("run: scripts/verify.sh") {
                    assert!(
                        body.contains("\n      TEHAS_VERIFY_FRESH: 1\n"),
                        "{name}/{job}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_names_list_is_only_on_a_hosted_runner_that_runs_no_pull_request_code() {
        let mut seen = 0;
        for (name, text) in [
            ("release-gate", GATE),
            ("verify", VERIFY),
            ("release", RELEASE),
        ] {
            for (job, body) in jobs(text) {
                if !body.contains("secrets.GENERIC_NAMES") {
                    continue;
                }
                seen += 1;
                assert!(body.contains("    runs-on: ubuntu-"), "{name}/{job}");
                assert!(!body.contains("scripts/verify.sh"), "{name}/{job}");
                assert!(!body.contains("self-hosted"), "{name}/{job}");
            }
        }
        assert_eq!(seen, 2);
        let names = jobs(VERIFY)
            .into_iter()
            .find(|(_, b)| b.contains("secrets.GENERIC_NAMES"))
            .map(|(_, b)| b)
            .unwrap_or_default();
        // A pull request's own lint does not run with the list: its base's does.
        let base = names
            .find("git show \"origin/$GITHUB_BASE_REF:scripts/check-generic.sh\"")
            .expect("the base branch's lint");
        let secret = names.find("secrets.GENERIC_NAMES").unwrap_or(0);
        assert!(base < secret);
    }

    #[test]
    fn every_action_is_pinned_to_a_commit() {
        for (name, text) in [
            ("release-gate", GATE),
            ("verify", VERIFY),
            ("release", RELEASE),
        ] {
            for line in text
                .lines()
                .filter(|l| l.trim_start().starts_with("- uses:"))
            {
                let at = line.split('@').nth(1).unwrap_or_default();
                let (sha, tag) = at.split_once(" # ").unwrap_or((at, ""));
                assert!(
                    sha.len() == 40
                        && sha.bytes().all(|b| b.is_ascii_hexdigit())
                        && tag.starts_with('v'),
                    "{name}: {line}"
                );
            }
        }
    }

    /// The nightly fuzz job reads the repository only and holds no
    /// secret: what a fuzzed input reaches has no credential to reach,
    /// and the run starts from a schedule and a manual ask alone.
    #[test]
    fn the_nightly_fuzz_workflow_reads_only_and_holds_no_secret() {
        assert!(FUZZ.contains("permissions:\n  contents: read\n"));
        assert!(!FUZZ.contains("contents: write"));
        assert!(!FUZZ.contains("secrets."));
        assert!(FUZZ.contains("\n  schedule:\n"));
        assert!(FUZZ.contains("\n  workflow_dispatch:\n"));
        assert_eq!(
            FUZZ.lines()
                .filter(|l| l.trim_start().starts_with("- cron:"))
                .count(),
            1,
            "the nightly runs on one cron line"
        );
        assert!(
            FUZZ.contains("runs-on: ubuntu-24.04\n"),
            "the fuzzing runs on a hosted runner, not one of ours"
        );
    }

    /// The pin law above covers the three workflows named there; this one
    /// holds the nightly fuzz workflow to the same rule.
    #[test]
    fn every_action_of_the_nightly_fuzz_workflow_is_pinned_to_a_commit() {
        for line in FUZZ.lines().filter(|l| {
            let t = l.trim_start();
            t.starts_with("- uses:") || t.starts_with("uses:")
        }) {
            let at = line.split('@').nth(1).unwrap_or_default();
            let (sha, tag) = at.split_once(" # ").unwrap_or((at, ""));
            assert!(
                sha.len() == 40
                    && sha.bytes().all(|b| b.is_ascii_hexdigit())
                    && tag.starts_with('v'),
                "fuzz: {line}"
            );
        }
    }

    /// The nightly matrix reads the target list from the fuzz manifest,
    /// so a pull request that adds a [[bin]] target joins the nightly
    /// without editing the workflow: no target name is written in it,
    /// and one crash does not stop the other targets.
    #[test]
    fn the_nightly_fuzz_matrix_reads_the_target_list_from_the_manifest() {
        let manifest = std::fs::read_to_string(repo_root().join("fuzz/Cargo.toml"))
            .expect("the fuzz workspace holds its manifest");
        let mut in_bin = false;
        let mut seen = 0;
        for line in manifest.lines() {
            if line == "[[bin]]" {
                in_bin = true;
                continue;
            }
            if line.starts_with('[') {
                in_bin = false;
            }
            if let Some(rest) = in_bin
                .then_some(line)
                .and_then(|l| l.strip_prefix("name = "))
            {
                let name = rest.trim_matches('"');
                assert!(!name.is_empty(), "an empty [[bin]] name");
                seen += 1;
                assert!(
                    !FUZZ.contains(name),
                    "the workflow names the target {name} itself, so a new target would need an edit"
                );
            }
        }
        assert!(seen > 0, "the manifest names no [[bin]] target");
        assert!(
            FUZZ.contains("fuzz/Cargo.toml"),
            "the workflow never reads the manifest for its list"
        );
        assert!(
            FUZZ.contains("fail-fast: false"),
            "one crashing target would stop the others"
        );
        // Harm: the nightly takes every hosted machine, and the last step of a
        // release waits for it.
        assert!(
            FUZZ.contains("\n      max-parallel: 8\n"),
            "the nightly would leave a release no machine"
        );
    }

    /// cargo-fuzz takes no --locked on `run` and ends before it builds, so a
    /// nightly with it fuzzes nothing. The lock is held by the call before.
    #[test]
    fn the_nightly_fuzz_run_is_held_to_its_lock_by_a_call_before_it() {
        let at = |part: &str| FUZZ.lines().position(|l| l.trim_start().starts_with(part));
        let held = at("cargo +\"$NIGHTLY\" metadata --locked ");
        let run = at("cargo +\"$NIGHTLY\" fuzz run --fuzz-dir . \"$TARGET\" ");
        assert!(held.is_some() && held < run, "{held:?} {run:?}");
        let manifest = std::fs::read_to_string(repo_root().join("fuzz/Cargo.toml"));
        let manifest = manifest.expect("the fuzz workspace holds its manifest");
        assert!(manifest.contains("\n[package.metadata]\ncargo-fuzz = true\n"));
    }

    /// The gate keeps the fuzz lock current: a merge that moves a console
    /// crate under the lock fails a pull request, not only a campaign
    /// (tehas-app/tehas-factory#2283 recorded a stale lock no step saw).
    #[test]
    fn the_gate_checks_the_fuzz_workspace_lock() {
        assert!(
            VERIFY_SH.contains("cargo metadata --locked --manifest-path fuzz/Cargo.toml"),
            "verify.sh does not check the fuzz workspace's lock"
        );
    }

    /// The TLS floor of every download in the workflows: https only, TLS
    /// 1.2 or newer. Each download is held to a sum as well; the floor is
    /// a second guard.
    const TLS_FLOOR: [&str; 3] = ["--proto", "=https", "--tlsv1.2"];

    /// How many downloads the shell in `text` holds, and the line of each
    /// one that does not keep [`TLS_FLOOR`]. A download is a curl that
    /// follows redirects (`-L`, as a fetch does); a call of an API is not
    /// one. Comment lines are skipped, and a command continued with `\`
    /// is one command, named by its first line.
    fn floor_gaps(text: &str) -> (usize, Vec<usize>) {
        let mut commands: Vec<(usize, String)> = Vec::new();
        let mut open = false;
        for (at, line) in text.lines().enumerate() {
            let (body, continued) = match line.strip_suffix('\\') {
                Some(body) => (body, true),
                None => (line, false),
            };
            match commands.last_mut() {
                Some((_, command)) if open => {
                    command.push(' ');
                    command.push_str(body);
                }
                _ => commands.push((at + 1, body.to_owned())),
            }
            open = continued;
        }
        let mut downloads = 0;
        let mut gaps = Vec::new();
        for (line, command) in commands
            .iter()
            .filter(|(_, c)| !c.trim_start().starts_with('#'))
        {
            let words: Vec<&str> = command
                .split_whitespace()
                .map(|w| w.trim_start_matches(['$', '(']).trim_matches(['\'', '"']))
                .collect();
            for (at, _) in words.iter().enumerate().filter(|(_, w)| **w == "curl") {
                let args: Vec<&str> = words[at + 1..]
                    .iter()
                    .take_while(|w| !matches!(**w, "|" | "||" | "&&" | ";"))
                    .copied()
                    .collect();
                if !args.first().is_some_and(|a| a.starts_with('-')) {
                    continue;
                }
                let follows = args.iter().any(|a| {
                    *a == "--location"
                        || (a.len() > 1
                            && !a.starts_with("--")
                            && a.starts_with('-')
                            && a.contains('L'))
                });
                if !follows {
                    continue;
                }
                downloads += 1;
                let kept =
                    args.windows(2).any(|w| w == &TLS_FLOOR[..2]) && args.contains(&TLS_FLOOR[2]);
                if !kept {
                    gaps.push(*line);
                }
            }
        }
        (downloads, gaps)
    }

    /// Every download of every workflow keeps the TLS floor; a gap is
    /// named by its file and line.
    #[test]
    fn every_workflow_download_keeps_the_tls_floor() {
        let dir = repo_root().join(".github/workflows");
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&dir)
            .expect("the workflows are in the tree")
            .map(|e| e.expect("a workflow entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "yml" || x == "yaml"))
            .collect();
        files.sort();
        assert!(!files.is_empty(), "no workflow to read");
        let mut downloads = 0;
        let mut gaps = Vec::new();
        for file in &files {
            let text = std::fs::read_to_string(file).expect("a workflow reads");
            let (n, lines) = floor_gaps(&text);
            downloads += n;
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            gaps.extend(
                lines
                    .iter()
                    .map(|l| format!(".github/workflows/{name}:{l}")),
            );
        }
        assert!(downloads > 0, "the workflows hold no download to check");
        assert!(
            gaps.is_empty(),
            "downloads without --proto '=https' --tlsv1.2: {}",
            gaps.join(", ")
        );
    }

    #[test]
    fn a_workflow_download_without_the_tls_floor_is_found() {
        let good = "          curl -fsSL --proto '=https' --tlsv1.2 -o x https://example.com/x\n";
        assert_eq!(floor_gaps(good), (1, vec![]));
        for half in ["--proto '=https' ", "--tlsv1.2 "] {
            let (n, gaps) = floor_gaps(&good.replace(half, ""));
            assert_eq!((n, gaps), (1, vec![1]), "a download without {half}");
        }
        // A command over three lines is one, named by its first line, and
        // the floor may stand on a line after it.
        let split =
            "run: |\n  x=1\n  curl -fsSL --retry 5 \\\n    -o x \\\n    https://example.com/x\n";
        assert_eq!(floor_gaps(split), (1, vec![3]));
        let kept = "  curl -fsSL -o x \\\n    --proto '=https' --tlsv1.2 \\\n    https://e/x\n";
        assert_eq!(floor_gaps(kept), (1, vec![]));
        let after = format!("{split}  echo done\n  curl -fsSL -o y https://example.com/y\n");
        assert_eq!(floor_gaps(&after), (2, vec![3, 7]));
        // A call of an API, a comment and a word that only names curl are
        // no download.
        let api = "  role=$(curl -fsS -H \"Accept: x\" \\\n    \"https://api.example.com/x\")\n";
        assert_eq!(floor_gaps(api), (0, vec![]));
        assert_eq!(
            floor_gaps("# curl -fsSL x\nfor tool in curl minisign; do\n"),
            (0, vec![])
        );
    }

    #[test]
    fn the_bound_and_a_failed_answer_end_it() {
        let (out, calls) = lane(vec![Some(vec![])], true, 2);
        assert_eq!(out, Outcome::TimedOut(None));
        assert_eq!(
            calls,
            ["list", "start", "wait", "list", "wait", "list", "wait"]
        );
        let (out, _) = lane(vec![Some(vec![run(4, C, "queued", "")])], true, 0);
        assert_eq!(out, Outcome::TimedOut(Some("u4".into())));
        assert_eq!(lane(vec![None], true, 9).0, Outcome::NoList);
        assert_eq!(lane(vec![Some(vec![])], false, 9).0, Outcome::NoStart);
    }
}
