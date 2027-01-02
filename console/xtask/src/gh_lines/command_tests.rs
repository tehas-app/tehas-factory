//! `xtask gh-lines` over a made-up pi-rukas and the real table, with a
//! stand-in for tehas-forge: what stops, what is named, and that nothing it
//! cannot measure passes. The stand-in asks no socket. A cycle runs these tests
//! where a true one is, so the command is told a place of the test's own.

use std::path::{Path, PathBuf};

use super::told;
use tehas_core::testdir::TestDir;
use tehas_core::testing::write_exe;

const FACE: &str = "#!/bin/sh\n\
    case \"$*\" in\n\
    --version) echo 'gh version 1 (tehas-forge x)' ;;\n\
    no-line | *newField*) exit 64 ;;\n\
    *) exit 10 ;;\n\
    esac\n";

struct Rukas {
    dir: TestDir,
    face: PathBuf,
}

impl Rukas {
    /// A pi-rukas of one commit with this file.
    fn new(name: &str, path: &str, text: &str) -> Rukas {
        let dir = TestDir::new(&format!("xtask-gh-lines-{name}"));
        let face = dir.join("forge");
        let rukas = Rukas { dir, face };
        let file = rukas.dir.join("clone").join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
        rukas.git(&["init", "-q"]);
        rukas.git(&["add", "."]);
        rukas.git(&["commit", "-q", "-m", "a"]);
        write_exe(rukas.face(), FACE).unwrap();
        rukas
    }

    /// The same with one file of the extension.
    fn of(name: &str, text: &str) -> Rukas {
        Rukas::new(name, "extension/src/a.ts", text)
    }

    fn face(&self) -> &Path {
        &self.face
    }

