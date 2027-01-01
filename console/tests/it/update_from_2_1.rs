//! The update of a host on 2.1.x to this release. The updater of 2.1 asks the
//! release whether the instance holds, points current at it and runs the
//! install.sh of the release over the programs of 2.1, so everything the
//! release starts before its own first copy meets the old home. The adapter
//! program of 2.1 is in its libexec and knows no `--child`.
//! test/fixtures/install-2.1 is what a v2.1.3 install leaves in the home, and
//! an instance that v2.1.3 loads.

use crate::built;
use crate::releases;
use crate::releases::old as old_host;
use crate::update_host as common;

use common::*;
use old_host::{lines, old_home, settings_hold};
use releases::instance;
use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Once};
use tehas_adapter_api::sockets::Socket;
use tehas_core::features;
use tehas_core::home::{Home, State, TokenDir};
use tehas_core::testdir::TestDir;
use tehas_core::testing::{copy_exe, link_exe, write_exe};
use tehas_core::time::now;

const NEW: &str = "v2.2.0";

/// The project's id on GitHub, as setup put it on record.
const PIN: &str = "project-pin 4001";

/// What the programs of 2.1 answer a word they do not know.
const OLD_ADAPTER: &str = "echo 'tehas-adapter: unknown argument: --child' >&2; exit 64";

fn old() -> PathBuf {
    root().join("test/fixtures/install-2.1")
}

/// What each adapter program was started with, and which one it was.
fn asked(h: &Host) -> String {
    h.calls("adapter")
}

/// An adapter program at `tree` that records its call as `who` and goes on
/// with `body`. A child has no environment of its caller's, so the file it
/// writes to is named whole.
fn adapter(h: &Host, tree: &Path, who: &str, body: &str) {
    let calls = h.join("calls/adapter");
    write_exe(
        tree.join("libexec/tehas-adapter"),
        format!(
            "#!/bin/sh\necho \"{who} $*\" >>'{}'\n{body}\n",
            calls.display()
        ),
    )
    .unwrap();
}

/// The store of either version, which says yes to what install.sh asks.
fn store(h: &Host, tree: &Path) {
    let text = fs::read_to_string(h.join("store-stand-in")).unwrap();
    write_exe(tree.join("libexec/store"), text).unwrap();
}

/// What the release packs beside its adapter program.
fn packed() -> [&'static str; 3] {
    [
        features::ADAPTER_COMPONENT,
        features::ADAPTER_ROUTES,
        features::ADAPTER_OPERATIONS,
    ]
}

/// The tree of this release as its tarball unpacks it, with this console, a
/// store that answers, and an adapter whose entry names no kit. `child` is
/// what its adapter program does.
fn release(h: &Host, child: &str) -> PathBuf {
    let tree = h.home.join("versions").join(NEW);
    fs::create_dir_all(tree.join("api/adapter")).unwrap();
    let r = root();
    cp(
        &[
            &r.join("install.sh"),
            &r.join("bootstrap.sh"),
            &r.join("bin"),
            &r.join("libexec"),
            &r.join("lib"),
            &r.join("host"),
        ],
        &tree,
    );
    fs::write(tree.join("VERSION"), format!("{NEW}\n")).unwrap();
    fs::write(tree.join("COMMIT"), format!("{COMMIT}\n")).unwrap();
    copy_exe(h.console(), tree.join("libexec/console")).unwrap();
    store(h, &tree);
    adapter(h, &tree, "new", child);
    for file in packed() {
        let file = tree.join("libexec").join(file);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "of the release\n").unwrap();
    }
    // The pin and the entry name the files above.
    let pin = fs::read_to_string(r.join(features::ADAPTER_PIN_FILE)).unwrap();
    let pinned = features::AdapterPin::parse(&pin).unwrap().component;
    let sum = tehas_core::sum::sha256_hex(b"of the release\n");
    fs::write(
        tree.join(features::ADAPTER_PIN_FILE),
        pin.replace(&pinned, &sum),
    )
    .unwrap();
    let entries = fs::read_to_string(r.join(features::PLUGINS_DEFAULT)).unwrap();
    let mut entries: serde_json::Value =
        serde_json::from_str(&entries.replace(&pinned, &sum)).unwrap();
    for plugin in entries["entries"].as_array_mut().unwrap() {
        plugin["entry"]["routes_sha256"] = sum.as_str().into();
        plugin["entry"]["kit_sha256"] = serde_json::Value::Null;
        plugin["entry"]["kit_names"] = serde_json::Value::Null;
    }
    fs::write(
        tree.join(features::PLUGINS_DEFAULT),
        serde_json::to_vec(&entries).unwrap(),
    )
    .unwrap();
    tree
}

