//! A cycle's writes through forge.sock, held to the relay's rules: the
//! relay's tests that serve a request whole, the count and the dedupe of
//! two connections at once, the time of a write from its arrival, and a
//! write made once.

use std::sync::Barrier;

use super::*;

/// What `w` was asked to write, in order.
fn wrote(w: &World) -> Vec<p::Write> {
    w.wrote().into_iter().map(|w| w.what).collect()
}

fn opens(w: &World) -> usize {
    wrote(w)
        .into_iter()
        .filter(|w| matches!(w, p::Write::OpenBlueprint(_)))
        .count()
}

fn world() -> World {
    World::new()
        .ticket(3, |t| t.title("the cycle's issue"))
        .blueprint(99, |b| b.title("t").body("b").author("alice"))
}

fn open_args(title: &str, body: &str) -> Item {
    let new = p::NewBlueprint {
        title: title.to_string(),
        body: p::Body::Text(body.to_string()),
        markers: vec![],
    };
    encode(&(new,)).expect("encodes")
}

pub(super) fn comment_args(n: u64, body: &str) -> Item {
    encode(&(bp(n), body, Vec::<p::Marker>::new())).expect("encodes")
}

fn edit_args(n: u64, title: &str) -> Item {
    encode(&(
        bp(n),
        Some(title),
        None::<String>,
        p::MarkerEdit::default(),
        p::Revision::new("any"),
    ))
    .expect("encodes")
}

/// The typed answer of a call's end, or its outcome word.
fn answered<T: serde::de::DeserializeOwned>(end: &[Body]) -> Result<T, String> {
    let last = end.last().ok_or("no end")?;
    if let Some(item) = last.get("ok") {
        let got: p::Got<T> = decode(&item).map_err(|e| format!("{e:?}"))?;
        return got.map_err(|o| format!("{o:?}"));
    }
    Err(last.text("outcome").unwrap_or("none").to_string())
}

fn served(world: &World) -> Served {
    let site: Arc<dyn p::Site> = Arc::new(FakeSite::new(world));
    Served::temp(site).expect("served")
}

/// The relay's `serve_answers_a_request_with_the_link_of_what_it_wrote`:
/// the comment lands, as asked, and its link comes back.
#[test]
fn a_cycles_comment_answers_the_link_of_what_it_wrote() {
    let w = world();
    let served = served(&w);
    let mut c = Container::on(edge(served.dir().to_path_buf(), Who::Cycle));
    c.ask(Port::BlueprintWrites, "comment", comment_args(3, "hi"));
    let posted: p::Posted<p::CommentId> = answered(&c.until_end()).expect("posted");
    assert!(posted.link.as_str().starts_with("https://fake.test/"));
    c.close();
    assert_eq!(
        wrote(&w),
        vec![p::Write::Comment {
            on: bp(3),
            body: p::Body::Text("hi".to_string()),
            markers: vec![]
        }]
    );
}

/// The relay's `serve_lets_a_cycle_edit_the_issue_it_created_and_no_other`.
#[test]
fn a_cycle_edits_the_issue_it_created_and_no_other() {
    let w = world();
    let served = served(&w);
    let mut c = Container::on(edge(served.dir().to_path_buf(), Who::Cycle));
    let mut ask = |method: &str, args: Item| {
        c.ask(Port::BlueprintWrites, method, args);
        c.until_end()
    };
    let forbidden = |end: &[Body]| end.last().and_then(|b| b.text("outcome")) == Some("forbidden");
    assert!(forbidden(&ask("edit", edit_args(3, "x"))));
    assert!(forbidden(&ask("edit", edit_args(99, "x"))));
    assert!(forbidden(&ask("comment", comment_args(99, "x"))));
    let opened: p::Posted<p::BlueprintNo> =
        answered(&ask("open-blueprint", open_args("t", "b"))).expect("opened");
    let n = opened.id.get();
    let edited: p::WebLink = answered(&ask("edit", edit_args(n, "x"))).expect("edited");
    assert!(edited.as_str().starts_with("https://fake.test/"));
    let _: p::Posted<p::CommentId> =
        answered(&ask("comment", comment_args(n, "x"))).expect("commented");
    c.close();
    let kinds: Vec<String> = wrote(&w)
        .iter()
        .map(|w| match w {
            p::Write::OpenBlueprint(_) => "open".to_string(),
            p::Write::EditBlueprint { no, .. } => format!("edit {}", no.get()),
            p::Write::Comment { on, .. } => format!("comment {}", on.get()),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "open".to_string(),
            format!("edit {n}"),
            format!("comment {n}")
        ]
    );
}

