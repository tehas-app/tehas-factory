//! The laws of the embedded standing (std4 §3a and §11, decision 424;
//! tehas-app/tehas-factory#4479): the package reader, industry's vouched
//! set as the second feeder of the blessing source, and the standing
//! itself. The packages and answers are built here from fixed bytes: no
//! real key, no network, no disk.

use super::super::{Blessing, WhichCase};
use super::*;
use serde_json::json;

const ANNEX: &str = "obeya";
const TAG: &str = "v1.1.0";
const RELEASE: &str = "1.1";
const REPO_ID: &str = "R_kgDOH3xk7c";
/// The same repository's numeric id, as `api/plugins-blessed` names it.
const REPO_NUMERIC_ID: &str = "1468331042";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// A minisign public key file: its comment and the base64 of 42 bytes.
fn key_file(comment: &str, ending: &str) -> String {
    let mut raw = b"Ed".to_vec();
    raw.extend((0u8..40).map(|b| b.wrapping_mul(7)));
    format!(
        "untrusted comment: {comment}{ending}{}{ending}",
        crate::file::base64(&raw)
    )
}

fn key() -> String {
    key_file("minisign public key 0123456789ABCDEF", "\n")
}

/// The manifest of an embedded plugin `name`, with `asks` and the extra
/// fields of `more`.
fn manifest(name: &str, asks: &[&str], more: &str) -> Vec<u8> {
    let more: serde_json::Map<String, serde_json::Value> =
        serde_json::from_str(more).expect("an object");
    let mut m = json!({
        "plugin": 2,
        "spec": "2.0.0-r8",
        "name": name,
        "label": "Panel",
        "asks": asks,
        "requires": {"tehas": "2.1", "annex": {ANNEX: RELEASE}},
        "repo_id": REPO_ID,
        "commit": COMMIT,
    });
    for (k, v) in &more {
        m[k] = v.clone();
    }
    serde_json::to_vec_pretty(&m).expect("json")
}

/// One root's files, its index written over them, each path under
/// `plugin/<name>/`.
fn root_files(name: &str, files: &[(&str, &[u8])]) -> Vec<(String, Vec<u8>)> {
    let mut sorted: Vec<&(&str, &[u8])> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let index: String = sorted
        .iter()
        .map(|(p, b)| format!("{}  {p}\n", sha256_hex(b)))
        .collect();
    let mut out: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(p, b)| (format!("plugin/{name}/{p}"), b.to_vec()))
        .collect();
    out.push((format!("plugin/{name}/{INDEX}"), index.into_bytes()));
    out
}

/// The panel plugin: a manifest, a page of `dist/` and a skill.
fn panel(dist: &[u8], skill: &[u8]) -> Vec<(String, Vec<u8>)> {
    let m = manifest(
        "panel",
        &["product", "skill:guide"],
        &json!({"skills": ["skills/guide/SKILL.md"]}).to_string(),
    );
    root_files(
        "panel",
        &[
            (MANIFEST, &m),
            ("dist/app.js", dist),
            ("skills/guide/SKILL.md", skill),
        ],
    )
}

/// The board plugin, which asks the families an admin grants by hand on
/// any other plugin.
fn board() -> Vec<(String, Vec<u8>)> {
    let m = manifest(
        "board",
        &[
            "product",
            "answer:board",
            "phase:review",
            "hook:before:cycle.started",
        ],
        &json!({"hooks": [{"at": "hook:before:cycle.started", "entry": "dist/hook/before.js"}]})
            .to_string(),
    );
    root_files(
        "board",
        &[
            (MANIFEST, &m),
            ("dist/hook/before.js", b"export default 1;\n"),
        ],
    )
}

/// The relay adapter, with its origin and its route table.
fn relay(origin: &str) -> Vec<(String, Vec<u8>)> {
    let m = manifest(
        "relay",
        &["http", "feed:advisories"],
        &json!({
            "kind": "adapter",
            "runtime": "component",
            "adapter": {
                "world": manifest::adapter_world("1.0.0"),
                "component": "dist/wasm/relay.wasm",
                "realms": ["code-host"],
                "ports": ["https"],
                "credential": "token"
            },
            "origins": {"api": {
                "url": origin, "credential": false, "methods": ["GET"],
                "body": "bounded(65536)"
            }}
        })
        .to_string(),
    );
    root_files(
        "relay",
        &[
            (MANIFEST, &m),
            ("dist/routes.json", b"{\"mapping\":1}"),
            ("dist/wasm/relay.wasm", b"\0asm"),
        ],
    )
}

fn package_of(roots: &[Vec<(String, Vec<u8>)>]) -> Vec<(String, Vec<u8>)> {
    let mut files = vec![("obeya".to_string(), b"the annex's own program".to_vec())];
    for r in roots {
        files.extend(r.iter().cloned());
    }
    files
}

fn read(files: &[(String, Vec<u8>)]) -> Package {
    Package::read(ANNEX, TAG, RELEASE, &key(), files).expect("the package reads")
}

fn digest_of(package: &Package, name: &str) -> String {
    package
        .roots
        .iter()
        .find(|r| r.name == name)
        .expect("the root")
        .package_sha256
        .clone()
}

/// Industry's answer vouching for every root of the package as read, a
/// JSON value a law changes field by field.
macro_rules! answer_for {
    ($package:expr) => {{
        let package: &Package = $package;
        let plugins: Vec<_> = package
            .roots
            .iter()
            .map(|r| {
                json!({"name": r.name, "repo_id": REPO_ID, "commit": COMMIT,
                       "package_sha256": r.package_sha256})
            })
            .collect();
        json!({ANNEX: {"annex": ANNEX, "tag": TAG,
                       "key_sha256": key_sha256(&key()).expect("key"),
                       "plugins": plugins}})
    }};
}

fn vouched(answer: &str) -> Blessing {
    Blessing::none()
        .with_vouched(answer.as_bytes())
        .expect("the answer reads")
}

fn standing<'a>(b: &Blessing, p: &'a Package, name: &str) -> Result<Standing<'a>, String> {
    b.standing(true, p, name)
}