/// A host that ran v2.1.3 until now, and the release beside it: current is
/// already switched, as the updater of 2.1 leaves it for install.sh. `more`
/// goes on the end of the instance. What comes back answers the new adapter
/// program for as long as it is kept.
fn from_2_1(name: &str, more: &[&str]) -> (Host, Serve) {
    let mut h = Host::new(name);
    h.docker_up();
    h.systemctl_active();
    h.stub_cargo();
    h.instance_models();
    old_home(&h, &old(), "v2.1.3");
    let loaded = lines(&old().join("instance.env"));
    let mut loaded: Vec<&str> = loaded.iter().map(String::as_str).collect();
    loaded.extend(more);
    instance(&mut h, &loaded);
    let th = h.home.clone();
    let state = Home::new(&th);
    for dir in ["lib", "shim", "libexec/adapter", "bin"] {
        fs::create_dir_all(th.join(dir)).unwrap();
    }
    // 2.1 kept the tokens of a cycle and of a session under its own names.
    for kept in ["cycle", "session"] {
        let state = state.state_dir();
        fs::rename(
            state.join(format!("adapter-{kept}")),
            state.join(format!("github-{kept}")),
        )
        .unwrap();
    }
    for file in ["env.sh", "shim/gh", "lib/github-app.sh", "bin/gh"] {
        fs::write(th.join(file), "# of 2.1\n").unwrap();
    }
    fs::copy(root().join("host/labels.tsv"), th.join("lib/labels.tsv")).unwrap();
    fs::write(state.state(State::StoreDb), "").unwrap();
    // The install of 2.1 had its one read of the old control issue.
    fs::write(state.state(State::PauseCarried), "").unwrap();
    // The child of the served site becomes the one of the release.
    let site = h.serve_site(&site_world().release(NEW, &[]));
    let child = fs::read_to_string(th.join("libexec/tehas-adapter")).unwrap();
    release(&h, child.strip_prefix("#!/bin/sh\n").unwrap());
    adapter(&h, &th, "old", OLD_ADAPTER);
    fs::write(
        th.join("libexec").join(features::ADAPTER_COMPONENT),
        "2.1\n",
    )
    .unwrap();
    store(&h, &th);
    let current = th.join("current");
    fs::remove_file(&current).unwrap();
    symlink(format!("versions/{NEW}"), &current).unwrap();
    (h, site)
}

/// install.sh of current with the programs that stand on the host: no console
/// of the test's is named, and no socket of an adapter host.
fn install(h: &Host) -> Run {
    h.sh(&format!(
        "unset TEHAS_CONSOLE TEHAS_SETTINGS_CMD {}; exec '{}/current/install.sh'",
        features::ADAPTER_SOCK_VAR,
        h.home.display()
    ))
}

/// The folder 2.1 kept the token of a cycle in.
fn old_cycle(h: &Host) -> PathBuf {
    Home::new(&h.home).state_dir().join("github-cycle")
}

fn ids(h: &Host) -> Option<String> {
    fs::read_to_string(Home::new(&h.home).state(State::AccountIds)).ok()
}

/// The ids are on record, the release is installed, and the one adapter
/// program that was started is the release's.
fn went_through(h: &Host, r: &Run) {
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        asked(h),
        "new --child --socket console.sock --for acme/widget"
    );
    let pairs: String = ["alice", "tehas-bot[bot]"]
        .iter()
        .map(|l| format!("code-host {l} {}\n", uid(l)))
        .collect();
    assert_eq!(ids(h), Some(pairs));
    let tree = h.home.join("versions").join(NEW);
    for file in packed().into_iter().chain(["tehas-adapter", "console"]) {
        let file = Path::new("libexec").join(file);
        assert_eq!(
            fs::read(h.home.join(&file)).ok(),
            fs::read(tree.join(&file)).ok(),
            "{}",
            file.display()
        );
    }
    assert!(!old_cycle(h).exists());
    assert_eq!(h.calls("gh"), "", "the ids were asked of gh");
}

