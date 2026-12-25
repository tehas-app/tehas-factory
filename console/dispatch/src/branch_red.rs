//! The branch's red word, `state/branch-red.json`: that the check read red
//! on one commit, and when. It stands for that commit and that check alone,
//! so a poll that cannot read the check can tell a branch that was red from
//! one it knows nothing of. The poll writes it as soon as it has read the
//! check, whatever it then decides; this is the one place that knows the
//! file. A file that is missing, damaged or of another check or branch is no
//! word.

use crate::settings::Settings;
use crate::snapshot::{hex, Check, StillRed};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tehas_core::file::{read_regular, write_atomic, Temp};
use tehas_core::home::{Home, State};
use tehas_core::time;

/// The most bytes of the file that are read.
const BOUND: u64 = 4096;

/// A red word as the file holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedWord {
    /// The check's name, as TEHAS_BRANCH_CHECK had it.
    check: String,
    branch: String,
    /// The commit, whole.
    pub head: String,
    /// When it was last read red.
    at: String,
}

impl RedWord {
    /// The word for a poll that cannot read the check: `cut` when the answer
    /// was cut, `tip` when the branch was read to be at the commit still.
    pub fn stands(&self, cut: bool, tip: bool) -> Check {
        Check::StillRed(StillRed {
            head: self.head.clone(),
            at: self.at.clone(),
            cut,
            tip,
        })
    }
}

/// The word kept for the check and the branch of the settings.
pub fn kept(home: &Path, c: &Settings) -> Option<RedWord> {
    let (bytes, _) = read_regular(&Home::new(home).state(State::BranchRed), BOUND).ok()?;
    let word: RedWord = serde_json::from_slice(&bytes).ok()?;
    let ours = word.check == c.branch_check && word.branch == c.branch;
    // A SHA-1 or a SHA-256, never a part of one.
    let commit = matches!(word.head.len(), 40 | 64) && hex(&word.head);
    let whole = commit && time::from_iso(&word.at).is_some();
    (ours && whole).then_some(word)
}

/// The file after a poll that read `check` at `now`; None when it did not
/// ask. A red answer is written, one that says the word stands leaves it, and
/// any other takes it away. A poll that did not ask, as a paused one, leaves
/// a word of its own settings. The error is the line to log.
pub fn keep(home: &Path, c: &Settings, check: Option<&Check>, now: i64) -> Result<(), String> {
    let file = Home::new(home).state(State::BranchRed);
    let said = |what: &str| format!("WARN: could not {what} {}", file.display());
    match check {
        Some(Check::Red(head)) => {
            let word = RedWord {
                check: c.branch_check.clone(),
                branch: c.branch.clone(),
                head: head.clone(),
                at: time::iso(now),
            };
            let text = serde_json::to_string(&word).map_err(|_| said("write"))?;
            let bytes = format!("{text}\n");
            write_atomic(&file, bytes.as_bytes(), 0o600, &Temp::Unique).map_err(|_| said("write"))
        }
        Some(Check::StillRed(_)) => Ok(()),
        None if kept(home, c).is_some() => Ok(()),
        _ => match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(said("remove")),
            _ => Ok(()),
        },
    }
}

