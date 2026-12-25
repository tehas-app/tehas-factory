//! The public names of tehas 2.1 that 2.2 renamed: one row per row of the
//! public rename map, thirteen carried names and four carried texts. A loader
//! that answers an old word shows [`Row::notice`]. A later release ends the
//! old words and says so one release ahead. The rows are generated with
//! the codemod that renamed the tree; do not edit the table by hand, change
//! the map and run it again.

/// The release that deprecated these names.
pub const DEPRECATED_IN: &str = "2.2";

/// The old words of the table that nothing uses any more: the writes log, its
/// setting and its verb, which refuses, and the five token folders. The update
/// removes the folders; the first one from 2.1 reads `github-cycle` once
/// before that, for its record of the ids (console/ops/src/github.rs).
const UNUSED: [&str; 7] = [
    "github-writes",
    "github-cycle",
    "github-session",
    "github-access",
    "github-release",
    "github-logins",
    "TEHAS_GITHUB_WRITES_LOG",
];

/// One carried name: the old word, the new one, the kind of public thing it
/// names, and the reason the old word still answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub old: &'static str,
    pub new: &'static str,
    pub kind: &'static str,
    pub note: &'static str,
}

impl Row {
    /// The line a loader shows when it meets the old word: what replaces it,
    /// or that nothing uses it any more. Its promise is given only for a word
    /// that is truly read.
    pub fn notice(&self) -> String {
        let kind = match self.kind {
            "state" => "file",
            "verb" => "command",
            kind => kind,
        };
        let old = format!("{kind} `{}` is deprecated since {DEPRECATED_IN}", self.old);
        if UNUSED.contains(&self.old) {
            return format!("{old} and nothing uses it any more: take it out");
        }
        format!(
            "{old}: use `{}`. The old name is still read; a later release ends that and says so one release ahead.",
            self.new
        )
    }
}

/// The thirteen carried names of the map's `[[name]]` rows, in the map's
/// order, each in the form it is public in.
const NAMES: [Row; 13] = [
    Row {
        old: "github-failures",
        new: "adapter-failures",
        kind: "state",
        note: "the failures file health reads",
    },
    Row {
        old: "github-writes",
        new: "adapter-writes",
        kind: "state",
        note: "the log of the writes that reached GitHub, kept by the gh shim",
    },
    Row {
        old: "github-token",
        new: "adapter-token",
        kind: "verb",
        note: "tehasbot's token verb, called by units, the shim and the relay",
    },
    Row {
        old: "github-cycle",
        new: "adapter-cycle",
        kind: "state",
        note: "the cycle's token dir: removed at upgrade, so no token stays behind",
    },
    Row {
        old: "github-session",
        new: "adapter-session",
        kind: "state",
        note: "the session's token dir: removed at upgrade, so no token stays behind",
    },
    Row {
        old: "github-access",
        new: "adapter-access",
        kind: "state",
        note: "the access token dir: removed at upgrade, so no token stays behind",
    },
    Row {
        old: "github-release",
        new: "adapter-release",
        kind: "state",
        note: "the release token dir: removed at upgrade, so no token stays behind",
    },
    Row {
        old: "github-logins",
        new: "adapter-logins",
        kind: "state",
        note: "the token dirs of single callers: removed at upgrade, so no token stays behind",
    },
    Row {
        old: "TEHAS_GITHUB_APP_ID",
        new: "TEHAS_ADAPTER_APP_ID",
        kind: "setting",
        note: "the id of the factory's code host App",
    },
    Row {
        old: "TEHAS_GITHUB_RENEW_EVERY",
        new: "TEHAS_ADAPTER_RENEW_EVERY",
        kind: "setting",
        note: "how often the token renews",
    },
    Row {
        old: "TEHAS_GITHUB_APP_KEY",
        new: "TEHAS_ADAPTER_APP_KEY",
        kind: "setting",
        note: "where the App's private key is read",
    },
    Row {
        old: "TEHAS_GITHUB_API",
        new: "TEHAS_ADAPTER_API",
        kind: "setting",
        note: "the api root an instance may name",
    },
    Row {
        old: "TEHAS_GITHUB_WRITES_LOG",
        new: "TEHAS_ADAPTER_WRITES_LOG",
        kind: "setting",
        note: "the file the writes log goes to",
    },
];

/// The four carried texts of the map's `[[text]]` rows, in the map's order,
/// matched as written.
const TEXTS: [Row; 4] = [
    Row {
        old: "github-app.pem",
        new: "adapter-app.pem",
        kind: "state",
        note: "the App's private key under the config dir",
    },
    Row {
        old: "github-app.client-id",
        new: "adapter-app.client-id",
        kind: "state",
        note: "the sign-in client id under the config dir",
    },
    Row {
        old: "github-app.client-secret",
        new: "adapter-app.client-secret",
        kind: "state",
        note: "the sign-in client secret under the config dir",
    },
    Row {
        old: "tehas github",
        new: "tehas adapter",
        kind: "verb",
        note: "the person's command for the code host checks",
    },
];

/// The thirteen carried-name rows, in the map's order.
pub fn name_rows() -> Vec<Row> {
    NAMES.to_vec()
}

/// The four text rows, in the map's order.
pub fn text_rows() -> Vec<Row> {
    TEXTS.to_vec()
}

