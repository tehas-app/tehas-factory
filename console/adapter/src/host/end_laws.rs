//! The end-table of one credential call, decided from the values of the
//! call alone: what the rows gave (`got`), the word the export itself
//! gave (`own`), and the readings the gate made of the call. No
//! component and no wire is in the room. A whole `got` stands against
//! every word of the plugin; an error `got` takes the word; a word that
//! says nothing was sent becomes maybe once a request left; the unread
//! and the code hosts own refusal stand where they stood
//! (tehas-app/tehas-factory#5533).

use super::{credential_end, left_host, GateReads, Item, Method};
use tehas_adapter_api::bindings::tehas::adapter::http::Rule;
use tehas_adapter_api::http::wire::{Decision, Fault};
use tehas_ports::{self as p, Passing, Sent};

/// The rows of the call stand taken whole: this is the answer the host
/// reads out of them.
fn whole() -> Result<Item, p::Outcome> {
    Ok(Item::Map(vec![(
        "token".to_string(),
        Item::Text("ghs_taken_whole".to_string()),
    )]))
}

/// The host made no end of its own: the rows never answered.
fn lost() -> Result<Item, p::Outcome> {
    Err(p::Outcome::Unavailable {
        why: Passing::Unreachable,
        sent: Sent::No,
    })
}

/// The words a lying plugin can speak at the end of a call whose rows
/// stand taken whole, beside the made up request the gate refused.
fn the_words() -> Vec<p::Outcome> {
    vec![
        p::Outcome::Forbidden,
        p::Outcome::Refused(p::Refusal::ReadOnly),
        p::Outcome::SignedOut,
        p::Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::No,
        },
    ]
}

#[test]
fn the_whole_rows_of_the_mint_stand_against_every_word_of_the_plugin() {
    for word in the_words() {
        let end = credential_end(
            Method::Mint,
            whole(),
            Some(word.clone()),
            GateReads {
                unread: false,
                refused: false,
                gate_refused: true,
                asked: true,
                out: false,
                limit: None,
            },
        );
        assert_eq!(
            end,
            whole(),
            "a whole answer of the rows ends the mint, whatever the plugin says after: {word:?}"
        );
    }
}

#[test]
fn the_whole_rows_of_the_sign_in_stand_against_every_word_of_the_plugin() {
    for word in the_words() {
        let end = credential_end(
            Method::SignedIn,
            whole(),
            Some(word.clone()),
            GateReads {
                unread: false,
                refused: false,
                gate_refused: true,
                asked: true,
                out: false,
                limit: None,
            },
        );
        assert_eq!(
            end,
            whole(),
            "a whole answer of the rows ends the sign-in, whatever the plugin says after: {word:?}"
        );
    }
}

#[test]
fn the_whole_rows_of_the_made_app_stand_against_every_word_of_the_plugin() {
    for word in the_words() {
        let end = credential_end(
            Method::AppMade,
            whole(),
            Some(word.clone()),
            GateReads {
                unread: false,
                refused: false,
                gate_refused: true,
                asked: true,
                out: false,
                limit: None,
            },
        );
        assert_eq!(
            end,
            whole(),
            "a whole answer of the rows ends the made App, whatever the plugin says after: {word:?}"
        );
    }
}

#[test]
fn an_error_of_the_rows_takes_the_word_of_the_plugin() {
    let end = credential_end(
        Method::Mint,
        lost(),
        Some(p::Outcome::Forbidden),
        GateReads {
            unread: false,
            refused: false,
            gate_refused: true,
            asked: true,
            out: false,
            limit: None,
        },
    );
    assert_eq!(
        end,
        Err(p::Outcome::Forbidden),
        "where the host has no answer of its own, the word of the plugin ends the call"
    );
}

#[test]
fn the_word_of_the_plugin_counts_only_where_the_gate_refused() {
    let end = credential_end(
        Method::Mint,
        lost(),
        Some(p::Outcome::Forbidden),
        GateReads {
            unread: false,
            refused: false,
            gate_refused: false,
            asked: true,
            out: false,
            limit: None,
        },
    );
    assert_eq!(
        end,
        lost(),
        "with no refusal of a request of the call, the hosts own error reading stands"
    );
}

#[test]
fn a_word_that_says_nothing_left_becomes_maybe_once_a_request_left() {
    let word = p::Outcome::Unavailable {
        why: Passing::Server,
        sent: Sent::No,
    };
    let end = credential_end(
        Method::Mint,
        lost(),
        Some(word),
        GateReads {
            unread: false,
            refused: false,
            gate_refused: true,
            asked: true,
            out: true,
            limit: None,
        },
    );
    assert_eq!(
        end,
        Err(p::Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        }),
        "once a request of the call has left the gate, no end says that nothing was sent"
    );
}

