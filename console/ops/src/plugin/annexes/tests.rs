//! The laws of the annex folders industry pushes (LAYOUT of
//! tehas-app/tehas-factory#4479): each refusal of the layout said as a
//! finding with its reason and leaving no embedded standing, a full
//! delivery of two annexes standing embedded, and an annex turned off
//! ending it. The trees are built on disk with this account's owner and
//! group and the modes industry pushes them with; another owner or group
//! is the seam of the uid and gid the reader is given.

use super::annexes::*;
use std::fs;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::path::Path;
use std::path::PathBuf;
use tehas_core::plugin::state::Refusal;
use tehas_core::sum::sha256_hex;
use tehas_core::testdir::TestDir;

const OBEYA: &str = "obeya";
const KANBAN: &str = "kanban";
const TAG: &str = "v1.1.0";
const RELEASE: &str = "1.1";
const REPO_ID: &str = "R_kgDOH3xk7c";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const OTHER_COMMIT: &str = "fedcba9876543210fedcba9876543210fedcba98";

/// A minisign public key file from `seed`, and its key_sha256.
fn key(seed: u8) -> (String, String) {
    let mut raw = b"Ed".to_vec();
    raw.extend((0u8..40).map(|b| b.wrapping_mul(7).wrapping_add(seed)));
    let text = format!(
        "untrusted comment: minisign public key {seed}\n{}\n",
        tehas_core::file::base64(&raw)
    );
    (text, sha256_hex(&raw))
}

/// The manifest of the embedded plugin `name` of `annex`.
fn manifest(annex: &str, name: &str) -> Vec<u8> {
    serde_json::to_vec_pretty(&serde_json::json!({
        "plugin": 2,
        "spec": "2.0.0-r8",
        "name": name,
        "label": "Panel",
        "asks": ["product"],
        "requires": {"tehas": "2.1", "annex": {annex: RELEASE}},
        "repo_id": REPO_ID,
        "commit": COMMIT,
    }))
    .unwrap()
}

/// One plugin root's files by their path in the root, its index written
/// over them.
fn root(annex: &str, name: &str) -> Vec<(String, Vec<u8>)> {
    let mut files = vec![
        (
            "dist/app.js".to_string(),
            format!("// {name}\n").into_bytes(),
        ),
        ("tehas-plugin.json".to_string(), manifest(annex, name)),
    ];
    files.sort();
    let index: String = files
        .iter()
        .map(|(p, b)| format!("{}  {p}\n", sha256_hex(b)))
        .collect();
    files.push(("tehas-package.sha256".to_string(), index.into_bytes()));
    files
}

/// The package digest of a root: the sha256 of its index.
fn digest(files: &[(String, Vec<u8>)]) -> String {
    let index = files.iter().find(|(p, _)| p == "tehas-package.sha256");
    sha256_hex(&index.unwrap().1)
}

/// A folder as industry pushes it: mode 700.
fn folder(path: &Path) {
    fs::create_dir_all(path).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}

/// A file as industry pushes it: mode 600.
fn file(path: &Path, bytes: &[u8]) {
    folder(path.parent().unwrap());
    fs::write(path, bytes).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
}

/// One plugin root's files, each a path in the root and its bytes.
type Files = [(String, Vec<u8>)];

/// One annex's folder pushed into `instance`: its key and each root.
fn push(instance: &Path, annex: &str, key_text: &str, roots: &[(&str, &Files)]) {
    let at = instance.join("annexes").join(annex);
    folder(&instance.join("annexes"));
    folder(&at);
    file(&at.join("key.pub"), key_text.as_bytes());
    folder(&at.join("plugin"));
    for (name, files) in roots {
        for (p, b) in *files {
            let path = at.join("plugin").join(name).join(p);
            let mut up = path.parent().unwrap().to_path_buf();
            while up != at {
                folder(&up);
                up = up.parent().unwrap().to_path_buf();
            }
            file(&path, b);
        }
    }
}

/// One vouched entry: the annex, its key digest and each record.
struct Entry<'a> {
    annex: &'a str,
    key_sha256: String,
    plugins: Vec<Record>,
}

/// One plugin record of an entry.
struct Record {
    name: String,
    repo_id: String,
    commit: String,
    package_sha256: String,
}

fn record(name: &str, package_sha256: &str) -> Record {
    Record {
        name: name.to_string(),
        repo_id: REPO_ID.to_string(),
        commit: COMMIT.to_string(),
        package_sha256: package_sha256.to_string(),
    }
}

