//! The tag before over lists of tags, the comparison over scratch
//! repositories with the checkout's own scripts/api_changes.py, and the
//! step of the release workflow that runs it.

use super::*;
use std::fs;
use tehas_core::features::PLUGINS_DEFAULT;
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

    /// The industry that the next tag needs.
    fn needs(&self, industry: &str) {
        let text = format!("{{\"api\": 1, \"industry\": \"{industry}\"}}\n");
        fs::write(self.dir.join(requires::FILE), text).unwrap();
    }

    /// The list that an industry of the minor relies on, with its store's
    /// schema.
    fn relied(&self, store: u64) {
        let file = self.dir.join(relied::FILE);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(
            file,
            format!("{{\"package\": [\"api\"], \"store\": {store}}}\n"),
        )
        .unwrap();
    }

    /// The entries of the plugins, in place of `from` of them `to`.
    fn plugins(&self, from: &str, to: &str) {
        let ours = fs::read_to_string(repo_root().join(PLUGINS_DEFAULT)).unwrap();
        assert!(ours.contains(from), "{from}");
        fs::write(self.dir.join(PLUGINS_DEFAULT), ours.replace(from, to)).unwrap();
    }

    fn tag(&self, tag: &str, surface: &str, schema: &str) {
        fs::write(self.dir.join("api/surface-2.3.txt"), surface).unwrap();
        fs::write(self.dir.join("api/status.schema.json"), schema).unwrap();
        self.needs(&format!("{}.0", &tag[..4]));
        self.relied(39);
        self.plugins("", "");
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

/// The file is read at the tag and, for a patch, at vX.Y.0, and never in the
/// checkout.
#[test]
fn a_release_that_does_not_say_which_industry_it_needs_stops() {
    let r = Repo::new();
    let tagged = |tag: &str, change: &dyn Fn()| {
        change();
        r.git(&["add", "-A"]);
        r.git(&["commit", "--quiet", "--allow-empty", "-m", tag]);
        r.git(&["tag", tag]);
        check(&r.dir, tag, None)
    };
    r.tag("v2.4.0-rc.1", SURFACE, SCHEMA);
    let none = || fs::remove_file(r.dir.join(requires::FILE)).unwrap();
    let (code, text) = tagged("v2.4.0-rc.2", &none);
    assert_eq!(code, 1, "{text}");
    let why = "**not allowed:** v2.4.0-rc.2 has no api/requires.json\n";
    assert!(
        text.contains("No API changes.") && text.ends_with(why),
        "{text}"
    );
    assert_eq!(tagged("v2.4.0-rc.3", &|| r.needs("v2.4.0-rc.1")).0, 0);
    assert_eq!(tagged("v2.4.0", &|| ()).0, 1, "a final needs a final");
    // The final was stopped and tagged anew.
    r.git(&["tag", "-d", "v2.4.0"]);
    assert_eq!(tagged("v2.4.0", &|| r.needs("v2.4.1")).0, 0);
    assert_eq!(tagged("v2.4.1", &|| r.needs("v2.4.0")).0, 1, "lower");
    assert_eq!(tagged("v2.4.2", &|| r.needs("v2.4.2")).0, 0);
    // Without the tag of the final nothing is known of a patch: no yes, and no
    // word against its file.
    r.git(&["tag", "-d", "v2.4.0"]);
    assert_eq!(tagged("v2.4.3", &|| ()), (2, String::new()));
}

/// The list goes with the code until vX.Y.0 and not a step further.
#[test]
fn a_patch_that_changes_what_an_industry_relies_on_stops() {
    let r = Repo::new();
    let tagged = |tag: &str, store: u64| {
        r.relied(store);
        r.git(&["add", "-A"]);
        r.git(&["commit", "--quiet", "--allow-empty", "-m", tag]);
        r.git(&["tag", tag]);
        check(&r.dir, tag, None)
    };
    r.tag("v2.4.0-rc.1", SURFACE, SCHEMA);
    assert_eq!(tagged("v2.4.0-rc.2", 40).0, 0);
    assert_eq!(tagged("v2.4.0", 41).0, 0);
    assert_eq!(tagged("v2.4.1", 41).0, 0);
    let (code, text) = tagged("v2.4.2", 42);
    assert_eq!(code, 1, "{text}");
    let why =
        "v2.4.2 changes what it relies on since v2.4.0: store: `41` is gone; store: `42` is new\n";
    assert!(text.ends_with(why), "{text}");
    // Held to vX.Y.0, whatever the patch before it says.
    assert_eq!(tagged("v2.4.3", 42).0, 1);
    assert_eq!(tagged("v2.4.4", 41).0, 0);
    // A patch may bring a program, and the page of the run names it.
    let list = r#"{"package": ["api", "libexec/mend"], "store": 41}"#;
    fs::write(r.dir.join(relied::FILE), list).unwrap();
    r.git(&["commit", "--quiet", "-am", "a program"]);
    r.git(&["tag", "v2.4.5"]);
    let (code, text) = check(&r.dir, "v2.4.5", None);
    assert_eq!(code, 0, "{text}");
    let says = "\n- New in the package since v2.4.0: `libexec/mend`.\n";
    assert!(text.ends_with(says), "{text}");
}

/// A plugin can need a patch, so the run names the change and does not stop.
#[test]
fn a_patch_with_another_plugin_passes_and_says_whether_industry_goes_first() {
    let r = Repo::new();
    let tagged = |tag: &str| {
        r.git(&["commit", "--quiet", "--allow-empty", "-am", tag]);
        r.git(&["tag", tag]);
        check(&r.dir, tag, None)
    };
    // A final of another minor has other lists, and nobody asks for it.
    r.tag("v2.3.0-rc.1", SURFACE, SCHEMA);
    r.plugins("\"least\": 16", "\"least\": 18");
    tagged("v2.3.0");
    r.tag("v2.4.0", SURFACE, SCHEMA);
    let (code, text) = tagged("v2.4.1");
    assert!(code == 0 && !text.contains(PLUGINS_DEFAULT), "{text}");
    r.plugins("\"least\": 16", "\"least\": 17");
    let (code, text) = tagged("v2.4.2-beta.1");
    let than = |finals: &str| format!(" has other lists than {finals}: an industry that ");
    let first = than("v2.4.0 (`token_shapes`), v2.4.1 (`token_shapes`)");
    assert!(code == 0 && text.contains(&first), "{text}");
    let (code, text) = tagged("v2.4.2");
    assert!(
        code == 0 && text.contains(&first),
        "a beta is no final: {text}"
    );
    // Told in each later patch: an industry can carry any final before it.
    let (code, text) = tagged("v2.4.3");
    assert!(code == 0 && text.contains(&first), "{text}");
    r.plugins("", "");
    let (code, text) = tagged("v2.4.10");
    let back = than("v2.4.2 (`token_shapes`), v2.4.3 (`token_shapes`)");
    assert!(code == 0 && text.contains(&back), "{text}");
    // Of vX.Y.0 itself and of another minor nothing is asked.
    let of = |tag: &str| relied::held_at(&r.dir, tag, "HEAD").unwrap().len();
    assert_eq!(["v2.4.0", "v2.5.0", "v2.4.11"].map(of), [0, 0, 1]);
    // A final that is published and has no tag here is no final with the same lists.
    // One of another minor, or a later one, is not asked for.
    let finals = "v2.4.0\nv2.4.1\nv2.4.2\nv2.4.3\nv2.3.7\nv2.4.30\n";
    assert_eq!(check(&r.dir, "v2.4.10", Some(finals)).0, 0);
    r.git(&["tag", "-d", "v2.4.2"]);
    assert_eq!(check(&r.dir, "v2.4.10", Some(finals)), (2, String::new()));
    fs::remove_file(r.dir.join(PLUGINS_DEFAULT)).unwrap();
    let (code, text) = tagged("v2.4.11");
    assert_eq!(code, 1, "{text}");
    let why = "**not allowed:** v2.4.11 has no api/plugins-default\n";
    assert!(text.ends_with(why), "{text}");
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
fn the_first_tag_of_all_passes_in_one_line_and_a_tag_not_there_does_not() {
    let r = Repo::new();
    r.tag("v2.2.1-rc.1", SURFACE, SCHEMA);
    r.tag("v2.3.0-alpha.1", "command other\n", SCHEMA);
    let line =
        "v2.3.0-alpha.1 has no older published release of v2.3: no API changes to compare.\n";
    assert_eq!(
        check(&r.dir, "v2.3.0-alpha.1", Some("v2.2.1-rc.1\n")),
        (0, line.into())
    );
    assert_eq!(check(&r.dir, "v2.3.0-alpha.2", None).0, 2);
    assert_eq!(check(&r.dir.join("none"), "v2.3.0-alpha.1", None).0, 2);
}

/// The names of v2.3.0, its command `top` with a flag among them, and
/// v2.4.0-alpha.1 as `change` leaves the lists, with `said` in the changelog.
fn a_new_minor(change: impl Fn(&Path), said: &str) -> (u8, String) {
    let r = Repo::new();
    let write = |file: &str, text: &str| fs::write(r.dir.join(file), text).unwrap();
    write(
        "api/commands.txt",
        "status --json\ntop --every --json internal=--json\n",
    );
    write(
        "api/frozen-2.x.txt",
        "# why\nsetting TEHAS_OLD\tnot read\nlabel a:b\tno more\n",
    );
    let names = "command status\ncommand top\nflag top --every\nsetting TEHAS_OLD\nlabel a:b\ntool t answer a.b\n";
    r.tag("v2.3.0", names, SCHEMA);
    change(&r.dir);
    let log = |t: &str| {
        format!("# Changelog\n\n## Unreleased\n\n### Changes\n\n{t}\n\n## v2.3.0\n\n- `tehas top`, `TEHAS_OLD`, `a:b`\n")
    };
    write("CHANGELOG.md", &log(said));
    r.needs("v2.4.0-alpha.1");
    r.git(&["add", "."]);
    r.git(&["commit", "--quiet", "--allow-empty", "-m", "on"]);
    r.git(&["tag", "v2.4.0-alpha.1"]);
    // A release that is no final, and one that is later, are not compared with.
    check(
        &r.dir,
        "v2.4.0-alpha.1",
        Some("v2.3.0\nv2.3.1-rc.1\nv2.5.0\nother\n"),
    )
}

fn change(dir: &Path, file: &str, from: &str, to: &str) {
    let text = fs::read_to_string(dir.join(file)).unwrap();
    assert!(text.contains(from), "{file}: {text}");
    fs::write(dir.join(file), text.replace(from, to)).unwrap();
}

/// `top` goes the way a name goes: off the commands and on the frozen list.
fn top_goes(dir: &Path) {
    change(
        dir,
        "api/commands.txt",
        "top --every --json internal=--json\n",
        "",
    );
    let rows = "label a:b\tno more\ncommand top\tshows nothing\nflag top --every\tread\n";
    change(dir, "api/frozen-2.x.txt", "label a:b\tno more\n", rows);
}

#[test]
fn a_name_that_is_gone_at_the_first_tag_of_a_minor_is_named_and_said_or_stops_it() {
    let (code, text) = a_new_minor(|_| (), "- x");
    assert_eq!(code, 0, "{text}");
    assert!(text.ends_with("since v2.3.0\n\nNone.\n"), "{text}");
    // Not said: another command, a longer name, no code span, an older section.
    for not in [
        "- x",
        "- `tehas top-up` is new",
        "- tehas top goes",
        "- `tehas status`",
        "- `tehas top x`",
    ] {
        let (code, text) = a_new_minor(top_goes, not);
        assert_eq!(code, 1, "{not}: {text}");
        assert!(text.contains("- `command top`: "), "{text}");
        let unsaid = "**not said in the Unreleased section of CHANGELOG.md**";
        assert_eq!(text.matches(unsaid).count(), 2, "{not}: {text}");
    }
    // Said, and named all the same; its flag goes with it.
    for line in [
        "- `tehas top` shows nothing.",
        "- x: `tehas top --every` and all of it",
    ] {
        let (code, text) = a_new_minor(top_goes, line);
        assert_eq!(code, 0, "{line}: {text}");
        for name in ["command top", "flag top --every"] {
            assert!(
                text.contains(&format!("- `{name}`: new on the frozen list")),
                "{text}"
            );
        }
        assert_eq!(text.matches("the changelog says it").count(), 2, "{text}");
    }
    // A command that goes without the list is seen in the commands themselves.
    let quiet = |d: &Path| {
        change(
            d,
            "api/commands.txt",
            "top --every --json internal=--json\n",
            "",
        )
    };
    let (code, text) = a_new_minor(quiet, "- x");
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("- `command top`: no public command"),
        "{text}"
    );
    // A flag alone is said with its command.
    let flag = |d: &Path| change(d, "api/commands.txt", "--every ", "");
    assert_eq!(a_new_minor(flag, "- `tehas top` is quicker").0, 1);
    assert_eq!(
        a_new_minor(flag, "- `tehas top` has no `--every` any more").0,
        0
    );
    assert_eq!(
        a_new_minor(flag, "- `tehas top --once --every 5` is gone").0,
        0
    );
}

#[test]
fn a_name_that_is_taken_off_a_list_does_not_vanish_quietly() {
    let off = |file: &'static str, row: &'static str| move |d: &Path| change(d, file, row, "");
    let frozen = "api/frozen-2.x.txt";
    let surface = "api/surface-2.3.txt";
    for (drop, name, line) in [
        (
            off(frozen, "setting TEHAS_OLD\tnot read\n"),
            "setting TEHAS_OLD",
            "- `TEHAS_OLD=1` is an error",
        ),
        (
            off(frozen, "label a:b\tno more\n"),
            "label a:b",
            "- the label `a:b` is gone",
        ),
        (
            off(surface, "tool t answer a.b\n"),
            "tool t answer a.b",
            "- `t` answers no `a.b`",
        ),
    ] {
        let (code, text) = a_new_minor(drop, "- `TEHAS_OLDER`, `a:bc`, `t` and `a.b.c`");
        assert_eq!(code, 1, "{text}");
        assert!(text.contains(&format!("- `{name}`: ")), "{text}");
        let (code, text) = a_new_minor(drop, line);
        assert_eq!(code, 0, "{text}");
        assert!(text.contains(&format!("- `{name}`: ")), "{text}");
    }
    // Off one list and on another it is still there, and other words are told.
    let moved = |d: &Path| {
        change(d, surface, "tool t answer a.b\n", "");
        fs::write(d.join("api/surface-2.4.txt"), "tool t answer a.b\n").unwrap();
        change(d, frozen, "not read", "not read at all");
    };
    let (code, text) = a_new_minor(moved, "- x");
    assert_eq!(code, 0, "{text}");
    assert!(
        text.ends_with("None.\n- `setting TEHAS_OLD` stays on the frozen list with other words\n"),
        "{text}"
    );
    // No changelog to read is no answer.
    let r = Repo::new();
    r.tag("v2.3.0", SURFACE, SCHEMA);
    r.tag("v2.4.0-alpha.1", SURFACE, SCHEMA);
    assert_eq!(check(&r.dir, "v2.4.0-alpha.1", None).0, 2);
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
