//! The cost of a poll that starts nothing, on a host the size of a working
//! one: 500 old lock files, 50 shipped issues and 5 blocked ones. Two figures
//! are pinned: the poll makes no write to the site, and it starts fewer
//! processes than PROCS_MAX, counted by the PATH shims of procs_reset(). A
//! change that raises either has to change this test, which is the point of
//! it. The site answers from the ports' fake, served as the operator's site.

use crate::common;

use common::{root, served_world};
use std::fs;
use tehas_core::home::Home;
use tehas_core::testing::write_exe;
use tehas_ports::{Act, CloseReason, Mark, State};

/// The most processes one idle poll may start. The figure of #736 was 339,
/// and this ceiling sits a fifth above it. The poll runs the real
/// `tehasbot status` and `console tidy run`. On the served branch the site's
/// answers come over the socket, so the count holds the programs the poll
/// starts and nothing else. The ceiling stays where it is, so a poll that
/// pays a read or a process per lock file is refused: nothing here may grow
/// with what the host holds. A raise is the signal that a poll has grown.
const PROCS_MAX: usize = 405;

/// The bash of the tests' PATH.
fn bash() -> String {
    std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .map(|d| std::path::Path::new(d).join("bash"))
        .find(|p| p.is_file())
        .expect("bash on PATH")
        .to_string_lossy()
        .into_owned()
}

/// The site of a host that has been running: `shipped` closed issues the site
/// marks shipped, and `blocked` open issues the blocked mark holds. #7 is one
/// blocked issue more, and nothing is ready, so the poll starts nothing.
fn host(shipped: u64, blocked: u64) -> tehas_ports::fake::World {
    let mut world = tehas_ports::fake::World::new().named("acme/widget");
    for n in 1..=shipped {
        world = world.ticket(n, |t| {
            t.title(&format!("Shipped {n}"))
                .text("Done.")
                .mark(Mark::State(State::Shipped))
                .closed(CloseReason::Done)
        });
    }
    for n in std::iter::once(7).chain(100..100 + blocked) {
        world = world.ticket(n, |t| {
            t.title(&format!("Waiting {n}"))
                .text("Held by a blocker.")
                .mark(Mark::Act(Act::Block))
        });
    }
    world
}

/// One poll of that world as a host runs it: the real status and the real
/// tidy, which the other tests stand in for.
fn idle_poll(w: &common::World) -> common::Run {
    let bash = bash();
    let tidy = w.t().join("real-tidy");
    write_exe(
        &tidy,
        format!(
            "#!{bash}\nexec '{}' tidy run \"$@\"\n",
            w.console().display()
        ),
    )
    .unwrap();
    // `console epics`, which the real status starts for the dashboard's
    // panel (src/queue.rs), still reads the site through the host's gh: it
    // is not on the ports yet. The read has no answer on this branch, so it
    // must fail: the child gives up, leaves live/epics.json as it was, and
    // the status goes on (src/queue.rs, fn epics). It runs under a copy of
    // the denied tools without the gh in it, so that read lands on the
    // host's gh, which holds no token in the run's environment and refuses
    // before it calls GitHub. The denied recorder, which the run's teardown
    // demands stay empty, thus holds no line: the poll itself still runs
    // with the gh in it and would be recorded if it asked for one.
    let deny_status = w.t().join("deny-status");
    fs::create_dir_all(&deny_status).unwrap();
    for entry in fs::read_dir(w.t().join("deny")).unwrap() {
        let p = entry.unwrap().path();
        // The two-letter name in the deny directory is the GitHub tool,
        // the one this copy leaves out.
        if p.file_name().is_some_and(|n| n.len() != 2) {
            std::os::unix::fs::symlink(&p, deny_status.join(p.file_name().unwrap())).unwrap();
        }
    }
    let status = w.t().join("real-status");
    // The PATH keeps one $T/bin first: the counting shims find the host's
    // program by cutting the leading bin directory off the PATH, and a
    // second copy of it left further in would catch them looking for
    // themselves.
    let status_body = format!(
        "#!{bash}\nrest=\"$PATH\"\ncase \"$rest\" in \"$T/bin:\"*) rest=\"${{rest#\"$T/bin:\"}}\";; esac\n\
         case \"$rest\" in \"$T/deny:\"*) rest=\"${{rest#\"$T/deny:\"}}\";; esac\n\
         PATH=\"{bin}:{deny}:$rest\"\nexport PATH\n\
         TEHAS_CONSOLE='{console}' exec '{bot}' status\n",
        bin = w.t().join("bin").display(),
        deny = deny_status.display(),
        console = w.console().display(),
        bot = root().join("bin/tehasbot").display(),
    );
    write_exe(&status, status_body).unwrap();
    w.env("TEHAS_STATUS_CMD", &status.to_string_lossy());
    w.env("TEHAS_TIDY_CMD", &tidy.to_string_lossy());
    w.procs_reset();
    w.poll()
}

#[test]
fn an_idle_poll_of_a_full_host_starts_fewer_processes_than_the_ceiling() {
    let world = host(50, 5);
    let (w, served) = served_world(&world, "idle-cost", 1);
    fs::create_dir_all(w.cycles_dir()).unwrap();
    for n in 1000..1000 + 500 {
        fs::write(w.cycles_dir().join(format!("{n}.lock")), "").unwrap();
    }
    let _ = fs::remove_file(Home::new(&w.home).state(tehas_core::home::State::AdapterWrites));
    idle_poll(&w);
    let procs = w.procs();
    let list = w.procs_list();
    if std::env::var_os("TEHAS_TEST_PROCS").is_some() {
        eprintln!("processes: {procs}\n{:?}", &list[..list.len().min(20)]);
    }
    assert!(
        procs <= PROCS_MAX,
        "{procs} processes, over the ceiling of {PROCS_MAX}: {:?}",
        &list[..list.len().min(5)]
    );
    drop(served);
}
