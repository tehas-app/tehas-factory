//! The laws of the vouched set's file: its owner, its mode, a link in its
//! place, and each shape off the format, refused with the reason said and
//! nothing vouched. The match of a set against a delivered package, the
//! claim against the tag's release and a digest that differs, are the
//! blessing source's laws, beside it in core.

use super::*;
use std::os::unix::fs::{symlink, PermissionsExt};
use tehas_core::testdir::TestDir;

const FILE: &str = kept::VOUCHED.name();

const SHA: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// The answer as text, with the field at the JSON pointer `edit` set to
/// the JSON text `value` first; no edit when `edit` is empty.
fn entry_with(edit: &str, value: &str) -> String {
    let mut v = serde_json::json!({"obeya": {
        "annex": "obeya", "tag": "v2.0.0-rc.2", "key_sha256": SHA,
        "plugins": [{"name": "panel", "repo_id": "R_kgDOH3xk7c",
                     "commit": COMMIT, "package_sha256": SHA}]
    }});
    if let Some((parent, key)) = edit.rsplit_once('/') {
        let value = serde_json::from_str(value).expect("JSON text");
        let at = v.pointer_mut(parent).expect("the parent");
        match key.parse::<usize>() {
            Ok(i) => at[i] = value,
            Err(_) => at[key] = value,
        }
    }
    v.to_string()
}

fn entry() -> String {
    entry_with("", "")
}

/// The instance folder with `vouched.json` holding `text`, mode `mode`, and
/// this account's uid as the folder's own file answers it.
fn with(name: &str, text: &str, mode: u32) -> (TestDir, Option<u32>) {
    let dir = TestDir::new(name);
    let path = dir.join(FILE);
    fs::write(&path, text).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    let meta = fs::metadata(&path).unwrap();
    (dir, Some(meta.uid()))
}

fn finding(dir: &Path, uid: Option<u32>) -> Option<String> {
    held(dir, &Blessing::none(), uid).1
}

#[test]
fn a_file_industry_pushed_as_this_account_mode_600_is_read() {
    let (dir, uid) = with("vouched-ok", &entry(), 0o600);
    let (blessing, said) = held(&dir, &Blessing::none(), uid);
    assert_eq!(said, None);
    assert_ne!(blessing, Blessing::none(), "the set is held");
}

/// A value in the refused set is in no line of the update.
#[test]
fn a_value_in_a_refused_set_is_masked() {
    let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
    let set = entry_with("/obeya/tag", &format!("\"{token}\""));
    let (dir, uid) = with("vouched-masked", &set, 0o600);
    let said = finding(&dir, uid).expect("refused");
    assert!(!said.contains(&token[4..20]), "{said}");
    assert!(said.contains("***"), "{said}");
}

#[test]
fn no_file_vouches_for_nothing_and_says_nothing() {
    let dir = TestDir::new("vouched-none");
    let (blessing, said) = held(&dir, &Blessing::none(), Some(0));
    assert_eq!(blessing, Blessing::none());
    assert_eq!(said, None);
}

#[test]
fn a_file_of_another_owner_is_refused() {
    let (dir, uid) = with("vouched-owner", &entry(), 0o600);
    let other = uid.map(|u| u.wrapping_add(1));
    let said = finding(&dir, other).expect("refused");
    assert!(said.contains("not owned by this account"), "{said}");
    // With no uid known, no file is ours.
    assert!(finding(&dir, None).is_some());
}

#[test]
fn a_mode_wider_than_the_rule_allows_is_refused() {
    let (dir, uid) = with("vouched-mode", &entry(), 0o602);
    let said = finding(&dir, uid).expect("refused");
    assert!(said.contains("writable by everyone"), "{said}");
    // Writable by its group, the account's own group included: no other
    // account can write the file.
    let (dir, uid) = with("vouched-group", &entry(), 0o620);
    let said = finding(&dir, uid).expect("refused");
    assert!(said.contains("writable by its group"), "{said}");
}

#[test]
fn a_hard_link_in_place_of_the_file_is_refused() {
    let (target, uid) = with("vouched-linked", &entry(), 0o600);
    let dir = TestDir::new("vouched-hard");
    fs::hard_link(target.join(FILE), dir.join(FILE)).unwrap();
    let (blessing, said) = held(&dir, &Blessing::none(), uid);
    let said = said.expect("refused");
    assert!(said.contains("hard linked (2 links)"), "{said}");
    assert_eq!(blessing, Blessing::none(), "nothing is vouched");
}

