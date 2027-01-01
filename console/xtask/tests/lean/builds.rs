//! What `tehas-lean lean-test` and `lean-roster` build, on a small workspace
//! of its own: never another tree's or an older text's build.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt as _};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime};
use tehas_core::testdir::TestDir;

const FILE: &str = "console/tests/says.rs";
const MARK: &str = "console/target/lean-test.mark";

fn write(root: &Path, file: &str, text: &str) {
    let at = root.join(file);
    fs::create_dir_all(at.parent().unwrap()).unwrap();
    fs::write(at, text).unwrap();
}

/// A checkout at `head` whose one test passes when `says()` is "right".
fn workspace(name: &str, says: &str) -> TestDir {
    let d = TestDir::new(&format!("lean-builds-{name}"));
    for (file, text) in [
        (
            "head/console/Cargo.toml",
            "[package]\nname = \"small\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
        ),
        (
            "head/console/Cargo.lock",
            "version = 4\n\n[[package]]\nname = \"small\"\nversion = \"0.1.0\"\n",
        ),
        ("head/.gitignore", "target\n"),
        ("head/console/src/lib.rs", &lib(says)),
        (&format!("head/{FILE}"), &test("right")),
    ] {
        write(&d, file, text);
    }
    d
}

fn lib(says: &str) -> String {
    format!("pub fn says() -> &'static str {{\n    \"{says}\"\n}}\n")
}

fn test(wants: &str) -> String {
    format!("#[test]\nfn it_says() {{\n    assert_eq!(small::says(), \"{wants}\");\n}}\n")
}

/// `tehas-lean <command> --root <root>`, with no target folder given.
fn lean(root: &Path, command: &str) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_tehas-lean"));
    c.args([command, "--root"])
        .arg(root)
        .env_remove("CARGO_TARGET_DIR");
    c
}

fn ran(c: &mut Command) -> (Option<i32>, String) {
    let out = c.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout) + String::from_utf8_lossy(&out.stderr);
    (out.status.code(), said.into_owned())
}

fn roster(root: &Path) -> Command {
    let mut c = lean(root, "lean-roster");
    c.arg("--report").arg(root.join("report.xml"));
    c
}

