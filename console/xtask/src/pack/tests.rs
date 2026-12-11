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
        t.file(
            "tree/lib/release.list",
            "# the list\n\n[dirs]\nbin\nlibexec\nlib\nhost\n\n[plain]\ninstall.sh\nbootstrap.sh\nCHANGELOG.md\n\n[extra]\ninstances/example\n",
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
        let out = self.path("out").display().to_string();
        let console = self.path("console").display().to_string();
        let mut v = vec!["v9.9.9", out.as_str(), "--console", console.as_str()];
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

    fn unpacked(&self, tarball: &str, file: &str) -> String {
        let out = Command::new("tar")
            .args(["-xzOf", tarball, &format!("tehas-v9.9.9/{file}")])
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
    ]);
    assert_eq!(a.tag, "v1.2.3");
    assert_eq!(a.out_dir, "dist");
    assert_eq!(a.console, "c");
    assert_eq!(a.arch, "aarch64");
    assert_eq!(a.programs[1], "m");
    assert_eq!(a.programs[5], "y");
    assert_eq!(a.programs[6], "k");
    assert!(a.programs[0].is_empty());
    assert!(a.programs[2].is_empty());
    assert!(a.programs[7].is_empty());
    assert_eq!(run_args(&[]).arch, "x86_64");
}

#[test]
fn parse_names_the_first_bad_argument() {
    let e = |v: &[&str]| parse(&s(v)).unwrap_err();
    assert_eq!(e(&["--console"]).msg, "--console needs a path");
    assert_eq!(e(&["--store"]).msg, "--store needs a path");
    assert_eq!(e(&["--arch"]).msg, "--arch needs x86_64 or aarch64");
    assert_eq!(e(&["--rukas-digest"]).msg, "--rukas-digest needs a digest");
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
    let t = Tree::new();
    let p = t.pack(&["--commit", COMMIT]).unwrap();
    let tarball = t.path("out/tehas-v9.9.9-linux-x86_64.tar.gz");
    assert_eq!(p.tarball, tarball.display().to_string());
    let bytes = fs::read(&tarball).unwrap();
    let hash: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        p.sha_line,
        format!("{hash}  tehas-v9.9.9-linux-x86_64.tar.gz")
    );
    assert_eq!(
        fs::read_to_string(t.path("out/tehas-v9.9.9-linux-x86_64.tar.gz.sha256")).unwrap(),
        format!("{}\n", p.sha_line)
    );
    assert_eq!(fs::read_dir(t.path("out")).unwrap().count(), 2);
    let list = t.listing(&p.tarball);
    for want in [
        "tehas-v9.9.9/",
        "tehas-v9.9.9/VERSION",
        "tehas-v9.9.9/COMMIT",
        "tehas-v9.9.9/install.sh",
        "tehas-v9.9.9/bin/tehas",
        "tehas-v9.9.9/libexec/console",
        "tehas-v9.9.9/instances/example/settings.env",
    ] {
        assert!(list.contains(&want.to_string()), "{want} in {list:?}");
    }
    assert!(list.iter().all(|f| f.starts_with("tehas-v9.9.9/")));
    assert!(!list
        .iter()
        .any(|f| f.contains("release.list.") || f.ends_with("console.partial")));
    assert_eq!(t.unpacked(&p.tarball, "VERSION"), "v9.9.9\n");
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
    assert_eq!(p.tarball, "dist/tehas-v9.9.9-linux-x86_64.tar.gz");
    let full = t
        .path("tree/dist/tehas-v9.9.9-linux-x86_64.tar.gz")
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
    assert!(p.tarball.ends_with("tehas-v9.9.9-linux-aarch64.tar.gz"));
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

/// The packages of the workspace that build a program and that no host is given,
/// each with why. Every other program is in each list below.
const NOT_INSTALLED: &[(&str, &str)] = &[
    ("tehas-xtask", "the development tasks of scripts/"),
    (
        "tehas-operator",
        "the plugins' operator, still being built: tehas plugin test finds it beside the console of a build of the workspace",
    ),
];

