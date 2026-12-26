//! The tag before over lists of tags, the comparison over scratch
//! repositories with the checkout's own scripts/api_changes.py, and the
//! step of the release workflow that runs it.

use super::*;
use std::fs;
use tehas_core::testdir::TestDir;

fn repo_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_tag_before_is_the_nearest_older_one_of_the_same_minor() {
    let tags = [
        "v2.2.0",
        "v2.2.1",
        "v2.3.0-alpha.1",
        "v2.3.0-alpha.10",
        "v2.3.0-alpha.2",
        "v2.3.0-alpha.9",
        "v2.3.0-beta.1",
        "v2.3.0-rc.1",
        "v2.3.0",
        "v2.3.1-rc.1",
        "v2.3.1",
        "v2.3.2",
        "v2.4.0-alpha.1",
        "v2.3.0-alpha.9x",
        "notes",
    ];
    for (tag, want) in [
        ("v2.3.0-alpha.2", Some("v2.3.0-alpha.1")),
        ("v2.3.0-alpha.10", Some("v2.3.0-alpha.9")),
        ("v2.3.0-alpha.11", Some("v2.3.0-alpha.10")),
        ("v2.3.0-beta.1", Some("v2.3.0-alpha.10")),
        ("v2.3.0-rc.1", Some("v2.3.0-beta.1")),
        ("v2.3.0", Some("v2.3.0-rc.1")),
        ("v2.3.1-rc.1", Some("v2.3.0")),
        ("v2.3.1", Some("v2.3.1-rc.1")),
        ("v2.3.2", Some("v2.3.1")),
        // A number nobody tagged is passed over.
        ("v2.3.4", Some("v2.3.2")),
        ("v2.3.0-alpha.1", None),
        ("v2.4.0-alpha.1", None),
        ("v3.0.0-alpha.1", None),
        ("notes", None),
    ] {
        assert_eq!(before(tag, &tags), want, "{tag}");
    }
}

const STEP: &str = "      - name: every public name of the release before is kept\n";

/// A repository with the checkout's tool and an api/ committed and tagged in
/// turn.
struct Repo {
    dir: TestDir,
}

const SURFACE: &str = "command status\nfield status.api\n";
const SCHEMA: &str =
    r#"{"type":"object","properties":{"api":{"const":1},"note":{"type":"string","maxLength":5}}}"#;

impl Repo {
    fn new() -> Repo {
        let r = Repo {
            dir: TestDir::new("xtask-api-changes"),
        };
        for d in ["scripts", "api"] {
            fs::create_dir(r.dir.join(d)).unwrap();
        }
        let tool = "scripts/api_changes.py";
        fs::copy(repo_root().join(tool), r.dir.join(tool)).unwrap();
        r.git(&["init", "--quiet", "-b", "main"]);
        r
    }

    fn git(&self, a: &[&str]) {
        let who = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
        let all = [&who[..], &["-c", "commit.gpgsign=false"], a].concat();
        assert!(notes::git(&self.dir, &all).is_some(), "git {a:?}");
    }

    fn tag(&self, tag: &str, surface: &str, schema: &str) {
        fs::write(self.dir.join("api/surface-2.3.txt"), surface).unwrap();
        fs::write(self.dir.join("api/status.schema.json"), schema).unwrap();
        self.git(&["add", "."]);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", tag]);
        self.git(&["tag", tag]);
    }
}

#[test]
fn a_removed_or_changed_name_stops_a_minor_and_an_added_one_does_not() {
    let more = format!("{SURFACE}setting NEW\n");
    let less = "command status\n";
    let field_gone = r#"{"type":"object","properties":{"api":{"const":1}}}"#;
    let field_changed = SCHEMA.replace("string", "integer");
    let field_wider = SCHEMA.replace("5", "9");
    let field_new = SCHEMA.replace("\"note\"", "\"new\":{},\"note\"");
    for (surface, schema, code, says) in [
        (SURFACE, SCHEMA, 0, "No API changes."),
        (&more, SCHEMA, 0, "- added: `setting NEW`"),
        (SURFACE, &field_new, 0, "- added: `new`"),
        (less, SCHEMA, 1, "- removed: `field status.api`"),
        (SURFACE, field_gone, 1, "- removed: `note`"),
        (SURFACE, &field_changed, 1, "- changed: `note` (type: "),
        (SURFACE, &field_wider, 1, "(maxLength: 5 -> 9, widened)"),
    ] {
        let r = Repo::new();
        r.tag("v2.3.0-alpha.4", SURFACE, SCHEMA);
        r.tag("v2.3.0-alpha.5", surface, schema);
        let (got, text) = check(&r.dir, "v2.3.0-alpha.5", Some("v2.3.0-alpha.4\n"));
        assert_eq!(got, code, "{says}: {text}");
        assert!(text.contains(says), "{text}");
        let title = "## API changes in v2.3.0-alpha.5 since v2.3.0-alpha.4\n";
        assert!(text.starts_with(title), "{text}");
        assert_eq!(text.contains("**not allowed:"), code == 1, "{text}");
    }
}