#[test]
fn the_update_from_2_1_records_the_ids_through_the_adapter_of_the_release() {
    let (h, _site) = from_2_1("from-2-1", &[]);
    let holds = settings_hold(&h, &h.home.join("current"));
    assert_eq!(holds.rc, 0, "{}", holds.out);
    let r = install(&h);
    went_through(&h, &r);
    // The shim goes. What 2.1's bootstrap.sh put in bin stays, for 2.1 runs
    // it through its shim when the update goes back to it.
    assert!(!h.home.join("shim").exists(), "{}", r.out);
    assert_eq!(
        fs::read_to_string(h.home.join("bin/gh")).ok().as_deref(),
        Some("# of 2.1\n"),
        "{}",
        r.out
    );
    // What install.sh left owed is done by the console it installed.
    write_exe(h.home.join("sandbox/build.sh"), "#!/bin/sh\necho built\n").unwrap();
    let r = h.sh(&format!(
        "unset TEHAS_CONSOLE TEHAS_SETTINGS_CMD; '{0}/libexec/update' --pending",
        h.home.display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(h.owed_steps(), "");
}

#[test]
fn the_update_from_2_1_records_the_ids_on_a_home_with_no_adapter_at_all() {
    let (h, _site) = from_2_1("from-2-1-bare", &[]);
    fs::remove_file(h.home.join("libexec/tehas-adapter")).unwrap();
    fs::remove_dir_all(h.home.join("libexec/adapter")).unwrap();
    let r = install(&h);
    went_through(&h, &r);
}

/// What 2.1 leaves of its app under names that 2.2 changed: the settings, the
/// key, the two files of the sign-in and the failures health counts. The names
/// are those of the tag v2.1.7, written out here and not taken from the table
/// that reads them (console/core/src/carry.rs).
#[test]
fn a_host_that_goes_from_2_1_to_this_release_keeps_its_app_and_its_key() {
    for named in [false, true] {
        let (mut h, _site) = from_2_1(
            if named {
                "from-2-1-key"
            } else {
                "from-2-1-app"
            },
            &[],
        );
        let conf = h.join("home/.config/tehas");
        fs::create_dir_all(&conf).unwrap();
        fs::set_permissions(&conf, fs::Permissions::from_mode(0o700)).unwrap();
        // 2.1 took the key from the file of the setting, where one is named.
        let key = if named {
            h.join("elsewhere.pem")
        } else {
            conf.join("github-app.pem")
        };
        let files = [
            key.clone(),
            conf.join("github-app.client-id"),
            conf.join("github-app.client-secret"),
        ];
        for file in &files {
            fs::write(file, "of 2.1\n").unwrap();
            fs::set_permissions(file, fs::Permissions::from_mode(0o600)).unwrap();
        }
        let failed = Home::new(&h.home).state_dir().join("github-failures");
        fs::write(&failed, format!("{}\tfail\n", now())).unwrap();
        let line = format!("TEHAS_GITHUB_APP_KEY={}", key.display());
        let mut set = lines(&old().join("instance.env"));
        assert!(set.contains(&"TEHAS_GITHUB_APP_ID=1".to_string()));
        set.push("TEHAS_GITHUB_RENEW_EVERY=240".to_string());
        set.extend(named.then_some(line));
        let set: Vec<&str> = set.iter().map(String::as_str).collect();
        instance(&mut h, &set);

        let r = install(&h);
        went_through(&h, &r);

        // The programs that stand on the host now. The check signs with the
        // app's key each time, whatever token is kept.
        h.stub("openssl", "cat >/dev/null; printf signature");
        h.stub(
            "curl",
            r#"cat >/dev/null
case "$*" in
*/installation) printf '{"id":174742089,"account":{"login":"acme"},"permissions":{"contents":"write","pull_requests":"write","issues":"read"}}' ;;
*/app) printf '{"slug":"tehas-bot"}' ;;
*) exit 22 ;;
esac"#,
        );
        let r = h.sh(&format!(
            "unset GH_TOKEN TEHAS_CONSOLE TEHAS_SETTINGS_CMD {}; '{}/bin/tehas' adapter check",
            features::ADAPTER_SOCK_VAR,
            h.home.display()
        ));
        has(&r.out, "app 1, installation ");
        has(&r.out, "acting as tehas-bot[bot]");
        has(&r.out, "installed here on acme/widget");
        has(
            &h.calls("openssl"),
            &format!("dgst -sha256 -sign {}", key.display()),
        );
        let said = |kind: &str, old: &str, new: &str| {
            has(&r.out, &format!("tehas: {kind} `{old}` is deprecated since 2.2: use `{new}`. The old name is still read; a later release ends that and says so one release ahead."));
        };
        said("setting", "TEHAS_GITHUB_APP_ID", "TEHAS_ADAPTER_APP_ID");
        if named {
            said("setting", "TEHAS_GITHUB_APP_KEY", "TEHAS_ADAPTER_APP_KEY");
        } else {
            said("file", "github-app.pem", "adapter-app.pem");
        }
        let r = h.sh(&format!(
            "unset TEHAS_CONSOLE TEHAS_SETTINGS_CMD; . '{}/lib/config.sh' && tehas_load && echo \"every=$TEHAS_ADAPTER_RENEW_EVERY\"",
            h.home.display()
        ));
        has(&r.out, "every=240");
        for (new, old) in [
            (tehas_core::plugin::CLIENT_ID_FILE, &files[1]),
            (tehas_core::plugin::CLIENT_SECRET_FILE, &files[2]),
        ] {
            assert_eq!(
                tehas_core::carry::readable(&conf.join(new)).as_ref(),
                Some(old)
            );
        }
        assert_eq!(
            tehas_core::adapter_fails::recent(&h.home, now()).count,
            1,
            "the failures 2.1 noted"
        );
        // The update renames nothing of the person's.
        for file in &files {
            assert_eq!(fs::read_to_string(file).unwrap(), "of 2.1\n");
        }
        assert!(!conf.join("adapter-app.pem").exists());
    }
}

