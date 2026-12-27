//! The rules of a release's page over text, and what is new in a
//! prerelease over a scratch repository. test/pack_release_test.sh and
//! test/changelog_test.sh run the script.

use super::*;
use std::fs;
use tehas_core::testdir::TestDir;

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|a| a.to_string()).collect()
}

#[test]
fn the_arguments_are_a_tag_or_unreleased_and_a_file() {
    assert_eq!(parse(&s(&["--help"])), Ok(Parsed::Help));
    assert_eq!(
        parse(&s(&["v1.0.0-rc.2", "-"])),
        Ok(Parsed::Run(Args {
            name: "v1.0.0-rc.2".into(),
            file: Some("-".into())
        }))
    );
    assert!(parse(&s(&["Unreleased"])).is_ok());
    assert_eq!(parse(&s(&[])), Err(USAGE.into()));
    assert_eq!(parse(&s(&["v1.0.0", "a", "b"])), Err(USAGE.into()));
    for bad in ["v1.0", "v1.0.0-gamma.1", "unreleased"] {
        assert!(parse(&s(&[bad])).unwrap_err().contains("the tag must be"));
    }
}

#[test]
fn tags_sort_by_version_with_prereleases_before_their_release() {
    let mut tags = vec![
        "v1.0.0",
        "v1.0.0-rc.1",
        "v1.0.0-beta.10",
        "v0.32.0",
        "v1.0.0-beta.9",
        "v1.0.0-alpha.2",
        "v0.9.0",
        "v1.0.1-rc.1",
    ];
    tags.sort_by_key(|t| key(t).unwrap());
    assert_eq!(
        tags,
        [
            "v0.9.0",
            "v0.32.0",
            "v1.0.0-alpha.2",
            "v1.0.0-beta.9",
            "v1.0.0-beta.10",
            "v1.0.0-rc.1",
            "v1.0.0",
            "v1.0.1-rc.1"
        ]
    );
    assert_eq!(key("Unreleased"), None);
}

#[test]
fn the_tag_before_is_the_highest_lower_one_the_commit_reaches() {
    let reached = [
        "v0.32.0",
        "v1.0.0-beta.1",
        "v1.0.0-beta.9",
        "v1.0.0-beta.10",
        "v1.0.0-rc.1",
        "notes",
        "v1.0.0-rc.1x",
    ];
    assert_eq!(previous("v1.0.0-rc.1", &reached), Some("v1.0.0-beta.10"));
    assert_eq!(previous("v1.0.0-beta.10", &reached), Some("v1.0.0-beta.9"));
    assert_eq!(previous("v1.0.0-beta.1", &reached), Some("v0.32.0"));
    assert_eq!(previous("v1.0.0", &reached), Some("v1.0.0-rc.1"));
    assert_eq!(
        previous("v1.0.1-beta.1", &["v1.0.0", "v1.0.0-rc.1"]),
        Some("v1.0.0")
    );
    assert_eq!(previous("v0.32.0", &reached), None);
    // A tag of a higher version that the commit reaches is not before it.
    assert_eq!(
        previous("v1.0.0-beta.2", &["v1.0.0-beta.1", "v2.0.0"]),
        Some("v1.0.0-beta.1")
    );
}

#[test]
fn an_item_is_a_bullet_with_its_lines_or_a_paragraph_of_an_adopter_action() {
    let section = "Intro line.\n\n### Changes\n\n- one\n  wrapped\n- two\nlazy\n\n    indented after a blank\n- three\n\n```sh\n# not a heading\n\ncode\n```\n\n### Adopter action\n\nFirst paragraph\nstill first.\n- a list in it\n\nSecond.\n\nNone.\n";
    let b = blocks(section);
    assert_eq!(b.len(), 3);
    assert_eq!(b[0].heading, "");
    assert_eq!(b[0].items, ["Intro line."]);
    assert_eq!(b[1].heading, "### Changes");
    assert_eq!(
        b[1].items,
        [
            "- one\n  wrapped",
            "- two\nlazy\n\n    indented after a blank",
            "- three",
            "```sh\n# not a heading\n\ncode\n```"
        ]
    );
    assert_eq!(b[2].heading, "### Adopter action");
    assert_eq!(
        b[2].items,
        ["First paragraph\nstill first.\n- a list in it", "Second."]
    );
}