#[test]
fn two_plugins_in_one_package_each_stand_on_their_own_root() {
    let files = package_of(&[panel(b"app", b"# Guide\n"), board()]);
    let package = read(&files);
    assert_eq!(package.names(), ["board", "panel"]);
    assert_ne!(digest_of(&package, "board"), digest_of(&package, "panel"));
    let blessing = vouched(&answer_for!(&package).to_string());
    for name in ["board", "panel"] {
        let s = standing(&blessing, &package, name).expect("each stands");
        assert_eq!(s.manifest.name, name);
    }
    // A record for one root never stands for the other.
    let mut answer = answer_for!(&package);
    answer[ANNEX]["plugins"]
        .as_array_mut()
        .unwrap()
        .retain(|p| p["name"] == "panel");
    let blessing = vouched(&answer.to_string());
    assert!(standing(&blessing, &package, "panel").is_ok());
    assert!(standing(&blessing, &package, "board").is_err());
}

#[test]
fn the_package_digest_is_the_sha256_of_the_roots_own_index() {
    let files = panel(b"app", b"# Guide\n");
    let index = &files.iter().find(|(p, _)| p.ends_with(INDEX)).unwrap().1;
    let package = read(&files);
    assert_eq!(digest_of(&package, "panel"), sha256_hex(index));
}

#[test]
fn a_prototype_is_never_read_into_the_package_nor_the_digest() {
    let plain = read(&panel(b"app", b"# Guide\n"));
    let mut with = panel(b"app", b"# Guide\n");
    with.push(("plugin/panel/prototype/index.html".into(), b"<p>".to_vec()));
    with.push((
        "plugin/panel/prototype/oracle/world.json".into(),
        b"{}".to_vec(),
    ));
    let package = read(&with);
    assert_eq!(digest_of(&package, "panel"), digest_of(&plain, "panel"));
    let root = &package.roots[0];
    assert!(root.files.iter().all(|(p, _)| !p.starts_with(PROTOTYPE)));
    // The vouch for the package without the prototype stands for it.
    let blessing = vouched(&answer_for!(&plain).to_string());
    assert!(standing(&blessing, &package, "panel").is_ok());
    // An index that names a prototype file names what the package does
    // not hold, and the package is refused.
    let m = manifest(
        "panel",
        &["product", "skill:guide"],
        &json!({"skills": ["skills/guide/SKILL.md"]}).to_string(),
    );
    let mut named = root_files(
        "panel",
        &[
            (MANIFEST, &m),
            ("dist/app.js", b"app"),
            ("prototype/index.html", b"<p>"),
            ("skills/guide/SKILL.md", b"# Guide\n"),
        ],
    );
    named.retain(|(p, _)| !p.contains("/prototype/") || p.ends_with("index.html"));
    let err = Package::read(ANNEX, TAG, RELEASE, &key(), &named)
        .err()
        .unwrap();
    assert!(
        err.iter().any(|e| e.contains("prototype/index.html")),
        "{err:?}"
    );
}

#[test]
fn a_changed_manifest_skill_or_dist_byte_breaks_the_match() {
    let package = read(&panel(b"app", b"# Guide\n"));
    let blessing = vouched(&answer_for!(&package).to_string());
    assert!(standing(&blessing, &package, "panel").is_ok());
    // Each change is indexed again, so the package reads, under a digest
    // the vouch does not name.
    let dist = read(&panel(b"apq", b"# Guide\n"));
    let skill = read(&panel(b"app", b"# Guidf\n"));
    let label = {
        let m = manifest(
            "panel",
            &["product", "skill:guide"],
            &json!({"skills": ["skills/guide/SKILL.md"], "label": "Panem"}).to_string(),
        );
        read(&root_files(
            "panel",
            &[
                (MANIFEST, &m),
                ("dist/app.js", b"app"),
                ("skills/guide/SKILL.md", b"# Guide\n"),
            ],
        ))
    };
    for changed in [&dist, &skill, &label] {
        assert_ne!(digest_of(changed, "panel"), digest_of(&package, "panel"));
        assert!(standing(&blessing, changed, "panel").is_err());
    }
    // A byte changed and not indexed again refuses the package itself.
    let mut files = panel(b"app", b"# Guide\n");
    for (p, b) in files.iter_mut() {
        if p.ends_with("dist/app.js") {
            *b = b"apq".to_vec();
        }
    }
    let err = Package::read(ANNEX, TAG, RELEASE, &key(), &files)
        .err()
        .unwrap();
    assert!(err.iter().any(|e| e.contains("dist/app.js")), "{err:?}");
}