/// A database as 2.1 left it, with the project on record, made by the store of
/// this build at `program`.
fn database_of_2_1(h: &Host, program: &Path) {
    let state = Home::new(&h.home);
    let db = state.state(State::StoreDb);
    fs::remove_file(&db).unwrap();
    fs::set_permissions(state.state_dir(), fs::Permissions::from_mode(0o700)).unwrap();
    let init =
        format!("init --version v2.1.3 --commit {COMMIT} --instance widget --repo acme/widget");
    for args in [init.as_str(), PIN] {
        let r = asks(h, program, args);
        assert_eq!(r.rc, 0, "{}", r.out);
    }
    // What schemas 36 to 39 added goes again.
    rusqlite::Connection::open(&db)
        .unwrap()
        .execute_batch(
            "ALTER TABLE poll_cost DROP COLUMN adapter;
             ALTER TABLE planning DROP COLUMN waits;
             ALTER TABLE planning DROP COLUMN event_id;
             ALTER TABLE planning DROP COLUMN epic_issue;
             ALTER TABLE planning_answers DROP COLUMN at;
             ALTER TABLE cycle_history DROP COLUMN fault_class;
             ALTER TABLE cycle_history DROP COLUMN retry;
             UPDATE meta SET value = '35' WHERE key = 'schema';
             PRAGMA user_version = 35;",
        )
        .unwrap();
    assert_eq!(asks(h, program, PIN).rc, 78);
}

/// The store `program` with `args`, over the home.
fn asks(h: &Host, program: &Path, args: &str) -> Run {
    h.sh(&format!("'{}' {args}", program.display()))
}

/// What the updater of 2.1 asks the release before it switches current. The
/// load alone, which a poll and a cycle run, takes every one of these lines.
#[test]
fn the_check_2_1_asks_refuses_a_pi_rukas_the_release_has_no_image_for() {
    let (mut h, _site) = from_2_1("from-2-1-follow", &[]);
    let tree = h.home.join("current");
    let commit = format!("commit:{}", "a".repeat(40));
    let old = lines(&old().join("instance.env"));
    for (follow, rc) in [
        ("release", 78),
        ("release:4", 78),
        ("release:1", 78),
        ("release:1.0", 78),
        ("release:2", 0),
        ("release:2.1", 78),
        ("release:3.0", 0),
        ("release:3.2", 0),
        ("branch:main", 0),
        (commit.as_str(), 0),
    ] {
        let line = format!("PI_RUKAS_FOLLOW={follow}");
        let mut set: Vec<&str> = old.iter().map(String::as_str).collect();
        set.push(&line);
        instance(&mut h, &set);
        let loads = h.sh(&format!(". '{}/lib/config.sh' && tehas_load", s(&tree)));
        assert_eq!(loads.rc, 0, "{follow}: {}", loads.out);
        let holds = settings_hold(&h, &tree);
        assert_eq!(holds.rc, rc, "{follow}: {}", holds.out);
        if rc == 0 {
            lacks(&holds.out, "PI_RUKAS_FOLLOW");
        } else {
            has(&holds.out, &format!("{line} follows "));
            let set = if follow.starts_with("release:1") || follow == "release:2.1" {
                "release:2.2"
            } else {
                "release:3.2"
            };
            has(&holds.out, &format!("; drop the line to follow the pin this release carries, or, on a host that runs 2.4 already, set PI_RUKAS_FOLLOW={set} ("));
        }
    }
}

