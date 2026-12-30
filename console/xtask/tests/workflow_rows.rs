//! What a pull request shows of the workflows that answer it. A job that is
//! skipped there is a check that did not pass to lean, which ends a finished
//! cycle for it, so no job is kept from pull requests by the event that
//! started the run: its steps are.

use std::fs;
use std::path::Path;

/// The jobs of `workflow` whose own `if` keeps them from every pull request,
/// where the workflow runs on pull requests at all. A condition on the event
/// that names the pull request too, as for one from a fork, is no such.
fn skipped_on_a_pull_request(workflow: &str) -> Vec<String> {
    let block = |top: &str| -> Vec<&str> {
        workflow
            .lines()
            .skip_while(|l| l.trim_end() != format!("{top}:"))
            .skip(1)
            .take_while(|l| l.is_empty() || l.starts_with([' ', '#']))
            .collect()
    };
    let key = |line: &str, depth: usize| -> Option<String> {
        let word = line.strip_prefix(&" ".repeat(depth))?;
        let named = word.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
        named.then(|| word.split(':').next().unwrap_or("").to_string())
    };
    if !block("on")
        .iter()
        .any(|l| key(l, 2).as_deref() == Some("pull_request"))
    {
        return Vec::new();
    }
    let (mut job, mut conditions) = (String::new(), Vec::<(String, String)>::new());
    let mut inside = false;
    for line in block("jobs") {
        if let Some(name) = key(line, 2) {
            (job, inside) = (name, false);
        } else if let Some(name) = key(line, 4) {
            inside = name == "if";
            if inside {
                conditions.push((job.clone(), line.to_string()));
            }
        } else if inside {
            // A condition over several lines.
            conditions.last_mut().unwrap().1.push_str(line);
        }
    }
    conditions
        .into_iter()
        .filter(|(_, said)| said.contains("github.event_name"))
        .filter(|(_, said)| {
            !said.contains("github.event.pull_request.") && !said.contains("== 'pull_request'")
        })
        .map(|(job, _)| job)
        .collect()
}

#[test]
fn no_job_of_a_workflow_that_answers_a_pull_request_is_skipped_there_for_its_event() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    let mut read = 0;
    for file in fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        let text = fs::read_to_string(&path).unwrap();
        let skipped = skipped_on_a_pull_request(&text);
        assert!(
            skipped.is_empty(),
            "{}: {skipped:?} are skipped on a pull request, which lean takes for a check that did not pass: put the condition on their steps",
            path.display()
        );
        read += usize::from(text.contains("\n  pull_request:"));
    }
    assert!(read > 5, "{read} workflows answer a pull request");
}

#[test]
fn a_job_kept_from_pull_requests_by_the_event_is_named() {
    let of = |on: &str, job: &str| {
        skipped_on_a_pull_request(&format!(
            "name: x\non:\n{on}  push:\n    branches: [main]\njobs:\n  first:\n    runs-on: y\n  # A word.\n  second:\n{job}    steps:\n      - run: z\n        if: github.event_name == 'push'\n"
        ))
    };
    let pulls = "  pull_request:\n";
    for job in [
        "    if: github.event_name == 'push'\n",
        "    if: ${{ github.event_name != 'pull_request' }}\n",
        "    needs: first\n    if: >-\n      always() &&\n      github.event_name == 'push'\n",
    ] {
        assert_eq!(of(pulls, job), ["second"], "{job}");
        assert!(of("", job).is_empty(), "no pull request starts it: {job}");
    }
    for job in [
        "",
        "    if: ${{ !cancelled() }}\n",
        "    if: github.event_name == 'pull_request'\n",
        "    if: github.event_name == 'push' || github.event.pull_request.head.repo.full_name == github.repository\n",
    ] {
        assert!(of(pulls, job).is_empty(), "{job}");
    }
}
