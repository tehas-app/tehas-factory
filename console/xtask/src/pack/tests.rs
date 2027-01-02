//! The pack over scratch trees with stub programs: the arguments, the tree's
//! checks, the ELF check, the pins and what is written. test/pack_release_test.sh
//! runs the script on the real checkout.

use super::*;
use std::collections::BTreeSet;
use std::os::unix::fs::PermissionsExt;
use tehas_core::testdir::TestDir;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|a| a.to_string()).collect()
}

fn run_args(v: &[&str]) -> Args {
    match parse(&s(v)).unwrap() {
        Parsed::Run(a) => *a,
        Parsed::Help => panic!("help"),
    }
}

/// A program of one e_machine and one line of text.
fn program(path: &Path, machine: [u8; 2], text: &str) {
    let mut b = b"\x7fELF".to_vec();
    b.extend([0u8; 14]);
    b.extend(machine);
    b.extend(format!("\n{text}\n").as_bytes());
    fs::write(path, b).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

const X86: [u8; 2] = [0x3e, 0];
const ARM: [u8; 2] = [0xb7, 0];
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

struct Tree {
    dir: TestDir,
}

impl Tree {
    /// The smallest tehas tree the pack takes, a stub console beside it.
    fn new() -> Tree {
        let dir = TestDir::new("xtask-pack");
        let t = Tree { dir };
        for f in [
            "tree/install.sh",
            "tree/bootstrap.sh",
            "tree/CHANGELOG.md",
            "tree/bin/tehas",
            "tree/lib/config.sh",
            "tree/libexec/setup",
            "tree/instances/example/settings.env",
        ] {
            t.file(f, "x\n");
        }
        t.file(
            "tree/host/versions.env",
            "A=1\nPI_RUKAS_FOLLOW=release\nB=2\n",
        );
        // api/ travels; what [without] names does not, in either package.
        t.file("tree/api/settings-rules.json", "rules\n");
        t.file("tree/api/fixtures/manifest/one.json", "fixture\n");
        t.file(
            "tree/lib/release.list",
            "# the list\n\n[dirs]\nbin\nlibexec\nlib\nhost\n\n[plain]\ninstall.sh\nbootstrap.sh\nCHANGELOG.md\n\n[extra]\ninstances/example\napi\n\n[without]\napi/fixtures\n",
        );
        program(&t.path("console"), X86, "the console");
        t
    }

    fn path(&self, p: &str) -> PathBuf {
        self.dir.join(p)
    }

    fn file(&self, p: &str, text: &str) {
        let p = self.path(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }

    fn root(&self) -> String {
        self.path("tree").display().to_string()
    }

    /// A pack of v9.9.9 into out/, with the stub console and `more`.
    fn pack(&self, more: &[&str]) -> Result<Packed, Fail> {
        self.pack_with_tag("v9.9.9", more)
    }

    /// A pack of `tag` into out/, with the stub console and `more`.
    fn pack_with_tag(&self, tag: &str, more: &[&str]) -> Result<Packed, Fail> {
        let out = self.path("out").display().to_string();
        let console = self.path("console").display().to_string();
        let mut v = vec![tag, out.as_str(), "--console", console.as_str()];
        v.extend(more);
        pack(&run_args(&v), Some(&self.root()), self.dir.path())
    }

    /// The files of the tarball, as tar lists them.
    fn listing(&self, tarball: &str) -> Vec<String> {
        let out = Command::new("tar")
            .args(["-tzf", tarball])
            .output()
            .unwrap();
        let mut v: Vec<String> = String::from_utf8(out.stdout)
            .unwrap()
            .lines()
            .map(str::to_string)
            .collect();
        v.sort();
        v
    }

    /// One file of a package, read by its path below whichever top the
    /// tarball's own name carries.
    fn unpacked(&self, tarball: &str, file: &str) -> String {
        let base = tarball.rsplit('/').next().unwrap_or(tarball);
        let top = base.split_once("-linux-").map_or(base, |(t, _)| t);
        let out = Command::new("tar")
            .args(["-xzOf", tarball, &format!("{top}/{file}")])
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
}

fn code(r: Result<Packed, Fail>) -> (u8, String) {
    let f = r.unwrap_err();
    (f.code, f.msg)
}

#[test]
fn parse_reads_the_arguments_in_order() {
    let a = run_args(&[
        "v1.2.3",
        "dist",
        "--console",
        "c",
        "--mcp",
        "m",
        "--cycle",
        "y",
        "--plugin-gate",
        "k",
        "--arch",
        "aarch64",
        "--front",
        "f",
        "--engine",
        "e",
        "--engine-wit",
        "w",
    ]);
    assert_eq!(a.tag, "v1.2.3");
    assert_eq!((a.front.as_str(), a.engine.as_str()), ("f", "e"));
    assert_eq!(a.engine_wit, "w");
    assert_eq!(a.out_dir, "dist");
    assert_eq!(a.console, "c");
    assert_eq!(a.arch, "aarch64");
    assert_eq!(a.programs[1], "m");
    assert_eq!(a.programs[6], "y");
    assert_eq!(a.programs[7], "k");
    assert!(a.programs[0].is_empty());
    assert!(a.programs[2].is_empty());
    assert!(a.programs[5].is_empty());
    assert_eq!(run_args(&[]).arch, "x86_64");
}

#[test]
fn parse_names_the_first_bad_argument() {
    let e = |v: &[&str]| parse(&s(v)).unwrap_err();
    assert_eq!(e(&["--console"]).msg, "--console needs a path");
    assert_eq!(e(&["--store"]).msg, "--store needs a path");
    assert_eq!(e(&["--arch"]).msg, "--arch needs x86_64 or aarch64");
    assert_eq!(e(&["--rukas-digest"]).msg, "--rukas-digest needs a digest");
    assert_eq!(e(&["--engine-wit"]).msg, "--engine-wit needs a path");
    assert_eq!(e(&["--consolex", "y"]).msg, "unknown argument: --consolex");
    // The 1.x plugin runner's program is gone, and so is its option (#3312).
    assert_eq!(e(&["--plugin", "k"]).msg, "unknown argument: --plugin");
    assert_eq!(e(&["a", "b", "c"]).msg, "too many arguments: c");
    assert_eq!(e(&["a", "b", "c"]).code, 64);
    // --help before an error wins, after one it is never read.
    assert_eq!(parse(&s(&["a", "--help", "--bad"])).unwrap(), Parsed::Help);
    assert_eq!(e(&["--bad", "-h"]).msg, "unknown argument: --bad");
}

#[test]
fn help_is_the_header_of_the_script() {
    let script =
        "#!/usr/bin/env bash\n# Pack it.\n#\n#   --arch  x\n#no space\nset -u\n# not this\n";
    assert_eq!(help(script), "Pack it.\n\n  --arch  x\nno space\n");
}

#[test]
fn the_tag_is_vxyz_or_a_prerelease_of_one() {
    assert!(is_tag("v0.7.6"));
    assert!(is_tag("v10.0.123"));
    assert!(is_tag("v1.0.0-alpha.1"));
    assert!(is_tag("v1.0.0-beta.2"));
    assert!(is_tag("v1.0.0-rc.3"));
    for bad in [
        "0.7.6",
        "v0.7",
        "v0.7.6.1",
        "v0..6",
        "v0.7.x",
        "V0.7.6",
        "v0.7.6-rc1",
        "v0.7.6-gamma.1",
        "v0.7.6-alpha",
    ] {
        assert!(!is_tag(bad), "{bad}");
    }
}

#[test]
fn release_list_reads_one_section() {
    let text = "# c\n[dirs]\nbin\n\n  \n# lib\nlib\n[plain]\nx.sh\n[dirs]\nhost\n";
    assert_eq!(release_list(text, "dirs"), s(&["bin", "lib", "host"]));
    assert_eq!(release_list(text, "plain"), s(&["x.sh"]));
    assert!(release_list(text, "extra").is_empty());
}

#[test]
fn pin_env_puts_the_pin_last_and_once() {
    assert_eq!(
        pin_env("A=1\nK=old\nB=2\nK=x\n", "K", "new").unwrap(),
        "A=1\nB=2\nK=new\n"
    );
    // A last line without its newline is not glued to the pin.
    assert_eq!(pin_env("A=1", "K", "v").unwrap(), "A=1\nK=v\n");
    // A key that only starts another is kept.
    assert_eq!(pin_env("KEY=1\n", "K", "v").unwrap(), "KEY=1\nK=v\n");
    // Nothing left is a failure, as grep -v made it.
    assert_eq!(pin_env("K=1\n", "K", "v"), None);
    assert_eq!(pin_env("", "K", "v"), None);
}

#[test]
fn logical_takes_dots_as_cd_does() {
    let base = Path::new("/a/b");
    assert_eq!(
        logical(base, Path::new("c/../d/./")),
        PathBuf::from("/a/b/d")
    );
    assert_eq!(logical(base, Path::new("/x//y/..")), PathBuf::from("/x"));
}

#[test]
fn machine_is_read_at_offset_18() {
    let t = Tree::new();
    assert_eq!(machine_of(&t.path("console")).unwrap(), "3e00");
    t.file("short", "\x7fELF\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x3e");
    assert_eq!(machine_of(&t.path("short")).unwrap(), "3e");
    t.file("empty", "");
    assert_eq!(machine_of(&t.path("empty")).unwrap(), "");
}

#[test]
fn a_pack_writes_the_tarball_and_its_hash() {
    // An older tag than the first under the new name: the old file alone,
    // as it was written before the second name existed.
    let t = Tree::new();
    let p = t.pack_with_tag("v0.9.9", &["--commit", COMMIT]).unwrap();
    let tarball = t.path("out/tehas-v0.9.9-linux-x86_64.tar.gz");
    assert_eq!(p.tarball, tarball.display().to_string());
    let bytes = fs::read(&tarball).unwrap();
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        p.sha_line,
        format!("{hash}  tehas-v0.9.9-linux-x86_64.tar.gz")
    );
    assert_eq!(
        fs::read_to_string(t.path("out/tehas-v0.9.9-linux-x86_64.tar.gz.sha256")).unwrap(),
        format!("{}\n", p.sha_line)
    );
    assert_eq!(fs::read_dir(t.path("out")).unwrap().count(), 2);
    let list = t.listing(&p.tarball);
    for want in [
        "tehas-v0.9.9/",
        "tehas-v0.9.9/VERSION",
        "tehas-v0.9.9/COMMIT",
        "tehas-v0.9.9/install.sh",
        "tehas-v0.9.9/bin/tehas",
        "tehas-v0.9.9/libexec/console",
        "tehas-v0.9.9/instances/example/settings.env",
        "tehas-v0.9.9/api/settings-rules.json",
    ] {
        assert!(list.contains(&want.to_string()), "{want} in {list:?}");
    }
    assert!(list.iter().all(|f| f.starts_with("tehas-v0.9.9/")));
    assert!(
        !list.iter().any(|f| f.contains("api/fixtures")),
        "the kept-out files travel nowhere: {list:?}"
    );
    assert!(!list
        .iter()
        .any(|f| f.contains("release.list.") || f.ends_with("console.partial")));
    assert_eq!(t.unpacked(&p.tarball, "VERSION"), "v0.9.9\n");
    assert_eq!(t.unpacked(&p.tarball, "COMMIT"), format!("{COMMIT}\n"));
    assert!(t
        .unpacked(&p.tarball, "libexec/console")
        .contains("the console"));
    // No pins: versions.env is the tree's.
    assert_eq!(
        t.unpacked(&p.tarball, "host/versions.env"),
        "A=1\nPI_RUKAS_FOLLOW=release\nB=2\n"
    );
}

#[test]
fn the_programs_go_to_libexec_executable() {
    let t = Tree::new();
    program(&t.path("mcp"), X86, "mcp");
    fs::set_permissions(t.path("mcp"), fs::Permissions::from_mode(0o700)).unwrap();
    let mcp = t.path("mcp").display().to_string();
    let p = t.pack(&["--mcp", &mcp]).unwrap();
    assert!(t.unpacked(&p.tarball, "libexec/tehas-mcp").contains("mcp"));
    let out = Command::new("tar")
        .args(["-tvzf", &p.tarball])
        .output()
        .unwrap();
    let verbose = String::from_utf8(out.stdout).unwrap();
    let line = verbose
        .lines()
        .find(|l| l.ends_with("libexec/tehas-mcp"))
        .unwrap();
    assert!(line.starts_with("-rwxr-xr-x"), "{line}");
    assert!(!t
        .listing(&p.tarball)
        .iter()
        .any(|f| f.ends_with("libexec/store")));
}

#[test]
fn the_plugins_gate_goes_to_libexec_by_its_name() {
    let t = Tree::new();
    program(&t.path("gate"), X86, "gate");
    let gate = t.path("gate").display().to_string();
    let p = t.pack(&["--plugin-gate", &gate]).unwrap();
    assert!(t
        .unpacked(&p.tarball, "libexec/tehas-plugin-gate")
        .contains("gate"));
}

#[test]
fn the_pins_are_the_last_lines_in_lower_case() {
    let t = Tree::new();
    let digest = format!("sha256:{}", "A".repeat(64));
    let p = t
        .pack(&[
            "--rukas-commit",
            &COMMIT.to_uppercase(),
            "--rukas-digest",
            &digest,
        ])
        .unwrap();
    assert_eq!(
        t.unpacked(&p.tarball, "host/versions.env"),
        format!(
            "A=1\nB=2\nPI_RUKAS_FOLLOW=commit:{COMMIT}\nPI_RUKAS_IMAGE_DIGEST=sha256:{}\n",
            "a".repeat(64)
        )
    );
}

#[test]
fn the_commit_pin_alone_is_the_last_line() {
    // What the release workflow packs: the commit, and no digest.
    let t = Tree::new();
    let p = t.pack(&["--rukas-commit", &COMMIT.to_uppercase()]).unwrap();
    assert_eq!(
        t.unpacked(&p.tarball, "host/versions.env"),
        format!("A=1\nB=2\nPI_RUKAS_FOLLOW=commit:{COMMIT}\n")
    );
}

#[test]
fn bad_values_are_refused_before_anything_is_written() {
    let t = Tree::new();
    let digest = format!("sha256:{}", "a".repeat(64));
    let cases: Vec<(Vec<&str>, u8, &str)> = vec![
        (
            vec!["--commit", "deadbeef"],
            1,
            "--commit must be 40 hex digits: deadbeef",
        ),
        (
            vec!["--rukas-commit", "xyz", "--rukas-digest", &digest],
            1,
            "40 hex digits",
        ),
        (
            vec!["--rukas-commit", COMMIT, "--rukas-digest", "sha256:ab"],
            1,
            "sha256: and 64 hex",
        ),
        (
            vec!["--rukas-digest", &digest],
            64,
            "--rukas-digest needs --rukas-commit",
        ),
        (
            vec!["--arch", "riscv"],
            64,
            "--arch must be x86_64 or aarch64, got: riscv",
        ),
        (vec!["--arch", "aarch64"], 1, "not a aarch64 program"),
    ];
    for (more, want_code, want) in cases {
        let (c, msg) = code(t.pack(&more));
        assert_eq!(c, want_code, "{more:?}: {msg}");
        assert!(msg.contains(want), "{more:?}: {msg}");
        assert!(!t.path("out").exists(), "{more:?} wrote the out dir");
    }
}

#[test]
fn the_tag_out_dir_and_console_are_needed() {
    let t = Tree::new();
    let pwd = t.dir.path();
    let root = t.root();
    let try_ = |v: &[&str]| code(pack(&run_args(v), Some(&root), pwd));
    assert_eq!(try_(&[]), (64, "name the tag".into()));
    assert_eq!(
        try_(&["9.9.9"]),
        (
            64,
            "the tag must be vX.Y.Z or vX.Y.Z-alpha.N, -beta.N or -rc.N, got: 9.9.9".into()
        )
    );
    assert_eq!(try_(&["v9.9.9"]), (64, "name the output directory".into()));
    assert_eq!(
        try_(&["v9.9.9", "out"]),
        (64, "--console names the console to pack".into())
    );
    assert_eq!(
        try_(&["v9.9.9", "out", "--console", "nowhere"]),
        (64, "no console at: nowhere".into())
    );
    t.file("plain", "x");
    assert_eq!(
        try_(&["v9.9.9", "out", "--console", "plain"]),
        (64, "the console is not executable: plain".into())
    );
    assert_eq!(
        try_(&["v9.9.9", "out", "--console", "console", "--store", "plain"]),
        (64, "not a program the pack can run: plain".into())
    );
}

#[test]
fn a_tree_that_is_not_tehas_or_misses_a_file_is_refused() {
    let t = Tree::new();
    let (c, msg) = code(pack(
        &run_args(&["v9.9.9", "out", "--console", "console"]),
        Some("elsewhere"),
        t.dir.path(),
    ));
    assert_eq!(
        (c, msg.as_str()),
        (64, "not a tehas tree to pack: elsewhere")
    );
    // Without TEHAS_PACK_ROOT the tree is the working directory.
    let (c, msg) = code(pack(
        &run_args(&["v9.9.9", "out", "--console", "../../console"]),
        None,
        &t.path("tree/lib"),
    ));
    assert_eq!(c, 64);
    assert!(msg.ends_with("tree/lib"), "{msg}");

    fs::remove_file(t.path("tree/bootstrap.sh")).unwrap();
    let (c, msg) = code(t.pack(&[]));
    assert_eq!(
        (c, msg),
        (1, format!("bootstrap.sh is missing from {}", t.root()))
    );
    t.file("tree/lib/release.list", "[dirs]\n[plain]\n");
    let (c, msg) = code(t.pack(&[]));
    assert_eq!(
        (c, msg),
        (
            1,
            format!("{}/lib/release.list names nothing to pack", t.root())
        )
    );
    fs::remove_file(t.path("tree/lib/release.list")).unwrap();
    let (c, msg) = code(t.pack(&[]));
    assert_eq!(
        (c, msg),
        (1, format!("lib/release.list is missing from {}", t.root()))
    );
}

#[test]
fn the_trees_own_console_is_refused_by_path_and_by_content() {
    let t = Tree::new();
    program(&t.path("tree/libexec/console"), X86, "built in the tree");
    let own = t.path("tree/libexec/console").display().to_string();
    let (c, msg) = code(t.pack(&["--console", &own]));
    assert_eq!(c, 64);
    assert_eq!(
        msg,
        format!("--console is the tree's own build of it: {own}")
    );
    fs::copy(t.path("tree/libexec/console"), t.path("copy")).unwrap();
    let copy = t.path("copy").display().to_string();
    assert_eq!(code(t.pack(&["--console", &copy])).0, 64);
    // Another console is packed in its place.
    let p = t.pack(&[]).unwrap();
    assert!(t
        .unpacked(&p.tarball, "libexec/console")
        .contains("the console"));
}

#[test]
fn a_relative_console_is_read_from_the_tree_once_it_is_checked() {
    // The working directory and the tree both hold a console: the check reads
    // the first, the copy the second, as the script did after its cd.
    let t = Tree::new();
    program(&t.path("tree/console-build"), X86, "the tree's build");
    program(&t.path("console-build"), X86, "the working directory's");
    let p = pack(
        &run_args(&["v9.9.9", "dist", "--console", "console-build"]),
        Some(&t.root()),
        t.dir.path(),
    )
    .unwrap();
    assert_eq!(p.tarball, "dist/tehas-factory-v9.9.9-linux-x86_64.tar.gz");
    let full = t
        .path("tree/dist/tehas-factory-v9.9.9-linux-x86_64.tar.gz")
        .display()
        .to_string();
    assert!(t
        .unpacked(&full, "libexec/console")
        .contains("the tree's build"));
}

#[test]
fn a_program_of_the_other_architecture_is_refused() {
    let t = Tree::new();
    program(&t.path("arm"), ARM, "arm");
    let arm = t.path("arm").display().to_string();
    let (c, msg) = code(t.pack(&["--analytics", &arm]));
    assert_eq!(c, 1);
    assert_eq!(
        msg,
        format!("not a x86_64 program: {arm} (e_machine b700, want 3e00)")
    );
    let p = t.pack(&["--arch", "aarch64", "--console", &arm]).unwrap();
    assert!(p
        .tarball
        .ends_with("tehas-factory-v9.9.9-linux-aarch64.tar.gz"));
}

#[test]
fn a_symbolic_link_in_the_tree_is_refused_and_named() {
    let t = Tree::new();
    std::os::unix::fs::symlink("/etc/hostname", t.path("tree/lib/out.sh")).unwrap();
    let (c, msg) = code(t.pack(&[]));
    assert_eq!(c, 1);
    assert!(msg.contains("holds a symbolic link"), "{msg}");
    assert!(msg.ends_with("\nlib/out.sh"), "{msg}");
    assert!(!t.path("out").exists());
}

#[test]
fn a_packed_tarball_is_not_overwritten() {
    let t = Tree::new();
    let first = t.pack(&[]).unwrap();
    let before = fs::read(&first.tarball).unwrap();
    let (c, msg) = code(t.pack(&[]));
    assert_eq!(c, 1);
    assert!(msg.ends_with("tehas-v9.9.9-linux-x86_64.tar.gz already exists; remove it to repack"));
    assert_eq!(fs::read(&first.tarball).unwrap(), before);
}

#[test]
fn an_out_dir_that_cannot_be_made_is_a_bad_argument() {
    let t = Tree::new();
    t.file("plain", "x");
    let out = t.path("plain/nested").display().to_string();
    let console = t.path("console").display().to_string();
    let (c, msg) = code(pack(
        &run_args(&["v9.9.9", &out, "--console", &console]),
        Some(&t.root()),
        t.dir.path(),
    ));
    assert_eq!((c, msg), (64, format!("cannot make {out}")));
}

// The two packages of one tree: the one constant that says which tags carry
// both, and the read back of the written files that keeps them the same.

#[test]
fn every_tag_of_2_2_is_packed_with_the_file_that_the_published_updaters_ask_for() {
    // The updaters and installers of 2.0, of 2.1 and of 2.2 through beta.1
    // ask for this name alone, written out here as they write it.
    for tag in ["v2.2.0-beta.1", "v2.2.0-rc.1", "v2.2.0", "v2.2.7"] {
        let t = Tree::new();
        t.pack_with_tag(tag, &[]).unwrap();
        let old = t.path(&format!("out/tehas-{tag}-linux-x86_64.tar.gz"));
        let list = t.listing(&old.display().to_string());
        assert!(
            list.contains(&format!("tehas-{tag}/VERSION")),
            "{tag}: {list:?}"
        );
        // And with the one an update of this tree asks for.
        let new = tehas_core::release::package(tag, "x86_64");
        assert!(t.path(&format!("out/{}", new.file)).is_file(), "{tag}");
    }
}

#[test]
fn a_tag_at_the_first_new_name_packs_both_an_older_tag_the_old_alone() {
    let t = Tree::new();
    let p = t.pack_with_tag("v2.2.0-alpha.5", &[]).unwrap();
    assert_eq!(
        p.tarball,
        t.path("out/tehas-v2.2.0-alpha.5-linux-x86_64.tar.gz")
            .display()
            .to_string()
    );
    assert_eq!(fs::read_dir(t.path("out")).unwrap().count(), 2);
    let t = Tree::new();
    let p = t.pack_with_tag("v2.2.0-alpha.7", &[]).unwrap();
    // The caller is told about the new file, as it was told about the one.
    assert_eq!(
        p.tarball,
        t.path("out/tehas-factory-v2.2.0-alpha.7-linux-x86_64.tar.gz")
            .display()
            .to_string()
    );
    let names: BTreeSet<String> = fs::read_dir(t.path("out"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names,
        set(&[
            "tehas-factory-v2.2.0-alpha.7-linux-x86_64.tar.gz",
            "tehas-factory-v2.2.0-alpha.7-linux-x86_64.tar.gz.sha256",
            "tehas-v2.2.0-alpha.7-linux-x86_64.tar.gz",
            "tehas-v2.2.0-alpha.7-linux-x86_64.tar.gz.sha256",
        ]),
        "four files, each package with its own .sha256"
    );
    // Each .sha256 is the hash of the file it names, and each file its own.
    for f in [
        "tehas-factory-v2.2.0-alpha.7-linux-x86_64.tar.gz",
        "tehas-v2.2.0-alpha.7-linux-x86_64.tar.gz",
    ] {
        let bytes = fs::read(t.path(&format!("out/{f}"))).unwrap();
        let hash: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            fs::read_to_string(t.path(&format!("out/{f}.sha256"))).unwrap(),
            format!("{hash}  {f}\n")
        );
    }
    assert_eq!(
        p.sha_line,
        format!("{}  tehas-factory-v2.2.0-alpha.7-linux-x86_64.tar.gz", {
            let bytes =
                fs::read(t.path("out/tehas-factory-v2.2.0-alpha.7-linux-x86_64.tar.gz")).unwrap();
            Sha256::digest(&bytes)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        })
    );
}

#[test]
fn the_two_packages_hold_the_same_entries_under_their_tops() {
    let t = Tree::new();
    let p = t
        .pack_with_tag("v2.2.0-alpha.7", &["--commit", COMMIT])
        .unwrap();
    let new = "tehas-factory-v2.2.0-alpha.7-linux-x86_64.tar.gz";
    let old = "tehas-v2.2.0-alpha.7-linux-x86_64.tar.gz";
    // The listing of one, read back entry by entry, is the listing of the
    // other under its own top.
    let old_list = t.listing(&t.path(&format!("out/{old}")).display().to_string());
    let want: Vec<String> = old_list
        .iter()
        .map(|f| f.replacen("tehas-v2.2.0-alpha.7/", "tehas-factory-v2.2.0-alpha.7/", 1))
        .collect();
    assert_eq!(t.listing(&p.tarball), want);
    // And the pack's own read finds no difference between the two.
    let a = members_of(&t.path(&format!("out/{old}")), "tehas-v2.2.0-alpha.7/").unwrap();
    let b = members_of(
        &t.path(&format!("out/{new}")),
        "tehas-factory-v2.2.0-alpha.7/",
    )
    .unwrap();
    assert_eq!(same_packages(&a, &b).unwrap(), a.len());
    assert!(a.len() > 10);
    // The tree's own files are in both, the fixtures in neither.
    assert!(a.iter().any(|m| m.path == "lib/config.sh"));
    assert!(!a.iter().any(|m| m.path.starts_with("api/fixtures")));
}

#[test]
fn what_the_list_keeps_out_travels_in_neither_package() {
    // Once from a tag that writes the old file alone, once from a tag that
    // writes both.
    for tag in ["v2.1.9", "v2.2.0-alpha.7"] {
        let t = Tree::new();
        let p = t.pack_with_tag(tag, &[]).unwrap();
        let top = if tag == "v2.1.9" {
            "tehas-v2.1.9"
        } else {
            "tehas-factory-v2.2.0-alpha.7"
        };
        assert!(
            p.tarball.ends_with(&format!("{top}-linux-x86_64.tar.gz")),
            "{p:?}"
        );
        let out = t.path("out");
        for f in fs::read_dir(&out).unwrap() {
            let f = f.unwrap().file_name().to_string_lossy().into_owned();
            if !f.ends_with(".tar.gz") {
                continue;
            }
            let list = t.listing(&out.join(&f).display().to_string());
            assert!(
                list.iter().any(|e| e.ends_with("api/settings-rules.json")),
                "{tag} {f}: {list:?}"
            );
            assert!(
                !list.iter().any(|e| e.contains("api/fixtures")),
                "{tag} {f} carries a kept-out file: {list:?}"
            );
        }
    }
    // The section has to say something: a release.list without it packs
    // nothing, rather than packing what another tree keeps out.
    let t = Tree::new();
    t.file(
        "tree/lib/release.list",
        "[dirs]\nbin\n\n[plain]\ninstall.sh\n\n[extra]\napi\n",
    );
    let (c, msg) = code(t.pack(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(msg.contains("[without]"), "{msg}");
}

#[test]
fn a_member_too_deep_for_the_new_top_is_refused() {
    // A member whose full name fits the 100 byte field under tehas-<tag>/
    // but not under tehas-factory-<tag>/, whose top is six bytes longer:
    // the old file alone takes it; a pack that writes the new one refuses
    // the tree before writing either.
    let deep = format!("lib/{}", "a".repeat(68));
    assert_eq!(deep.len(), 72);
    let t = Tree::new();
    t.file(&format!("tree/{deep}"), "deep\n");
    let p = t.pack_with_tag("v2.1.9", &[]).unwrap();
    assert!(t
        .listing(&p.tarball)
        .contains(&format!("tehas-v2.1.9/{deep}")));
    let t = Tree::new();
    t.file(&format!("tree/{deep}"), "deep\n");
    let (c, msg) = code(t.pack_with_tag("v2.2.0-alpha.7", &[]));
    assert_eq!(c, 1, "{msg}");
    assert!(msg.contains("too deep"), "{msg}");
    assert!(msg.contains(&deep), "{msg}");
    // Neither file was left behind.
    assert_eq!(fs::read_dir(t.path("out")).unwrap().count(), 0);
}

#[test]
fn two_written_packages_that_disagree_are_refused_by_the_read_back() {
    // The comparison the pack makes of its own two files, taken on two
    // tarballs built here so the law can be seen: same entries, same order,
    // and one mode out of line.
    let dir = TestDir::new("xtask-pack-two");
    fs::create_dir_all(dir.join("tehas-x/lib")).unwrap();
    fs::write(dir.join("tehas-x/VERSION"), "v0.0.1\n").unwrap();
    fs::write(dir.join("tehas-x/lib/a"), "a\n").unwrap();
    fs::write(dir.join("tehas-x/lib/b"), "b\n").unwrap();
    let tar = |name: &str, dir: &TestDir| {
        let out = Command::new("tar")
            .args([
                "-czf",
                &dir.join(name).display().to_string(),
                "-C",
                &dir.join(".").display().to_string(),
                "tehas-x",
            ])
            .status()
            .unwrap();
        assert!(out.success());
        dir.join(name)
    };
    let good = tar("good.tgz", &dir);
    let a = members_of(&good, "tehas-x/").unwrap();
    let again = members_of(&good, "tehas-x/").unwrap();
    assert_eq!(same_packages(&a, &again).unwrap(), a.len());
    // A mode of its own: one file readable by all, the other not.
    fs::set_permissions(dir.join("tehas-x/lib/a"), fs::Permissions::from_mode(0o600)).unwrap();
    let odd = tar("odd.tgz", &dir);
    let b = members_of(&odd, "tehas-x/").unwrap();
    assert_eq!(a.len(), b.len());
    let (c, msg) = match same_packages(&a, &b) {
        Ok(n) => panic!("the two were called the same ({n})"),
        Err(f) => (f.code, f.msg),
    };
    assert_eq!(c, 1);
    assert!(msg.contains("not the same release"), "{msg}");
    assert!(msg.contains("lib/a"), "{msg}");
    assert!(msg.contains("mode"), "{msg}");
    // Fewer entries in one: a refusal by count, before any entry is named.
    fs::remove_file(dir.join("tehas-x/lib/b")).unwrap();
    let short = tar("short.tgz", &dir);
    let d = members_of(&short, "tehas-x/").unwrap();
    let (_, msg) = match same_packages(&a, &d) {
        Ok(n) => panic!("the two were called the same ({n})"),
        Err(f) => (f.code, f.msg),
    };
    assert!(msg.contains("entries"), "{msg}");
    // A member that is no regular file and no directory stops the read: a
    // release carries those two alone.
    fs::write(dir.join("tehas-x/lib/c"), "c\n").unwrap();
    fs::remove_file(dir.join("tehas-x/lib/a")).unwrap();
    std::os::unix::fs::symlink(dir.join("tehas-x/lib/c"), dir.join("tehas-x/lib/a")).unwrap();
    let link = tar("link.tgz", &dir);
    let err = members_of(&link, "tehas-x/").unwrap_err();
    assert!(
        err.msg.contains("no regular file and no directory"),
        "{err:?}"
    );
}

/// The packages of the workspace that build a program and that no host is given,
/// each with why. Every other program is in each list below.
const NOT_INSTALLED: &[(&str, &str)] = &[
    ("tehas-xtask", "the development tasks of scripts/"),
    ("tehas-lean", "the test commands scripts/lean-*.sh run"),
    ("serve_fake", "the fake adapter host of the shell tests"),
    (
        "tehas-operator",
        "the plugins' operator, still being built: tehas plugin test finds it beside the console of a build of the workspace",
    ),
];

/// The operator's unit, which root's step enables and starts, waits on its
/// program, and no install puts that program in place: the unit is skipped,
/// never started with no socket to listen on, so `systemctl --failed` does
/// not list it (tehas-app/tehas-factory#5689).
#[test]
fn the_operators_unit_waits_on_a_program_no_install_puts_in_place() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let unit = fs::read_to_string(repo.join("host/plugins/tehas-op.service"))
        .expect("host/plugins/tehas-op.service");
    let program = "tehas-operator";
    assert!(
        unit.lines()
            .any(|l| l == format!("ConditionFileIsExecutable=@HOME@/tehas/libexec/{program}")),
        "the unit is skipped until its program is in libexec"
    );
    assert!(
        unit.lines()
            .any(|l| l == format!("ExecStart=@HOME@/tehas/libexec/{program} service")),
        "the unit runs that program"
    );
    assert!(
        NOT_INSTALLED.iter().any(|(name, _)| *name == program),
        "{program} is installed on a host"
    );
}

/// Programs a release builds and packs, each under libexec/ by a flag of its
/// own, which install.sh does not install.
const PACKED_NOT_INSTALLED: &[(&str, &str, &str)] = &[(
    "tehas-front",
    "--front",
    "the front of a machine with no factory, which a part takes from the tarball",
)];

/// The name of `[package]` in a manifest.
fn package_name(manifest: &str) -> String {
    let mut in_package = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if let Some(v) = line.strip_prefix("name = ").filter(|_| in_package) {
            return v.trim_matches('"').to_string();
        }
    }
    panic!("no package name in\n{manifest}");
}

fn set(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn every_program_of_the_workspace_reaches_a_host_or_is_named_as_not_installed() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |p: &str| fs::read_to_string(repo.join(p)).unwrap_or_else(|e| panic!("{p}: {e}"));
    let root = read("console/Cargo.toml");
    let members = root
        .lines()
        .find_map(|l| l.strip_prefix("members = ["))
        .expect("console/Cargo.toml: members");
    let mut dirs = vec![String::new()];
    dirs.extend(
        members
            .trim_end_matches(']')
            .split(',')
            .map(|m| format!("{}/", m.trim().trim_matches('"'))),
    );
    let mut programs = BTreeSet::new();
    for dir in &dirs {
        if repo.join(format!("console/{dir}src/main.rs")).is_file() {
            programs.insert(package_name(&read(&format!("console/{dir}Cargo.toml"))));
        }
        // A program beside the package's own one, by its file.
        let more = fs::read_dir(repo.join(format!("console/{dir}src/bin")));
        for file in more.into_iter().flatten() {
            let name = file.unwrap().path().with_extension("");
            programs.insert(name.file_name().unwrap().to_str().unwrap().to_string());
        }
    }
    for (name, why) in NOT_INSTALLED {
        assert!(
            programs.remove(*name),
            "{name} ({why}) is no program of the workspace"
        );
    }

    let mut installed = programs.clone();
    for (name, _, why) in PACKED_NOT_INSTALLED {
        assert!(
            installed.remove(*name),
            "{name} ({why}) is no program of the workspace"
        );
    }

    let install = read("install.sh");
    let compiled = install
        .lines()
        .find_map(|l| l.strip_prefix("compiled=("))
        .expect("install.sh: compiled=(");
    let mut compiled: BTreeSet<String> = compiled
        .trim_end_matches(')')
        .split_whitespace()
        .map(String::from)
        .collect();
    // The programs of a feature are installed only while it is on.
    for f in tehas_core::features::FEATURES {
        for p in f.programs {
            assert!(
                compiled.insert(p.to_string()),
                "{p} is in compiled=(...) and of {}",
                f.name
            );
        }
    }
    assert!(
        install.contains("update featured"),
        "install.sh asks for the programs of a feature"
    );
    assert_eq!(
        compiled, installed,
        "install.sh compiled=(...) and the features' programs"
    );

    let release = read(".github/workflows/release.yml");
    let between = |from: &str, to: &str| {
        let start = release
            .find(from)
            .unwrap_or_else(|| panic!("release.yml: {from}"));
        let rest = &release[start..];
        rest[..rest.find(to).unwrap_or_else(|| panic!("release.yml: {to}"))].to_string()
    };
    let mut packed = set(&["console"]);
    // The adapter's component and the plugin engine are no programs: each is
    // packed beside one. The component goes with the route table and the
    // operations the host reads beside it (#5102).
    // vipune and oo too: the sandbox base's stage cargo-tools-out, built and
    // exported in release.yml, rides the tarball for the hosts.
    let mut pack_flags = set(&[
        "--console",
        "--component",
        "--routes",
        "--operations",
        "--engine",
        "--engine-wit",
        "--vipune",
        "--oo",
    ]);
    assert!(
        release.contains("--target cargo-tools-out"),
        "release.yml builds the tools stage"
    );
    assert!(
        release.contains("--vipune \"$RUNNER_TEMP/tools/vipune\" --oo \"$RUNNER_TEMP/tools/oo\""),
        "release.yml packs the tools it built"
    );
    for (flag, name) in PROGRAMS {
        packed.insert(name.to_string());
        pack_flags.insert(flag.to_string());
    }
    assert_eq!(packed, installed, "pack-release PROGRAMS");
    // The release builds and copies the programs scripts/build-programs.sh
    // lists, and every one it lists.
    assert!(
        release.contains(
            "scripts/build-programs.sh \"$RUNNER_TEMP/target\" \"$RUNNER_TEMP/programs\""
        ),
        "release.yml: scripts/build-programs.sh"
    );
    let script = read("scripts/build-programs.sh");
    let built: BTreeSet<String> = ["host_programs=(", "musl_programs=("]
        .iter()
        .flat_map(|list| {
            script
                .lines()
                .find_map(|l| l.strip_prefix(list))
                .unwrap_or_else(|| panic!("scripts/build-programs.sh: {list}"))
                .trim_end_matches(')')
                .split_whitespace()
                .map(String::from)
        })
        .collect();
    assert_eq!(built, programs, "scripts/build-programs.sh: the programs");
    let flags: BTreeSet<String> = between("scripts/pack-release.sh \"$TAG\"", "--commit")
        .split_whitespace()
        .filter(|w| w.starts_with("--"))
        .map(String::from)
        .collect();
    for (name, flag, _) in PACKED_NOT_INSTALLED {
        pack_flags.insert(flag.to_string());
        let given = format!("{flag} \"$RUNNER_TEMP/programs/{name}\"");
        assert!(release.contains(&given), "release.yml packs {given}");
        assert!(
            !release.contains(&format!("{name}-$TAG")),
            "{name} is published alone"
        );
    }
    assert_eq!(flags, pack_flags, "release.yml: pack-release.sh flags");
    // By feature too, so a program a feature adds is never left out of a release.
    for f in tehas_core::features::FEATURES {
        for p in f.programs {
            let (flag, _) = PROGRAMS
                .iter()
                .find(|(_, name)| name == p)
                .unwrap_or_else(|| panic!("{p} of {} is not in PROGRAMS", f.name));
            assert!(
                built.contains(*p),
                "scripts/build-programs.sh builds {p} of {}",
                f.name
            );
            assert!(flags.contains(*flag), "release.yml passes {flag} for {p}");
        }
    }
}

// The adapter's component: the one the github plugin released, pinned by
// api/adapter/component.pin and held to the adapter's world.

const OF_THE_WORLD: &str = include_str!("../../tests/fixtures/component-of-the-world.wat");
const MISSING_HTTP: &str = include_str!("../../tests/fixtures/component-missing-http.wat");

/// The adapter's route table and its persisted operations, as the github
/// plugin's release carries them under `dist/`: the same fixture files the
/// pin job's laws read.
const ROUTES: &str =
    include_str!("../../../adapter/tests/fixtures/recorded/github-replay/routes.json");
const OPERATIONS: &str =
    include_str!("../../../adapter/tests/fixtures/recorded/github-replay/operations.json");

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The commit of the plugin's release a pin of these tests names.
const RELEASED: &str = "692efffd6569326a15f4e35f997bc8b429f9b562";

fn pin_text(tag: &str, asset: &str, component: &str) -> String {
    pin_at(tag, RELEASED, asset, component)
}

fn pin_at(tag: &str, commit: &str, asset: &str, component: &str) -> String {
    format!("tag={tag}\ncommit={commit}\nasset-sha256={asset}\ncomponent-sha256={component}\n")
}

/// The default entry the release would ship beside a pin naming `component`
/// as its component at `tag`: the release's own `api/plugins-default` with
/// its version, commit, component hash and routes hash set to this tree's
/// words, so the entry names the component and the table of the fixture.
fn defaults_for(tag: &str, component: &str, routes_sha: &str) -> String {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(repo.join("api/plugins-default")).unwrap();
    let mut all: serde_json::Value = serde_json::from_str(&text).unwrap();
    let entry = all["entries"][0]["entry"]
        .as_object_mut()
        .expect("the entry is an object");
    entry["version"] = serde_json::json!(tag.strip_prefix('v').expect("a tag carries its v"));
    entry["commit"] = serde_json::json!(RELEASED);
    entry["routes_sha256"] = serde_json::json!(routes_sha);
    entry["wasm"]["dist/wasm/adapter.wasm"]["sha256"] = serde_json::json!(component);
    all.to_string()
}

impl Tree {
    /// The tree with the adapter's WIT, a stub adapter host, the component of
    /// `wat`, its route table and its operations beside the console, and a
    /// pin and a default entry that name them.
    fn with_component(wat: &str) -> Tree {
        let t = Tree::new();
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for e in fs::read_dir(repo.join("api/adapter")).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "wit") {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                t.file(
                    &format!("tree/api/adapter/{name}"),
                    &fs::read_to_string(&p).unwrap(),
                );
            }
        }
        program(&t.path("tehas-adapter"), X86, "the adapter host");
        let bytes = wat::parse_str(wat).unwrap();
        fs::write(t.path("adapter.wasm"), &bytes).unwrap();
        fs::write(t.path("routes.json"), ROUTES).unwrap();
        fs::write(t.path("operations.json"), OPERATIONS).unwrap();
        let component = sha(&bytes);
        t.file(
            "tree/api/adapter/component.pin",
            &pin_text("v1.0.0-rc.2", &"a".repeat(64), &component),
        );
        t.file(
            "tree/api/plugins-default",
            &defaults_for("v1.0.0-rc.2", &component, &sha(ROUTES.as_bytes())),
        );
        t
    }

    /// A pack with the adapter host, its component, and its table beside it,
    /// and `more`.
    fn pack_adapter(&self, more: &[&str]) -> Result<Packed, Fail> {
        let adapter = self.path("tehas-adapter").display().to_string();
        let component = self.path("adapter.wasm").display().to_string();
        let routes = self.path("routes.json").display().to_string();
        let operations = self.path("operations.json").display().to_string();
        let mut v = vec![
            "--adapter",
            adapter.as_str(),
            "--component",
            component.as_str(),
            "--routes",
            routes.as_str(),
            "--operations",
            operations.as_str(),
        ];
        v.extend(more);
        self.pack(&v)
    }
}