/// A first update that was cut between its copies: the home has the console
/// of the release and `more` of its programs, and still the adapter and the
/// database of 2.1. The token 2.1 kept has five minutes left. The token
/// command of the home says the App is not installed on the release
/// repository, so the release read goes out as nobody (#5622).
fn cut(name: &str, more: &[&str]) -> (Host, Serve) {
    static STORE: Once = Once::new();
    let (h, site) = from_2_1(name, &["TEHAS_RELEASE_REPO=acme/widget"]);
    h.stand_token_command(ReleaseToken::NotInstalled);
    let th = &h.home;
    let store = th.join("current/libexec/store");
    link_exe(built::built("store", &STORE), &store).unwrap();
    database_of_2_1(&h, &store);
    for program in ["console", "update"].iter().chain(more) {
        let program = Path::new("libexec").join(program);
        copy_exe(th.join("current").join(&program), th.join(&program)).unwrap();
    }
    write_exe(
        th.join("current/host/sandbox/build.sh"),
        "#!/bin/sh\necho built\n",
    )
    .unwrap();
    // The labels are another case's.
    h.labels_put(&th.join("current/bin"), "");
    let kept = Home::new(th).token_dir(TokenDir::App);
    fs::write(kept.join("token.expires"), format!("{}\n", now() + 300)).unwrap();
    fs::write(kept.join("installation"), "acme 174742089\n").unwrap();
    let conf = h.join("home/.config/tehas");
    fs::create_dir_all(&conf).unwrap();
    fs::write(conf.join("github-app.pem"), "a key\n").unwrap();
    h.stub("openssl", "cat >/dev/null; printf signature");
    // The answer for the host's own token names no repository.
    h.stub(
        "curl",
        r#"cat >/dev/null
case "$*" in
*access_tokens*) printf '{"token":"ghs_fresh","expires_at":"%s"}' "$(date -u -d '+1 hour' +%FT%TZ)" ;;
*installation/repositories*) printf '{"repositories":[{"id":4001,"full_name":"acme/widget"}]}' ;;
*/repos/acme/widget) printf '{"id":4001}' ;;
*/app) printf '{"slug":"tehas-bot"}' ;;
*) exit 22 ;;
esac"#,
    );
    (h, site)
}

