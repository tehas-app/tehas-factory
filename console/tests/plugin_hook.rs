//! `tehas plugin hook` where it reaches no GitHub: the home's shim of the
//! host's program is the only road, and a home whose shim cannot be run is a
//! stop that names it (#3694, hard rule 2).

mod common;

use common::*;

#[test]
fn a_home_whose_shim_cannot_be_run_is_a_stop_that_names_it_exit_78() {
    // The feature's switch and the test build's word, so the hook gets past
    // the gates above its gh. World never installs a shim: the home's cannot
    // be run, and the stop must name the path rather than ask PATH.
    let w = World::new("plugin-hook-no-shim");
    w.instance(&[
        "TEHAS_GITHUB_APP_ID=1",
        "TEHAS_REPO=acme/widget",
        "TEHAS_PLUGIN=on",
    ]);
    w.set_env(&["TEHAS_TEST_FEATURES=plugins"]);
    let r = w.tehas("plugin", &["hook", "floorplan", "42"]);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "tehas plugin hook:");
    has(&r.out, "cannot be run");
    has(&r.out, &w.home.join("shim/gh").display().to_string());
}