/// A write the cycle's rules forbid says which rule, in the closed word
/// beside `forbidden`: comment scope, edit scope and the spent count.
#[test]
fn a_forbidden_write_names_the_rule_that_forbade_it() {
    let w = world();
    let served = served(&w);
    let rule = |end: &[Body]| {
        let last = end.last().expect("an end");
        assert_eq!(last.text("outcome"), Some("forbidden"), "{end:?}");
        last.text(wire::RULE).map(str::to_string)
    };
    let mut c = Container::on(edge(served.dir().to_path_buf(), Who::Cycle));
    c.ask(Port::BlueprintWrites, "comment", comment_args(99, "x"));
    assert_eq!(rule(&c.until_end()).as_deref(), Some("comment-scope"));
    c.ask(Port::BlueprintWrites, "edit", edit_args(99, "x"));
    assert_eq!(rule(&c.until_end()).as_deref(), Some("edit-scope"));
    c.close();
    let mut spent = edge(served.dir().to_path_buf(), Who::Cycle);
    let rules = Rules::new(3, false);
    rules.hold().expect("held").run = crate::rules::MAX_WRITES;
    spent.rules = Some(Arc::new(rules));
    let mut c = Container::on(spent);
    c.ask(Port::BlueprintWrites, "comment", comment_args(3, "x"));
    assert_eq!(rule(&c.until_end()).as_deref(), Some("spent"));
    // A refusal of another kind names no rule.
    c.ask(
        Port::BlueprintWrites,
        "comment",
        comment_args(3, "<!-- tehas: x -->"),
    );
    let end = c.until_end();
    assert_eq!(end.last().and_then(|b| b.text("outcome")), Some("refused"));
    assert_eq!(end.last().and_then(|b| b.get(wire::RULE)), None);
    c.close();
    assert_eq!(wrote(&w), vec![]);
}

/// The relay's `a_request_left_at_the_end_is_answered_1`: a frame that
/// comes once the supervisor was told to stop is not run.
#[test]
fn a_frame_after_the_stop_is_not_run() {
    let w = world();
    let served = served(&w);
    let edge = edge(served.dir().to_path_buf(), Who::Cycle);
    let (mut ours, theirs) = UnixStream::pair().expect("a pair");
    ours.write_all(&wire::encode(&Ask {
        port: Port::BlueprintWrites,
        method: "comment".to_string(),
        args: comment_args(3, "hi"),
    }))
    .expect("writes");
    serve_one(theirs, &edge, &AtomicBool::new(true));
    assert_eq!(wrote(&w), vec![]);
}

/// The relay's `the_relay_asks_no_token_and_writes_through_the_port`: a
/// cycle's blueprint write rides the port, as the cycle, on the App's
/// token, and every write port's call is counted.
#[test]
fn a_cycles_write_rides_the_port_as_the_cycle_and_is_counted() {
    let host = Host::start();
    let e = edge(host.dir.clone(), Who::Cycle);
    let rules = e.rules.clone().expect("rules");
    let mut c = Container::on(e);
    c.ask(Port::BlueprintWrites, "comment", comment_args(3, "x"));
    c.until_end();
    c.ask(
        Port::CodeHostWrites,
        "set-draft",
        encode(&(ch(4), true)).expect("encodes"),
    );
    c.until_end();
    // A read on a write handle is no write.
    c.ask(
        Port::CodeHostWrites,
        "change",
        encode(&(ch(4), bound(5))).expect("encodes"),
    );
    c.until_end();
    c.close();
    let call = &host.calls("comment")[0];
    assert_eq!(call.text("scope"), Some("cycle"));
    let secret = call
        .get("token")
        .and_then(|t| t.get("secret").and_then(|s| s.text().map(str::to_string)))
        .expect("a secret");
    assert!(secret.starts_with("secret-App-"), "{secret}");
    assert_eq!(rules.hold().expect("the state").run, 2);
}

