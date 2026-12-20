//! `TEHAS_READ_ONLY` and the writes of the host's own commands: with the
//! setting on no command that writes through the operator's site sends
//! anything, and each says what it would have sent; with it off the same
//! runs send their writes. The labels that `tehas setup` makes on its child
//! host have their law beside the code (console/ops/src/setup.rs).

mod common;
#[path = "plan/mod.rs"]
mod plan_world;
#[macro_use]
#[path = "preview/mod.rs"]
mod preview;

#[path = "../cycle/tests/docker_args/mod.rs"]
mod docker_args;

use common::*;
use std::fs;
use std::path::Path;
use std::sync::Once;
use tehas_ports::fake::World as FakeWorld;
use tehas_ports::{ChangeNo, CloseReason, Closer, Mark, State as At, WriteKind};

/// One command's run: the host, what it said, and the kinds of the writes
/// the site took.
struct Drive {
    what: &'static str,
    w: World,
    r: Run,
    wrote: Vec<WriteKind>,
}

fn kinds(world: &FakeWorld) -> Vec<WriteKind> {
    world.wrote().into_iter().map(|w| w.what.kind()).collect()
}

/// The settings of the minimal instance, read-only or not.
fn instance(w: &World, on: bool, more: &[&str]) {
    let mut lines = more.to_vec();
    if on {
        lines.push("TEHAS_READ_ONLY=on");
    }
    w.minimal(&lines);
}

/// Issue 20, closed by a merged change, with a running mark left on.
fn shipped_issue(world: &FakeWorld) {
    let no = ChangeNo::new(1020).unwrap();
    world.clone().ticket(20, |t| {
        t.closed_by(CloseReason::Done, Closer::Change { no, merged: true })
            .mark(Mark::State(At::Running))
    });
}

fn tidy(on: bool) -> Drive {
    let w = World::new("ro-tidy");
    instance(&w, on, &[]);
    let st = w.serve(served_world());
    w.store_db();
    shipped_issue(&st.world);
    let r =
        w.sh(r#". "$T_ROOT/lib/config.sh"; tehas_load || exit 78; exec "$TEHAS_CONSOLE" tidy run"#);
    let wrote = kinds(&st.world);
    Drive {
        what: "tidy",
        w,
        r,
        wrote,
    }
}

fn status(on: bool) -> Drive {
    let w = World::new("ro-status");
    instance(&w, on, &[]);
    let st = w.serve(served_world());
    shipped_issue(&st.world);
    let r = w.status();
    let wrote = kinds(&st.world);
    Drive {
        what: "the status run",
        w,
        r,
        wrote,
    }
}

fn labels(on: bool) -> Drive {
    let w = World::new("ro-labels");
    tehas_core::testing::install_gh_shim(&w.home).unwrap();
    instance(&w, on, &[]);
    let st = w.serve(served_world());
    let r = w.tehas("labels", &[]);
    let wrote = kinds(&st.world);
    Drive {
        what: "tehas labels",
        w,
        r,
        wrote,
    }
}

/// A stop that finds a container of issue 5 and no unit.
fn stop(on: bool) -> Drive {
    let w = World::new("ro-stop");
    w.stub(
        SYSTEMCTL_BIN,
        r#"case "$2" in show) printf "inactive\n" ;; esac"#,
    );
    w.stub(
        DOCKER_BIN,
        r#"case "$1 $2" in
  "ps -a") [ -e "$T/gone" ] || echo tehas-work-5 ;;
  "rm -f") : >"$T/gone"; echo "$3" ;;
esac"#,
    );
    instance(&w, on, &[]);
    let st = w.serve(served_world());
    st.world
        .clone()
        .ticket(5, |t| t.title("t").mark(Mark::State(At::Running)));
    let r = w.tehas("stop", &["5"]);
    let wrote = kinds(&st.world);
    Drive {
        what: "tehas stop",
        w,
        r,
        wrote,
    }
}