    fn git(&self, args: &[&str]) -> String {
        let out = tehas_core::testing::git()
            .arg("-C")
            .arg(self.dir.join("clone"))
            .args(["-c", "user.name=t", "-c", "user.email=t@t.invalid"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    fn lines(&self, commit: &str, unknown: &str) -> (i32, String) {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
        let clone = self.dir.join("clone").display().to_string();
        let face = self.face().display().to_string();
        let line = ["--root", root, "--source", &clone, "--commit", commit];
        let line = [&line[..], &["--face", &face, "--unknown", unknown]].concat();
        let told = told(&line, &self.dir.join("forge.sock"));
        (told.code.into(), told.out + &told.err)
    }

    fn head(&self, unknown: &str) -> (i32, String) {
        self.lines(&self.git(&["rev-parse", "HEAD"]), unknown)
    }
}

const KNOWN: &str = "const a = `gh issue view ${n} --json title`;\n";

#[test]
fn a_line_that_is_not_known_stops_or_is_named_with_its_place() {
    let known = Rukas::of("known", KNOWN);
    let (code, said) = known.head("stop");
    assert_eq!(code, 0, "{said}");
    assert!(said.contains(": 1 places of a known line, 0 of"), "{said}");
    // A row that no place has is named and stops nothing.
    assert!(said.contains("\n  pr-merge\n"), "{said}");

    for (name, line, place) in [
        // Every way a line is written: a template, the words of a call, and
        // one that a prompt teaches; then a new field and a new flag.
        (
            "api",
            "f(`gh api ${q(`${repo}/rules`)}`);",
            "a.ts:3: gh api {} (no",
        ),
        (
            "argv",
            "run(\"gh\", {\n  argv: [\"pr\", \"close\", String(n)],\n});",
            "a.ts:4: gh pr close {} (no",
        ),
        (
            "list",
            "run(\"gh\", [\"cache\", \"list\", \"--limit\", n]);",
            "a.ts:3: gh cache list --limit {} (no",
        ),
        (
            "prompt",
            "p(`one\n2. \\`gh run rerun <run> --failed\\` then wait`);",
            "a.ts:4: gh run rerun {} --failed (no",
        ),
        // The words of a call are never prose, however plain they are.
        (
            "bare",
            "run(\"gh\", { argv: [\"api\", \"user\"] });",
            "a.ts:3: gh api user (no",
        ),
        (
            "plain",
            "run(\"gh\", [\"workflow\", \"run\", \"deploy\"]);",
            "a.ts:3: gh workflow run deploy (no",
        ),
        // Nor is what stands in a call taken for a part from elsewhere.
        (
            "word",
            "run(\"gh\", [\"repo\", \"view\", name, \"--json\", \"url\"]);",
            "a.ts:3: gh repo view {} --json url (no",
        ),
        (
            "spread",
            "run(\"gh\", [\"pr\", ...rest, \"--web\"]);",
            "a.ts:3: gh pr {} --web (no",
        ),
        (
            "name",
            "f(`gh workflow run deploy --ref main`);",
            "a.ts:3: gh workflow run deploy --ref main (no",
        ),
        (
            "field",
            "f(`gh issue view ${n} --json newField`);",
            "a.ts:3: gh issue view {} --json newField (tehas-forge refuses",
        ),
        (
            "flag",
            "f(`gh pr diff ${n} --name-only`);",
            "a.ts:3: gh pr diff {} --name-only (no",
        ),
    ] {
        let new = Rukas::of(name, &format!("{KNOWN}// gh api x\n{line}\n"));
        let (code, said) = new.head("stop");
        assert_eq!(code, 1, "{name}: {said}");
        assert!(said.contains(&format!("  extension/src/{place}")), "{said}");
        assert!(said.contains(", 1 of one that is not known"), "{said}");
        assert_eq!(new.head("name"), (0, said));
    }
}

#[test]
fn what_cannot_be_measured_is_no_pass_for_a_beta_either() {
    let stopped = |(code, said): (i32, String), why: &str| {
        assert_eq!(code, 1, "{said}");
        assert!(
            said.starts_with("gh-lines: not measured, and that is no pass: "),
            "{said}"
        );
        assert!(said.contains(why), "{said}");
    };
    let known = Rukas::of("gone", KNOWN);
    stopped(
        known.lines(&"d".repeat(40), "name"),
        "there is no commit dddd",
    );
    stopped(known.lines("", "name"), "there is no commit  of");
    let moved = Rukas::new("moved", "src/a.ts", KNOWN);
    stopped(moved.head("name"), "has no program in extension/src");
    // Nothing found is a count that says nothing, not a pi-rukas without a line.
    let none = Rukas::of("none", "const a = forge.view(n); // gh issue view 5\n");
    stopped(none.head("name"), "no gh line of the table is found");
    for (name, text) in [
        ("quote", "const a = 'gh issue view\n5';\n"),
        ("brace", "function f() { g(\"gh --version\");\n"),
        ("template", "const a = `gh --version ${n`;\n"),
    ] {
        let odd = Rukas::of(name, &format!("{KNOWN}{text}"));
        stopped(odd.head("name"), "extension/src/a.ts:");
    }
    write_exe(known.face(), "#!/bin/sh\necho 'gh version 2.107.0'\n").unwrap();
    stopped(known.head("name"), "is not tehas-forge");
    std::fs::remove_file(known.face()).unwrap();
    stopped(known.head("name"), "No such file");
}

/// Where the socket is, a true tehas-forge would do what it is asked.
#[test]
fn nothing_is_measured_beside_a_socket_that_would_hear_it() {
    let known = Rukas::of("socket", KNOWN);
    let socket = known.dir.join("forge.sock");
    std::fs::write(&socket, "").unwrap();
    let (code, said) = known.head("name");
    let why = format!("{} is here, and a line would be made", socket.display());
    let want = format!("gh-lines: not measured, and that is no pass: {why}");
    assert_eq!((code, said), (1, want));
}

#[test]
fn what_is_no_line_is_named_and_stops_nothing() {
    let text = "say(\"gh pr view failed: no\");\nsay(\"use `gh issue create` there\");\n\
                if (word === \"gh\") go(/gh \"/);\nf(`gh issue list${state} ${page} --json title`);\n";
    let (code, said) = Rukas::of("prose", text).head("stop");
    assert_eq!(code, 0, "{said}");
    for named in [
        "are not read: 1\n  extension/src/a.ts:4: gh issue list{} {} --json title",
        "not read as a line: 2\n  extension/src/a.ts:1: gh pr view failed: no\n  extension/src/a.ts:2: gh issue create\n",
        "not seen to be run: 1\n  extension/src/a.ts:3",
    ] {
        assert!(said.contains(named), "{named}\n{said}");
    }
}

#[test]
fn a_line_left_out_is_named_and_so_is_an_entry_that_no_place_has() {
    let text = format!("{KNOWN}say(`gh issue reopen ${{n}}`);\n");
    let at = |file: &str| Rukas::new("left", &format!("extension/src/{file}"), &text).head("stop");
    let (code, said) = at("work-queue-cap.ts");
    assert_eq!(code, 0, "{said}");
    let place = "work-queue-cap.ts:2: gh issue reopen {} (told to a person)\n";
    assert!(said.contains(place), "{said}");
    let idle = |said: &str, file: &str| {
        let (_, idle) = said
            .split_once("\nan entry of LEFT_OUT that no place has: ")
            .unwrap();
        idle.contains(&format!("  extension/src/{file}: gh issue reopen {{}}\n"))
    };
    assert!(!idle(&said, "work-queue-cap.ts"), "{said}");
    assert!(idle(&said, "work-driver-lifecycle.ts"), "{said}");
    // The same line in a file that no person has read it in.
    let (code, said) = at("a.ts");
    assert_eq!(code, 1, "{said}");
    assert!(idle(&said, "work-queue-cap.ts"), "{said}");
}

/// `gh api {}` names no path, so its entry stands for the places that were read.
#[test]
fn one_more_place_of_a_line_that_names_nothing_is_not_known() {
    let of = |places: usize| {
        let text = KNOWN.to_string() + &"run(\"gh\", [\"api\", path]);\n".repeat(places);
        Rukas::new("held", "extension/src/lean/ci-deps.ts", &text).head("stop")
    };
    let (code, said) = of(2);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("a person has read them: 2\n"), "{said}");
    let (code, said) = of(3);
    assert_eq!(code, 1, "{said}");
    let more = "ci-deps.ts:4: gh api {} (a person has read 2 places of it";
    assert!(said.contains(more), "{said}");
}

#[test]
fn an_argument_it_does_not_know_is_a_usage_error() {
    let mut known = Rukas::of("usage", KNOWN);
    assert_eq!(known.head("maybe").0, 64);
    // A bare name would be looked up in PATH.
    known.face = PathBuf::from("true");
    let (code, said) = known.head("stop");
    assert_eq!(code, 64, "{said}");
    assert!(said.contains("a path with a / in it"), "{said}");
}
