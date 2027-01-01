//! The three commands around the factory's state: tehasbot status writes the
//! queue snapshot and runs tehasbot health beside it, and `tehas status`
//! prints the health file.

use crate::common;

use common::*;
use serde_json::{json, Value};
use std::fs::{self, File, OpenOptions};
use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use tehas_core::home::{Live, State};
use tehas_core::time::{from_iso, iso, now};
use tehas_ports::fake::{
    BoardOp, CodeHostOp, FakeSite, Fault, Faulty, Gate, Op, TicketsOp, World as FakeWorld,
};
use tehas_ports::{
    At, ChangeNo, CloseReason, Closer, Mark, MarkName, Refusal, State as Site, TicketKey, Write,
};

/// The ticket of the number, as the ports name it.
fn key(n: u64) -> TicketKey {
    TicketKey::Number(std::num::NonZeroU64::new(n).expect("a part has a number"))
}

/// The words the fixture labels carry, in tehas's typed marks: the words
/// of `host/labels.tsv` as the harness reads them, and any other word a
/// project's own mark.
fn mark_of(word: &str) -> Mark {
    typed_mark(word)
        .unwrap_or_else(|| Mark::Project(MarkName::new(word).expect("a label is a mark name")))
}

/// The four issues `reset()` seeds in the fake's world: the site every
/// served law of this file answers from when the law names no list of its
/// own.
fn open_site() -> FakeWorld {
    let w = served_world();
    for (n, word) in [
        (3, "tehas:ready"),
        (4, "tehas:ready"),
        (5, "tehas:awaiting-merge"),
        (6, "needs-human-attention"),
    ] {
        let m = mark_of(word);
        w.clone().ticket(n, |t| t.title("t").text("Words.").mark(m));
    }
    w
}

/// The `issue` fixture nodes, seeded on the fake's world: the number, the
/// state and the labels are read off the very JSON the stub answered with.
fn seed_issues(w: &FakeWorld, nodes: &[String]) {
    for node in nodes {
        let v: Value = serde_json::from_str(node).expect("an issue node");
        let n = v["number"].as_u64().expect("a number");
        let closed = v["state"] == "CLOSED";
        let marks: Vec<Mark> = v["labels"]["nodes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|l| l["name"].as_str())
                    .map(mark_of)
                    .collect()
            })
            .unwrap_or_default();
        let title = v["title"].as_str().unwrap_or("t").to_string();
        w.clone().ticket(n, move |t| {
            let mut t = t.title(&title).text("Words.");
            for m in &marks {
                t = t.mark(m.clone());
            }
            if closed {
                t = t.closed(CloseReason::Done);
            }
            t
        });
    }
}

/// The `closed` fixture nodes, seeded as the fake's closed tickets: the
/// closer of the merged pull request the node names, its labels, and the
/// two times it carries, read off the very JSON the stub answered with.
fn seed_closed(w: &FakeWorld, nodes: &[String]) {
    for node in nodes {
        let v: Value = serde_json::from_str(node).expect("a closed node");
        let n = v["number"].as_u64().expect("a number");
        let marks: Vec<Mark> = v["labels"]["nodes"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|l| l["name"].as_str())
                    .map(mark_of)
                    .collect()
            })
            .unwrap_or_default();
        let title = v["title"].as_str().unwrap_or("t").to_string();
        let pr = v["closedByPullRequestsReferences"]["nodes"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|r| r["number"].as_u64())
            .or_else(|| {
                // The node carries its pull under the closer alone.
                (v["closes"]["nodes"]
                    .as_array()
                    .and_then(|a| a.first())
                    .is_some())
                .then_some(n + 1000)
            });
        let merged = v["closes"]["nodes"]
            .as_array()
            .and_then(|a| a.first())
            .and_then(|e| e["closer"]["merged"].as_bool());
        let closer = match (pr, merged) {
            (Some(pr), Some(merged)) => ChangeNo::new(pr).map(|no| Closer::Change { no, merged }),
            _ => None,
        };
        let at = |key: &str| {
            v[key]
                .as_str()
                .and_then(from_iso)
                .map(At::new)
                .unwrap_or_else(|| At::new(seed_now()))
        };
        w.set_now(at("createdAt"));
        w.clone().ticket(n, move |t| {
            let mut t = t.title(&title).text("Words.");
            for m in &marks {
                t = t.mark(m.clone());
            }
            t
        });
        w.set_now(at("closedAt"));
        let ww = w.clone();
        ww.ticket(n, move |t| match &closer {
            Some(c) => t.closed_by(CloseReason::Done, c.clone()),
            None => t.closed(CloseReason::Done),
        });
    }
    w.set_now(At::new(seed_now()));
}

/// The shipped marks the served world took, read off the fixture world of
/// the law: which issues the run asked to have labelled, as the world
/// recorded the writes.
fn marked_site(site: &FakeWorld) -> Vec<u64> {
    site.wrote()
        .into_iter()
        .filter_map(|w| match w.what {
            Write::Mark {
                ticket: tehas_ports::TicketKey::Number(n),
                mark: Mark::State(Site::Shipped),
            } => Some(n.get()),
            _ => None,
        })
        .collect()
}

/// `serve_with`: the sockets and the adapter's evidence stand as
/// `serve_keeping_gh` leaves them, and the faults of `faults` are armed on
/// the way to the sockets. The epics and the tickets read the ports like
/// every other read, so no gh case stands for them.
fn serve_faults(
    w: &World,
    site: FakeWorld,
    faults: impl FnOnce(Faulty<FakeSite>) -> Faulty<FakeSite>,
) -> Stand {
    w.serve_with(site, faults)
}

/// jq -r `filter` of `input`, its standard output without the last newline.
fn jq_r(filter: &str, input: &str) -> String {
    let mut child = Command::new("jq")
        .args(["-r", filter])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .trim_end_matches('\n')
        .to_string()
}

fn live_text(w: &World, name: &str) -> String {
    fs::read_to_string(w.live_file(name)).unwrap_or_default()
}

/// jq -r of live/status.json.
fn sr(w: &World, filter: &str) -> String {
    jq_r(filter, &live_text(w, "status.json"))
}

/// jq -c of live/status.json.
fn sc(w: &World, filter: &str) -> String {
    jq(filter, &live_text(w, "status.json"))
}

/// jq -r of live/health.json.
fn hr(w: &World, filter: &str) -> String {
    jq_r(filter, &live_text(w, "health.json"))
}

/// jq -c of live/health.json.
fn hc(w: &World, filter: &str) -> String {
    jq(filter, &live_text(w, "health.json"))
}

/// `$status && $summary`.
fn status_and_summary(w: &World) -> Run {
    w.sh(&format!("{} && {}", w.status_cmd(), w.summary_cmd()))
}

/// `$status; $summary`.
fn status_then_summary(w: &World) -> Run {
    w.sh(&format!("{}; {}", w.status_cmd(), w.summary_cmd()))
}

#[track_caller]
fn ok(r: &Run) {
    assert_eq!(r.rc, 0, "{}", r.out);
}