#[test]
fn what_is_new_is_the_items_the_tag_before_did_not_have() {
    let before = "### Changes\n\n- old one\n- old two\n  wrapped\n\n### Held back\n\n- held old\n\n### Adopter action\n\nOld action.\n";
    let now = "### Changes\n\n- old one\n- new one\n  wrapped too\n- old two\n  wrapped\n- new two\n\n### Held back\n\n- held old\n\n### Adopter action\n\nOld action.\n\nNew action\nover two lines.\n";
    assert_eq!(
        delta(now, before, "v1.0.0-beta.1"),
        "New since v1.0.0-beta.1.\n\n### Changes\n\n- new one\n  wrapped too\n- new two\n\n### Adopter action\n\nNew action\nover two lines."
    );
}

#[test]
fn an_adopter_action_with_nothing_new_reads_none_and_empty_headings_go() {
    let before = "### Changes\n\n- a\n\n### Adopter action\n\nDo X.\n";
    let now = "### Changes\n\n- a\n- b\n\n### Held back\n\n### Adopter action\n\nDo X.\n";
    assert_eq!(
        delta(now, before, "v0.1.0"),
        "New since v0.1.0.\n\n### Changes\n\n- b\n\n### Adopter action\n\nNone."
    );
    // No Adopter action heading at all still gets one.
    assert_eq!(
        delta("### Changes\n\n- b\n", "", "v0.1.0"),
        "New since v0.1.0.\n\n### Changes\n\n- b\n\n### Adopter action\n\nNone."
    );
    // A lone None. of the tag's own is not news, nor a None. replaced.
    assert_eq!(
        delta(
            "### Adopter action\n\nNone.\n",
            "### Adopter action\n\nNone.\n",
            "v0.1.0"
        ),
        "New since v0.1.0.\n\n### Adopter action\n\nNone."
    );
}

#[test]
fn after_a_release_the_empty_unreleased_makes_everything_new() {
    let now = "### Changes\n\n- first after\n\n### Adopter action\n\nRun it.\n";
    assert_eq!(
        delta(now, "", "v1.0.0"),
        "New since v1.0.0.\n\n### Changes\n\n- first after\n\n### Adopter action\n\nRun it."
    );
}

/// A repository whose CHANGELOG.md is committed and tagged in turn.
struct Repo {
    dir: TestDir,
}

impl Repo {
    fn new() -> Repo {
        let r = Repo {
            dir: TestDir::new("xtask-notes"),
        };
        r.git(&["init", "--quiet", "-b", "main"]);
        r
    }