/// The relay's `a_read_only_instance_relays_nothing`: nothing is asked of
/// the host's write, the container hears the read-only refusal, and the
/// count does not rise.
#[test]
fn a_read_only_cycle_writes_nothing_through_the_edge() {
    let w = world();
    let served = served(&w);
    let mut e = edge(served.dir().to_path_buf(), Who::Cycle);
    let rules = Arc::new(Rules::new(3, true));
    e.rules = Some(rules.clone());
    let mut c = Container::on(e);
    c.ask(Port::BlueprintWrites, "comment", comment_args(3, "x"));
    let end = c.until_end();
    assert_eq!(end.last().and_then(|b| b.text("outcome")), Some("refused"));
    assert_eq!(end.last().and_then(|b| b.text("why")), Some("read-only"));
    c.close();
    assert_eq!(wrote(&w), vec![]);
    assert_eq!(rules.hold().expect("the state").run, 0);
}

/// The pull request a read-only cycle asked to open is kept on the host, as
/// the status reads it, and no other write of it is.
#[test]
fn the_pull_request_a_read_only_cycle_asked_is_kept_for_the_status() {
    let w = world();
    let served = served(&w);
    let home = tehas_core::testdir::TestDir::new("read-only-change");
    tehas_core::read_only::record(home.path(), 3, "cycle", "2026-12-01T10:00:00Z").expect("kept");
    let kept = || {
        let all = tehas_core::read_only::results(home.path(), "/nowhere/widget").expect("reads");
        all[0].get("change").cloned()
    };
    let new = p::NewChange {
        head: p::Branch::new("feature/issue-3").expect("a branch"),
        base: p::Branch::new("main").expect("a branch"),
        title: "Fix it".to_string(),
        body: p::Body::Text("The body.".to_string()),
        draft: false,
        closes: vec![],
    };
    for (read_only, method, args, change) in [
        (
            true,
            "comment-change",
            encode(&(ch(4), "x", Vec::<p::Marker>::new())),
            None,
        ),
        (true, "open-change", encode(&(&new,)), Some("Fix it")),
    ] {
        let mut e = edge(served.dir().to_path_buf(), Who::Cycle);
        e.rules = Some(Arc::new(Rules::new(3, read_only)));
        e.own = Arc::new(Own::new(home.path().to_path_buf()));
        let mut c = Container::on(e);
        c.ask(Port::CodeHostWrites, method, args.expect("encodes"));
        let end = c.until_end();
        assert_eq!(end.last().and_then(|b| b.text("why")), Some("read-only"));
        c.close();
        let kept = kept();
        assert_eq!(kept.as_ref().map(|c| c["title"].as_str().unwrap()), change);
        if let Some(kept) = kept {
            assert_eq!(kept["branch"], "feature/issue-3");
            assert!(kept["body"].as_str().unwrap().starts_with("The body."));
        }
    }
    assert_eq!(wrote(&w), vec![]);
}

/// A cycle's session with no rules writes nothing; its reads go on.
#[test]
fn a_cycle_without_rules_writes_nothing() {
    let host = Host::start();
    let mut e = edge(host.dir.clone(), Who::Cycle);
    e.rules = None;
    let mut c = Container::on(e);
    c.ask(Port::BlueprintWrites, "comment", comment_args(3, "x"));
    let end = c.until_end();
    assert_eq!(
        end.last().and_then(|b| b.text("outcome")),
        Some("forbidden")
    );
    c.ask(Port::CodeHost, "facts", Item::Null);
    assert!(is_ok(&c.until_end()));
    c.close();
    assert!(host.calls("comment").is_empty());
}