#[test]
fn a_patch_that_adds_a_name_stops() {
    let r = Repo::new();
    r.tag("v2.3.0", SURFACE, SCHEMA);
    r.tag("v2.3.1-rc.1", SURFACE, SCHEMA);
    r.tag("v2.3.1", &format!("{SURFACE}setting NEW\n"), SCHEMA);
    let all = Some("v2.3.0\nv2.3.1-rc.1\n");
    assert_eq!(check(&r.dir, "v2.3.1-rc.1", all).0, 0);
    let (code, text) = check(&r.dir, "v2.3.1", all);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("a patch changes no surface"), "{text}");
}

#[test]
fn a_major_s_prereleases_keep_each_other_s_names() {
    let r = Repo::new();
    r.tag("v3.0.0-alpha.1", SURFACE, SCHEMA);
    r.tag("v3.0.0-alpha.2", "command status\n", SCHEMA);
    assert_eq!(
        check(&r.dir, "v3.0.0-alpha.2", Some("v3.0.0-alpha.1\n")).0,
        1
    );
}

#[test]
fn the_first_tag_of_a_minor_passes_in_one_line_and_a_tag_not_there_does_not() {
    let r = Repo::new();
    r.tag("v2.2.1", SURFACE, SCHEMA);
    r.tag("v2.3.0-alpha.1", "command other\n", SCHEMA);
    let line =
        "v2.3.0-alpha.1 has no older published release of v2.3: no API changes to compare.\n";
    assert_eq!(
        check(&r.dir, "v2.3.0-alpha.1", Some("v2.2.1\n")),
        (0, line.into())
    );
    assert_eq!(check(&r.dir, "v2.3.0-alpha.2", None).0, 2);
    assert_eq!(check(&r.dir.join("none"), "v2.3.0-alpha.1", None).0, 2);
}

#[test]
fn a_tool_that_cannot_compare_stops_the_release() {
    let r = Repo::new();
    r.tag("v2.3.0-alpha.1", SURFACE, "{");
    r.tag("v2.3.0-alpha.2", SURFACE, SCHEMA);
    assert_eq!(check(&r.dir, "v2.3.0-alpha.2", None).0, 2);
    fs::remove_file(r.dir.join("scripts/api_changes.py")).unwrap();
    assert_eq!(check(&r.dir, "v2.3.0-alpha.2", None).0, 2);
}

#[test]
fn the_release_compares_before_it_builds_signs_or_publishes_with_every_tag_there() {
    let yml = fs::read_to_string(repo_root().join(".github/workflows/release.yml")).unwrap();
    // The job `build` stands before the job `release`, which waits for it.
    let job = &yml[yml.find("\n  build:\n").unwrap()..yml.find("\n  component:\n").unwrap()];
    let at = |what: &str| job.find(what).unwrap_or_else(|| panic!("no {what:?}"));
    let step = at(STEP);
    assert!(at("fetch-depth: 0") < step);
    assert!(at("- name: rust at the pinned version") < step);
    assert!(at(LIST) < step);
    assert!(step < at("- name: build the programs"));
    assert!(step < at("- name: sign, and check"));
    assert!(step < at("- name: publish the release"));
    let text = &job[step + 10..];
    let text = &text[..text.find("      - name: ").unwrap()];
    let line = "cargo xtask api-changes \"$TAG\" --published \"$RUNNER_TEMP/published\" | tee -a \"$GITHUB_STEP_SUMMARY\"\n";
    assert!(text.contains(line), "{text}");
    for way_round in ["if:", "continue-on-error", "||"] {
        assert!(!text.contains(way_round), "{text}");
    }
    // The shell the pipe needs: with `shell: bash` GitHub sets pipefail.
    assert!(yml.contains("\ndefaults:\n  run:\n    shell: bash\n"));
}

/// The names of alpha.4 with one gone at alpha.5, which was stopped, and still
/// gone at alpha.6.
fn a_stopped_tag() -> Repo {
    let r = Repo::new();
    r.tag("v2.3.0-alpha.4", SURFACE, SCHEMA);
    r.tag("v2.3.0-alpha.5", "command status\n", SCHEMA);
    r.tag("v2.3.0-alpha.6", "command status\n", SCHEMA);
    r
}

