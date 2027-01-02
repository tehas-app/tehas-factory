//! What a run of `cargo kani --output-format=terse` says of each proof it ran.

use std::collections::BTreeMap;

/// How Kani says that it ended a proof at `--harness-timeout`.
const TIMED_OUT: &str = "CBMC timed out.";

/// Holds the output of a run to `want`, the proofs it was to run, each as often
/// as it is there: every one ran and ended SUCCESSFUL, and no other ran.
/// `Err` has a line for each that did not.
pub fn held(want: &[String], out: &str) -> Result<(), String> {
    let mut wrong = Vec::new();
    let mut ran: BTreeMap<&str, usize> = BTreeMap::new();
    for (name, end) in ends(out, &mut wrong) {
        *ran.entry(name).or_default() += 1;
        match end {
            Some("SUCCESSFUL") => {}
            Some(TIMED_OUT) => wrong.push(format!("{name} did not end within its limit")),
            Some(end) => wrong.push(format!("{name} ended {end}")),
            None => wrong.push(format!("{name} has no end")),
        }
    }
    let mut asked: BTreeMap<&str, usize> = BTreeMap::new();
    for name in want {
        *asked.entry(name).or_default() += 1;
    }
    for (name, n) in &asked {
        let got = ran.get(name).copied().unwrap_or(0);
        if got == 0 {
            wrong.push(format!("{name} did not run"));
        } else if got != *n {
            wrong.push(format!("{name} ran {got} times, not {n}"));
        }
    }
    for name in ran.keys().filter(|name| !asked.contains_key(*name)) {
        wrong.push(format!("{name} ran and is not of this shard"));
    }
    let sum = format!(
        "Complete - {n} successfully verified harnesses, 0 failures, {n} total.",
        n = want.len()
    );
    if out.lines().filter(|l| *l == sum).count() != 1 {
        wrong.push(format!("Kani does not say once: {sum}"));
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("\n"))
    }
}