/// A planning turn's writes are not the rules': no count, no scope, no
/// mention broken.
#[test]
fn a_turns_writes_are_not_held_by_a_cycles_rules() {
    let host = Host::start();
    let e = edge(host.dir.clone(), Who::Turn);
    let rules = e.rules.clone().expect("rules");
    let mut c = Container::on(e);
    c.ask(
        Port::CodeHostWrites,
        "comment-change",
        encode(&(ch(4), "to @alice", Vec::<p::Marker>::new())).expect("encodes"),
    );
    c.until_end();
    c.close();
    assert_eq!(rules.hold().expect("the state").run, 0);
    let sent = host.calls("comment-change");
    let args = sent[0].get("args").expect("args");
    let (_, body, _): (p::ChangeNo, String, Vec<p::Marker>) = decode(&args).expect("reads");
    assert_eq!(body, "to @alice");
}

/// A cycle's change text goes up masked and its mentions broken.
#[test]
fn a_cycles_change_text_goes_up_posted() {
    let host = Host::start();
    let mut c = Container::on(edge(host.dir.clone(), Who::Cycle));
    c.ask(
        Port::CodeHostWrites,
        "comment-change",
        encode(&(ch(4), "to @alice", Vec::<p::Marker>::new())).expect("encodes"),
    );
    c.until_end();
    c.close();
    let sent = host.calls("comment-change");
    let args = sent[0].get("args").expect("args");
    let (_, body, _): (p::ChangeNo, String, Vec<p::Marker>) = decode(&args).expect("reads");
    assert_eq!(body, "to @\u{200b}alice");
}

/// Two connections of one cycle, at once: the count holds across them.
/// Each asks 30 opens; 50 are made, and the other 10 are refused unsent.
#[test]
fn two_connections_at_once_make_at_most_fifty_writes() {
    let w = world();
    let served = served(&w);
    let edge = Arc::new(edge(served.dir().to_path_buf(), Who::Cycle));
    let start = Arc::new(Barrier::new(2));
    let runs: Vec<_> = (0..2)
        .map(|k| {
            let (edge, start) = (edge.clone(), start.clone());
            std::thread::spawn(move || {
                let mut c = Container::of(edge);
                start.wait();
                let mut made = 0;
                let mut refused = 0;
                for n in 0..30 {
                    c.ask(
                        Port::BlueprintWrites,
                        "open-blueprint",
                        open_args(&format!("issue {k}.{n}"), "b"),
                    );
                    let end = c.until_end();
                    match answered::<p::Posted<p::BlueprintNo>>(&end) {
                        Ok(_) => made += 1,
                        Err(word) => {
                            assert_eq!(word, "forbidden");
                            refused += 1;
                        }
                    }
                }
                c.close();
                (made, refused)
            })
        })
        .collect();
    let (made, refused) = runs
        .into_iter()
        .map(|r| r.join().expect("a connection"))
        .fold((0, 0), |(a, b), (m, r)| (a + m, b + r));
    assert_eq!((made, refused), (50, 10));
    assert_eq!(opens(&w), 50);
    let rules = edge.rules.clone().expect("rules");
    let state = rules.hold().expect("the state");
    assert_eq!(state.run, 50);
    assert_eq!(state.created.len(), 50);
}

/// A host whose blueprint open answers that it may have been made, and
/// whose title search finds nothing: every frame it reads is kept.
fn unsettled_host() -> Host {
    let dir = short_dir();
    let listener = UnixListener::bind(dir.join("cycle.sock")).expect("binds");
    let seen: Arc<Mutex<Vec<Frame>>> = Arc::default();
    let kept = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let kept = kept.clone();
            std::thread::spawn(move || {
                let mut line = Line { stream, seq: 0 };
                let mut next = 7;
                while let Some(f) = line.recv() {
                    kept.lock().expect("one lock").push(f.clone());
                    if f.kind != Kind::Call {
                        continue;
                    }
                    let answer = match f.body.text("method").unwrap_or_default() {
                        "open" => {
                            next += 1;
                            Item::Int(next - 1)
                        }
                        "drop" => continue,
                        "open-blueprint" => {
                            // Slow, so the other connection asks meanwhile.
                            std::thread::sleep(Duration::from_millis(300));
                            let got: p::Got<p::Posted<p::BlueprintNo>> =
                                Err(p::Outcome::Unavailable {
                                    why: p::Passing::Timeout,
                                    sent: p::Sent::Maybe,
                                });
                            encode(&got).expect("encodes")
                        }
                        "search" => {
                            let got: p::Got<p::Took<p::BlueprintHit>> = Ok(p::Took::default());
                            encode(&got).expect("encodes")
                        }
                        _ => Item::Null,
                    };
                    line.send(Kind::End, f.call, ok(answer));
                }
            });
        }
    });
    let named = Arc::default();
    Host { dir, seen, named }
}