#[test]
fn the_pin_is_four_named_lines() {
    let (a, c) = ("0".repeat(64), "f".repeat(64));
    let pin = AdapterPin::parse(&pin_text("v1.0.0-rc.2", &a, &c)).unwrap();
    assert_eq!(pin.tag, "v1.0.0-rc.2");
    assert_eq!(pin.commit, RELEASED);
    assert_eq!(pin.asset, a);
    assert_eq!(pin.component, c);
    assert_eq!(
        AdapterPin::parse(&pin_text("v2.3.4", &a, &c)).unwrap().tag,
        "v2.3.4"
    );
    let good = pin_text("v1.0.0-rc.2", &a, &c);
    let bad: Vec<String> = vec![
        String::new(),
        good.trim_end().to_string(),
        good.replace("tag=", "tag ="),
        good.replace("tag=", "Tag="),
        good.replace("asset-sha256", "asset"),
        format!("{good}extra=1\n"),
        format!("{good}\n"),
        format!("# the pin\n{good}"),
        good.replace('\n', "\r\n"),
        pin_text("v1.0.0-rc.2", &c, &a)
            .lines()
            .rev()
            .map(|l| format!("{l}\n"))
            .collect(),
        format!("{good}{}", good.lines().next().unwrap()),
        pin_text("1.0.0-rc.2", &a, &c),
        pin_text("v1.0.0-rc2", &a, &c),
        pin_text("", &a, &c),
        pin_text("v1.0.0-rc.2", &"A".repeat(64), &c),
        pin_text("v1.0.0-rc.2", &a, &"f".repeat(63)),
        pin_text("v1.0.0-rc.2", &a, &"f".repeat(65)),
        pin_text("v1.0.0-rc.2", &a, &format!("{}g", "f".repeat(63))),
        pin_text("v1.0.0-rc.2", &format!(" {}", "0".repeat(63)), &c),
        // The three lines of a pin before the commit.
        format!("tag=v1.0.0-rc.2\nasset-sha256={a}\ncomponent-sha256={c}\n"),
        good.replace(&format!("commit={RELEASED}\n"), ""),
        good.replace("commit=", "commit-sha="),
        pin_at("v1.0.0-rc.2", &RELEASED[..39], &a, &c),
        pin_at("v1.0.0-rc.2", &RELEASED.to_uppercase(), &a, &c),
        pin_at("v1.0.0-rc.2", &format!("{RELEASED}0"), &a, &c),
        pin_at("v1.0.0-rc.2", "", &a, &c),
    ];
    for text in bad {
        let why = AdapterPin::parse(&text).expect_err(&format!("{text:?} is refused"));
        assert!(!why.is_empty(), "{text:?}");
    }
    let three = format!("tag=v1.0.0-rc.2\nasset-sha256={a}\ncomponent-sha256={c}\n");
    assert_eq!(
        AdapterPin::parse(&three).unwrap_err(),
        "3 lines, and a pin is four: tag, commit, asset-sha256, component-sha256"
    );
}

