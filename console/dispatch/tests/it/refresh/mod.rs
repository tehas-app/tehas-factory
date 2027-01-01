//! The world of the refresh laws (rule 4b): issue 7 waits for a merge of
//! pull request 50, which conflicts with main. Its body is "Words.", which
//! alice approved when she labelled its last cycle, and tehasbot refresh
//! asked for a refresh. The image takes --continue-pr (features.continuePr).
//! The code host is the ports' fake served as the operator's site, so a
//! poll runs no gh.

use crate::common::*;
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, State as HomeState};
use tehas_ports::fake::{ChangeSpec, FakeSite, Faulty, World as Site};
use tehas_ports::{ChangeHappened, ChangeNo, Mark, Mergeable, NotMergeable, State, Write};

/// The base commit the request of the setup names.
pub const RBASE: &str = "cccccccccccccccccccccccccccccccccccccccc";

/// The mark of a refreshing pull request. The poll resolves each label
/// through the site's `mark-name` answers, so on the served host the write
/// names the state mark itself.
pub fn refreshing_mark() -> Mark {
    Mark::State(State::Refreshing)
}

/// The host of a refresh law: the dispatcher's world, the served site, the
/// fake behind it, and the head commit of pull request 50.
pub struct Case {
    pub w: World,
    pub _served: Served,
    pub world: Site,
    pub head: String,
}

/// The site of the setup: issue 7, its body "Words.", waiting for a merge
/// as alice marked it.
pub fn base() -> Site {
    tehas_ports::fake::World::new().ticket(7, |t| {
        t.title("Count")
            .text(crate::common::WORDS)
            .seeded(approved_event())
            .seeded(taken_event())
            .marked(Mark::State(State::AwaitingMerge), "alice")
    })
}

/// Pull request 50 on `world`: the bot's, from branch `work-50`, closing
/// issue `closes` and conflicting with main. `marked` carries the
/// refreshing mark, put on by tehas, as the reaper reads it. `tweak`
/// answers the pull request otherwise before the mark.
pub fn pr(
    world: Site,
    closes: u64,
    marked: bool,
    tweak: impl FnOnce(ChangeSpec) -> ChangeSpec,
) -> Site {
    world.change(50, "work-50", |c| {
        let c = tweak(
            c.closes(closes)
                .author("tehas-bot")
                .merge_state(Mergeable::No(NotMergeable::Conflict)),
        );
        if marked {
            c.mark(refreshing_mark())
                .event("tehas-bot", ChangeHappened::Marked(refreshing_mark()))
        } else {
            c
        }
    })
}

/// The head commit of pull request 50, which a request must name.
pub fn head(world: &Site) -> String {
    world
        .head("work-50")
        .expect("the branch of pull request 50")
        .as_str()
        .to_string()
}

/// The laws' host: `world` served on the adapter branch, the instance of
/// `more` beside the site's own words, the ready pin saved, and the image
/// that takes --continue-pr.
pub fn host(name: &str, world: &Site, more: &[&str]) -> Case {
    ready_known(world);
    let (w, served) = served_world(world, name, 2);
    w.env("TEHAS_BOT_LOGIN", "tehas-bot");
    // The log the console's hand names when it gives a refresh to the
    // dispatcher: a `tehas-dispatch refresh` run of a law writes there.
    w.env(
        "TEHAS_REFRESH_LOG",
        w.home.join("logs/refresh.log").to_str().unwrap(),
    );
    let owned = slot_lines(world, &w);
    let mut lines: Vec<&str> = owned.iter().map(String::as_str).collect();
    lines.extend_from_slice(more);
    w.slots(2, &lines);
    fs::create_dir_all(w.cycles_dir()).unwrap();
    pin_ready(&w);
    caps_full(&w);
    // A case may host a site with no pull request at all: the failed
    // answer asks for one that is not there.
    let head = world
        .head("work-50")
        .map(|h| h.as_str().to_string())
        .unwrap_or_default();
    Case {
        w,
        _served: served,
        world: world.clone(),
        head,
    }
}

