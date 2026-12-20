//! Update from a private release repository (tehas-app/tehas-factory#5622):
//! the read rides the App's own token when the instance names the repository
//! of its own and the App is installed on it; everywhere else it goes out as
//! nobody, and a refusal names its cures. The token command of the home
//! answers through a stand-in, and the token it answers with is a sentinel,
//! so a law can tell every place the token stands.

#[path = "update/mod.rs"]
mod common;

use common::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tehas_core::home::{Home, State, TokenDir};
use tehas_core::testing::write_exe;
use tehas_ports::fake::{CodeHostOp, Fault, Op, World};

/// The kept files of the release read, as the token command keeps them.
fn kept_release(h: &Host) -> (PathBuf, PathBuf) {
    let dir = Home::new(&h.home).token_dir(TokenDir::Release);
    (dir.join("token"), dir.join("token.expires"))
}

/// MINIMAL, the release line, the release repository read, and `extra`:
/// the instance of a host that updates from releases (as update.rs holds
/// it; the laws here stand beside that file's).
fn instance_from_release(h: &mut Host, extra: &[&str]) {
    let mut lines = MINIMAL.to_vec();
    lines.push("TEHAS_UPDATE_FROM=release");
    lines.push("TEHAS_RELEASE_REPO=acme/widget");
    lines.extend(extra);
    h.instance_with(&lines);
}

/// Every file under `dir` that holds `needle` in its bytes.
fn holders(dir: &Path, needle: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut walk = vec![dir.to_path_buf()];
    while let Some(d) = walk.pop() {
        let Ok(entries) = fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk.push(p);
                continue;
            }
            if fs::read(&p).is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle.as_bytes())) {
                found.push(p);
            }
        }
    }
    found.sort();
    found
}

/// The machine's release architecture: releases are published for x86_64
/// only, so another machine says the word and the law passes.
fn release_arch() -> Option<&'static str> {
    let out = Command::new("uname").arg("-m").output().ok()?;
    match String::from_utf8_lossy(&out.stdout).trim() {
        "x86_64" | "amd64" => Some("x86_64"),
        _ => None,
    }
}

/// A minisign that takes every signature and answers -Q with the trusted
/// comment, the first line of the .minisig.
const MINISIGN: &str = r#"while [ $# -gt 0 ]; do case $1 in -x) x=$2 ;; -Q) q=1 ;; esac; shift; done
[ -z "${q:-}" ] || head -n 1 "$x""#;

/// The tree of a release, as the pack of a release holds it, with an
/// install.sh that records its call.
fn release_tree(dir: &Path, tag: &str) {
    fs::create_dir_all(dir.join("lib")).unwrap();
    fs::write(dir.join("VERSION"), format!("{tag}\n")).unwrap();
    fs::write(
        dir.join("lib/config.sh"),
        "tehas_load() { :; }\ntehas_require_instance_settings() { true; }\n",
    )
    .unwrap();
    let install = format!(
        "#!/usr/bin/env bash\nprintf \"install %s\\n\" \"{tag} ${{*:-}}\" >>\"$T/calls/install\"\n\
         [ ! -e \"$T/install-refuses\" ] || {{ cat \"$T/install-refuses\" >&2; exit 1; }}\n"
    );
    write_exe(dir.join("install.sh"), install).unwrap();
}

/// The tarball an update to `tag` asks for, packed for `arch`, with its
/// name and its bytes.
fn pack_release(h: &Host, tag: &str, arch: &str) -> (String, Vec<u8>) {
    let package = tehas_core::release::package(tag, arch);
    let word = package.comment.split(' ').next().unwrap();
    let pack = h.join("pack");
    let top = format!("{word}-{tag}");
    release_tree(&pack.join(&top), tag);
    let tarball = format!("{top}-linux-{arch}.tar.gz");
    let file = h.join("rel").join(&tarball);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    let out = Command::new("tar")
        .arg("-czf")
        .arg(&file)
        .arg("-C")
        .arg(&pack)
        .arg(&top)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "tar: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    (tarball, fs::read(&file).unwrap())
}

/// The world of the instance's own named repository.
fn world_named() -> World {
    World::new()
        .named("acme/widget")
        .on_clock(tehas_ports::fake::Clock::new(tehas_ports::At::new(
            tehas_core::time::now(),
        )))
}