/// The next `tehas update`, which the updater of 2.1 says will finish it, in a
/// shell that names no token: it mints one, asks the adapter of current for
/// the ids and for the releases, and ends with the release installed.
fn finished_by_the_next(h: &Host) {
    let r = h.sh(&format!(
        "unset GH_TOKEN TEHAS_CONSOLE TEHAS_SETTINGS_CMD {}; '{}/libexec/update'",
        features::ADAPTER_SOCK_VAR,
        h.home.display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&h.calls("curl"), "access_tokens");
    assert!(ids(h).is_some(), "{}", r.out);
    assert!(!asked(h).contains("old"), "{}", asked(h));
    for socket in ["console.sock", "mcp.sock"] {
        has(&asked(h), &format!("new --child --socket {socket} --for "));
    }
    for program in ["tehas-adapter", "store"] {
        let program = Path::new("libexec").join(program);
        assert_eq!(
            fs::read(h.home.join(&program)).ok(),
            fs::read(h.home.join("current").join(&program)).ok()
        );
    }
    let r = asks(h, &h.home.join("libexec/store"), PIN);
    assert_eq!(r.rc, 0, "the database is migrated: {}", r.out);
    has(&r.out, "\"changed\":false");
}

#[test]
fn an_update_from_2_1_that_was_cut_between_its_copies_is_finished_by_the_next() {
    let (h, _site) = cut("from-2-1-cut", &[]);
    finished_by_the_next(&h);
}

/// The bot of a 1.x file, under its bare name with another id, is a person's
/// to settle. The update makes the app's token before it asks for the ids: the
/// token leaves the question standing, and the update stops on it.
#[test]
fn an_update_that_makes_its_token_first_still_stops_on_a_bare_pair_with_another_id() {
    let (h, _site) = cut("from-2-1-bare", &["store", "tehas-adapter"]);
    let bot = uid("tehas-bot[bot]");
    let stub = fs::read_to_string(h.join("bin/curl")).unwrap();
    let user = format!(
        "*/users/tehas-bot%5Bbot%5D) printf '{{\"login\":\"tehas-bot[bot]\",\"id\":{bot}}}' ;;\n*/app)"
    );
    write_exe(h.join("bin/curl"), stub.replacen("*/app)", &user, 1)).unwrap();
    let file = Home::new(&h.home).state(State::AccountIds);
    let had = "tehas-bot 4242\n";
    fs::write(&file, had).unwrap();
    let r = h.sh(&format!(
        "unset GH_TOKEN TEHAS_CONSOLE TEHAS_SETTINGS_CMD {}; '{}/libexec/update'",
        features::ADAPTER_SOCK_VAR,
        h.home.display()
    ));
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&h.calls("curl"), "tehas-bot%5Bbot%5D");
    has(
        &r.out,
        &format!("tehas: the bot tehas-bot[bot] has the user id {bot}; state/account-ids keeps 4242 under tehas-bot, which may be this bot or another account of that name, so nothing is recorded. Run console ids record"),
    );
    has(
        &r.out,
        &format!("tehas: the bot tehas-bot[bot] has the user id {bot}; state/account-ids keeps 4242 under tehas-bot, which may be this bot or another account of that name. Compare the new id with the one on an old comment that you know this bot wrote. If it is the same, or you made its app anew yourself, run tehas update --accept-id tehas-bot[bot]"),
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), had);
}

/// Cut after the store was copied: the store of the release stands before the
/// database of 2.1, which only the install migrates.
#[test]
fn an_update_from_2_1_that_was_cut_before_the_migration_is_finished_by_the_next() {
    let (h, _site) = cut("from-2-1-cut-store", &["store"]);
    finished_by_the_next(&h);
}

/// The adapter host of 2.1 answers no frame of this release: it closes the
/// connection. The token its updater kept is the one the ids are asked with,
/// and the host is asked nothing.
#[test]
fn the_update_from_2_1_behind_an_upstream_asks_the_old_host_for_no_token() {
    let (h, _site) = from_2_1(
        "from-2-1-upstream",
        &[
            "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
            "TEHAS_ADAPTER_UPSTREAM_SPKI=\"00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100\"",
            "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
            "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
        ],
    );
    fs::write(old_cycle(&h).join("token.upstream"), "1\n").unwrap();
    let sock = TestDir::short();
    let old = UnixListener::bind(sock.join(Socket::Cycle.name())).unwrap();
    let met = Arc::new(AtomicU32::new(0));
    let meets = met.clone();
    std::thread::spawn(move || {
        for caller in old.incoming() {
            meets.fetch_add(1, Ordering::SeqCst);
            drop(caller);
        }
    });
    let conf = h.join("home/.config/tehas");
    fs::create_dir_all(&conf).unwrap();
    fs::write(
        conf.join("adapter-sock.env"),
        format!("{}={}\n", features::ADAPTER_SOCK_VAR, sock.display()),
    )
    .unwrap();
    let r = install(&h);
    went_through(&h, &r);
    assert_eq!(met.load(Ordering::SeqCst), 0, "the host of 2.1 was asked");
}

#[test]
fn a_release_whose_adapter_lacks_its_component_installs_nothing_and_asks_nobody() {
    let (h, _site) = from_2_1("from-2-1-no-component", &[]);
    let tree = h.home.join("versions").join(NEW);
    fs::remove_file(tree.join("libexec").join(features::ADAPTER_COMPONENT)).unwrap();
    let r = install(&h);
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "this release carries no adapter component, libexec/adapter/adapter.wasm; remove this unpacked tree (the running programs are copies and go on), then unpack the release anew from its tarball or let tehas update --to its version download it again",
    );
    has(&r.out, "nothing was installed");
    assert_eq!(asked(&h), "");
    assert_eq!(ids(&h), None);
    assert!(h.home.join("shim/gh").exists(), "the home of 2.1 stands");
}
