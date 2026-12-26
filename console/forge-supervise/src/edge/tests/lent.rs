//! The laws of the token a supervisor lends its own calls for a container:
//! which calls carry it, that no merge is made with it, and that no frame
//! of a container asks for it.

use super::*;

/// The three containers' callers: a planning turn and a dev session are
/// served as the one `Turn`.
const CONTAINERS: [Who; 2] = [Who::Cycle, Who::Turn];

/// The secret of the last call of `method` the host was sent.
fn lent(host: &Host, method: &str) -> String {
    let calls = host.calls(method);
    let token = calls.last().expect("sent").get("token").expect("a token");
    let secret = token.get("secret").and_then(Item::text);
    secret.expect("a secret").to_string()
}

/// A read of checks and of runs carries the lend's token, a cycle's from
/// its lender and a turn's or a session's from its own source, and an
/// issue write of a cycle the App's. No reply holds a secret.
#[test]
fn the_reads_of_checks_and_runs_carry_the_lend_and_an_issue_write_the_apps() {
    let host = Host::start();
    let commit = p::CommitId::new("0123456789abcdef0123456789abcdef01234567").expect("a commit");
    let checks = encode(&(commit, None::<String>)).expect("encodes");
    let one = std::num::NonZeroU32::new(1).expect("one");
    let runs = encode(&(p::RunFilter::default(), one)).expect("encodes");
    for (who, source) in CONTAINERS.into_iter().zip(["Lender", "Turn"]) {
        let mut c = Container::on(edge(host.dir.clone(), who.clone()));
        c.ask(Port::CodeHost, "checks", checks.clone());
        c.until_end();
        let token = lent(&host, "checks");
        assert!(token.starts_with(&format!("secret-{source}-")), "{token}");
        c.ask(Port::Runs, "recent", runs.clone());
        c.until_end();
        let token = lent(&host, "recent");
        assert!(token.starts_with(&format!("secret-{source}-")), "{token}");
        if who == Who::Cycle {
            let note = encode(&(bp(3), "hello", Vec::<p::Marker>::new())).expect("encodes");
            c.ask(Port::BlueprintWrites, "comment", note);
            c.until_end();
            let token = lent(&host, "comment");
            assert!(token.starts_with("secret-App-"), "{token}");
        }
        let heard = String::from_utf8_lossy(&c.heard).to_string();
        assert!(!heard.contains("secret"), "a secret reached the container");
        c.close();
    }
}

/// The lend's token could merge, so who asks refuses it: a turn's and a
/// session's `merge` and `merge-as`, and a cycle's `merge`, with arguments
/// the host would take, end forbidden and nothing is sent, not even an open.
#[test]
fn no_merge_but_a_cycles_one_is_sent() {
    let host = Host::start();
    let commit = p::CommitId::new("0123456789abcdef0123456789abcdef01234567").expect("a commit");
    let how = p::MergeHow::Squash;
    let merge = encode(&(ch(4), &commit, how)).expect("encodes");
    let merge_as =
        encode(&(ch(4), &commit, "main", how, Some("a subject"), true)).expect("encodes");
    let mut asked = 0;
    for who in CONTAINERS {
        for (method, args) in [("merge", &merge), ("merge-as", &merge_as)] {
            let taken = crate::args::retyped(Port::CodeHostWrites, method, args);
            assert!(taken.is_ok(), "{method}: the host would take these");
            if who == Who::Cycle && method == crate::lend::MERGE {
                continue;
            }
            for args in [args.clone(), Item::Null] {
                let mut c = Container::on(edge(host.dir.clone(), who.clone()));
                c.ask(Port::CodeHostWrites, method, args);
                let end = c.until_end();
                assert_eq!(end.len(), 1, "{who:?} {method}");
                assert_eq!(end[0].text("outcome"), Some("forbidden"), "{method}");
                c.close();
                asked += 1;
            }
        }
    }
    assert_eq!(asked, 6);
    assert_eq!(host.seen().len(), 0, "the host was sent a frame");
}

/// No frame of a container asks a token: the mint and the credential
/// port's calls are refused, and nothing is sent.
#[test]
fn no_token_is_asked_through_the_socket() {
    let host = Host::start();
    let scope = Item::Map(vec![(
        "scope".to_string(),
        Item::Text("cycle-merge".to_string()),
    )]);
    for who in CONTAINERS {
        for (port, method) in [
            (Port::Mint, "cycle"),
            (Port::Credential, "mint"),
            (Port::Credential, "app"),
        ] {
            for args in [Item::Null, scope.clone()] {
                let mut c = Container::on(edge(host.dir.clone(), who.clone()));
                c.ask(port, method, args);
                let end = c.until_end();
                assert!(end.iter().all(|b| !b.has("ok")), "{who:?} {method}");
                let heard = String::from_utf8_lossy(&c.heard).to_string();
                assert!(!heard.contains("secret"), "{who:?} {method}");
                c.close();
            }
        }
    }
    assert_eq!(host.seen().len(), 0, "the host was sent a frame");
}