    fn git(&self, a: &[&str]) {
        let o = Command::new("git")
            .current_dir(&*self.dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(a)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .output()
            .unwrap();
        assert!(o.status.success(), "git {a:?}");
    }

    fn tag(&self, text: &str, tag: &str) {
        fs::write(self.dir.join("CHANGELOG.md"), text).unwrap();
        self.git(&["add", "CHANGELOG.md"]);
        self.git(&["commit", "--quiet", "--allow-empty", "-m", tag]);
        self.git(&["tag", tag]);
    }

    fn notes(&self, tag: &str) -> Result<String, Fail> {
        let a = Args {
            name: tag.into(),
            file: None,
        };
        notes(&a, &self.dir.join("CHANGELOG.md"))
    }
}

#[test]
fn a_prerelease_without_a_section_gets_what_is_new_since_the_tag_before() {
    let r = Repo::new();
    r.tag(
        "# Changelog\n\n## Unreleased\n\n## v0.9.0 (2026-01-01)\n\n### Changes\n\n- nine\n\n### Adopter action\n\nNone.\n",
        "v0.9.0",
    );
    r.tag(
        "# Changelog\n\n## Unreleased\n\n### Changes\n\n- a\n\n### Adopter action\n\nDo A.\n\n## v0.9.0 (2026-01-01)\n\n### Changes\n\n- nine\n\n### Adopter action\n\nNone.\n",
        "v1.0.0-beta.1",
    );
    r.tag(
        "# Changelog\n\n## Unreleased\n\n### Changes\n\n- a\n- b\n\n### Adopter action\n\nDo A.\n\n## v0.9.0 (2026-01-01)\n\n### Changes\n\n- nine\n\n### Adopter action\n\nNone.\n",
        "v1.0.0-rc.1",
    );
    assert_eq!(
        r.notes("v1.0.0-beta.1").unwrap(),
        "New since v0.9.0.\n\n### Changes\n\n- a\n\n### Adopter action\n\nDo A."
    );
    assert_eq!(
        r.notes("v1.0.0-rc.1").unwrap(),
        "New since v1.0.0-beta.1.\n\n### Changes\n\n- b\n\n### Adopter action\n\nNone."
    );
    // The release itself has no section of its own in the file: an error.
    let e = r.notes("v1.0.0").unwrap_err().0;
    assert!(e.contains("no section for v1.0.0 in"), "{e}");
    assert!(e.contains("scripts/tag-release.sh names"), "{e}");
    // The file's own section of a tag is what it prints.
    assert_eq!(
        r.notes("v0.9.0").unwrap(),
        "### Changes\n\n- nine\n\n### Adopter action\n\nNone."
    );
    // A tag that is not in the repository cannot be read.
    let e = r.notes("v1.0.0-rc.9").unwrap_err().0;
    assert!(e.contains("cannot be made"), "{e}");
}

#[test]
fn a_tag_before_without_an_unreleased_section_fails_and_prints_nothing() {
    let r = Repo::new();
    r.tag(
        "# Changelog\n\n## v0.9.0\n\n### Changes\n\n- nine\n",
        "v0.9.0",
    );
    r.tag(
        "# Changelog\n\n## Unreleased\n\n### Changes\n\n- a\n\n## v0.9.0\n",
        "v1.0.0-beta.1",
    );
    let e = r.notes("v1.0.0-beta.1").unwrap_err().0;
    assert!(e.contains("at v0.9.0 has no Unreleased section"), "{e}");
}

/// A section over the limit, whose two actions stand between other items.
fn long_section() -> String {
    let filler = "- a change that nobody has to act on\n".repeat(400);
    format!(
        "### Changes\n\n{filler}\n{ACTION}\n\n{DO_THIS}\n\n### Known issues\n\n{filler}\n{ACTION}\n\nThen that."
    )
}

/// An action with a list, a trailing space, and a code block with a heading in it.
const DO_THIS: &str = "Set TEHAS_X.  \nThen:\n\n- one\n\n  more of one\n- two\n\n```sh\n### not a heading\n\ntehas update\n```\n\nAnd restart.";

fn link(tag: &str) -> String {
    format!("The full notes of {tag} are in https://github.com/tehas-app/tehas-factory/blob/{tag}/CHANGELOG.md")
}

/// The line of a page that leaves the known issues out.
fn link_known(tag: &str) -> String {
    let with = format!("notes of {tag}, with the known issues, are");
    link(tag).replace(&format!("notes of {tag} are"), &with)
}

#[test]
fn a_long_page_is_every_action_word_for_word_and_the_link() {
    let long = long_section();
    let want = format!("{ACTION}\n\n{DO_THIS}\n\nThen that.\n\n");
    for tag in ["v1.0.0", "v1.0.0-beta.1"] {
        assert_eq!(page(long.clone(), tag), want.clone() + &link_known(tag));
    }
    // A block left open among the changes hides no action.
    let open = long.replacen("- a change", "```\n- a change", 1);
    assert_eq!(page(open, "v1.0.0"), want + &link_known("v1.0.0"));
    // Without an action the link is all there is to say.
    let none = "- a change\n".repeat(2000);
    assert_eq!(page(none, "v1.0.0"), link("v1.0.0"));
}

/// The known issues stay while the page keeps within the limit with them, the
/// actions first; else the line says where they are.
#[test]
fn a_long_page_keeps_the_known_issues_that_fit_or_says_where_they_are() {
    let changes = "- a change\n".repeat(2000);
    let tag = "v1.0.0";
    let of = |known: &str| {
        let full = format!("### Changes\n\n{changes}\n{KNOWN}\n\n{known}\n\n{ACTION}\n\nDo it.");
        page(full, tag)
    };
    let kept = |known: &str| format!("{ACTION}\n\nDo it.\n\n{KNOWN}\n\n{known}\n\n{}", link(tag));
    assert_eq!(of("- slow"), kept("- slow"));
    let room = PAGE_MAX_BYTES - kept("").len();
    let known = "k".repeat(room);
    assert_eq!(of(&known), kept(&known));
    assert_eq!(of(&known).len(), PAGE_MAX_BYTES);
    assert_eq!(
        of(&"k".repeat(room + 1)),
        format!("{ACTION}\n\nDo it.\n\n{}", link_known(tag))
    );
}

#[test]
fn a_page_up_to_the_limit_is_unchanged() {
    let start = "### Changes\n\n- ";
    let end = format!("\n\n{ACTION}\n\nDo it.");
    // Letters of two bytes, and one of one byte where the number is odd.
    let of = |len: usize| {
        let fill = len - start.len() - end.len();
        let fill = "\u{e9}".repeat(fill / 2) + &"a".repeat(fill % 2);
        format!("{start}{fill}{end}")
    };
    let (at, over) = (of(12_000), of(12_001));
    assert_eq!((at.len(), over.len()), (12_000, 12_001));
    assert_eq!(page(at.clone(), "v1.0.0"), at);
    assert_eq!(
        page(over, "v1.0.0"),
        format!("{ACTION}\n\nDo it.\n\n{}", link("v1.0.0"))
    );
}

/// A code block is closed by a fence as long as its own, so a shorter one in it
/// is text, and so is what follows that.
#[test]
fn a_shorter_fence_closes_no_longer_one_in_an_action() {
    let changes = "- a change\n".repeat(2000);
    for (long, short) in [("````", "```"), ("~~~~~", "~~~")] {
        let action = format!(
            "Write this:\n\n{long}md\n{short}\n### not a heading\n{short}\n{long}\n\nThen restart."
        );
        let full = format!("### Changes\n\n{changes}\n{ACTION}\n\n{action}\n\n### Other\n\n- x");
        assert_eq!(
            page(full, "v1.0.0"),
            format!("{ACTION}\n\n{action}\n\n{}", link("v1.0.0"))
        );
    }
}

/// A fence with a word after it, inside a block, is text of the block.
#[test]
fn a_fence_with_a_word_closes_no_block() {
    let changes = "- a change\n".repeat(2000);
    let action = "Write this:\n\n```\n```sh\n### not a heading\n```\n\nThen restart.";
    let full = format!("### Changes\n\n{changes}\n{ACTION}\n\n{action}\n\n### Other\n\n- x");
    let want = format!("{ACTION}\n\n{action}\n\n{}", link("v1.0.0"));
    assert_eq!(page(full, "v1.0.0"), want);
    let item = "- x\n```\n```sh\n\n- not an item\n```";
    let one = blocks(&format!(
        "### Changes\n\n{item}\n- y\n- ```z``` is code\n\n- w"
    ));
    assert_eq!(one[1].items, [item, "- y", "- ```z``` is code", "- w"]);
}

/// The target of a link stands anywhere in a section; a page of a part of it
/// has the ones that its links name, once.
#[test]
fn a_page_has_the_targets_of_its_links() {
    let changes = "- a change\n".repeat(2000);
    let given = "[The Guide]: https://example.invalid/g\n[other]: https://example.invalid/o";
    let full = |action: &str| format!("### Changes\n\n{changes}\n{given}\n\n{ACTION}\n\n{action}");
    for (action, links) in [
        (
            "Read [this][the guide].",
            "[The Guide]: https://example.invalid/g\n\n",
        ),
        (
            "Read [the guide], [other] things.",
            "[The Guide]: https://example.invalid/g\n[other]: https://example.invalid/o\n\n",
        ),
        ("Read [other].\n\n[Other]: https://example.invalid/2", ""),
        ("Read the guide.", ""),
    ] {
        let want = format!("{ACTION}\n\n{action}\n\n{links}{}", link("v1.0.0"));
        assert_eq!(page(full(action), "v1.0.0"), want);
        assert!(action_alone(&want));
    }
    // What is new since the tag before keeps the target that was there already.
    let now = format!("### Changes\n\n- see [other]\n- old\n\n{given}");
    let new = delta(
        &now,
        &format!("### Changes\n\n- old\n\n{given}"),
        "v1.0.0-beta.1",
    );
    assert_eq!(new, format!("New since v1.0.0-beta.1.\n\n### Changes\n\n- see [other]\n\n{ACTION}\n\nNone.\n\n[other]: https://example.invalid/o"));
}

/// An action under a heading that is not the one of an action is refused by the
/// line, on a long page and on a short one.
#[test]
fn a_heading_that_is_nearly_the_adopter_action_is_refused_and_named() {
    let r = Repo::new();
    for heading in [
        "### Adopter actions",
        "### Adopter Action",
        "### adopter action",
        "## # ADOPTER",
        "#### Adopter action",
        "# Adopter action",
        "###Adopter action",
        " ### Adopter action",
        "### Action for adopters",
        "Adopter action\n---",
    ] {
        for changes in ["- a change\n".to_string(), "- a change\n".repeat(2000)] {
            let section =
                format!("### Changes\n\n{changes}\n{ACTION}\n\nDo A.\n\n{heading}\n\nDo B.");
            let line = heading.lines().next().unwrap().trim();
            assert_eq!(misnamed(&section), Some(line), "{heading}");
            if heading.starts_with("## ") {
                continue;
            }
            fs::write(
                r.dir.join("CHANGELOG.md"),
                format!("## v1.0.0 (2026-01-01)\n\n{section}\n"),
            )
            .unwrap();
            let why = r.notes("v1.0.0").unwrap_err().0;
            assert!(why.contains(&format!("the heading \"{line}\"")), "{why}");
        }
    }
}

#[test]
fn a_line_that_is_no_heading_may_name_the_adopter() {
    for text in [
        "### Adopter action\n\nWhat the adopter does.",
        "### Adopter action  \n\nDo it.",
        "- The adopter reads #1\n- more",
        "```sh\n# for the adopter\n```",
        "````\n```\n### Adopter actions\n```\n# adopter\n````",
        "```\n```sh\n# adopter\n```",
        "The adopter reads on.\n\n---",
    ] {
        assert_eq!(misnamed(text), None, "{text}");
    }
    // A block that is closed, or never was one, hides no heading after it.
    for text in [
        "```sh\nx\n```\n### Adopter actions",
        "```x``` is code\n### Adopter actions",
        "~~~\n```\n~~~\n### Adopter actions",
        // Nor does one that is left open, a later block beside it or not.
        "```sh\nx\n### Adopter actions",
        "```sh\nx\n### Adopter actions\n```sh\ny\n```",
        "```\nx\n### Adopter actions\n```\ny\n```",
        "```\nx\n```\n~~~\n### Adopter actions\n```\ny\n```",
    ] {
        assert_eq!(misnamed(text), Some("### Adopter actions"), "{text}");
    }
}

/// No section of the changelog as it is may be refused.
#[test]
fn every_section_of_the_real_changelog_names_its_action_right() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../CHANGELOG.md");
    let text = fs::read_to_string(file).unwrap();
    let names = text.lines().filter_map(|l| l.strip_prefix("## "));
    let mut releases = 0;
    for name in names {
        let name = name.split(' ').next().unwrap();
        releases += usize::from(version::is_tag(name));
        let section = section(&text, name).unwrap();
        assert_eq!(misnamed(&section), None, "{name}");
    }
    assert!(releases >= 117, "{releases}");
}

