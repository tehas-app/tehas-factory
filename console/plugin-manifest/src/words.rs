//! The words a plugin's manifest may ask for, one row each: what the word
//! lets a plugin do, whether it needs the admin's own grant, and whether a
//! grants line takes it. The tests hold the rows to the manifest's reader
//! ([`grant::check`]), to the reader of the grants line ([`crate::ask_v2`])
//! and to the review's table ([`crate::review::TABLE`]).
//!
//! The list describes and grants nothing: no reader asks it yet.

use crate::grant;

/// Whether a grants line takes a word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    Given,
    /// No grants line takes it, and why, for the plugin's author.
    NotYet(&'static str),
}

/// One word, or one family of words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Word {
    /// The word as the manual writes it, a value as `<value>`.
    pub form: &'static str,
    /// A word of this form that a manifest may ask for.
    pub example: &'static str,
    /// What it lets the plugin do, as a person weighs it.
    pub does: &'static str,
    /// Whether [`crate::held`] keeps it for the admin's own grant.
    pub persons_path: bool,
    pub grant: Grant,
}

impl Word {
    /// What a word of a family starts with. None: the form is the word.
    fn front(&self) -> Option<&'static str> {
        self.form.split_once('<').map(|(front, _)| front)
    }
}

/// Every word [`grant::check`] takes. Of two families whose fronts fit one
/// word the first is its row, so the narrower one stands first.
pub const WORDS: &[Word] = &[
    Word {
        form: "view",
        example: "view",
        does: "its /out is served behind the sign-in, and a view in the plugins menu that opens in the dock: everyone the sign-in lets in sees it",
        persons_path: false,
        grant: Grant::Given,
    },
    Word {
        form: "view:<id>",
        example: "view:energy",
        does: "one of its views, the part of its /out at that view's path, is served behind the sign-in and opens from the plugins menu: everyone the sign-in lets in sees it",
        persons_path: false,
        grant: Grant::Given,
    },
    Word {
        form: "menu",
        example: "menu",
        does: "its granted views are listed in the plugins menu of the front page, by its name and their labels, each in the dock or a new tab: names and labels are public, as live/ is",
        persons_path: false,
        grant: Grant::Given,
    },
    Word {
        form: "product",
        example: "product",
        does: "reads all of the product's code, read only, in every run",
        persons_path: false,
        grant: Grant::Given,
    },
    Word {
        form: "model:<tokens>",
        example: "model:2000",
        does: "chat completions through a socket, up to the tokens of the grant a run",
        persons_path: false,
        grant: Grant::Given,
    },
    Word {
        form: "model:images",
        example: "model:images",
        does: "images in its model requests, each carried in the request and never fetched: what it sends of the product's pages goes to the model",
        persons_path: false,
        grant: Grant::Given,
    },
    Word {
        form: "action:<id>",
        example: "action:refresh",
        does: "a button in the view: a signed-in person asks for a refresh",
        persons_path: false,
        grant: Grant::Given,
    },
    Word {
        form: "tool:<id>",
        example: "tool:find",
        does: "the chats it names may call it: each call is a run with the caller's arguments and the plugin's /state read only, and its answer goes to the model",
        persons_path: false,
        grant: Grant::Given,
    },
    Word {
        form: "skill:<id>",
        example: "skill:grill",
        does: "its text from the pinned commit goes into the chats' instructions",
        persons_path: false,
        grant: Grant::Given,
    },
    Word {
        form: "hook:after:change.offered",
        example: "hook:after:change.offered",
        does: "a run on each change a cycle offers for review, the event change.offered; its summary is on the pull request for every reader of the repository",
        persons_path: false,
        grant: Grant::Given,
    },
    Word {
        form: "hook:before:<event>",
        example: "hook:before:cycle.started",
        does: "a run before the event it names, whose answer lets the event happen or stops it: before cycle.started it reads the issue, and the files it leaves go into the cycle's given directory, where the cycle's agents read them",
        persons_path: true,
        grant: Grant::NotYet(
            "It holds work in a person's place, and a grants line cannot say yet what its answer may hold.",
        ),
    },
    Word {
        form: "hook:<when>:<event>",
        example: "hook:after:cycle.ended",
        does: "a run on the event it names",
        persons_path: false,
        grant: Grant::NotYet(
            "The one hook a grants line takes in this release is hook:after:change.offered.",
        ),
    },
    Word {
        form: "history",
        example: "history",
        does: "reads the product's commits and what each changed, read only, in every run",
        persons_path: false,
        grant: Grant::NotYet("This release gives no run the product's history."),
    },
    Word {
        form: "files",
        example: "files",
        does: "reads the files people attached to issues, read only, as tehas fetched and checked them",
        persons_path: false,
        grant: Grant::NotYet("This release gives no run the files of an issue."),
    },
    Word {
        form: "cycles",
        example: "cycles",
        does: "reads the factory's cycles and the issues they are for, read only, with the text people wrote in them",
        persons_path: false,
        grant: Grant::NotYet("What it gives beyond the list of cycles is not settled, and this release gives no run any of it."),
    },
    Word {
        form: "issues",
        example: "issues",
        does: "reads the product's issues, read only, with the text people wrote in them",
        persons_path: false,
        grant: Grant::NotYet("This release gives no run the product's issues."),
    },
    Word {
        form: "pages",
        example: "pages",
        does: "reads the pages kept for issues, and has pages of its own for an issue served behind the sign-in, with the files people attached to it",
        persons_path: false,
        grant: Grant::NotYet("Whether it reads pages, serves them or both is not settled, and this release does neither."),
    },
    Word {
        form: "feed:<name>",
        example: "feed:host",
        does: "reads the feed it names, read only, as it stood when the run started",
        persons_path: false,
        grant: Grant::NotYet("This release gives no run a feed."),
    },
    Word {
        form: "live:<name>",
        example: "live:status",
        does: "reads what the factory does now, read only: its status, its running cycles, its analytics or its plugins, by the name",
        persons_path: false,
        grant: Grant::NotYet("This release gives no run the factory's live state."),
    },
    Word {
        form: "industry:<name>",
        example: "industry:logs",
        does: "reads anything the industry over this factory keeps under that name, such as its logs, read only",
        persons_path: false,
        grant: Grant::NotYet("What it gives is not settled, and this release gives no run anything of an industry."),
    },
    Word {
        form: "keep",
        example: "keep",
        does: "keeps files of its own from one run to the next, in a folder that no other plugin reads",
        persons_path: false,
        grant: Grant::NotYet("This release keeps no files for a plugin between its runs."),
    },
    Word {
        form: "record",
        example: "record",
        does: "leaves records in the factory's state store, which name issues and files and stay as history",
        persons_path: false,
        grant: Grant::NotYet("This release takes no records from a run."),
    },
    Word {
        form: "issue:draft",
        example: "issue:draft",
        does: "drafts an issue: a person reads it after the run, and only when that person says so is it filed, under their own login",
        persons_path: false,
        grant: Grant::NotYet(
            "This release shows a run's draft to nobody, so no person could file it.",
        ),
    },
    Word {
        form: "issue:advisory",
        example: "issue:advisory",
        does: "files an issue in the factory's name for an advisory on a package the product uses, and the factory builds it as an ordinary cycle: the first person in between is the one who merges",
        persons_path: false,
        grant: Grant::NotYet("This release files no issue for a plugin."),
    },
    Word {
        form: "every:<period>",
        example: "every:5m",
        does: "a run each time the period has passed, with no person present",
        persons_path: false,
        grant: Grant::NotYet("This release starts no run on a schedule."),
    },
    Word {
        form: "clock:<days>@<times>",
        example: "clock:mon-fri@06:00",
        does: "a run at each of the times on the days it names, with no person present",
        persons_path: false,
        grant: Grant::NotYet("This release starts no run on a schedule."),
    },
    Word {
        form: "phase:<id>",
        example: "phase:review",
        does: "passes or holds a cycle at the phase it names",
        persons_path: true,
        grant: Grant::NotYet(
            "It holds work in a person's place, and a grants line cannot say yet whether it may hold or only pass.",
        ),
    },
    Word {
        form: "answer:<kind>",
        example: "answer:review",
        does: "answers the questions of that kind in a person's place: a person's own answer wins",
        persons_path: true,
        grant: Grant::NotYet(
            "It answers in a person's place, and this release takes no answer from a plugin.",
        ),
    },
    Word {
        form: "device:<name>",
        example: "device:camera",
        does: "its view may use the device it names, such as the camera: the browser still asks the person",
        persons_path: false,
        grant: Grant::NotYet("This release opens no device to a view."),
    },
    Word {
        form: "frame",
        example: "frame",
        does: "lists outside pages in the plugins menu: the admin names each address, and the person's browser loads it",
        persons_path: false,
        grant: Grant::NotYet(
            "A grants line cannot name the pages yet, and only the admin may choose them.",
        ),
    },
    Word {
        form: "viewer:login",
        example: "viewer:login",
        does: "learns the login of the person who is signed in: its view without a press, and a run that the person's press starts",
        persons_path: false,
        grant: Grant::NotYet("Whether its view learns the login without a press is not settled, and this release tells it to no view and no run."),
    },
    Word {
        form: "net:",
        example: "net:",
        does: "reaches the network through the host, only at the addresses its manifest declares",
        persons_path: false,
        grant: Grant::NotYet(
            "Only an adapter reaches the network, and an adapter is not granted by a grants line.",
        ),
    },
    Word {
        form: "http",
        example: "http",
        does: "sends an adapter's requests through the host, only to the addresses its manifest declares",
        persons_path: false,
        grant: Grant::NotYet(
            "It is an adapter's alone, and an adapter is not granted by a grants line.",
        ),
    },
];