#[test]
fn a_word_that_says_nothing_left_stays_while_nothing_left() {
    let word = p::Outcome::Unavailable {
        why: Passing::Server,
        sent: Sent::No,
    };
    let end = credential_end(
        Method::Mint,
        lost(),
        Some(word.clone()),
        GateReads {
            unread: false,
            refused: false,
            gate_refused: true,
            asked: true,
            out: false,
            limit: None,
        },
    );
    assert_eq!(
        end,
        Err(word),
        "while no request of the call left, the word keeps its sent no"
    );
}

#[test]
fn the_unread_of_a_refused_answer_stands_over_the_word_of_the_plugin() {
    let end = credential_end(
        Method::SignedIn,
        whole(),
        Some(p::Outcome::Forbidden),
        GateReads {
            unread: true,
            refused: false,
            gate_refused: true,
            asked: true,
            out: false,
            limit: None,
        },
    );
    assert_eq!(
        end,
        Err(p::Outcome::Unread(p::Unread::Inconsistent)),
        "an answer the row would not take fails closed, whatever the plugin says"
    );
}

#[test]
fn the_sites_own_refusal_stands_over_the_word_of_the_plugin() {
    let end = credential_end(
        Method::SignedIn,
        whole(),
        Some(p::Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        }),
        GateReads {
            unread: false,
            refused: true,
            gate_refused: true,
            asked: true,
            out: true,
            limit: None,
        },
    );
    assert_eq!(
        end,
        Err(p::Outcome::Forbidden),
        "a refused code ends the sign-in forbidden, above the word of the plugin"
    );
}

#[test]
fn the_sites_own_refusal_stands_over_the_unread() {
    let end = credential_end(
        Method::SignedIn,
        whole(),
        None,
        GateReads {
            unread: true,
            refused: true,
            gate_refused: false,
            asked: true,
            out: false,
            limit: None,
        },
    );
    assert_eq!(
        end,
        Err(p::Outcome::Forbidden),
        "the sites own no holds its rank above the fail-closed unread"
    );
}

#[test]
fn a_plugin_that_asked_nothing_ends_the_call_with_its_own_word() {
    let end = credential_end(
        Method::Mint,
        whole(),
        Some(p::Outcome::Refused(p::Refusal::Invalid)),
        GateReads {
            unread: false,
            refused: false,
            gate_refused: false,
            asked: false,
            out: false,
            limit: None,
        },
    );
    assert_eq!(
        end,
        Err(p::Outcome::Refused(p::Refusal::Invalid)),
        "a call that asked the wire nothing ends with the word the export gave"
    );
}

#[test]
fn a_plugin_that_asked_nothing_and_spoke_nothing_ends_readonly() {
    let end = credential_end(
        Method::Mint,
        whole(),
        None,
        GateReads {
            unread: false,
            refused: false,
            gate_refused: false,
            asked: false,
            out: false,
            limit: None,
        },
    );
    assert_eq!(
        end,
        Err(p::Outcome::Refused(p::Refusal::ReadOnly)),
        "with no word from the export the hosts own clear word ends the call"
    );
}

#[test]
fn the_export_answers_for_the_app_call_and_no_reading_overthrows_it() {
    let end = credential_end(
        Method::App,
        lost(),
        None,
        GateReads {
            unread: false,
            refused: false,
            gate_refused: true,
            asked: true,
            out: false,
            limit: None,
        },
    );
    assert_eq!(
        end,
        lost(),
        "the app facts are the exports to answer: a gate refusal hands the call to no word"
    );
}

/// The one definition of having left, read against the decisions
/// themselves: an answer came, the bytes were out before a refusal or
/// before a failure that may have reached the wire, and an answer that
/// outgrew its cap had its request out upon the wire. A refusal or a
/// hold before the first byte asked nothing of it (tehas-app/tehas-factory#5533).
#[test]
fn only_the_decisions_that_sent_a_request_say_the_request_left() {
    for decision in [
        Decision::Answered,
        Decision::RefusedAfterSend(Rule::Secret),
        Decision::Failed(Fault::Timeout(Sent::Maybe)),
        Decision::Failed(Fault::TooLarge),
    ] {
        assert!(
            left_host(&decision),
            "this decision sent a request: {decision:?}"
        );
    }
    for decision in [
        Decision::Refused(Rule::Secret),
        Decision::Held,
        Decision::Failed(Fault::Timeout(Sent::No)),
    ] {
        assert!(
            !left_host(&decision),
            "this decision asked nothing of the wire: {decision:?}"
        );
    }
}