#[test]
fn an_action_longer_than_the_limit_is_not_cut() {
    let action = "Do one more thing by hand.\n\n".repeat(1000);
    let action = action.trim_end();
    let full = format!("### Changes\n\n- x\n\n{ACTION}\n\n{action}");
    assert_eq!(
        page(full, "v1.0.0"),
        format!("{ACTION}\n\n{action}\n\n{}", link("v1.0.0"))
    );
}

/// The section of a final, what is new in a prerelease, and Unreleased, each
/// read from the file as the script reads them.
#[test]
fn the_page_of_a_tag_is_short_and_unreleased_is_whole() {
    let r = Repo::new();
    let long = long_section();
    let none = "# Changelog\n\n## Unreleased\n";
    r.tag(none, "v0.9.0");
    r.tag(&format!("{none}\n{long}\n"), "v1.0.0-beta.1");
    let beta = r.notes("v1.0.0-beta.1").unwrap();
    assert!(beta.len() < 1000, "{}", beta.len());
    assert!(beta.contains("Then that."), "{beta}");
    assert!(beta.ends_with(&link_known("v1.0.0-beta.1")), "{beta}");
    assert_eq!(r.notes("Unreleased").unwrap(), long);
    r.tag(
        &format!("{none}\n## v1.0.0 (2026-01-01)\n\n{long}\n"),
        "v1.0.0",
    );
    assert_eq!(r.notes("v1.0.0").unwrap(), page(long, "v1.0.0"));
}

#[test]
fn the_page_of_a_real_long_release_is_its_actions() {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../CHANGELOG.md");
    let a = Args {
        name: "v2.2.0".into(),
        file: None,
    };
    let full = whole(&a, &file).unwrap();
    assert!(full.len() > 60_000, "{}", full.len());
    let (_, action) = full.split_once(&format!("{ACTION}\n\n")).unwrap();
    let action = action.split("\n### ").next().unwrap().trim_matches('\n');
    assert_eq!(
        notes(&a, &file).unwrap(),
        format!("{ACTION}\n\n{action}\n\n{}", link_known("v2.2.0"))
    );
}