/// A host that runs a planning turn of issue 7, whose runner is the stub of
/// the plan suites.
fn plan_host(name: &str, on: bool, more: &[&str]) -> World {
    static CYCLE: Once = Once::new();
    let w = World::new(name);
    plan_world::host_git(&w);
    plan_world::host_stubs(&w);
    w.stub(DOCKER_BIN, &plan_world::docker_script());
    let tree = w.t().join("tree");
    std::os::unix::fs::symlink(root().join("bin/tehas"), tree.join("bin/tehas")).unwrap();
    tehas_core::testing::link_exe(
        built("tehas-cycle", &CYCLE),
        tree.join("libexec/tehas-cycle"),
    )
    .unwrap();
    w.env("TEHAS_CGROUP_ROOT", &w.t().join("cgroup").to_string_lossy());
    w.env_always(
        "TEHAS_CONSOLE",
        &tree.join("libexec/console").to_string_lossy(),
    );
    plan_world::asked(&w);
    plan_world::caps_plan(&w);
    plan_world::slice_good(&w);
    instance(&w, on, more);
    if on {
        // The kept token of a session, as a read-only host made it.
        let kept = w.at().token_dir(tehas_core::home::TokenDir::Session);
        fs::write(kept.join("token.read-only"), "1").unwrap();
    }
    w
}

fn plan(w: &World, words: &[&str]) -> Run {
    let t = w.t();
    w.sh(&format!(
        "{} plan 7 --out {} --keep {} {}",
        t.join("tree/bin/tehas").display(),
        t.join("out.json").display(),
        t.join("keep").display(),
        words.join(" ")
    ))
}

/// A first turn whose issue links an image that is gone, which is said on
/// the issue.
fn plan_comment(on: bool) -> Drive {
    const GONE: &str = "https://github.com/user-attachments/assets/9999";
    let w = plan_host("ro-plan-comment", on, &["TEHAS_WORK_IMAGES=1"]);
    w.site_issue(
        &format!("Look ![shot]({GONE})"),
        "alice",
        tehas_ports::Relation::Owner,
    );
    w.site_net_gone(GONE);
    w.fx("brief.md", "# Faster search\n\nMake it fast.\n");
    let brief = w.t().join("brief.md").display().to_string();
    let r = plan(&w, &["--brief", &brief]);
    let wrote = kinds(&w.site_world());
    Drive {
        what: "a plan's comment",
        w,
        r,
        wrote,
    }
}

/// A tick on "File as a new issue" after a plan was shown.
fn plan_filing(on: bool) -> Drive {
    let w = plan_host("ro-plan-file", on, &[]);
    w.site_issue("Words.", "alice", tehas_ports::Relation::Owner);
    w.fx("keep/exit", "12\n");
    let draft = serde_json::json!({"title": "Faster search", "spec": "Search is slow.",
        "shown": {"title": "Faster search", "body": "Search is slow."}});
    w.fx("keep/draft.json", &draft.to_string());
    w.fx("answer.md", "alice chose: File as a new issue\n");
    let answer = w.t().join("answer.md").display().to_string();
    let r = plan(&w, &["--session", "abc-123", "--answer", &answer]);
    let wrote = kinds(&w.site_world());
    Drive {
        what: "a plan's filing",
        w,
        r,
        wrote,
    }
}

fn notice(on: bool) -> Drive {
    let w = preview::served("ro-notice");
    instance(&w, on, &["TEHAS_PREVIEWS=1", "TEHAS_DOMAIN=example.org"]);
    let a = preview::s_commit(&w, "feature");
    preview::s_pull(&w, 12, &a);
    let r = preview::s_run(&w, "");
    let wrote = kinds(&preview::s_world(&w));
    Drive {
        what: "the preview's notice",
        w,
        r,
        wrote,
    }
}