/// Industry's vouched set pushed as `vouched.json`.
fn vouch(instance: &Path, entries: &[Entry]) {
    let mut set = serde_json::Map::new();
    for e in entries {
        let plugins: Vec<_> = e
            .plugins
            .iter()
            .map(|r| {
                serde_json::json!({"name": r.name, "repo_id": r.repo_id,
                                   "commit": r.commit, "package_sha256": r.package_sha256})
            })
            .collect();
        set.insert(
            e.annex.to_string(),
            serde_json::json!({"annex": e.annex, "tag": TAG,
                               "key_sha256": e.key_sha256, "plugins": plugins}),
        );
    }
    file(
        &instance.join("vouched.json"),
        serde_json::Value::Object(set).to_string().as_bytes(),
    );
}

/// The instance folder with two annexes delivered and vouched: obeya with
/// the panel and the board, kanban with the cards.
pub(super) fn world(name: &str) -> TestDir {
    let instance = TestDir::new(name);
    fs::set_permissions(instance.path(), fs::Permissions::from_mode(0o700)).unwrap();
    let (panel, board, cards) = (
        root(OBEYA, "panel"),
        root(OBEYA, "board"),
        root(KANBAN, "cards"),
    );
    let (obeya_key, obeya_sha) = key(1);
    let (kanban_key, kanban_sha) = key(2);
    push(
        &instance,
        OBEYA,
        &obeya_key,
        &[("panel", &panel), ("board", &board)],
    );
    push(&instance, KANBAN, &kanban_key, &[("cards", &cards)]);
    vouch(
        &instance,
        &[
            Entry {
                annex: OBEYA,
                key_sha256: obeya_sha,
                plugins: vec![
                    record("panel", &digest(&panel)),
                    record("board", &digest(&board)),
                ],
            },
            Entry {
                annex: KANBAN,
                key_sha256: kanban_sha,
                plugins: vec![record("cards", &digest(&cards))],
            },
        ],
    );
    instance
}

/// This account's uid, as the instance folder's owner answers it.
fn uid(instance: &Path) -> Option<u32> {
    Some(fs::metadata(instance).unwrap().uid())
}

/// This account's gid, as the instance folder's group answers it.
fn gid(instance: &Path) -> Option<u32> {
    Some(fs::metadata(instance).unwrap().gid())
}

/// The reader run over `instance` as the update runs it, as the account
/// `uid` of the group `gid`.
fn delivered_as(instance: &Path, uid: Option<u32>, gid: Option<u32>) -> Delivered {
    let (blessing, said) =
        super::vouched::held(instance, &tehas_core::plugin::vetted::Blessing::none(), uid);
    assert_eq!(said, None, "the vouched set reads");
    read(instance, &blessing, uid, gid)
}

fn delivered(instance: &Path) -> Delivered {
    delivered_as(instance, uid(instance), gid(instance))
}

/// The standing of `annex`'s plugin `name`: Ok embedded, Err why not.
fn standing<'a>(d: &'a Delivered, annex: &str, name: &str) -> &'a Result<Held, Refusal> {
    &d.plugins
        .iter()
        .find(|p| p.annex == annex && p.name == name)
        .unwrap_or_else(|| panic!("{annex} {name} is listed: {d:?}"))
        .standing
}

/// Every plugin of `annex` stands none, each reason and a finding of the
/// update naming `why`.
fn refused(d: &Delivered, annex: &str, why: &str) {
    let of: Vec<&Delivery> = d.plugins.iter().filter(|p| p.annex == annex).collect();
    assert!(!of.is_empty(), "{annex} is listed: {d:?}");
    for p in of {
        match &p.standing {
            Ok(_) => panic!("{annex} {} stands: {d:?}", p.name),
            Err(said) => assert!(said.contains(why), "{why} in {said}"),
        }
    }
    assert!(
        d.lines.iter().any(|l| l.contains(annex) && l.contains(why)),
        "a finding naming {why}: {:?}",
        d.lines
    );
}

/// The other annex was not touched: it still stands.
fn kanban_stands(d: &Delivered) {
    assert!(standing(d, KANBAN, "cards").is_ok(), "{d:?}");
}

fn at(instance: &Path, path: &str) -> PathBuf {
    instance.join("annexes").join(path)
}

/// The entry at `path` under `annexes/` as a reason shows it: quoted when
/// a name in it was read from the folder, below `plugin/`.
fn said(path: &str) -> String {
    if path.contains("/plugin/") {
        format!("\"annexes/{path}\"")
    } else {
        format!("annexes/{path}")
    }
}