/// Each proof that began, with the word it ended with. Kani runs several at
/// once, each on a thread that says its number: at the proof's begin, and on a
/// line of its own before the proof's result.
fn ends<'a>(out: &'a str, wrong: &mut Vec<String>) -> Vec<(&'a str, Option<&'a str>)> {
    let mut proofs: Vec<(&str, Option<&str>)> = Vec::new();
    let mut open: BTreeMap<&str, usize> = BTreeMap::new();
    let mut thread = "";
    let mut last = None;
    for line in out.lines() {
        let (on, rest) = match line.strip_prefix("Thread ").and_then(|l| l.split_once(':')) {
            Some((n, rest)) if n.parse::<usize>().is_ok() => (n, rest.trim_start()),
            _ => ("", line),
        };
        if !on.is_empty() && rest.is_empty() {
            thread = on;
        } else if let Some(name) = rest
            .strip_prefix("Checking harness ")
            .and_then(|r| r.strip_suffix("..."))
        {
            open.insert(on, proofs.len());
            proofs.push((name, None));
        } else if let Some(end) = line.strip_prefix("VERIFICATION:- ") {
            match open.remove(thread) {
                Some(at) => {
                    proofs[at].1 = Some(end);
                    last = Some(at);
                }
                None => wrong.push(format!("a result has no proof: {end}")),
            }
        } else if line.starts_with(TIMED_OUT) {
            // The line behind the result of a proof that Kani ended.
            if let Some(at) = last.take() {
                proofs[at].1 = Some(TIMED_OUT);
            }
        }
    }
    proofs
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two threads, as Kani 0.68.0 writes them.
    const OUT: &str = "\
Kani Rust Verifier 0.68.0 (cargo plugin)
Thread 1: Checking harness a::one...
Thread 1:   - Stub: x :: y -> super :: z
Thread 0: Checking harness a::two...
Thread 1:\x20
VERIFICATION RESULT:
 ** 0 of 21 failed

VERIFICATION:- SUCCESSFUL
Verification Time: 0.065465495s

Thread 1: Checking harness b::three...
Thread 0:\x20
VERIFICATION RESULT:
 ** 0 of 859 failed (11 unreachable)

VERIFICATION:- SUCCESSFUL
Verification Time: 1.5558729s

Thread 1:\x20
VERIFICATION RESULT:
 ** 0 of 859 failed (11 unreachable)

VERIFICATION:- SUCCESSFUL
Verification Time: 2.5s

Manual Harness Summary:
Complete - 3 successfully verified harnesses, 0 failures, 3 total.
";

    fn want(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    fn three() -> Vec<String> {
        want(&["a::one", "a::two", "b::three"])
    }

    #[test]
    fn a_run_of_every_proof_once_is_held() {
        assert_eq!(held(&three(), OUT), Ok(()));
        // One at a time Kani names no thread.
        let one = "Checking harness a::one...\n\nVERIFICATION RESULT:\n\
            VERIFICATION:- SUCCESSFUL\n\
            Complete - 1 successfully verified harnesses, 0 failures, 1 total.\n";
        assert_eq!(held(&want(&["a::one"]), one), Ok(()));
    }

    #[test]
    fn a_proof_that_did_not_run_is_named() {
        let mut four = three();
        four.push("c::four".to_string());
        let why = held(&four, OUT).unwrap_err();
        assert!(why.starts_with("c::four did not run\n"), "{why}");
        let why = held(&want(&["a::one", "a::two"]), OUT).unwrap_err();
        assert!(
            why.starts_with("b::three ran and is not of this shard\n"),
            "{why}"
        );
    }

    #[test]
    fn a_proof_that_ran_twice_is_named() {
        let out = OUT.replace("b::three", "a::one");
        let why = held(&want(&["a::one", "a::two", "a::two"]), &out).unwrap_err();
        assert_eq!(why, "a::one ran 2 times, not 1\na::two ran 1 times, not 2");
        // Two crates may each hold a proof of one path.
        assert_eq!(held(&want(&["a::one", "a::one", "a::two"]), &out), Ok(()));
    }

    #[test]
    fn a_proof_that_did_not_end_successful_is_named() {
        // The second result is a::two's.
        let second = OUT.match_indices("SUCCESSFUL").nth(1).unwrap().0;
        for end in ["FAILED", "UNKNOWN", "UNDETERMINED"] {
            let mut out = OUT.to_string();
            out.replace_range(second..second + "SUCCESSFUL".len(), end);
            assert_eq!(
                held(&three(), &out).unwrap_err(),
                format!("a::two ended {end}")
            );
        }
        let cut = &OUT[..OUT
            .find("Thread 1: \nVERIFICATION RESULT:\n ** 0 of 859")
            .unwrap()];
        let why = held(&three(), cut).unwrap_err();
        assert!(why.starts_with("b::three has no end\nKani does not say once: "));
    }

    #[test]
    fn a_proof_that_kani_ended_at_its_limit_is_named_so() {
        // As Kani 0.68.0 wrote it, with --harness-timeout 8s.
        let out = "\
Thread 0: Checking harness proofs::hangs...
Thread 1: Checking harness proofs::quick...
Thread 1:\x20
VERIFICATION RESULT:
 ** 0 of 1 failed

VERIFICATION:- SUCCESSFUL
Verification Time: 0.0298113s

Thread 0:\x20
CBMC failed
VERIFICATION:- FAILED
CBMC timed out. You may want to rerun your proof with a larger timeout or use stubbing to reduce the size of the code the verifier reasons about.

Manual Harness Summary:
Verification failed for - proofs::hangs
Complete - 1 successfully verified harnesses, 1 failures, 2 total.
";
        let why = held(&want(&["proofs::hangs", "proofs::quick"]), out).unwrap_err();
        let first = "proofs::hangs did not end within its limit\n";
        assert!(why.starts_with(first), "{why}");
        assert!(!why.contains("proofs::quick"), "{why}");
    }

    #[test]
    fn a_result_without_a_proof_and_a_wrong_sum_are_refused() {
        let out = OUT.replace("Thread 0: Checking harness a::two...\n", "");
        let why = held(&three(), &out).unwrap_err();
        assert!(why.contains("a result has no proof: SUCCESSFUL"), "{why}");
        assert!(why.contains("a::two did not run"), "{why}");
        for sum in [
            "2 successfully verified harnesses, 1 failures, 3 total.",
            "",
        ] {
            let at = OUT.find("Complete - ").unwrap();
            let out = format!("{}Complete - {sum}\n", &OUT[..at]);
            assert!(held(&three(), &out)
                .unwrap_err()
                .starts_with("Kani does not say once: "));
        }
    }
}