#[test]
fn a_plugin_on_the_releases_named_list_keeps_its_blessing_through_held() {
    let named = Blessing::from_list("1468331042\n").unwrap();
    let (dir, uid) = with("vouched-named", &entry(), 0o600);
    let (blessing, said) = held(&dir, &named, uid);
    assert_eq!(said, None);
    assert!(blessing.names("1468331042"), "the named list is kept");
    assert_eq!(blessing.vouched_annexes().len(), 1, "the set is held");
    // No file, and a refused one, keep the named list and vouch for
    // nothing.
    let none = TestDir::new("vouched-named-none");
    let (bad, _) = with("vouched-named-bad", "not json", 0o600);
    for at in [&none, &bad] {
        let (blessing, _) = held(at, &named, uid);
        assert!(blessing.names("1468331042"));
        assert!(blessing.vouched_annexes().is_empty());
    }
}

#[test]
fn a_refusal_prints_the_files_text_escaped() {
    let text = r#"{"ob\neya\u001b[31m": {"annex": "x", "tag": "v2.0.0", "key_sha256": "s", "plugins": []}}"#;
    let (dir, uid) = with("vouched-escape", text, 0o600);
    let said = finding(&dir, uid).expect("refused");
    assert!(!said.contains('\n') && !said.contains('\u{1b}'), "{said:?}");
    assert!(said.contains(r#""ob\neya\u{1b}[31m""#), "{said}");
}

#[test]
fn an_unknown_field_prints_escaped_in_the_refusal() {
    let text = entry_with("/obeya/x\u{1b}[2Jy\u{202e}", "1");
    let (dir, uid) = with("vouched-unknown", &text, 0o600);
    let said = finding(&dir, uid).expect("refused");
    assert!(
        !said.contains('\u{1b}') && !said.contains('\u{202e}'),
        "{said:?}"
    );
    assert!(said.contains(r"x\u{1b}[2Jy\u{202e}"), "{said}");
}

#[test]
fn the_annex_the_tag_and_a_plugin_name_each_print_escaped() {
    for (edit, value, shown) in [
        ("/obeya/annex", r#""ob\u001beya""#, r#""ob\u{1b}eya""#),
        ("/obeya/tag", r#""v2.0\u202e.0""#, r#""v2.0\u{202e}.0""#),
        (
            "/obeya/plugins/0/name",
            r#""pa\u0007nel""#,
            r#""pa\u{7}nel""#,
        ),
    ] {
        let (dir, uid) = with("vouched-escape-each", &entry_with(edit, value), 0o600);
        let said = finding(&dir, uid).expect("refused");
        assert!(!said.chars().any(char::is_control), "{said:?}");
        assert!(!said.contains('\u{202e}'), "{said:?}");
        assert!(said.contains(shown), "{edit}: {said}");
    }
}

#[test]
fn a_link_in_place_of_the_file_is_refused_never_followed() {
    let (target, uid) = with("vouched-target", &entry(), 0o600);
    let dir = TestDir::new("vouched-link");
    symlink(target.join(FILE), dir.join(FILE)).unwrap();
    let said = finding(&dir, uid).expect("refused");
    assert!(said.contains("is a link"), "{said}");
    let dangling = TestDir::new("vouched-dangling");
    symlink(dangling.join("nowhere"), dangling.join(FILE)).unwrap();
    assert!(finding(&dangling, uid).is_some());
}

#[test]
fn a_folder_in_place_of_the_file_is_refused() {
    let dir = TestDir::new("vouched-folder");
    fs::create_dir(dir.join(FILE)).unwrap();
    let uid = Some(fs::metadata(dir.join(FILE)).unwrap().uid());
    assert!(finding(&dir, uid).is_some());
}

#[test]
fn each_shape_off_the_format_is_refused_with_its_reason() {
    for (text, why) in [
        (
            entry_with("/obeya/annex_release", "\"2.0\""),
            "unknown field",
        ),
        (
            entry_with("/obeya/annex", "\"kanban\""),
            "names the annex kanban",
        ),
        (entry_with("/obeya/tag", "\"v2.0\""), "no release tag"),
        (
            entry_with("/obeya/tag", "\"v2.0.0-foo.1\""),
            "no release tag",
        ),
        (entry_with("/obeya/tag", "\"2.0.0\""), "no release tag"),
        (
            entry_with("/obeya/plugins/0/package_sha256", "\"abc\""),
            "not a sha256",
        ),
        ("not json".to_string(), "does not read"),
    ] {
        let (dir, uid) = with("vouched-shape", &text, 0o600);
        let said = finding(&dir, uid).expect("refused");
        assert!(said.contains(why), "{text}: {said}");
        assert!(
            said.starts_with("plugins: the vouched set is refused"),
            "{said}"
        );
    }
}

#[test]
fn an_empty_set_and_an_entry_with_no_plugins_are_read_and_vouch_for_no_plugin() {
    let empty = entry_with("/obeya/plugins", "[]");
    for text in ["{}".to_string(), empty] {
        let (dir, uid) = with("vouched-empty", &text, 0o600);
        assert_eq!(finding(&dir, uid), None, "{text}");
    }
}