/// Lean runs the roster at the head, at the base in a linked worktree, and at
/// the head again after a mend: its statuses, for a head and a base that say
/// `head` and `base`. The head is not changed between its two runs.
fn head_base_head(name: &str, head: &str, base: &str, shared: bool) -> [Option<i32>; 3] {
    let d = workspace(name, base);
    let at = d.join("head");
    let git = |args: &[&str]| {
        let mut c = tehas_core::testing::git();
        c.args(["-c", "user.name=t", "-c", "user.email=t@example.com"]);
        assert_eq!(ran(c.args(args).current_dir(&at)).0, Some(0), "{args:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "base"]);
    write(&at, "console/src/lib.rs", &lib(head));
    let run = |root: &Path| {
        let mut c = roster(root);
        if shared {
            c.env("CARGO_TARGET_DIR", d.join("shared"));
        }
        ran(&mut c).0
    };
    let first = run(&at);
    git(&["worktree", "add", "-q", "--detach", "../base", "HEAD"]);
    [first, run(&d.join("base")), run(&at)]
}

#[test]
fn a_green_head_stays_green_after_the_run_of_a_red_base() {
    for shared in [false, true] {
        let got = head_base_head("green", "right", "wrong", shared);
        assert_eq!(got, [Some(0), Some(1), Some(0)], "shared: {shared}");
    }
}

#[test]
fn a_red_head_stays_red_after_the_run_of_a_green_base() {
    for shared in [false, true] {
        let got = head_base_head("red", "wrong", "right", shared);
        assert_eq!(got, [Some(1), Some(0), Some(1)], "shared: {shared}");
    }
}

/// The same of a file that tests share, whose readers `lean-test` runs.
#[test]
fn a_shared_file_put_back_with_its_old_time_is_the_one_that_is_read() {
    const SHARED: &str = "console/tests/common/mod.rs";
    let reads = "mod common;\n#[test]\nfn it_says() {\n    \
                 assert_eq!(small::says(), common::WANTS);\n}\n";
    let wants = |w: &str| format!("pub const WANTS: &str = \"{w}\";\n");
    let d = workspace("shared", "right");
    let at = d.join("head");
    write(&at, FILE, reads);
    write(&at, SHARED, &wants("right"));
    let time = fs::metadata(at.join(SHARED)).unwrap().modified().unwrap();
    assert_eq!(ran(&mut roster(&at)).0, Some(0), "before");
    write(&at, SHARED, &wants("wrong"));
    let (code, said) = ran(lean(&at, "lean-test").arg(SHARED));
    assert_eq!(code, Some(1), "{said}");
    write(&at, SHARED, &wants("right"));
    let file = fs::File::options().append(true).open(at.join(SHARED));
    file.unwrap().set_modified(time).unwrap();
    assert_eq!(ran(&mut roster(&at)).0, Some(0), "put back");
}

/// Lean writes the base's text of an edited test, runs `lean-test` on it, and
/// puts the head's text back with the time the file had.
#[test]
fn a_test_put_back_with_its_old_time_is_the_one_that_runs() {
    for (name, head, older, want) in [
        ("back-green", "right", "wrong", 0),
        ("back-red", "wrong", "right", 1),
    ] {
        let d = workspace(name, "right");
        let at = d.join("head");
        write(&at, FILE, &test(head));
        let time = fs::metadata(at.join(FILE)).unwrap().modified().unwrap();
        assert_eq!(ran(&mut roster(&at)).0, Some(want), "{name}: before");
        write(&at, FILE, &test(older));
        let (code, _) = ran(lean(&at, "lean-test").arg(FILE));
        assert_eq!(code == Some(0), want != 0, "{name}: the older text");
        assert!(!at.join(MARK).exists(), "{name}: cleared at its end");
        write(&at, FILE, &test(head));
        let file = fs::File::options().append(true).open(at.join(FILE));
        file.unwrap().set_modified(time).unwrap();
        // A plain cargo, as in scripts/verify.sh, which reads no mark.
        let mut cargo = Command::new("cargo");
        cargo.args(["test", "--locked", "--offline", "--test", "says"]);
        cargo.current_dir(at.join("console"));
        cargo.env("CARGO_TARGET_DIR", at.join("console/target"));
        assert_eq!(ran(&mut cargo).0 == Some(0), want == 0, "{name}: put back");
        assert_eq!(ran(&mut roster(&at)).0, Some(want), "{name}: put back");
    }
}

/// Kills `c` once `sign` is there, as lean does: with its process group.
fn kill_at(c: &mut Command, sign: &Path) {
    use std::os::unix::process::CommandExt as _;
    // Its verdicts are none of this program's.
    let c = c.process_group(0).stdout(Stdio::null());
    let mut c = c.spawn().unwrap();
    let begun = Instant::now();
    while !sign.exists() && begun.elapsed() < Duration::from_secs(60) {
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut kill = Command::new("kill");
    let gone = ran(kill.args(["-KILL", "--", &format!("-{}", c.id())])).0;
    c.wait().unwrap();
    assert!(sign.exists() && gone == Some(0), "it did not come so far");
}

/// The head's text, with the time the file had.
fn put_back(at: &Path, time: SystemTime) {
    write(at, FILE, &test("right"));
    let file = fs::File::options().append(true).open(at.join(FILE));
    file.unwrap().set_modified(time).unwrap();
}

#[test]
fn a_test_killed_while_it_runs_and_put_back_is_built_again() {
    let d = workspace("runs", "right");
    let at = d.join("head");
    let time = fs::metadata(at.join(FILE)).unwrap().modified().unwrap();
    assert_eq!(ran(&mut roster(&at)).0, Some(0), "before");
    let sign = at.join("sign");
    let hangs = format!(
        "#[test]\nfn it_hangs() {{\n    std::fs::write({sign:?}, \"\").unwrap();\n    \
         std::thread::sleep(std::time::Duration::from_secs(30));\n    panic!();\n}}\n"
    );
    write(&at, FILE, &hangs);
    kill_at(lean(&at, "lean-test").arg(FILE), &sign);
    put_back(&at, time);
    assert!(at.join(MARK).exists());
    assert_eq!(ran(&mut roster(&at)).0, Some(0));
    assert!(!at.join(MARK).exists());
}

/// Killed once cargo has the older text's program and before `lean-test` knows
/// its name: the mark names the package alone.
#[test]
fn a_test_killed_at_its_build_and_put_back_is_built_again() {
    let d = workspace("build", "right");
    let at = d.join("head");
    let time = fs::metadata(at.join(FILE)).unwrap().modified().unwrap();
    assert_eq!(ran(&mut roster(&at)).0, Some(0), "before");
    write(&at, FILE, &test("wrong"));
    // The real cargo builds, and then does not end.
    let cargo =
        "#!/bin/sh\ncase \"$*\" in\n*--no-run*) 'REAL' \"$@\"; : >'SIGN'; exec sleep 60 ;;\n\
                 esac\nexec 'REAL' \"$@\"\n";
    let real = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let sign = at.join("sign");
    let cargo = cargo.replace("SIGN", &sign.display().to_string());
    write(&at, "bin/cargo", &cargo.replace("REAL", &real));
    fs::set_permissions(at.join("bin/cargo"), fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    let mut one = lean(&at, "lean-test");
    one.arg(FILE);
    one.env("PATH", format!("{}/bin:{path}", at.display()));
    kill_at(&mut one, &sign);
    let mark = fs::read_to_string(at.join(MARK)).unwrap();
    assert_eq!(mark, "package small\n");
    put_back(&at, time);
    assert_eq!(ran(&mut roster(&at)).0, Some(0));
    assert!(!at.join(MARK).exists());
}

/// A mark removes a program by its absolute path in the target folder, and
/// nothing else that it may say.
#[test]
fn a_mark_removes_a_program_of_the_target_folder_and_nothing_else() {
    let d = workspace("says", "right");
    let at = d.join("head");
    let target = at.join("console/target");
    let own = target.join("own");
    write(&target, "own", "");
    symlink(d.join("outside"), target.join("link")).unwrap();
    write(&at, MARK, &format!("program {}\n", own.display()));
    assert_eq!(ran(roster(&at).current_dir(&at)).0, Some(0));
    assert!(!own.exists() && !at.join(MARK).exists(), "the right mark");

    let kept = [
        d.join("outside/v"),
        d.join("outside/in/v"),
        at.join("v"),
        at.join("console/src/v"),
        own.clone(),
    ];
    let (up, link) = (target.join("../../../outside/v"), target.join("link"));
    let mut wrong = Vec::new();
    for line in [
        "program v".to_string(),
        "program ./v".into(),
        "program console/src/v".into(),
        "program console/target/own".into(),
        format!("program {}", at.join("console/src/v").display()),
        format!("program {}", d.join("outside/v").display()),
        format!("program {}", up.display()),
        format!("program {}", link.join("v").display()),
        format!("program {}", link.join("in/v").display()),
        format!("program {}", link.join("gone/v").display()),
        "program ".into(),
        String::new(),
        "v".into(),
        format!("file {}", own.display()),
        "package ".into(),
        "package gone".into(),
        "package --workspace".into(),
        "package small --workspace".into(),
        // Which cargo clean takes for the package.
        "package small@0.1.0".into(),
        // A right line does nothing beside a wrong one.
        format!("program {}\nv", own.display()),
    ] {
        for command in ["lean-test", "lean-roster"] {
            for k in &kept {
                fs::create_dir_all(k.parent().unwrap()).unwrap();
                fs::write(k, "").unwrap();
            }
            let text = format!("{line}\n");
            write(&at, MARK, &text);
            let (code, said) = match command {
                "lean-test" => ran(lean(&at, command).arg(FILE).current_dir(&at)),
                _ => ran(roster(&at).current_dir(&at)),
            };
            let gone: Vec<_> = kept.iter().filter(|k| !k.exists()).collect();
            let stays = fs::read_to_string(at.join(MARK)).is_ok_and(|t| t == text);
            if !gone.is_empty() || code != Some(2) || !said.contains(MARK) || !stays {
                wrong.push(format!("{command} {line:?}: {code:?}, gone {gone:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The run that lean killed may have been of the only test of its package.
#[test]
fn a_mark_names_a_package_that_has_no_test_left() {
    let d = workspace("last", "right");
    let at = d.join("head");
    fs::remove_file(at.join(FILE)).unwrap();
    write(&at, MARK, "package small\n");
    let (code, said) = ran(&mut roster(&at));
    assert!(!at.join(MARK).exists(), "{code:?} {said}");
}

#[test]
fn no_file_of_the_mark_is_written_through_a_link() {
    let d = workspace("through", "right");
    let at = d.join("head");
    fs::create_dir_all(at.join("console/target")).unwrap();
    for name in ["lean-test.mark.new", "lean.lock"] {
        write(&d, name, "kept");
        symlink(d.join(name), at.join("console/target").join(name)).unwrap();
    }
    let (code, said) = ran(lean(&at, "lean-test").arg(FILE));
    assert_eq!(code, Some(0), "{said}");
    for name in ["lean-test.mark.new", "lean.lock"] {
        assert_eq!(fs::read_to_string(d.join(name)).unwrap(), "kept", "{name}");
    }
}

#[test]
fn a_mark_that_cannot_be_cleared_stops_both_commands() {
    let d = workspace("stuck", "right");
    let at = d.join("head");
    // A folder is no program: it cannot be removed as one.
    let stuck = at.join("console/target/stuck");
    write(&stuck, "in/it", "");
    for line in [
        &*format!("program {}", stuck.display()),
        "package gone",
        "?",
    ] {
        write(&at, MARK, &format!("{line}\n"));
        write(&at, "report.xml", "of a run before");
        for c in [lean(&at, "lean-test").arg(FILE), &mut roster(&at)] {
            let (code, said) = ran(c);
            assert_eq!(code, Some(2), "{line}: {said}");
            assert!(said.contains("could not run"), "{said}");
            assert!(said.contains(MARK), "a person can delete it: {said}");
            assert!(!said.contains("says.rs"), "{said}");
            assert!(at.join(MARK).exists());
        }
        // No report, so no verdict.
        assert!(!at.join("report.xml").exists(), "{line}");
    }
}

/// Each clears and marks the folder the other builds in.
#[test]
fn two_lean_commands_in_one_checkout_run_one_after_the_other() {
    let d = workspace("two", "right");
    let at = d.join("head");
    let (busy, met) = (at.join("busy"), at.join("met"));
    let alone = format!(
        "#[test]\nfn it_is_alone() {{\n    \
         if std::fs::File::create_new({busy:?}).is_err() {{\n        \
         std::fs::write({met:?}, \"\").unwrap();\n    }}\n    \
         std::thread::sleep(std::time::Duration::from_millis(700));\n    \
         let _ = std::fs::remove_file({busy:?});\n}}\n"
    );
    write(&at, FILE, &alone);
    let start = || {
        let mut c = lean(&at, "lean-test");
        c.arg(FILE).stdout(Stdio::null()).spawn().unwrap()
    };
    let (first, second) = (start(), start());
    let (code, said) = ran(&mut roster(&at));
    assert_eq!(code, Some(0), "{said}");
    for mut one in [first, second] {
        assert_eq!(one.wait().unwrap().code(), Some(0));
    }
    assert!(!met.exists(), "two ran at once");
}

/// Cargo makes the test's program although a command of the package does not
/// compile, and then runs nothing.
#[test]
fn a_test_of_a_package_that_does_not_build_and_put_back_is_built_again() {
    const COMMAND: &str = "console/src/main.rs";
    let d = workspace("command", "right");
    let at = d.join("head");
    write(&at, COMMAND, "fn main() {}\n");
    let time = fs::metadata(at.join(FILE)).unwrap().modified().unwrap();
    assert_eq!(ran(&mut roster(&at)).0, Some(0), "before");
    write(&at, COMMAND, "fn main() { no_such_name }\n");
    write(&at, FILE, &test("wrong"));
    let (code, said) = ran(lean(&at, "lean-test").arg(FILE));
    assert_eq!(code, Some(101), "{said}");
    write(&at, COMMAND, "fn main() {}\n");
    put_back(&at, time);
    assert_eq!(ran(&mut roster(&at)).0, Some(0), "put back");
}

/// `CARGO_TARGET_DIR` may name one folder for the head and the base.
#[test]
fn the_scripts_build_in_the_checkout_they_are_given() {
    let d = TestDir::new("lean-builds-scripts");
    let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../scripts");
    for script in ["lean-test.sh", "lean-roster.sh", "target-ref.sh"] {
        let text = fs::read_to_string(real.join(script)).unwrap();
        write(&d, &format!("head/scripts/{script}"), &text);
    }
    write(&d, "base/keep", "");
    write(&d, "bin/cargo", "#!/bin/sh\necho \"$CARGO_TARGET_DIR\"\n");
    let mode = fs::Permissions::from_mode(0o755);
    fs::set_permissions(d.join("bin/cargo"), mode.clone()).unwrap();
    fs::set_permissions(d.join("head/scripts/target-ref.sh"), mode).unwrap();
    let path = std::env::var("PATH").unwrap_or_default();
    let path = format!("{}/bin:{path}", d.display());
    let base = d.join("base").display().to_string();
    for (script, args, tree) in [
        ("lean-test.sh", vec![FILE], "head"),
        ("lean-roster.sh", vec![&*base, "report.xml"], "base"),
    ] {
        let mut c = Command::new("bash");
        c.arg(d.join("head/scripts").join(script)).args(args);
        c.env("PATH", &path).env("CARGO_TARGET_DIR", "/one/for/all");
        let want = d.join(tree).join("console/target").display().to_string();
        assert_eq!(ran(&mut c), (Some(0), want + "\n"), "{script}");
    }
}