/// The image's answer, with its pi-rukas taking --continue-pr.
pub fn caps_full(w: &World) {
    w.fx(
        "caps.json",
        r#"{"verbs":{"work":{"flags":["--json","--timeout","--restart","--continue-pr"]}},"features":{"continuePr":true}}"#,
    );
}

/// The image's answer: its flags of work, with --continue-pr among them
/// when asked, and never its features.
pub fn caps(w: &World, continue_pr: bool) {
    let mut v = json!({"verbs": {"work": {"flags": ["--json", "--timeout", "--restart"]}}});
    if continue_pr {
        v["verbs"]["work"]["flags"]
            .as_array_mut()
            .unwrap()
            .push(json!("--continue-pr"));
    }
    w.fx_json("caps.json", &v);
}

/// The request of #7 as tehasbot refresh writes it, and alice's approval
/// of the last cycle, which the laws rest on.
pub fn seed(w: &World, head: &str) {
    w.past(7, "alice", "approved", "2026-10-01T00:00:00Z", &[]);
    ask(w, 7, head);
}

/// The request of issue `n` for pull request 50 at `head`, as tehasbot
/// refresh writes it.
pub fn ask(w: &World, n: u64, head: &str) {
    w.home_file(
        Home::new(&w.home).refresh_request(n),
        &json!({"at": "2026-10-17T09:00:00Z", "pr": 50, "head_sha": head,
                "base_sha": RBASE})
        .to_string(),
    );
}

/// The request of issue `n` is one tehasbot refresh --pr N wrote.
pub fn asked_pr(w: &World, n: u64) {
    let p = refresh_dir(w).join(format!("{n}.json"));
    let mut v: Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
    v["asked"] = json!("pr");
    fs::write(p, v.to_string()).unwrap();
}

pub fn refresh_dir(w: &World) -> PathBuf {
    Home::new(&w.home).state(HomeState::Refreshes)
}

/// `tehasbot refresh --pr 50 [--json]` under the host's own environment,
/// through the console as on a host: the console loads the instance's
/// settings and hands the ask to `tehas-dispatch refresh`, the wiring asks
/// the operator its one preflight, keeps the site, and the command reads its
/// work item from the served fake. With `json` only standard output is kept,
/// as the `--json` caller reads it.
pub fn refresh_pr(c: &Case, json: bool) -> Run {
    let front = c.w.t().join("front/bin/tehasbot");
    let words = if json {
        "refresh --pr 50 --json 2>/dev/null"
    } else {
        "refresh --pr 50"
    };
    c.w.sh(&format!("'{}' {words}", front.display()))
}

/// What `--pr 50` wrote to the log.
pub fn refresh_log(c: &Case) -> String {
    fs::read_to_string(c.w.home.join("logs/refresh.log")).unwrap_or_default()
}

/// Whether #7's request is still there: 1 or 0.
pub fn requests(w: &World) -> usize {
    usize::from(refresh_dir(w).join("7.json").exists())
}

/// The world of the refresh laws: issue 7 waiting for a merge, pull
/// request 50 conflicting with main, and the request of tehasbot.
pub fn refresh_world(name: &str, more: &[&str]) -> Case {
    let world = pr(base(), 7, false, |c| c);
    let c = host(name, &world, more);
    seed(&c.w, &c.head);
    c
}

/// The store, under issue `n`'s lock.
pub fn locked_store(w: &World, n: u64, args: &[&str]) {
    let out = Command::new("flock")
        .args(["-w", "5"])
        .arg(w.cycles_dir().join(format!("{n}.lock")))
        .arg(w.t().join("store-bin"))
        .args(args)
        .env("TEHAS_HOME", &w.home)
        .output()
        .unwrap();
    assert!(out.status.success(), "store {args:?}: {out:?}");
}

