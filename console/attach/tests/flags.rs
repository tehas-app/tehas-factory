use std::process::Command;

#[test]
fn bad_flags_make_the_program_exit_64() {
    for (args, expected) in [
        (
            &["said", "--unknown"][..],
            "attach: usage: said does not know --unknown\n",
        ),
        (
            &["said", "--reads", "all", "--unknown"][..],
            "attach: usage: said does not know --unknown\n",
        ),
        (
            &["said", "--reads"][..],
            "attach: usage: --reads needs a value\n",
        ),
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_attach"))
            .args(args)
            .output()
            .expect("attach runs");
        assert_eq!(out.status.code(), Some(64), "{args:?}");
        assert!(
            String::from_utf8_lossy(&out.stderr).starts_with(expected),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