#[test]
fn the_index_must_name_every_file_of_the_root_and_nothing_else() {
    let mut extra = panel(b"app", b"# Guide\n");
    extra.push(("plugin/panel/dist/late.js".into(), b"late".to_vec()));
    let err = Package::read(ANNEX, TAG, RELEASE, &key(), &extra)
        .err()
        .unwrap();
    assert!(
        err.iter()
            .any(|e| e.contains(r#""dist/late.js" is not in"#)),
        "{err:?}"
    );
    let mut short = panel(b"app", b"# Guide\n");
    short.retain(|(p, _)| !p.ends_with("dist/app.js"));
    let err = Package::read(ANNEX, TAG, RELEASE, &key(), &short)
        .err()
        .unwrap();
    assert!(err.iter().any(|e| e.contains("the root lacks")), "{err:?}");
    let mut none = panel(b"app", b"# Guide\n");
    none.retain(|(p, _)| !p.ends_with(INDEX));
    assert!(Package::read(ANNEX, TAG, RELEASE, &key(), &none).is_err());
}

#[test]
fn an_index_off_the_sha256sum_form_is_refused() {
    let files = panel(b"app", b"# Guide\n");
    let index = String::from_utf8(
        files
            .iter()
            .find(|(p, _)| p.ends_with(INDEX))
            .unwrap()
            .1
            .clone(),
    )
    .unwrap();
    let mut lines: Vec<&str> = index.lines().collect();
    lines.reverse();
    let unsorted = format!("{}\n", lines.join("\n"));
    let doubled = format!("{index}{}\n", index.lines().next().unwrap());
    for bad in [
        index.trim_end().to_string(),
        index.replace("  ", " "),
        index.to_uppercase(),
        unsorted,
        doubled,
        format!("{index}\n"),
    ] {
        let mut f = files.clone();
        for (p, b) in f.iter_mut() {
            if p.ends_with(INDEX) {
                *b = bad.clone().into_bytes();
            }
        }
        assert!(
            Package::read(ANNEX, TAG, RELEASE, &key(), &f).is_err(),
            "{bad:?}"
        );
    }
}

#[test]
fn a_malformed_index_line_is_shown_cut() {
    let mut files = panel(b"app", b"# Guide\n");
    for (p, b) in files.iter_mut() {
        if p.ends_with(INDEX) {
            *b = format!("{}\n", "x".repeat(100_000)).into_bytes();
        }
    }
    let Err(why) = Package::read(ANNEX, TAG, RELEASE, &key(), &files) else {
        panic!("refused");
    };
    let line = why
        .iter()
        .find(|e| e.contains("not sha256sum's"))
        .expect("the malformed line is said");
    assert!(line.chars().count() < 200, "{} characters", line.len());
}

#[test]
fn the_layout_of_the_plugin_folder_is_held() {
    let good = panel(b"app", b"# Guide\n");
    let refused = |extra: (&str, &[u8])| {
        let mut f = good.clone();
        f.push((extra.0.to_string(), extra.1.to_vec()));
        Package::read(ANNEX, TAG, RELEASE, &key(), &f).is_err()
    };
    assert!(refused(("plugin/README.md", b"x")), "a file under plugin/");
    assert!(refused(("plugin/panel/src/main.rs", b"x")), "src in a root");
    assert!(refused(("plugin/panel/../escape", b"x")), "a climbing path");
    assert!(refused(("plugin/panel//dist/x", b"x")), "an empty part");
    assert!(refused(("plugin/panel/dist\\x", b"x")), "a backslash");
    assert!(
        refused(("plugin/panel/dist/app.js", b"app")),
        "a path twice"
    );
    assert!(
        refused(("plugin/Panel/x", b"x")),
        "a root off the name grammar"
    );
    assert!(
        refused(("plugin/other/prototype/x", b"x")),
        "a root of only a prototype"
    );
    // The annex's own files are not the reader's.
    let mut f = good.clone();
    f.push(("bin/obeya".into(), b"x".to_vec()));
    assert!(Package::read(ANNEX, TAG, RELEASE, &key(), &f).is_ok());
}

#[test]
fn the_manifest_is_read_under_the_annex_and_its_release() {
    let files = panel(b"app", b"# Guide\n");
    // A release that is not the major and minor of the tag.
    assert!(Package::read(ANNEX, "v1.2.0", RELEASE, &key(), &files).is_err());
    // Another release than the one the manifest names.
    assert!(Package::read(ANNEX, TAG, "1.2", &key(), &files).is_err());
    // Another annex than the one the manifest names.
    assert!(Package::read("kanban", TAG, RELEASE, &key(), &files).is_err());
    // A manifest with no built from fields.
    let m = String::from_utf8(manifest("panel", &["product"], &json!({}).to_string())).unwrap();
    let bare: serde_json::Value = serde_json::from_str(&m).unwrap();
    let mut bare = bare.as_object().unwrap().clone();
    bare.remove("repo_id");
    let bytes = serde_json::to_vec(&bare).unwrap();
    let f = root_files("panel", &[(MANIFEST, &bytes), ("dist/app.js", b"app")]);
    let err = Package::read(ANNEX, TAG, RELEASE, &key(), &f)
        .err()
        .unwrap();
    assert!(err.iter().any(|e| e.contains("no repo_id")), "{err:?}");
    // Skills held that the manifest does not name.
    let m = manifest("panel", &["product"], &json!({}).to_string());
    let f = root_files(
        "panel",
        &[(MANIFEST, &m), ("skills/guide/SKILL.md", b"# Guide\n")],
    );
    assert!(Package::read(ANNEX, TAG, RELEASE, &key(), &f).is_err());
}

#[test]
fn a_manifest_version_off_the_annex_release_refuses_the_package_whole() {
    let m = manifest(
        "board",
        &["product"],
        &json!({"version": "9.9.9"}).to_string(),
    );
    let board = root_files("board", &[(MANIFEST, &m)]);
    let files = package_of(&[panel(b"app", b"# Guide\n"), board]);
    let err = Package::read(ANNEX, TAG, RELEASE, &key(), &files)
        .err()
        .expect("the package is refused");
    assert!(
        err.iter()
            .any(|e| e.contains("version \"9.9.9\": not the annex release 1.1")),
        "{err:?}"
    );
}

#[test]
fn two_roots_of_two_commits_refuse_the_package() {
    let other = "fedcba9876543210fedcba9876543210fedcba98";
    let m = manifest("board", &["product"], &json!({"commit": other}).to_string());
    let board = root_files("board", &[(MANIFEST, &m)]);
    let files = package_of(&[panel(b"app", b"# Guide\n"), board]);
    let err = Package::read(ANNEX, TAG, RELEASE, &key(), &files)
        .err()
        .unwrap();
    assert!(err.iter().any(|e| e.contains("two commits")), "{err:?}");
}

#[test]
fn two_key_files_differing_only_in_comment_or_line_ending_give_one_key_sha256() {
    let lf = key_sha256(&key_file("minisign public key 0123456789ABCDEF", "\n")).unwrap();
    let crlf = key_sha256(&key_file("minisign public key 0123456789ABCDEF", "\r\n")).unwrap();
    let other = key_sha256(&key_file("the annex's release key", "\n")).unwrap();
    let bare = key_sha256(key_file("x", "\n").trim_end()).unwrap();
    assert_eq!(lf, crlf);
    assert_eq!(lf, other);
    assert_eq!(lf, bare);
    // It is the digest of the decoded bytes, never of the text.
    let mut raw = b"Ed".to_vec();
    raw.extend((0u8..40).map(|b| b.wrapping_mul(7)));
    assert_eq!(lf, sha256_hex(&raw));
    // Not 42 bytes, not base64, no comment, a third line: refused.
    for bad in [
        format!(
            "untrusted comment: x\n{}\n",
            crate::file::base64(&raw[..41])
        ),
        "untrusted comment: x\nnot base64!\n".to_string(),
        format!("{}\n", crate::file::base64(&raw)),
        format!(
            "untrusted comment: x\n{}\nmore\n",
            crate::file::base64(&raw)
        ),
    ] {
        assert!(key_sha256(&bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_base64_reader_is_strict() {
    assert_eq!(base64("aGk="), Some(b"hi".to_vec()));
    assert_eq!(base64("aGlq"), Some(b"hij".to_vec()));
    assert_eq!(base64("aA=="), Some(b"h".to_vec()));
    for bad in ["", "aGk", "aG=k", "a===", "aGk=aGk=", "aG k"] {
        assert_eq!(base64(bad), None, "{bad}");
    }
}

#[test]
fn no_standing_without_the_set() {
    let package = read(&panel(b"app", b"# Guide\n"));
    for b in [
        Blessing::none(),
        Blessing::from_list("1468331042").expect("a named id"),
        vouched("{}"),
    ] {
        assert!(standing(&b, &package, "panel").is_err());
    }
}

#[test]
fn the_standing_is_blessed_with_full_access() {
    let package = read(&package_of(&[board()]));
    let blessing = vouched(&answer_for!(&package).to_string());
    let s = standing(&blessing, &package, "board").expect("it stands");
    // Every ask is given, the held families included, with no admin
    // grant: on any other plugin these wait for the admin.
    for held in ["answer:board", "phase:review", "hook:before:cycle.started"] {
        assert!(super::super::held(held), "{held} is held elsewhere");
        assert!(s.grants.iter().any(|g| g == held), "{held} given");
    }
    assert_eq!(s.grants, s.manifest.asks);
}

#[test]
fn an_embedded_adapter_takes_its_origins_and_routes_from_its_covered_root() {
    let package = read(&package_of(&[relay("https://api.example.test")]));
    let blessing = vouched(&answer_for!(&package).to_string());
    let s = standing(&blessing, &package, "relay").expect("an adapter stands");
    assert_eq!(s.manifest.kind, manifest::Kind::Adapter);
    assert_eq!(s.manifest.origins.len(), 1);
    assert_eq!(s.manifest.origins[0].url, "https://api.example.test");
    assert!(s
        .files
        .iter()
        .any(|(p, b)| p == "dist/routes.json" && b == b"{\"mapping\":1}"));
    // Another origin is another manifest, under another digest: the vouch
    // does not cover it.
    let moved = read(&package_of(&[relay("https://elsewhere.example.test")]));
    assert!(standing(&blessing, &moved, "relay").is_err());
}

#[test]
fn embedded_plugins_stay_off_when_the_plugin_feature_is_off() {
    let package = read(&package_of(&[
        panel(b"app", b"# Guide\n"),
        relay("https://api.example.test"),
    ]));
    let blessing = vouched(&answer_for!(&package).to_string());
    for name in ["panel", "relay"] {
        assert!(blessing.standing(true, &package, name).is_ok());
        let err = blessing.standing(false, &package, name).err().unwrap();
        assert!(err.contains("plugins are off"), "{err}");
    }
}

#[test]
fn the_standing_ends_when_industry_stops_vouching() {
    let package = read(&panel(b"app", b"# Guide\n"));
    let answer = answer_for!(&package);
    let blessing = vouched(&answer.to_string());
    assert!(standing(&blessing, &package, "panel").is_ok());
    // The annex turned off or removed: industry names it no more.
    let gone = blessing.with_vouched(b"{}").unwrap();
    assert!(standing(&gone, &package, "panel").is_err());
    let mut other = answer.clone();
    other["kanban"] = other[ANNEX].clone();
    other["kanban"]["annex"] = json!("kanban");
    other.as_object_mut().unwrap().remove(ANNEX);
    assert!(standing(&vouched(&other.to_string()), &package, "panel").is_err());
    // A new release vouched, this package of the old one: none.
    let mut release = answer.clone();
    release[ANNEX]["tag"] = json!("v1.2.0");
    assert!(standing(&vouched(&release.to_string()), &package, "panel").is_err());
    // The release key changed.
    let mut rekey = answer.clone();
    rekey[ANNEX]["key_sha256"] = json!("b".repeat(64));
    assert!(standing(&vouched(&rekey.to_string()), &package, "panel").is_err());
    // A package of a new release the set has not vouched yet: none.
    let newer = Package::read(
        ANNEX,
        "v1.1.1",
        RELEASE,
        &key(),
        &panel(b"app", b"# Guide\n"),
    )
    .expect("reads");
    assert!(standing(&blessing, &newer, "panel").is_err());
    // A package checked under another release key: none.
    let mut raw = b"Ed".to_vec();
    raw.extend([9u8; 40]);
    let rekeyed = format!("untrusted comment: k\n{}\n", crate::file::base64(&raw));
    let rekeyed =
        Package::read(ANNEX, TAG, RELEASE, &rekeyed, &panel(b"app", b"# Guide\n")).expect("reads");
    assert!(standing(&blessing, &rekeyed, "panel").is_err());
}

#[test]
fn each_field_of_the_record_must_match() {
    let package = read(&panel(b"app", b"# Guide\n"));
    let answer = answer_for!(&package);
    for (field, value) in [
        ("name", "board"),
        ("repo_id", "R_other"),
        ("commit", "fedcba9876543210fedcba9876543210fedcba98"),
        ("package_sha256", &"c".repeat(64)),
    ] {
        let mut a = answer.clone();
        a[ANNEX]["plugins"][0][field] = json!(value);
        assert!(
            standing(&vouched(&a.to_string()), &package, "panel").is_err(),
            "{field}"
        );
    }
}

#[test]
fn a_plugin_installed_on_its_own_whose_manifest_names_an_annex_is_ordinary() {
    let bytes = manifest("panel", &["product"], &json!({}).to_string());
    // The plain read refuses the claim outright.
    let err = manifest::read(&bytes, "panel").err().unwrap();
    assert!(err.iter().any(|e| e.contains("repo_id")), "{err:?}");
    // And the vouch widens no named blessing: the ordinary path's answer
    // for the same repository is unchanged, by neither of its ids.
    let package = read(&panel(b"app", b"# Guide\n"));
    let blessing = vouched(&answer_for!(&package).to_string());
    assert!(!blessing.names(REPO_ID));
    assert!(!blessing.names(REPO_NUMERIC_ID));
}

#[test]
fn a_digest_collision_outside_the_package_path_gets_nothing() {
    // A vetted entry of the vouched repository, at the vouched commit and
    // marked blessed, as an ordinary install would carry: the vouch gives
    // it nothing, since only the named list blesses on the vetted path.
    let package = read(&panel(b"app", b"# Guide\n"));
    let blessing = vouched(&answer_for!(&package).to_string());
    let entry = super::super::Entry {
        repo: "tehas-app/tehas-annex-obeya".into(),
        version: "1.0.0".into(),
        commit: COMMIT.into(),
        dist_sha256: digest_of(&package, "panel"),
        manifest_sha256: digest_of(&package, "panel"),
        routes_sha256: None,
        vendor: BTreeMap::new(),
        wasm: BTreeMap::new(),
        external: None,
        origins: None,
        label: None,
        operations: None,
        reach: None,
        docs: None,
        git_root: None,
        container_hosts: None,
        kit_sha256: None,
        kit_names: None,
        token_shapes: None,
        settle_seconds: None,
        grants: vec!["product".into()],
        policy: format!("{}@2.0.0", super::super::WORLD_PLUGIN),
        tests: "passed".into(),
        blessed: true,
        state: super::super::Word::Vetted,
        at: "2026-12-09T00:00:00Z".into(),
        by: "audit".into(),
        refusal: None,
    };
    let defaults = super::super::Defaults {
        api: 1,
        entries: vec![super::super::DefaultEntry {
            plugin: "panel".into(),
            list_serial: 1,
            expires: None,
            entry,
        }],
    };
    let list: super::super::VettedList = serde_json::from_value(json!({
        "api": 1, "serial": 1, "expires": "2027-01-01T00:00:00Z", "plugins": []
    }))
    .expect("an empty list");
    let pins = BTreeMap::new();
    let grants = vec!["product".to_string()];
    let answer = super::super::RepositoryAnswer::from_code_host(
        "tehas-app/tehas-annex-obeya",
        &format!(
            "{{\"id\":{REPO_NUMERIC_ID},\"node_id\":\"{REPO_ID}\",\
             \"full_name\":\"tehas-app/tehas-annex-obeya\"}}"
        ),
    )
    .expect("the code host's answer for the vouched repository");
    let case = WhichCase::with_blessing(
        &list,
        &defaults,
        "panel",
        Some(&answer),
        &pins,
        &grants,
        &blessing,
    );
    assert!(!case.blessed);
}

#[test]
fn the_vouched_set_is_refused_whole_on_any_fault() {
    let package = read(&panel(b"app", b"# Guide\n"));
    let good = answer_for!(&package);
    let mut bad: Vec<String> = Vec::new();
    macro_rules! with {
        (|$a:ident| $body:expr) => {{
            let mut $a = good.clone();
            $body;
            bad.push($a.to_string());
        }};
    }
    with!(|a| a[ANNEX]["annex"] = json!("kanban"));
    with!(|a| a[ANNEX]["tag"] = json!("v1.1.0-dev.1"));
    with!(|a| a[ANNEX]["key_sha256"] = json!("A".repeat(64)));
    with!(|a| a[ANNEX]["extra"] = json!(1));
    with!(|a| a[ANNEX]["plugins"][0]["dist_sha256"] = json!("a".repeat(64)));
    with!(|a| a[ANNEX]["plugins"][0]["commit"] = json!("abc"));
    with!(|a| a[ANNEX]["plugins"][0]["repo_id"] = json!("R x"));
    with!(|a| a[ANNEX]["plugins"][0]["name"] = json!("Panel"));
    with!(|a| a[ANNEX]["plugins"][0]["package_sha256"] = json!(null));
    with!(|a| {
        let p = a[ANNEX]["plugins"][0].clone();
        a[ANNEX]["plugins"].as_array_mut().unwrap().push(p);
    });
    with!(|a| {
        let mut p = a[ANNEX]["plugins"][0].clone();
        p["name"] = json!("board");
        p["commit"] = json!("fedcba9876543210fedcba9876543210fedcba98");
        a[ANNEX]["plugins"].as_array_mut().unwrap().push(p);
    });
    with!(|a| {
        a["annex"] = a[ANNEX].clone();
        a["annex"]["annex"] = json!("annex");
    });
    let entry = good[ANNEX].to_string();
    bad.push(format!("{{\"{ANNEX}\":{entry},\"{ANNEX}\":{entry}}}"));
    bad.push("[]".to_string());
    bad.push(format!("\u{feff}{good}"));
    bad.push(" ".repeat(super::super::VOUCHED_MAX + 1));
    let held = vouched(&good.to_string());
    for b in bad {
        assert!(held.with_vouched(b.as_bytes()).is_err(), "{b}");
    }
    // An entry with no records is an annex package with no plugins.
    let mut empty = good.clone();
    empty[ANNEX]["plugins"] = json!([]);
    let b = vouched(&empty.to_string());
    assert!(standing(&b, &package, "panel").is_err());
}

#[test]
fn an_entry_or_a_record_with_a_field_missing_or_given_twice_is_refused() {
    let package = read(&panel(b"app", b"# Guide\n"));
    let good = answer_for!(&package);
    let held = vouched(&good.to_string());
    let refused = |b: &str| assert!(held.with_vouched(b.as_bytes()).is_err(), "{b}");
    for field in ["annex", "tag", "key_sha256", "plugins"] {
        let mut a = good.clone();
        a[ANNEX].as_object_mut().unwrap().remove(field);
        refused(&a.to_string());
    }
    for field in ["name", "repo_id", "commit", "package_sha256"] {
        let mut a = good.clone();
        a[ANNEX]["plugins"][0]
            .as_object_mut()
            .unwrap()
            .remove(field);
        refused(&a.to_string());
    }
    let text = good.to_string();
    for once in [
        format!("\"tag\":\"{TAG}\""),
        format!("\"commit\":\"{COMMIT}\""),
    ] {
        assert!(text.contains(&once), "{text}");
        refused(&text.replacen(&once, &format!("{once},{once}"), 1));
    }
}

#[test]
fn the_fixed_parts_are_no_annex_of_the_vouched_set() {
    let package = read(&panel(b"app", b"# Guide\n"));
    let good = answer_for!(&package);
    for part in ["tehas", "industry"] {
        let mut a = good.clone();
        a[part] = a[ANNEX].clone();
        a[part]["annex"] = json!(part);
        let err = Blessing::none()
            .with_vouched(a.to_string().as_bytes())
            .err()
            .unwrap_or_else(|| panic!("{part} was read as an annex"));
        assert!(err.contains("a fixed part, not an annex"), "{err}");
    }
}

#[test]
fn the_release_is_the_major_and_minor_of_a_release_tag() {
    for (tag, release) in [
        ("v2.0.0-rc.2", "2.0"),
        ("v1.1.0-beta.1", "1.1"),
        ("v2.0.0-alpha.3", "2.0"),
        ("v1.2.3", "1.2"),
        ("v0.9.0", "0.9"),
        ("v10.20.0", "10.20"),
    ] {
        assert_eq!(
            super::super::release_of(tag).as_deref(),
            Some(release),
            "{tag}"
        );
    }
    let package = read(&panel(b"app", b"# Guide\n"));
    let good = answer_for!(&package);
    let held = vouched(&good.to_string());
    for tag in [
        "2.0.0",
        "v2.0",
        "v2.0.0-foo.1",
        "v2",
        "v2.0.0.0",
        "v2.0.0-rc",
        "v2.0.0-rc.",
        "v2.0.0-rc.02",
        "v2.0.0+build",
        "v02.0.0",
        "v2.00.0",
        "vv2.0.0",
        "",
    ] {
        assert_eq!(super::super::release_of(tag), None, "{tag}");
        let mut a = good.clone();
        a[ANNEX]["tag"] = json!(tag);
        assert!(
            held.with_vouched(a.to_string().as_bytes()).is_err(),
            "{tag}"
        );
        // The package path refuses the same tag.
        assert!(
            Package::read(ANNEX, tag, RELEASE, &key(), &panel(b"app", b"# Guide\n")).is_err(),
            "{tag}"
        );
    }
    // A release field is no field of the entry: the release is the tag's.
    let mut field = good.clone();
    field[ANNEX]["annex_release"] = json!(RELEASE);
    assert!(held.with_vouched(field.to_string().as_bytes()).is_err());
}

#[test]
fn the_claim_is_read_under_the_release_of_the_vouched_tag() {
    // A package of 1.2, its manifest claiming 1.2: a vouch of 1.1 gives
    // it nothing, a vouch of 1.2 stands.
    let m = String::from_utf8(manifest("panel", &["product"], &json!({}).to_string()))
        .unwrap()
        .replace("\"1.1\"", "\"1.2\"");
    let files = root_files(
        "panel",
        &[(MANIFEST, m.as_bytes()), ("dist/app.js", b"app")],
    );
    let package = Package::read(ANNEX, "v1.2.0", "1.2", &key(), &files).expect("reads");
    let mut a = answer_for!(&package);
    a[ANNEX]["tag"] = json!("v1.1.0");
    assert!(standing(&vouched(&a.to_string()), &package, "panel").is_err());
    a[ANNEX]["tag"] = json!("v1.2.0");
    assert!(standing(&vouched(&a.to_string()), &package, "panel").is_ok());
    // A manifest claiming another release than the one its package is
    // read under is refused at the read.
    assert!(Package::read(ANNEX, "v1.1.0", RELEASE, &key(), &files).is_err());
}

/// The reader of the delivered annex folders says each refusal with its
/// reason (tehas-app/tehas-factory#4479, the folder industry pushes): the
/// standing names what differs from the vouch, never all of it at once.
#[test]
fn the_standing_names_what_differs_from_the_vouch() {
    let package = read(&panel(b"app", b"# Guide\n"));
    let answer = answer_for!(&package);
    let why = |a: &serde_json::Value| standing(&vouched(&a.to_string()), &package, "panel").err();
    let mut release = answer.clone();
    release[ANNEX]["tag"] = json!("v1.2.0");
    let said = why(&release).expect("another tag");
    assert!(said.contains("the tag v1.2.0"), "{said}");
    assert!(!said.contains("key"), "{said}");
    let mut rekey = answer.clone();
    rekey[ANNEX]["key_sha256"] = json!("b".repeat(64));
    let said = why(&rekey).expect("another key");
    assert!(said.contains("another release key"), "{said}");
    assert!(!said.contains("commit"), "{said}");
    let mut named = answer.clone();
    named[ANNEX]["plugins"][0]["name"] = json!("board");
    let said = why(&named).expect("no record");
    assert!(said.contains("no record of the plugin panel"), "{said}");
    for (field, value) in [
        ("repo_id", "R_other"),
        ("commit", "fedcba9876543210fedcba9876543210fedcba98"),
        ("package_sha256", &"c".repeat(64)),
    ] {
        let mut a = answer.clone();
        a[ANNEX]["plugins"][0][field] = json!(value);
        let said = why(&a).expect(field);
        assert!(
            said.contains(&format!("{field} differs")),
            "{field}: {said}"
        );
        for other in ["repo_id", "commit", "package_sha256"] {
            assert!(other == field || !said.contains(other), "{field}: {said}");
        }
    }
}

/// The reader of the delivered annex folders asks the held set which
/// annexes it vouches for: each with its tag, the release the tag stands
/// for, and its records' names and commits, by annex name; nothing more.
#[test]
fn the_held_set_lists_its_annexes_with_their_release() {
    assert!(Blessing::none().vouched_annexes().is_empty());
    let package = read(&package_of(&[panel(b"app", b"# Guide\n"), board()]));
    let mut answer = answer_for!(&package);
    answer["kanban"] = json!({"annex": "kanban", "tag": "v2.0.0-rc.2",
                              "key_sha256": "b".repeat(64), "plugins": []});
    let b = vouched(&answer.to_string());
    let held = b.vouched_annexes();
    assert_eq!(
        held,
        [
            super::super::VouchedAnnex {
                annex: "kanban",
                tag: "v2.0.0-rc.2",
                release: "2.0".to_string(),
                plugins: vec![],
            },
            super::super::VouchedAnnex {
                annex: ANNEX,
                tag: TAG,
                release: RELEASE.to_string(),
                plugins: vec![("board", COMMIT), ("panel", COMMIT)],
            },
        ]
    );
    assert!(b.with_vouched(b"{}").unwrap().vouched_annexes().is_empty());
}

#[test]
fn a_path_off_the_printable_set_is_refused_and_shown_escaped() {
    let good = panel(b"app", b"# Guide\n");
    for (path, shown) in [
        ("plugin/panel/dist/a\0b", r#""plugin/panel/dist/a\0b""#),
        (
            "plugin/panel/dist/a\u{1b}[31m\nb",
            r#""plugin/panel/dist/a\u{1b}[31m\nb""#,
        ),
        (
            "plugin/panel/dist/a\u{7f}",
            r#""plugin/panel/dist/a\u{7f}""#,
        ),
        (
            "plugin/panel/dist/a\u{85}",
            r#""plugin/panel/dist/a\u{85}""#,
        ),
        (
            "plugin/panel/dist/\u{202e}sj",
            r#""plugin/panel/dist/\u{202e}sj""#,
        ),
    ] {
        let mut f = good.clone();
        f.push((path.to_string(), b"x".to_vec()));
        let err = Package::read(ANNEX, TAG, RELEASE, &key(), &f)
            .err()
            .expect("refused");
        assert!(
            err.iter()
                .any(|e| e.contains(shown) && e.contains("not a plain path")),
            "{err:?}"
        );
        assert!(
            err.iter().all(|e| !e.chars().any(char::is_control)),
            "{err:?}"
        );
    }
    // A space and the letters of other scripts are printable.
    let m = manifest("panel", &["product"], &json!({}).to_string());
    let f = root_files("panel", &[(MANIFEST, &m), ("dist/a b ä.js", b"app")]);
    assert!(Package::read(ANNEX, TAG, RELEASE, &key(), &f).is_ok());
}

#[test]
fn two_paths_equal_once_case_folded_refuse_the_package() {
    let m = manifest("panel", &["product"], &json!({}).to_string());
    for (one, two) in [("dist/app.js", "dist/App.js"), ("dist/x/a", "dist/X/b")] {
        let f = root_files("panel", &[(MANIFEST, &m), (one, b"one"), (two, b"two")]);
        let err = Package::read(ANNEX, TAG, RELEASE, &key(), &f)
            .err()
            .expect("refused");
        assert!(
            err.iter().any(|e| e.contains("equal once case folded")),
            "{one} {two}: {err:?}"
        );
    }
}

#[test]
fn two_roots_of_two_repositories_under_one_commit_refuse_the_package() {
    let m = manifest(
        "board",
        &["product"],
        &json!({"repo_id": "R_kgDOOther1"}).to_string(),
    );
    let board = root_files("board", &[(MANIFEST, &m)]);
    let files = package_of(&[panel(b"app", b"# Guide\n"), board]);
    let err = Package::read(ANNEX, TAG, RELEASE, &key(), &files)
        .err()
        .unwrap();
    assert!(
        err.iter().any(|e| e.contains("two repositories")),
        "{err:?}"
    );
}

#[test]
fn records_of_two_repositories_under_one_commit_refuse_the_set() {
    let package = read(&panel(b"app", b"# Guide\n"));
    let mut a = answer_for!(&package);
    let mut p = a[ANNEX]["plugins"][0].clone();
    p["name"] = json!("board");
    p["repo_id"] = json!("R_kgDOOther1");
    a[ANNEX]["plugins"].as_array_mut().unwrap().push(p);
    let err = Blessing::none()
        .with_vouched(a.to_string().as_bytes())
        .expect_err("refused");
    assert!(err.contains("two repositories"), "{err}");
}

#[test]
fn the_package_bounds_each_refuse_one_past_them() {
    let over = |files: &[(String, Vec<u8>)]| {
        Package::read(ANNEX, TAG, RELEASE, &key(), files)
            .err()
            .expect("refused")
            .iter()
            .any(|e| e.contains("holds over"))
    };
    let many = |n: usize| -> Vec<(String, Vec<u8>)> {
        (0..n)
            .map(|i| (format!("plugin/panel/dist/{i}.js"), Vec::new()))
            .collect()
    };
    assert!(!over(&many(FILES_MAX)), "at the bound of files");
    assert!(over(&many(FILES_MAX + 1)), "one file past the bound");
    let big = |n: usize| vec![("plugin/panel/dist/big.js".to_string(), vec![0u8; n])];
    assert!(!over(&big(BYTES_MAX)), "at the bound of bytes");
    assert!(over(&big(BYTES_MAX + 1)), "one byte past the bound");
}

/// A plain path part of 100000 characters.
fn long() -> String {
    "a".repeat(100_000)
}

/// The reasons the package reader gives for `files`.
fn refusals(files: &[(String, Vec<u8>)]) -> Vec<String> {
    Package::read(ANNEX, TAG, RELEASE, &key(), files)
        .err()
        .expect("refused")
}

/// The fixture root holding a manifest, `files` by their path in the root
/// and `index` as its index, written as given.
fn indexed(index: &str, files: &[(&str, &[u8])]) -> Vec<(String, Vec<u8>)> {
    let m = manifest("panel", &["product"], &json!({}).to_string());
    let mut out = vec![("plugin/panel/tehas-plugin.json".to_string(), m.clone())];
    out.extend(
        files
            .iter()
            .map(|(p, b)| (format!("plugin/panel/{p}"), b.to_vec())),
    );
    out.push((format!("plugin/panel/{INDEX}"), index.as_bytes().to_vec()));
    out
}

/// The index line of the manifest `indexed` writes.
fn manifest_line() -> String {
    let m = manifest("panel", &["product"], &json!({}).to_string());
    format!("{}  {MANIFEST}\n", sha256_hex(&m))
}

/// Each `(said, reasons)` whose reason holding `said` is long or shows
/// the path unquoted, with its length.
fn not_cut(cases: &[(&str, Vec<String>)]) -> Vec<String> {
    let mut out = Vec::new();
    for (said, why) in cases {
        match why.iter().find(|e| e.contains(said)) {
            None => out.push(format!("{said}: no such reason")),
            Some(r) if r.chars().count() >= 200 || !r.contains('"') => {
                out.push(format!("{said}: {} characters", r.chars().count()))
            }
            Some(_) => {}
        }
    }
    out
}

#[test]
fn a_long_path_in_the_layout_is_shown_cut_and_quoted() {
    let long = long();
    let path = format!("plugin/panel/dist/{long}");
    let mut twice = panel(b"app", b"# Guide\n");
    twice.push((path.clone(), b"x".to_vec()));
    twice.push((path, b"x".to_vec()));
    let under = vec![(format!("plugin/{long}"), b"x".to_vec())];
    let folded = vec![
        (format!("plugin/panel/dist/A{long}"), b"x".to_vec()),
        (format!("plugin/panel/dist/a{long}"), b"x".to_vec()),
    ];
    let named = vec![(format!("plugin/{long}/x"), b"x".to_vec())];
    let mut held = panel(b"app", b"# Guide\n");
    held.push((format!("plugin/panel/{long}"), b"x".to_vec()));
    let faults = not_cut(&[
        ("given twice", refusals(&twice)),
        ("directly under", refusals(&under)),
        ("equal once case folded", refusals(&folded)),
        ("no plugin name", refusals(&named)),
        ("a root holds only", refusals(&held)),
    ]);
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_long_path_in_the_index_is_shown_cut_and_quoted() {
    let long = long();
    let path = format!("dist/{long}");
    let line = format!("{}  {path}\n", sha256_hex(b"x"));
    let twice = format!("{line}{line}{}", manifest_line());
    let lacks = format!("{line}{}", manifest_line());
    let other = format!("{}  {path}\n{}", sha256_hex(b"y"), manifest_line());
    let faults = not_cut(&[
        ("not sorted", refusals(&indexed(&twice, &[(&path, b"x")]))),
        ("the root lacks", refusals(&indexed(&lacks, &[]))),
        (
            "is not the digest",
            refusals(&indexed(&other, &[(&path, b"x")])),
        ),
        (
            "is not in",
            refusals(&indexed(&manifest_line(), &[(&path, b"x")])),
        ),
    ]);
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn a_skill_named_by_its_folder_is_found_in_the_root() {
    let m = manifest(
        "panel",
        &["product", "skill:guide"],
        &json!({"skills": ["skills/guide"]}).to_string(),
    );
    let lacks = refusals(&root_files("panel", &[(MANIFEST, &m)]));
    let has = [(MANIFEST, &m[..]), ("skills/guide/SKILL.md", b"x")];
    read(&root_files("panel", &has));
    assert!(
        lacks.iter().any(|e| e.contains("names the skill")),
        "{lacks:?}"
    );
}

#[test]
fn a_skill_the_root_lacks_is_shown_quoted() {
    let m = manifest(
        "panel",
        &["product", "skill:guide"],
        &json!({"skills": ["skills/guide/SKILL.md"]}).to_string(),
    );
    let why = refusals(&root_files("panel", &[(MANIFEST, &m)]));
    assert!(
        why.iter()
            .any(|e| e.contains(r#"names the skill "skills/guide/SKILL.md", which"#)),
        "{why:?}"
    );
}

#[test]
fn a_zero_width_character_in_a_path_is_shown_escaped() {
    for (c, escaped) in [
        ('\u{200b}', r"\u{200b}"),
        ('\u{200c}', r"\u{200c}"),
        ('\u{200d}', r"\u{200d}"),
    ] {
        let index = format!("{}  dist/a{c}b.js\n{}", sha256_hex(b"x"), manifest_line());
        let why = refusals(&indexed(&index, &[]));
        let reason = why
            .iter()
            .find(|e| e.contains("the root lacks"))
            .expect("the path is said");
        assert!(
            reason.contains(&format!("\"dist/a{escaped}b.js\"")) && !reason.contains(c),
            "{reason:?}"
        );
    }
}

/// The reason the package reader gives for the one line `line` in the
/// index of a root that holds only its manifest.
fn malformed(line: &str) -> String {
    let index = format!("{line}\n{}", manifest_line());
    refusals(&indexed(&index, &[]))
        .into_iter()
        .find(|e| e.contains("not sha256sum's"))
        .expect("the malformed line is said")
}

#[test]
fn a_malformed_index_line_shows_where_its_fault_lies() {
    let sum = sha256_hex(b"x");
    let why = malformed(&format!("{sum}  dist/a\u{1b}[2Jb.js"));
    let near = format!(r#""…{}  dist/a\u{{1b}}[2Jb.js""#, &sum[56..]);
    assert!(why.contains(&near) && !why.contains('\u{1b}'), "{why:?}");
    let why = malformed(&format!("{sum}  dist/{}\u{1b}", "a".repeat(100_000)));
    assert!(why.chars().count() < 200, "{} characters", why.len());
}

/// A line that fits the cut whole shows whole, wherever its fault lies.
#[test]
fn a_short_malformed_line_shows_whole() {
    let line = format!("{}z", &sha256_hex(b"x")[..40]);
    let why = malformed(&line);
    assert!(why.contains(&format!("\"{line}\"")), "{why:?}");
}

#[test]
fn a_malformed_index_line_prints_no_control_or_format_character() {
    for line in [
        "\u{1b}[2J\u{202e}sj.tsid".to_string(),
        format!("{}\u{1b}[2J\u{202e}", "a".repeat(10)),
    ] {
        let why = malformed(&line);
        assert!(
            !why.contains('\u{1b}') && !why.contains('\u{202e}'),
            "{why:?}"
        );
        assert!(why.contains(r"\u{1b}[2J\u{202e}"), "{why:?}");
    }
}

#[test]
fn a_path_that_escapes_long_is_cut_by_its_printed_length() {
    let mut got = Vec::new();
    for (what, part) in [
        ("200 U+10FFFF", "\u{10ffff}".repeat(200)),
        ("64 zero width spaces", "\u{200b}".repeat(64)),
    ] {
        let index = format!("{}  dist/{part}\n{}", sha256_hex(b"x"), manifest_line());
        let why = refusals(&indexed(&index, &[]));
        match why.iter().find(|e| e.contains("the root lacks")) {
            None => got.push(format!("{what}: no reason, of {why:?}")),
            Some(e) if e.chars().count() >= 200 || !e.contains("…\"") => {
                got.push(format!("{what}: {} characters, {e}", e.chars().count()))
            }
            Some(_) => {}
        }
    }
    assert!(got.is_empty(), "{got:#?}");
}

/// Characters that print wide, each set before each fault of a malformed
/// index line: the annex walk's law has the same table.
const WIDE: [char; 5] = ['\u{301}', '\u{3000}', '\u{e000}', '\u{200b}', '\u{2800}'];
const FAULTS: [(&str, &str); 3] = [("\u{1b}x", r"\u{1b}x"), ("/../x", "/../x"), ("\\x", r"\\x")];

#[test]
fn a_fault_after_wide_characters_still_shows() {
    let sum = sha256_hex(b"x");
    let mut got = Vec::new();
    for c in WIDE {
        for (fault, escaped) in FAULTS {
            let line = format!("{sum}  dist/{}{fault}", c.to_string().repeat(20));
            let why = malformed(&line);
            if !why.contains(escaped) || why.contains(c) {
                got.push(format!("{} before {escaped}: {why}", c.escape_unicode()));
            }
        }
    }
    assert!(got.is_empty(), "{got:#?}");
}

#[test]
fn a_malformed_index_line_shows_its_first_fault() {
    let sum = sha256_hex(b"x");
    let a = "a".repeat(100);
    let mut got = Vec::new();
    for (what, line, fault) in [
        (
            "a control character",
            format!("{sum}  dist/{a}\u{1b}x"),
            r"\u{1b}x",
        ),
        ("a .. part", format!("{sum}  dist/{a}/../x"), "/../x"),
        ("a backslash", format!("{sum}  dist/{a}\\x"), r"\\x"),
        ("one space", format!("{sum} dist/{a}"), " dist/"),
        ("an empty part", format!("{sum}  dist/{a}//x"), "//x"),
    ] {
        let why = malformed(&line);
        if !why.contains(fault) || why.chars().count() >= 200 {
            got.push(format!("{what}: {why}"));
        }
    }
    assert!(got.is_empty(), "{got:#?}");
}