/// Every command, the kinds of writes it sends, and the exits of its run:
/// on a host that writes, and on a read-only one.
type Case = (fn(bool) -> Drive, &'static [WriteKind], i32, i32);

const CASES: &[Case] = &[
    (tidy, &[WriteKind::Unmark, WriteKind::Mark], 0, 0),
    (status, &[WriteKind::Mark], 0, 0),
    // With no label on the site there is none to pin, which is said and 1.
    (labels, &[WriteKind::EnsureMark], 0, 1),
    (stop, &[WriteKind::Unmark], 0, 0),
    (plan_comment, &[WriteKind::TicketNote], 4, 4),
    // Nothing was filed, so the turn has no issue to name.
    (plan_filing, &[WriteKind::OpenBlueprint], 0, 2),
    (notice, &[WriteKind::EditChange], 0, 0),
];

fn log_of(home: &Path) -> String {
    fs::read_to_string(tehas_core::read_only::log_path(home)).unwrap_or_default()
}

/// The run on a host that writes: each write of the case is sent.
fn writes(&(drive, sends, rc, _): &Case) {
    let d = drive(false);
    assert_eq!(d.r.rc, rc, "{}: {}", d.what, d.r.out);
    for kind in sends {
        assert!(
            d.wrote.contains(kind),
            "{}, not read-only, sends {kind:?}: {:?}\n{}",
            d.what,
            d.wrote,
            d.r.out
        );
    }
    assert!(!d.r.out.contains("read-only:"), "{}", d.r.out);
    assert_eq!(log_of(&d.w.home), "");
}

/// The run on a read-only host: no write at all, and each one said.
fn holds(&(drive, sends, _, rc): &Case) {
    let d = drive(true);
    assert_eq!(d.wrote, [], "{} sent a write\n{}", d.what, d.r.out);
    assert_eq!(d.r.rc, rc, "{}: {}", d.what, d.r.out);
    for kind in sends {
        let line = format!("read-only: would send {kind:?}");
        assert!(
            d.r.out.contains(&line),
            "{} says {line:?}:\n{}",
            d.what,
            d.r.out
        );
        assert!(
            log_of(&d.w.home).contains(&line),
            "{} keeps {line:?}",
            d.what
        );
    }
}

#[test]
fn a_read_only_instance_sends_nothing_and_says_each_write_it_would_have_sent() {
    // Each run has a host of its own, so they run side by side; every
    // case is run before the first that failed is told.
    let failed = std::thread::scope(|s| {
        let runs: Vec<_> = CASES
            .iter()
            .flat_map(|case| [s.spawn(|| writes(case)), s.spawn(|| holds(case))])
            .collect();
        runs.into_iter().filter_map(|r| r.join().err()).count()
    });
    assert_eq!(failed, 0, "runs that failed, each told above");
}

#[test]
fn a_read_only_command_claims_no_write_it_did_not_make() {
    let lacks = |d: &Drive, claim: &str| {
        assert!(!d.r.out.contains(claim), "{}: {}", d.what, d.r.out);
    };
    let d = tidy(true);
    lacks(&d, "tidy #20: removed");
    assert!(d.r.out.contains("tidy #20: would remove"), "{}", d.r.out);
    lacks(&labels(true), "made the tehas labels");
    lacks(
        &stop(true),
        &format!("removed {}", label_of("State::Running")),
    );
    lacks(&plan_comment(true), "the comment on #7 failed");
    let d = plan_filing(true);
    let out = fs::read_to_string(d.w.t().join("out.json")).unwrap();
    assert!(
        out.contains("the plan was not filed: refused: this host is read-only"),
        "{out}"
    );
    assert!(!d.w.t().join("keep/filing").exists());
}

#[test]
fn a_notice_held_by_the_setting_is_said_once_and_written_when_it_goes_off() {
    let d = notice(true);
    let would = "read-only: would send EditChange";
    assert!(d
        .r
        .out
        .contains("the notice was not written: this host is read-only"));
    let r = preview::s_run(&d.w, "");
    assert!(!r.out.contains(would), "said once: {}", r.out);
    instance(
        &d.w,
        false,
        &["TEHAS_PREVIEWS=1", "TEHAS_DOMAIN=example.org"],
    );
    preview::s_run(&d.w, "");
    assert_eq!(
        kinds(&preview::s_world(&d.w)),
        [WriteKind::EditChange],
        "the notice is written once the setting is off"
    );
}