#[test]
fn the_trees_pin_reads() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(repo.join(PIN)).unwrap();
    let pin = AdapterPin::parse(&text).unwrap();
    assert!(is_tag(&pin.tag), "{}", pin.tag);
    assert!(
        tehas_core::grammar::commit_id(&pin.commit),
        "{}",
        pin.commit
    );
}

#[test]
fn the_adapter_and_its_component_go_where_the_host_reads_them() {
    // The law speaks of placement: the entry names no kit here, the kit
    // has its own laws below.
    let t = Tree::with_component(OF_THE_WORLD);
    t.entry_without_kit();
    let p = t.pack_adapter(&[]).unwrap();
    let list = t.listing(&p.tarball);
    for want in [
        "tehas-factory-v9.9.9/libexec/tehas-adapter",
        "tehas-factory-v9.9.9/libexec/adapter/",
        "tehas-factory-v9.9.9/libexec/adapter/adapter.wasm",
        "tehas-factory-v9.9.9/libexec/adapter/dist/",
        "tehas-factory-v9.9.9/libexec/adapter/dist/routes.json",
        "tehas-factory-v9.9.9/libexec/adapter/dist/operations.json",
    ] {
        assert!(list.contains(&want.to_string()), "{want} in {list:?}");
    }
    // The table the host reads beside the component, carried whole.
    assert_eq!(
        t.unpacked(&p.tarball, "libexec/adapter/dist/routes.json"),
        ROUTES
    );
    assert_eq!(
        t.unpacked(&p.tarball, "libexec/adapter/dist/operations.json"),
        OPERATIONS
    );
    let verbose = t.verbose(&p.tarball);
    for name in [
        "libexec/adapter/dist/routes.json",
        "libexec/adapter/dist/operations.json",
    ] {
        assert_eq!(mode_of(&verbose, name), "-rw-r--r--", "{name}");
    }
    assert!(t
        .unpacked(&p.tarball, "libexec/tehas-adapter")
        .contains("the adapter host"));
    let out = Command::new("tar")
        .args([
            "-xzOf",
            &p.tarball,
            "tehas-factory-v9.9.9/libexec/adapter/adapter.wasm",
        ])
        .output()
        .unwrap();
    let pin = AdapterPin::parse(&fs::read_to_string(t.path("tree").join(PIN)).unwrap()).unwrap();
    assert_eq!(sha(&out.stdout), pin.component);
    let line = verbose
        .lines()
        .find(|l| l.ends_with("libexec/adapter/adapter.wasm"))
        .unwrap();
    assert!(line.starts_with("-rw-r--r--"), "{line}");
}