/// The same world with the installed tag there as a published release
/// without files, so the notes between the two can be read.
fn world_with_installed(tag: &str) -> World {
    world_named().release(tag, &[])
}

/// `tag` published on `world` with its three files: the tarball, its
/// sha256 and its minisig naming both.
fn published(world: World, tag: &str, tarball: &str, bytes: &[u8]) -> World {
    let sums = format!("{}  {tarball}\n", tehas_core::sum::sha256_hex(bytes));
    let word = tarball.split("-v").next().unwrap();
    world.release_as(
        tag,
        false,
        tehas_core::version::prerelease(tag).is_some(),
        &[
            (tarball, bytes),
            (&format!("{tarball}.sha256"), sums.as_bytes()),
            (
                &format!("{tarball}.minisig"),
                format!("{word} {tag} {tarball}\n").as_bytes(),
            ),
        ],
    )
}

/// A host running the release `tag`, updating from releases of its own
/// repository, with the stubs a switch needs.
fn host_at(name: &str, tag: &str) -> Host {
    let mut h = Host::new(name);
    instance_from_release(&mut h, &[]);
    let versions = h.home.join("versions");
    fs::create_dir_all(versions.join(tag)).unwrap();
    fs::write(versions.join(tag).join("VERSION"), format!("{tag}\n")).unwrap();
    fs::create_dir_all(Home::new(&h.home).state_dir()).unwrap();
    fs::write(
        Home::new(&h.home).state(State::ReleaseHistory),
        format!("{tag}\n"),
    )
    .unwrap();
    std::os::unix::fs::symlink(format!("versions/{tag}"), h.home.join("current")).unwrap();
    h.stub("minisign", MINISIGN);
    h.stub(SYSTEMCTL_BIN, "");
    h.stub(DOCKER_BIN, "exit 1");
    h
}

fn current_of(h: &Host) -> String {
    s(&fs::read_link(h.home.join("current")).unwrap())
}

/// `--release` reached the token command of the home.
fn token_asked(h: &Host) -> bool {
    h.calls("token").contains("adapter-token --release")
}

/// The release reads that went out, each with the token its frame
/// carried: every one carried the sentinel, the list and the three files
/// of `tag` among them (#5622).
fn the_sentinel_rode_every_read(site: &Serve, files: usize) {
    let carried = site.carried();
    let of = |op: CodeHostOp| carried.iter().filter(move |(o, _)| *o == Op::CodeHost(op));
    assert!(
        of(CodeHostOp::Releases).count() >= 1,
        "no list went out: {carried:?}"
    );
    assert!(
        of(CodeHostOp::Download).count() >= files,
        "fewer than {files} downloads went out: {carried:?}"
    );
    for (op, token) in &carried {
        assert_eq!(
            token.as_deref(),
            Some(SENTINEL),
            "{op:?} went out without the App's token"
        );
    }
}

/// No release read that went out carried a token.
fn no_token_rode(site: &Serve) {
    let carried = site.carried();
    for (op, token) in &carried {
        assert_eq!(token.as_deref(), None, "{op:?} carried a token");
    }
}

/// The App stands on the private repository: the list and the download ride
/// the App's token, the host switches, and nobody was ever asked (the
/// private world answers nobody like a repository that is not there).
/// The token stands in no place but the kept pair of mode 600 (#5622).
#[test]
fn a_private_release_repository_with_the_app_on_it_updates_on_the_apps_token() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = host_at("private-with-app", "v2.2.0");
    h.stand_token_command(ReleaseToken::Sentinel);
    let (tarball, bytes) = pack_release(&h, "v2.2.1", arch);
    let world = published(world_with_installed("v2.2.0"), "v2.2.1", &tarball, &bytes).private();
    let site = h.serve_site(&world);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current_of(&h), "versions/v2.2.1");
    has(&h.calls("install"), "install v2.2.1");
    assert!(token_asked(&h), "the token command was not asked");
    the_sentinel_rode_every_read(&site, 3);
    // Not in a log line, not in a calls file, not in any file of the home
    // save the kept token of the release road.
    let (token, expires) = kept_release(&h);
    assert_eq!(fs::read_to_string(&token).unwrap().trim(), SENTINEL);
    for f in [&token, &expires] {
        let mode = fs::metadata(f).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "{}", f.display());
    }
    assert!(!r.out.contains(SENTINEL), "the token was said aloud");
    // The maker's own script and the kept token are the only two places
    // the word may stand; nothing the update wrote holds it.
    let maker = h.home.join("bin/tehasbot");
    let mut hoards = holders(&h.home, SENTINEL);
    hoards.retain(|p| p != &token && p != &maker);
    assert!(hoards.is_empty(), "the token stands in {hoards:?}");
    assert!(!h.calls("token").contains(SENTINEL));
    assert!(!h.calls("install").contains(SENTINEL));
    assert!(!h.calls("minisign").contains(SENTINEL));
}