/// Two connections of one cycle open one title at once, and the host may
/// have made the first: the second is refused unsent, and the host is
/// asked one open alone.
#[test]
fn two_connections_at_once_open_a_title_once() {
    let host = unsettled_host();
    let edge = Arc::new(edge(host.dir.clone(), Who::Cycle));
    let start = Arc::new(Barrier::new(2));
    let runs: Vec<_> = (0..2)
        .map(|_| {
            let (edge, start) = (edge.clone(), start.clone());
            std::thread::spawn(move || {
                let mut c = Container::of(edge);
                start.wait();
                c.ask(
                    Port::BlueprintWrites,
                    "open-blueprint",
                    open_args("A new issue", "Its text."),
                );
                let end = c.until_end();
                c.close();
                answered::<p::Posted<p::BlueprintNo>>(&end).expect_err("not made")
            })
        })
        .collect();
    let mut words: Vec<String> = runs
        .into_iter()
        .map(|r| r.join().expect("a connection"))
        .collect();
    words.sort();
    assert_eq!(
        words,
        [
            "Refused(Exists)".to_string(),
            "Unavailable { why: Timeout, sent: Maybe }".to_string()
        ]
    );
    assert_eq!(host.calls("open-blueprint").len(), 1);
    let rules = edge.rules.clone().expect("rules");
    let state = rules.hold().expect("the state");
    assert!(state.unknown.contains_key("A new issue"));
    assert_eq!(state.run, 2, "each was counted once it was admitted");
}

/// The relay's `a_request_ends_inside_the_wait_of_its_client`, on the
/// edge: a write's calls end [`rules::ANSWER_BY`] after its frame arrived,
/// and its wait for the cycle's state counts in that time.
#[test]
fn a_writes_calls_end_by_its_arrival_and_its_wait_counts() {
    let host = Host::start();
    let mut e = edge(host.dir.clone(), Who::Cycle);
    e.bound = Duration::from_secs(600);
    let rules = e.rules.clone().expect("rules");
    let mut c = Container::on(e);
    // A first call, so the handle is open and the next asks only the write.
    c.ask(
        Port::Blueprints,
        "blueprint",
        encode(&(bp(3), p::Depth::Cut { notes: 0 })).expect("encodes"),
    );
    c.until_end();
    let held = rules.hold().expect("the state");
    let sent = now_secs();
    c.ask(Port::BlueprintWrites, "comment", comment_args(3, "x"));
    std::thread::sleep(Duration::from_secs(3));
    drop(held);
    c.until_end();
    c.close();
    let call = &host.calls("comment")[0];
    let deadline = call.int("deadline").expect("a deadline");
    assert!(
        (sent + rules::ANSWER_BY..=sent + rules::ANSWER_BY + 1).contains(&deadline),
        "{deadline} against {sent}"
    );
}

/// The relay's run once (it removes the request before the write): a
/// write the host may have made is asked once, never again by the
/// supervisor on its own.
#[test]
fn a_write_whose_end_is_not_known_is_asked_once() {
    let host = unsettled_host();
    let mut c = Container::on(edge(host.dir.clone(), Who::Cycle));
    c.ask(
        Port::BlueprintWrites,
        "open-blueprint",
        open_args("A new issue", "Its text."),
    );
    let end = c.until_end();
    c.close();
    assert!(answered::<p::Posted<p::BlueprintNo>>(&end).is_err());
    assert_eq!(host.calls("open-blueprint").len(), 1);
    assert_eq!(host.calls("search").len(), 1);
}