/// Programs a release builds and carries as an asset of their own, outside
/// the tarball, which install.sh does not install.
const ASSETS: &[(&str, &str)] = &[("tehas-front", "the front of a machine with no factory")];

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
    }
    for (name, why) in NOT_INSTALLED {
        assert!(
            programs.remove(*name),
            "{name} ({why}) is no program of the workspace"
        );
    }

    let mut installed = programs.clone();
    for (name, why) in ASSETS {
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
    // The adapter's component is no program: it is packed beside one.
    let mut pack_flags = set(&["--console", "--component"]);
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
    assert_eq!(flags, pack_flags, "release.yml: pack-release.sh flags");
    for (name, _) in ASSETS {
        let asset = format!("{name}-$TAG-linux-x86_64");
        assert!(
            between("the front, an asset", "- name: sign").contains(&asset),
            "release.yml makes the asset {asset}"
        );
        assert!(
            between("- name: sign", "- name: publish").contains(&asset),
            "release.yml signs {asset}"
        );
    }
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

impl Tree {
    /// The tree with the adapter's WIT, a stub adapter host and the component
    /// of `wat` beside the console, and a pin that names its hash.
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
        t.file(
            "tree/api/adapter/component.pin",
            &pin_text("v1.0.0-rc.2", &"a".repeat(64), &sha(&bytes)),
        );
        t
    }

    /// A pack with the adapter host and its component, and `more`.
    fn pack_adapter(&self, more: &[&str]) -> Result<Packed, Fail> {
        let adapter = self.path("tehas-adapter").display().to_string();
        let component = self.path("adapter.wasm").display().to_string();
        let mut v = vec![
            "--adapter",
            adapter.as_str(),
            "--component",
            component.as_str(),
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
    let t = Tree::with_component(OF_THE_WORLD);
    let p = t.pack_adapter(&[]).unwrap();
    let list = t.listing(&p.tarball);
    for want in [
        "tehas-v9.9.9/libexec/tehas-adapter",
        "tehas-v9.9.9/libexec/adapter/",
        "tehas-v9.9.9/libexec/adapter/adapter.wasm",
    ] {
        assert!(list.contains(&want.to_string()), "{want} in {list:?}");
    }
    assert!(!list.iter().any(|f| f.ends_with("routes.json")), "{list:?}");
    assert!(t
        .unpacked(&p.tarball, "libexec/tehas-adapter")
        .contains("the adapter host"));
    let out = Command::new("tar")
        .args([
            "-xzOf",
            &p.tarball,
            "tehas-v9.9.9/libexec/adapter/adapter.wasm",
        ])
        .output()
        .unwrap();
    let pin = AdapterPin::parse(&fs::read_to_string(t.path("tree").join(PIN)).unwrap()).unwrap();
    assert_eq!(sha(&out.stdout), pin.component);
    let out = Command::new("tar")
        .args(["-tvzf", &p.tarball])
        .output()
        .unwrap();
    let verbose = String::from_utf8(out.stdout).unwrap();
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
fn the_release_takes_the_pinned_component_and_checks_it_before_it_unpacks_it() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let release = fs::read_to_string(repo.join(".github/workflows/release.yml")).unwrap();
    let name = "      - name: the adapter's component, as the github plugin released it\n";
    let start = release
        .find(name)
        .expect("release.yml: the component's step");
    let rest = &release[start + name.len()..];
    let step = &rest[..rest.find("      - name: ").unwrap()];
    assert!(
        release.find(name) < release.find("      - name: pack\n"),
        "the component is taken before the pack"
    );
    let at = |what: &str| {
        step.find(what)
            .unwrap_or_else(|| panic!("the step has {what:?}:\n{step}"))
    };
    assert!(step.contains(PIN), "{step}");
    // The public URL of the pin's tag, and no token.
    at("\"https://github.com/tehas-app/tehas-plugin-github/releases/download/$tag/github-$tag.plugin.tgz\"");
    for word in ["secrets.", "token", "TOKEN", "Authorization", "${{"] {
        assert!(!step.contains(word), "the step names {word}:\n{step}");
    }
    // The asset's hash first; tar takes out the component alone.
    assert!(at("sha256sum -c") < at("tar "), "{step}");
    assert_eq!(step.matches("tar ").count(), 1, "{step}");
    let tar = step.lines().find(|l| l.contains("tar ")).unwrap();
    assert!(tar.trim_end().ends_with(" dist/wasm/adapter.wasm"), "{tar}");
    assert!(
        release.contains("--component \"$RUNNER_TEMP/component/dist/wasm/adapter.wasm\""),
        "the pack is given the component the step took out"
    );
}