/// The road carries `--to` too: a host goes back over a private repository
/// with the App's token, where without the App it could not (#5622: with
/// the line in place a host on 2.2 could not go back with --to either).
#[test]
fn a_private_release_repository_rolls_back_on_the_apps_token() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = host_at("private-rollback", "v2.2.1");
    h.stand_token_command(ReleaseToken::Sentinel);
    let (t0, b0) = pack_release(&h, "v2.2.0", arch);
    let (t1, b1) = pack_release(&h, "v2.2.1", arch);
    let world = published(
        published(world_named(), "v2.2.0", &t0, &b0),
        "v2.2.1",
        &t1,
        &b1,
    )
    .private();
    let site = h.serve_site(&world);
    let r = h.update(&["--to", "v2.2.0"]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current_of(&h), "versions/v2.2.0");
    has(&h.calls("install"), "install v2.2.0");
    assert!(token_asked(&h), "the token command was not asked");
    the_sentinel_rode_every_read(&site, 3);
}

/// The token command is there but says no: the App is not installed on the
/// repository. The read then goes out as nobody, the private repository
/// answers like an absent one, and the refusal names all three cures;
/// nothing is downloaded and nothing is changed.
#[test]
fn a_private_release_repository_the_app_is_not_on_names_the_cures_and_changes_nothing() {
    let mut h = host_at("private-no-app", "v2.2.0");
    h.stand_token_command(ReleaseToken::NotInstalled);
    let settings = fs::read(h.instance_dir().join("instance.env")).unwrap();
    let world = published(world_with_installed("v2.2.0"), "v2.2.1", "t", b"t").private();
    let site = h.serve_site(&world);
    for args in [&[][..], &["--to", "v2.2.1"], &["--check"]] {
        let r = h.update(args);
        assert_eq!(r.rc, 1, "{args:?}: {}", r.out);
        has(&r.out, "there is no release to read from acme/widget");
        has(&r.out, "install the app on acme/widget");
        has(&r.out, "make acme/widget public");
        has(&r.out, "take TEHAS_RELEASE_REPO out of instance.env");
        has(&r.out, "nothing was changed");
        assert!(token_asked(&h), "{args:?}: the road did not ask");
        assert_eq!(current_of(&h), "versions/v2.2.0", "{args:?}");
        assert_eq!(h.calls("install"), "");
        let env_file = h.instance_dir().join("instance.env");
        assert_eq!(fs::read(env_file).unwrap(), settings);
    }
    // The kept release token of a refusal that was never minted stands nowhere.
    assert!(!kept_release(&h).0.exists());
    assert!(
        !site.carried().is_empty(),
        "the read never went out as nobody"
    );
    no_token_rode(&site);
}

/// The public road stays as it was: the App is not on the repository,
/// the read goes out as nobody, no frame carries a token, and the switch
/// happens.
#[test]
fn a_public_release_repository_without_the_app_goes_out_as_nobody() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = host_at("public-no-app", "v2.2.0");
    h.stand_token_command(ReleaseToken::NotInstalled);
    let (tarball, bytes) = pack_release(&h, "v2.2.1", arch);
    let world = published(world_with_installed("v2.2.0"), "v2.2.1", &tarball, &bytes);
    let site = h.serve_site(&world);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current_of(&h), "versions/v2.2.1");
    has(&h.calls("install"), "install v2.2.1");
    lacks(&r.out, "is not installed");
    assert!(token_asked(&h), "the road did not ask");
    assert!(!kept_release(&h).0.exists());
    assert!(site.carried().len() >= 4, "{:?}", site.carried());
    no_token_rode(&site);
}

