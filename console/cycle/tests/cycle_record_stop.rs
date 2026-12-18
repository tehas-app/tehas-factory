//! A cycle stopped at a limit or by a person: the time limit, the stall, the
//! signal, the caps it parks under, and the notes it reads. The cycles run on
//! the ports' fake provider served, with no gh on the PATH.

mod common;

use common::{has, World};
use std::fs;
use std::sync::Arc;
use tehas_adapter_api::serve::Served;
use tehas_ports::fake::{Clock, FakeSite, Faulty, World as FakeWorld};
use tehas_ports::{At, Mark, State};

/// Whether a note of the cycle's state is gone.
fn gone(w: &World, name: &str) -> bool {
    !w.state().join(name).exists()
}

fn now() -> i64 {
    tehas_core::time::now()
}

/// The cycles run with the served fake answering their calls, the recorder
/// of a denial standing where the gh on the PATH would be.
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
        .on_clock(Clock::new(At::new(tehas_core::time::now())))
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
fn a_runner_tehas_stopped_past_its_time_limit_is_reported_as_a_timeout_and_parked() {
    let mut w = World::new("rs-past");
    w.ended("interrupted", "develop", "", "");
    w.work(r#"echo 21600 >"$T_CYCLES/7.timed"; exit 2"#);
    let world = plain_world();
    let _served = serve(&mut w, &world);
    w.run7();
    let said = dump(&world);
    has(&said, "status `timeout`, last step `develop`");
    has(
        &said,
        "It ran past its time limit of 360 min at step `develop`",
    );
    has(&said, "State(NeedsPerson)");
    assert!(gone(&w, "7.timed"));
}

#[test]
fn a_name_that_is_not_one_a_comment_can_carry_is_cut_and_the_stop_is_still_said() {
    let mut w = World::new("rs-marker-noname");
    w.ended("interrupted", "develop", "", "");
    // A marker of one word: the cycle says the stop without a name rather
    // than saying none.
    w.fx("marker-line", &format!("{}\n", now()));
    w.work(r#"cat "$T/fx/marker-line" >"$T_CYCLES/7.stopped"; echo {} >"$TEHAS_HOME/logs/work-7-261011-120000.jsonl"; exit 2"#);
    let world = plain_world();
    let _served = serve(&mut w, &world);
    w.run7();
    let said = dump(&world);
    has(
        &said,
        "A person stopped it with `tehas stop` (name not recorded, at ",
    );
    assert!(gone(&w, "7.stopped"));
}