/// The row of a word that [`grant::check`] takes. None: it refuses the word.
pub fn row(word: &str) -> Option<&'static Word> {
    grant::check(word).ok()?;
    WORDS.iter().find(|w| w.form == word).or_else(|| {
        WORDS
            .iter()
            .find(|w| w.front().is_some_and(|front| word.starts_with(front)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::TABLE;
    use crate::{ask_v2, grants, held};

    const C: &str = "0123456789abcdef0123456789abcdef01234567";

    /// The plain words of `grant::check`, whose own list is private.
    const PLAIN: [&str; 19] = [
        "product",
        "history",
        "files",
        "cycles",
        "issues",
        "pages",
        "keep",
        "model:images",
        "feed:advisories",
        "industry:logs",
        "view",
        "menu",
        "record",
        "issue:draft",
        "issue:advisory",
        "net:",
        "http",
        "viewer:login",
        "frame",
    ];

    /// A word of each family of `grant::check`, and the form of its row.
    const FAMILIES: [(&str, &str); 20] = [
        ("model:2000", "model:<tokens>"),
        ("action:refresh", "action:<id>"),
        ("tool:find", "tool:<id>"),
        ("view:energy", "view:<id>"),
        ("skill:grill", "skill:<id>"),
        ("feed:mesh", "feed:<name>"),
        ("feed:advisories", "feed:<name>"),
        ("live:running", "live:<name>"),
        ("industry:logs", "industry:<name>"),
        ("industry:room", "industry:<name>"),
        ("every:90m", "every:<period>"),
        ("clock:daily@06:00,18:00", "clock:<days>@<times>"),
        ("hook:after:change.offered", "hook:after:change.offered"),
        ("hook:before:change.offered", "hook:before:<event>"),
        ("hook:after:change.merged", "hook:<when>:<event>"),
        ("hook:during:lunch", "hook:<when>:<event>"),
        ("phase:build", "phase:<id>"),
        ("answer:plan", "answer:<kind>"),
        ("device:microphone", "device:<name>"),
        ("model:images", "model:images"),
    ];

    /// The rows, which a loop over none of them would pass.
    fn rows() -> &'static [Word] {
        assert!(!WORDS.is_empty(), "the list has no row");
        WORDS
    }

    #[test]
    fn a_manifest_may_ask_for_every_example_and_it_is_of_its_own_row() {
        for w in rows() {
            assert_eq!(grant::check(w.example), Ok(()), "{}", w.example);
            assert_eq!(row(w.example), Some(w), "{}", w.example);
        }
    }

    #[test]
    fn a_form_stands_once() {
        for (i, w) in rows().iter().enumerate() {
            assert!(WORDS[..i].iter().all(|o| o.form != w.form), "{}", w.form);
        }
    }

    #[test]
    fn a_row_is_given_exactly_when_the_grants_line_takes_the_word() {
        for w in rows() {
            let given = w.grant == Grant::Given;
            assert_eq!(ask_v2(w.example).is_ok(), given, "{}", w.example);
            let line = grants(&format!("{C} {}", w.example));
            assert_eq!(line.is_ok(), given, "{}: {line:?}", w.example);
        }
    }

    #[test]
    fn a_word_of_a_persons_path_is_one_held_for_the_admin() {
        for w in rows() {
            assert_eq!(held(w.example), w.persons_path, "{}", w.example);
        }
    }

    #[test]
    fn every_word_the_manifests_reader_takes_has_a_row() {
        for word in PLAIN {
            assert_eq!(grant::check(word), Ok(()), "{word}");
            assert!(row(word).is_some(), "{word}");
        }
        for (word, form) in FAMILIES {
            assert_eq!(grant::check(word), Ok(()), "{word}");
            assert_eq!(row(word).map(|w| w.form), Some(form), "{word}");
        }
    }

    #[test]
    fn a_word_the_manifests_reader_refuses_has_no_row() {
        assert!(row("view").is_some());
        for word in ["weather", "views", "every:", "every:<period>", "phase:1"] {
            assert_eq!(row(word), None, "{word}");
        }
    }

    /// The two readers hold a word to one row, whatever its value: what the
    /// manifest's reader takes has a row, and the row says what the grants
    /// line's reader does.
    #[test]
    fn a_row_speaks_for_every_value_of_its_word() {
        let values = [
            "",
            "a",
            "A",
            "1",
            "-",
            "a-b",
            "a_b",
            "a.b",
            "a1",
            "a:b",
            "5m",
            "60m",
            "status",
            "images",
            "logs",
            "draft",
            "advisories",
            "mon@06:00",
            "after:change.offered",
            "before:change.offered",
            "after:work",
            "seventeen-letters",
        ];
        let fronts = rows().iter().map(|w| w.example.split(':').next().unwrap());
        let mut taken = 0;
        for front in fronts.chain(["needs", "gate", "cycle", "factory-read", "merge"]) {
            let words = values.iter().map(|v| format!("{front}:{v}"));
            for word in words.chain([front.to_string()]) {
                let asked = grant::check(&word).is_ok();
                assert_eq!(row(&word).is_some(), asked, "{word}");
                if let Some(w) = row(&word) {
                    taken += 1;
                    let given = w.grant == Grant::Given;
                    assert_eq!(ask_v2(&word).is_ok(), given, "{word}");
                }
            }
        }
        assert!(taken > WORDS.len(), "{taken} words were taken");
    }

    /// The review's table has one row this list has not: see
    /// [`words_only_the_grants_line_knows`].
    #[test]
    fn a_given_row_has_the_sentence_of_the_review() {
        let given = |w: &&Word| w.grant == Grant::Given;
        let mut ours: Vec<_> = WORDS
            .iter()
            .filter(given)
            .map(|w| (w.form, w.does))
            .collect();
        let reviews = TABLE.iter().filter(|r| r.word != "needs:<name>");
        let mut theirs: Vec<_> = reviews.map(|r| (r.word, r.does)).collect();
        ours.sort_unstable();
        theirs.sort_unstable();
        assert_eq!(ours, theirs);
    }

    #[test]
    fn a_row_says_what_the_word_does_and_why_no_line_takes_it() {
        for w in rows() {
            assert!(!w.does.is_empty(), "{}", w.form);
            if let Grant::NotYet(why) = w.grant {
                assert!(why.starts_with(|c: char| c.is_ascii_uppercase()), "{why}");
                assert!(why.ends_with('.'), "{why}");
                // No ticket number: a plugin's author reads this.
                assert!(
                    !why.contains(|c: char| c == '#' || c.is_ascii_digit()),
                    "{why}"
                );
            }
        }
    }

    /// Where the readers differ the other way: the grants line's reader
    /// takes these, and a manifest that asks for one is refused.
    #[test]
    fn words_only_the_grants_line_knows() {
        for word in ["model", "needs:specs"] {
            assert!(ask_v2(word).is_ok(), "{word}");
            assert!(grant::check(word).is_err(), "{word}");
            assert_eq!(row(word), None, "{word}");
        }
        assert!(grants(&format!("{C} needs:specs")).is_ok());
        assert!(grants(&format!("{C} model")).is_err());
    }

    /// A count with a zero in front may be asked, and no grants line takes
    /// it as it was asked.
    #[test]
    fn a_count_with_a_zero_in_front_is_asked_and_not_granted() {
        assert_eq!(grant::check("model:007"), Ok(()));
        assert!(ask_v2("model:007").is_ok());
        assert!(grants(&format!("{C} model:7")).is_ok());
        assert!(grants(&format!("{C} model:007")).is_err());
    }
}