/// Issue `n`, closed by a merged pull request of this project, with
/// `label` (none when empty).
fn merged_node(n: u64, label: &str) -> String {
    closed(n, "2099-01-02T00:00:00Z", r#"{"merged":true}"#, label)
}

/// A field of live/status.json set to the time `ago` seconds back on the
/// real clock, which `tehasbot` reads it on.
fn status_aged(w: &World, fields: &[&str], ago: i64) {
    let mut v = w.live_json("status.json");
    for f in fields {
        v[*f] = json!(iso(now() - ago));
    }
    fs::write(w.live_file("status.json"), v.to_string()).unwrap();
}

/// The lists of work in the snapshot.
fn lists(w: &World) -> String {
    sc(
        w,
        "[.running, .queued, .awaiting, .stopped, .planned, .planning]",
    )
}

/// The completed work in the snapshot.
fn done_part(w: &World) -> String {
    sc(w, "[.completedAt, .completed, .completedCount]")
}

/// A lock file under the state, held until the File is dropped.
fn hold(p: &Path) -> File {
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    let f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(p)
        .unwrap();
    f.try_lock().unwrap();
    f
}

/// A cycle of issue `n` that ended as `status`, started and ended so many
/// seconds ago on the real clock, which `tehasbot` reads them on.
fn ended(w: &World, n: u64, status: &str, started: i64, updated: i64) {
    w.set_now(now());
    w.one(n, false, status, "develop", Some(started), Some(updated));
}

/// Every program a world starts is given the tests' resolver, an address
/// that reads, and git a mail address, so none asks the machine's resolver
/// or reaches the network (tehas-app/tehas-factory#5771).
#[test]
fn every_run_of_a_world_names_the_tests_resolver_and_a_mail_address() {
    let w = World::new("status-resolver");
    let r = w.sh(&tehas_core::testing::given(
        tehas_adapter_api::names::TEST_RESOLVER,
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    tehas_core::testing::asks_nothing(&r.out);
}

#[test]
fn status_writes_the_snapshot_and_the_health_file_without_a_command_on_path() {
    let w = World::new("snapshot");
    let _st = w.serve_keeping_gh(open_site());
    let r = w.status();
    assert_eq!(r.rc, 0);
    assert_eq!(r.out, "");
    assert_eq!(sr(&w, ".queued | length"), "2");
    assert_eq!(hr(&w, ".status"), "pass");
    assert_eq!(hr(&w, ".checks.queue.review"), "1");
}

/// The status run at the end of a cycle runs from the cycle's copy of the
/// install: its calls carry the token the home keeps, and nothing is said.
#[test]
fn a_status_run_from_a_cycles_copy_carries_the_token_its_home_keeps() {
    let w = World::new("copied");
    let st = w.serve_keeping_gh(open_site());
    // The status starts no tehas-cycle: any program stands at its name.
    let copy = w.copied_install("cycle", w.console());
    let r = w.unnamed(&format!("{}/bin/tehasbot status", copy.display()));
    assert_eq!((r.rc, r.out.as_str()), (0, ""));
    assert_eq!(sr(&w, ".queued | length"), "2");
    assert!(!st.site.asked().is_empty(), "the site was asked");
}

/// The status run a cycle starts at its end, `bin/tehasbot status` of its
/// copy with the cycle's mark in its environment, goes through the front,
/// `console run` and the settings load to the status pass, and its reads
/// ride the cycles' socket: the load keeps the mark. Here the console's
/// socket is gone and the cycles' stands, so the run no cycle started asks
/// the site nothing and the marked run is answered.
#[test]
fn the_status_run_a_cycle_starts_rides_the_cycles_socket_through_the_load() {
    use tehas_adapter_api::sockets::{Socket, CYCLE_MARK};
    let w = World::new("cycle-mark");
    let st = w.serve_keeping_gh(open_site());
    fs::remove_file(st.sock_dir().join(Socket::Console.name()))
        .expect("the console's socket taken away");
    let copy = w.copied_install("cycle", w.console());
    let status = format!("{}/bin/tehasbot status", copy.display());
    w.unnamed(&format!("unset {CYCLE_MARK}; {status}"));
    assert!(
        st.site.asked().is_empty(),
        "a status run no cycle started rode the cycles' socket: {:?}",
        st.site.asked()
    );
    let r = w.unnamed(&format!(
        "export {CYCLE_MARK}={}; {status}",
        Socket::Cycle.name()
    ));
    assert_eq!((r.rc, r.out.as_str()), (0, ""));
    assert!(
        !st.site.asked().is_empty(),
        "the status run the cycle started never reached the cycles' socket"
    );
    assert_eq!(sr(&w, ".queued | length"), "2");
}

/// The status run of the dispatcher's poll, `bin/tehasbot status` of the
/// install as the dispatcher starts it, with the dispatcher's mark and the
/// poll's name in its environment, holds one host link at a time, its
/// children's included (the epics and the MCP server's tickets), and every
/// one of them on the dispatcher's socket: the run counts as the
/// dispatcher's own work and takes no place the host keeps for a person's
/// console command, nor a shared one.
#[test]
fn the_polls_status_run_holds_one_link_on_the_dispatchers_socket() {
    use tehas_adapter_api::sockets::{Socket, CYCLE_MARK, DISPATCH_MARK};
    let w = World::new("one-link");
    let world = open_site();
    // A ticket a merge closed and that lacks the shipped mark: the run puts
    // it on after its children, on a link of its own again.
    let no = ChangeNo::new(10_050).expect("a change number");
    world.clone().ticket(50, |t| {
        t.title("t")
            .closed_by(CloseReason::Done, Closer::Change { no, merged: true })
    });
    let st = w.serve_keeping_gh(world);
    st.count_links();
    let copy = w.copied_install("cycle", w.console());
    let r = w.unnamed(&format!(
        "unset {CYCLE_MARK}; export {DISPATCH_MARK}={} TEHAS_FROM_POLL=1 TEHAS_MCP=1; {}/bin/tehasbot status",
        Socket::Dispatch.name(),
        copy.display()
    ));
    assert_eq!((r.rc, r.out.as_str()), (0, ""));
    assert_eq!(sr(&w, ".queued | length"), "2");
    assert!(
        w.home.join("mcp/tickets").is_dir(),
        "the MCP server's tickets were read"
    );
    assert!(
        st.writes_on(50)
            .iter()
            .any(|w| matches!(w, Write::Mark { .. })),
        "the shipped mark was put on after the children"
    );
    assert_eq!(
        st.links_opened(Socket::Console.name()),
        0,
        "the poll's status run rode the console's socket"
    );
    assert!(
        st.links_opened(Socket::Dispatch.name()) > 0,
        "the poll's status run never reached the dispatcher's socket"
    );
    assert_eq!(
        st.links_most(),
        1,
        "the poll's status run held {} host links at once",
        st.links_most()
    );
}

/// (F-C5b b) A site that is down on its reads never ends the status run:
/// with the board read unreachable, the run still ends whole, the file is
/// written, and the five list links, the site's own pure answers, stand
/// beside the stale parts. Where the site answers no page at all that
/// link is null in the file, left out of the text line alone, and hides
/// none of the others, as the schema says: `page_link`'s law.
#[test]
fn a_site_down_on_its_reads_never_ends_the_status_run() {
    let w = World::new("reads-down");
    let _st = w.serve_with(open_site(), |f| {
        f.on(Op::Board(BoardOp::OpenWork), Fault::Unreachable)
            .on(Op::Tickets(TicketsOp::List), Fault::Unreachable)
    });
    let r = w.status();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(w.live_file("status.json").exists(), "{}", r.out);
    for name in ["queued", "awaiting", "stopped", "completed", "all"] {
        has(
            &sr(&w, &format!(".links.{name}")),
            "https://fake.test/acme/widget/",
        );
    }
}

#[test]
fn status_with_a_setting_not_given_stops_with_78_before_github_and_before_a_write_however_it_is_started(
) {
    let w = World::new("unset");
    // A run that reached for gh would be recorded as denied, and the site
    // was asked nothing before the 78.
    let st = w.serve(tehas_ports::fake::World::new());
    let home = format!("TEHAS_HOME={}", w.home.display());
    let all = [
        home.as_str(),
        "TEHAS_REPO=acme/widget",
        "TEHAS_ALLOWED_LABELERS=boss",
    ];
    for name in ["TEHAS_HOME", "TEHAS_REPO", "TEHAS_ALLOWED_LABELERS"] {
        let given: Vec<&str> = all
            .iter()
            .copied()
            .filter(|w| !w.starts_with(&format!("{name}=")))
            .collect();
        let r = w.sh(&format!(
            "env -u {name} {} '{}' tehasbot status",
            given.join(" "),
            w.t().join("tree/libexec/console").display()
        ));
        assert_eq!(r.rc, 78, "{name}: {}", r.out);
        has(&r.out, &format!("{name} is not set"));
        assert!(st.asked().is_empty(), "{name}: the site was asked");
        assert!(
            !w.live.exists(),
            "{name}: status wrote {}",
            w.live.display()
        );
    }
}

#[test]
fn status_writes_the_open_epics_and_their_sub_issues_and_not_an_issue_without_any() {
    let w = World::new("epics");
    let world = w.sites_from_fixtures();
    world
        .clone()
        .ticket(7, |t| t.title("An epic").part(key(8)).part(key(9)));
    world
        .clone()
        .ticket(8, |t| t.title("Done").closed(CloseReason::Done));
    world.clone().ticket(9, |t| t.title("To do"));
    let r = w.status();
    ok(&r);
    let epics = live_text(&w, "epics.json");
    assert_eq!(
        jq("[.repo, (.epics | map(.number))]", &epics),
        r#"["acme/widget",[7]]"#
    );
    assert_eq!(
        jq(".epics[0].subIssues | map([.number, .state])", &epics),
        r#"[[8,"closed"],[9,"open"]]"#
    );
    assert_eq!(
        jq(".epics[0] | [.total, .completed, .more]", &epics),
        "[2,1,0]"
    );
}

#[test]
fn an_open_issue_labelled_epic_with_no_sub_issues_is_listed_apart_and_the_health_file_warns_of_it()
{
    let w = World::new("unlinked");
    let world = w.sites_from_fixtures();
    world
        .clone()
        .ticket(7, |t| t.title("An epic").mark(Mark::Epic).part(key(8)));
    world.clone().ticket(8, |t| t.title("To do"));
    world
        .clone()
        .ticket(5, |t| t.title("EPIC: Unlinked").mark(Mark::Epic));
    let r = w.status();
    ok(&r);
    assert_eq!(
        jq(
            "[(.epics | map(.number)), .unlinked]",
            &live_text(&w, "epics.json")
        ),
        "[[7],[5]]"
    );
    assert_eq!(hr(&w, ".status"), "warn");
    assert_eq!(hc(&w, ".checks.epics.unlinked"), "[5]");
    has(&hr(&w, ".output"), "Labelled epic with no sub-issues: #5.");
}

#[test]
fn a_read_of_the_epics_that_fails_leaves_the_file_as_it_was_and_the_snapshot_is_still_written() {
    let w = World::new("epics-down");
    w.home_file(w.at().live(Live::Epics), "{\"epics\":\"before\"}\n");
    w.sites_from_fixtures();
    w.site_faults(|f| f.on(Op::Board(BoardOp::OpenWork), Fault::Unreachable));
    let r = w.status();
    ok(&r);
    assert_eq!(jq(".epics", &live_text(&w, "epics.json")), r#""before""#);
    assert_eq!(hc(&w, ".checks.epics"), "null");
    assert_eq!(hr(&w, ".status"), "pass");
    assert_eq!(sr(&w, ".queued | length"), "2");
    let left = fs::read_dir(&w.live)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("epics.json.")
        })
        .count();
    assert_eq!(left, 0);
}

// While the MCP server is on, the status run writes the tickets it reads into
// the private mcp/tickets, one file each; with it off it reads none.
#[test]
fn the_tickets_are_written_for_the_mcp_server_only_while_it_is_on() {
    let w = World::new("tickets");
    w.fx(
        "tickets-page.json",
        include_str!("../fixtures/tickets-page.json").trim_end(),
    );
    w.sites_from_fixtures();
    let r = w.status();
    ok(&r);
    let dir = w.home.join("mcp/tickets");
    assert!(!dir.exists(), "tickets read with the MCP server off");
    let read = Op::Tickets(TicketsOp::Delta);
    assert_eq!(w.site_calls(read), 0, "asked with the MCP server off");
    w.env("TEHAS_MCP", "1");
    let r = w.status();
    ok(&r);
    assert!(w.site_calls(read) > 0, "not asked with the MCP server on");
    let t = fs::read_to_string(dir.join("7.json")).unwrap();
    assert_eq!(
        jq("[.kind, .number, .state, .body]", &t),
        r#"["issue",7,"open","Why"]"#
    );
    assert_eq!(
        std::os::unix::fs::PermissionsExt::mode(&fs::metadata(&dir).unwrap().permissions()) & 0o777,
        0o700
    );
}

// The whole road of a pull request the adapter cannot read whole: the status
// runs write the lists that come through, and `tehas status` names the one
// that does not from its second failure on, in fixed words.
#[test]
fn a_ticket_list_that_fails_twice_is_said_by_the_status() {
    let w = World::new("tickets-failing");
    w.fx(
        "tickets-page.json",
        include_str!("../fixtures/tickets-page.json").trim_end(),
    );
    w.sites_from_fixtures();
    w.site_faults(|f| f.on(Op::CodeHost(CodeHostOp::Delta), Fault::TooLarge));
    w.env("TEHAS_MCP", "1");
    let cursor = || fs::read_to_string(w.home.join("mcp/tickets/.cursor.json")).unwrap();
    // The report as `tehasbot health` makes it with a server that answers:
    // none stands here, on the one port it has.
    let report = || {
        w.sh(r#""$TEHAS_SETTINGS_CMD" health report "$TEHAS_HOME" --mcp '{"on":true,"installed":true,"answers":true}'"#)
            .out
    };
    w.status();
    assert_eq!(jq(".failing.changes.runs", &cursor()), "1");
    assert_eq!(jq("has(\"tickets\")", &cursor()), "true");
    assert!(!report().contains("the pull requests have"));
    w.status();
    assert_eq!(jq(".failing.changes.runs", &cursor()), "2");
    assert!(w.home.join("mcp/tickets/7.json").exists());
    let said = report();
    has(&said, "the pull requests have not come through since ");
    has(&said, "(an item is too large to read whole)");
    w.site_faults(|f| f);
    w.status();
    assert_eq!(jq("has(\"failing\")", &cursor()), "false");
    assert!(!report().contains("the pull requests have"));

    // Asked while a try runs, after one failure and after two: the failure
    // alone is not said, and two keep their reason.
    for failures in 1..=2 {
        w.site_faults(|f| f.on(Op::CodeHost(CodeHostOp::Delta), Fault::TooLarge));
        w.status();
        let gate = Gate::new();
        w.site_faults(move |f| f.on(Op::CodeHost(CodeHostOp::Delta), Fault::Held(gate)));
        let there = w.home.join("asked");
        let _ = fs::remove_file(&there);
        let told = there.clone();
        std::thread::spawn(move || {
            gate.arrived();
            fs::write(told, "").unwrap();
        });
        let said = w
            .sh(r#"cp -r "$TEHAS_HOME/mcp" "$T/kept"
"$TEHAS_SETTINGS_CMD" tickets acme/widget "$TEHAS_HOME/mcp/tickets" & run=$!
for _ in $(seq 200); do [ ! -e "$TEHAS_HOME/asked" ] || break; sleep 0.05; done
"$TEHAS_SETTINGS_CMD" health report "$TEHAS_HOME" --mcp '{"on":true,"installed":true,"answers":true}'
kill "$run"; rm -r "$TEHAS_HOME/mcp"; mv "$T/kept" "$TEHAS_HOME/mcp""#)
            .out;
        gate.open();
        assert!(there.exists(), "the try never came");
        let line = "come through since";
        assert_eq!(said.contains(line), failures == 2, "{failures}: {said}");
        assert_eq!(
            said.contains("too large"),
            failures == 2,
            "{failures}: {said}"
        );
    }
}

#[test]
fn no_failed_tehas_unit_is_no_warning() {
    let w = World::new("units-none");
    w.touch("failed-units");
    let _st = w.serve_keeping_gh(open_site());
    w.status();
    assert_eq!(hr(&w, ".status"), "pass");
    assert_eq!(hc(&w, ".checks.units"), "[]");
    has(
        &w.calls(SYSTEMCTL_BIN),
        "--user list-units --failed --plain --no-legend tehas-*",
    );
}

#[test]
fn a_failed_tehas_dispatch_path_is_a_warning_that_names_it() {
    let w = World::new("units-failed");
    w.fx(
        "failed-units",
        "tehas-dispatch.path loaded failed failed Tehas: a poll as soon as a cycle has ended\n",
    );
    let _st = w.serve_keeping_gh(open_site());
    w.status();
    assert_eq!(hr(&w, ".status"), "warn");
    assert_eq!(hc(&w, ".checks.units"), r#"["tehas-dispatch.path"]"#);
    has(&hr(&w, ".output"), "systemd gave up on tehas-dispatch.path");
}

#[test]
fn systemd_not_answering_the_failed_units_is_no_check_and_no_warning() {
    let w = World::new("units-down");
    w.set_env(&["SYSTEMCTL_RC=1"]);
    let _st = w.serve_keeping_gh(open_site());
    w.status();
    assert_eq!(hc(&w, ".checks.units"), "null");
    assert_eq!(hr(&w, ".status"), "pass");
    has(
        &w.calls(SYSTEMCTL_BIN),
        "--user list-units --failed --plain --no-legend tehas-*",
    );
}

#[test]
fn a_closed_issue_is_not_in_line_being_worked_on_or_stopped_whatever_label_it_carries() {
    let w = World::new("closed");
    let world = served_world();
    seed_issues(
        &world,
        &[
            issue(3, "tehas:ready", "OPEN"),
            issue(4, "tehas:ready", "CLOSED"),
            issue(5, "tehas:awaiting-merge", "OPEN"),
            issue(6, "needs-human-attention", "OPEN"),
            issue(8, "tehas:running", "CLOSED"),
            issue(9, "needs-human-attention", "CLOSED"),
            issue(10, "tehas:question", "CLOSED"),
        ],
    );
    let _st = w.serve_keeping_gh(world);
    ok(&w.status());
    assert_eq!(sr(&w, ".queued | length"), "1");
    assert_eq!(sr(&w, ".running | length"), "0");
    assert_eq!(sr(&w, ".stopped | length"), "1");
    assert_eq!(sr(&w, ".awaiting | length"), "1");
    assert_eq!(sr(&w, "[.queued[].number] | join(\",\")"), "3");
    assert_eq!(hr(&w, ".status"), "pass");
}

// Every open issue counts: no number is left out of the lists, whatever
// labels it carries.
#[test]
fn every_open_issue_is_counted_in_line_worked_on_stopped_or_awaiting_whatever_label_it_carries() {
    let w = World::new("counts");
    let world = served_world();
    seed_issues(
        &world,
        &[
            issue(
                1,
                "tehas:ready,tehas:running,needs-human-attention,tehas:awaiting-merge",
                "OPEN",
            ),
            issue(3, "tehas:ready,tehas:awaiting-merge", "OPEN"),
            issue(6, "needs-human-attention", "OPEN"),
        ],
    );
    let _st = w.serve_keeping_gh(world);
    ok(&w.status());
    assert_eq!(
        sc(&w, "[.queued, .running, .stopped, .awaiting] | map(length)"),
        "[1,1,1,2]"
    );
    assert_eq!(sr(&w, "[.running[]?.number] | join(\",\")"), "1");
    assert_eq!(sr(&w, "[.queued[].number] | join(\",\")"), "3");
    assert_eq!(sr(&w, "[.stopped[].number] | join(\",\")"), "6");
    assert_eq!(sr(&w, "[.awaiting[].number] | join(\",\")"), "1,3");
    assert_eq!(
        sr(
            &w,
            "[.queued, .running, .stopped, .awaiting] | map(map(.number)) | add | unique | join(\",\")"
        ),
        "1,3,6"
    );
}

// A cycle starts with --restart and pi-rukas takes needs-human-attention off
// once it runs: until then the issue carries both labels.
#[test]
fn an_issue_a_cycle_is_running_on_is_not_stopped_whatever_else_it_carries() {
    let w = World::new("running-stopped");
    let world = served_world();
    seed_issues(
        &world,
        &[include_str!("../fixtures/running-issue.json")
            .trim_end()
            .to_string()],
    );
    let _st = w.serve_keeping_gh(world);
    w.status();
    assert_eq!(sr(&w, ".running | length"), "1");
    assert_eq!(sr(&w, ".stopped | length"), "0");
}

#[test]
fn planning_lists_and_counts_the_open_issues_labelled_tehas_plan_or_tehas_planning_from_the_same_search(
) {
    let w = World::new("planning");
    let world = served_world();
    seed_issues(
        &world,
        &[
            issue(1, "tehas:planning", "OPEN"),
            issue(3, "tehas:ready", "OPEN"),
            issue(7, "tehas:plan", "OPEN"),
            issue(8, "tehas:planning", "OPEN"),
            issue(9, "tehas:plan", "CLOSED"),
            issue(10, "tehas:question", "OPEN"),
        ],
    );
    let st = w.serve_keeping_gh(world);
    ok(&w.status());
    assert_eq!(sr(&w, ".planning"), "3");
    assert_eq!(sc(&w, ".planned | map(.number)"), "[1,7,8]");
    assert_eq!(sr(&w, ".queued | length"), "1");
    // The planning lists rest on the one read of the issues in work the
    // queue's lists rest on: the site was asked one list a watched mark.
    assert_eq!(st.calls(Op::Tickets(TicketsOp::List)), 6);
    w.reset();
    // The empty site, as a repository with no open issues answers.
    let _st2 = w.serve_keeping_gh(tehas_ports::fake::World::new());
    w.status();
    assert_eq!(sr(&w, ".planning"), "0");
    assert_eq!(sc(&w, ".planned"), "[]");
}

#[test]
fn a_queue_snapshot_past_the_limit_of_one_argument_still_gives_a_health_file() {
    let w = World::new("queue-big");
    // 200 issues in line, the bound's own number, with titles of 800
    // characters: a status.json over 128 KiB. Past the bound the read would
    // be cut and named, so the whole list the snapshot holds is this one.
    let wide = "x".repeat(800);
    let list: Vec<String> = (0..200)
        .map(|i| {
            render(
                include_str!("../fixtures/big-issue.json"),
                &[
                    ("@N@", &(i + 100).to_string()),
                    ("@I@", &i.to_string()),
                    ("@X@", &wide),
                ],
            )
        })
        .collect();
    let world = served_world();
    seed_issues(&world, &list);
    let _st = w.serve_keeping_gh(world);
    ok(&w.status());
    assert!(fs::metadata(w.live_file("status.json")).unwrap().len() > 131072);
    assert_eq!(hr(&w, ".status"), "pass");
    assert_eq!(hr(&w, ".checks.queue.inLine"), "200");
}

#[test]
fn completed_is_the_closed_issues_a_merged_pull_request_closed_newest_first() {
    let w = World::new("completed");
    let world = open_site();
    seed_closed(
        &world,
        &[
            closed(20, "2099-01-02T00:00:00Z", r#"{"merged":true}"#, ""),
            closed(
                21,
                "2099-01-03T00:00:00Z",
                r#"{"merged":true}"#,
                "tehas:shipped",
            ),
            closed(22, "2099-01-04T00:00:00Z", r#"{"merged":false}"#, ""),
            closed(23, "2099-01-05T00:00:00Z", "null", ""),
            closed(24, "2099-01-06T00:00:00Z", "{}", ""),
        ],
    );
    let st = w.serve_keeping_gh(world);
    ok(&w.status());
    assert_eq!(sc(&w, "[.completed[].number]"), "[21,20]");
    assert_eq!(
        sc(&w, ".completed[0] | keys"),
        r#"["closedAt","createdAt","number","title","updatedAt","url"]"#
    );
    assert_eq!(
        sc(&w, ".completed[0] | [.title, .createdAt]"),
        r#"["t","2025-12-01T00:00:00Z"]"#
    );
    // The url is the site's own, the fake's host naming the ticket.
    assert!(
        sr(&w, ".completed[0].url").contains("/21"),
        "{}",
        sr(&w, ".completed[0].url")
    );
    has(&sr(&w, ".links.completed"), "carrying=state%3Ashipped");
    // The queue's lists, one a watched mark, the run's one read of the closed
    // issues (the events and the shipped slice from it) and the count of the
    // label are the site's reads, each asked once.
    assert_eq!(st.calls(Op::Tickets(TicketsOp::List)), 6);
    assert_eq!(st.calls(Op::Tickets(TicketsOp::ClosedSince)), 1);
    assert_eq!(st.calls(Op::Tickets(TicketsOp::Count)), 1);
    // The count answers what the site holds: the one closed issue carrying
    // the shipped mark.
    assert_eq!(sr(&w, ".completedCount"), "1");
}

#[test]
fn completed_count_is_every_closed_issue_labelled_tehas_shipped_though_the_list_holds_only_the_latest_hundred(
) {
    let w = World::new("completed-count");
    // A hundred and thirty-eight closed issues carry the shipped mark: the
    // fifty most recently moved are within the day the shipped read starts
    // at, the eighty-eight before it answer the count only.
    let world = served_world();
    for i in 0..50u64 {
        world.clone().ticket(100 + i, move |x| {
            x.title("t")
                .text("Words.")
                .mark(Mark::State(Site::Shipped))
                .closed_by(
                    CloseReason::Done,
                    Closer::Change {
                        no: ChangeNo::new(1100 + i).expect("a change number"),
                        merged: true,
                    },
                )
        });
    }
    world.set_now(At::new(now() - 3 * 24 * 3600));
    for i in 0..88u64 {
        world.clone().ticket(1000 + i, move |x| {
            x.title("t")
                .text("Words.")
                .mark(Mark::State(Site::Shipped))
                .closed_by(
                    CloseReason::Done,
                    Closer::Change {
                        no: ChangeNo::new(3000 + i).expect("a change number"),
                        merged: true,
                    },
                )
        });
    }
    world.set_now(At::new(seed_now()));
    let st = w.serve_keeping_gh(world);
    ok(&w.status());
    assert_eq!(sr(&w, ".completed | length"), "50");
    assert_eq!(sr(&w, ".completedCount"), "138");
    // The site's reads of the run: the lists of issues in work, one a watched
    // mark, the read of the events' window, the shipped issues' own read of
    // the day the list starts at, and the count of the label.
    assert_eq!(st.calls(Op::Tickets(TicketsOp::List)), 6);
    assert_eq!(st.calls(Op::Tickets(TicketsOp::ClosedSince)), 1);
    assert_eq!(st.calls(Op::Tickets(TicketsOp::Count)), 1);
}

// The figure is published as a whole number of issues, or no key at all: an
// answer that is not one is dropped rather than published for a reader to
// judge, and 0 is a published answer, not an absent one. The bounds are the
// ones a JavaScript reader holds exactly, the business plugin's page among
// them. The answers no reader can use, the -138 and 1e400 an untyped search
// could carry, left with the built-in code host crate: the port answers a
// whole number or a failed read, and the rest stands as it did.
#[test]
fn completed_count_is_published_only_as_a_whole_number_of_issues() {
    let w = World::new("count-whole");
    // 0 is a published answer, not an absent one.
    let _st0 = w.serve_keeping_gh(open_site());
    ok(&w.status());
    assert_eq!(sr(&w, ".completedCount | type"), "number");
    assert_eq!(sr(&w, ".completedCount"), "0");
    // A count of one closed shipped issue.
    let world = open_site();
    seed_closed(
        &world,
        &[closed(
            20,
            "2099-01-02T00:00:00Z",
            r#"{"merged":true}"#,
            "tehas:shipped",
        )],
    );
    let _st1 = w.serve_keeping_gh(world);
    ok(&w.status());
    assert_eq!(sr(&w, ".completedCount | type"), "number");
    assert_eq!(sr(&w, ".completedCount"), "1");
    // A count that cannot be read leaves no key, as an answer that is no
    // number did before.
    let _st2 = serve_faults(&w, open_site(), |f| {
        f.on(
            Op::Tickets(TicketsOp::Count),
            Fault::Server { applied: false },
        )
    });
    ok(&w.status());
    assert_eq!(sr(&w, "has(\"completedCount\")"), "false");
}

// The site fails the count outright, with an answer that would read well
// above every bound: the figure is left out as if the search had given no
// number.
#[test]
fn a_count_call_that_fails_leaves_the_field_out() {
    let w = World::new("count-down");
    let world = open_site();
    seed_closed(&world, &[merged_node(20, "")]);
    let _st = serve_faults(&w, world, |f| {
        f.on(
            Op::Tickets(TicketsOp::Count),
            Fault::Server { applied: false },
        )
    });
    ok(&w.status());
    assert_eq!(sr(&w, "has(\"completedCount\") "), "false");
    assert_eq!(sc(&w, "[.completed[].number]"), "[20]");
}

// The count is the run's last read of the issues: a refusal there is named
// too, in the port's own words, and leaves the field out. The count is no
// stale part, so the snapshot gives no `staleWhy` for it.
#[test]
fn a_count_the_site_refused_is_named_in_the_ports_words() {
    let w = World::new("count-refused");
    let world = open_site();
    seed_closed(&world, &[merged_node(20, "")]);
    let _st = serve_faults(&w, world, |f| {
        f.on(
            Op::Tickets(TicketsOp::Count),
            Fault::Refused(Refusal::Invalid),
        )
    });
    let r = w.status();
    ok(&r);
    has(
        &r.out,
        "WARN status: the count of the shipped issues was not read: refused: an input is not valid",
    );
    assert_eq!(sr(&w, "has(\"completedCount\")"), "false");
    assert_eq!(sr(&w, "has(\"staleWhy\")"), "false");
}

// The shipped issues' own read, made when the closed read cannot serve
// them, is named in the port's words too: with `completed` the only stale
// part, the status says the site refused it, never that the site did not
// answer.
#[test]
fn a_refused_second_read_of_the_shipped_issues_is_named_in_the_ports_words() {
    let w = World::new("shipped-refused");
    let world = open_site();
    seed_closed(&world, &[merged_node(20, "")]);
    let _st1 = serve_faults(&w, world.clone(), |f| f);
    w.status();
    // A last read older than the events' window: the closed read does not
    // serve the shipped issues, and their own read is the second read of
    // the closed issues, which the site refuses.
    status_aged(&w, &["completedAt"], 864_000 + 3600);
    let _st2 = serve_faults(&w, world.clone(), |f| {
        f.on(
            Op::Tickets(TicketsOp::ClosedSince),
            Fault::Refused(Refusal::Invalid),
        )
        .after(1)
    });
    fs::remove_file(w.live_file("health.json")).unwrap();
    let r = status_and_summary(&w);
    ok(&r);
    assert_eq!(sc(&w, ".stale"), r#"["completed"]"#);
    assert_eq!(sr(&w, ".staleWhy"), "refused: an input is not valid");
    has(
        &r.out,
        "were not read: refused: an input is not valid, its part of the snapshot is stale",
    );
    has(
        &r.out,
        "queue     stale: completed kept from an earlier read, refused: an input is not valid",
    );
    lacks(&r.out, "did not answer");
}

// A part kept stale because the site did not answer still says so: only a
// refusal gives `staleWhy`.
#[test]
fn a_stale_part_the_site_did_not_answer_gives_no_reason() {
    let w = World::new("shipped-down-why");
    let world = open_site();
    seed_closed(&world, &[merged_node(20, "")]);
    let _st1 = serve_faults(&w, world.clone(), |f| f);
    w.status();
    status_aged(&w, &["completedAt"], 864_000 + 3600);
    let _st2 = serve_faults(&w, world.clone(), |f| {
        f.on(Op::Tickets(TicketsOp::ClosedSince), Fault::Timeout)
            .after(1)
    });
    fs::remove_file(w.live_file("health.json")).unwrap();
    let r = status_and_summary(&w);
    ok(&r);
    assert_eq!(sc(&w, ".stale"), r#"["completed"]"#);
    assert_eq!(sr(&w, "has(\"staleWhy\")"), "false");
    has(
        &r.out,
        "queue     stale: completed kept from an earlier read, ",
    );
    lacks(&r.out, "refused");
}

#[test]
fn a_count_that_cannot_be_read_leaves_the_field_out_and_the_rest_of_the_snapshot_is_written() {
    let w = World::new("count-bad");
    // The count that cannot be read, however the site answers: an answer
    // that does not parse. The unnumbered answers the untyped search could
    // carry (no data, a null or a string issueCount) left with the built-in
    // code host crate: the port answers a number or a failed read, and both
    // failed answers leave the same snapshot: the file as it was before the
    // field, the list standing as it is.
    let world = open_site();
    seed_closed(&world, &[merged_node(20, "")]);
    let _st = serve_faults(&w, world, |f| {
        f.on(Op::Tickets(TicketsOp::Count), Fault::Malformed)
    });
    ok(&w.status());
    assert_eq!(sr(&w, "has(\"completedCount\")"), "false");
    assert_eq!(sc(&w, "[.completed[].number]"), "[20]");
    assert_eq!(sr(&w, ".queued | length"), "2");
}

#[test]
fn a_shipped_issue_without_the_label_is_given_it_once() {
    let w = World::new("label-once");
    let world = open_site();
    seed_closed(&world, &[merged_node(20, "")]);
    // The mark writes must reach the world: `serve_faults` stands the
    // App's token program the writes are checked against.
    let _st = serve_faults(&w, world.clone(), |f| f);
    w.status();
    assert_eq!(marked_site(&world), vec![20]);
}

#[test]
fn a_shipped_issue_is_given_the_label_whatever_else_it_carries_and_once() {
    // The read answers by the closer and not by the labels, so an issue that
    // carries another label is shipped and edited like one that carries none:
    // three issues, three edits, the label itself absent from all of them.
    let w = World::new("label-other");
    let nodes: Vec<String> = (6..9).map(|i| merged_node(i, "bug")).collect();
    let world = open_site();
    seed_closed(&world, &nodes);
    let _st = serve_faults(&w, world.clone(), |f| f);
    w.status();
    assert_eq!(sc(&w, "[.completed[].number] | sort"), "[6,7,8]");
    let mut marked = marked_site(&world);
    marked.sort_unstable();
    assert_eq!(marked, vec![6, 7, 8]);
}

#[test]
fn an_issue_already_labelled_tehas_shipped_is_not_asked_for_it_whatever_the_poll() {
    // The read names the labels of every issue it lists, so the mark is asked
    // for only an issue that does not carry the label. Each mark is a
    // request, and one poll used to pay 45 of them for issues that all held
    // the label already (#731).
    let w = World::new("label-held");
    let world = open_site();
    seed_closed(
        &world,
        &[closed(
            20,
            "2099-01-02T00:00:00Z",
            r#"{"merged":true}"#,
            "tehas:shipped",
        )],
    );
    let _st = serve_faults(&w, world.clone(), |f| f);
    ok(&w.status());
    assert_eq!(sc(&w, "[.completed[].number]"), "[20]");
    // The world took no write: the mark was asked for no issue that holds
    // it. The token program stands, so a write of the run would have come.
    assert_eq!(marked_site(&world), Vec::<u64>::new());
}

// One of three that shipped without it is the issue the poll edits, and the
// only one: the two that hold the label are left alone.
#[test]
fn of_three_shipped_issues_only_the_one_that_lacks_the_label_is_edited() {
    let w = World::new("label-one-of-three");
    let world = open_site();
    seed_closed(
        &world,
        &[
            closed(
                20,
                "2099-01-02T00:00:00Z",
                r#"{"merged":true}"#,
                "tehas:shipped",
            ),
            closed(21, "2099-01-03T00:00:00Z", r#"{"merged":true}"#, ""),
            closed(
                22,
                "2099-01-04T00:00:00Z",
                r#"{"merged":true}"#,
                "tehas:shipped",
            ),
        ],
    );
    let _st = serve_faults(&w, world.clone(), |f| f);
    ok(&w.status());
    assert_eq!(sc(&w, "[.completed[].number] | sort"), "[20,21,22]");
    assert_eq!(marked_site(&world), vec![21]);
    // The one mark, on the issue that lacks the label; the two that hold
    // it are left alone.
}

// Of three shipped issues the poll edits the two that lack the label.
#[test]
fn the_issues_to_label_are_the_ones_the_read_says_lack_the_label() {
    let w = World::new("label-lacking");
    let world = open_site();
    seed_closed(
        &world,
        &[
            closed(
                20,
                "2099-01-02T00:00:00Z",
                r#"{"merged":true}"#,
                "tehas:shipped",
            ),
            closed(21, "2099-01-03T00:00:00Z", r#"{"merged":true}"#, ""),
            closed(22, "2099-01-04T00:00:00Z", r#"{"merged":true}"#, "bug"),
        ],
    );
    let _st = serve_faults(&w, world.clone(), |f| f);
    ok(&w.status());
    assert_eq!(sc(&w, "[.completed[].number] | sort"), "[20,21,22]");
    let mut marked = marked_site(&world);
    marked.sort_unstable();
    assert_eq!(marked, vec![21, 22]);
}

// The tickets port reads a ticket whole or not at all: an issue whose labels
// the answer does not give is no answer, so nothing is marked and the
// completed part is kept and said stale (it was a missing label, #1083,
// before the read went onto the port).
#[test]
fn an_answer_that_does_not_give_an_issues_labels_marks_nothing_and_keeps_the_completed_part() {
    let w = World::new("label-unread");
    let world = open_site();
    seed_closed(&world, &[merged_node(20, "")]);
    let _st1 = serve_faults(&w, world.clone(), |f| f);
    w.status();
    let done_before = done_part(&w);
    let marks_before = marked_site(&world);
    assert_eq!(marks_before, vec![20]);
    // The window read is cut, the marks' read answers, and the shipped
    // issues' own read does not read: an odd answer is no answer, nothing
    // new is marked, and the completed part is kept and said stale. The
    // faults stand fresh for this run, as they did per run of old.
    let _st2 = serve_faults(&w, world.clone(), |f| {
        f.on(Op::Tickets(TicketsOp::ClosedSince), Fault::Cut)
            .times(1)
            .on(Op::Tickets(TicketsOp::ClosedSince), Fault::Malformed)
            .after(2)
    });
    ok(&w.status());
    assert_eq!(done_part(&w), done_before);
    assert_eq!(sc(&w, ".stale"), r#"["completed"]"#);
    assert_eq!(marked_site(&world), marks_before);
}

#[test]
fn issue_one_is_shipped_and_given_the_label_like_any_other_issue() {
    // No number is exempt: an issue a merged pull request closed is listed
    // as shipped and given the mark, whatever its number.
    let w = World::new("label-issue-one");
    let world = open_site();
    seed_closed(&world, &[merged_node(1, ""), merged_node(20, "")]);
    let _st = serve_faults(&w, world.clone(), |f| f);
    w.status();
    assert_eq!(sc(&w, "[.completed[].number] | sort"), "[1,20]");
    assert_eq!(marked_site(&world), vec![1, 20]);
}

#[test]
fn an_answer_that_carries_errors_is_no_snapshot_even_where_it_holds_a_merged_closer() {
    // The same refusal tehas tidy makes of an answer with errors beside its
    // data: the two commands read one acceptance rule, so neither may publish
    // what the other refuses. The snapshot of the run before is the thing that
    // must stay.
    let w = World::new("errors");
    let world = open_site();
    seed_closed(&world, &[merged_node(20, "")]);
    let _st1 = serve_faults(&w, world.clone(), |f| f);
    ok(&w.status());
    let before = sc(&w, ".completed");
    // An answer that does not read is no answer: the same refusal the
    // other command makes of it, so neither publishes what the other
    // refuses. The snapshot of the run before is the thing that stays.
    let _st2 = serve_faults(&w, world.clone(), |f| {
        f.on(Op::Tickets(TicketsOp::ClosedSince), Fault::Malformed)
    });
    ok(&w.status());
    assert_eq!(sc(&w, ".completed"), before);
}

#[test]
fn an_issue_closed_with_its_label_still_on_is_not_counted_as_shipped_for_the_label_alone() {
    let w = World::new("closed-label");
    let world = served_world();
    seed_issues(&world, &[issue(5, "tehas:awaiting-merge", "CLOSED")]);
    let _st = w.serve_keeping_gh(world);
    w.status();
    assert_eq!(sc(&w, ".completed"), "[]");
    assert_eq!(sr(&w, ".completedCount"), "0");
}

#[test]
fn a_label_that_cannot_be_given_leaves_the_snapshot_written() {
    let w = World::new("edit-fails");
    let world = open_site();
    seed_closed(
        &world,
        &[closed(20, "2099-01-02T00:00:00Z", r#"{"merged":true}"#, "")],
    );
    // The site will not take the mark: the write fails, and the snapshot
    // of the run is written all the same.
    let _st = serve_faults(&w, world, |f| {
        f.on(
            Op::Tickets(TicketsOp::Mark),
            Fault::Server { applied: false },
        )
    });
    ok(&w.status());
    assert_eq!(sc(&w, "[.completed[].number]"), "[20]");
}

#[test]
fn without_the_read_of_the_closed_issues_both_parts_are_kept_and_said_stale() {
    // The run's one read of the closed issues serves the lists and the
    // shipped part: when it fails, both are kept, and the shipped issues'
    // own read fails too.
    let w = World::new("shipped-down");
    let world = open_site();
    seed_closed(&world, &[merged_node(20, "tehas:shipped")]);
    let _st1 = w.serve_keeping_gh(world.clone());
    w.status();
    let lists_before = lists(&w);
    let done_before = done_part(&w);
    // The run's one read of the closed issues serves the events and the
    // shipped slice: when it is unreachable both parts are kept, and the
    // shipped issues' own read asks the same site and fails too. The
    // faults stand fresh on each run below, as they did per run of old.
    let _st2 = serve_faults(&w, world.clone(), |f| {
        f.on(
            Op::Tickets(TicketsOp::ClosedSince),
            Fault::Server { applied: false },
        )
    });
    let r = w.status();
    ok(&r);
    assert_eq!(lists(&w), lists_before);
    assert_eq!(done_part(&w), done_before);
    assert_eq!(sc(&w, ".stale"), r#"["queue","completed"]"#);
    has(&r.out, "WARN status: the issues closed since ");
    has(&r.out, "WARN status: the shipped issues closed since ");
    // An answer that does not read is no answer: the lists are this run's,
    // and only the shipped issues' own read keeps its part stale.
    let _st3 = serve_faults(&w, world.clone(), |f| {
        f.on(Op::Tickets(TicketsOp::ClosedSince), Fault::Cut)
            .times(1)
            .on(Op::Tickets(TicketsOp::ClosedSince), Fault::Malformed)
            .after(2)
    });
    w.status();
    assert_eq!(done_part(&w), done_before);
    assert_eq!(sc(&w, ".stale"), r#"["completed"]"#);
}

#[test]
fn a_list_of_issues_that_cannot_be_read_keeps_the_lists_of_work_and_says_why() {
    // The read of the list of issues in work is the one the lists rest on:
    // they are the file's before, said stale, and the rest of the snapshot is
    // this run's.
    let w = World::new("issues-down");
    let _st1 = w.serve_keeping_gh(open_site());
    w.status();
    let lists_before = lists(&w);
    let read_at = sr(&w, ".queueAt");
    fs::remove_file(w.live_file("health.json")).unwrap();
    // The read of the list of issues in work asks the site, which does not
    // answer: the lists rest on the file before. A server failure is one the
    // retry rule passes and the answer comes at once, so the run has the
    // time and asks the list once more; the answer is no better and both
    // asks are counted.
    let st2 = serve_faults(&w, open_site(), |f| {
        f.on(
            Op::Tickets(TicketsOp::List),
            Fault::Server { applied: false },
        )
    });
    w.home_file(
        w.at().state(State::Pause),
        "{\"by\":\"boss\",\"at\":\"2026-10-15T10:00:00Z\",\"reason\":\"waiting for the gate\"}\n",
    );
    let r = w.status();
    ok(&r);
    assert_eq!(st2.calls(Op::Tickets(TicketsOp::List)), 2);
    has(&r.out, "WARN status: the list of issues was not read");
    assert_eq!(lists(&w), lists_before);
    assert_eq!(sc(&w, ".stale"), r#"["queue"]"#);
    assert_eq!(sr(&w, ".queueAt"), read_at);
    // What was read is fresh: the pause, which is this host's own flag.
    assert_eq!(sr(&w, ".paused"), "true");
    let failures: Vec<String> = w
        .read_home(w.at().state(State::AdapterFailures))
        .lines()
        .map(|l| l.split('\t').nth(1).unwrap_or(l).to_string())
        .collect();
    assert_eq!(
        failures.join("\n"),
        "the adapter failed with a server error"
    );
    assert_eq!(hr(&w, ".checks.adapter.failed"), "1");
}

#[test]
fn a_failed_read_of_the_closed_issues_keeps_the_lists_of_work_and_not_the_completed_part() {
    let w = World::new("closed-down");
    let world = open_site();
    seed_closed(
        &world,
        &[closed(20, "2099-01-02T00:00:00Z", r#"{"merged":true}"#, "")],
    );
    let _st1 = w.serve_keeping_gh(world.clone());
    w.status();
    let lists_before = lists(&w);
    // The read of the closed issues of the events' window does not answer:
    // the lists and the completed part are kept from the file before, and
    // the run names no closed events.
    let _st2 = serve_faults(&w, world, |f| {
        f.on(
            Op::Tickets(TicketsOp::ClosedSince),
            Fault::Server { applied: false },
        )
    });
    let r = w.status();
    ok(&r);
    has(&r.out, "WARN status: the issues closed since ");
    assert_eq!(lists(&w), lists_before);
    assert_eq!(sc(&w, "[.completed[].number]"), "[20]");
    assert_eq!(sc(&w, ".stale"), r#"["queue","completed"]"#);
}

/// One closed issue with more closing references than the read holds cuts
/// the events' read on every run, for days: the lists of work are still
/// this run's, and only the closed events go unread.
#[test]
fn a_read_of_the_closed_issues_cut_on_every_run_still_refreshes_the_lists_of_work() {
    let w = World::new("closed-cut");
    // The window of closed issues is cut on every run: the read narrowed
    // to the watched marks still names the closed events, the shipped are
    // read on their own, and the lists of work are still this run's. The
    // fault stands fresh on each run, as it did per run of old.
    let _st1 = serve_faults(&w, open_site(), |f| {
        f.on(Op::Tickets(TicketsOp::ClosedSince), Fault::Cut)
            .times(1)
    });
    let r = w.status();
    ok(&r);
    has(&r.out, "WARN status: the issues closed since ");
    assert_eq!(sc(&w, ".stale"), "null");
    assert_eq!(sr(&w, ".queued | length"), "2");
    let lists_first = lists(&w);
    let _st2 = serve_faults(&w, open_site(), |f| {
        f.on(Op::Tickets(TicketsOp::ClosedSince), Fault::Cut)
            .times(1)
    });
    let r = w.status();
    ok(&r);
    has(&r.out, "WARN status: the issues closed since ");
    assert_eq!(lists(&w), lists_first);
    assert_eq!(sc(&w, ".stale"), "null");
    assert_eq!(hr(&w, ".status"), "pass");
}

#[test]
fn an_answer_of_what_closed_these_issues_that_is_no_list_keeps_the_completed_part() {
    let w = World::new("shipped-no-list");
    let world = open_site();
    seed_closed(&world, &[merged_node(20, &label_of("State::Shipped"))]);
    let _st1 = serve_faults(&w, world.clone(), |f| f);
    w.status();
    let done_before = done_part(&w);
    // The shipped issues' own read answers something that does not read:
    // the completed part is kept, and the run says which part is stale.
    let _st2 = serve_faults(&w, world, |f| {
        f.on(Op::Tickets(TicketsOp::ClosedSince), Fault::Cut)
            .times(1)
            .on(Op::Tickets(TicketsOp::ClosedSince), Fault::Malformed)
            .after(2)
    });
    let r = w.status();
    ok(&r);
    has(
        &r.out,
        "were not read: the answer does not read, its part of the snapshot is stale",
    );
    assert_eq!(done_part(&w), done_before);
    assert_eq!(sc(&w, ".stale"), r#"["completed"]"#);
    assert_eq!(hr(&w, ".status"), "pass");
}

// Retired with the built-in code host crate: `a_read_on_a_bad_minute_is_
// tried_once_more_and_the_snapshot_is_whole`. The retry of a failed call
// is the adapter's rule (R6), proved at the port's laws; the console asks
// its site once, and the kept runner of the epics answers no by its own
// rule, which its failure law above holds.

#[test]
fn with_github_down_the_lists_are_kept_and_health_names_the_failed_calls() {
    let w = World::new("gh-down");
    let _st1 = w.serve_keeping_gh(open_site());
    w.status();
    let lists_before = lists(&w);
    fs::remove_file(w.live_file("health.json")).unwrap();
    // The site answers nothing: every read of the run fails.
    let _st2 = serve_faults(&w, open_site(), |f| {
        let down = Fault::Server { applied: false };
        f.on(Op::Tickets(TicketsOp::List), down)
            .on(Op::Tickets(TicketsOp::ClosedSince), down)
            .on(Op::Tickets(TicketsOp::Count), down)
    });
    let r = status_and_summary(&w);
    ok(&r);
    assert_eq!(lists(&w), lists_before);
    assert_eq!(sc(&w, ".stale"), r#"["queue","completed"]"#);
    assert_eq!(hr(&w, ".status"), "warn");
    let failed = hr(&w, ".checks.adapter.failed");
    has(
        &hr(&w, ".output"),
        &format!(
            "The adapter failed {failed} calls in the last 10 min, the last: the adapter failed with a server error"
        ),
    );
    has(
        &r.out,
        "queue     stale: queue and completed kept from an earlier read, the adapter did not answer",
    );
    has(
        &r.out,
        &format!("adapter   {failed} failed calls in the last 10 min"),
    );
    assert!(!failed.is_empty());
}

#[test]
fn a_list_of_issues_the_site_rate_limited_records_the_limit_it_named() {
    // The record of failed calls shows the kind the answer named: a spent
    // budget says so in its own fixed line, read from the typed answer and
    // never guessed back out of logged words.
    let w = World::new("issues-limited");
    // The first call of the run is the list of the issues in work: the
    // site has spent the budget. An answer that says a limit has explained
    // itself, so the runner asks it no second time.
    let st = serve_faults(&w, open_site(), |f| {
        f.on(
            Op::Tickets(TicketsOp::List),
            Fault::Spent {
                pool: tehas_ports::Pool::Calls,
                until: tehas_ports::At::new(tehas_core::time::now() + 60),
            },
        )
        .times(1)
    });
    let r = w.status();
    ok(&r);
    assert_eq!(st.calls(Op::Tickets(TicketsOp::List)), 1);
    let failures: Vec<String> = w
        .read_home(w.at().state(State::AdapterFailures))
        .lines()
        .map(|l| l.split('\t').nth(1).unwrap_or(l).to_string())
        .collect();
    assert_eq!(failures.join("\n"), "the adapter's rate limit was reached");
    assert_eq!(hr(&w, ".checks.adapter.failed"), "1");
    assert_eq!(
        hr(&w, ".checks.adapter.last"),
        "the adapter's rate limit was reached"
    );
    has(
        &r.out,
        "WARN status: the list of issues was not read: the budget is spent until later",
    );
}

#[test]
fn given_the_poll_s_name_status_leaves_the_health_file_to_the_poll() {
    let w = World::new("from-poll");
    let st = w.status_cmd();
    w.set_env(&[&format!("TEHAS_STATUS_CMD={st}")]);
    let _st = w.serve_keeping_gh(open_site());
    let r = w.sh(&format!("unset TEHAS_FROM_POLL; {st}"));
    ok(&r);
    assert_eq!(hr(&w, ".status"), "pass");
    fs::remove_file(w.live_file("health.json")).unwrap();
    let r = w.sh(&format!("export TEHAS_FROM_POLL=1; {st}"));
    ok(&r);
    assert!(!w.live_file("health.json").exists());
    let r = w.sh(&format!("export TEHAS_FROM_POLL=; {st}"));
    ok(&r);
    assert_eq!(hr(&w, ".status"), "pass");
}

// The name of the token is not the name of the poll: a host whose poll holds
// no App token, or whose token read failed, still has health to refresh.
#[test]
fn the_poll_s_token_alone_does_not_leave_the_health_file_to_the_poll() {
    let w = World::new("poll-token");
    let st = w.status_cmd();
    let _ = fs::remove_file(w.live_file("health.json"));
    w.set_env(&[&format!("TEHAS_STATUS_CMD={st}")]);
    let _st = w.serve_keeping_gh(open_site());
    ok(&w.sh(&format!("export TEHAS_GH_TOKEN=ghs_poll; {st}")));
    assert_eq!(hr(&w, ".status"), "pass");
}

#[test]
fn the_poll_s_name_leaves_the_analytics_of_the_trap_alone() {
    let w = World::new("poll-analytics");
    w.stub_analytics("");
    let _site = w.serve_keeping_gh(open_site());
    let st = w.status_cmd();
    w.set_env(&[&format!("TEHAS_STATUS_CMD={st}"), "TEHAS_ANALYTICS=on"]);
    ok(&w.sh(&format!("export TEHAS_FROM_POLL=1; {st}")));
    assert_eq!(w.calls("analytics").lines().count(), 2);
}

#[test]
fn with_github_down_for_three_hours_health_warns_and_the_queue_line_says_how_old_it_is() {
    let w = World::new("gh-down-hours");
    let _st = w.serve_keeping_gh(open_site());
    w.status();
    status_aged(&w, &["generatedAt", "queueAt"], 3 * 3600 + 1800);
    // The site answers nothing, so the aged snapshot is all the polls left.
    let _st2 = serve_faults(&w, open_site(), |f| {
        let down = Fault::Server { applied: false };
        f.on(Op::Tickets(TicketsOp::List), down)
            .on(Op::Tickets(TicketsOp::ClosedSince), down)
            .on(Op::Tickets(TicketsOp::Count), down)
    });
    let r = status_and_summary(&w);
    ok(&r);
    assert_eq!(hr(&w, ".status"), "warn");
    assert_eq!(
        hr(&w, ".output"),
        "The queue snapshot is 3 h old: the adapter did not answer the last polls."
    );
    has(
        &r.out,
        "factory   warn: The queue snapshot is 3 h old: the adapter did not answer the last polls.",
    );
    has(
        &r.out,
        "queue     2 in line, 0 building, 1 in review, 1 stopped (3 h ago)",
    );
}

#[test]
fn a_snapshot_of_nine_minutes_passes_and_a_failed_cycle_is_still_said_first() {
    let w = World::new("nine-minutes");
    let _st = w.serve_keeping_gh(open_site());
    w.status();
    status_aged(&w, &["generatedAt"], 9 * 60);
    w.health();
    assert_eq!(hr(&w, ".status"), "pass");
    let start = std::time::Instant::now();
    status_aged(&w, &["generatedAt"], 11 * 60);
    w.health();
    // tehasbot health is on the real clock: the figure may grow by the time spent.
    let said = hr(&w, ".output");
    let most = (11 * 60 + start.elapsed().as_secs() + 1) / 60;
    assert!(
        (11..=most).any(|m| said
            == format!(
                "The queue snapshot is {m} min old: the adapter did not answer the last polls."
            )),
        "{said}"
    );
    w.cycle(false, "aborted", "develop");
    w.health();
    assert_eq!(hr(&w, ".status"), "fail");
}

#[test]
fn status_with_invalid_settings_writes_nothing_exit_78() {
    let w = World::new("invalid");
    w.instance(&["TEHAS_REPO=bad"]);
    // The denial record answers for the run that must not reach GitHub, and
    // the site was asked nothing.
    let st = w.serve(tehas_ports::fake::World::new());
    let r = w.status();
    assert_eq!(r.rc, 78, "{}", r.out);
    assert!(st.asked().is_empty(), "the site was asked");
    assert!(!w.live.exists());
}

#[test]
fn summary_an_idle_factory_in_four_lines_exit_0() {
    let w = World::new("idle");
    let _st = w.serve_keeping_gh(open_site());
    let r = status_and_summary(&w);
    ok(&r);
    // The fifth is the adapter's: the served host stands on the operator's
    // sockets, so the line reads on.
    assert_eq!(r.out.lines().count(), 5, "{}", r.out);
    has(&r.out, "factory   pass: Idle, taking work. (");
    has(&r.out, "adapter   on");
    has(&r.out, "s ago)");
    has(
        &r.out,
        "queue     2 in line, 0 building, 1 in review, 1 stopped",
    );
    has(&r.out, "cycle     none yet");
    has(&r.out, "slice     unknown: no poll has reported in 10 min");
}

#[test]
fn summary_the_poll_line_under_the_factory_line_from_the_last_poll_on_record() {
    let w = World::new("poll-line");
    let _st = w.serve_keeping_gh(open_site());
    lacks(&status_and_summary(&w).out, "poll      ");
    // The poll ends on the real clock, so the instant moves to it.
    w.set_now(now());
    let at = w.now();
    let r = w.store_at(
        at,
        &[
            "poll-record",
            "--started",
            &(at - 30).to_string(),
            "--cpu-ms",
            "3100",
            "--calls",
            "3",
            "--adapter",
            "1",
        ],
    );
    assert_eq!(r.rc, 0, "no poll recorded: {}", r.out);
    let r = w.summary(&[]);
    ok(&r);
    let lines: Vec<&str> = r.out.lines().collect();
    has(lines[1], "poll      last 3");
    has(
        &r.out,
        " s wall, 3.1 s CPU, 3 calls; last hour 1 poll, 3.1 s CPU",
    );
    has(lines[2], "queue     ");
}

#[test]
fn summary_the_last_tehas_check_product_when_one_ran() {
    let w = World::new("check-product");
    let _st = w.serve_keeping_gh(open_site());
    lacks(&status_and_summary(&w).out, "product");
    let at = iso(w.now() - 300);
    w.home_file(
        w.at().state(State::CheckProduct),
        &format!(r#"{{"v":1,"at":"{at}","ok":true,"failures":[],"sandbox":null}}"#),
    );
    has(
        &w.summary(&[]).out,
        "product   keeps the contract, checked 5 min ago",
    );
    w.home_file(w.at().state(State::CheckProduct),
        &format!(
            r#"{{"v":1,"at":"{at}","ok":false,"failures":["no AGENTS.md","no gate"],"sandbox":null}}"#
        ),
    );
    let r = w.summary(&[]);
    ok(&r);
    has(
        &r.out,
        "product   2 to fix: no AGENTS.md; no gate, checked 5 min ago",
    );
}

#[test]
fn summary_a_running_cycle() {
    let w = World::new("running");
    w.cycle(true, "running", "develop");
    let _st = w.serve_keeping_gh(open_site());
    let r = status_and_summary(&w);
    ok(&r);
    has(&r.out, "factory   pass: Working on #12.");
    has(
        &r.out,
        "cycle     #12 running, step develop, started 10 min ago",
    );
}

#[test]
fn summary_a_parked_cycle_is_not_a_failure() {
    let w = World::new("parked");
    w.cycle(false, "handoff", "review");
    let _st = w.serve_keeping_gh(open_site());
    let r = status_and_summary(&w);
    ok(&r);
    has(&r.out, "cycle     #12 handoff at step review, 3 min ago");
}

/// The ages count from the instant of the case, however long after it the
/// command runs. A release build has only the host's clock.
#[cfg(debug_assertions)]
#[test]
fn summary_two_minutes_after_the_instant_of_the_case_says_the_same_age() {
    let w = World::new("parked-late");
    w.set_now(w.now() - 120);
    w.cycle(false, "handoff", "review");
    let _st = w.serve_keeping_gh(open_site());
    let r = status_and_summary(&w);
    ok(&r);
    has(&r.out, "cycle     #12 handoff at step review, 3 min ago");
}

#[test]
fn summary_a_paused_factory_says_so_exit_0() {
    let w = World::new("paused");
    w.home_file(
        w.at().state(State::Pause),
        "{\"by\":\"boss\",\"at\":\"2026-10-15T10:00:00Z\",\"reason\":\"waiting for the gate\"}\n",
    );
    let _st = w.serve_keeping_gh(open_site());
    let r = status_and_summary(&w);
    ok(&r);
    has(&r.out, "factory   warn: The factory is paused.");
    has(&r.out, "1 stopped, paused");
}

#[test]
fn status_writes_the_pause_switch_the_flag_with_its_time_and_reason_never_who_wrote_it() {
    let w = World::new("pause-flag");
    w.home_file(
        w.at().state(State::Pause),
        "{\"by\":\"boss\",\"at\":\"2026-10-15T10:00:00Z\",\"reason\":\"waiting for the gate\"}\n",
    );
    let _st = w.serve_keeping_gh(open_site());
    let r = status_and_summary(&w);
    ok(&r);
    assert_eq!(sr(&w, ".paused"), "true");
    assert_eq!(sr(&w, ".pause.flag | keys | join(\",\")"), "at,reason");
    assert_eq!(sr(&w, ".pause.flag.reason"), "waiting for the gate");
    assert_eq!(sr(&w, ".pause | keys | join(\",\")"), "flag");
    lacks(&sc(&w, ".pause"), "boss");
    assert_eq!(hr(&w, ".status"), "warn");
    assert_eq!(hr(&w, ".output"), "The factory is paused.");
    assert_eq!(
        hr(&w, ".checks.pause.flag | keys | join(\",\")"),
        "at,reason"
    );
    has(&r.out, "pause     flag, written");
    has(&r.out, "waiting for the gate");
    has(&r.out, "1 stopped, paused");
}

#[test]
fn no_flag_no_pause_line_and_a_pause_object_that_says_so() {
    let w = World::new("pause-none");
    let _st = w.serve_keeping_gh(open_site());
    let r = status_and_summary(&w);
    assert_eq!(sr(&w, ".paused"), "false");
    assert_eq!(sc(&w, ".pause"), r#"{"flag":null}"#);
    assert_eq!(hc(&w, ".checks.pause"), r#"{"flag":null}"#);
    lacks(&r.out, "pause     ");
    assert_eq!(hr(&w, ".status"), "pass");
}

#[test]
fn a_flag_that_cannot_be_read_still_holds_the_factory_paused() {
    let w = World::new("pause-bad-flag");
    w.home_file(w.at().state(State::Pause), "not a flag\n");
    let _st = w.serve_keeping_gh(open_site());
    let r = status_and_summary(&w);
    assert_eq!(sr(&w, ".paused"), "true");
    assert_eq!(sc(&w, ".pause.flag"), r#"{"at":null,"reason":null}"#);
    assert_eq!(hr(&w, ".status"), "warn");
    has(&r.out, "pause     flag, written at an unknown time");
}

#[test]
fn summary_a_failed_cycle_is_exit_3_and_still_printed() {
    let w = World::new("failed");
    w.cycle(false, "aborted", "develop");
    let _st = w.serve_keeping_gh(open_site());
    let r = status_then_summary(&w);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(
        &r.out,
        "factory   fail: The last cycle failed: #12 ended as aborted.",
    );
    has(&r.out, "cycle     #12 aborted at step develop");
}

#[test]
fn summary_two_running_cycles_are_both_named_each_on_a_line() {
    let w = World::new("two-running");
    w.one(12, true, "running", "develop", None, None);
    w.one(14, true, "running", "plan", None, None);
    let _st = w.serve_keeping_gh(open_site());
    let r = status_and_summary(&w);
    ok(&r);
    has(&r.out, "factory   pass: Working on #12, #14.");
    has(&r.out, "cycle     #12 running, step develop");
    has(&r.out, "cycle     #14 running, step plan");
    assert_eq!(
        hc(&w, "[.checks.cycle.issue, (.checks.cycles | map(.issue))]"),
        "[12,[12,14]]"
    );
}

#[test]
fn summary_a_planning_turn_in_flight_has_its_own_line() {
    let w = World::new("plan-turn");
    let lock = w.plan_turn(7, 1, 720);
    let _st = w.serve_keeping_gh(open_site());
    let r = status_and_summary(&w);
    ok(&r);
    has(&r.out, "plan      #7 turn 2 running, started 12 min ago");
    assert_eq!(hc(&w, ".checks.plans | map([.issue, .turn])"), "[[7,2]]");
    let r = w.summary(&["--json"]);
    assert_eq!(
        jq(".planning | map([.issue, .turn, (.since | type)])", &r.out),
        r#"[[7,2,"string"]]"#
    );
    drop(lock);
}

#[test]
fn summary_a_turn_whose_lock_is_free_or_that_left_its_status_is_not_shown_as_running() {
    let w = World::new("plan-free");
    let _st = w.serve_keeping_gh(open_site());
    drop(w.plan_turn(7, 1, 720));
    lacks(&status_and_summary(&w).out, "plan      ");
    assert_eq!(jq(".planning", &w.summary(&["--json"]).out), "[]");
    let lock = hold(&w.at().plan_file(7, ".lock"));
    w.home_file(w.at().plan_file(7, ".rc"), "0\n");
    lacks(&status_and_summary(&w).out, "plan      ");
    drop(lock);
    // A session that runs no turn on record, whatever holds the lock.
    let _ = w.store(&[
        "plan-end",
        "7",
        "--turn",
        "2",
        "--outcome",
        "finished",
        "--rc",
        "0",
        "--session",
        "abc",
    ]);
    let _ = fs::remove_file(w.at().plan_file(7, ".rc"));
    let lock = hold(&w.at().plan_file(7, ".lock"));
    lacks(&status_and_summary(&w).out, "plan      ");
    drop(lock);
}

#[test]
fn health_a_store_that_cannot_list_the_planning_sessions_writes_no_health_file() {
    let w = World::new("health-store");
    let _st = w.serve_keeping_gh(open_site());
    w.status();
    assert!(w.live_file("health.json").exists());
    fs::remove_file(w.live_file("health.json")).unwrap();
    w.store_answers("plan-show", 1, "store: busy #0: the database is locked", 0);
    let r = w.health();
    assert_eq!(r.rc, 1, "{}", r.out);
    has(
        &r.out,
        "the planning sessions could not be read from the state store",
    );
    assert!(!w.live_file("health.json").exists());
    w.store_answers(
        "plan-show",
        78,
        "store: corrupt: the file is not a database",
        0,
    );
    let r = w.health();
    assert_eq!(r.rc, 78, "{}", r.out);
    assert!(!w.live_file("health.json").exists());
    fs::remove_file(w.home.join("libexec/store")).unwrap();
    let r = w.health();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "ERROR: the state store is not installed (run install.sh)",
    );
}

#[test]
fn health_no_console_beside_the_command_is_78_and_says_to_install() {
    // The wrapper's own answer, as its siblings give it: the file would
    // otherwise age in silence, which is the failure the manual names for a
    // stopped dispatcher. The host where install.sh put no console beside the
    // command: no console in the directory of the copy, and no name in the
    // environment.
    let w = World::new("no-console");
    let dir = w.t().join("no-console");
    fs::create_dir_all(dir.join("bin")).unwrap();
    fs::create_dir_all(dir.join("libexec")).unwrap();
    tehas_core::testing::copy_exe(root().join("bin/tehasbot"), dir.join("bin/tehasbot")).unwrap();
    let _ = fs::remove_file(w.t().join("bin/console"));
    w.set_env(&["TEHAS_CONSOLE=", "TEHAS_CONSOLE=", "PATH=/usr/bin:/bin"]);
    let r = w.sh(&format!(
        "unset TEHAS_CONSOLE; TEHAS_HOME={} {}/bin/tehasbot health",
        w.home.display(),
        dir.display()
    ));
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        &format!(
            "tehasbot: no console at {}/libexec/console: run install.sh",
            dir.display()
        ),
    );
    assert!(!w.live_file("health.json").exists());
}

#[test]
fn summary_the_last_cycle_failed_and_the_cycle_beside_it_started_earlier_still_failed() {
    let w = World::new("failed-beside");
    w.one(14, true, "running", "plan", Some(600), Some(5));
    w.one(12, false, "aborted", "develop", Some(700), Some(180));
    let _st = w.serve_keeping_gh(open_site());
    let r = status_then_summary(&w);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(
        &r.out,
        "factory   fail: The last cycle failed: #12 ended as aborted.",
    );
}

#[test]
fn summary_a_cycle_that_started_after_the_last_one_failed_clears_the_failure() {
    let w = World::new("failed-cleared");
    w.one(14, true, "running", "plan", Some(60), Some(5));
    w.one(12, false, "aborted", "develop", Some(700), Some(180));
    let _st = w.serve_keeping_gh(open_site());
    let r = status_then_summary(&w);
    ok(&r);
    has(&r.out, "factory   pass: Working on #14.");
}

#[test]
fn a_cycle_that_stopped_writing_is_lost_and_the_factory_says_so() {
    let w = World::new("lost");
    w.one(9, true, "running", "develop", Some(900), Some(300));
    let _st = w.serve_keeping_gh(open_site());
    let r = status_then_summary(&w);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "The last cycle failed: #9 ended as lost.");
    assert_eq!(
        jq(
            "[(.cycles | length), .last.status]",
            &live_text(&w, "running.json")
        ),
        r#"[0,"lost"]"#
    );
}

#[test]
fn a_cycle_that_stopped_writing_while_its_lock_is_held_stays_running_a_free_lock_is_lost() {
    let w = World::new("lost-locked");
    w.one(9, true, "running", "develop", Some(900), Some(300));
    let lock = hold(&w.at().cycle_note(9, "lock"));
    let _st = w.serve_keeping_gh(open_site());
    let r = status_then_summary(&w);
    ok(&r);
    has(&r.out, "factory   pass: Working on #9.");
    assert_eq!(jq_r(".status", &live_text(&w, "cycles/9.json")), "running");
    drop(lock);
    let r = status_then_summary(&w);
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, "The last cycle failed: #9 ended as lost.");
}

#[test]
fn an_abort_a_merge_overtook_ten_seconds_later_passes_and_checks_failed_still_names_it() {
    let w = World::new("overtaken");
    let _st = w.serve_keeping_gh(open_site());
    w.status();
    let from = now();
    ended(&w, 12, "aborted", 900, 20);
    let to = now();
    w.health();
    assert_eq!(hr(&w, ".status"), "fail");
    ended(&w, 13, "merged", 800, 10);
    w.health();
    assert_eq!(hr(&w, ".status"), "pass");
    assert!(!w.live_file("cycles/12.json").exists());
    assert_eq!(
        hc(&w, "[.checks.failed[] | [.issue, .status, .step]]"),
        r#"[[12,"aborted","develop"]]"#
    );
    // The time of its end, and not of its start.
    let time = hr(&w, ".checks.failed[0].time | fromdateiso8601");
    let time: i64 = time.parse().unwrap();
    assert!((from - 20..=to - 20).contains(&time), "{from} {time} {to}");
}

#[test]
fn two_endings_that_arrive_together_are_both_recorded() {
    let w = World::new("two-endings");
    let _st = w.serve_keeping_gh(open_site());
    w.status();
    ended(&w, 12, "killed", 900, 20);
    ended(&w, 13, "merged", 800, 10);
    w.health();
    assert_eq!(hr(&w, ".status"), "pass");
    assert_eq!(hc(&w, "[.checks.failed[].issue]"), "[12]");
    assert_eq!(jq("[.[].issue]", &live_text(&w, "endings.json")), "[12,13]");
}

#[test]
fn the_endings_keep_the_last_ten_and_a_failure_eleven_endings_ago_is_gone() {
    let w = World::new("endings-ten");
    let _st = w.serve_keeping_gh(open_site());
    w.status();
    ended(&w, 20, "aborted", 900, 300);
    w.health();
    for n in 21..=30 {
        ended(&w, n, "merged", 800, 300 - n as i64);
        w.health();
    }
    assert_eq!(jq("length", &live_text(&w, "endings.json")), "10");
    assert_eq!(hc(&w, ".checks.failed"), "[]");
    let names: Vec<String> = fs::read_dir(w.live_file("cycles"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["30.json"]);
}

#[test]
fn an_endings_file_that_is_not_a_list_is_written_again() {
    let w = World::new("endings-bad");
    let _st = w.serve_keeping_gh(open_site());
    w.status();
    fs::write(w.live_file("endings.json"), "{\"not\":\"a list\"}\n").unwrap();
    ended(&w, 12, "aborted", 900, 20);
    w.health();
    assert_eq!(jq("[.[].issue]", &live_text(&w, "endings.json")), "[12]");
    assert_eq!(hc(&w, "[.checks.failed[].issue]"), "[12]");
}
