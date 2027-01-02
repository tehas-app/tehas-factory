//! The words table: each row is reached, and each says no more than its form
//! carries.

use std::collections::BTreeSet;
use std::path::PathBuf;

use tehas_adapter_api::sockets::Port;
use tehas_forge::exit::{self, End, Form, Kind, NoForge};
use tehas_forge::words::{echoed, name, place, words, ROWS};
use tehas_forge::{gh, native};
use tehas_forge_supervise::rules::{Why, MAX_WRITES};
use tehas_forge_supervise::wire::Cause;
use tehas_ports::{At, Lost, Outcome, Passing, Pool, Refusal, Sent, Unread};

use crate::common::{call, calls, failures, run};

fn end(outcome: Outcome, form: Form) -> End {
    End::Outcome {
        outcome,
        cause: None,
        form,
    }
}

/// The end a cycle's rule is answered with.
fn ruled(why: Why) -> End {
    End::Outcome {
        outcome: why.outcome(),
        cause: why.cause(),
        form: Form::Frame,
    }
}

#[test]
fn every_row_is_reached_and_every_end_has_words() {
    let mut reached = BTreeSet::new();
    for call in calls() {
        for end in failures() {
            reached.insert(place(&call, &end).expect("a row for every end"));
            let words = words(&call, &end);
            assert!(!words.is_empty() && !words.contains(['{', '}']), "{words}");
        }
    }
    assert_eq!(reached.len(), ROWS.len(), "a row no end reaches");
}

#[test]
fn a_bare_conflict_never_says_what_changed() {
    for call in calls() {
        for lost in [Lost::Changed, Lost::Gone, Lost::HeadMoved, Lost::Elsewhere] {
            let bare = end(Outcome::Conflict(lost), Form::Frame);
            assert_eq!(name(&bare), "conflict");
            assert_eq!(
                words(&call, &bare),
                "a conflict, and the answer does not say of what. Read it again"
            );
        }
    }
    let edit = call(Port::BlueprintWrites, "edit");
    let typed = end(Outcome::Conflict(Lost::Changed), Form::Typed);
    assert_eq!(name(&typed), "conflict changed");
    assert_eq!(
        words(&edit, &typed),
        "did not edit #7: another account changed its title or body after it was read. Read it again"
    );
}

#[test]
fn a_diff_too_large_has_its_own_words_in_both_forms() {
    let diff = call(Port::CodeHost, "diff");
    for form in [Form::Frame, Form::Typed] {
        assert_eq!(
            words(
                &diff,
                &end(Outcome::Unread(Unread::TooLarge), form),
            ),
            "#7 is too large to show as a diff: the code host gives no diff of a change this size, or the diff is longer than 64 MiB. Read it with git"
        );
    }
    let list = call(Port::CodeHost, "changes");
    let too_large = end(Outcome::Unread(Unread::TooLarge), Form::Typed);
    assert_eq!(
        words(&list, &too_large),
        "an item is too large to read whole"
    );
    let malformed = end(Outcome::Unread(Unread::Malformed), Form::Typed);
    assert!(!words(&diff, &malformed).contains("too large to show as a diff"));
}

#[test]
fn a_bare_spent_names_the_time_and_no_pool() {
    let spent = Outcome::Spent {
        pool: Pool::Search,
        until: At::new(0),
    };
    let read = call(Port::Blueprints, "search");
    assert_eq!(name(&end(spent.clone(), Form::Frame)), "spent");
    assert_eq!(name(&end(spent.clone(), Form::Typed)), "spent search");
    assert_eq!(
        words(&read, &end(spent, Form::Frame)),
        "the budget is spent until 1970-01-01T00:00:00Z"
    );
}

#[test]
fn a_cycles_rules_have_their_own_words() {
    let comment = call(Port::BlueprintWrites, "comment");
    let said = |why| words(&comment, &ruled(why));
    assert_eq!(
        said(Why::Spent),
        format!("this cycle has made its {MAX_WRITES} writes, its limit; nothing was written")
    );
    assert_eq!(
        said(Why::CommentScope),
        "comments only on this cycle's own issue and on issues it created"
    );
    assert_eq!(
        said(Why::EditScope),
        "edits only issues this cycle created, never its own or another"
    );
    assert_eq!(said(Why::ReadOnly), "read-only: nothing was written");
    assert_eq!(
        said(Why::Late),
        "did not run this: its time went while it waited. Nothing was written; ask again"
    );
    assert!(said(Why::Marker).contains("for example a tehas marker, a used approval mark"));
}

