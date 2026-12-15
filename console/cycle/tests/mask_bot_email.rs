//! The cycle hands the mask the host names with the person's git email
//! before the container starts. `tehas setup` writes a bot's identity as
//! `<id>+<slug>[bot]@users.noreply.github.com`: the bracket is part of the
//! address, and the cycle must not stop on it before its start.

use std::env;
use tehas_core::testdir::TestDir;

#[test]
fn the_cycle_mask_takes_the_setup_bot_email_and_still_masks_the_host() {
    let d = TestDir::new("mask-bot-email");
    let models = d.path().join("models.json");
    env::set_var("PI_ENSEMBLE_HOST_ALIASES", "models.lan");
    let bot = "42+dana[bot]@users.noreply.github.com";
    let names = tehas_core::mask::host_names(models.to_str().unwrap(), bot);
    tehas_core::mask::set_private(&names).expect("the bot email stops no cycle");
    let (out, _) = tehas_core::mask::mask_lines(&[format!("build on models.lan, commit by {bot}")]);
    assert_eq!(
        out,
        vec![format!("build on [private name], commit by {bot}")]
    );
}
