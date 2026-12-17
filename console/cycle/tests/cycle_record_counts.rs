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