/// The repository built into tehas never gets a token, though the
/// instance names it and the App would give one: the read goes out as
/// nobody, and the token command is not asked (#5622).
#[test]
fn the_built_in_release_repository_gets_no_token() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let pinned = tehas_core::release::pinned_repo();
    let mut h = host_at("built-in", "v2.2.0");
    let mut lines = MINIMAL.to_vec();
    let named = format!("TEHAS_RELEASE_REPO={pinned}");
    lines.extend(["TEHAS_UPDATE_FROM=release", named.as_str()]);
    h.instance_with(&lines);
    h.stand_token_command(ReleaseToken::Sentinel);
    let (tarball, bytes) = pack_release(&h, "v2.2.1", arch);
    let world = published(world_with_installed("v2.2.0"), "v2.2.1", &tarball, &bytes);
    let site = h.serve_site(&world);
    site.answer_for(pinned);
    let r = h.update(&[]);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(current_of(&h), "versions/v2.2.1");
    assert_eq!(h.calls("token"), "", "the token command was asked");
    assert!(site.carried().len() >= 4, "{:?}", site.carried());
    no_token_rode(&site);
}

/// A token command that fails for another cause than the App's absence
/// ends the read with that cause: the read is not asked as nobody, and
/// the words of an App that is not installed, or of a repository to make
/// public, are not said, for they are not known to be true (#5622).
#[test]
fn a_mint_that_fails_for_another_cause_ends_the_read_with_it() {
    let mut h = host_at("mint-fails", "v2.2.0");
    h.stand_token_command(ReleaseToken::Fails(
        "tehas: GitHub could not be reached: MINT-CAUSE",
    ));
    let world = published(world_with_installed("v2.2.0"), "v2.2.1", "t", b"t").private();
    let site = h.serve_site(&world);
    for args in [&[][..], &["--to", "v2.2.1"], &["--check"]] {
        let r = h.update(args);
        assert_eq!(r.rc, 1, "{args:?}: {}", r.out);
        has(&r.out, "GitHub could not be reached: MINT-CAUSE");
        lacks(&r.out, "is not installed");
        lacks(&r.out, "install the app on");
        lacks(&r.out, "make acme/widget public");
        assert!(token_asked(&h), "{args:?}: the road did not ask");
        assert_eq!(current_of(&h), "versions/v2.2.0", "{args:?}");
        assert_eq!(h.calls("install"), "");
    }
    assert!(
        site.carried().is_empty(),
        "a read went out: {:?}",
        site.carried()
    );
}

/// A token the site refuses ends the read: the update says its cause and
/// does not ask the list again as nobody to hide it. The words of the
/// not-public refusal belong to a read that asked as nobody, and this one
/// never got that far.
#[test]
fn a_refused_token_ends_the_read_without_a_try_as_nobody() {
    let Some(arch) = release_arch() else {
        eprintln!("SKIP: this machine has no tehas release to download");
        return;
    };
    let mut h = host_at("refused-token", "v2.2.0");
    h.stand_token_command(ReleaseToken::Sentinel);
    let (tarball, bytes) = pack_release(&h, "v2.2.1", arch);
    let world = published(world_with_installed("v2.2.0"), "v2.2.1", &tarball, &bytes);
    let _site = h.serve_site_faulted(&world, |f| {
        f.on(Op::CodeHost(CodeHostOp::Releases), Fault::SignedOut)
            .by(tehas_ports::Actor::Ours(tehas_ports::Scope::Read))
    });
    let r = h.update(&[]);
    assert_eq!(r.rc, 1, "{}", r.out);
    has(&r.out, "could not list the releases of acme/widget");
    // No anonymous second try: not the refusal of a read that went out as
    // nobody, and nothing was installed.
    lacks(&r.out, "install the app on");
    assert_eq!(h.calls("install"), "");
    assert_eq!(current_of(&h), "versions/v2.2.0");
    assert!(token_asked(&h), "the road did not stand");
}