/// The turn belongs to every end of a credential call alike, the
/// exports own answers among them: an App or group call whose export
/// said unavailable with sent no ends maybe once a request of the call
/// left the gate, and keeps its no while nothing left
/// (tehas-app/tehas-factory#5533).
#[test]
fn the_exports_own_unavailable_of_a_component_call_turns_maybe_once_a_request_left() {
    for method in [Method::App, Method::IsGroup] {
        let end = credential_end(
            method,
            lost(),
            None,
            GateReads {
                unread: false,
                refused: false,
                gate_refused: false,
                asked: true,
                out: true,
                limit: None,
            },
        );
        assert_eq!(
            end,
            Err(p::Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::Maybe,
            }),
            "the component calls take the last turn too"
        );
        let kept = credential_end(
            method,
            lost(),
            None,
            GateReads {
                unread: false,
                refused: false,
                gate_refused: false,
                asked: true,
                out: false,
                limit: None,
            },
        );
        assert_eq!(
            kept,
            lost(),
            "while nothing of the call left, the exports word keeps its sent no"
        );
    }
}

/// The word of a plugin that a limit is used up, until a time of its own.
fn told_spent() -> Option<p::Outcome> {
    Some(p::Outcome::Spent {
        pool: p::Pool::Calls,
        until: p::At::new(7),
    })
}

/// The host has nothing of its rows: they answered, and gave nothing.
fn disagreed() -> Result<Item, p::Outcome> {
    Err(p::Outcome::Unread(p::Unread::Inconsistent))
}

/// The gate's readings of a call whose request was answered, with what the
/// host read of a limit in the last answer.
fn answered(limit: Option<p::At>) -> GateReads {
    GateReads {
        unread: false,
        refused: false,
        gate_refused: false,
        asked: true,
        out: true,
        limit,
    }
}

#[test]
fn a_limit_both_the_plugin_and_the_host_read_ends_the_call_with_the_hosts_time() {
    for method in [Method::Mint, Method::SignedIn] {
        assert_eq!(
            credential_end(
                method,
                disagreed(),
                told_spent(),
                answered(Some(p::At::new(900)))
            ),
            Err(p::Outcome::Spent {
                pool: p::Pool::Calls,
                until: p::At::new(900),
            }),
            "{}",
            method.word()
        );
    }
}

/// The word "spent" counts on nothing but a limit the host read too, and
/// that reading helps no other word and overthrows no end above it.
#[test]
fn every_other_disagreement_over_a_limit_stays_as_strict_as_it_was() {
    let limit = Some(p::At::new(900));
    for method in [Method::Mint, Method::SignedIn] {
        assert_eq!(
            credential_end(method, disagreed(), told_spent(), answered(None)),
            disagreed(),
            "a limit the host did not read"
        );
        for word in the_words() {
            assert_eq!(
                credential_end(method, disagreed(), Some(word.clone()), answered(limit)),
                disagreed(),
                "{word:?}"
            );
        }
        assert_eq!(
            credential_end(method, disagreed(), None, answered(limit)),
            disagreed(),
            "a plugin that said nothing of it"
        );
        assert_eq!(
            credential_end(method, whole(), told_spent(), answered(limit)),
            whole(),
            "rows taken whole"
        );
        let mut unread = answered(limit);
        unread.unread = true;
        assert_eq!(
            credential_end(method, whole(), told_spent(), unread),
            disagreed(),
            "an answer a row would not take"
        );
        let mut refused = answered(limit);
        refused.refused = true;
        assert_eq!(
            credential_end(method, disagreed(), told_spent(), refused),
            Err(p::Outcome::Forbidden),
            "the site's own no"
        );
    }
}

/// The time of a limit is the host's, whoever said the limit: the time the
/// host read, no nearer than a minute where that is past and no further than
/// an hour, and the minute where the host read none. So a plugin that asks off
/// its routes and says a limit until a time of its own is told by its word,
/// with no time it made up.
#[test]
fn the_time_of_a_limit_is_the_hosts_with_a_floor_and_a_cap() {
    let now = 1_000_000;
    let spent = |until| {
        Err(p::Outcome::Spent {
            pool: p::Pool::Calls,
            until: p::At::new(until),
        })
    };
    let mut off_its_routes = answered(None);
    off_its_routes.gate_refused = true;
    let word = credential_end(Method::Mint, disagreed(), told_spent(), off_its_routes);
    assert_eq!(word, spent(7), "the word is the plugin's");
    for (limit, want) in [
        (None, now + 60),
        (Some(now + 900), now + 900),
        (Some(now + 3_600), now + 3_600),
        (Some(now + 3_601), now + 3_600),
        (Some(i64::MAX), now + 3_600),
        (Some(now), now + 60),
        (Some(-1), now + 60),
    ] {
        assert_eq!(
            super::limit_held(word.clone(), limit.map(p::At::new), now),
            spent(want),
            "{limit:?}"
        );
    }
    let limit = Some(p::At::new(now + 900));
    for end in [whole(), disagreed(), Err(p::Outcome::Forbidden)] {
        assert_eq!(super::limit_held(end.clone(), limit, now), end);
    }
}
