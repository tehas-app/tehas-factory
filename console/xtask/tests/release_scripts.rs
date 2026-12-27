//! host/release/get and host/release/install over releases as they are
//! published: which file each of them takes, that its signature is held to the
//! tag and the file, and that a tag published already goes on being
//! installable. The scripts run as they stand in the tree; id, getent, chown,
//! stat, uname, curl and minisign are stubs, so no case is root or reaches the
//! network. The rest of the two scripts is test/release_install_test.sh's.

use std::fs;
use std::path::PathBuf;
use std::process::Command;
use tehas_core::release::{new_package, old_package, Package, FIRST_READ, KEY};
use tehas_core::sum::sha256_hex;
use tehas_core::testdir::TestDir;
use tehas_core::testing::write_exe;

const ARCH: &str = "x86_64";

fn script(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../host/release")
        .join(name)
}

/// What each release holds, written out as it was published, with those to
/// come from v2.2.0-beta.1 on: v2.2.0-alpha.7 and all before it have the older file alone, 2.2 from
/// v2.2.0-alpha.8 on has both. Those from 2.3 on stand here with the new one
/// alone, by which get asks for them.
fn published() -> Vec<(&'static str, Vec<Package>)> {
    let old = |t| (t, vec![old_package(t, ARCH)]);
    let both = |t| (t, vec![old_package(t, ARCH), new_package(t, ARCH)]);
    let new = |t| (t, vec![new_package(t, ARCH)]);
    vec![
        old("v0.32.0"),
        old("v1.4.1"),
        old("v2.0.1"),
        old("v2.1.0-beta.8"),
        old("v2.1.4"),
        old("v2.2.0-alpha.6"),
        old("v2.2.0-alpha.7"),
        both("v2.2.0-alpha.8"),
        both("v2.2.0-alpha.16"),
        both("v2.2.0-beta.1"),
        both("v2.2.0"),
        both("v2.2.10"),
        new("v2.3.0-beta.1"),
        new("v2.3.0"),
        new("v2.20.0"),
        new("v3.0.0"),
        new("v10.0.0"),
    ]
}

/// The installer of the releases published through v2.2.0-beta.1, in what
/// matters here: it looks for the older name and for no other.
const PUBLISHED_INSTALLER: &str = r#"#!/bin/sh
[ "$1 $3" = "--from --version" ] || exit 64
t=tehas-$4-linux-x86_64.tar.gz
for f in "$t" "$t.sha256" "$t.minisig"; do
  [ -f "$2/$f" ] || { echo "install: $f is not in $2" >&2; exit 1; }
done
echo "installed $4"
"#;

struct Host {
    dir: TestDir,
}

impl Host {
    fn new(name: &str) -> Host {
        let h = Host {
            dir: TestDir::new(&format!("release-{name}")),
        };
        for d in ["bin", "home", "stage", "site", "tmp"] {
            fs::create_dir_all(h.dir.join(d)).unwrap();
        }
        fs::write(h.dir.join("release.pub"), KEY).unwrap();
        let t = h.dir.path().display();
        for (name, body) in [
            ("uname", "echo x86_64".to_string()),
            (
                "id",
                "case $1 in -u) echo \"${UID_IS:-0}\" ;; *) echo staff ;; esac".to_string(),
            ),
            (
                "getent",
                format!("echo 'bob:x:1001:1001::{t}/home:/bin/sh'"),
            ),
            ("chown", ":".to_string()),
            ("stat", "echo 0 755".to_string()),
            // The file that the address names, as the site has it.
            (
                "curl",
                format!(
                    "echo \"$*\" >>'{t}/asked'\nwhile [ $# -gt 1 ]; do [ \"$1\" != -o ] || o=$2; shift; done\n\
                     f=${{1#https://github.com/tehas-app/tehas-factory/releases/download/*/}}\n\
                     [ -f '{t}/site/'\"$f\" ] || exit 22\ncp '{t}/site/'\"$f\" \"$o\""
                ),
            ),
            // It takes the release key alone. A .minisig is its verdict and
            // the trusted comment, which -Q prints as the real one does.
            (
                "minisign",
                format!(
                    "while [ $# -gt 0 ]; do case $1 in -p) p=$2 ;; -x) x=$2 ;; -Q) q=1 ;; esac; shift; done\n\
                     cmp -s \"$p\" '{t}/release.pub' && [ \"$(sed -n 1p \"$x\")\" = signed ] || exit 1\n\
                     [ -z \"${{q:-}}\" ] || sed -n 2p \"$x\""
                ),
            ),
        ] {
            write_exe(h.dir.join("bin").join(name), format!("#!/bin/sh\n{body}\n")).unwrap();
        }
        h
    }

