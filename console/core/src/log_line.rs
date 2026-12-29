//! How a line of the dispatcher's log begins that says why an issue does not
//! start. An industry takes the issues named there out of those that are ready,
//! so the form is frozen for each minor (console/xtask/relied-on.json), and each
//! such line is made here. What it says behind the number is free.

use std::fmt::Display;

/// The issue starts at a later poll by itself.
pub const WAIT: &str = "wait";
/// The issue does not start until somebody acts.
pub const SKIP: &str = "skip";

/// The line of `word` for issue `n`, as it stands behind its time.
pub fn held(word: &str, n: impl Display, why: impl Display) -> String {
    format!("{word} #{n}: {why}")
}

/// That issue `n` waits, and why.
pub fn wait(n: impl Display, why: impl Display) -> String {
    held(WAIT, n, why)
}

/// That issue `n` is skipped, and why.
pub fn skip(n: impl Display, why: impl Display) -> String {
    held(SKIP, n, why)
}

/// Whether `line` may stand in the log: one that begins with either word names
/// its issue in the form of [`held`], or speaks of a pull request.
pub fn is_formed(line: &str) -> bool {
    let words = [WAIT, SKIP];
    let Some(rest) = words
        .iter()
        .find_map(|w| line.strip_prefix(w)?.strip_prefix(' '))
    else {
        return true;
    };
    let number = rest.strip_prefix('#').and_then(|r| r.split_once(": "));
    number.is_some_and(|(n, _)| n.parse::<u64>().is_ok()) || rest.starts_with("pull request #")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_names_its_issue_behind_its_word() {
        assert_eq!(
            wait(8, "its cycle is still running"),
            "wait #8: its cycle is still running"
        );
        assert_eq!(skip(8, "it is closed"), "skip #8: it is closed");
        for line in [
            &*wait(8, "a: b"),
            &skip(12, ""),
            "start #8",
            "waiting",
            "skip pull request #9: x",
        ] {
            assert!(is_formed(line), "{line}");
        }
        for line in [
            "skip issue 8: x",
            "wait 8: x",
            "skip #8 x",
            "wait #a: x",
            "skip #8",
            "wait for #8: x",
        ] {
            assert!(!is_formed(line), "{line}");
        }
    }
}