fn chmod(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// A value in what a delivered package holds is in no line of the update and in
/// no standing of its annex. The line of one plugin alone quotes only names that
/// passed their grammar, and is made from the same type.
#[test]
fn a_value_in_a_refusal_of_an_annex_is_in_no_line() {
    let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
    let instance = world("annexes-masked");
    let index = format!("{}  dist/{token}\n", "a".repeat(64));
    let path = at(&instance, "obeya/plugin/panel/tehas-package.sha256");
    file(&path, index.as_bytes());
    let d = delivered(&instance);
    let line = "plugins: the annex obeya is refused";
    let said = d.lines.iter().find(|l| l.starts_with(line));
    let said = said.unwrap_or_else(|| panic!("{:?}", d.lines));
    assert!(!said.contains(&token[4..20]), "{said}");
    assert!(said.ends_with(": ***"), "{said}");
    refused(&d, OBEYA, "***");
    assert!(!format!("{d:?}").contains(&token[4..20]), "{d:?}");
    kanban_stands(&d);
}

#[test]
fn two_annexes_and_two_plugins_in_one_stand_embedded() {
    let instance = world("annexes-happy");
    let d = delivered(&instance);
    for (annex, name) in [(OBEYA, "panel"), (OBEYA, "board"), (KANBAN, "cards")] {
        let held = standing(&d, annex, name).as_ref().expect("it stands");
        assert_eq!(held.manifest_sha256, sha256_hex(&manifest(annex, name)));
        assert_eq!(held.package_sha256, digest(&root(annex, name)));
        assert!(
            d.lines.contains(&format!(
                "plugin {name} of the annex {annex}: stands embedded"
            )),
            "{:?}",
            d.lines
        );
    }
    let p = d.plugins.iter().find(|p| p.name == "panel").unwrap();
    assert_eq!((p.tag.as_str(), p.commit.as_str()), (TAG, COMMIT));
    assert!(
        d.lines
            .iter()
            .all(|l| !l.starts_with("plugins: ") && !l.contains("stands none")),
        "no finding: {:?}",
        d.lines
    );
}

#[test]
fn turning_an_annex_off_ends_its_standing() {
    let instance = world("annexes-off");
    assert!(standing(&delivered(&instance), OBEYA, "panel").is_ok());
    // Industry's order: the folder removed, the entry dropped, the update.
    fs::remove_dir_all(at(&instance, OBEYA)).unwrap();
    let (_, kanban_sha) = key(2);
    let cards = root(KANBAN, "cards");
    vouch(
        &instance,
        &[Entry {
            annex: KANBAN,
            key_sha256: kanban_sha,
            plugins: vec![record("cards", &digest(&cards))],
        }],
    );
    let d = delivered(&instance);
    assert!(d.plugins.iter().all(|p| p.annex != OBEYA), "{d:?}");
    assert!(
        d.lines.iter().all(|l| !l.starts_with("plugins: ")),
        "{:?}",
        d.lines
    );
    kanban_stands(&d);
}

#[test]
fn an_annex_folder_with_no_vouched_entry_is_not_read() {
    let instance = world("annexes-unvouched");
    // The entry dropped, the folder left: a finding, and nothing read.
    let (_, kanban_sha) = key(2);
    let cards = root(KANBAN, "cards");
    vouch(
        &instance,
        &[Entry {
            annex: KANBAN,
            key_sha256: kanban_sha,
            plugins: vec![record("cards", &digest(&cards))],
        }],
    );
    // Even a folder that could not be read at all is only named.
    chmod(&at(&instance, OBEYA), 0o777);
    let d = delivered(&instance);
    assert!(d.plugins.iter().all(|p| p.annex != OBEYA), "{d:?}");
    assert!(
        d.lines.contains(
            &r#"plugins: "annexes/obeya" has no vouched entry, and is not read"#.to_string()
        ),
        "{:?}",
        d.lines
    );
    // A name off the annex grammar is never an entry's.
    folder(&at(&instance, "Not_An_Annex"));
    let d = delivered(&instance);
    assert!(
        d.lines.contains(
            &r#"plugins: "annexes/Not_An_Annex" has no vouched entry, and is not read"#.to_string()
        ),
        "{:?}",
        d.lines
    );
    kanban_stands(&d);
}

#[test]
fn a_vouched_annex_with_no_folder_stands_none() {
    let instance = world("annexes-nofolder");
    fs::remove_dir_all(at(&instance, OBEYA)).unwrap();
    let d = delivered(&instance);
    refused(&d, OBEYA, "has no folder annexes/obeya");
    kanban_stands(&d);
    // No folder of annexes at all: every vouched annex says so.
    fs::remove_dir_all(instance.join("annexes")).unwrap();
    let d = delivered(&instance);
    refused(&d, OBEYA, "has no folder annexes/obeya");
    refused(&d, KANBAN, "has no folder annexes/kanban");
}

#[test]
fn a_tree_of_another_owner_is_refused() {
    // The seam: the reader is told it runs as another account, so every
    // folder and file of the tree is another owner's.
    let instance = world("annexes-owner");
    let other = uid(&instance).map(|u| u + 1);
    let blessing = super::vouched::held(
        &instance,
        &tehas_core::plugin::vetted::Blessing::none(),
        uid(&instance),
    )
    .0;
    let d = read(&instance, &blessing, other, gid(&instance));
    for annex in [OBEYA, KANBAN] {
        refused(&d, annex, "annexes is not owned by this account");
    }
    // No uid known: nothing is this account's.
    let d = read(&instance, &blessing, None, gid(&instance));
    refused(&d, OBEYA, "is not owned by this account");
}

#[test]
fn a_tree_of_the_right_user_and_another_group_is_refused() {
    // The seam: the reader is told it runs as this user of another group,
    // so every folder and file of the tree is this user's and another
    // group's (the layout: owned by the factory user and group).
    let instance = world("annexes-group");
    let (uid, other) = (uid(&instance), gid(&instance).map(|g| g + 1));
    let blessing = super::vouched::held(
        &instance,
        &tehas_core::plugin::vetted::Blessing::none(),
        uid,
    )
    .0;
    let d = read(&instance, &blessing, uid, other);
    for annex in [OBEYA, KANBAN] {
        refused(&d, annex, "annexes is not of this account's group");
    }
    // No gid known: nothing is this account's group.
    let d = read(&instance, &blessing, uid, None);
    refused(&d, OBEYA, "is not of this account's group");
}

#[test]
fn a_folder_or_file_writable_by_group_or_others_is_refused() {
    for (path, mode) in [
        ("obeya", 0o770),
        ("obeya", 0o707),
        ("obeya/plugin/panel/dist", 0o720),
        ("obeya/plugin/panel/dist", 0o702),
        ("obeya/plugin/panel/dist/app.js", 0o620),
        ("obeya/plugin/panel/dist/app.js", 0o602),
        ("obeya/key.pub", 0o660),
    ] {
        let instance = world("annexes-mode");
        chmod(&at(&instance, path), mode);
        let d = delivered(&instance);
        refused(
            &d,
            OBEYA,
            &format!("{} is writable by group or others", said(path)),
        );
        kanban_stands(&d);
    }
    // The folder of annexes itself.
    let instance = world("annexes-mode-top");
    chmod(&instance.join("annexes"), 0o777);
    let d = delivered(&instance);
    refused(&d, KANBAN, "annexes is writable by group or others");
}

#[test]
fn a_link_is_never_followed() {
    // A link as a folder, as a file, as key.pub, as the annex folder and
    // as the folder of annexes, each pointing at a good copy of itself.
    for path in [
        "obeya/plugin/panel/dist",
        "obeya/plugin/panel/dist/app.js",
        "obeya/key.pub",
        "obeya/plugin",
        "obeya",
    ] {
        let instance = world("annexes-link");
        let real = at(&instance, path);
        let copy = instance.join("copy");
        fs::rename(&real, &copy).unwrap();
        symlink(&copy, &real).unwrap();
        let d = delivered(&instance);
        refused(
            &d,
            OBEYA,
            &format!("{} is a symbolic link, and no link is followed", said(path)),
        );
        kanban_stands(&d);
    }
    let instance = world("annexes-link-top");
    let copy = instance.join("copy");
    fs::rename(instance.join("annexes"), &copy).unwrap();
    symlink(&copy, instance.join("annexes")).unwrap();
    let d = delivered(&instance);
    refused(
        &d,
        KANBAN,
        "annexes is a symbolic link, and no link is followed",
    );
}

#[test]
fn a_hard_linked_file_is_refused() {
    let instance = world("annexes-hardlink");
    let app = at(&instance, "obeya/plugin/panel/dist/app.js");
    fs::hard_link(&app, instance.join("elsewhere.js")).unwrap();
    let d = delivered(&instance);
    refused(
        &d,
        OBEYA,
        r#""annexes/obeya/plugin/panel/dist/app.js" is hard linked"#,
    );
    kanban_stands(&d);
}

#[test]
fn a_fifo_is_refused_and_never_opened() {
    for path in ["obeya/plugin/panel/dist/app.js", "obeya/key.pub"] {
        let instance = world("annexes-fifo");
        let p = at(&instance, path);
        fs::remove_file(&p).unwrap();
        let made = std::process::Command::new("mkfifo")
            .args(["-m", "600"])
            .arg(&p)
            .status()
            .unwrap();
        assert!(made.success());
        // A read that opened the pipe would wait here for a writer.
        let d = delivered(&instance);
        refused(
            &d,
            OBEYA,
            &format!("{} is not a regular file or folder", said(path)),
        );
        kanban_stands(&d);
    }
}

#[test]
fn a_plugin_root_holds_its_four_entries_and_nothing_else() {
    for (path, why) in [
        (
            "obeya/plugin/panel/notes.txt",
            r#""annexes/obeya/plugin/panel" holds "notes.txt""#,
        ),
        (
            "obeya/plugin/panel/prototype/oracle.json",
            r#""annexes/obeya/plugin/panel" holds "prototype""#,
        ),
        // A file the index does not name, in a folder a root may hold.
        (
            "obeya/plugin/panel/dist/extra.js",
            r#""dist/extra.js" is not in"#,
        ),
        ("obeya/notes.txt", r#"annexes/obeya holds "notes.txt""#),
        ("obeya/plugin/stray.json", "a file directly under plugin/"),
    ] {
        let instance = world("annexes-extra");
        file(&at(&instance, path), b"more\n");
        let d = delivered(&instance);
        refused(&d, OBEYA, why);
        kanban_stands(&d);
    }
}

#[test]
fn a_name_off_the_printable_set_is_refused_and_never_copied() {
    for path in [
        "obeya/no\u{1b}[31mtes\n.txt",
        "obeya/plugin/panel/dist/a\u{7f}.js",
        "obeya/plugin/panel/dist/\u{202e}sj.txt",
    ] {
        let instance = world("annexes-unprintable");
        file(&at(&instance, path), b"more\n");
        let d = delivered(&instance);
        refused(&d, OBEYA, "holds a name that is not printable");
        for line in &d.lines {
            assert!(
                !line.chars().any(|c| c.is_control() || c == '\u{202e}'),
                "{line:?}"
            );
        }
        kanban_stands(&d);
    }
}

#[test]
fn a_root_no_record_vouches_for_refuses_the_annex() {
    let instance = world("annexes-unrecorded");
    let extra = root(OBEYA, "extra");
    let (obeya_key, _) = key(1);
    push(&instance, OBEYA, &obeya_key, &[("extra", &extra)]);
    let d = delivered(&instance);
    refused(
        &d,
        OBEYA,
        r#""annexes/obeya/plugin/extra" has no record in the vouched entry"#,
    );
    kanban_stands(&d);
}

#[test]
fn an_index_that_differs_from_the_files_is_refused() {
    let instance = world("annexes-index");
    file(
        &at(&instance, "obeya/plugin/panel/dist/app.js"),
        b"changed\n",
    );
    let d = delivered(&instance);
    refused(
        &d,
        OBEYA,
        r#""dist/app.js" is not the digest tehas-package.sha256 names"#,
    );
    kanban_stands(&d);
}

#[test]
fn a_torn_root_stands_none_until_it_is_whole() {
    let instance = world("annexes-torn");
    // Caught half pushed: the index there, a file it names not yet.
    let app = at(&instance, "obeya/plugin/panel/dist/app.js");
    let whole = fs::read(&app).unwrap();
    fs::remove_file(&app).unwrap();
    let d = delivered(&instance);
    refused(
        &d,
        OBEYA,
        r#"tehas-package.sha256 names "dist/app.js", which the root lacks"#,
    );
    // The push finished: the next update reads it whole.
    file(&app, &whole);
    assert!(standing(&delivered(&instance), OBEYA, "panel").is_ok());
}

#[test]
fn over_the_caps_is_refused_before_it_is_read() {
    let instance = world("annexes-files");
    for n in 0..1024 {
        file(
            &at(&instance, &format!("obeya/plugin/panel/dist/f{n:04}.js")),
            b"1",
        );
    }
    let d = delivered(&instance);
    refused(&d, OBEYA, "annexes/obeya/plugin holds over 1024 files");
    kanban_stands(&d);
    let instance = world("annexes-bytes");
    // A sparse file past the cap: refused by its size, never read.
    let big = at(&instance, "obeya/plugin/panel/dist/app.js");
    fs::OpenOptions::new()
        .write(true)
        .open(&big)
        .unwrap()
        .set_len((64 << 20) + 1)
        .unwrap();
    let d = delivered(&instance);
    refused(&d, OBEYA, "annexes/obeya/plugin holds over 64 MiB");
    kanban_stands(&d);
}

/// The world with obeya's panel pushed anew holding `dist`, each a path
/// under `dist/` and its length in zero bytes, and vouched again: the
/// files are sparse, so a large one costs no disk.
fn panel_holding(name: &str, dist: &[(String, u64)]) -> TestDir {
    let instance = world(name);
    let base = at(&instance, "obeya/plugin/panel");
    fs::remove_dir_all(&base).unwrap();
    let mut index: Vec<(String, String)> = dist
        .iter()
        .map(|(p, n)| {
            let zeros = vec![0u8; usize::try_from(*n).unwrap()];
            (format!("dist/{p}"), sha256_hex(&zeros))
        })
        .collect();
    let m = manifest(OBEYA, "panel");
    index.push(("tehas-plugin.json".to_string(), sha256_hex(&m)));
    index.sort();
    let index: String = index.iter().map(|(p, s)| format!("{s}  {p}\n")).collect();
    file(&base.join("tehas-plugin.json"), &m);
    file(&base.join("tehas-package.sha256"), index.as_bytes());
    for (p, n) in dist {
        let path = base.join("dist").join(p);
        file(&path, b"");
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(*n)
            .unwrap();
    }
    let board = root(OBEYA, "board");
    let cards = root(KANBAN, "cards");
    vouch(
        &instance,
        &[
            Entry {
                annex: OBEYA,
                key_sha256: key(1).1,
                plugins: vec![
                    record("panel", &sha256_hex(index.as_bytes())),
                    record("board", &digest(&board)),
                ],
            },
            Entry {
                annex: KANBAN,
                key_sha256: key(2).1,
                plugins: vec![record("cards", &digest(&cards))],
            },
        ],
    );
    instance
}

/// The bytes under obeya's `plugin/` but the panel's `dist/`.
fn bytes_beside_dist(instance: &Path) -> u64 {
    let panel = at(instance, "obeya/plugin/panel");
    let board = at(instance, "obeya/plugin/board");
    let mut n = 0;
    for p in [
        panel.join("tehas-plugin.json"),
        panel.join("tehas-package.sha256"),
    ] {
        n += fs::metadata(p).unwrap().len();
    }
    for (p, _) in root(OBEYA, "board") {
        n += fs::metadata(board.join(p)).unwrap().len();
    }
    n
}

#[test]
fn the_caps_hold_at_their_exact_bounds() {
    // The board's three files, the panel's manifest and index: five
    // files beside the panel's dist/.
    let many =
        |n: usize| -> Vec<(String, u64)> { (0..n).map(|i| (format!("f{i:04}.js"), 1)).collect() };
    let d = delivered(&panel_holding("annexes-files-at", &many(1024 - 5)));
    assert!(standing(&d, OBEYA, "panel").is_ok(), "1024 files: {d:?}");
    let d = delivered(&panel_holding("annexes-files-past", &many(1024 - 4)));
    refused(&d, OBEYA, "annexes/obeya/plugin holds over 1024 files");
    kanban_stands(&d);
    // 64 MiB spread over four files: each read under what the cap has
    // left, the last ending on the bound or one byte past it.
    let spread = |extra: u64| -> TestDir {
        let names =
            |n: u64| -> Vec<(String, u64)> { (0..4).map(|i| (format!("b{i}.js"), n)).collect() };
        let probe = panel_holding("annexes-bytes-probe", &names(0));
        let left = (64 << 20) - bytes_beside_dist(&probe);
        let mut dist = names(left / 4);
        dist[3].1 = left - 3 * (left / 4) + extra;
        panel_holding("annexes-bytes", &dist)
    };
    let d = delivered(&spread(0));
    assert!(standing(&d, OBEYA, "panel").is_ok(), "64 MiB: {d:?}");
    let d = delivered(&spread(1));
    refused(&d, OBEYA, "annexes/obeya/plugin holds over 64 MiB");
    kanban_stands(&d);
}

#[test]
fn a_missing_key_or_one_of_another_key_is_refused() {
    let instance = world("annexes-nokey");
    fs::remove_file(at(&instance, "obeya/key.pub")).unwrap();
    let d = delivered(&instance);
    refused(&d, OBEYA, "annexes/obeya holds no key.pub");
    kanban_stands(&d);
    let instance = world("annexes-otherkey");
    let (other, _) = key(9);
    file(&at(&instance, "obeya/key.pub"), other.as_bytes());
    let d = delivered(&instance);
    refused(&d, OBEYA, "another release key");
    kanban_stands(&d);
}

#[test]
fn a_record_that_differs_from_the_root_stands_none() {
    for (field, value, why) in [
        ("package_sha256", "c".repeat(64), "package_sha256 differs"),
        ("repo_id", "R_other".to_string(), "repo_id differs"),
        ("commit", OTHER_COMMIT.to_string(), "commit differs"),
    ] {
        let instance = world("annexes-record");
        let (_, obeya_sha) = key(1);
        let (_, kanban_sha) = key(2);
        let (panel, board, cards) = (
            root(OBEYA, "panel"),
            root(OBEYA, "board"),
            root(KANBAN, "cards"),
        );
        // One entry names one repository and one commit: every record of
        // obeya changes with the field.
        let mut records = vec![
            record("panel", &digest(&panel)),
            record("board", &digest(&board)),
        ];
        let changed = if field == "package_sha256" { 1 } else { 2 };
        for r in records.iter_mut().take(changed) {
            match field {
                "repo_id" => r.repo_id = value.clone(),
                "commit" => r.commit = value.clone(),
                _ => r.package_sha256 = value.clone(),
            }
        }
        vouch(
            &instance,
            &[
                Entry {
                    annex: OBEYA,
                    key_sha256: obeya_sha,
                    plugins: records,
                },
                Entry {
                    annex: KANBAN,
                    key_sha256: kanban_sha,
                    plugins: vec![record("cards", &digest(&cards))],
                },
            ],
        );
        let d = delivered(&instance);
        let said = standing(&d, OBEYA, "panel").as_ref().expect_err(field);
        assert!(said.contains(why), "{field}: {said}");
        assert!(
            d.lines.iter().any(
                |l| l.starts_with("plugin panel of the annex obeya: stands none")
                    && l.contains(why)
            ),
            "{field}: {:?}",
            d.lines
        );
        let p = d.plugins.iter().find(|p| p.name == "panel").unwrap();
        if field == "commit" {
            assert_eq!(p.commit, OTHER_COMMIT, "the row shows what was vouched");
        }
        kanban_stands(&d);
    }
}

#[test]
fn a_vouched_plugin_the_folder_lacks_stands_none() {
    let instance = world("annexes-lacks");
    fs::remove_dir_all(at(&instance, "obeya/plugin/board")).unwrap();
    let d = delivered(&instance);
    assert!(standing(&d, OBEYA, "panel").is_ok());
    let said = standing(&d, OBEYA, "board").as_ref().err().unwrap();
    assert!(said.contains("delivered no plugin board"), "{said}");
}

/// Each `(what, reasons)` whose reason holding `said` is 200 characters or
/// more or shows no quoted name, with its length.
fn not_cut(cases: &[(&str, &str, Vec<String>)]) -> Vec<String> {
    let mut out = Vec::new();
    for (what, said, lines) in cases {
        match lines.iter().find(|l| l.contains(said)) {
            None => out.push(format!("{what}: no reason holds {said}: {lines:?}")),
            Some(l) if l.chars().count() >= 200 || !l.contains('"') => {
                out.push(format!("{what}: {} characters", l.chars().count()))
            }
            Some(_) => {}
        }
    }
    out
}

/// The reasons of `instance`: each plugin's standing and each line.
fn reasons(instance: &Path) -> Vec<String> {
    let d = delivered(instance);
    let mut out: Vec<String> = d
        .plugins
        .into_iter()
        .filter_map(|p| p.standing.err().map(|why| why.to_string()))
        .collect();
    out.extend(d.lines);
    out
}

#[test]
fn a_long_name_on_disk_is_shown_cut_and_quoted() {
    let long = "a".repeat(255);
    let mut cases = Vec::new();
    for (what, path, said) in [
        (
            "an annex folder no entry names",
            long.clone(),
            "has no vouched entry",
        ),
        (
            "an entry of the annex folder",
            format!("obeya/{long}"),
            "an annex folder holds only",
        ),
        (
            "an entry of a root",
            format!("obeya/plugin/panel/{long}"),
            "a plugin root holds only",
        ),
        (
            "a file under plugin/",
            format!("obeya/plugin/{long}"),
            "directly under plugin/",
        ),
    ] {
        let instance = world("annexes-long");
        file(&at(&instance, &path), b"more\n");
        cases.push((what, said, reasons(&instance)));
    }
    let instance = world("annexes-long");
    file(&at(&instance, &format!("obeya/plugin/{long}/x")), b"more\n");
    cases.push(("a root with no record", "no record", reasons(&instance)));
    let instance = world("annexes-long");
    let deep = at(&instance, &format!("obeya/plugin/panel/dist/{long}"));
    file(&deep, b"more\n");
    chmod(&deep, 0o666);
    cases.push(("a file writable by others", "writable", reasons(&instance)));
    let faults = not_cut(&cases);
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_zero_width_character_in_a_name_is_shown_escaped() {
    let instance = world("annexes-zero-width");
    file(&at(&instance, "obeya/plugin/panel/a\u{200b}b"), b"more\n");
    let d = delivered(&instance);
    refused(&d, OBEYA, r#"holds "a\u{200b}b""#);
    assert!(
        d.lines.iter().all(|l| !l.contains('\u{200b}')),
        "{:?}",
        d.lines
    );
}

#[test]
fn a_long_path_keeps_the_entry_at_fault() {
    let long = "a".repeat(255);
    let mut got = Vec::new();
    let instance = world("annexes-long-tail");
    let x = at(&instance, &format!("obeya/plugin/panel/dist/{long}/x.js"));
    file(&x, b"more\n");
    chmod(x.parent().unwrap(), 0o755);
    chmod(&x, 0o666);
    let why = reasons(&instance);
    if !why.iter().any(|e| e.contains("x.js\" is writable")) {
        got.push(format!("writable: {why:?}"));
    }
    let instance = world("annexes-long-tail");
    let y = at(&instance, &format!("obeya/plugin/panel/dist/{long}/y.js"));
    file(&at(&instance, "obeya/plugin/panel/dist/z.js"), b"more\n");
    fs::create_dir_all(y.parent().unwrap()).unwrap();
    chmod(y.parent().unwrap(), 0o755);
    symlink(at(&instance, "obeya/plugin/panel/dist/z.js"), &y).unwrap();
    let why = reasons(&instance);
    if !why.iter().any(|e| e.contains("y.js\" is a symbolic link")) {
        got.push(format!("link: {why:?}"));
    }
    assert!(got.is_empty(), "{got:#?}");
}

#[test]
fn a_blank_looking_name_is_shown_escaped() {
    let instance = world("annexes-blank");
    file(&at(&instance, "obeya/plugin/panel/a\u{2800}b"), b"more\n");
    let d = delivered(&instance);
    refused(&d, OBEYA, r#"holds "a\u{2800}b""#);
}

/// Characters that print wide, each set before each fault of a malformed
/// index line: the package reader's law has the same table.
const WIDE: [char; 5] = ['\u{301}', '\u{3000}', '\u{e000}', '\u{200b}', '\u{2800}'];
const FAULTS: [(&str, &str); 3] = [("\u{1b}x", r"\u{1b}x"), ("/../x", "/../x"), ("\\x", r"\\x")];

#[test]
fn a_fault_after_wide_characters_shows_in_the_annex_walk() {
    let sum = sha256_hex(b"x");
    let mut got = Vec::new();
    for c in WIDE {
        for (fault, escaped) in FAULTS {
            let instance = world("annexes-wide");
            let index = at(&instance, "obeya/plugin/panel/tehas-package.sha256");
            let mut bytes =
                format!("{sum}  dist/{}{fault}\n", c.to_string().repeat(20)).into_bytes();
            bytes.extend(fs::read(&index).unwrap());
            file(&index, &bytes);
            let said = reasons(&instance);
            match said.iter().find(|l| l.contains("not sha256sum's")) {
                Some(l) if l.contains(escaped) && !l.contains(c) => {}
                l => got.push(format!("{} before {escaped}: {l:?}", c.escape_unicode())),
            }
        }
    }
    assert!(got.is_empty(), "{got:#?}");
}

/// An annex name longer than the cut prints quoted and cut in every line
/// of the update, as the package reader prints it: with no folder, with a
/// vouched plugin the folder lacks, beside one that stands, and in the
/// walk of its folder.
#[test]
fn a_long_annex_name_is_shown_cut_in_every_line() {
    let long = "a".repeat(60);
    let lines = |name: &str, deliver: bool, stray: &[&str]| {
        let instance = TestDir::new(name);
        fs::set_permissions(instance.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let panel = root(&long, "panel");
        let (text, sha) = key(3);
        if deliver {
            push(&instance, &long, &text, &[("panel", &panel)]);
        } else {
            folder(&instance.join("annexes"));
        }
        for s in stray {
            file(&at(&instance, &format!("{long}/{s}")), b"more\n");
        }
        vouch(
            &instance,
            &[Entry {
                annex: &long,
                key_sha256: sha,
                plugins: vec![
                    record("panel", &digest(&panel)),
                    record("board", &digest(&panel)),
                ],
            }],
        );
        let d = delivered(&instance);
        let mut out: Vec<String> = d
            .plugins
            .into_iter()
            .filter_map(|p| p.standing.err().map(|why| why.to_string()))
            .collect();
        out.extend(d.lines);
        out
    };
    let mut got = Vec::new();
    for (what, said) in [
        ("no folder", lines("annexes-long-name-none", false, &[])),
        (
            "a plugin the folder lacks",
            lines("annexes-long-name-lacks", true, &[]),
        ),
        (
            "a stray entry",
            lines("annexes-long-name-stray", true, &["x"]),
        ),
        (
            "a stray entry of a root",
            lines("annexes-long-name-root", true, &["plugin/panel/x"]),
        ),
    ] {
        if said.is_empty() {
            got.push(format!("{what}: no line"));
        }
        for l in said {
            let run = l
                .split(|c: char| !c.is_ascii_alphanumeric())
                .map(str::len)
                .max()
                .unwrap_or(0);
            if run > 48 || !l.contains('…') {
                got.push(format!("{what}: {l}"));
            }
        }
    }
    assert!(got.is_empty(), "{got:#?}");
}