/// `k` refreshes on alice's approval that ran and ended, the last one
/// parked when asked.
pub fn refresh_record(w: &World, k: i64, parked: bool, head: &str) {
    for i in 1..=k {
        let a = w.attempt(7);
        w.t_approve(
            7,
            "alice",
            "refresh",
            epoch("2026-10-02T00:00:00Z") + i,
            &["--refresh-pr", "50", "--refresh-head", head],
        );
        w.t_started(7, None, &[]);
        let next = (a + 1).to_string();
        let mut end = vec!["cycle-end", "7", "--attempt", &next, "--status", "handoff"];
        if i == k && parked {
            end.push("--parked");
        }
        locked_store(w, 7, &end);
    }
}

/// Issue `n` added to a site before it is served: an issue that answers as
/// the running cycle it is.
pub fn add_running(world: Site, n: u64) -> Site {
    world.ticket(n, |t| {
        t.title(&format!("Running {n}"))
            .mark(Mark::State(State::Running))
    })
}

/// The store's half of a running refresh of issue `n`: an open cycle the
/// store says started as one, on alice's approval of an earlier cycle. Its
/// site half is `add_running` before the site is served.
pub fn running_store(w: &World, n: u64, head: &str) {
    w.past(n, "alice", "approved", "2026-09-30T00:00:00Z", &[]);
    w.t_approve(
        n,
        "alice",
        "refresh",
        epoch("2026-10-01T00:00:00Z"),
        &["--refresh-pr", "50", "--refresh-head", head],
    );
    w.t_started(n, None, &[]);
    w.hold(n);
}

/// Pull request 60 added to a site before it is served: the bot's, stale
/// under tehas:refreshing, closing nothing.
pub fn add_stale(world: Site) -> Site {
    world.change(60, "work-60", |c| {
        c.author("tehas-bot")
            .merge_state(Mergeable::No(NotMergeable::Conflict))
            .mark(refreshing_mark())
            .event("tehas-bot", ChangeHappened::Marked(refreshing_mark()))
    })
}

/// The issues of `nums` added to a site before it is served, ready by
/// alice's event, which the credit judge reads.
pub fn add_ready(world: Site, nums: &[u64]) -> Site {
    let mut world = world;
    let ready = ready_mark(&world);
    let asked = credited_mark(
        &world,
        ready.clone(),
        "alice",
        tehas_core::time::now() - 60,
        READY_PIN,
    );
    for n in nums {
        world = world.ticket(*n, |t| {
            t.title(&format!("Issue {n}"))
                .text(crate::common::WORDS)
                .mark(ready.clone())
                .seeded(asked.clone())
        });
    }
    world
}

/// Whether the poll took the refresh mark off pull request `n`, as a write
/// of the code host: the mark the site's `mark-name` answers for
/// `tehas:refreshing`.
pub fn unmarked_change(w: &World, n: u64) -> bool {
    w.writes_of(n).contains(&Write::UnmarkChange {
        no: ChangeNo::new(n).unwrap(),
        mark: refreshing_mark(),
    })
}

/// The instance of `n` cycles, with `more` beside the site's own words.
pub fn set_slots(c: &Case, n: u32, more: &[&str]) {
    let owned = slot_lines(&c.world, &c.w);
    let mut lines: Vec<&str> = owned.iter().map(String::as_str).collect();
    lines.extend_from_slice(more);
    c.w.slots(n, &lines);
}

/// A faulted round for the same host: `world` served again behind a site
/// that fails the calls `rules` names, which the later polls of the host
/// reach. Keep what comes back alive while those polls run: the handle
/// counts the calls of each method.
pub fn serve_faulty(
    w: &World,
    world: &Site,
    rules: impl FnOnce(Faulty<FakeSite>) -> Faulty<FakeSite>,
) -> (Served, Arc<Faulty<FakeSite>>) {
    let site = Arc::new(rules(Faulty::new(FakeSite::new(world))));
    // The same id-clean site the plain host serves, so a faulted round
    // resolves each label word to the mark the host's table names.
    let served = Served::temp(Arc::new(CleanIds::new(
        site.clone() as Arc<dyn tehas_ports::Site>
    )))
    .expect("the sockets bind");
    let (sock, dir) = served.env();
    w.env(sock, &dir.to_string_lossy());
    (served, site)
}