#[test]
fn the_adapter_and_its_component_come_together() {
    let t = Tree::with_component(OF_THE_WORLD);
    let adapter = t.path("tehas-adapter").display().to_string();
    let component = t.path("adapter.wasm").display().to_string();
    assert_eq!(
        code(t.pack(&["--adapter", &adapter])),
        (64, "--adapter needs --component".into())
    );
    assert_eq!(
        code(t.pack(&["--component", &component])),
        (64, "--component needs --adapter".into())
    );
    let nowhere = t.path("nowhere.wasm").display().to_string();
    assert_eq!(
        code(t.pack(&["--adapter", &adapter, "--component", &nowhere])),
        (64, format!("no component at: {nowhere}"))
    );
    // The table and its operations go with the component: the host reads
    // all three beside it, and a host given the component alone serves
    // without a wire (#5102).
    let routes = t.path("routes.json").display().to_string();
    let operations = t.path("operations.json").display().to_string();
    let nowhere_table = t.path("nowhere.json").display().to_string();
    for (more, want) in [
        (
            vec!["--adapter", &adapter, "--component", &component],
            "--component needs --routes".to_string(),
        ),
        (
            vec!["--routes", &routes],
            "--routes needs --component".to_string(),
        ),
        (
            vec!["--operations", &operations],
            "--operations needs --component".to_string(),
        ),
        (
            vec![
                "--adapter",
                &adapter,
                "--component",
                &component,
                "--routes",
                &routes,
            ],
            "--component needs --operations".to_string(),
        ),
        (
            vec![
                "--adapter",
                &adapter,
                "--component",
                &component,
                "--routes",
                &nowhere_table,
                "--operations",
                &operations,
            ],
            format!("no routes at: {nowhere_table}"),
        ),
        (
            vec![
                "--adapter",
                &adapter,
                "--component",
                &component,
                "--routes",
                &routes,
                "--operations",
                &nowhere_table,
            ],
            format!("no operations at: {nowhere_table}"),
        ),
    ] {
        assert_eq!(code(t.pack(&more)), (64, want));
    }
    assert!(!t.path("out").exists());
}