/// Every carried row, the names then the texts, as the map holds them.
pub fn rows() -> Vec<Row> {
    NAMES.iter().chain(TEXTS.iter()).copied().collect()
}

/// The carried row of an old public word, when there is one.
pub fn carried(old: &str) -> Option<Row> {
    rows().into_iter().find(|row| row.old == old)
}

/// The carried row of a new public word, when an old one is carried under it.
pub fn carried_new(new: &str) -> Option<Row> {
    rows().into_iter().find(|row| row.new == new)
}

/// Say the row's notice on standard error: units and the relay read stdout.
pub fn announce(row: &Row) {
    eprintln!("tehas: {}", row.notice());
}

/// The path a config file or a log is read from: `new` where it stands, else
/// the carried old file beside it, said of with the row's notice. Writes go
/// to `new` alone; the caller checks owner and mode over what returns.
pub fn readable(new: &std::path::Path) -> Option<std::path::PathBuf> {
    if new.exists() {
        return Some(new.to_path_buf());
    }
    // A log file is named by its file row: `adapter-writes` plus `.log`.
    let stem = new.file_name()?.to_str()?;
    let log = stem.strip_suffix(".log");
    let row = carried_new(stem).or_else(|| carried_new(log?))?;
    let old = match log {
        Some(_) => format!("{}.log", row.old),
        None => row.old.to_string(),
    };
    let old = new.with_file_name(old);
    if old.exists() {
        announce(&row);
        return Some(old);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_holds_thirteen_names_and_four_texts() {
        assert_eq!(name_rows().len(), 13);
        assert_eq!(text_rows().len(), 4);
        assert_eq!(rows().len(), 17);
    }

    #[test]
    fn every_row_carries_a_word_that_changed_and_a_reason() {
        for row in rows() {
            assert!(!row.old.is_empty() && !row.new.is_empty(), "{row:?}");
            assert_ne!(row.old, row.new, "{row:?}");
            assert!(matches!(row.kind, "state" | "verb" | "setting"), "{row:?}");
            assert!(!row.note.is_empty(), "{row:?}");
        }
    }

    #[test]
    fn the_notice_names_both_words_and_no_release_that_ends_the_old_one() {
        for (old, begins) in [
            (
                "github-app.pem",
                "file `github-app.pem` is deprecated since 2.2: use `adapter-app.pem`.",
            ),
            (
                "tehas github",
                "command `tehas github` is deprecated since 2.2: use `tehas adapter`.",
            ),
            (
                "TEHAS_GITHUB_APP_ID",
                "setting `TEHAS_GITHUB_APP_ID` is deprecated since 2.2: use `TEHAS_ADAPTER_APP_ID`.",
            ),
        ] {
            assert_eq!(
                carried(old).unwrap().notice(),
                format!("{begins} The old name is still read; a later release ends that and says so one release ahead.")
            );
        }
    }

    #[test]
    fn a_word_nothing_uses_is_not_said_to_be_read() {
        for old in UNUSED {
            let line = carried(old).unwrap().notice();
            assert!(!line.contains("still read"), "{line}");
        }
        assert_eq!(
            carried("TEHAS_GITHUB_WRITES_LOG").unwrap().notice(),
            "setting `TEHAS_GITHUB_WRITES_LOG` is deprecated since 2.2 and nothing uses it any more: take it out"
        );
    }

    #[test]
    fn an_old_word_finds_its_row_and_a_new_one_does_not() {
        assert_eq!(
            carried("TEHAS_GITHUB_APP_ID").map(|r| r.new),
            Some("TEHAS_ADAPTER_APP_ID")
        );
        assert_eq!(carried("tehas github").map(|r| r.kind), Some("verb"));
        assert_eq!(carried("adapter-failures"), None);
        assert_eq!(carried("TEHAS_ADAPTER_APP_ID"), None);
    }

    /// The law of the table: a row nothing under console/ or host/ reads fails here.
    #[test]
    fn every_row_of_the_table_has_a_reader() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut tree = String::new();
        for dir in ["console", "host"] {
            walk(&root.join(dir), &mut tree);
        }
        assert!(tree.len() > 100_000, "the walk found no tree to read");
        for row in rows() {
            assert!(
                tree.contains(row.new),
                "no reader for {} as {}",
                row.old,
                row.new
            );
        }
    }

    /// A `Vars` that never saw the load still answers the new word under the old.
    #[test]
    fn the_settings_text_falls_back_to_the_old_word() {
        use crate::settings::load::Vars;
        let mut vars = Vars::new([]);
        vars.set("TEHAS_GITHUB_APP_ID", "9");
        vars.set("TEHAS_ADAPTER_APP_ID", "1");
        vars.set("TEHAS_GITHUB_API", "https://gitea.example/api/v1");
        assert_eq!(vars.text("TEHAS_ADAPTER_APP_ID"), "1");
        assert_eq!(
            vars.text("TEHAS_ADAPTER_API"),
            "https://gitea.example/api/v1"
        );
        assert_eq!(vars.text("TEHAS_REPO"), "");
    }

    /// The tree's text, the table's own file aside: naming is not reading.
    fn walk(dir: &std::path::Path, out: &mut String) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !matches!(name.as_str(), "target" | ".git" | "node_modules") {
                    walk(&path, out);
                }
            } else if name != "carry.rs" {
                if let Ok(text) = std::fs::read_to_string(&path) {
                    out.push_str(&text);
                }
            }
        }
    }
}