    /// `package` of the release `tag` in the site's folder, whose installer is
    /// `installer`.
    fn publish(&self, tag: &str, package: &Package, installer: &str) {
        let src = self.dir.join("src");
        let _ = fs::remove_dir_all(&src);
        let top = src.join(&package.top);
        fs::create_dir_all(top.join("host/release")).unwrap();
        fs::write(top.join("VERSION"), format!("{tag}\n")).unwrap();
        // The name it came by, for a law that asks which one was taken.
        fs::write(top.join("NAME"), &package.top).unwrap();
        write_exe(top.join("host/release/install"), installer).unwrap();
        write_exe(top.join("bootstrap.sh"), "#!/bin/sh\n").unwrap();
        let file = self.dir.join("site").join(&package.file);
        let tar = Command::new("tar")
            .arg("-czf")
            .arg(&file)
            .arg("-C")
            .arg(&src)
            .arg(&package.top)
            .status()
            .unwrap();
        assert!(tar.success());
        let sum = sha256_hex(&fs::read(&file).unwrap());
        self.put(package, "sha256", &format!("{sum}  {}\n", package.file));
        self.sign(package, &package.comment);
    }

    fn put(&self, package: &Package, end: &str, text: &str) {
        let name = format!("{}.{end}", package.file);
        fs::write(self.dir.join("site").join(name), text).unwrap();
    }

    /// The release key's signature of `package`, saying `comment`.
    fn sign(&self, package: &Package, comment: &str) {
        self.put(package, "minisig", &format!("signed\n{comment}\n"));
    }

    fn run(&self, name: &str, args: &[&str]) -> (i32, String) {
        self.run_as("0", name, args)
    }

    fn run_as(&self, uid: &str, name: &str, args: &[&str]) -> (i32, String) {
        let _ = fs::remove_file(self.dir.join("asked"));
        let path = std::env::var("PATH").unwrap();
        let out = Command::new("sh")
            .arg(script(name))
            .args(args)
            .current_dir(self.dir.path())
            .env("PATH", format!("{}:{path}", self.dir.join("bin").display()))
            .env("TMPDIR", self.dir.join("tmp"))
            .env("TEHAS_INSTALL_STAGE", self.dir.join("stage"))
            .env("UID_IS", uid)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.code().unwrap_or(-1), said)
    }

    /// The addresses curl was asked for, the last word of each call.
    fn asked(&self) -> Vec<String> {
        fs::read_to_string(self.dir.join("asked"))
            .unwrap_or_default()
            .lines()
            .map(|l| l.rsplit(' ').next().unwrap().to_string())
            .collect()
    }

    /// The tag and the name that the home's current came by.
    fn installed(&self) -> Option<(String, String)> {
        let current = self.dir.join("home/tehas/current");
        let tag = fs::read_to_string(current.join("VERSION")).ok()?;
        let name = fs::read_to_string(current.join("NAME")).ok()?;
        Some((tag.trim_end().to_string(), name))
    }

    fn install(&self, tag: &str) -> (i32, String) {
        let site = self.dir.join("site").display().to_string();
        self.run("install", &["--from", &site, "--version", tag, "bob"])
    }
}

fn own_installer() -> String {
    fs::read_to_string(script("install")).unwrap()
}

#[test]
fn get_installs_every_published_release_by_a_file_that_its_own_installer_knows() {
    for (tag, packages) in published() {
        let h = Host::new("get");
        let newer = packages[0].top.starts_with("tehas-factory-");
        // A release through 2.2 carries an installer that knows the older
        // name alone, a later one that of this tree.
        let own = own_installer();
        let installer = if newer { &own } else { PUBLISHED_INSTALLER };
        for p in &packages {
            h.publish(tag, p, installer);
        }
        let (rc, said) = h.run("get", &["--version", tag, "bob"]);
        assert_eq!(rc, 0, "{tag}: {said}");
        if newer {
            let want = (tag.to_string(), format!("tehas-factory-{tag}"));
            assert_eq!(h.installed(), Some(want), "{tag}: {said}");
        } else {
            assert!(
                said.contains(&format!("installed {tag}\n")),
                "{tag}: {said}"
            );
        }
        let file = &packages[0].file;
        let at =
            format!("https://github.com/tehas-app/tehas-factory/releases/download/{tag}/{file}");
        assert_eq!(
            h.asked(),
            [at.clone(), format!("{at}.sha256"), format!("{at}.minisig")],
            "{tag}"
        );
        let calls = fs::read_to_string(h.dir.join("asked")).unwrap();
        for call in calls.lines() {
            assert!(
                call.contains("--proto =https --proto-redir =https "),
                "{call}"
            );
        }
    }
}