/// A word red at `head`, for the tests of the read.
#[cfg(test)]
pub fn word(head: &str) -> RedWord {
    RedWord {
        check: "verify".into(),
        branch: "main".into(),
        head: head.into(),
        at: "2026-10-31T00:00:00Z".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use tehas_core::testdir::TestDir;

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
    const NOW: i64 = 1_793_404_800;

    fn settings(check: &str, branch: &str) -> Settings {
        Settings::parse(&serde_json::json!({"TEHAS_BRANCH_CHECK": check, "TEHAS_BRANCH": branch}))
    }

    /// A home whose last poll read the check red.
    fn red() -> (TestDir, std::path::PathBuf, Settings) {
        let d = TestDir::new("branch-red");
        let file = Home::new(d.path()).state(State::BranchRed);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let c = settings("verify", "main");
        keep(d.path(), &c, Some(&Check::Red(HEAD.into())), NOW).unwrap();
        (d, file, c)
    }

    #[test]
    fn a_red_answer_is_kept_whole_and_private_with_its_time() {
        let (d, file, c) = red();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            "{\"check\":\"verify\",\"branch\":\"main\",\"head\":\"0123456789abcdef0123456789abcdef01234567\",\"at\":\"2026-10-31T00:00:00Z\"}\n"
        );
        let mode = fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        // A later red answer moves the time, and the commit where it moved.
        let next = Check::Red("ba98".repeat(10));
        keep(d.path(), &c, Some(&next), NOW + 60).unwrap();
        let word = kept(d.path(), &c).unwrap();
        assert_eq!(
            word.stands(true, false),
            Check::StillRed(StillRed {
                head: "ba98".repeat(10),
                at: "2026-10-31T00:01:00Z".into(),
                cut: true,
                tip: false,
            })
        );
    }

    #[test]
    fn only_a_word_that_stands_or_a_poll_that_did_not_ask_leaves_it() {
        let still = kept(red().0.path(), &settings("verify", "main"))
            .unwrap()
            .stands(false, true);
        for (check, left) in [
            (Some(still), true),
            (None, true),
            (Some(Check::Done(HEAD.into())), false),
            (Some(Check::Pending(HEAD.into())), false),
            (Some(Check::None), false),
            (Some(Check::Unknown(HEAD.into())), false),
            (Some(Check::Unreadable), false),
        ] {
            let (d, file, c) = red();
            let before = fs::read(&file).unwrap();
            keep(d.path(), &c, check.as_ref(), NOW + 60).unwrap();
            assert_eq!(fs::read(&file).ok(), left.then_some(before), "{check:?}");
            // With no file there is nothing to take away, and nothing to say.
            assert_eq!(keep(d.path(), &c, Some(&Check::None), NOW), Ok(()));
            assert_eq!(keep(d.path(), &c, Some(&Check::None), NOW), Ok(()));
        }
    }

    /// Another check, another branch or no check at all: no word, and the
    /// next poll takes the file away, though it asked nothing.
    #[test]
    fn a_change_of_the_settings_drops_it() {
        for c in [
            settings("gate", "main"),
            settings("verify", "dev"),
            settings("", "main"),
        ] {
            let (d, file, old) = red();
            assert_eq!(kept(d.path(), &c), None);
            keep(d.path(), &c, None, NOW).unwrap();
            assert!(!file.exists());
            assert_eq!(kept(d.path(), &old), None);
        }
    }

    #[test]
    fn a_damaged_file_is_no_word_and_is_taken_away() {
        let good = r#"{"check":"verify","branch":"main","head":"0123456789abcdef0123456789abcdef01234567","at":"2026-10-31T00:00:00Z"}"#;
        let (d, file, c) = red();
        fs::write(&file, good).unwrap();
        assert!(kept(d.path(), &c).is_some());
        for bad in [
            String::new(),
            good[..40].to_string(),
            "main is red\n".to_string(),
            good.replace("01234567\"", "0123456F\""),
            good.replace(HEAD, &HEAD[..12]),
            good.replace("2026-10-31T00:00:00Z", "yesterday"),
            good.replace(",\"at\":\"2026-10-31T00:00:00Z\"", ""),
            format!("{good}{}", " ".repeat(BOUND as usize)),
        ] {
            fs::write(&file, &bad).unwrap();
            assert_eq!(kept(d.path(), &c), None, "{bad:?}");
            keep(d.path(), &c, None, NOW).unwrap();
            assert!(!file.exists(), "{bad:?}");
        }
    }

    #[test]
    fn a_file_that_cannot_be_written_or_removed_is_said() {
        let (d, file, c) = red();
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        for (check, what) in [(Check::Red(HEAD.into()), "write"), (Check::None, "remove")] {
            assert_eq!(
                keep(d.path(), &c, Some(&check), NOW),
                Err(format!("WARN: could not {what} {}", file.display()))
            );
        }
    }
}
