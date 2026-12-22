//! The counts a cycle reads from the files of its container, the memory kills
//! and the refused starts, and what it says of them. The cycle runs on the
//! ports' fake provider served, with no gh on the PATH.

mod common;

use common::{has, lacks, World};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_ports::fake::{Clock, FakeSite, Faulty, World as FakeWorld};
use tehas_ports::{At, Mark, State};

fn gone(p: &Path) -> bool {
    fs::symlink_metadata(p).is_err()
}

/// The cycle runs with the served fake answering its calls, the recorder of
/// a denial standing where the gh on the PATH would be.
fn serve(w: &mut World, world: &FakeWorld) -> Served {
    let site = Arc::new(Faulty::new(FakeSite::new(world)));
    let served = Served::temp(site).expect("the sockets bind");
    let (name, dir) = served.env();
    w.env(name, &dir.to_string_lossy());
    w.env(tehas_core::features::GH_STUB_VAR, "");
    w.env(tehas_core::features::TEST_VAR, "adapter");
    fs::create_dir_all(w.home.join("libexec")).unwrap();
    fs::write(w.home.join("libexec/tehas-adapter"), "").unwrap();
    let recorder =
        "#!/bin/sh\necho \"$*\" >>\"$T/denied\"\necho 'no stub stands in for it' >&2\nexit 97\n";
    tehas_core::testing::write_exe(w.t().join("bin/gh"), recorder).unwrap();
    served
}

/// #7 as the site holds it: running, its branch carrying no change of the bot.
fn plain_world() -> FakeWorld {
    FakeWorld::new()
        .on_clock(Clock::following(|| At::new(tehas_core::time::now())))
        .ticket(7, |t| {
            t.title("Install.sh checks the instance env")
                .mark(Mark::State(State::Running))
        })
}

/// What the report wrote to the site, all of it, one write per line.
fn dump(world: &FakeWorld) -> String {
    world
        .wrote()
        .into_iter()
        .map(|x| format!("{:?}", x.what))
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_count_file_that_is_a_link_is_not_read() {
    let mut w = World::new("rc-linkoom");
    w.fx("elsewhere", "4\n");
    w.work(r#"ln -s "$T/fx/elsewhere" "$T_CYCLES/7.oom""#);
    let world = plain_world();
    let _served = serve(&mut w, &world);
    w.run7();
    let said = dump(&world);
    has(&said, "Tehas cycle stopped");
    lacks(&said, "killed for memory");
    assert_eq!(
        fs::read_to_string(w.fx.join("elsewhere")).unwrap().trim(),
        "4"
    );
    assert!(gone(&w.state().join("7.oom")));
}

#[test]
fn the_refused_starts_are_read_as_digits_said_in_the_comment_and_the_log_and_the_file_is_removed() {
    let mut w = World::new("rc-forks");
    w.work(r#"echo 41 >"$T_CYCLES/7.forks""#);
    let (r, said) = w.run_on(&plain_world());
    has(&said, "Its container reached its limit of processes (`--pids-limit`, which follows `TEHAS_MAX_CYCLES` and `TEHAS_SLICE_CONTAINERS`) and 41 starts of a process were refused: what the cycle ran after that may not have run.");
    has(&r.out, "forks_refused=41");
    assert!(gone(&w.state().join("7.forks")));
}

#[test]
fn the_pids_limit_on_the_second_line_of_the_count_is_named_with_the_settings_it_follows() {
    let mut w = World::new("rc-pids");
    w.fx("forks", "21\n2048\n");
    w.work(r#"cp "$T/fx/forks" "$T_CYCLES/7.forks""#);
    let (r, said) = w.run_on(&plain_world());
    has(
        &said,
        "Its container reached its limit of 2048 processes (`--pids-limit`, which follows",
    );
    has(&r.out, "forks_refused=21");
}

#[test]
fn a_count_of_refused_starts_that_is_not_digits_or_is_a_link_counts_as_nothing() {
    for bad in ["many", "4; reboot", "-4", "04", ""] {
        let mut w = World::new("rc-badforks");
        w.fx("forks", &format!("{bad}\n"));
        w.work(r#"cp "$T/fx/forks" "$T_CYCLES/7.forks""#);
        let (r, said) = w.run_on(&plain_world());
        has(&said, "Tehas cycle stopped");
        lacks(&said, "limit of processes");
        lacks(&said, "reboot");
        has(&r.out, "forks_refused=0");
    }
    let mut w = World::new("rc-linkforks");
    w.fx("elsewhere", "4\n");
    w.work(r#"ln -s "$T/fx/elsewhere" "$T_CYCLES/7.forks""#);
    let (_, said) = w.run_on(&plain_world());
    has(&said, "Tehas cycle stopped");
    lacks(&said, "limit of processes");
    assert!(gone(&w.state().join("7.forks")));
}

#[test]
fn a_count_of_refused_starts_left_by_an_earlier_cycle_of_the_issue_is_not_this_cycles() {
    let mut w = World::new("rc-oldforks");
    fs::create_dir_all(w.state()).unwrap();
    fs::write(w.state().join("7.forks"), "6\n").unwrap();
    let (r, said) = w.run_on(&plain_world());
    has(&said, "Tehas cycle stopped");
    lacks(&said, "limit of processes");
    has(&r.out, "forks_refused=0");
}

#[test]
fn a_count_file_with_letters_counts_as_nothing() {
    for bad in [
        "three",
        "3 processes",
        "3; reboot",
        "`id`",
        "-3",
        "03",
        "12345678901234567890",
        "",
    ] {
        let mut w = World::new("rc-badoom");
        w.fx("oom", &format!("{bad}\n"));
        w.work(r#"echo "{}" >"$TEHAS_HOME/logs/work-7-261011-120000.jsonl"; cp "$T/fx/oom" "$T_CYCLES/7.oom"; exit 2"#);
        let (r, said) = w.run_on(&plain_world());
        has(&said, "Tehas cycle stopped");
        lacks(&said, "killed for memory");
        lacks(&said, "reboot");
        has(&r.out, "oom_kills=0");
        assert_eq!(
            w.row(&["cycle-show", "7"])["cycle"]["oom_kills"],
            0,
            "{bad}"
        );
        assert!(gone(&w.state().join("7.oom")));
    }
}

#[test]
fn the_appended_log_is_not_where_the_count_comes_from() {
    let mut w = World::new("rc-log");
    w.work(
        r#"echo "{}" >"$TEHAS_HOME/logs/work-7-261011-120000.jsonl"
echo "tehas work: 5 processes in this cycle's container were killed for memory"; exit 2"#,
    );
    let (_, said) = w.run_on(&plain_world());
    has(
        &fs::read_to_string(w.home.join("logs/dispatch-work-7.log")).unwrap(),
        "5 processes",
    );
    has(&said, "Tehas cycle stopped");
    lacks(&said, "killed for memory");
    assert_eq!(w.row(&["cycle-show", "7"])["cycle"]["oom_kills"], 0);
}

#[test]
fn a_count_left_by_an_earlier_cycle_of_the_issue_is_not_this_cycles() {
    let mut w = World::new("rc-oldoom");
    fs::create_dir_all(w.state()).unwrap();
    fs::write(w.state().join("7.oom"), "6\n").unwrap();
    let (r, said) = w.run_on(&plain_world());
    has(&said, "Tehas cycle stopped");
    lacks(&said, "killed for memory");
    has(&r.out, "oom_kills=0");
}