#[test]
fn the_installer_takes_every_published_release_from_a_folder() {
    for (tag, packages) in published() {
        let h = Host::new("install");
        for p in &packages {
            h.publish(tag, p, "#!/bin/sh\nexit 1\n");
        }
        // Of two names the new one.
        let want = packages.last().unwrap();
        let (rc, said) = h.install(tag);
        assert_eq!(rc, 0, "{tag}: {said}");
        assert_eq!(
            h.installed(),
            Some((tag.to_string(), want.top.clone())),
            "{tag}"
        );
        assert!(said.contains(&format!("{} matches", want.file)), "{said}");
    }
    // A folder that holds the older three of a release with both, as get and
    // the managers of hosts hand it over.
    let tag = "v2.2.0";
    let h = Host::new("install-old");
    h.publish(tag, &old_package(tag, ARCH), "#!/bin/sh\nexit 1\n");
    let (rc, said) = h.install(tag);
    assert_eq!(rc, 0, "{said}");
    assert_eq!(
        h.installed(),
        Some((tag.to_string(), "tehas-v2.2.0".to_string()))
    );
}

#[test]
fn a_new_set_that_is_not_whole_or_fails_a_check_never_falls_back_to_the_older() {
    let tag = FIRST_READ;
    let (old, new) = (old_package(tag, ARCH), new_package(tag, ARCH));
    let site = |h: &Host, end: &str| h.dir.join("site").join(format!("{}{end}", new.file));
    type Harm<'a> = Box<dyn Fn(&Host) + 'a>;
    let gone = |end: &'static str| -> Harm {
        Box::new(move |h: &Host| fs::remove_file(site(h, end)).unwrap())
    };
    let cases: Vec<(&str, Harm)> = vec![
        ("is not in", gone("")),
        ("is not in", gone(".sha256")),
        ("is not in", gone(".minisig")),
        (
            "is not in",
            Box::new(|h| {
                for end in ["", ".sha256", ".minisig"] {
                    fs::remove_file(site(h, end)).unwrap();
                }
                std::os::unix::fs::symlink("nowhere", site(h, "")).unwrap();
            }),
        ),
        (
            "does not match its .sha256",
            Box::new(|h| fs::write(site(h, ""), "other bytes\n").unwrap()),
        ),
        (
            "is not signed by the tehas release key",
            Box::new(|h| h.put(&new, "minisig", &format!("forged\n{}\n", new.comment))),
        ),
        (
            "is of another file or another version",
            Box::new(|h| h.sign(&new, &old.comment)),
        ),
    ];
    for (i, (why, harm)) in cases.iter().enumerate() {
        let h = Host::new("no-fall-back");
        for p in [&old, &new] {
            h.publish(tag, p, "#!/bin/sh\nexit 1\n");
        }
        harm(&h);
        let (rc, said) = h.install(tag);
        assert_eq!(rc, 1, "{i}: {said}");
        assert!(said.contains(why), "{i}: {said}");
        assert!(said.contains(&new.file), "{i}: {said}");
        assert_eq!(h.installed(), None, "{i}");
    }
}

#[test]
fn both_scripts_refuse_a_signature_that_says_another_file_or_tag() {
    for tag in ["v2.1.4", "v2.3.0"] {
        let package = tehas_core::release::package(tag, ARCH);
        let good = &package.comment;
        let others = [
            tehas_core::release::package("v2.1.3", ARCH).comment,
            if tag == "v2.1.4" {
                new_package(tag, ARCH).comment
            } else {
                old_package(tag, ARCH).comment
            },
            format!("tehas {tag} install"),
            format!("{good}x"),
            format!("x{good}"),
            String::new(),
        ];
        for other in &others {
            let h = Host::new("comment");
            h.publish(tag, &package, "#!/bin/sh\necho ran\n");
            h.sign(&package, other);
            // A line added at the end of the file says nothing.
            let sig = format!("signed\n{other}\ntrusted comment: {good}\n{good}\n");
            h.put(&package, "minisig", &sig);
            for (rc, said) in [h.install(tag), h.run("get", &["--version", tag, "bob"])] {
                assert_eq!(rc, 1, "{other:?}: {said}");
                assert!(
                    said.contains(&format!("it does not say {good}")),
                    "{other:?}: {said}"
                );
                assert!(!said.contains("ran"), "{other:?}: {said}");
            }
            assert_eq!(h.installed(), None);
        }
    }
}

#[test]
fn the_installer_downloads_nothing_and_takes_the_repo_that_get_hands_on() {
    let h = Host::new("from");
    let tag = "v2.2.0";
    h.publish(tag, &new_package(tag, ARCH), "#!/bin/sh\nexit 1\n");
    // No folder: usage, said before root or a tool is asked for.
    for args in [&["bob"][..], &["--version", tag, "bob"]] {
        let (rc, said) = h.run_as("1000", "install", args);
        assert_eq!(rc, 64, "{said}");
        assert!(said.contains("--from <dir>"), "{said}");
        assert!(said.contains("host/release/get"), "{said}");
    }
    assert!(h.asked().is_empty());
    let site = h.dir.join("site").display().to_string();
    let (rc, said) = h.run(
        "install",
        &[
            "--from",
            &site,
            "--version",
            tag,
            "--repo",
            "someone/fork",
            "bob",
        ],
    );
    assert_eq!(rc, 0, "{said}");
    assert!(h.asked().is_empty());
    assert!(h.installed().is_some());
}