#[test]
fn a_component_one_byte_off_the_pin_is_refused() {
    let t = Tree::with_component(OF_THE_WORLD);
    let mut bytes = fs::read(t.path("adapter.wasm")).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(t.path("adapter.wasm"), &bytes).unwrap();
    let (c, msg) = code(t.pack_adapter(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(
        msg.contains("is not the component api/adapter/component.pin pins"),
        "{msg}"
    );
    assert!(msg.contains(&sha(&bytes)), "{msg}");
    assert!(msg.contains("v1.0.0-rc.2"), "{msg}");
    assert!(!t.path("out").exists());
}

#[test]
fn a_component_off_the_adapters_world_is_refused() {
    let t = Tree::with_component(MISSING_HTTP);
    let (c, msg) = code(t.pack_adapter(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(msg.contains("is not of the adapter's world"), "{msg}");
    assert!(msg.contains("imports no"), "{msg}");
    assert!(!t.path("out").exists());
}

#[test]
fn a_tree_whose_pin_is_missing_or_malformed_packs_no_component() {
    let t = Tree::with_component(OF_THE_WORLD);
    t.file("tree/api/adapter/component.pin", "tag=v1.0.0-rc.2\n");
    let (c, msg) = code(t.pack_adapter(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(msg.starts_with(&format!("{}/{PIN}: ", t.root())), "{msg}");
    fs::remove_file(t.path("tree").join(PIN)).unwrap();
    let (c, msg) = code(t.pack_adapter(&[]));
    assert_eq!((c, msg), (1, format!("{PIN} is missing from {}", t.root())));
    assert!(!t.path("out").exists());
}

#[test]
fn a_route_table_one_byte_off_the_default_entry_is_refused() {
    let t = Tree::with_component(OF_THE_WORLD);
    let text = fs::read_to_string(t.path("routes.json"))
        .unwrap()
        .replace("api.github.com", "api.github.comm");
    fs::write(t.path("routes.json"), &text).unwrap();
    let (c, msg) = code(t.pack_adapter(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(
        msg.contains("is not the route table api/plugins-default names for the pinned component"),
        "{msg}"
    );
    assert!(msg.contains(&sha(text.as_bytes())), "{msg}");
    assert!(msg.contains("v1.0.0-rc.2"), "{msg}");
    assert!(!t.path("out").exists());
}

#[test]
fn a_default_entry_that_is_another_release_than_its_pin_refuses_the_pack() {
    // The table is held to the entry of the release the pin names: pin and
    // entry are one plugin release, or the pack writes nothing.
    let t = Tree::with_component(OF_THE_WORLD);
    let component = sha(&fs::read(t.path("adapter.wasm")).unwrap());
    t.file(
        "tree/api/plugins-default",
        &defaults_for("v1.0.0-rc.3", &component, &sha(ROUTES.as_bytes())),
    );
    let (c, msg) = code(t.pack_adapter(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(
        msg.contains("the release's adapter pin and its default entry name another version"),
        "{msg}"
    );
    assert!(!t.path("out").exists());
}

#[test]
fn a_tree_whose_default_entries_are_missing_packs_no_component() {
    let t = Tree::with_component(OF_THE_WORLD);
    fs::remove_file(t.path("tree/api/plugins-default")).unwrap();
    let (c, msg) = code(t.pack_adapter(&[]));
    assert_eq!(
        (c, msg),
        (
            1,
            format!("api/plugins-default is missing from {}", t.root())
        )
    );
    assert!(!t.path("out").exists());
}

#[test]
fn operations_the_host_would_refuse_are_refused_by_the_pack() {
    // The pack reads the operations with the host's own reader: corpus 2
    // is the one it takes, and a list of an older shape stops the pack as
    // it would stop the host at its start.
    let t = Tree::with_component(OF_THE_WORLD);
    let text = fs::read_to_string(t.path("operations.json"))
        .unwrap()
        .replace("\"corpus\": 2", "\"corpus\": 1");
    assert_ne!(text, OPERATIONS);
    fs::write(t.path("operations.json"), &text).unwrap();
    let (c, msg) = code(t.pack_adapter(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(msg.contains("corpus is 2"), "{msg}");
    assert!(!t.path("out").exists());
}

/// The kit of these tests: program forge under `dist/kit/` and its `kit.json`.
fn kit_files() -> (String, String) {
    let program = "#!/bin/sh\necho the kit's forge\n";
    let json = format!(
        "{{\"kit\":1,\"programs\":[{{\"name\":\"forge\",\"path\":\"dist/kit/bin/forge\",\"sha256\":\"{}\"}}],\"tools\":[],\"env_prefixes\":[\"FORGE_\"]}}\n",
        sha(program.as_bytes())
    );
    (json, program.to_string())
}

impl Tree {
    /// The tree of a component whose release entry names the kit of
    /// [`kit_files`]: the folder beside the console and the kit fields.
    fn with_kit() -> Tree {
        let t = Tree::with_component(OF_THE_WORLD);
        let (json, program) = kit_files();
        t.file("kit/kit.json", &json);
        t.file("kit/bin/forge", &program);
        let text = fs::read_to_string(t.path("tree/api/plugins-default")).unwrap();
        let kit_sha = sha(json.as_bytes());
        // The entry may say both fields already, empty: they are set, so
        // neither stands twice.
        let mut held: serde_json::Value = serde_json::from_str(&text).unwrap();
        for e in held["entries"].as_array_mut().unwrap() {
            if e["entry"]["routes_sha256"].is_string() {
                e["entry"]["kit_sha256"] = serde_json::json!(kit_sha);
                e["entry"]["kit_names"] = serde_json::json!(["forge"]);
            }
        }
        t.file("tree/api/plugins-default", &held.to_string());
        t
    }

    /// The release entry made to name no kit, the kit fields taken out
    /// again: what a plugin release without a kit ships, and the ground
    /// the laws of placement and of the entry's neutrality stand on.
    fn entry_without_kit(&self) {
        let text = fs::read_to_string(self.path("tree/api/plugins-default")).unwrap();
        let mut held: serde_json::Value = serde_json::from_str(&text).unwrap();
        for e in held["entries"].as_array_mut().unwrap() {
            if e["entry"]["routes_sha256"].is_string() {
                e["entry"]["kit_sha256"] = serde_json::Value::Null;
                e["entry"]["kit_names"] = serde_json::Value::Null;
            }
        }
        self.file("tree/api/plugins-default", &held.to_string());
    }

    /// A pack with the adapter's parts, the kit folder, and `more`.
    fn pack_kit(&self, more: &[&str]) -> Result<Packed, Fail> {
        let kit = self.path("kit").display().to_string();
        let mut v = vec!["--kit", kit.as_str()];
        v.extend(more);
        self.pack_adapter(&v)
    }
}

#[test]
fn the_kit_goes_beside_its_component_in_the_release() {
    let t = Tree::with_kit();
    let (json, program) = kit_files();
    let p = t.pack_kit(&[]).unwrap();
    let list = t.listing(&p.tarball);
    for want in [
        "tehas-factory-v9.9.9/libexec/adapter/kit/",
        "tehas-factory-v9.9.9/libexec/adapter/kit/kit.json",
        "tehas-factory-v9.9.9/libexec/adapter/kit/bin/",
        "tehas-factory-v9.9.9/libexec/adapter/kit/bin/forge",
    ] {
        assert!(list.contains(&want.to_string()), "{want} in {list:?}");
    }
    assert_eq!(t.unpacked(&p.tarball, "libexec/adapter/kit/kit.json"), json);
    assert_eq!(
        t.unpacked(&p.tarball, "libexec/adapter/kit/bin/forge"),
        program
    );
}

#[test]
fn a_kit_one_byte_off_the_entry_hash_is_refused() {
    let t = Tree::with_kit();
    let (json, _) = kit_files();
    fs::write(t.path("kit/kit.json"), json.replace("forge", "frge")).unwrap();
    let (c, msg) = code(t.pack_kit(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(msg.contains("is not the kit"), "{msg}");
    assert!(!t.path("out").exists());
}

#[test]
fn an_entry_of_no_kit_packs_none_and_a_kit_it_does_not_name_is_refused() {
    // The entry is compiled-neutral: no kit named, none packed; a folder
    // given anyway is refused. The entry of the release may name a kit
    // of its own; this law states its ground itself.
    let t = Tree::with_component(OF_THE_WORLD);
    t.entry_without_kit();
    let p = t.pack_adapter(&[]).unwrap();
    let list = t.listing(&p.tarball);
    assert!(
        !list.iter().any(|m| m.contains("libexec/adapter/kit")),
        "no kit in {list:?}"
    );
    let (json, program) = kit_files();
    t.file("kit/kit.json", &json);
    t.file("kit/bin/forge", &program);
    let (c, msg) = code(t.pack_kit(&[]));
    assert_eq!(c, 64, "{msg}");
    assert!(msg.contains("names none"), "{msg}");
}

#[test]
fn the_kit_travels_with_its_component_and_the_entry_and_argument_agree() {
    let t = Tree::with_kit();
    assert_eq!(run_args(&["v1.0.0", "out", "--kit", "kit"]).kit, "kit");
    assert_eq!(run_args(&["v1.0.0", "out"]).kit, "");
    let kit = t.path("kit").display().to_string();
    let (c, msg) = code(t.pack(&["--kit", kit.as_str()]));
    assert_eq!(c, 64, "{msg}");
    assert!(msg.contains("--kit needs --component"), "{msg}");
    let (c, msg) = code(t.pack_adapter(&[]));
    assert_eq!(c, 64, "{msg}");
    assert!(msg.contains("names a kit"), "{msg}");
    let missing = t.path("nowhere").display().to_string();
    let (c, msg) = code(t.pack_adapter(&["--kit", missing.as_str()]));
    assert_eq!(c, 64, "{msg}");
    assert!(msg.contains("no kit folder with a kit.json"), "{msg}");
}

#[test]
fn a_kit_member_too_deep_for_a_tar_header_is_refused() {
    let t = Tree::with_kit();
    t.file(&format!("kit/bin/{}", "d".repeat(46)), "#!/bin/sh\n");
    let (c, msg) = code(t.pack_kit(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(msg.contains("below the top folder"), "{msg}");
    // The refusal comes while the stage fills: out stands empty.
    assert_eq!(fs::read_dir(t.path("out")).unwrap().count(), 0);
}

#[test]
fn a_kit_holding_a_link_is_refused_by_name() {
    let t = Tree::with_kit();
    std::os::unix::fs::symlink(t.path("kit/kit.json"), t.path("kit/bin/other")).unwrap();
    let (c, msg) = code(t.pack_kit(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(msg.contains("no file and no directory"), "{msg}");
    assert_eq!(fs::read_dir(t.path("out")).unwrap().count(), 0);
}

/// The text of the checkout's fetch command: what the workflow's component
/// job calls, and what holds the checks of the fetched package.
fn adapter_fetch_src() -> String {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(repo.join("console/xtask/src/adapter_fetch.rs")).unwrap()
}

#[test]
fn the_release_takes_the_pinned_component_and_checks_it_before_it_unpacks_it() {
    // The fetch of the package is the command the component job calls. The
    // pin decides before anything is downloaded, the asset's hash decides
    // before it is unpacked, and the component's own hash after it. The
    // download is of the public release and carries no credential.
    let fetch = adapter_fetch_src();
    let at = |what: &str| {
        fetch
            .find(what)
            .unwrap_or_else(|| panic!("adapter_fetch.rs has no {what:?}:\n{fetch}"))
    };
    let pin = at("read_pin(root)");
    let dl = at("download(&pin.tag, asset, work)");
    let asset_sum = at("holds(&bytes, &pin.asset)");
    let unpack = at("unpack(&tgz, &staging)");
    let component_sum = at("holds(&component, &pin.component)");
    assert!(
        pin < dl,
        "the pin is read only after the download:\n{fetch}"
    );
    assert!(
        dl < asset_sum && asset_sum < unpack,
        "the asset is unpacked before its hash decides:\n{fetch}"
    );
    assert!(
        unpack < component_sum,
        "the component's hash does not decide after the unpack:\n{fetch}"
    );
    // The asset is the pin's tag of the plugin's project, taken as a
    // plain transfer by its release download URL, of the public release.
    // The address names its three places: the plugin's repository, the
    // tag and the asset name, all built in the command's own words. The
    // transfer fails on an error answer, `-f` on its first argument, and
    // the retries ride it. No credential of any kind rides the command.
    at("Command::new(\"curl\")");
    at("\"https://github.com/{PLUGIN_REPO}/releases/download/{tag}/{asset}\"");
    at(".arg(\"-fsSL\")");
    at("--retry");
    at("--retry-all-errors");
    for word in [
        "secrets",
        "token",
        "TOKEN",
        "Authorization",
        "Bearer",
        ".env(",
    ] {
        assert!(!fetch.contains(word), "the fetch names {word}:\n{fetch}");
    }
    // The command runs in the component job of the release, and the pack
    // is given the three files from where the fetch lands them in the
    // artifact the job hands over. Neither the step nor the command
    // carries a credential anywhere.
    let release = release_yml();
    let job = release_job(&release, COMPONENT_JOB);
    let step = release_step(&job, ADAPTER_STEP);
    assert!(step.contains("cargo xtask adapter-fetch"), "{step}");
    for word in [
        "secrets",
        "token",
        "TOKEN",
        "Authorization",
        "Bearer",
        "${{",
        "env:",
    ] {
        assert!(!step.contains(word), "the fetch step names {word}:\n{step}");
    }
    assert!(
        release.contains(&format!("--component \"{COMPONENT_AT}\"")),
        "the pack is given the component the fetch landed"
    );
    assert!(
        release.contains("--routes \"$RUNNER_TEMP/component/libexec/adapter/dist/routes.json\""),
        "the pack is given the table landed beside it"
    );
    assert!(
        release.contains(
            "--operations \"$RUNNER_TEMP/component/libexec/adapter/dist/operations.json\""
        ),
        "the pack is given the operations landed beside the table"
    );
}

// The component job: the job that runs the fetch command holds no write
// token and no signing secrets, installs the toolchain the command builds
// on, and hands the fetched folder to the build job as an artifact. The
// build job reads the component only from that artifact and checks it
// against the pin before the pack.

const COMPONENT_JOB: &str = "component";
const TOOLCHAIN_STEP: &str =
    "      - name: rust at a pinned version, so the fetch command builds\n";
const UPLOAD_STEP: &str = "      - name: the component goes to the build job as an artifact\n";
const FETCHED_STEP: &str = "      - name: the component, from the job that fetched it\n";
const PINNAMED_STEP: &str = "      - name: the component is the one the pin names\n";
const ARTIFACT: &str = "adapter-component";
const COMPONENT_AT: &str = "$RUNNER_TEMP/component/libexec/adapter/adapter.wasm";

/// The body of the workflow's job `name`: its lines from the key to the next job.
fn release_job(release: &str, name: &str) -> String {
    let start = release
        .find(&format!("\n  {name}:\n"))
        .unwrap_or_else(|| panic!("release.yml: no job {name}"));
    // A job ends at a name of its own, two spaces in: a comment line is
    // not a job, as in the shell test's extraction.
    let mut out = String::new();
    for line in release[start + 1..].lines().skip(1) {
        let job_key = line
            .strip_prefix("  ")
            .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphabetic()) && r.ends_with(':'));
        if job_key {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The commit sha the workflow pins `action` to: the 40 hex digits after
/// `uses: <action>@`.
fn action_sha(release: &str, action: &str) -> String {
    let at = format!("uses: {action}@");
    let i = release
        .find(&at)
        .unwrap_or_else(|| panic!("release.yml: no {action}"));
    let sha: String = release[i + at.len()..]
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    assert_eq!(sha.len(), 40, "{action} is not pinned to a full commit sha");
    sha
}

/// The lines under `key` (a line of its own) that are indented deeper than it.
fn block_under<'a>(text: &'a str, key: &str) -> Vec<&'a str> {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines
        .iter()
        .position(|l| *l == key)
        .unwrap_or_else(|| panic!("no {key:?} line:\n{text}"));
    let indent = key.len() - key.trim_start().len();
    lines[at + 1..]
        .iter()
        .take_while(|l| l.len() > indent && l.starts_with(&" ".repeat(indent + 1)))
        .copied()
        .collect()
}

#[test]
fn the_workflow_grants_nothing_and_only_the_release_job_writes_contents() {
    let release = release_yml();
    let top: Vec<&str> = release
        .lines()
        .filter(|l| l.starts_with("permissions:"))
        .collect();
    assert_eq!(top, ["permissions: {}"], "the workflow's own permissions");
    let job = release_job(&release, "release");
    assert_eq!(
        block_under(&job, "    permissions:"),
        ["      contents: write"],
        "the release job's permissions:\n{job}"
    );
}

#[test]
fn the_job_that_unpacks_the_asset_holds_no_write_token_and_no_signing_secrets() {
    // The component job runs the fetch the checkout shares, and it does so
    // with no write token and no signing secret anywhere in the job: the
    // asset is public. Its permissions are read-only contents, whole; no
    // secret of any kind and no environment reaches it; the step that runs
    // the fetch carries no credential at all, not even the runner's
    // default token. Any secret or write credential makes this law fail.
    let release = release_yml();
    let job = release_job(&release, COMPONENT_JOB);
    assert!(job.contains("runs-on: ubuntu-24.04\n"), "{job}");
    assert!(
        job.contains("cargo xtask adapter-fetch"),
        "the component job does not run the fetch itself:\n{job}"
    );
    // The permissions block whole: every line under the key, up to the next
    // key of the job. Read-only contents is the whole of it.
    let lines: Vec<&str> = job.lines().collect();
    let at = lines
        .iter()
        .position(|l| *l == "    permissions:")
        .unwrap_or_else(|| panic!("the component job has no permissions key:\n{job}"));
    let block: Vec<&str> = lines[at + 1..]
        .iter()
        .take_while(|l| l.starts_with("     "))
        .copied()
        .collect();
    assert_eq!(
        block,
        ["      contents: read"],
        "the component job's permissions:\n{job}"
    );
    for line in job.lines() {
        assert!(
            !line.trim_end().ends_with(": write"),
            "the component job asks to write:\n{job}"
        );
    }
    assert!(
        !job.contains("write-all"),
        "the component job holds write-all:\n{job}"
    );
    assert!(
        !job.contains("id-token"),
        "the component job asks for an identity token:\n{job}"
    );
    for word in ["environment", "secrets", "MINISIGN", "Authorization"] {
        assert!(
            !job.contains(word),
            "the component job names {word}:\n{job}"
        );
    }
    // The checkout of the same ref keeps no credentials.
    assert!(
        job.contains("persist-credentials: false"),
        "the component job's checkout keeps credentials:\n{job}"
    );
    // The step that runs the fetch asks for none of its own: a credential
    // in it is this law's refusal, the runner's read-only token included.
    let step = release_step(&job, ADAPTER_STEP);
    assert!(step.contains("cargo xtask adapter-fetch"), "{step}");
    for word in ["secrets", "token", "TOKEN", "Authorization", "${{", "env:"] {
        assert!(!step.contains(word), "the fetch step names {word}:\n{step}");
    }
    // The transfer lives in the command the step calls, so the command's
    // source is held to the same refusal as the step: it may not set,
    // export or read any release-tool credential variable, name any
    // token or authorization, or name the release tool's credential
    // environment variables, in the step or in itself. A return of the
    // credentialed way fails here, in the step and in the command alike.
    let fetch = adapter_fetch_src();
    for word in [
        "GH_TOKEN",
        "GITHUB_TOKEN",
        "token",
        "TOKEN",
        "Authorization",
        "Bearer",
        "secrets",
        ".env(",
    ] {
        assert!(!step.contains(word), "the fetch step names {word}:\n{step}");
        assert!(
            !fetch.contains(word),
            "the fetch command names {word}:\n{fetch}"
        );
    }
    // The release job alone still waits in the release environment; the
    // component job reaches no signing key.
    let rel = release_job(&release, "release");
    assert!(
        rel.contains("environment: release"),
        "the release job still waits in the release environment"
    );
}

#[test]
fn the_component_job_installs_the_toolchain_the_fetch_command_builds_on() {
    // The fetch is a program of this workspace, so the job that calls it
    // installs the pinned toolchain it builds and runs on: without it the
    // fetch step calls cargo, which the job does not have. The tool is
    // checked against its pinned sum before it runs, and the job keeps the
    // version check of the build job's own install.
    let release = release_yml();
    let job = release_job(&release, COMPONENT_JOB);
    let step = release_step(&job, TOOLCHAIN_STEP);
    let at = |what: &str| {
        step.find(what)
            .unwrap_or_else(|| panic!("the component job's toolchain step has {what:?}:\n{step}"))
    };
    at(". host/versions.env");
    at("rustup/archive/$RUSTUP_VERSION/x86_64-unknown-linux-gnu/rustup-init");
    let sum = at("| sha256sum -c -");
    let run = at("\"$RUNNER_TEMP/rustup-init\" -y");
    assert!(sum < run, "the tool runs before its sum decides:\n{step}");
    at("RUSTUP_SHA256");
    at("--no-modify-path");
    at("--default-toolchain \"$RUST_VERSION\"");
    at("not cargo $RUST_VERSION");
    at("$CARGO_HOME/bin");
    // The job calls the fetch, and calls it through this toolchain.
    assert!(
        job.contains("cargo xtask adapter-fetch"),
        "the component job calls the fetch through cargo:\n{job}"
    );
}

#[test]
fn the_component_job_uploads_the_component_with_its_table_with_a_pinned_action_and_short_retention()
{
    let release = release_yml();
    let job = release_job(&release, COMPONENT_JOB);
    let sha = action_sha(&job, "actions/upload-artifact");
    let step = release_step(&job, UPLOAD_STEP);
    assert!(
        step.contains(&format!("uses: actions/upload-artifact@{sha}")),
        "the upload is pinned to the full sha {sha}:\n{step}"
    );
    assert!(step.contains(&format!("name: {ARTIFACT}\n")), "{step}");
    // The component goes with the table and the operations beside it in
    // the package: a host given the component alone has no wire. The three
    // are taken from the folder the fetch command lands them in, under the
    // checkout's libexec/, the places the host reads them from.
    for place in [
        tehas_core::features::ADAPTER_COMPONENT,
        tehas_core::features::ADAPTER_ROUTES,
        tehas_core::features::ADAPTER_OPERATIONS,
    ] {
        let want = format!("libexec/{place}");
        assert!(
            step.lines().any(|l| l.trim() == want),
            "the upload takes the fetched {want}:\n{step}"
        );
    }
    assert!(
        !step.contains("runner.temp"),
        "the upload takes the three from where the fetch lands them, in the checkout:\n{step}"
    );
    assert!(step.contains("retention-days: 7\n"), "{step}");
    assert_eq!(
        job.matches("uses: actions/upload-artifact@").count(),
        1,
        "the component job uploads one artifact:\n{job}"
    );
    assert!(!job.contains("download-artifact"), "{job}");
}

#[test]
fn the_build_job_takes_the_component_only_from_the_component_job() {
    let release = release_yml();
    let job = release_job(&release, "build");
    assert!(
        job.contains("needs: component\n"),
        "the build job waits for the component job:\n{job}"
    );
    assert!(
        !job.contains("tehas-plugin-github/releases/download"),
        "the build job still downloads the asset itself:\n{job}"
    );
    assert!(
        !job.contains("github-$tag.plugin.tgz") && !job.contains("cargo xtask adapter-fetch"),
        "the build job unpacks the asset or runs the fetch itself:\n{job}"
    );
    let sha = action_sha(&job, "actions/download-artifact");
    let step = release_step(&job, FETCHED_STEP);
    assert!(
        step.contains(&format!("uses: actions/download-artifact@{sha}")),
        "the download is pinned to the full sha {sha}:\n{step}"
    );
    // The with: block holds the name and the path alone: no run-id, token,
    // repository, pattern or merge-multiple. The uploader roots the
    // artifact at the shared parent of the paths it is given, so the
    // fetched folder arrives with its own name taken off: the download
    // lands it back under that very folder within the component folder,
    // and the pin check and the pack read the three where they always
    // read them.
    let with: Vec<&str> = step
        .lines()
        .skip_while(|l| l.trim_end() != "        with:")
        .skip(1)
        .take_while(|l| l.starts_with("          "))
        .collect();
    assert_eq!(
        with,
        [
            "          name: adapter-component",
            "          path: ${{ runner.temp }}/component/libexec/adapter"
        ],
        "the download step's with: block:\n{step}"
    );
    assert!(
        job.contains(&format!("--component \"{COMPONENT_AT}\"")),
        "the pack reads the component only from the artifact:\n{job}"
    );
    assert!(
        job.contains("--routes \"$RUNNER_TEMP/component/libexec/adapter/dist/routes.json\"")
            && job.contains(
                "--operations \"$RUNNER_TEMP/component/libexec/adapter/dist/operations.json\""
            ),
        "the pack reads the table and the operations only from the artifact:\n{job}"
    );
}

#[test]
fn the_build_checks_the_artifact_against_the_pin_before_the_pack() {
    let release = release_yml();
    let job = release_job(&release, "build");
    let fetch = job
        .find("uses: actions/download-artifact@")
        .expect("the build job downloads the artifact");
    let check = job
        .find(PINNAMED_STEP)
        .expect("the build job checks the artifact against the pin");
    assert!(fetch < check, "the check runs after the download");
    let step = release_step(&job, PINNAMED_STEP);
    assert!(
        step.contains("component-sha256"),
        "the check reads the pin's component hash:\n{step}"
    );
    assert!(step.contains("sha256sum -c"), "{step}");
    // The sum line ends at its -c -: a || after it would swallow a refusal.
    let sum = step
        .lines()
        .find(|l| l.contains("sha256sum"))
        .expect("the check step runs sha256sum");
    assert!(
        sum.trim_end().ends_with("| sha256sum -c -"),
        "the sum check must not swallow its failure:\n{sum}"
    );
    assert!(step.contains(COMPONENT_AT), "{step}");
    let pack = job.find(PACK_STEP).expect("the pack step");
    assert!(check < pack, "the check runs before the pack");
}

#[test]
fn the_gates_take_the_table_with_the_component_from_the_checked_package() {
    // The release gate and the merge gate hold the pin the way the pack
    // does, on the same three files of the one checked plugin package:
    // they unpack the table and the operations beside the component, and
    // xtask adapter-component holds the table to the routes hash the
    // default entry of the pinned component names and reads the pair as
    // the host reads it.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in [
        ".github/workflows/release-gate.yml",
        ".github/workflows/verify.yml",
    ] {
        let text = fs::read_to_string(repo.join(file)).unwrap();
        let at = |what: &str| {
            assert!(text.contains(what), "{file} has no {what:?}:\n{text}");
        };
        at("echo \"$asset  $tgz\" | sha256sum -c -");
        at("tar -xzf \"$tgz\" -C \"$dir\" --no-same-owner dist/wasm/adapter.wasm dist/routes.json dist/operations.json");
        at("echo \"$component  $dir/dist/wasm/adapter.wasm\" | sha256sum -c -");
        at("--routes \"$dir/dist/routes.json\" --operations \"$dir/dist/operations.json\"");
    }
}

// The front and the plugin engine: packed under libexec/, never installed.

const ENGINE_WASM: &[u8] = b"\0asm the engine";
const ENGINE_WIT: &[u8] = b"package acme:engine;\n";

fn engine_pin_text(tag: &str, sha: &str, wit: &str) -> String {
    format!("# the pin\ntag={tag}\ncommit={COMMIT}\nsha256={sha}\nwit_sha256={wit}\n")
}

impl Tree {
    /// The tree with an engine pin that names the engine and WIT beside the
    /// console, and a stub front.
    fn with_engine() -> Tree {
        let t = Tree::new();
        fs::write(t.path("engine.wasm"), ENGINE_WASM).unwrap();
        fs::write(t.path("engine.wasm.wit"), ENGINE_WIT).unwrap();
        t.file(
            "tree/api/engine/pin",
            &engine_pin_text("v2.1.0-beta.2", &sha(ENGINE_WASM), &sha(ENGINE_WIT)),
        );
        program(&t.path("tehas-front"), X86, "the front");
        t
    }

    /// A pack with the front, the engine and its WIT, and `more`.
    fn pack_engine(&self, more: &[&str]) -> Result<Packed, Fail> {
        self.pack_engine_tag("v9.9.9", more)
    }

    /// A pack of `tag` with the front, the engine and its WIT, and `more`.
    fn pack_engine_tag(&self, tag: &str, more: &[&str]) -> Result<Packed, Fail> {
        let front = self.path("tehas-front").display().to_string();
        let engine = self.path("engine.wasm").display().to_string();
        let wit = self.path("engine.wasm.wit").display().to_string();
        let mut v = vec![
            "--front",
            front.as_str(),
            "--engine",
            engine.as_str(),
            "--engine-wit",
            wit.as_str(),
        ];
        v.extend(more);
        self.pack_with_tag(tag, &v)
    }

    /// `tar -tvzf`: each member's line.
    fn verbose(&self, tarball: &str) -> String {
        let out = Command::new("tar")
            .args(["-tvzf", tarball])
            .output()
            .unwrap();
        String::from_utf8(out.stdout).unwrap()
    }
}

/// The mode column of the member `name` in a verbose listing, under either
/// top folder.
fn mode_of(verbose: &str, name: &str) -> String {
    let line = verbose
        .lines()
        .find(|l| l.ends_with(&format!("/{name}")))
        .unwrap_or_else(|| panic!("{name} in\n{verbose}"));
    line.split_whitespace().next().unwrap().to_string()
}

#[test]
fn vipune_and_oo_go_to_libexec_tools_executable() {
    let t = Tree::with_engine();
    program(&t.path("vipune"), X86, "vipune");
    program(&t.path("oo"), X86, "oo");
    let vipune = t.path("vipune").display().to_string();
    let oo = t.path("oo").display().to_string();
    let p = t.pack(&["--vipune", &vipune, "--oo", &oo]).unwrap();
    assert!(t
        .unpacked(&p.tarball, "libexec/tools/vipune")
        .contains("vipune"));
    assert!(t.unpacked(&p.tarball, "libexec/tools/oo").contains("oo"));
    let verbose = t.verbose(&p.tarball);
    assert_eq!(mode_of(&verbose, "libexec/tools/vipune"), "-rwxr-xr-x");
    assert_eq!(mode_of(&verbose, "libexec/tools/oo"), "-rwxr-xr-x");
    // A pack without them carries no tools: a host compiles them as before.
    fs::remove_dir_all(t.path("out")).unwrap();
    let p = t.pack(&[]).unwrap();
    assert!(!t.verbose(&p.tarball).contains("libexec/tools"));
    // One of the other machine is refused as any program is.
    program(&t.path("arm"), ARM, "arm");
    let arm = t.path("arm").display().to_string();
    fs::remove_dir_all(t.path("out")).unwrap();
    let (c, msg) = code(t.pack(&["--vipune", &arm, "--oo", &oo]));
    assert_eq!(c, 1, "{msg}");
    assert!(
        msg.starts_with(&format!("not a x86_64 program: {arm}")),
        "{msg}"
    );
}

#[test]
fn the_front_goes_to_libexec_front_executable() {
    let t = Tree::with_engine();
    let front = t.path("tehas-front").display().to_string();
    let p = t.pack(&["--front", &front]).unwrap();
    assert!(t
        .unpacked(&p.tarball, "libexec/front/tehas-front")
        .contains("the front"));
    let verbose = t.verbose(&p.tarball);
    assert_eq!(mode_of(&verbose, "libexec/front/tehas-front"), "-rwxr-xr-x");
    assert!(!verbose.contains("libexec/engine"), "{verbose}");
    // A front of the other machine is refused as any program is.
    program(&t.path("arm"), ARM, "arm");
    let arm = t.path("arm").display().to_string();
    fs::remove_dir_all(t.path("out")).unwrap();
    let (c, msg) = code(t.pack(&["--front", &arm]));
    assert_eq!(c, 1, "{msg}");
    assert!(
        msg.starts_with(&format!("not a x86_64 program: {arm}")),
        "{msg}"
    );
}

#[test]
fn the_engine_and_its_wit_go_to_libexec_engine_as_the_pin_names_them() {
    let t = Tree::with_engine();
    let p = t.pack_engine(&[]).unwrap();
    let verbose = t.verbose(&p.tarball);
    let base = p.tarball.rsplit('/').next().unwrap().to_string();
    let top = format!("{}/", base.split_once("-linux-").unwrap().0);
    for (name, bytes) in [
        ("libexec/engine/engine.wasm", ENGINE_WASM),
        ("libexec/engine/engine.wasm.wit", ENGINE_WIT),
    ] {
        assert_eq!(mode_of(&verbose, name), "-rw-r--r--");
        let out = Command::new("tar")
            .args(["-xzOf", &p.tarball, &format!("{top}{name}")])
            .output()
            .unwrap();
        assert_eq!(out.stdout, bytes, "{name}");
    }
    assert_eq!(mode_of(&verbose, "libexec/front/tehas-front"), "-rwxr-xr-x");
}

#[test]
fn an_engine_or_wit_one_byte_off_the_pin_is_refused() {
    for (file, what) in [
        ("engine.wasm", "the engine"),
        ("engine.wasm.wit", "the engine's WIT listing"),
    ] {
        let t = Tree::with_engine();
        let mut bytes = fs::read(t.path(file)).unwrap();
        bytes[0] ^= 1;
        fs::write(t.path(file), &bytes).unwrap();
        let (c, msg) = code(t.pack_engine(&[]));
        assert_eq!(c, 1, "{msg}");
        let pinned = if file == "engine.wasm" {
            sha(ENGINE_WASM)
        } else {
            sha(ENGINE_WIT)
        };
        assert!(
            msg.ends_with(&format!(
                "{file}: sha256 {} is not {what} api/engine/pin pins, {pinned} of v2.1.0-beta.2",
                sha(&bytes)
            )),
            "{msg}"
        );
        assert!(!t.path("out").exists());
    }
}

#[test]
fn a_tree_whose_engine_pin_is_missing_malformed_or_other_packs_no_engine() {
    let t = Tree::with_engine();
    let other = engine_pin_text("v2.1.0-beta.2", &"a".repeat(64), &sha(ENGINE_WIT));
    t.file("tree/api/engine/pin", &other);
    let (c, msg) = code(t.pack_engine(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(
        msg.contains("is not the engine api/engine/pin pins"),
        "{msg}"
    );
    t.file("tree/api/engine/pin", "tag=v2.1\n");
    let (c, msg) = code(t.pack_engine(&[]));
    assert_eq!(c, 1, "{msg}");
    assert!(
        msg.starts_with(&format!("{}/api/engine/pin: ", t.root())),
        "{msg}"
    );
    fs::remove_file(t.path("tree/api/engine/pin")).unwrap();
    let (c, msg) = code(t.pack_engine(&[]));
    assert_eq!(
        (c, msg),
        (1, format!("api/engine/pin is missing from {}", t.root()))
    );
    assert!(!t.path("out").exists());
}

#[test]
fn the_engine_and_its_wit_come_together() {
    let t = Tree::with_engine();
    let engine = t.path("engine.wasm").display().to_string();
    let wit = t.path("engine.wasm.wit").display().to_string();
    let nowhere = t.path("nowhere").display().to_string();
    for (more, want) in [
        (
            vec!["--engine", &engine],
            "--engine needs --engine-wit".to_string(),
        ),
        (
            vec!["--engine-wit", &wit],
            "--engine-wit needs --engine".to_string(),
        ),
        (
            vec!["--engine", &nowhere, "--engine-wit", &wit],
            format!("no engine at: {nowhere}"),
        ),
        (
            vec!["--engine", &engine, "--engine-wit", &nowhere],
            format!("no engine WIT listing at: {nowhere}"),
        ),
        (
            vec!["--front", &wit],
            format!("not a program the pack can run: {wit}"),
        ),
    ] {
        assert_eq!(code(t.pack(&more)), (64, want));
    }
    assert!(!t.path("out").exists());
}

#[test]
fn the_tarball_holds_only_files_and_directories_under_one_top() {
    // What every updater and installer since 2.0 takes: no link of either
    // kind, no member outside the one top folder and none that climbs out.
    // The tag is past FIRST_NEW, so both packages are written; each holds
    // its files under its own top alone.
    let t = Tree::with_engine();
    let p = t.pack_engine(&["--commit", COMMIT]).unwrap();
    for tarball in [
        &p.tarball,
        &t.path("out/tehas-v9.9.9-linux-x86_64.tar.gz")
            .display()
            .to_string(),
    ] {
        let base = tarball.rsplit('/').next().unwrap_or(tarball);
        let top = format!("{}/", base.split_once("-linux-").unwrap().0);
        assert!(top.starts_with("tehas-"), "{tarball}");
        let verbose = t.verbose(tarball);
        assert!(verbose.lines().count() > 10, "{verbose}");
        for line in verbose.lines() {
            let kind = line.chars().next().unwrap();
            let name = line.split_whitespace().nth(5).unwrap();
            assert!(matches!(kind, '-' | 'd'), "{line}");
            assert!(name.starts_with(&top), "{line}");
            assert!(!name.split('/').any(|part| part == ".."), "{line}");
        }
    }
    assert_eq!(t.unpacked(&p.tarball, "VERSION"), "v9.9.9\n");
}

/// The raw 512 byte headers of a tarball: gzip taken off with the command,
/// the headers walked here. A strict reader reads these bytes, so the law
/// reads them too.
fn raw_headers(tarball: &str) -> Vec<[u8; 512]> {
    let out = Command::new("gzip")
        .args(["-dc", tarball])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "gzip -dc {tarball}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bytes = out.stdout;
    let mut headers = Vec::new();
    let mut off = 0;
    while off + 512 <= bytes.len() {
        let h: [u8; 512] = bytes[off..off + 512].try_into().unwrap();
        if h.iter().all(|b| *b == 0) {
            break;
        }
        headers.push(h);
        let field = &h[124..236];
        let end = field
            .iter()
            .position(|b| *b == b' ' || *b == 0)
            .unwrap_or(field.len());
        let digits = std::str::from_utf8(&field[..end]).unwrap_or("").trim();
        let size = u64::from_str_radix(digits, 8).unwrap_or(0) as usize;
        off += 512 + size.div_ceil(512) * 512;
    }
    headers
}

/// The member name of a header: the name field up to its first NUL.
fn member_name(h: &[u8; 512]) -> String {
    let field = &h[..100];
    let end = field.iter().position(|b| *b == 0).unwrap_or(field.len());
    String::from_utf8_lossy(&field[..end]).into_owned()
}

/// The plain words every refusal here says: who reads the tarball and what
/// it refuses.
const NAME_FIELD_WHY: &str =
    "a reader in another repository refuses a name that does not fit the tar header's name field";

#[test]
fn every_tarball_member_fits_the_tar_name_field() {
    // A strict reader in another repository takes the members of a release
    // tarball as regular files and directories alone, and reads each member
    // name whole from the 100 byte name field: no ustar prefix, no pax or
    // GNU long name header. The longest tag form allowed for is
    // v2.10.10-beta.10, whose higher top directory,
    // tehas-factory-v2.10.10-beta.10/, is 31 bytes, so every path inside it,
    // a directory with its trailing slash, is at most 69 bytes. The test tag
    // is past FIRST_NEW, so the pack writes both packages: the law binds the
    // new one, the tighter of the two, and the old one stands beside it.
    let t = Tree::with_engine();
    let p = t
        .pack_engine_tag("v2.10.10-beta.10", &["--commit", COMMIT])
        .unwrap();
    assert_eq!(
        p.tarball,
        t.path("out/tehas-factory-v2.10.10-beta.10-linux-x86_64.tar.gz")
            .display()
            .to_string()
    );
    let top = "tehas-factory-v2.10.10-beta.10/";
    let headers = raw_headers(&p.tarball);
    assert!(headers.len() > 10, "only {} headers read", headers.len());
    for h in &headers {
        let name = member_name(h);
        let typeflag = h[156];
        assert!(
            matches!(typeflag, b'0' | 0 | b'5'),
            "member {name} has typeflag {:?}: the strict reader takes regular files and directories alone",
            typeflag as char
        );
        assert!(
            h[345..500].iter().all(|b| *b == 0),
            "member {name} splits its name into the ustar prefix field: {NAME_FIELD_WHY}"
        );
        assert!(
            name.len() <= 100,
            "member {name} is {} bytes: {NAME_FIELD_WHY}",
            name.len()
        );
        let rest = name
            .strip_prefix(top)
            .unwrap_or_else(|| panic!("member {name} is outside {top}"));
        let inner = if typeflag == b'5' && !rest.ends_with('/') {
            format!("{rest}/")
        } else {
            rest.to_string()
        };
        assert!(
            inner.len() <= 69,
            "member {name} is {} bytes inside {top}: {NAME_FIELD_WHY}",
            inner.len()
        );
    }
    let old = t.path("out/tehas-v2.10.10-beta.10-linux-x86_64.tar.gz");
    assert!(old.is_file(), "the older name is written too");
    let out = Command::new("tar")
        .args([
            "-xzOf",
            &p.tarball,
            "tehas-factory-v2.10.10-beta.10/VERSION",
        ])
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout), "v2.10.10-beta.10\n");
}

/// The paths the pack writes itself into the tarball, from the names pack.rs
/// holds rather than copies of them. The engine and its WIT are named
/// through super:: because this module's engine fixtures shadow the names.
fn pack_written() -> Vec<String> {
    let mut v = vec![
        "VERSION".to_string(),
        "COMMIT".to_string(),
        "libexec/console".to_string(),
        format!("libexec/{}", super::FRONT),
        format!("libexec/{}", super::ENGINE),
        format!("libexec/{}", super::ENGINE_WIT),
        format!("libexec/{}", tehas_core::features::ADAPTER_COMPONENT),
        format!("libexec/{}", tehas_core::features::ADAPTER_ROUTES),
        format!("libexec/{}", tehas_core::features::ADAPTER_OPERATIONS),
    ];
    v.extend(PROGRAMS.iter().map(|(_, dest)| format!("libexec/{dest}")));
    v
}

/// The paths under `rel` of the checkout, a directory with its trailing
/// slash, each entry judged where it stands.
fn walked(root: &Path, rel: &str, out: &mut Vec<String>) {
    let m = fs::symlink_metadata(root.join(rel))
        .unwrap_or_else(|e| panic!("{rel} is missing from the checkout: {e}"));
    if m.file_type().is_symlink() {
        panic!(
            "{rel} is a symbolic link: the strict reader takes regular files and directories alone"
        );
    }
    if m.is_dir() {
        out.push(format!("{rel}/"));
        for e in fs::read_dir(root.join(rel)).unwrap() {
            let name = e.unwrap().file_name();
            walked(root, &format!("{rel}/{}", name.to_string_lossy()), out);
        }
    } else {
        assert!(
            m.is_file(),
            "{rel} is neither a regular file nor a directory"
        );
        out.push(rel.to_string());
    }
}

#[test]
fn every_checkout_path_the_release_ships_fits_the_tar_name_field() {
    // The same law read off the checkout, before a build: what
    // lib/release.list names and what the pack writes by name must each fit
    // the name field under the longest allowed top directory,
    // tehas-factory-v2.10.10-beta.10/ at 31 bytes, so 69 bytes inside it.
    // What [without] keeps out of the packages is read by tests in the
    // source tree alone and travels nowhere, so it stands outside the law.
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let list = fs::read_to_string(repo.join("lib/release.list")).unwrap();
    let without = release_list(&list, "without");
    let kept = |p: &str| {
        !without
            .iter()
            .any(|w| p == w || p.starts_with(&format!("{w}/")))
    };
    let mut paths: Vec<String> = release_list(&list, "plain")
        .into_iter()
        .filter(|p| kept(p))
        .collect();
    for section in ["dirs", "extra"] {
        for e in release_list(&list, section) {
            if !kept(&e) {
                continue;
            }
            let mut sub = Vec::new();
            walked(&repo, &e, &mut sub);
            paths.extend(sub.into_iter().filter(|p| kept(p)));
        }
    }
    paths.extend(pack_written().into_iter().filter(|p| kept(p)));
    for p in &paths {
        assert!(
            p.len() <= 69,
            "released path {p} is {} bytes inside the top directory: {NAME_FIELD_WHY}",
            p.len()
        );
        if let Ok(m) = fs::symlink_metadata(repo.join(p)) {
            if m.file_type().is_symlink() {
                panic!("{p} is a symbolic link: the strict reader takes regular files and directories alone");
            }
            assert!(
                m.is_file() || m.is_dir(),
                "{p} is neither a regular file nor a directory"
            );
        }
    }
}

// The release workflow: the engine it carries, what it packs and the one file
// it signs.

const ADAPTER_STEP: &str =
    "      - name: the adapter's component, as the github plugin released it\n";
const ENGINE_STEP: &str =
    "      - name: the plugin engine, as the release the pin names carries it\n";
const PACK_STEP: &str = "      - name: pack\n";
const SIGN_STEP: &str = "      - name: sign, and check the signature with the key in the tree\n";

fn release_yml() -> String {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    fs::read_to_string(repo.join(".github/workflows/release.yml")).unwrap()
}

/// The text of the release's step `name`, a line of its own, to the next step.
fn release_step(release: &str, name: &str) -> String {
    let start = release
        .find(name)
        .unwrap_or_else(|| panic!("release.yml: {name}"));
    let rest = &release[start + name.len()..];
    rest[..rest.find("      - name: ").unwrap_or(rest.len())].to_string()
}

/// The steps of the release, each one's name line and text.
fn release_steps(release: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = release;
    while let Some(i) = rest.find("      - name: ") {
        let line_end = rest[i..].find('\n').map_or(rest.len(), |e| i + e + 1);
        let name = rest[i..line_end].to_string();
        let step = release_step(release, &name);
        rest = &rest[line_end..];
        out.push((name, step));
    }
    out
}

#[test]
fn the_release_carries_the_pinned_engine_and_checks_it_before_it_writes_it() {
    let release = release_yml();
    let step = release_step(&release, ENGINE_STEP);
    let order: Vec<Option<usize>> = [ENGINE_STEP, PACK_STEP, SIGN_STEP]
        .iter()
        .map(|s| release.find(s))
        .collect();
    assert!(
        order.iter().all(Option::is_some) && order.windows(2).all(|w| w[0] < w[1]),
        "the release's steps run engine, pack, sign: {order:?}"
    );
    let at = |what: &str| {
        step.find(what)
            .unwrap_or_else(|| panic!("the step has {what:?}:\n{step}"))
    };
    at("api/engine/pin");
    at("wit_sha256");
    // The public URLs of the pin's tag, and no token.
    for ext in ["wasm", "wit"] {
        at(&format!(
            "\"https://github.com/tehas-app/tehas-factory/releases/download/$tag/tehas-engine-$sha.{ext}\""
        ));
    }
    for word in ["secrets", "token", "TOKEN", "Authorization", "${{"] {
        assert!(!step.contains(word), "the step names {word}:\n{step}");
    }
    // Both sums first, then the step writes its output, never into $DIST.
    let checks: Vec<usize> = step.match_indices("sha256sum -c").map(|(i, _)| i).collect();
    assert_eq!(checks.len(), 2, "{step}");
    let out = at("\"$RUNNER_TEMP/engine/engine.wasm\"");
    assert!(checks.iter().all(|&c| c < out), "{step}");
    assert!(checks
        .iter()
        .all(|&c| c < at("$RUNNER_TEMP/engine/engine.wasm.wit")));
    assert!(!step.contains("DIST"), "{step}");
    // A release never carries from itself.
    at("[ \"$tag\" != \"$TAG\" ] ||");
}

#[test]
fn the_release_packs_the_front_and_the_carried_engine() {
    let release = release_yml();
    let step = release_step(&release, PACK_STEP);
    for given in [
        "--front \"$RUNNER_TEMP/programs/tehas-front\"",
        "--engine \"$RUNNER_TEMP/engine/engine.wasm\"",
        "--engine-wit \"$RUNNER_TEMP/engine/engine.wasm.wit\"",
    ] {
        assert!(step.contains(given), "the pack is given {given}:\n{step}");
    }
}

/// Every crate of the workspace has the version 0.1.0, which is no release: a
/// packed program that says a version says the release it is of, from the file
/// the install or the image has for it, as `tehas version` does.
#[test]
fn no_packed_program_says_the_version_of_its_crate() {
    let console = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut seen = 0;
    let mut dirs = vec![console.clone()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            // The tasks are in no package, and tests say what they like.
            if path.is_dir() {
                if !["target", "tests", "xtask"].contains(&name.as_str()) {
                    dirs.push(path);
                }
            } else if name.ends_with(".rs") && name != "tests.rs" {
                seen += 1;
                let text = fs::read_to_string(&path).unwrap();
                assert!(!text.contains("CARGO_PKG_VERSION"), "{}", path.display());
            }
        }
    }
    assert!(seen > 100, "{seen} files read");
}

#[test]
fn the_release_publishes_the_packages_their_sums_and_their_signatures_alone() {
    let release = release_yml();
    // Each architecture's six files, the two packages with their sums and
    // signatures, and nothing else, in the header.
    let (header, _) = release.split_once("\nname: release\n").unwrap();
    for f in [
        "tehas-factory-vX.Y.Z-linux-<arch>.tar.gz ",
        "tehas-factory-vX.Y.Z-linux-<arch>.tar.gz.sha256 ",
        "tehas-factory-vX.Y.Z-linux-<arch>.tar.gz.minisig ",
        "tehas-vX.Y.Z-linux-<arch>.tar.gz ",
        "tehas-vX.Y.Z-linux-<arch>.tar.gz.sha256 ",
        "tehas-vX.Y.Z-linux-<arch>.tar.gz.minisig ",
    ] {
        assert!(header.contains(f), "the header names {f}:\n{header}");
    }
    assert!(!header.contains("install.minisig"), "{header}");
    // $DIST is pack-release's out dir in the build, and the two packages'
    // own folder in the release job. The steps that name it, each with the
    // paths into it that it names.
    let old = "$DIST/tehas-$TAG-linux-x86_64.tar.gz";
    let new = "$DIST/tehas-factory-$TAG-linux-x86_64.tar.gz";
    let notes = "$DIST/release-notes.md";
    let named: [(&str, &[&str]); 8] = [
        ("the runner builds for linux x86_64", &[]),
        ("pack", &[]),
        ("the notes of the release", &[notes]),
        (
            "the sum of each file the release job takes",
            &[old, new, notes],
        ),
        (
            "the files are the three the build gave the sums of",
            &["$DIST/", "$DIST/$old", "$DIST/$new"],
        ),
        (
            "sign, and check the signature with the key in the tree",
            &["$DIST/$f", "$DIST/$f.minisig"],
        ),
        ("publish the release", &["$DIST/$f"]),
        ("every program of both packages starts", &["$DIST/$package"]),
    ];
    for (name, step) in release_steps(&release) {
        if step.contains("$DIST") {
            let name = name.trim().trim_start_matches("- name: ");
            let (_, paths) = named
                .iter()
                .find(|(n, _)| *n == name)
                .unwrap_or_else(|| panic!("{name} names $DIST:\n{step}"));
            for (i, _) in step.match_indices("$DIST/") {
                let path = step[i..].split('"').next().unwrap();
                assert!(paths.contains(&path), "{name} names {path}");
            }
        }
    }
    // The sign step checks the set and every sum before it signs, and signs
    // each package by its own name.
    let sign = release_step(&release, SIGN_STEP);
    let check = sign.find("nothing was published").expect("the set check");
    let sums = sign.find("sha256sum -c").expect("the sums before signing");
    let signs: Vec<usize> = sign.match_indices("minisign -S").map(|(i, _)| i).collect();
    assert_eq!(signs.len(), 1, "{sign}");
    assert!(check < sums, "{sign}");
    assert!(sums < signs[0], "{sign}");
    assert!(!sign.contains("|| continue"), "{sign}");
    let signed = sign[signs[0]..].lines().next().unwrap();
    assert!(signed.contains("-m \"$DIST/$f\" "), "{signed}");
    // And the publish step keeps to publication: the build asked the notes
    // script for the tag's own section, and the step holds no set check of
    // its own, so the laws can run it on an empty out dir.
    let publish = release_step(&release, "      - name: publish the release\n");
    assert!(!publish.contains("release-notes.sh"), "{publish}");
    assert!(!publish.contains("beside its packages"), "{publish}");
    assert!(!publish.contains("the release has no"), "{publish}");
}

// The engine step's and the sign step's own scripts, as the runner runs them,
// against a scratch tree with curl and minisign stubbed: test/ has no room
// under its ceiling for these cases.
struct Carry {
    dir: TestDir,
    sha: String,
    wit: String,
}

const PIN_TAG: &str = "v2.1.0-beta.2";
const MAKING: &str = "v2.1.0-beta.3";

impl Carry {
    /// The steps and a pin of the bytes served; curl copies what the URL
    /// names from `served`, or fails as curl -f does when CURL_FAIL is set.
    fn new() -> Carry {
        let dir = TestDir::new("xtask-engine");
        let release = release_yml();
        for (file, name) in [("step.sh", ENGINE_STEP), ("sign.sh", SIGN_STEP)] {
            let script: String = release_step(&release, name)
                .lines()
                .skip_while(|l| *l != "        run: |")
                .skip(1)
                .map(|l| format!("{}\n", l.get(10..).unwrap_or("")))
                .collect();
            fs::write(dir.join(file), script).unwrap();
        }
        for d in [
            "tree/api/engine",
            "tree/host/release",
            "served",
            "bin",
            "rt",
        ] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        let c = Carry {
            sha: sha(ENGINE_WASM),
            wit: sha(ENGINE_WIT),
            dir,
        };
        c.serve(ENGINE_WASM, ENGINE_WIT);
        let calls = c.dir.join("calls").display().to_string();
        let stub = |name: &str, body: String| {
            let p = c.dir.join("bin").join(name);
            fs::write(&p, format!("#!/usr/bin/env bash\n{body}")).unwrap();
            fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        };
        // Like the real one: a signing run writes <file>.minisig whose
        // trusted comment is the -t it was given, and a verify run is silent.
        stub(
            "minisign",
            r#"cat >/dev/null
echo "minisign $*" >>'CALLS'
mode= m= t=
while [ $# -gt 0 ]; do
  case $1 in
    -S) mode=S ;;
    -V) mode=V ;;
    -m) m=$2; shift ;;
    -t) t=$2; shift ;;
  esac
  shift
done
if [ "$mode" = S ]; then
  { echo 'untrusted comment: tehas release'; echo 'RWZzdHVi'; echo "trusted comment: $t"; echo 'c3R1Yg=='; } >"$m.minisig"
fi
"#
            .replace("CALLS", &calls),
        );
        stub(
            "curl",
            format!(
                "echo \"$*\" >>'{calls}'\n[ -z \"${{CURL_FAIL:-}}\" ] || exit 22\n\
                 while [ \"$#\" -gt 0 ]; do case $1 in -o) out=$2; shift ;; https://*) url=$1 ;; esac; shift; done\n\
                 cp '{served}'/\"${{url##*/}}\" \"$out\"\n",
                served = c.dir.join("served").display(),
            ),
        );
        c.pin(PIN_TAG, &c.sha.clone(), &c.wit.clone());
        c
    }

    fn serve(&self, wasm: &[u8], wit: &[u8]) {
        let name = format!("tehas-engine-{}", self.sha);
        fs::write(self.dir.join(format!("served/{name}.wasm")), wasm).unwrap();
        fs::write(self.dir.join(format!("served/{name}.wit")), wit).unwrap();
    }

    fn pin(&self, tag: &str, sha: &str, wit: &str) {
        fs::write(
            self.dir.join("tree/api/engine/pin"),
            engine_pin_text(tag, sha, wit),
        )
        .unwrap();
    }

    /// The step's exit status and what it said, as release MAKING runs it.
    fn run(&self, script: &str, curl_fail: bool) -> (i32, String) {
        let _ = fs::remove_file(self.dir.join("calls"));
        let path = format!(
            "{}:{}",
            self.dir.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut cmd = Command::new("bash");
        cmd.args(["-eo", "pipefail", script])
            .current_dir(self.dir.join("tree"))
            .env("PATH", path)
            .env("TAG", MAKING)
            .env("RUNNER_TEMP", self.dir.join("rt"))
            .env("DIST", self.dir.join("dist"))
            .env("SUM_TEHAS", sha(&packed_bytes(&old_name())))
            .env("SUM_TEHAS_FACTORY", sha(&packed_bytes(&new_name())))
            .env("MINISIGN_SECRET_KEY", "a key")
            .env_remove("MINISIGN_PASSWORD")
            .env_remove("CURL_FAIL");
        if curl_fail {
            cmd.env("CURL_FAIL", "1");
        }
        let out = cmd.output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.code().unwrap_or(-1), said)
    }

    fn calls(&self) -> String {
        fs::read_to_string(self.dir.join("calls")).unwrap_or_default()
    }

    fn names(&self, d: &str) -> BTreeSet<String> {
        fs::read_dir(self.dir.join(d))
            .map(|d| {
                d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The step's output: what it left in $RUNNER_TEMP/engine.
    fn carried(&self) -> BTreeSet<String> {
        self.names("rt/engine")
    }
}

#[test]
fn a_good_pin_carries_the_engine_and_its_wit_under_their_fixed_names() {
    let c = Carry::new();
    let (code, said) = c.run("../step.sh", false);
    assert_eq!(code, 0, "{said}");
    assert_eq!(c.carried(), set(&["engine.wasm", "engine.wasm.wit"]));
    for (f, bytes) in [
        ("engine.wasm", ENGINE_WASM),
        ("engine.wasm.wit", ENGINE_WIT),
    ] {
        let p = c.dir.join("rt/engine").join(f);
        assert_eq!(fs::read(&p).unwrap(), bytes, "{f}");
        let mode = fs::metadata(&p).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o644, "{f}");
    }
    assert!(!c.dir.join("dist").exists(), "the step wrote $DIST");
    let calls = c.calls();
    for ext in ["wasm", "wit"] {
        assert!(
            calls.contains(&format!(
                "https://github.com/tehas-app/tehas-factory/releases/download/{PIN_TAG}/tehas-engine-{}.{ext}",
                c.sha
            )),
            "{calls}"
        );
    }
    assert!(!calls.contains("Authorization"), "{calls}");
}

#[test]
fn a_download_that_fails_carries_nothing() {
    let c = Carry::new();
    let (code, said) = c.run("../step.sh", true);
    assert_ne!(code, 0, "{said}");
    assert!(c.carried().is_empty(), "{:?}", c.carried());
}

#[test]
fn an_engine_or_wit_one_byte_off_is_not_carried() {
    for (wasm, wit) in [
        (b"\0asm the enginf".as_slice(), ENGINE_WIT),
        (ENGINE_WASM, b"package acme:engine;\r".as_slice()),
    ] {
        let c = Carry::new();
        c.serve(wasm, wit);
        let (code, said) = c.run("../step.sh", false);
        assert_ne!(code, 0, "{said}");
        assert!(said.contains("FAILED"), "{said}");
        assert!(c.carried().is_empty(), "{:?}", c.carried());
    }
}

#[test]
fn a_malformed_pin_or_one_that_names_the_release_itself_downloads_nothing() {
    let c = Carry::new();
    let (sha, wit) = (c.sha.clone(), c.wit.clone());
    let shape = "names no release tag and engine sums; nothing was published";
    let bad: [(&str, &str, &str, &str); 5] = [
        ("v2.1", &sha, &wit, shape),
        (PIN_TAG, &sha[1..], &wit, shape),
        (PIN_TAG, &sha, "", shape),
        (PIN_TAG, &sha.to_uppercase(), &wit, shape),
        (
            MAKING,
            &sha,
            &wit,
            "names v2.1.0-beta.3, the release being made, which cannot carry from itself; nothing was published",
        ),
    ];
    for (tag, s, w, msg) in bad {
        c.pin(tag, s, w);
        let (code, said) = c.run("../step.sh", false);
        assert_eq!(code, 1, "{tag} {s} {w}: {said}");
        assert!(said.contains(msg), "{said}");
        assert_eq!(c.calls(), "", "{tag}");
        assert!(c.carried().is_empty());
    }
}

fn old_name() -> String {
    format!("tehas-{MAKING}-linux-x86_64.tar.gz")
}

fn new_name() -> String {
    format!("tehas-factory-{MAKING}-linux-x86_64.tar.gz")
}

/// The made-up bytes of a package, whose sum the build gave.
fn packed_bytes(name: &str) -> Vec<u8> {
    format!("{name} bytes\n").into_bytes()
}

/// $DIST as the release job fills it: each name of `packages` with its own
/// bytes and a .sha256 that matches them, and `more` files beside.
fn dist_files(c: &Carry, packages: &[&str], more: &[&str]) {
    let dist = c.dir.join("dist");
    let _ = fs::remove_dir_all(&dist);
    fs::create_dir_all(&dist).unwrap();
    for p in packages {
        let bytes = packed_bytes(p);
        fs::write(dist.join(p), &bytes).unwrap();
        fs::write(
            dist.join(format!("{p}.sha256")),
            format!("{}  {p}\n", sha(&bytes)),
        )
        .unwrap();
    }
    for f in more {
        fs::write(dist.join(f), "x\n").unwrap();
    }
}

/// $DIST before the key is there: both packages, each with its own .sha256.
fn packed_dist_both(c: &Carry, more: &[&str]) {
    dist_files(c, &[&old_name(), &new_name()], more);
}

#[test]
fn the_sign_step_stops_at_any_file_beside_the_packages_and_their_sums() {
    let c = Carry::new();
    for other in [
        "install",
        "tehas-front-v2.1.0-beta.3-linux-x86_64",
        "plugins-default",
        "engine.wasm",
    ] {
        packed_dist_both(&c, &[other]);
        let (code, said) = c.run("../sign.sh", false);
        assert_eq!(code, 1, "{other}: {said}");
        assert!(said.contains(other), "{said}");
        assert!(said.contains("nothing was published"), "{said}");
        assert_eq!(c.calls(), "", "{other}");
    }
    packed_dist_both(&c, &[]);
    fs::remove_file(c.dir.join(format!("dist/{}.sha256", old_name()))).unwrap();
    let (code, said) = c.run("../sign.sh", false);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("nothing was published"), "{said}");
    assert_eq!(c.calls(), "");
}

#[test]
fn both_packages_are_signed_each_by_its_own_name() {
    let c = Carry::new();
    packed_dist_both(&c, &[]);
    let (code, said) = c.run("../sign.sh", false);
    assert_eq!(code, 0, "{said}");
    let calls = c.calls();
    let old = format!("tehas-{MAKING}-linux-x86_64.tar.gz");
    let new = format!("tehas-factory-{MAKING}-linux-x86_64.tar.gz");
    assert_eq!(calls.matches("minisign -S ").count(), 2, "{calls}");
    assert_eq!(calls.matches("minisign -V ").count(), 2, "{calls}");
    for (f, word) in [(&old, "tehas"), (&new, "tehas-factory")] {
        let dist = c.dir.join("dist").display().to_string();
        assert!(calls.contains(&format!("-m {dist}/{f} ")), "{calls}");
        assert!(
            calls.contains(&format!("-t {word} {MAKING} {f}")),
            "{calls}"
        );
        let sig = fs::read_to_string(c.dir.join(format!("dist/{f}.minisig"))).unwrap();
        assert!(
            sig.contains(&format!("trusted comment: {word} {MAKING} {f}\n")),
            "{sig}"
        );
    }
    // Each package is verified with the key kept in the tree, each after it
    // is signed and before the next is touched.
    let at = |what: &str| {
        calls
            .match_indices(what)
            .map(|(i, _)| i)
            .collect::<Vec<_>>()
    };
    let (s, v) = (at("minisign -S "), at("minisign -V "));
    assert!(
        s[0] < v[0] && v[0] < s[1] && s[1] < v[1],
        "sign, verify, sign, verify: {calls}"
    );
    assert!(
        calls.matches("host/release/minisign.pub").count() == 2,
        "each signature is checked with the key kept in the tree: {calls}"
    );
}

#[test]
fn a_half_set_of_the_two_packages_is_never_signed() {
    let c = Carry::new();
    let (old, new) = (old_name(), new_name());
    // One package alone, or with the other's .sha256: the other name is
    // never left out in silence.
    let sum = format!("{new}.sha256");
    let beside: [(&str, &[&str]); 3] = [(&old, &[]), (&new, &[]), (&old, &[&sum])];
    for (one, more) in beside {
        dist_files(&c, &[one], more);
        let (code, said) = c.run("../sign.sh", false);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("nothing was published"), "{said}");
        assert_eq!(c.calls(), "", "a half set reaches no key");
    }
}

#[test]
fn the_signature_says_the_tag_and_the_asset_it_signs() {
    let step = release_step(&release_yml(), SIGN_STEP);
    let call = step
        .lines()
        .find(|l| l.contains("minisign -S "))
        .unwrap_or_else(|| panic!("the sign step has no minisign -S:\n{step}"));
    assert!(
        call.contains(r#"-t "$comment""#),
        "a reader of the release, in another repository, checks the trusted \
         comment of the signature before it trusts what the release carries, \
         so the minisign -S call must carry the comment made for the file it \
         signs, and not a fixed one:\n{call}"
    );
    // Each package is signed by its exact name: the two names the release
    // publishes, the word the comment begins with, and the file the loop
    // signs is one of the packages taken up front.
    for given in [
        "old=tehas-$TAG-linux-x86_64.tar.gz",
        "new=tehas-factory-$TAG-linux-x86_64.tar.gz",
        "packages=(\"$old\" \"$new\")",
        "word=tehas-factory ;;",
        "*) word=tehas ;;",
        "comment=\"$word $TAG $f\"",
    ] {
        assert!(step.contains(given), "the sign step holds {given}:\n{step}");
    }
    assert!(
        step.contains("for f in \"${packages[@]}\"; do"),
        "each file is signed in its own turn, not one after the other:\n{step}"
    );
}

// The engine pin, as the pack reads it.

/// What `wasm-tools component wit` printed for the engine the build made:
/// the WIT listing the pin's wit_sha256 names.
const BUILT: &str = include_str!("../../tests/fixtures/engine/engine.wit");

/// The engine the operator trusts, by its component's sha256, and the
/// release of tehas that carries it.
const PIN_TEXT: &str = include_str!("../../../../api/engine/pin");

#[test]
fn the_pin_names_a_tag_a_commit_and_two_sha256s() {
    let p = engine_pin(PIN_TEXT).unwrap();
    assert!(tehas_core::version::is_tag(p.tag), "{}", p.tag);
}

#[test]
fn the_engine_check_is_tested_on_the_pinned_engines_wit() {
    let p = engine_pin(PIN_TEXT).unwrap();
    let sum: String = Sha256::digest(BUILT.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(sum, p.wit_sha256);
}

#[test]
fn a_pin_out_of_form_is_refused() {
    let good = "# a comment\n\ntag=v2.1.0-beta.2\ncommit=".to_string()
        + &"a".repeat(40)
        + "\nsha256="
        + &"b".repeat(64)
        + "\nwit_sha256="
        + &"c".repeat(64)
        + "\n";
    assert!(engine_pin(&good).is_ok());
    for tag in [
        "v2.1.0",
        "v2.1.0-alpha.1",
        "v2.1.0-rc.1",
        "v10.20.30-beta.12",
    ] {
        assert!(
            engine_pin(&good.replace("v2.1.0-beta.2", tag)).is_ok(),
            "{tag}"
        );
    }
    let line = |key: &str| {
        good.lines()
            .find(|l| l.starts_with(&format!("{key}=")))
            .unwrap()
            .to_string()
    };
    let cases = [
        ("a missing key", good.replace(&(line("sha256") + "\n"), "")),
        (
            "a missing last key",
            good.replace(&(line("wit_sha256") + "\n"), ""),
        ),
        ("a repeated key", good.clone() + &line("wit_sha256") + "\n"),
        (
            "keys out of order",
            good.replace(&line("tag"), "@")
                .replace(&line("commit"), &line("tag"))
                .replace('@', &line("commit")),
        ),
        ("an unknown key", good.replace("commit=", "head=")),
        (
            "upper case hex",
            good.replace(&"b".repeat(64), &"B".repeat(64)),
        ),
        (
            "a short hash",
            good.replace(&"a".repeat(40), &"a".repeat(39)),
        ),
        ("a malformed tag", good.replace("2.1.0-beta", "2.1-beta")),
        ("a tag without its v", good.replace("tag=v", "tag=")),
        ("a malformed prerelease", good.replace("beta.2", "beta.")),
        ("an unknown stage", good.replace("beta.2", "gamma.2")),
        ("a rebuild suffix", good.replace("beta.2", "beta.2-1")),
        (
            "the tag the engine was built for",
            good.replace("v2.1.0-beta.2", "engine-componentize-js-0.23.0"),
        ),
        (
            "trailing spaces",
            good.replace(&line("tag"), &(line("tag") + "  ")),
        ),
        ("a key with spaces", good.replace("commit=", "commit =")),
        (
            "a line that is no key",
            good.replace("# a comment", "a comment"),
        ),
        ("a blank line of spaces", good.replace("\n\n", "\n \n")),
        ("CRLF endings", good.replace("\n", "\r\n")),
        (
            "a lone CR at the end of a comment line",
            good.replace("# a comment", "# a comment\r"),
        ),
    ];
    for (case, text) in cases {
        assert_ne!(text, good, "{case} does not change the pin");
        assert!(engine_pin(&text).is_err(), "{case} passed");
    }
}

/// The fake provider of the shell tests (console/adapter-api/src/bin/
/// serve_fake.rs) is a program for tests alone: no release carries an
/// answering provider, and this names it in the one list a release is
/// packed from.
#[test]
fn the_packed_list_carries_no_answering_provider() {
    for (flag, name) in PROGRAMS {
        assert!(
            !name.contains("serve"),
            "{flag} packs {name}, which is no release program"
        );
    }
}