/// A merge the factory did not send says why, and never the words of a write
/// whose own end is not known: one with no record is not merged, one behind
/// an earlier merge may be, by that one.
#[test]
fn a_merge_that_was_held_back_says_why() {
    let unavailable = |sent, cause| End::Outcome {
        outcome: Outcome::Unavailable {
            why: Passing::Timeout,
            sent,
        },
        cause: Some(cause),
        form: Form::Frame,
    };
    let none = unavailable(Sent::No, Cause::NotRecorded);
    let held = unavailable(Sent::Maybe, Cause::EarlierMerge);
    let call = call(Port::CodeHostWrites, "merge-as");
    assert_eq!(
        words(&call, &none),
        "not merged: the factory could not first keep a record of this merge, so nothing was sent. Ask again"
    );
    assert_eq!(
        words(&call, &held),
        "an earlier merge of this pull request may have been made, and its end is not known, so this one was not sent. Read #7 before you ask again"
    );
    assert_eq!(exit::native(&none, call.kind()), 6);
    assert_eq!(exit::native(&held, call.kind()), 7);
    // A cause beside an outcome that is not its own names nothing.
    let wrong = unavailable(Sent::Maybe, Cause::NotRecorded);
    assert_eq!(name(&wrong), "unavailable maybe-sent timeout");
}

/// An upstream that does not know the call's scope word: a read and a write
/// say so in the same words, with the status of any other `forbidden`.
#[test]
fn a_call_the_upstream_does_not_serve_yet_says_so() {
    let end = End::Outcome {
        outcome: Outcome::Forbidden,
        cause: Some(Cause::NotServed),
        form: Form::Frame,
    };
    assert_eq!(name(&end), "forbidden not-served");
    for call in calls() {
        assert_eq!(
            words(&call, &end),
            "the upstream does not serve this call yet; nothing was sent to the code host"
        );
        assert_eq!(exit::native(&end, call.kind()), 9);
        assert_eq!(exit::gh(&end, call.kind()), 1);
    }
}

#[test]
fn the_supervisors_own_refusals_claim_no_answer_of_the_host() {
    let write = call(Port::CodeHostWrites, "comment-change");
    let edit = call(Port::BlueprintWrites, "edit");
    let unsent = |why| Outcome::Unavailable {
        why,
        sent: Sent::No,
    };
    for (call, outcome, part) in [
        (
            write,
            unsent(Passing::Unreachable),
            "the host's places are all taken",
        ),
        (write, unsent(Passing::Broken), "changed before the write"),
        (edit, Outcome::NotFound, "did not edit #7"),
        (write, Outcome::Forbidden, "this container may not ask this"),
        (
            write,
            Outcome::Unread(Unread::TooLarge),
            "its mentions are broken",
        ),
        (
            write,
            Outcome::Unread(Unread::Inconsistent),
            "may have been written, and its end is not known",
        ),
    ] {
        let said = words(&call, &end(outcome, Form::Frame));
        assert!(said.contains(part), "{said}");
    }
}

/// A merge that is refused names each right it needs, whichever way it was
/// answered; the other writes keep their words.
#[test]
fn a_forbidden_merge_names_the_rights_it_needs() {
    let merge = call(Port::CodeHostWrites, "merge-as");
    for form in [Form::Frame, Form::Typed] {
        let said = words(&merge, &end(Outcome::Forbidden, form));
        for part in [
            "did not merge #7",
            "a pull request that the App opened",
            "Contents and Pull requests write",
            "Actions, Checks and Commit statuses read",
        ] {
            assert!(said.contains(part), "{said}");
        }
    }
    let other = call(Port::CodeHostWrites, "comment-change");
    assert!(!words(&other, &end(Outcome::Forbidden, Form::Frame)).contains("merge"));
}

#[test]
fn a_write_that_may_be_made_says_so() {
    let maybe = Outcome::Unavailable {
        why: Passing::Timeout,
        sent: Sent::Maybe,
    };
    let of = |method| {
        words(
            &call(Port::BlueprintWrites, method),
            &end(maybe.clone(), Form::Typed),
        )
    };
    assert_eq!(
        of("comment"),
        "may have made the comment of #7, and its end is not known: timed out; it may have been sent. Read #7 before you ask again"
    );
    assert!(of("open-blueprint").starts_with("may have opened the issue, and its end"));
    let held = end(Outcome::Refused(Refusal::Exists), Form::Typed);
    let open = call(Port::BlueprintWrites, "open-blueprint");
    assert!(words(&open, &held).starts_with("did not open it: an earlier open of this title"));
    for call in calls() {
        let said = words(&call, &End::NoReply);
        let write = call.kind() == Kind::Write;
        let maybe = match call.method {
            "merge-as" => "the merge of #7 may have been made, and its end is not known",
            _ => "may have been written, and its end is not known",
        };
        assert_eq!(said.starts_with(maybe), write, "{said}");
    }
}