#[test]
fn a_stopped_tag_does_not_hide_its_own_fault() {
    let r = a_stopped_tag();
    let published = "tehas-improve-logs\nv2.2.1\nv2.3.0-alpha.4\n";
    let (code, text) = check(&r.dir, "v2.3.0-alpha.6", Some(published));
    assert_eq!(code, 1, "{text}");
    let title = "## API changes in v2.3.0-alpha.6 since v2.3.0-alpha.4\n";
    assert!(text.starts_with(title), "{text}");
    // Without the list the nearest tag is taken, and the first line says so.
    let (code, text) = check(&r.dir, "v2.3.0-alpha.6", None);
    assert_eq!(code, 0, "{text}");
    let first =
        "Compared with the nearest older tag; not looked up which releases are published.\n";
    assert!(text.starts_with(first), "{text}");
    assert!(text.contains("since v2.3.0-alpha.5\n"), "{text}");
}

#[test]
fn a_list_that_is_empty_or_cut_or_names_a_tag_not_here_stops_the_release() {
    let r = a_stopped_tag();
    for bad in [
        "",
        "\n",
        "v2.3.0-alpha.4",
        "v2.2.1\n\n",
        "{\"message\": \"no\"}\n",
    ] {
        assert_eq!(check(&r.dir, "v2.3.0-alpha.6", Some(bad)).0, 2, "{bad:?}");
    }
    r.git(&["tag", "-d", "v2.3.0-alpha.5"]);
    let gone = Some("v2.3.0-alpha.4\nv2.3.0-alpha.5\n");
    assert_eq!(check(&r.dir, "v2.3.0-alpha.6", gone).0, 2);
}

/// The step before it, which lists the releases.
const LIST: &str = "- name: the published releases of this repository and of pi-rukas\n";

/// The shell of the two steps, the first alone with the token, with a curl that answers page N from the file pN and
/// a cargo that keeps the list it is given, and the token if it sees one: the
/// status, and what cargo kept.
fn step(pages: &[&str]) -> (bool, Option<String>) {
    let yml = fs::read_to_string(repo_root().join(".github/workflows/release.yml")).unwrap();
    let script = |name: &str| -> String {
        let from = &yml[yml.find(name).unwrap()..];
        let from = &from[from.find("        run: |\n").unwrap() + 15..];
        from[..from.find("      - name: ").unwrap()]
            .lines()
            .map(|l| format!("{}\n", l.trim_start_matches("          ")))
            .collect()
    };
    let (list, script) = (script(LIST), script(STEP));
    let d = TestDir::new("xtask-api-step");
    for (i, page) in pages.iter().enumerate() {
        fs::write(d.join(format!("p{}", i + 1)), page).unwrap();
    }
    let stubs = "curl() { local url; for url; do :; done; cat \"$RUNNER_TEMP/p$(sed 's/.*page=//' <<<\"$url\")\"; }\ncargo() { { cat \"$5\"; env | grep ^GH_TOKEN= || :; } >\"$RUNNER_TEMP/given\"; echo said; }\n";
    let o = Command::new("bash")
        .args(["--noprofile", "--norc", "-eo", "pipefail", "-c"])
        .arg(format!("{stubs}(\nexport GH_TOKEN=x\n{list})\n{script}"))
        .current_dir(repo_root())
        .env("RUNNER_TEMP", &*d)
        .env("GITHUB_STEP_SUMMARY", d.join("summary"))
        .envs([("TAG", "v1.0.0"), ("REPO", "acme/widget")])
        .output()
        .unwrap();
    (o.status.success(), fs::read_to_string(d.join("given")).ok())
}

#[test]
fn the_step_hands_over_every_page_without_drafts_and_stops_on_an_unread_one() {
    let one = r#"[{"tag_name":"v2.3.0-alpha.5","draft":true,"prerelease":true},{"tag_name":"v2.3.0-alpha.4","draft":false,"prerelease":true}]"#;
    let two = r#"[{"tag_name":"v2.2.1","draft":false,"prerelease":false}]"#;
    let all = "v2.3.0-alpha.4\nv2.2.1\n".to_string();
    assert_eq!(step(&[one, two, "[]"]), (true, Some(all)));
    // No page, a page that is missing, empty, cut or an error's object.
    assert_eq!(step(&[]), (false, None));
    for bad in ["", "[{\"tag_name\":", "{\"message\":\"no\"}"] {
        assert_eq!(step(&[one, bad, "[]"]), (false, None), "{bad}");
    }
    assert_eq!(step(&[one, two]), (false, None));
}

/// The tool's own tests, copied with it.
#[test]
fn the_copied_tool_passes_its_own_tests() {
    let o = Command::new("python3")
        .args(["-I", "-B", "-m", "unittest", "discover", "-s", "scripts"])
        .args(["-p", "api_changes_test.py"])
        .current_dir(repo_root())
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&o.stderr);
    assert!(o.status.success(), "{said}");
    assert!(!said.contains("Ran 0 tests"), "{said}");
}