/// A cycle's blueprint write answers in an `ok` also where the connection to
/// the adapter host failed, so `broken` has the same words in both forms.
#[test]
fn a_writes_broken_connection_is_not_the_sites_error() {
    for call in calls().into_iter().filter(|c| c.kind() == Kind::Write) {
        for form in [Form::Frame, Form::Typed] {
            for (sent, part) in [
                (Sent::No, "not sent: the connection to the adapter host"),
                (
                    Sent::Maybe,
                    "not known: the connection to the adapter host broke",
                ),
            ] {
                let why = Passing::Broken;
                let said = words(&call, &end(Outcome::Unavailable { why, sent }, form));
                assert!(said.contains(part), "{said}");
                assert!(!said.contains("ended in error"), "{said}");
            }
        }
    }
}

/// An `unread` in a frame is the project pin's, with nothing written, or a
/// maybe-sent end its reader did not know; and a reply that is missing, cut or
/// late says nothing of the write. The words of each say the end is not known.
#[test]
fn a_write_with_no_known_end_is_never_said_to_be_unwritten() {
    let mut seen = 0;
    for call in calls().into_iter().filter(|c| c.kind() == Kind::Write) {
        for end in failures() {
            let open = match &end {
                End::Outcome { outcome, .. } => matches!(
                    outcome,
                    Outcome::Unread(_)
                        | Outcome::Unavailable {
                            sent: Sent::Maybe,
                            ..
                        }
                ),
                other => *other == End::NoReply,
            };
            if !open {
                continue;
            }
            seen += 1;
            let said = words(&call, &end);
            assert!(said.contains("its end is not known"), "{said}");
            assert!(!said.to_lowercase().contains("nothing"), "{said}");
        }
    }
    assert!(seen > 50, "{seen}");
}

/// pi-rukas holds a merge by the first words, and takes the others for an
/// old program of the name, which it then probes.
#[test]
fn no_line_has_the_words_another_program_reads() {
    let mut lines = vec![native::help(), gh::help()];
    let typed = "issue view 7: unknown flag: --json";
    for call in calls() {
        for end in failures() {
            for said in ["a b", typed, "\ncommand held (not a merge)"] {
                lines.push(native::line(said, &call, &end));
                lines.push(gh::line(said, &call, &end));
            }
        }
    }
    let args = ["unknown", "flag:", "--json", "\ncommand held (not a merge)"];
    for program in ["gh", "tehas-forge"] {
        let mut runs: Vec<Vec<&str>> = (0..args.len()).map(|n| args[n..].to_vec()).collect();
        runs.push(vec![typed]);
        runs.push(vec!["site", "version", typed]);
        for args in runs {
            let mut line = vec![program];
            line.extend(args);
            let (_, out, err) = run(&line);
            lines.extend([out, err]);
        }
    }
    for text in lines {
        assert!(!text.contains("unknown flag: --json"), "{text}");
        for line in text.lines() {
            assert!(!line.starts_with("command held"), "{line}");
        }
    }
}

#[test]
fn a_line_is_one_line_with_its_kind_and_no_control_character() {
    let end = End::NoForge {
        why: NoForge::Missing,
        socket: PathBuf::from("/a\n\u{1b}[31m{it}"),
    };
    let view = call(Port::Blueprints, "blueprint");
    assert_eq!(
        native::line("blueprint view", &view, &end),
        "tehas-forge: blueprint view: no-forge missing: no socket at /a\\n\\u{1b}[31m{it}\n"
    );
    assert_eq!(
        gh::line("issue\tview 7", &view, &end),
        "gh: issue\\tview 7: no-forge missing: no socket at /a\\n\\u{1b}[31m{it} (tehas-forge)\n"
    );
    assert_eq!(echoed("a\u{9b}b\u{7f}é"), "a\\u{9b}b\\u{7f}é");
    assert_eq!(
        echoed("a\u{202e}b\u{200b}\u{e0001}"),
        "a\\u{202e}b\\u{200b}\\u{e0001}"
    );
}
