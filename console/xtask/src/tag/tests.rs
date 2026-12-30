//! The decisions of the tag over text, and the task itself over a scratch
//! remote, its code host the ports' fake: the polyfills, the pinned tools
//! and the changelog fragments, each case as test/tag_release_test.sh ran it
//! through the script. That file keeps the script's glue and the release
//! gate's runs. Here the release gate answers through a gh stub in bin/: a
//! green run with the proofs on every commit the remote holds, so a case
//! that reaches the final gate passes it. What skips that gate is refused
//! for a release candidate and a final, and the two cases that name the
//! skips say so.

#[path = "../../tests/graph/mod.rs"]
mod graph;
#[path = "../../tests/roads/mod.rs"]
mod roads;

use super::*;
use std::fs;
use tehas_core::testdir::TestDir;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{Actor, Caller, ChangeFilter, ChangeStates, Item, Site, Write};

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|a| a.to_string()).collect()
}

fn args(v: &[&str]) -> Args {
    match parse(&s(v), Path::new("/")).unwrap() {
        Parsed::Run(a) => a,
        Parsed::Help => panic!("help"),
    }
}

#[test]
fn the_arguments_are_read_in_order() {
    assert_eq!(args(&[]), Args::default());
    let a = args(&[
        "--minor",
        "--pre",
        "beta",
        "--no-verify",
        "--message",
        "by hand",
        "--remote",
        "up",
        "--no-pins",
        "--dry-run",
    ]);
    assert_eq!(a.part, Part::Minor);
    assert!(!a.verify && !a.pins && a.dry);
    assert_eq!((a.message.as_str(), a.remote.as_str()), ("by hand", "up"));
    assert_eq!(args(&["--major", "--patch"]).part, Part::Patch);
    assert_eq!(args(&[]).pre, None);
    assert_eq!(args(&["--pre", "beta"]).pre, Some(Pre::Beta));
    assert_eq!(
        parse(&s(&["--pre", "gamma"]), Path::new("/")),
        Err("--pre needs alpha, beta or rc".into())
    );
    assert_eq!(
        parse(&s(&["--pre"]), Path::new("/")),
        Err("--pre needs alpha, beta or rc".into())
    );
    let a = args(&["--pre", "alpha", "--gate-wait", "5"]);
    assert!(a.verify);
    assert_eq!(a.gate_wait, 5);
    assert_eq!(
        parse(&s(&["--gate-wait", "soon"]), Path::new("/")),
        Err("--gate-wait needs a number of minutes".into())
    );
    assert_eq!(
        parse(&s(&["--bogus"]), Path::new("/")),
        Err("unknown argument: --bogus".into())
    );
    assert_eq!(
        parse(&s(&["--message"]), Path::new("/")),
        Err("--message needs a text".into())
    );
    assert_eq!(
        parse(&s(&["--remote"]), Path::new("/")),
        Err("--remote needs a name".into())
    );
    assert_eq!(
        parse(&s(&["--help", "--bogus"]), Path::new("/")),
        Ok(Parsed::Help)
    );
    assert_eq!(
        parse(&s(&["--bogus", "-h"]), Path::new("/")).unwrap_err(),
        "unknown argument: --bogus"
    );
}

#[test]
fn rukas_caps_needs_a_file_and_is_made_absolute() {
    let d = TestDir::new("xtask-tag-caps");
    fs::create_dir(d.join("sub")).unwrap();
    fs::write(d.join("sub/caps.json"), "{}").unwrap();
    let parsed = |v: &str| parse(&s(&["--rukas-caps", v]), &d);
    for v in [
        "sub/caps.json",
        "./sub/../sub/caps.json",
        &d.join("sub/caps.json").display().to_string(),
    ] {
        match parsed(v).unwrap() {
            Parsed::Run(a) => assert_eq!(a.rukas_caps, Some(d.join("sub/caps.json")), "{v}"),
            Parsed::Help => panic!(),
        }
    }
    for v in ["sub", "none.json", ""] {
        assert_eq!(parsed(v), Err("--rukas-caps needs a file".into()), "{v}");
    }
    assert!(parse(&s(&["--rukas-caps"]), &d).is_err());
}

#[test]
fn a_branch_is_named_for_an_alpha_a_beta_or_a_patch_only() {
    let a = args(&["--pre", "alpha", "--branch", "v22_riphub"]);
    assert_eq!(a.branch.as_deref(), Some("v22_riphub"));
    assert_eq!(
        args(&["--pre", "beta", "--branch", "v22_riphub"])
            .branch
            .as_deref(),
        Some("v22_riphub")
    );
    assert_eq!(args(&[]).branch, None);
    let refused = Err("--branch is for an alpha, a beta or a patch: any other release candidate or final is tagged on the default branch".into());
    for pre in [&[][..], &["--pre", "rc"]] {
        for kind in [&["--minor"][..], &["--major"], &["--version", "v2.3.0"]] {
            let v = [&["--branch", "v2.3"], pre, kind].concat();
            assert_eq!(parse(&s(&v), Path::new("/")), refused, "{v:?}");
        }
        for kind in [&[][..], &["--patch"], &["--version", "v2.3.10"]] {
            let v = [&["--branch", "v2.3"], pre, kind].concat();
            assert_eq!(args(&v).branch.as_deref(), Some("v2.3"), "{v:?}");
        }
    }
    for bad in [
        &["--branch"][..],
        &["--pre", "alpha", "--branch", "--dry-run"][..],
    ] {
        assert_eq!(
            parse(&s(bad), Path::new("/")),
            Err("--branch needs a branch name".into())
        );
    }
}

#[test]
fn a_prerelease_is_taken_from_the_branch_named_for_its_minor() {
    assert_eq!(prerelease_branch("v2.2.0"), "v22_riphub");
    assert_eq!(prerelease_branch("v2.3.0"), "v2.3");
    assert_eq!(prerelease_branch("v2.20.0"), "v2.20");
    assert_eq!(prerelease_branch("v10.0.3"), "v10.0");
}

/// Whether a tag pattern of the release workflow takes `tag`: the only
/// special part the patterns use is `[0-9]+`, one digit or more.
fn pattern_takes(pattern: &str, tag: &str) -> bool {
    let mut rest = tag;
    let mut parts = pattern.split("[0-9]+").peekable();
    while let Some(text) = parts.next() {
        let Some(after) = rest.strip_prefix(text) else {
            return false;
        };
        rest = after.trim_start_matches(|c: char| c.is_ascii_digit());
        if parts.peek().is_some() && rest.len() == after.len() {
            return false;
        }
        if parts.peek().is_none() {
            rest = after;
        }
    }
    rest.is_empty()
}

#[test]
fn a_pre_alpha_starts_no_release() {
    let workflow = include_str!("../../../../.github/workflows/release.yml");
    let patterns: Vec<&str> = workflow
        .lines()
        .filter_map(|l| l.strip_prefix("      - 'v")?.strip_suffix('\''))
        .collect();
    assert_eq!(patterns.len(), 4);
    let starts = |tag: &str| patterns.iter().any(|p| pattern_takes(p, &tag[1..]));
    for tag in ["v2.3.0", "v2.3.0-alpha.1", "v2.3.0-beta.12", "v2.3.0-rc.1"] {
        assert!(starts(tag), "{tag}");
    }
    for tag in ["v2.3.0-alpha.0.1", "v2.3.0-alpha.0.12", "v2.3.0-alpha."] {
        assert!(!starts(tag), "{tag}");
    }
}

#[test]
fn the_head_of_a_named_branch_is_its_own_line() {
    let text = "aaa1\trefs/heads/v22_riphub\nbbb2\trefs/heads/v22_riphub-old\n";
    assert_eq!(branch_head(text, "v22_riphub"), Some("aaa1".into()));
    assert_eq!(branch_head(text, "v22"), None);
    assert_eq!(branch_head("", "v22_riphub"), None);
}

#[test]
fn the_remote_head_names_the_branch_and_its_commit() {
    let text = "ref: refs/heads/main\tHEAD\n0123abc\tHEAD\n";
    assert_eq!(remote_head(text), Some(("main".into(), "0123abc".into())));
    assert_eq!(
        remote_head("ref: refs/heads/trunk  HEAD\nfff HEAD"),
        Some(("trunk".into(), "fff".into()))
    );
    assert_eq!(remote_head("0123abc\tHEAD\n"), None);
    assert_eq!(remote_head("ref: refs/heads/main\tHEAD\n"), None);
    assert_eq!(remote_head("ref: refs/heads/main\tHEADS\n0\tHEAD\n"), None);
    assert_eq!(remote_head(""), None);
}

#[test]
fn the_newest_release_is_the_first_vxyz() {
    assert_eq!(
        newest("v2.0.0-rc1\nv1.10.0\nv1.9.0\n"),
        Some("v1.10.0".into())
    );
    assert_eq!(newest("vnext\nv1\n"), None);
    assert_eq!(newest(""), None);
}

#[test]
fn the_newest_release_passes_over_prereleases() {
    assert_eq!(
        newest("v1.0.0-rc.1\nv1.0.0-beta.2\nv1.0.0-alpha.1\nv0.30.7\n"),
        Some("v0.30.7".into())
    );
}

#[test]
fn the_next_prerelease_counts_on_within_its_stage() {
    let tags = "v1.0.0-alpha.2\nv1.0.0-alpha.10\nv1.0.0-alpha.1\nv0.30.7\nv0.31.0-beta.4\n";
    let next = |tags, stage| next_prerelease(tags, "v1.0.0", stage);
    assert_eq!(
        next(tags, Pre::Alpha),
        Ok(("v1.0.0-alpha.11".into(), Some("v1.0.0-alpha.10".into())))
    );
    assert_eq!(next(tags, Pre::Beta), Ok(("v1.0.0-beta.1".into(), None)));
    assert_eq!(next(tags, Pre::Rc).unwrap().0, "v1.0.0-rc.1");
    assert_eq!(next("", Pre::Alpha), Ok(("v1.0.0-alpha.1".into(), None)));
    // A stage does not go back.
    let beta = "v1.0.0-beta.1\nv1.0.0-alpha.3\n";
    assert_eq!(
        next(beta, Pre::Alpha),
        Err("v1.0.0-beta.1 is out; an alpha of v1.0.0 cannot come after it".into())
    );
    assert_eq!(
        next(beta, Pre::Beta),
        Ok(("v1.0.0-beta.2".into(), Some("v1.0.0-beta.1".into())))
    );
}

#[test]
fn a_named_version_may_skip_releases_but_not_go_back() {
    assert_eq!(
        args(&["--version", "v1.4.0"]).version.as_deref(),
        Some("v1.4.0")
    );
    for bad in [
        &["--version"][..],
        &["--version", "1.4.0"],
        &["--version", "v1.4.0-beta.1"],
    ] {
        assert_eq!(
            parse(&s(bad), Path::new("/")),
            Err("--version needs a release, vX.Y.Z".into())
        );
    }
    let pick = |latest, v| chosen_version(latest, Part::Patch, Some(v));
    assert_eq!(pick(Some("v1.2.0"), "v1.4.0"), Ok("v1.4.0".into()));
    assert_eq!(pick(Some("v1.9.0"), "v1.10.0"), Ok("v1.10.0".into()));
    assert_eq!(pick(None, "v0.3.0"), Ok("v0.3.0".into()));
    assert_eq!(
        pick(Some("v1.2.0"), "v1.2.0"),
        Err("v1.2.0 does not come after v1.2.0".into())
    );
    assert_eq!(
        pick(Some("v1.10.0"), "v1.9.0"),
        Err("v1.9.0 does not come after v1.10.0".into())
    );
    assert_eq!(
        chosen_version(Some("v1.2.0"), Part::Minor, None),
        Ok("v1.3.0".into())
    );
}

#[test]
fn a_named_version_is_tagged_with_its_prerelease() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nSet X.\n");
    assert_eq!(r.run(&["--version", "v0.1.0"]), 1);
    assert_eq!(r.run(&["--version", "v0.3.0", "--pre", "beta"]), 0);
    assert_eq!(r.tags(), "v0.1.0 v0.3.0-beta.1");
}

#[test]
fn the_next_version_raises_one_part_and_resets_those_below() {
    assert_eq!(next_version(Some("v0.7.6"), Part::Patch), "v0.7.7");
    assert_eq!(next_version(Some("v0.7.6"), Part::Minor), "v0.8.0");
    assert_eq!(next_version(Some("v0.7.6"), Part::Major), "v1.0.0");
    assert_eq!(next_version(Some("v1.9.19"), Part::Patch), "v1.9.20");
    assert_eq!(next_version(None, Part::Patch), "v0.0.1");
    assert_eq!(next_version(None, Part::Minor), "v0.1.0");
}

const LOG: &str = "# Changelog\n\n## Unreleased\n\n### Changes\n\n- a\n\n### Adopter action\n\nNone.\n\n## v0.1.1 (2026-10-21)\n\n\n### Adopter action\n\nSet X.\n\n## v0.1.10\n\nten\n";

#[test]
fn a_section_is_its_lines_up_to_the_next_heading() {
    assert_eq!(
        section(LOG, "Unreleased").as_deref(),
        Some("### Changes\n\n- a\n\n### Adopter action\n\nNone.")
    );
    assert_eq!(
        section(LOG, "v0.1.1").as_deref(),
        Some("### Adopter action\n\nSet X.")
    );
    assert_eq!(section(LOG, "v0.1.10").as_deref(), Some("ten"));
    assert_eq!(section(LOG, "v0.1.2"), None);
    assert_eq!(section(LOG, "v0.1"), None);
    assert_eq!(section("## v1.0.0\n\n\n", "v1.0.0").as_deref(), Some(""));
    assert_eq!(section("## v1.0.0", "v1.0.0").as_deref(), Some(""));
    // In a code block a line is text; a release's name is one all the same, so a
    // block that is left open runs into no other release.
    let of = |body: &str| {
        let log = format!("## v2.0.0\n\n{body}\n\n## v1.0.0\n\n```\n## b\n```\nold\n");
        assert_eq!(
            section(&log, "v1.0.0").as_deref(),
            Some("```\n## b\n```\nold"),
            "{body}"
        );
        section(&log, "v2.0.0").unwrap()
    };
    for whole in [
        "```sh\n## a\n```\nmore",
        "~~~~\n```\n## a\n~~~\n~~~~\nmore",
        "```\n```sh\n## a\n```\nmore",
        "```\nleft open",
    ] {
        assert_eq!(of(whole), whole);
    }
    for cut in [
        "```x``` y\n## a",
        "```\n## a",
        "```\nx\n```\n## a\n```\nx\n```",
    ] {
        assert_eq!(of(cut), cut.split("\n## a").next().unwrap(), "{cut}");
    }
}

#[test]
fn an_adopter_action_needs_a_line_under_its_heading() {
    assert!(adopter_action("### Adopter action\n\nNone."));
    assert!(adopter_action(
        "### Changes\n\n- a\n\n### Adopter action  \n  x"
    ));
    assert!(!adopter_action("### Changes\n\n- a"));
    assert!(!adopter_action(
        "### Adopter action\n\n \t\n### Held back\n\n- jq"
    ));
    assert!(!adopter_action("### Adopter actions\n\nNone."));
    // Any heading ends it, a deeper one too, as the awk of the script read it.
    assert!(!adopter_action("### Adopter action\n#### Root\nrun it"));
}

#[test]
fn changes_need_a_line_under_their_heading() {
    assert!(changes("### Changes\n\n- a\n\n### Adopter action\n\nNone."));
    assert!(!changes("### Adopter action\n\nNone."));
    assert!(!changes("### Changes\n\n### Adopter action\n\nNone."));
    assert!(!changes("### Changes\n \t\n"));
    assert!(!changes("### Changeset\n\n- a"));
}

#[test]
fn a_carried_polyfill_is_three_words_the_last_taking_the_rest() {
    let c = carried("someFeature up/r#1 up/r#2\n  other  up/r#3\nbare\n\n");
    assert_eq!(
        c,
        vec![
            Carried {
                feature: "someFeature".into(),
                issue: "up/r#1".into(),
                pr: "up/r#2".into()
            },
            Carried {
                feature: "other".into(),
                issue: "up/r#3".into(),
                pr: "".into()
            },
            Carried {
                feature: "bare".into(),
                issue: "".into(),
                pr: "".into()
            },
        ]
    );
    assert_eq!(
        split_ref("up-owner/pi-rukas#78"),
        ("up-owner/pi-rukas", "78")
    );
    assert_eq!(split_ref("78"), ("78", "78"));
}

#[test]
fn a_kept_polyfill_needs_live_upstream_work() {
    let c = carried(
        "open i#1 p#1\nmerged i#2 p#2\nclosed i#3 p#3\ngone i#4 p#4\nnoissue i#5 p#5\nnopr i#6\nunnamed\nexpired i#9 p#9\n",
    );
    let issue = |i: &str| i != "i#5";
    let pr = |p: &str| match p {
        "p#1" => Some(Upstream::Open),
        "p#2" => Some(Upstream::Merged),
        "p#3" => Some(Upstream::Closed),
        "p#9" => panic!("an expired polyfill is not asked about"),
        _ => None,
    };
    let (merged, untracked) = upstream(&c, &["expired"], "the pi-rukas of x", issue, pr);
    assert_eq!(
        merged,
        [
            "tag-release: p#2 is merged, but the pi-rukas of x does not set features.merged: its polyfill stays until a release has it; check the feature's name"
        ]
    );
    assert_eq!(
        untracked,
        [
            "    closed: its upstream pull request p#3 was closed without a merge",
            "    gone: its upstream pull request p#4 cannot be found",
            "    noissue: its upstream issue i#5 cannot be found",
            "    nopr: its upstream pull request is not named cannot be found",
            "    unnamed: its upstream issue is not named cannot be found",
        ]
    );
}

#[test]
fn the_pull_requests_say_what_they_do_and_what_waits() {
    let c = carried("a i#1 p#1\nb i#2 p#2\n");
    assert_eq!(
        polyfill_body("pi-rukas v1", &c, &["b"], "v0.2.0"),
        "pi-rukas v1 sets these features in its --capabilities answer, so tehas no longer needs its own polyfills of them:\n\n- features.b, upstream i#2 and p#2\n\nOpened by scripts/tag-release.sh, which tags v0.2.0 once this is merged."
    );
    assert_eq!(
        pins_body(&["moved jq: 1.8.1 to 1.8.2", "held node: 24"], "v0.2.0"),
        "Each pinned tool at the newest release of the major version it has, with its checksum, digest or lockfile:\n\n- moved jq: 1.8.1 to 1.8.2\n- held node: 24\n\nA held tool has a new major version out; moving to it is a person's call. CHANGELOG.md names both.\n\nOpened by scripts/tag-release.sh, which tags v0.2.0 once this is merged."
    );
    assert_eq!(
        pins_body(
            &[
                "moved jq: 1.8.1 to 1.8.2",
                "kept solid-js 2.0.3: 2.0.4 asks for @solidjs/signals ^2.0.4, and @solidjs/signals would be 2.0.3",
            ],
            "v0.2.0"
        ),
        "Each pinned tool at the newest release of the major version it has, with its checksum, digest or lockfile:\n\n- moved jq: 1.8.1 to 1.8.2\n\nA held tool has a new major version out; moving to it is a person's call. CHANGELOG.md names both.\n\nThese Solid pins stay where they are. A newer release of their major needs a version of another Solid package that this move does not take:\n\n- kept solid-js 2.0.3: 2.0.4 asks for @solidjs/signals ^2.0.4, and @solidjs/signals would be 2.0.3\n\nOpened by scripts/tag-release.sh, which tags v0.2.0 once this is merged."
    );
}

/// A bare remote with one commit tagged v0.1.0 and a clone the task runs in.
/// Its code host is the ports' fake: `code` is the project the remote names,
/// `up` the upstream project of a polyfill, `up-owner/pi-rukas`.
pub(super) struct Remote {
    dir: TestDir,
    code: World,
    up_world: std::cell::RefCell<World>,
    /// The world the pins move reads through: the pins module's own rig
    /// when a law planted a moving head, a mute world otherwise.
    pins: std::cell::RefCell<Option<crate::pins::tests::Fake>>,
    /// The published finals of its releases, and of pi-rukas.
    published: std::cell::RefCell<Result<Vec<String>, String>>,
    rukas_published: std::cell::RefCell<Result<Vec<String>, String>>,
    /// The public list of its releases, with their pages.
    listed: std::cell::RefCell<Result<Vec<Release>, String>>,
}

/// The code host of a fixture: the ports' fake answering every question.
/// It keeps the urls its repository view was asked for, so a law can say
/// the tool never reached it; `view` is what the view names, and a `None`
/// view names no project of the code host.
struct Asks {
    code: World,
    up: World,
    views: std::cell::RefCell<Vec<String>>,
    view: Option<String>,
    /// What it answers for the published finals, and for those of pi-rukas.
    published: Result<Vec<String>, String>,
    rukas_published: Result<Vec<String>, String>,
    listed: Result<Vec<Release>, String>,
}

impl Asks {
    /// The fake over the fixture's two worlds, its view naming `PROJECT`.
    fn plain(code: World, up: World) -> Asks {
        Asks {
            code,
            up,
            views: std::cell::RefCell::new(Vec::new()),
            view: Some(PROJECT.to_string()),
            published: Ok(Vec::new()),
            rukas_published: Ok(Vec::new()),
            listed: Ok(Vec::new()),
        }
    }

    fn site(&self, project: &str) -> FakeSite {
        FakeSite::new(if project == UP { &self.up } else { &self.code })
    }
}

const BY: Actor = Actor::Operator;
const CALLER: Caller = Caller::new("tag-release");

impl CodeHost for Asks {
    fn project_of(&self, url: &str) -> Option<String> {
        self.views.borrow_mut().push(url.to_string());
        self.view.clone()
    }

    fn open_pulls(&self, project: &str) -> Result<Vec<(Branch, WebLink)>, String> {
        let filter = ChangeFilter {
            states: ChangeStates::Open,
            ..Default::default()
        };
        self.site(project)
            .code_host(&BY, CALLER)
            .and_then(|mut c| c.changes(&filter, ALL_MAX))
            .map(|whole| {
                whole
                    .items()
                    .iter()
                    .map(|d| (d.head.clone(), d.link.clone()))
                    .collect()
            })
            .map_err(|o| o.line().to_string())
    }

    fn pull_state(&self, project: &str, no: ChangeNo) -> Option<ChangeState> {
        let filter = ChangeFilter {
            states: ChangeStates::All,
            numbers: vec![no],
            ..Default::default()
        };
        let found = self
            .site(project)
            .code_host(&BY, CALLER)
            .and_then(|mut c| c.changes(&filter, ALL_MAX))
            .ok()?;
        found
            .items()
            .iter()
            .find(|d| d.no == no)
            .map(|d| d.state.clone())
    }

    fn has_issue(&self, project: &str, number: NonZeroU64) -> bool {
        matches!(
            self.site(project)
                .tickets(&BY, CALLER)
                .and_then(|mut t| t.what_is(number)),
            Ok(Item::Ticket(_))
        )
    }

    fn open_pull(&self, project: &str, change: &NewChange) -> Result<WebLink, String> {
        self.site(project)
            .code_host_writes(&BY, CALLER)
            .and_then(|mut w| w.open_change(change))
            .map(|posted| posted.link)
            .map_err(|o| o.line().to_string())
    }

    fn finals(&self, project: &str) -> Result<Vec<String>, String> {
        match project {
            PROJECT => self.published.clone(),
            UP => self.rukas_published.clone(),
            other => panic!("the releases of {other}"),
        }
    }

    fn listed(&self, project: &str) -> Result<Vec<Release>, String> {
        assert_eq!(project, PROJECT);
        self.listed.clone()
    }
}

/// The project a fixture's remote names.
const PROJECT: &str = "acme/widget";
/// The upstream of the polyfills.
const UP: &str = "up-owner/pi-rukas";

/// The release gate's workflow, in the clone that pushes.
const GATE_FILE: &str = "up/.github/workflows/release-gate.yml";

impl Remote {
    pub(super) fn new() -> Remote {
        let r = Remote {
            dir: TestDir::new("xtask-tag"),
            code: World::new().named(PROJECT),
            up_world: std::cell::RefCell::new(World::new().named(UP)),
            pins: std::cell::RefCell::new(None),
            published: std::cell::RefCell::new(Ok(vec!["v0.1.0".to_string()])),
            rukas_published: std::cell::RefCell::new(Ok(["v0.14.0", "v0.14.1"]
                .map(str::to_string)
                .to_vec())),
            listed: std::cell::RefCell::new(Ok(pages::coming(PROJECT, "v0.1.0", "- x")
                .into_iter()
                .collect())),
        };
        r.git(&["init", "--quiet", "--bare", "-b", "main", "origin.git"]);
        r.git(&["init", "--quiet", "-b", "main", "up"]);
        r.git(&["-C", "up", "remote", "add", "origin", "../origin.git"]);
        // A releasable head carries both plugin lists: the release packs
        // them into its tarball, and the tag step reads them at the head.
        r.write("up/api/plugins-default", "{\"api\":1,\"entries\":[]}\n");
        r.write(
            "up/api/plugins-blessed",
            "# one immutable repository id per line\n",
        );
        // And the adapter pin the rc-or-final gate reads at the head, a
        // release tag: a case that wants a refusal moves it to an alpha or
        // takes it away.
        r.write("up/api/adapter/component.pin", &pin_at("v1.0.0"));
        // And the RipHub gate files the tag gate reads, complete: a case
        // that wants a refusal takes one away or spoils one.
        r.write("up/.tehas/riphub-neutral.proof", PROOF_OK);
        r.write("up/.tehas/riphub-live-ledger.tsv", LEDGER_OK);
        r.write("up/.tehas/riphub-live-ledger-industry.tsv", INDUSTRY_OK);
        r.write("up/.tehas/riphub-count.max", "0\n");
        r.write("up/.tehas/riphub-red.list", "# nothing red\n");
        r.write("up/console/Cargo.toml", WORKSPACE_OK);
        r.write("up/scripts/riphub-count.py", COUNTER_TEXT);
        // The release gate's own file: a run counts with the head's blob of it.
        r.write(GATE_FILE, "name: release-gate\n");
        r.commit("the plugin lists");
        r.changelog("## Unreleased\n\n### Adopter action\n\nNone.\n");
        r.git(&["-C", "up", "tag", "v0.1.0"]);
        r.git(&["-C", "up", "push", "--quiet", "origin", "v0.1.0"]);
        r.git(&["clone", "--quiet", "origin.git", "work"]);
        // The task's own git commits and tags in this clone, with no global
        // identity on a runner.
        r.git(&["-C", "work", "config", "user.name", "t"]);
        r.git(&["-C", "work", "config", "user.email", "t@example.com"]);
        // The release gate on the speed lane: this gh answers a green run
        // with the proofs on every commit the remote holds, started from
        // each of its branches, so a case that reaches the final gate
        // passes it. It also reads the verify_hook
        // of the local gate stub, so a case can move the pi-rukas under the
        // gate however the gate is run.
        fs::create_dir_all(r.at("calls")).unwrap();
        let d = r.dir.display();
        r.exe(
            "bin/gh",
            &format!(
                "#!/usr/bin/env bash\necho \"$*\" >>\"{d}/calls/gh\"\ncase \"$1 $2\" in\n  \"run list\")\n    [ ! -f \"{d}/verify_hook\" ] || . \"{d}/verify_hook\"\n    mapfile -t heads < <(git -C \"{d}/origin.git\" for-each-ref --format='%(refname:short)' refs/heads)\n    printf '['\n    first=1\n    while read -r c; do\n      for b in \"${{heads[@]}}\"; do\n        [ \"$first\" = 1 ] || printf ','\n        first=0\n        printf '{{\"databaseId\":1,\"displayTitle\":\"release-gate %s with proofs and property tests\",\"headBranch\":\"%s\",\"headSha\":\"%s\",\"status\":\"completed\",\"conclusion\":\"success\",\"url\":\"https://fake.test/acme/widget/actions/runs/1\"}}' \"$c\" \"$b\" \"$(git -C \"{d}/origin.git\" rev-parse \"$b\")\"\n      done\n    done < <(git -C \"{d}/origin.git\" rev-list --all)\n    printf ']\\n' ;;\nesac\n"
            ),
        );
        // The python3 the counter of the head runs under: it keeps what it
        // was given and holds the head, unless a case writes what it says
        // and how it ends.
        r.exe(
            "bin/python3",
            &format!(
                "#!/usr/bin/env bash\necho \"$*\" >>\"{d}/calls/python3\"\ncat >\"{d}/count_stdin\"\n[ ! -f \"{d}/count_says\" ] || cat \"{d}/count_says\"\nexit \"$(cat \"{d}/count_rc\" 2>/dev/null || echo 0)\"\n"
            ),
        );
        r
    }

    fn git(&self, a: &[&str]) -> String {
        git_in(&self.dir, a)
    }

    /// A new commit on the remote's main with this CHANGELOG.md.
    fn changelog(&self, text: &str) {
        self.changelog_bytes(text.as_bytes());
    }

    fn changelog_bytes(&self, text: &[u8]) {
        fs::write(self.dir.join("up/CHANGELOG.md"), text).unwrap();
        self.git(&["-C", "up", "add", "CHANGELOG.md"]);
        self.git(&["-C", "up", "commit", "--quiet", "-m", "changelog"]);
        self.git(&["-C", "up", "push", "--quiet", "origin", "main"]);
    }

    /// The task over the remote. Nothing skips the final gate: the gh stub
    /// in bin/ answers a green run with the proofs on the head, so a case
    /// reaches its decisions without naming the gate.
    fn run(&self, v: &[&str]) -> u8 {
        let pins = self.pins.borrow();
        let mute = crate::pins::tests::mute_rig();
        let world: &dyn crate::pins::World = pins.as_ref().unwrap_or(&mute);
        run(
            &args(v),
            &self.dir.join("work"),
            &self.asks(),
            &self.programs(),
            world,
        )
    }

    fn asks(&self) -> Asks {
        Asks {
            published: self.published.borrow().clone(),
            rukas_published: self.rukas_published.borrow().clone(),
            listed: self.listed.borrow().clone(),
            ..Asks::plain(self.code.clone(), self.up_world.borrow().clone())
        }
    }

    /// What the task runs, as the operator's environment would name it: no
    /// console of its own, the task's PATH.
    fn programs(&self) -> Programs {
        let console = self.at("bin/console");
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut bin = self.at("bin").into_os_string();
        bin.push(":");
        bin.push(path);
        Programs {
            console: console.exists().then(|| console.into_os_string()),
            path: Some(bin),
        }
    }

    fn tags(&self) -> String {
        self.git(&["-C", "origin.git", "tag", "--list"])
            .replace('\n', " ")
    }
}

#[test]
fn a_head_that_carries_the_newest_tag_is_left_as_it_is() {
    let r = Remote::new();
    assert_eq!(r.run(&[]), 0);
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_new_head_is_tagged_and_pushed_and_the_worktree_removed() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n## v0.2.0 (2026-11-19)\n\n### Changes\n\n- x\n\n### Adopter action\n\nSet X.\n");
    assert_eq!(r.run(&["--minor", "--dry-run"]), 0);
    assert_eq!(r.tags(), "v0.1.0");
    assert_eq!(r.run(&["--minor", "--message", "by hand"]), 0);
    assert_eq!(r.tags(), "v0.1.0 v0.2.0");
    assert_eq!(
        r.git(&[
            "-C",
            "origin.git",
            "tag",
            "-l",
            "--format=%(contents:subject)",
            "v0.2.0"
        ]),
        "Release v0.2.0 - by hand"
    );
    assert_eq!(
        r.git(&["-C", "origin.git", "rev-parse", "v0.2.0^{commit}"]),
        r.git(&["-C", "origin.git", "rev-parse", "main"])
    );
    assert_eq!(
        r.git(&["-C", "work", "worktree", "list"]).lines().count(),
        1
    );
}

#[test]
fn a_head_without_the_default_entries_is_not_tagged() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.drop_file("api/plugins-default");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "api/plugins-default");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_head_without_the_blessed_list_is_not_tagged() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.drop_file("api/plugins-blessed");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "api/plugins-blessed");
    assert_eq!(r.tags(), "v0.1.0");
}

/// From v2.4.0 on an industry reads which industry a release needs.
#[test]
fn a_head_that_does_not_say_which_industry_it_needs_is_not_tagged_even_dry() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    let alpha = ["--version", "v2.4.0", "--pre", "alpha", "--dry-run"];
    let (code, heard) = r.tag(&alpha);
    assert_eq!(code, 1, "{heard}");
    says(
        &heard,
        "v2.4.0-alpha.1 has no api/requires.json; nothing was tagged",
    );
    let needs = |industry: &str| {
        let text = format!("{{\"api\": 1, \"industry\": \"{industry}\"}}\n");
        r.write("up/api/requires.json", &text);
        r.commit(industry);
        r.tag(&alpha)
    };
    let (code, heard) = needs("v2.3.2");
    assert_eq!(code, 1, "{heard}");
    says(&heard, "a release of v2.4 needs one of v2.4");
    let (code, heard) = needs("v2.4.0-alpha.1");
    assert_eq!(code, 1, "{heard}");
    says(
        &heard,
        "v2.4.0-alpha.1 has no console/xtask/relied-on.json; nothing was tagged",
    );
    r.write("up/console/xtask/relied-on.json", "{}\n");
    let (code, heard) = needs("v2.4.0-alpha.2");
    assert_eq!(code, 0, "{heard}");
    says(&heard, "would tag");
    assert_eq!(r.tags(), "v0.1.0");
}

/// The tag command holds a patch to the list of vX.Y.0, on its branch.
#[test]
fn a_patch_that_changes_what_an_industry_relies_on_is_not_tagged_even_dry() {
    let r = Remote::new();
    let needs = "{\"api\": 1, \"industry\": \"v2.4.0\"}\n";
    let list = |store: u64| {
        let text = format!("{{\"package\": [\"api\"], \"store\": {store}}}\n");
        r.write("up/console/xtask/relied-on.json", &text);
    };
    r.write("up/api/requires.json", needs);
    list(39);
    r.commit("what an industry reads");
    let text = "## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n\n\
        ## v2.4.1\n\n### Changes\n\n- y\n\n### Adopter action\n\nNone.\n";
    r.changelog(text);
    let up = |a: &[&str]| r.git(&[&["-C", "up"], a].concat());
    up(&["tag", "v2.4.0"]);
    up(&[
        "push",
        "--quiet",
        "origin",
        "v2.4.0",
        "main:refs/heads/v2.4",
    ]);
    r.published
        .borrow_mut()
        .as_mut()
        .unwrap()
        .insert(0, "v2.4.0".to_string());
    let patch = ["--patch", "--branch", "v2.4", "--dry-run"];
    let (code, heard) = r.tag(&patch);
    assert_eq!(code, 0, "{heard}");
    list(40);
    up(&["commit", "--quiet", "-am", "a step of the store"]);
    up(&["push", "--quiet", "origin", "main:refs/heads/v2.4"]);
    let (code, heard) = r.tag(&patch);
    assert_eq!(code, 1, "{heard}");
    says(
        &heard,
        "v2.4.1 changes what it relies on since v2.4.0: store: `39` is gone; store: `40` is new; nothing was tagged",
    );
}

#[test]
fn a_head_with_unparsable_default_entries_is_not_tagged_even_dry() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.write("up/api/plugins-default", "{\"api\":2,\"entries\":[]}\n");
    r.commit("bad default entries");
    let (status, heard) = r.tag(&["--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "api/plugins-default");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_head_without_either_plugin_list_is_not_tagged_even_dry() {
    for file in ["api/plugins-default", "api/plugins-blessed"] {
        let r = Remote::new();
        r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
        r.drop_file(file);
        let (status, heard) = r.tag(&[]);
        assert_eq!(status, 1, "{heard}");
        says(
            &heard,
            &format!("the head has no {file}; nothing was tagged"),
        );
        assert_eq!(r.tags(), "v0.1.0");
        // A dry run checks the lists the same way and would tag nothing.
        let (status, heard) = r.tag(&["--dry-run"]);
        assert_eq!(status, 1, "{heard}");
        says(
            &heard,
            &format!("the head has no {file}; nothing was tagged"),
        );
        assert!(!heard.contains("would tag"), "{heard}");
        assert_eq!(r.tags(), "v0.1.0");
    }
}

#[test]
fn a_final_refuses_a_head_without_the_adapter_pin() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.drop_file("api/adapter/component.pin");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(
        &heard,
        "the head has no api/adapter/component.pin; nothing was tagged",
    );
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_final_refuses_a_pin_naming_a_plugin_alpha_even_dry() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.write("up/api/adapter/component.pin", &pin_at("v2.0.0-alpha.4"));
    r.commit("an alpha pin");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(
        &heard,
        "the head's adapter pin names the plugin alpha v2.0.0-alpha.4; nothing was tagged",
    );
    assert_eq!(r.tags(), "v0.1.0");
    // A dry run refuses the same head.
    let (status, heard) = r.tag(&["--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(
        &heard,
        "the head's adapter pin names the plugin alpha v2.0.0-alpha.4; nothing was tagged",
    );
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_final_refuses_a_default_entry_naming_a_plugin_alpha() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.write("up/api/plugins-default", &defaults_at("2.0.0-alpha.4"));
    r.commit("an alpha entry");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(
        &heard,
        "the head's default entry of \"review\" names the plugin alpha 2.0.0-alpha.4; nothing was tagged",
    );
    assert_eq!(r.tags(), "v0.1.0");
}

/// A changelog that names the patch and the minor after v0.1.0.
const FINALS_NAMED: &str = "## Unreleased\n\n## v0.2.0 (2026-11-19)\n\n### Changes\n\n- x\n\n### Adopter action\n\nSet X.\n\n## v0.1.1 (2026-11-19)\n\n### Changes\n\n- x\n\n### Adopter action\n\nSet X.\n";

/// A remote whose head names these two plugin releases, the pin's and the
/// default entry's. The clone that tags still has the fixture's own files.
fn standing_on(pin: &str, entry: &str) -> Remote {
    let r = Remote::new();
    r.write("up/api/adapter/component.pin", &pin_at(pin));
    r.write("up/api/plugins-default", &defaults_at(entry));
    r.commit("the plugin's release");
    r.changelog(FINALS_NAMED);
    r
}

/// A patch and a minor final are both refused with `want`, dry or not, and
/// nothing is tagged or proposed.
#[track_caller]
fn no_final(r: &Remote, want: &str) {
    for part in ["--patch", "--minor"] {
        for v in [vec![part], vec![part, "--dry-run"]] {
            let (status, heard) = r.tag(&v);
            assert_eq!(status, 1, "{v:?}: {heard}");
            says(&heard, want);
            says(&heard, "; nothing was tagged");
            assert!(!heard.contains("would tag"), "{v:?}: {heard}");
            assert_eq!(r.tags(), "v0.1.0", "{v:?}");
            assert!(r.opened().is_empty(), "{v:?}");
        }
    }
}

#[test]
fn a_final_refuses_a_pin_that_names_no_final_of_the_plugin() {
    for named in ["v2.1.0-rc.2", "v2.1.0-beta.3"] {
        no_final(
            &standing_on(named, "2.1.0"),
            &format!("tag-release: api/adapter/component.pin names the plugin release {named}, which is not a final, and a final ships only a final of the plugin: publish the plugin's final and name it in api/adapter/component.pin and api/plugins-default first; nothing was tagged"),
        );
    }
}

#[test]
fn a_final_refuses_a_default_entry_that_names_no_final_of_the_plugin() {
    for named in ["2.1.0-rc.2", "2.1.0-beta.3"] {
        no_final(
            &standing_on("v2.1.0", named),
            &format!("tag-release: api/plugins-default names the plugin release {named}, which is not a final, and a final ships only a final of the plugin: publish the plugin's final and name it in api/adapter/component.pin and api/plugins-default first; nothing was tagged"),
        );
    }
}

#[test]
fn a_final_refuses_a_pin_or_an_entry_it_cannot_read() {
    for file in ["api/adapter/component.pin", "api/plugins-default"] {
        let r = standing_on("v2.1.0", "2.1.0");
        r.write(&format!("up/{file}"), "not what it was\n");
        r.commit("a file that does not read");
        no_final(&r, &format!("tag-release: {file}: "));
        r.drop_file(file);
        no_final(&r, &format!("tag-release: the head has no {file}"));
    }
}

#[test]
fn a_final_is_tagged_on_a_final_of_the_plugin() {
    for (part, tag) in [("--patch", "v0.1.1"), ("--minor", "v0.2.0")] {
        let r = standing_on("v2.1.0", "2.1.0");
        let (status, heard) = r.tag(&[part, "--message", "by hand"]);
        assert_eq!(status, 0, "{heard}");
        assert_eq!(r.tags(), format!("v0.1.0 {tag}"));
    }
}

#[test]
fn a_release_candidate_tags_a_pin_and_entry_naming_a_plugin_beta_or_candidate() {
    for named in ["2.1.0-beta.3", "2.1.0-rc.2"] {
        let r = standing_on(&format!("v{named}"), named);
        r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
        let (status, heard) = r.tag(&["--minor", "--pre", "rc", "--message", "by hand"]);
        assert_eq!(status, 0, "{heard}");
        assert_eq!(r.tags(), "v0.1.0 v0.2.0-rc.1");
    }
}

#[test]
fn a_core_alpha_tags_a_head_whose_pin_names_a_plugin_alpha() {
    let r = Remote::new();
    r.write("up/api/adapter/component.pin", &pin_at("v2.0.0-alpha.4"));
    r.commit("an alpha pin");
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    assert_eq!(r.run(&["--major", "--pre", "alpha"]), 0);
    assert_eq!(r.tags(), "v0.1.0 v1.0.0-alpha.1");
}

#[test]
fn a_prerelease_is_tagged_on_the_next_version_and_counted_on() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    assert_eq!(r.run(&["--major", "--pre", "alpha", "--dry-run"]), 0);
    assert_eq!(r.tags(), "v0.1.0");
    assert_eq!(r.run(&["--major", "--pre", "alpha"]), 0);
    assert_eq!(r.tags(), "v0.1.0 v1.0.0-alpha.1");
    // The same head again is left as it is.
    assert_eq!(r.run(&["--major", "--pre", "alpha"]), 0);
    assert_eq!(r.tags(), "v0.1.0 v1.0.0-alpha.1");
    r.changelog("## Unreleased\n\n### Changes\n\n- y\n\n### Adopter action\n\nNone.\n");
    assert_eq!(r.run(&["--major", "--pre", "alpha"]), 0);
    assert_eq!(r.run(&["--major", "--pre", "beta"]), 0);
    assert_eq!(
        r.tags(),
        "v0.1.0 v1.0.0-alpha.1 v1.0.0-alpha.2 v1.0.0-beta.1"
    );
    r.changelog("## Unreleased\n\n### Changes\n\n- z\n\n### Adopter action\n\nNone.\n");
    assert_eq!(r.run(&["--major", "--pre", "alpha"]), 1);
    // The release itself still follows the newest release, not a prerelease.
    r.changelog("## Unreleased\n\n## v1.0.0 (2026-11-19)\n\n### Changes\n\n- z\n\n### Adopter action\n\nNone.\n");
    assert_eq!(r.run(&["--major"]), 0);
    assert_eq!(
        r.tags(),
        "v0.1.0 v1.0.0 v1.0.0-alpha.1 v1.0.0-alpha.2 v1.0.0-beta.1"
    );
}

#[test]
fn a_prerelease_on_a_branch_is_tagged_on_its_own_minors_alone() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    for to in ["main:refs/heads/v0.2", "main:refs/heads/feature"] {
        r.git(&["-C", "up", "push", "--quiet", "origin", to]);
    }
    let alpha = |v: &[&str]| r.run(&[&["--pre", "alpha"], v].concat());
    assert_eq!(alpha(&["--minor", "--branch", "feature"]), 1);
    assert_eq!(alpha(&["--major", "--branch", "v0.2"]), 1);
    assert_eq!(r.tags(), "v0.1.0");
    assert_eq!(alpha(&["--minor", "--branch", "v0.2"]), 0);
    assert_eq!(r.tags(), "v0.1.0 v0.2.0-alpha.1");
}

/// The runs of the stand-in were started on the head of their branch. One that
/// is newer than the commit counts while the gate's file is the same, and the
/// command fetches it to see.
#[test]
fn a_run_on_a_head_with_another_gate_file_makes_no_tag() {
    for (moved, want) in [("on", 0), ("another", 1)] {
        let r = Remote::new();
        r.changelog(
            "## Unreleased\n\n## v0.1.1\n\n### Changes\n\n- y\n\n### Adopter action\n\nNone.\n",
        );
        // The branch moves on when the runs are asked for.
        if moved == "another" {
            r.write(GATE_FILE, "name: another\n");
        } else {
            r.write("up/more", "more\n");
        }
        r.git(&["-C", "up", "add", "-A"]);
        r.git(&["-C", "up", "commit", "--quiet", "-m", "on"]);
        let d = r.dir.display();
        let push = format!(
            "{} -C '{d}/up' push --quiet origin main\n",
            tehas_core::testing::GIT_BIN
        );
        r.write("verify_hook", &push);
        let (code, heard) = r.tag(&["--patch", "--gate-wait", "0"]);
        assert_eq!(code, want, "{heard}");
        assert_eq!(r.tags().contains("v0.1.1"), want == 0, "{}", r.tags());
        if want == 1 {
            says(&heard, "ran another release-gate.yml than the commit's");
        }
    }
    // A commit without the file has no gate to run.
    let r = Remote::new();
    r.changelog(
        "## Unreleased\n\n## v0.1.1\n\n### Changes\n\n- y\n\n### Adopter action\n\nNone.\n",
    );
    r.drop_file(".github/workflows/release-gate.yml");
    let (code, heard) = r.tag(&["--patch"]);
    assert_eq!(code, 1, "{heard}");
    says(&heard, "has no .github/workflows/release-gate.yml");
}

#[test]
fn a_later_minor_is_any_tag_of_a_higher_number() {
    for (tags, later) in [
        ("", false),
        ("v2.3.0 v2.3.9 v2.2.0 v1.9.0", false),
        ("v2.4.0-alpha.0.1", true),
        ("v2.4.0-alpha.1", true),
        ("v2.4.0-beta.2", true),
        ("v2.3.0-alpha.1 v2.2.9-beta.2 v2.3.9-rc.1", false),
        ("v2.4.0-rc.1", true),
        ("v2.3.0 v2.4.0", true),
        ("v2.10.0", true),
        ("v10.0.0", true),
        ("another-2.4.0 v2.4 v2.4.0- v2.4-rc.1 v2.4.x", false),
    ] {
        let lines = tags.replace(' ', "\n");
        assert_eq!(later_minor(&lines, "v2.3.1").is_some(), later, "{tags}");
    }
    assert_eq!(later_minor("v2.10.0", "v2.9.1"), Some("v2.10.0"));
    assert_eq!(later_minor("v2.9.0", "v2.10.1"), None);
    assert_eq!(later_minor("v9.9.9", "v10.0.0"), None);
    // The branch and its minor name each other.
    for minor in ["v2.1", "v2.2", "v2.3", "v3.0"] {
        assert_eq!(
            minor_made_on(prerelease_branch(&format!("{minor}.4"))),
            minor
        );
    }
}

/// A commit that holds a tag of a later minor, at whatever stage, gets no tag of
/// an older one, on the default branch or on the older one's own; the words name
/// the way through.
#[test]
fn a_commit_that_holds_a_later_minor_is_not_tagged_as_an_older_one() {
    for over in [
        "v0.2.0-alpha.0.1",
        "v0.2.0-alpha.1",
        "v0.2.0-beta.1",
        "v0.2.0-rc.1",
    ] {
        let r = Remote::new();
        r.changelog(TWO_MINORS);
        let up = |a: &[&str]| r.git(&[&["-C", "up"], a].concat());
        up(&["tag", over]);
        up(&["push", "--quiet", "origin", over, "main:refs/heads/v0.1"]);
        for v in [
            &["--patch"][..],
            &["--patch", "--pre", "rc"],
            &["--patch", "--pre", "alpha"],
            &["--patch", "--branch", "v0.1"],
            &["--patch", "--branch", "v0.1", "--pre", "beta"],
        ] {
            let (code, heard) = r.tag(v);
            assert_eq!(code, 1, "{v:?}: {heard}");
            says(
                &heard,
                &format!("holds {over}, of a later minor than v0.1.1"),
            );
            let way = if v.contains(&"--branch") {
                "Make v0.1 again from the last tag before that merge"
            } else {
                "is tagged on v0.1, with --patch --branch v0.1; nothing was tagged"
            };
            says(&heard, way);
        }
        assert_eq!(r.tags(), format!("v0.1.0 {over}"));
        // The later minor itself goes on.
        let (code, heard) = r.tag(&["--minor", "--pre", "rc", "--dry-run"]);
        assert_eq!(code, 0, "{heard}");
        // The final of a minor has no branch of its own to go to.
        up(&["tag", "v0.3.0-alpha.1"]);
        up(&["push", "--quiet", "origin", "v0.3.0-alpha.1"]);
        let (code, heard) = r.tag(&["--minor"]);
        assert_eq!(code, 1, "{heard}");
        says(&heard, "was merged into main before the final of this one");
    }
}

/// No tag of a later minor stands on the default branch while the minor before
/// it is open: its final would have no place there any more.
#[test]
fn a_later_minor_waits_on_its_branch_for_the_final_of_the_open_one() {
    for open in ["v0.2.0-alpha.1", "v0.2.0-rc.1"] {
        let r = Remote::new();
        r.changelog("## Unreleased\n\n### Changes\n\n- z\n\n### Adopter action\n\nNone.\n");
        let up = |a: &[&str]| r.git(&[&["-C", "up"], a].concat());
        up(&["tag", open]);
        up(&["push", "--quiet", "origin", open, "main:refs/heads/v0.3"]);
        let alpha = ["--version", "v0.3.0", "--pre", "alpha", "--dry-run"];
        for v in [&alpha[..], &["--version", "v0.3.0"]] {
            let (code, heard) = r.tag(v);
            assert_eq!(code, 1, "{v:?}: {heard}");
            says(
                &heard,
                &format!("{open} is out and its final v0.2.0 is not"),
            );
            says(
                &heard,
                "Until v0.2.0 is tagged, an alpha or a beta of v0.3.0 is tagged on v0.3, with --branch v0.3. A minor that is given up keeps its number: the next release of main takes it, with --version v0.2.0; nothing was tagged",
            );
        }
        // On its branch too, while main holds the head of it; not once the branch
        // has a commit of its own.
        let on = [&alpha[..], &["--branch", "v0.3"]].concat();
        let (code, heard) = r.tag(&on);
        assert_eq!(code, 1, "{heard}");
        says(
            &heard,
            &format!("{open} is out and its final v0.2.0 is not, and main holds the head of v0.3"),
        );
        says(&heard, "An alpha or a beta of v0.3.0 is tagged on a commit of v0.3 that main does not hold; nothing was tagged");
        let own = up(&["commit-tree", "-p", "main", "-m", "own", "main^{tree}"]);
        up(&[
            "push",
            "--quiet",
            "origin",
            &format!("{own}:refs/heads/v0.3"),
        ]);
        let (code, heard) = r.tag(&on);
        assert_eq!(code, 0, "{heard}");
        // The open minor goes on, and with its final out the later one starts.
        let (code, heard) = r.tag(&["--minor", "--pre", "rc", "--dry-run"]);
        assert_eq!(code, 0, "{heard}");
        up(&["tag", "v0.2.0"]);
        up(&["push", "--quiet", "origin", "v0.2.0"]);
        let (code, heard) = r.tag(&alpha);
        assert_eq!(code, 0, "{heard}");
    }
    assert_eq!(open_minor("v2.10.0-rc.1", Some("v2.9.0"), "v2.10.0"), None);
    // A patch of a minor whose final is out keeps no later minor waiting.
    for patch in ["v2.3.1-beta.1", "v2.3.1-rc.1"] {
        assert_eq!(open_minor(patch, Some("v2.3.0"), "v2.4.0"), None);
    }
    assert_eq!(open_minor("v2.3.0-\nv2.3-rc.1", None, "v2.4.0"), None);
    assert_eq!(
        open_minor("v2.9.0-rc.1", Some("v2.8.0"), "v2.10.0"),
        Some("v2.9.0-rc.1")
    );
}

/// The branch of a later minor that was squashed into this one brings no tag:
/// the file of its frozen names tells.
#[test]
fn a_commit_with_the_frozen_names_of_a_later_minor_is_not_tagged_as_an_older_one() {
    let r = Remote::new();
    r.write("up/api/surface-0.1.txt", "flag a\n");
    r.commit("the names of this minor");
    r.changelog(TWO_MINORS);
    let (code, heard) = r.tag(&["--patch", "--dry-run"]);
    assert_eq!(code, 0, "{heard}");
    r.write("up/api/surface-0.2.txt", "flag b\n");
    r.commit("the next minor, squashed");
    let up = |a: &[&str]| r.git(&[&["-C", "up"], a].concat());
    up(&["push", "--quiet", "origin", "main", "main:refs/heads/v0.1"]);
    for v in [&["--patch"][..], &["--patch", "--pre", "rc"]] {
        let (code, heard) = r.tag(v);
        assert_eq!(code, 1, "{v:?}: {heard}");
        says(
            &heard,
            "has api/surface-0.2.txt, the work of a later minor than v0.1.1",
        );
        says(&heard, "than v0.1.1: a patch of the older one is tagged on v0.1, with --patch --branch v0.1; nothing was tagged");
    }
    let (code, heard) = r.tag(&["--patch", "--branch", "v0.1"]);
    assert_eq!(code, 1, "{heard}");
    says(&heard, "Make v0.1 again from its last tag");
    assert_eq!(r.tags(), "v0.1.0");
    // The minor whose names they are is tagged.
    let (code, heard) = r.tag(&["--minor", "--pre", "rc", "--dry-run"]);
    assert_eq!(code, 0, "{heard}");
    let files = "api/surface-2.10.txt\napi/surface-2.x.txt\napi/surface-9.9.json";
    assert_eq!(later_surface(files, "v2.9.1"), Some("api/surface-2.10.txt"));
    assert_eq!(later_surface(files, "v2.10.0"), None);
}

/// Tags that cannot be read are no answer.
#[test]
fn a_head_whose_tags_cannot_be_read_is_not_tagged() {
    let r = Remote::new();
    r.changelog(TWO_MINORS);
    let up = |a: &[&str]| r.git(&[&["-C", "up"], a].concat());
    up(&["push", "--quiet", "origin", "main:refs/heads/v0.1"]);
    let v = ["--patch", "--branch", "v0.1", "--dry-run"];
    let (code, heard) = r.tag(&v);
    assert_eq!(code, 0, "{heard}");
    let at = r.origin(&["rev-parse", "v0.1"]);
    r.exe(
        "bin/git",
        &format!(
            "#!/bin/sh\ncase \"$*\" in *'tag --merged {at}') exit 128 ;; esac\n\
             PATH=${{PATH#*:}}\nexport PATH\nexec git \"$@\"\n"
        ),
    );
    let (code, heard) = r.tag(&v);
    assert_eq!(code, 1, "{heard}");
    says(&heard, "cannot read the tags that");
}

/// What the tagging command answers goes by the published finals too: a patch on
/// a branch holds the last of them, and is numbered after the newest tag.
#[test]
fn a_patch_holds_the_last_published_final_and_no_stopped_tag_holds_it_up() {
    let r = Remote::new();
    let section = "\n## v0.1.2\n\n### Changes\n\n- y\n\n### Adopter action\n\nNone.\n";
    r.changelog(&format!("{TWO_MINORS}{section}"));
    let up = |a: &[&str]| r.git(&[&["-C", "up"], a].concat());
    let on = |m: &str| up(&["commit", "--quiet", "--allow-empty", "-m", m]);
    up(&["push", "--quiet", "origin", "main:refs/heads/v0.1"]);
    on("on");
    up(&["tag", "v0.2.0-rc.1"]);
    up(&["push", "--quiet", "origin", "main", "v0.2.0-rc.1"]);
    let not = "no final of the minor made on v0.1 is published, and its newest tag is v0.1.0: publish the release of one first";
    let patch = |published: Result<Vec<&str>, &str>, words: &str, more: &[&str]| {
        let list = published.map(|p| p.iter().map(|t| t.to_string()).collect());
        *r.published.borrow_mut() = list.map_err(str::to_string);
        let (code, heard) = r.tag(&[&["--patch", "--branch", "v0.1"], more].concat());
        assert_eq!(code, u8::from(!words.is_empty()), "{words}: {heard}");
        says(&heard, words);
        heard
    };
    let dry = &["--dry-run"][..];
    for (published, words) in [
        (Ok(vec!["v0.1.0"]), ""),
        (Ok(vec!["v0.2.0", "v0.1.0"]), ""),
        (Ok(vec![]), not),
        (Ok(vec!["v0.2.0", "v0.1.1-rc.1", "v0.10.1"]), not),
        (
            Ok(vec!["v0.1.0", "v0.1.3"]),
            "v0.1.3 is published and there is no tag of it",
        ),
        (
            Err("later"),
            "cannot list the published releases: later; nothing was tagged",
        ),
    ] {
        patch(published.clone(), words, dry);
        if !words.is_empty() {
            patch(published, words, &[]);
        }
    }
    // The tag has to be there by its full name.
    let other = "refs/tags/v0.1.3";
    r.git(&["-C", "work", "tag", other, "v0.1.0"]);
    let gone = "v0.1.3 is published and there is no tag of it";
    patch(Ok(vec!["v0.1.0", "v0.1.3"]), gone, dry);
    r.git(&["-C", "work", "tag", "--delete", other]);
    r.git(&["-C", "work", "branch", "v0.1.3", "v0.1.0"]);
    patch(Ok(vec!["v0.1.0", "v0.1.3"]), gone, dry);
    assert_eq!(r.tags(), "v0.1.0 v0.2.0-rc.1");
    // v0.1.1 is tagged and its release is stopped: the cure is v0.1.2, whether
    // the branch holds that tag or not, and v0.1.0 is the one it has to hold.
    patch(Ok(vec!["v0.1.0"]), "", &[]);
    up(&["fetch", "--quiet", "--tags", "origin"]);
    up(&["switch", "--quiet", "-c", "v0.1", "v0.1.1"]);
    on("the cure");
    up(&["push", "--quiet", "origin", "v0.1"]);
    patch(Ok(vec!["v0.1.0"]), "", dry);
    up(&["reset", "--quiet", "--hard", "v0.1.0"]);
    r.write("up/CHANGELOG.md", &format!("{TWO_MINORS}{section}"));
    up(&["commit", "--quiet", "-a", "-m", "the cure beside it"]);
    up(&["push", "--quiet", "--force", "origin", "v0.1"]);
    patch(
        Ok(vec!["v0.1.0"]),
        "",
        &["--version", "v0.1.2", "--dry-run"],
    );
    // Published, it is the last one, compared as numbers, in whatever order.
    let held = "v0.1.1 is not on v0.1: merge the tag v0.1.1 into v0.1 first, not main";
    patch(Ok(vec!["v0.1.1", "v0.1.0"]), held, &[]);
    patch(Ok(vec!["v0.1.0", "v0.1.1"]), held, &[]);
    patch(Ok(vec!["v0.1.0"]), "", &[]);
    assert_eq!(r.tags(), "v0.1.0 v0.1.1 v0.1.2 v0.2.0-rc.1");
}

/// The first patch of a minor: its .0 was tagged on main, so the branch gets that
/// tag, and not main, which is on the later minor by then.
#[test]
fn the_first_patch_of_a_minor_needs_the_tag_of_its_final_on_the_branch() {
    for (merged, words) in [
        ("v0.1.0", ""),
        (
            "main",
            "Make v0.1 again from the last tag before that merge",
        ),
    ] {
        let r = Remote::new();
        r.changelog(TWO_MINORS);
        let up = |a: &[&str]| r.git(&[&["-C", "up"], a].concat());
        up(&["tag", "v0.2.0-beta.1"]);
        up(&["push", "--quiet", "origin", "v0.2.0-beta.1"]);
        up(&["switch", "--quiet", "-c", "v0.1", "v0.1.0~1"]);
        r.write("up/own", "x\n");
        up(&["add", "own"]);
        up(&["commit", "--quiet", "-m", "a fix"]);
        up(&["push", "--quiet", "origin", "v0.1"]);
        let v = ["--patch", "--branch", "v0.1"];
        let (code, heard) = r.tag(&v);
        assert_eq!(code, 1, "{heard}");
        says(
            &heard,
            "v0.1.0 is not on v0.1: merge the tag v0.1.0 into v0.1 first, not main",
        );
        up(&["merge", "--quiet", "--no-edit", merged]);
        if words.is_empty() {
            r.write("up/CHANGELOG.md", TWO_MINORS);
            up(&["commit", "--quiet", "-a", "-m", "its own section"]);
        }
        up(&["push", "--quiet", "origin", "v0.1"]);
        let (code, heard) = r.tag(&v);
        assert_eq!(code, u8::from(!words.is_empty()), "{merged}: {heard}");
        says(&heard, words);
    }
}

/// The question the operator's gh is asked for the published finals, put to a gh
/// that answers as the real one: every release is there, and one that is no
/// draft and no prerelease only when that is asked, thirty of them at most.
#[test]
fn the_published_finals_are_asked_for_without_drafts_and_all_of_them() {
    let r = Remote::new();
    r.exe(
        "bin/gh",
        "#!/usr/bin/env bash
[ \"$1 $2\" = 'release list' ] || exit 2
max=30 draft=v1.0.98 pre=v1.0.99-rc.1
for a; do
  [ \"$was\" != --limit ] || max=$a
  [ \"$was\" != --repo ] || [ \"$a\" = acme/widget ] || exit 1
  case $a in --exclude-drafts) draft= ;; --exclude-pre-releases) pre= ;; esac
  was=$a
done
for t in $draft $pre v1.0.{77..1}; do echo $t; done | head -n \"$max\" |
  sed 's/.*/{\"tagName\":\"&\"}/' | paste -sd, | sed 's/.*/[&]/'
",
    );
    let finals = finals_by(|only, fields| {
        let args = listing("release", PROJECT, only, fields);
        let out = Command::new(r.at("bin/gh")).args(args).output().unwrap();
        assert!(out.status.success());
        Ok(String::from_utf8(out.stdout).unwrap())
    });
    let all: Vec<String> = (1..=77).rev().map(|n| format!("v1.0.{n}")).collect();
    assert_eq!(finals, Ok(all));
}

/// Every road of the table, with the names the minors have.
#[test]
fn the_command_takes_the_roads_that_the_release_workflow_takes() {
    let r = Remote::new();
    r.write(
        "up/api/requires.json",
        "{\"api\": 1, \"industry\": \"v2.4.0\"}\n",
    );
    r.write("up/console/xtask/relied-on.json", "{}\n");
    r.commit("what an industry reads of every 2.4 of the table");
    r.changelog(TWO_MINORS);
    let origin = |a: &[&str]| r.git(&[&["-C", "work"], a].concat());
    origin(&["fetch", "--quiet", "origin"]);
    let base = origin(&["rev-parse", "origin/main"]);
    let at = roads::history(origin, &format!("{base}^{{tree}}"), Some(&base));
    for road in roads::roads() {
        for place in ["work", "origin.git"] {
            let old = r.git(&["-C", place, "tag", "--list", "v2*"]);
            if !old.is_empty() {
                let old: Vec<&str> = old.lines().collect();
                r.git(&[&["-C", place, "tag", "--delete"], &old[..]].concat());
            }
        }
        let (on, end) = road.on;
        let mut push = vec!["push", "--quiet", "--force", "origin"];
        let mut refs = vec![format!("{}:refs/heads/main", at[road.main])];
        refs.push(format!("{}:refs/heads/{on}", at[end]));
        if on == "main" {
            refs.pop();
        }
        for (tag, commit) in &road.tags {
            refs.push(format!("{}:refs/tags/{tag}", at[commit]));
        }
        push.extend(refs.iter().map(String::as_str));
        origin(&push);
        let list = road.published.iter().map(|t| t.to_string()).collect();
        *r.published.borrow_mut() = Ok(list);
        let (base, stage) = road.tag.split_once('-').unwrap_or((road.tag, ""));
        let mut v = vec!["--dry-run", "--version", base];
        if let Some((stage, _)) = stage.split_once('.') {
            v.extend(["--pre", stage]);
        }
        if on != "main" {
            v.extend(["--branch", on]);
        }
        // The arguments alone can refuse a branch.
        let (code, heard) = match parse(&s(&v), Path::new("/")) {
            Ok(_) => r.tag(&v),
            Err(why) => (64, why),
        };
        assert_eq!(code == 0, road.taken, "{road:?}: {heard}");
        if road.taken {
            says(&heard, &format!("would tag {on} at"));
            says(&heard, &format!(" as {} (", road.tag));
        }
    }
}

#[test]
fn the_published_finals_are_read_from_their_json() {
    let one = r#"[{"tagName":"v1.0.1"},{"tagName":"v1.0.0"}]"#;
    let tags = ["v1.0.1", "v1.0.0"].map(str::to_string).to_vec();
    assert_eq!(read_finals(one), Some(tags));
    assert_eq!(read_finals("[]"), Some(vec![]));
    for bad in ["", "{}", "[7]", r#"[{"name":"v1.0.1"}]"#] {
        assert_eq!(read_finals(bad), None, "{bad}");
    }
}

/// A changelog with a section for a patch and for the minor after it.
const TWO_MINORS: &str = "## Unreleased\n\n### Changes\n\n- z\n\n### Adopter action\n\nNone.\n\n\
    ## v0.2.0\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n\n\
    ## v0.1.1\n\n### Changes\n\n- y\n\n### Adopter action\n\nNone.\n";

#[test]
fn a_patch_is_tagged_on_its_branch_whatever_main_holds() {
    let r = Remote::new();
    // The branch v0.1 holds v0.1.0 and a commit that main does not.
    r.changelog(TWO_MINORS);
    r.git(&["-C", "up", "switch", "--quiet", "-c", "v0.1"]);
    let own = ["commit", "--quiet", "--allow-empty", "-m", "a fix"];
    r.git(&[&["-C", "up"], &own[..]].concat());
    let push = ["-C", "up", "push", "--quiet", "origin"];
    r.git(&[&push[..], &["v0.1", "v0.1:refs/heads/v0.3"]].concat());
    r.git(&["-C", "up", "switch", "--quiet", "main"]);
    let on = ["-C", "up", "commit", "--quiet", "--allow-empty", "-m", "on"];
    r.git(&on);
    r.git(&[&push[..], &["main"]].concat());
    let patch = |more: &[&str]| r.tag(&[&["--patch", "--branch", "v0.1"], more].concat());
    assert_eq!(patch(&["--dry-run"]).0, 0);
    r.git(&["-C", "up", "tag", "v0.2.0-beta.1"]);
    r.git(&[&push[..], &["v0.2.0-beta.1"]].concat());
    assert_eq!(patch(&["--dry-run"]).0, 0);
    r.git(&["-C", "up", "tag", "v0.2.0"]);
    r.git(&[&push[..], &["v0.2.0"]].concat());
    // A minor with no final, and a version of another minor, are not its own.
    let (code, heard) = r.tag(&["--branch", "v0.3"]);
    assert_eq!(code, 1, "{heard}");
    says(&heard, "no final of a minor made on v0.3 is out");
    let (code, heard) = patch(&["--version", "v0.2.1"]);
    assert_eq!(code, 1, "{heard}");
    says(&heard, "a patch of v0.2.1 is tagged on v0.2");
    // The alphas and betas of a patch count on from the last final of its
    // minor, and not from the later one; another minor's have no place here,
    // and the words do not lead v0.2.0 here.
    for stage in ["alpha", "beta"] {
        let (code, heard) = patch(&["--pre", stage, "--dry-run"]);
        assert_eq!(code, 0, "{heard}");
        says(&heard, &format!(" as v0.1.1-{stage}.1 ("));
        let (code, heard) = r.tag(&["--minor", "--branch", "v0.1", "--pre", stage]);
        assert_eq!(code, 1, "{heard}");
        says(
            &heard,
            "only a patch is tagged there now, with --patch --branch v0.1",
        );
        assert!(!heard.contains("merge"), "{heard}");
    }
    let (code, heard) = patch(&["--pre", "rc"]);
    assert_eq!(code, 0, "{heard}");
    let (code, heard) = patch(&[]);
    assert_eq!(code, 0, "{heard}");
    // Main has its cures only with a merge, and the command says so.
    says(
        &heard,
        "main does not hold v0.1.1: merge the tag v0.1.1 into main",
    );
    let (code, heard) = r.tag(&["--version", "v0.2.1", "--pre", "rc", "--dry-run"]);
    says(
        &heard,
        "v0.1.1 is not on main, so v0.2.1-rc.1 may lack what it cures",
    );
    assert_eq!(code, 0, "{heard}");
    let at = |rev: &str| r.git(&["-C", "origin.git", "rev-parse", rev]);
    assert_eq!(at("v0.1.1^{commit}"), at("v0.1"));
    assert_eq!(at("v0.1.1-rc.1^{commit}"), at("v0.1"));
    r.published
        .borrow_mut()
        .as_mut()
        .unwrap()
        .push("v0.1.1".into());
    // The next one holds the last: v0.1.1 is published, and not in a branch set back.
    r.git(&[&push[..], &["--force", "v0.1~1:refs/heads/v0.1"]].concat());
    let (code, heard) = patch(&[]);
    assert_eq!(code, 1, "{heard}");
    says(&heard, "v0.1.1 is not on v0.1");
}

/// The checkout may hold another parent for a commit, as a replaced object, as
/// a graft or in the commit graph: the command goes by the ones it was made with.
#[test]
fn a_commit_that_was_given_another_parent_moves_no_tag() {
    for by in graph::WAYS {
        let r = Remote::new();
        let work = |a: &[&str]| r.git(&[&["-C", "work"], a].concat());
        // The branch parts from main before v0.1.0, and the first of its two
        // commits seems to have v0.1.0 for its parent: git reads the last from
        // its own object.
        let on = |p: &str| work(&["commit-tree", "-p", p, "-m", "on", "v0.1.0^{tree}"]);
        let child = on("v0.1.0~1");
        let top = on(&child);
        let to = format!("{top}:refs/heads/v0.1");
        work(&["push", "--quiet", "origin", &to]);
        work(&["fetch", "--quiet", "origin"]);
        let parent = work(&["rev-parse", "v0.1.0^{commit}"]);
        graph::other_parent(&r.at("work"), by, &child, &parent);
        let merged = work(&["tag", "--merged", &top]);
        assert!(merged.contains("v0.1.0"), "{merged}");
        let (code, heard) = r.tag(&["--patch", "--branch", "v0.1", "--dry-run"]);
        assert_eq!(code, 1, "{by}: {heard}");
        says(&heard, "v0.1.0 is not on v0.1");
    }
}

/// A patch that was made on its branch is named while main lacks it: the last
/// of each older minor of the same major.
#[test]
fn the_last_patch_of_an_older_minor_that_main_lacks_is_named() {
    let tags = "v2.4.0\nv2.3.10-rc.1\nv2.3.9\nv2.3.1\nv2.2.4\nv2.2.3\nv2.1.0\nv1.9.9";
    let named = |held: &str, next: &str| lacked(tags, &held.replace(' ', "\n"), next);
    assert_eq!(named("v2.4.0 v2.3.1 v2.2.4 v2.1.0", "v2.4.1"), ["v2.3.9"]);
    assert_eq!(named("v2.4.0 v2.3.9 v2.1.0", "v2.4.1"), ["v2.2.4"]);
    assert_eq!(named("v2.2.4 v2.1.0", "v2.3.10"), [""; 0]);
    assert_eq!(named("", "v3.0.0"), [""; 0]);
}

#[test]
fn a_prerelease_is_tagged_on_a_head_that_carries_the_newest_release() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n\n## v0.2.0 (2026-11-19)\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    assert_eq!(r.run(&["--minor"]), 0);
    assert_eq!(r.run(&["--major", "--pre", "alpha"]), 0);
    assert_eq!(r.tags(), "v0.1.0 v0.2.0 v1.0.0-alpha.1");
}

#[test]
fn a_release_without_its_own_section_is_not_tagged_but_named_first() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    // The dry run says what the pull request would do, and tags nothing.
    assert_eq!(r.run(&["--dry-run"]), 0);
    assert_eq!(r.tags(), "v0.1.0");
    // A prerelease needs no section of its own.
    assert_eq!(r.run(&["--pre", "rc"]), 0);
    assert_eq!(r.tags(), "v0.1.0 v0.1.1-rc.1");
}

#[test]
fn a_prerelease_whose_tag_before_has_no_unreleased_is_not_tagged() {
    let r = Remote::new();
    r.changelog("## v0.2.0\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.git(&["-C", "up", "tag", "v0.2.0"]);
    r.git(&["-C", "up", "push", "--quiet", "origin", "v0.2.0"]);
    r.changelog(
        "## Unreleased\n\n### Changes\n\n- y\n\n### Adopter action\n\nNone.\n\n## v0.2.0\n",
    );
    assert_eq!(r.run(&["--pre", "beta"]), 1);
    assert_eq!(r.run(&["--pre", "beta", "--dry-run"]), 1);
    assert_eq!(r.tags(), "v0.1.0 v0.2.0");
}

#[test]
fn a_release_without_an_adopter_action_or_a_changelog_is_not_tagged() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- a\n");
    assert_eq!(r.run(&[]), 1);
    assert_eq!(r.run(&["--dry-run"]), 1);
    // An Adopter action over no changes describes nothing.
    r.changelog("## Unreleased\n\n### Adopter action\n\nNone.\n");
    assert_eq!(r.run(&[]), 1);
    assert_eq!(r.run(&["--dry-run"]), 1);
    r.changelog("## v0.1.0\n\n### Adopter action\n\nNone.\n");
    assert_eq!(r.run(&[]), 1);
    r.git(&["-C", "up", "rm", "--quiet", "CHANGELOG.md"]);
    r.git(&["-C", "up", "commit", "--quiet", "-m", "none"]);
    r.git(&["-C", "up", "push", "--quiet", "origin", "main"]);
    assert_eq!(r.run(&[]), 1);
    assert_eq!(r.tags(), "v0.1.0");
}

/// A section of a change of `change` bytes and an Adopter action of `action`.
fn section_of(change: usize, action: usize) -> String {
    let (change, action) = ("a".repeat(change), "b".repeat(action));
    format!("### Changes\n\n- {change}\n\n### Adopter action\n\n{action}")
}

/// A section whose page, as the release-notes task makes it for `tag`, has
/// exactly `len` bytes as it is sent, more than a page has without need.
fn section_sent(len: usize, tag: &str) -> String {
    let sent = |action| as_sent(&page(section_of(1, action), tag));
    let action = PAGE_MAX_BYTES + len - sent(PAGE_MAX_BYTES);
    assert_eq!(sent(action), len);
    section_of(1, action)
}

/// A changelog whose only section, named `name`, is `section`.
fn changelog_with(name: &str, section: &str) -> String {
    format!("# Changelog\n\n## {name}\n\n{section}\n")
}

#[test]
fn a_page_too_large_to_publish_is_refused_before_it_tags() {
    let r = Remote::new();
    // One byte over the limit: the release workflow sends the notes as one
    // argument, which Linux refuses above 131071 bytes, and GitHub takes at
    // most 125000 characters.
    r.changelog(&changelog_with(
        "Unreleased",
        &section_sent(NOTES_MAX_BYTES + 1, "v0.1.1"),
    ));
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(
        &heard,
        &format!(
            "the page of v0.1.1 is {} bytes as a release sends it, where a quote and a line end are two each, over the {NOTES_MAX_BYTES} byte limit",
            NOTES_MAX_BYTES + 1
        ),
    );
    says(&heard, "131071");
    says(&heard, "125000");
    // The dry run refuses the same page, and tags nothing either way.
    let (status, heard) = r.tag(&["--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, &format!("is {} bytes", NOTES_MAX_BYTES + 1));
    assert!(!heard.contains("would tag"), "{heard}");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_page_exactly_at_the_limit_is_tagged_and_its_size_is_told() {
    let r = Remote::new();
    let section = section_sent(NOTES_MAX_BYTES, "v0.1.1");
    r.changelog(&changelog_with("v0.1.1 (2026-11-19)", &section));
    let len = page(section, "v0.1.1").len();
    let told = format!(
        "tag-release: the page of v0.1.1 is {len} bytes, over the {PAGE_MAX_BYTES} of a page: its Adopter action is never cut\n"
    );
    for v in [&["--dry-run"][..], &[]] {
        let (status, heard) = r.tag(v);
        assert_eq!(status, 0, "{heard}");
        assert_eq!(heard.matches(&told).count(), 1, "{heard}");
    }
    assert_eq!(r.tags(), "v0.1.0 v0.1.1");
}

/// The page is weighed and not the section: a long list of changes is no part
/// of the page, and nothing is said of it.
#[test]
fn a_section_over_the_limit_whose_page_is_short_is_tagged() {
    let r = Remote::new();
    r.changelog(&changelog_with(
        "v0.1.1 (2026-11-19)",
        &section_of(NOTES_MAX_BYTES + 1, 5),
    ));
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 0, "{heard}");
    assert!(!heard.contains("the page of v0.1.1 is"), "{heard}");
    assert_eq!(r.tags(), "v0.1.0 v0.1.1");
}

/// Over the size of a page by the Adopter action alone is told, over it by
/// anything else is refused.
#[test]
fn a_long_page_is_the_adopter_action_alone_or_is_refused() {
    let long = PAGE_MAX_BYTES + 1;
    let known = |action: usize| {
        let action = "b".repeat(action);
        format!("### Adopter action\n\n{action}\n\n### Known issues\n\n- c")
    };
    let made = |full: String| weighed(&page(full, "v0.1.1"));
    assert_eq!(made(section_of(1, 5)), Ok(None));
    assert_eq!(made(section_of(long, 5)), Ok(None));
    assert!(made(section_of(1, long)).unwrap().is_some());
    assert!(made(known(long)).unwrap().is_some());
    for full in [section_of(long, 5), section_of(1, long), known(long)] {
        let why = weighed(&full).unwrap_err();
        assert!(why.ends_with("not by its Adopter action alone"), "{why}");
    }
}

/// What the release job says of these notes, by its own lines: whether it
/// takes them, and its words.
fn release_takes(notes: &str) -> (bool, String) {
    let yml = include_str!("../../../../.github/workflows/release.yml");
    let start = yml
        .find("          size=$(stat -c %s \"$notes\")\n")
        .unwrap();
    let lines = &yml[start..];
    let end = "nothing was published\" >&2; exit 1; }\n";
    let lines = &lines[..lines.find(end).unwrap() + end.len()];
    let limit = format!("[ \"$sent\" -le {NOTES_MAX_BYTES} ] ||\n");
    assert!(lines.contains(&limit), "another limit than the command's");
    let dir = TestDir::new("notes-weighed");
    let file = dir.join("release-notes.md");
    fs::write(&file, notes).unwrap();
    let out = std::process::Command::new("bash")
        .args(["-eo", "pipefail", "-c", &format!("{lines}\necho \"$sent\"")])
        .env("notes", &file)
        .env("TAG", "v0.1.1")
        .output()
        .unwrap();
    let said = [out.stdout, out.stderr].concat();
    let said = String::from_utf8(said).unwrap().trim().to_string();
    (out.status.success(), said)
}

/// The first byte that is not UTF-8 is said by its line and its place in it.
/// The page of the tag, and what it leaves free on the list of releases.
#[test]
fn a_page_that_leaves_too_little_of_the_list_of_releases_is_not_tagged() {
    let r = Remote::new();
    let text = "### Changes\n\n- y\n\n### Adopter action\n\nNone.";
    r.changelog(&format!("## Unreleased\n\n## v0.1.1\n\n{text}\n"));
    // One old page that leaves `free` bytes with the new one beside it.
    let list = |free: usize| {
        let old = |notes: usize| pages::coming(PROJECT, "v0.1.0", &"x".repeat(notes)).unwrap();
        let with = |notes| pages::free(vec![old(notes)], PROJECT, "v0.1.1", text).unwrap();
        let notes = 900_000 + with(900_000) as usize - free;
        assert_eq!(with(notes), free as i64);
        *r.listed.borrow_mut() = Ok(vec![old(notes)]);
    };
    let over = "--over-list";
    list(49_999);
    let words = "leaves 49999 bytes free, and 50000 are to stay free";
    for v in [&["--patch"][..], &["--patch", "--dry-run"]] {
        let (code, heard) = r.tag(v);
        assert_eq!(code, 1, "{heard}");
        says(&heard, words);
        says(&heard, "or ask the release's manager for an exception, which --over-list names; nothing was tagged");
    }
    assert_eq!(r.tags(), "v0.1.0");
    // A list that cannot be read is no yes, and no exception takes it for one.
    for unread in [Err("gh gave no answer".to_string()), Ok(vec![])] {
        *r.listed.borrow_mut() = unread;
        let (code, heard) = r.tag(&["--patch", over, "the manager: x"]);
        assert_eq!(code, 1, "{heard}");
        says(&heard, "cannot weigh the public list of releases: ");
    }
    // An exception is named here and in the tag.
    list(49_999);
    let (code, heard) = r.tag(&["--patch", over, "the manager: hosts of 2.2 are gone"]);
    assert_eq!(code, 0, "{heard}");
    says(&heard, words);
    says(
        &heard,
        "goes on over it, by --over-list: the manager: hosts of 2.2 are gone",
    );
    let note = |tag: &str| {
        r.origin(&[
            "for-each-ref",
            "--format=%(contents)",
            &format!("refs/tags/{tag}"),
        ])
    };
    let named = "over the list of releases, 49999 bytes free: the manager: hosts of 2.2 are gone";
    says(&note("v0.1.1"), named);
    // With room enough the tag says nothing of it.
    let r = Remote::new();
    r.changelog(&format!("## Unreleased\n\n## v0.1.1\n\n{text}\n"));
    let (code, heard) = r.tag(&["--patch", over, "the manager: x"]);
    assert_eq!(code, 0, "{heard}");
    says(
        &heard,
        "with the page of v0.1.1 the public list of releases leaves ",
    );
    let note = r.origin(&["for-each-ref", "--format=%(contents)", "refs/tags/v0.1.1"]);
    assert!(!note.contains("list of releases"), "{note}");
    for bad in [
        &["--over-list"][..],
        &["--over-list", " "],
        &["--over-list", "a\npi-rukas b"],
    ] {
        let why = parse(&s(bad), Path::new("/")).unwrap_err();
        assert!(why.starts_with("--over-list needs one line"), "{why}");
    }
}

#[test]
fn a_changelog_that_is_not_utf8_is_not_tagged() {
    let page = changelog_with("Unreleased", &section_of(100, 5));
    let good = page.as_bytes();
    let line = page.lines().count() + 1;
    for (bad, at) in [(&b"\xc3\xa9 \xff\xfe\n"[..], 4), (b"\xe2\x82", 1)] {
        let r = Remote::new();
        r.changelog_bytes(&[good, bad].concat());
        for args in [&[][..], &["--dry-run"]] {
            let (status, heard) = r.tag(args);
            assert_eq!(status, 1, "{heard}");
            says(
                &heard,
                &format!("CHANGELOG.md is not UTF-8 at line {line}, byte {at}; nothing was tagged"),
            );
        }
        assert_eq!(r.tags(), "v0.1.0");
    }
    let r = Remote::new();
    r.changelog_bytes(&[good, "\u{e9}\u{20ac}\n".as_bytes()].concat());
    assert_eq!(r.tag(&["--dry-run"]).0, 0);
}

/// The command and the release weigh one page the same way, against one
/// number: what the command tags, the release can publish.
#[test]
fn the_command_and_the_release_weigh_the_notes_the_same_way() {
    let odd =
        "a \"quote\", a \\ and a\ttab\r\n\u{8}\u{c}\u{1}\u{1f}\u{7f}</p> \u{e9}\u{20ac}\u{1f600}\n";
    assert_eq!(release_takes(odd), (true, as_sent(odd).to_string()));
    let at = page(section_sent(NOTES_MAX_BYTES, "v0.1.1"), "v0.1.1");
    assert_eq!(release_takes(&at), (true, NOTES_MAX_BYTES.to_string()));
    let over = section_sent(NOTES_MAX_BYTES + 1, "v0.1.1");
    // Far under the limit as it lies in the file, and over it as it is sent.
    let quotes = section_of(1, 5) + &"\"".repeat(62_500);
    assert!(quotes.len() < 70_000);
    for section in [over, quotes] {
        let page = page(section.clone(), "v0.1.1");
        let (taken, said) = release_takes(&page);
        let sent = as_sent(&page);
        assert!(!taken, "{said}");
        assert!(said.contains(&format!("{sent} as they are sent")), "{said}");
        let r = Remote::new();
        r.changelog(&changelog_with("Unreleased", &section));
        let (status, heard) = r.tag(&[]);
        assert_eq!(status, 1, "{heard}");
        says(&heard, &format!("is {sent} bytes as a release sends it"));
        assert_eq!(r.tags(), "v0.1.0");
    }
}

/// An action under a heading that is nearly the right one could be left off the
/// page: nothing is tagged, though the right heading stands there too.
#[test]
fn a_section_with_a_heading_nearly_the_adopter_action_is_not_tagged() {
    let r = Remote::new();
    let section = section_of(5, 5) + "\n\n#### Adopter actions\n\nDo it.";
    for (name, v) in [
        ("Unreleased", &["--pre", "beta"][..]),
        ("v0.1.1 (2026-11-19)", &[]),
    ] {
        r.changelog(&changelog_with(name, &section));
        for v in [v.to_vec(), [v, &["--dry-run"]].concat()] {
            let (status, heard) = r.tag(&v);
            assert_eq!(status, 1, "{heard}");
            says(&heard, "has the heading \"#### Adopter actions\"");
            says(&heard, "nothing was tagged");
        }
    }
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_missing_section_is_still_refused_before_the_size_is_said() {
    let r = Remote::new();
    r.changelog("# Changelog\n\n## v0.9.9 (2026-01-01)\n\n### Changes\n\n- a\n\n### Adopter action\n\nNone.\n");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "no section for v0.1.1 or Unreleased");
    assert!(!heard.contains("bytes"), "{heard}");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_prerelease_is_not_refused_for_a_large_unreleased_it_does_not_publish() {
    let r = Remote::new();
    // Its page is what is new since the tag before it, not Unreleased: the
    // size of Unreleased says nothing about the notes handed over.
    let large = section_of(5, NOTES_MAX_BYTES + 5000);
    r.changelog(&changelog_with("Unreleased", &large));
    r.git(&["-C", "up", "tag", "v0.1.1-alpha.1"]);
    r.git(&["-C", "up", "push", "--quiet", "origin", "v0.1.1-alpha.1"]);
    r.changelog(&changelog_with("Unreleased", &format!("{large}\n\nDo it.")));
    assert_eq!(r.run(&["--pre", "beta", "--dry-run"]), 0);
    assert_eq!(r.run(&["--pre", "beta"]), 0);
    assert_eq!(r.tags(), "v0.1.0 v0.1.1-alpha.1 v0.1.1-beta.1");
    // What is new is its page and is measured, and so is its own section when
    // it has one.
    let new = large.replace('b', "c");
    let own = section_sent(NOTES_MAX_BYTES + 1, "v0.1.1-beta.2");
    for (name, section) in [("Unreleased", new), ("v0.1.1-beta.2 (2026-11-19)", own)] {
        r.changelog(&changelog_with(name, &section));
        let (status, heard) = r.tag(&["--pre", "beta", "--dry-run"]);
        assert_eq!(status, 1, "{heard}");
        says(&heard, "the page of v0.1.1-beta.2 is ");
        says(&heard, "bytes as a release sends it");
    }
    assert_eq!(r.tags(), "v0.1.0 v0.1.1-alpha.1 v0.1.1-beta.1");
}

#[test]
fn the_dry_run_says_which_steps_it_left_unchecked() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.exe("up/scripts/polyfills.sh", "#!/usr/bin/env bash\nexit 0\n");
    r.write("up/host/versions.env", "JQ_VERSION=1.8.1\n");
    r.write("up/tools/vendor-solid/src/main.rs", "// the kit's pins\n");
    r.commit("the release scripts");
    let (status, heard) = r.tag(&["--dry-run"]);
    assert_eq!(status, 0, "{heard}");
    says(&heard, "the dry run does not check the polyfills");
    says(&heard, "the dry run does not check the pinned tools");
    // --no-pins skips the pinned tools step, so it is not named as unchecked.
    let (status, heard) = r.tag(&["--dry-run", "--no-pins"]);
    assert_eq!(status, 0, "{heard}");
    says(&heard, "the dry run does not check the polyfills");
    assert!(!heard.contains("pinned tools"), "{heard}");
    // A head that carries neither the script nor the pinned tools says
    // nothing of them.
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    let (status, heard) = r.tag(&["--dry-run"]);
    assert_eq!(status, 0, "{heard}");
    assert!(!heard.contains("does not check"), "{heard}");
}

#[test]
fn a_newest_tag_off_the_branch_stops_it() {
    let r = Remote::new();
    r.git(&["-C", "up", "checkout", "--quiet", "-b", "side"]);
    r.git(&[
        "-C",
        "up",
        "commit",
        "--quiet",
        "--allow-empty",
        "-m",
        "side",
    ]);
    r.git(&["-C", "up", "tag", "v0.9.0"]);
    r.git(&["-C", "up", "push", "--quiet", "origin", "v0.9.0"]);
    r.git(&["-C", "up", "checkout", "--quiet", "main"]);
    r.changelog("## Unreleased\n\n### Changes\n\n- y\n\n### Adopter action\n\nNone again.\n");
    let (code, heard) = r.tag(&[]);
    assert_eq!(code, 1, "{heard}");
    says(
        &heard,
        "v0.9.0 is not on main: merge the tag v0.9.0 into main first; nothing was tagged",
    );
    assert_eq!(r.tags(), "v0.1.0 v0.9.0");
}

#[test]
fn a_remote_that_cannot_be_read_stops_it() {
    let r = Remote::new();
    assert_eq!(r.run(&["--remote", "nowhere"]), 1);
}

impl Remote {
    /// A new commit on the remote's main with these files of up/.
    fn files(&self, files: &[(&str, &str)]) {
        for (path, text) in files {
            let p = self.dir.join("up").join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
        self.git(&["-C", "up", "add", "-A"]);
        self.git(&["-C", "up", "commit", "--quiet", "-m", "files"]);
        self.git(&["-C", "up", "push", "--quiet", "origin", "main"]);
    }
}

#[test]
fn the_heads_fragments_are_its_md_files_in_issue_order() {
    let r = Remote::new();
    r.files(&[
        ("changelog.d/12.md", "### Changes\n\n- twelve\n"),
        ("changelog.d/3.md", "### Changes\n\n- three\n"),
        ("changelog.d/fix-typo.md", "### Changes\n\n- named\n"),
        ("changelog.d/notes.txt", "not a fragment\n"),
        ("changelog.d/.x.md", "hidden\n"),
    ]);
    let head = r.git(&["-C", "up", "rev-parse", "HEAD"]);
    let got = head_fragments(&r.dir.join("up"), &head).unwrap();
    let names: Vec<&str> = got.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(
        names,
        [
            "changelog.d/3.md",
            "changelog.d/12.md",
            "changelog.d/fix-typo.md"
        ]
    );
    assert_eq!(got[0].1, "### Changes\n\n- three\n");
    let first = r.git(&["-C", "up", "rev-list", "--max-parents=0", "HEAD"]);
    assert_eq!(head_fragments(&r.dir.join("up"), &first), Some(Vec::new()));
}

#[test]
fn the_fragments_adopter_action_counts_and_a_bad_fragment_stops_it() {
    let r = Remote::new();
    r.files(&[
        (
            "CHANGELOG.md",
            "## Unreleased\n\n### Changes\n\n- in the file\n",
        ),
        ("changelog.d/3.md", "### Changes\n\n- three\n"),
    ]);
    assert_eq!(r.run(&["--dry-run"]), 1);
    r.files(&[(
        "changelog.d/12.md",
        "### Adopter action\n\n```sh\n# set it\nexport TEHAS_TWELVE=1\n```\n",
    )]);
    assert_eq!(r.run(&["--dry-run"]), 0);
    r.files(&[("changelog.d/7.md", "Text before a heading.\n")]);
    assert_eq!(r.run(&["--dry-run"]), 1);
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_fragment_that_is_not_utf_8_is_refused_by_its_name() {
    let r = Remote::new();
    fs::create_dir_all(r.at("up/changelog.d")).unwrap();
    r.write("up/changelog.d/3.md", "### Changes\n\n- three\n");
    fs::write(r.at("up/changelog.d/7.md"), b"### Changes\n\n- sev\xffen\n").unwrap();
    r.commit("fragments");
    r.git(&["-C", "up", "push", "--quiet", "origin", "main"]);
    let (status, heard) = r.tag(&["--pre", "alpha"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "changelog.d/7.md is not UTF-8");
    says(&heard, "nothing was tagged");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn the_pull_request_that_collects_names_the_fragments() {
    assert_eq!(
        fragments_body(
            "Unreleased",
            &["changelog.d/3.md", "changelog.d/12.md"],
            "v0.1.1-rc.1",
            None
        ),
        "The lines of the changelog fragments, moved into the Unreleased section of CHANGELOG.md, and the fragments deleted:\n\n- changelog.d/3.md\n- changelog.d/12.md\n\nOpened by scripts/tag-release.sh, which tags v0.1.1-rc.1 once this is merged."
    );
    assert_eq!(
        fragments_body(
            "Unreleased",
            &["changelog.d/3.md"],
            "v0.1.1",
            Some("2026-11-19")
        ),
        "The Unreleased section of CHANGELOG.md, named v0.1.1 (2026-11-19) for the release's notes, with a new empty Unreleased above it.\n\nThe lines of the changelog fragments, moved into the Unreleased section of CHANGELOG.md, and the fragments deleted:\n\n- changelog.d/3.md\n\nOpened by scripts/tag-release.sh, which tags v0.1.1 once this is merged."
    );
    assert_eq!(
        fragments_body("Unreleased", &[], "v0.1.1", Some("2026-11-19")),
        "The Unreleased section of CHANGELOG.md, named v0.1.1 (2026-11-19) for the release's notes, with a new empty Unreleased above it.\n\nOpened by scripts/tag-release.sh, which tags v0.1.1 once this is merged."
    );
}

#[test]
fn a_tag_pins_the_pi_rukas_the_gate_built_against() {
    let at = |c: char, what: &str| Some(Some((c.to_string().repeat(40), what.to_string())));
    assert_eq!(settle(None, None), Ok(None));
    assert_eq!(
        settle(at('a', "release v0.14.94"), at('a', "release v0.14.94")),
        Ok(Some(("a".repeat(40), "release v0.14.94".to_string())))
    );
    assert_eq!(
        settle(at('a', "the head of main"), at('a', "the head of main")),
        Err("host/versions.env follows pi-rukas at aaaaaaa (the head of main), and the release workflow takes only a release of pi-rukas".to_string())
    );
    assert_eq!(
        settle(at('a', "release v0.14.94"), at('b', "release v0.14.95")),
        Err("pi-rukas moved from aaaaaaa to bbbbbbb (release v0.14.95) while the gate ran; run again to gate it".to_string())
    );
    let unasked = "cannot ask which pi-rukas commit host/versions.env follows".to_string();
    assert_eq!(settle(Some(None), at('a', "x")), Err(unasked.clone()));
    assert_eq!(settle(at('a', "x"), Some(None)), Err(unasked.clone()));
    assert_eq!(settle(None, at('a', "x")), Err(unasked));
}

#[test]
fn plugin_lists_refuses_absent_and_unparsable_files() {
    let defaults = br#"{"api":1,"entries":[]}"#;
    let blessed = "# one numeric repository id per line\n";
    // An absent file is refused, and the message names it.
    let m = plugin_lists(None, Some(blessed)).unwrap_err();
    assert!(m.contains("api/plugins-default"), "{m}");
    let m = plugin_lists(Some(defaults), None).unwrap_err();
    assert!(m.contains("api/plugins-blessed"), "{m}");
    // An api of two and an unknown key are refused with the file named.
    let m = plugin_lists(Some(br#"{"api":2,"entries":[]}"#), Some(blessed)).unwrap_err();
    assert!(m.contains("api/plugins-default"), "{m}");
    let m = plugin_lists(Some(br#"{"api":1,"entries":[],"x":1}"#), Some(blessed)).unwrap_err();
    assert!(m.contains("api/plugins-default"), "{m}");
    // A blessed list with a byte order mark, and one whose id holds a
    // space, are refused with the file named.
    let m = plugin_lists(Some(defaults), Some("\u{feff}abc\n")).unwrap_err();
    assert!(m.contains("api/plugins-blessed"), "{m}");
    let m = plugin_lists(Some(defaults), Some("two ids\n")).unwrap_err();
    assert!(m.contains("api/plugins-blessed"), "{m}");
    // A node id is no numeric repository id.
    let m = plugin_lists(Some(defaults), Some("R_kgDOH3xk7c\n")).unwrap_err();
    assert!(m.contains("api/plugins-blessed"), "{m}");
    // The pair the release ships is accepted: empty default entries over a
    // blessed list of comments only.
    assert_eq!(plugin_lists(Some(defaults), Some(blessed)), Ok(()));
}

#[test]
fn only_an_alpha_or_a_beta_skips_the_proofs() {
    assert!(!needs_proofs(Some(Pre::Alpha)));
    assert!(!needs_proofs(Some(Pre::Beta)));
    assert!(needs_proofs(Some(Pre::Rc)));
    assert!(needs_proofs(None));
}

#[test]
fn no_option_leads_to_a_tag_without_the_release_gate() {
    for base in [&[][..], &["--pre", "rc"][..], &["--dry-run"][..]] {
        let mut v = s(base);
        v.push("--no-verify".into());
        assert_eq!(
            parse(&v, Path::new("/")),
            Err(skip_refused("--no-verify")),
            "{v:?}"
        );
    }
    for base in [
        &[][..],
        &["--pre", "rc"][..],
        &["--pre", "beta"][..],
        &["--pre", "alpha", "--dry-run"][..],
    ] {
        let mut v = s(base);
        v.push("--local-gate".into());
        assert_eq!(
            parse(&v, Path::new("/")),
            Err(format!("--local-gate {GATE_WHY}")),
            "{v:?}"
        );
    }
    // An alpha and a beta keep --no-verify for what makes no tag.
    for stage in ["alpha", "beta"] {
        let r = Remote::new();
        r.released();
        let before = r.tags();
        let (status, heard) = r.tag(&["--pre", stage, "--no-verify", "--dry-run"]);
        assert_eq!(status, 0, "{heard}");
        assert_eq!(r.calls("gh"), "");
        let (status, heard) = r.tag(&["--pre", stage, "--no-verify"]);
        assert_eq!(status, 1, "{heard}");
        assert!(
            heard.contains(&format!("--no-verify {GATE_WHY}; nothing was tagged")),
            "{heard}"
        );
        assert_eq!(r.tags(), before);
        assert_eq!(r.calls("verify"), "");
        assert_eq!(r.calls("gh"), "", "the release gate is not asked");
    }
}

// --- The polyfills, on the ports' fake (from test/tag_release_test.sh) -------

/// The pi-rukas commit the console's `rukas` names, and the next one.
const RUKAS: &str = "1234567890abcdef1234567890abcdef12345678";
const RUKAS_NEXT: &str = "abcdef1234567890abcdef1234567890abcdef12";

impl Remote {
    pub(super) fn at(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }

    pub(super) fn write(&self, rel: &str, text: &str) {
        let p = self.at(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, text).unwrap();
    }

    pub(super) fn exe(&self, rel: &str, text: &str) {
        let p = self.at(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        tehas_core::testing::write_exe(p, text).unwrap();
    }

    /// A commit of everything under `up/`, pushed to the remote's main.
    fn commit(&self, message: &str) {
        self.git(&["-C", "up", "add", "-A"]);
        self.git(&["-C", "up", "commit", "--quiet", "-m", message]);
        self.git(&["-C", "up", "push", "--quiet", "origin", "main"]);
    }

    /// A head without one tracked file, pushed to the remote's main.
    fn drop_file(&self, rel: &str) {
        self.git(&["-C", "up", "rm", "--quiet", rel]);
        self.commit(&format!("drop {rel}"));
    }

    /// What a stub was called with, one call per line.
    fn calls(&self, name: &str) -> String {
        fs::read_to_string(self.at(&format!("calls/{name}"))).unwrap_or_default()
    }

    /// The head the shell's `fresh` made: a section of CHANGELOG.md for each
    /// release a case tags, and a gate that records it ran and ends with
    /// `verify_rc`, after `verify_hook` when there is one.
    fn released(&self) {
        let d = self.dir.display();
        fs::create_dir_all(self.at("calls")).unwrap();
        let mut log = String::from(
            "# Changelog\n\n## Unreleased\n\n### Changes\n\n- first\n\n### Adopter action\n\nNone.\n",
        );
        for v in ["v1.0.1", "v1.0.0", "v0.2.0", "v0.1.3", "v0.1.2", "v0.1.1"] {
            log.push_str(&format!(
                "\n## {v} (2026-01-01)\n\n### Changes\n\n- first\n\n### Adopter action\n\nNone.\n"
            ));
        }
        self.write("up/CHANGELOG.md", &log);
        self.exe(
            "up/scripts/verify.sh",
            &format!(
                "#!/usr/bin/env bash\necho ran >>\"{d}/calls/verify\"\n[ ! -f \"{d}/verify_hook\" ] || . \"{d}/verify_hook\"\nexit \"$(cat \"{d}/verify_rc\" 2>/dev/null || echo 0)\"\n"
            ),
        );
        self.commit("first");
        // The code host knows the default branch the task pushes beside.
        self.code.push("main", "first", "t");
    }

    /// The shell's `polyfilled`: a head that carries a polyfill of
    /// `someFeature`, for the upstream issue #77 and pull request #78, which
    /// the upstream project holds open. The console's `rukas` names RUKAS as
    /// the release versions.env follows, and the image built from it; caps.json
    /// says pi-rukas lacks every feature.
    fn polyfilled(&self) {
        self.released();
        let d = self.dir.display();
        // scripts/polyfills.sh is `xtask polyfills`, tested in
        // src/polyfills.rs; here a stand-in gives its answers for the one
        // polyfill: list it, say it expired when caps.json has its feature,
        // and prune its files and marked line.
        self.exe(
            "up/scripts/polyfills.sh",
            "#!/usr/bin/env bash\nroot=$2 verb=$3 caps=${4:-}\nhas() { grep -q '\"someFeature\":true' \"$caps\"; }\ncase $verb in\n  list) [ ! -f \"$root/lib/polyfill-someFeature.sh\" ] || echo 'someFeature up-owner/pi-rukas#77 up-owner/pi-rukas#78' ;;\n  expired) ! has || echo someFeature ;;\n  prune)\n    has || exit 0\n    rm -f \"$root/lib/polyfill-someFeature.sh\" \"$root/test/polyfill_someFeature_test.sh\"\n    sed -i '/# polyfill someFeature/d' \"$root/libexec/run\"\n    echo lib/polyfill-someFeature.sh ;;\nesac\n",
        );
        self.write(
            "up/host/versions.env",
            "PI_RUKAS_REPO=https://code.example.test/up-owner/pi-rukas.git\nPI_RUKAS_FOLLOW=release\n",
        );
        self.write(
            "up/lib/polyfill-someFeature.sh",
            "# shellcheck shell=bash\n# Upstream issue: up-owner/pi-rukas#77\n# Upstream PR: up-owner/pi-rukas#78\n",
        );
        self.write(
            "up/test/polyfill_someFeature_test.sh",
            "#!/usr/bin/env bash\n",
        );
        self.write(
            "up/libexec/run",
            "#!/usr/bin/env bash\necho native\necho polyfill # polyfill someFeature\n",
        );
        self.commit("carry a polyfill");
        self.write("caps.json", "{\"features\":{}}");
        self.write("rukas_target", &format!("{RUKAS} release v0.14.0\n"));
        self.exe(
            "bin/console",
            &format!(
                "#!/usr/bin/env bash\necho \"$*\" >>\"{d}/calls/console\"\ncase \"$1 $2 $3\" in\n  \"rukas target release\") cat \"{d}/rukas_target\" ;;\n  \"rukas image \"*) echo \"registry.example.test/up-owner/pi-rukas:sha-${{4:0:12}}\" ;;\n  *) exit 1 ;;\nesac\n"
            ),
        );
        self.upstream(Some(ChangeState::Open));
    }

    /// The upstream project: issue #77, and pull request #78 in `state`, or
    /// none.
    fn upstream(&self, state: Option<ChangeState>) {
        let mut up = World::new().named(UP).ticket(77, |t| t);
        if let Some(state) = state {
            up = up.change(78, "some-feature", |c| c.state(state));
        }
        *self.up_world.borrow_mut() = up;
    }

    /// The task as the script runs it, with the gate as it stands: its
    /// status and what it said. The final gate is the release gate: the gh
    /// stub in bin/ answers a green run with the proofs on the commit. The
    /// gate before a pull request the task opens runs here, as it did.
    fn tag(&self, v: &[&str]) -> (u8, String) {
        listen();
        let pins = self.pins.borrow();
        let mute = crate::pins::tests::mute_rig();
        let world: &dyn crate::pins::World = pins.as_ref().unwrap_or(&mute);
        let status = run(
            &args(v),
            &self.dir.join("work"),
            &self.asks(),
            &self.programs(),
            world,
        );
        (status, heard())
    }

    fn caps(&self) -> String {
        self.at("caps.json").display().to_string()
    }

    /// The pull requests the task opened on the code host.
    fn opened(&self) -> Vec<NewChange> {
        self.code
            .wrote()
            .into_iter()
            .filter_map(|w| match w.what {
                Write::OpenChange(new) => Some(new),
                _ => None,
            })
            .collect()
    }

    /// The links of the pull requests the task opened, as the code host
    /// gives them.
    fn opened_links(&self) -> Vec<String> {
        let site = FakeSite::new(&self.code);
        let mut host = site.code_host(&BY, CALLER).unwrap();
        let open = host
            .changes(
                &ChangeFilter {
                    states: ChangeStates::Open,
                    ..Default::default()
                },
                ALL_MAX,
            )
            .unwrap();
        open.items()
            .iter()
            .map(|d| d.link.as_str().to_string())
            .collect()
    }

    fn origin(&self, a: &[&str]) -> String {
        let mut v = vec!["-C", "origin.git"];
        v.extend_from_slice(a);
        self.git(&v)
    }
}

/// Every case's arrangement says its lines held.
#[track_caller]
fn says(heard: &str, want: &str) {
    assert!(heard.contains(want), "{want:?} not in:\n{heard}");
}

/// The commit and hashes a fixture pin carries: the shapes the pin reader
/// takes, one writing for every case that moves the pin.
const PIN_COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
const PIN_ASSET: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const PIN_COMPONENT: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

/// The pin text a head carries under this tag, the other three lines the
/// fixture's own shapes.
fn pin_at(tag: &str) -> String {
    format!(
        "tag={tag}\ncommit={PIN_COMMIT}\nasset-sha256={PIN_ASSET}\ncomponent-sha256={PIN_COMPONENT}\n"
    )
}

/// The release's default entries as one ordinary plugin entry at this
/// version, built the way the vetted module's own fixtures build theirs.
fn defaults_at(version: &str) -> String {
    format!(
        "{{\"api\":1,\"entries\":[{{\"plugin\":\"review\",\"list_serial\":1,\"entry\":{{\
         \"repo\":\"tehas-app/tehas-plugin-review\",\"commit\":\"{PIN_COMMIT}\",\"version\":\"{version}\",\
         \"dist_sha256\":\"{PIN_ASSET}\",\"manifest_sha256\":\"{PIN_ASSET}\",\
         \"vendor\":{{}},\"wasm\":{{}},\"grants\":[],\"policy\":\"tehas:plugin@2.0.0\",\
         \"tests\":\"passed\",\"blessed\":false,\"state\":\"vetted\",\
         \"at\":\"2026-12-02T00:00:00Z\",\"by\":\"vet.yml\"}}}}]}}\n"
    )
}

#[test]
fn a_polyfill_whose_feature_pi_rukas_still_lacks_is_kept_and_the_head_is_tagged() {
    let r = Remote::new();
    r.polyfilled();
    let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
    assert_eq!(status, 0, "{heard}");
    assert_eq!(r.tags(), "v0.1.0 v0.1.1");
    // The upstream issue and pull request were asked of the code host.
    assert!(r.up_world.borrow().sent() > 0);
    assert!(!heard.contains("is merged"), "{heard}");
    // The final gate was the release gate: the gh stub was asked, and no
    // gate ran here.
    assert!(
        r.calls("gh")
            .starts_with("run list --workflow release-gate.yml"),
        "{}",
        r.calls("gh")
    );
    assert_eq!(r.calls("verify"), "");
    assert_eq!(r.calls("docker"), "");
    let message = r.origin(&["tag", "-l", "--format=%(contents)", "v0.1.1"]);
    assert!(
        message
            .lines()
            .any(|l| l == format!("pi-rukas {RUKAS} release v0.14.0")),
        "{message}"
    );
}

#[test]
fn a_pi_rukas_release_made_while_the_gate_runs_tags_nothing() {
    let r = Remote::new();
    r.polyfilled();
    r.write(
        "verify_hook",
        &format!(
            "echo '{RUKAS_NEXT} release v0.14.1' >\"{}\"\n",
            r.at("rukas_target").display()
        ),
    );
    let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, &format!("pi-rukas moved from {} to", &RUKAS[..7]));
    says(
        &heard,
        "(release v0.14.1) while the gate ran; run again to gate it; nothing was tagged",
    );
    assert_eq!(r.tags(), "v0.1.0");
}

/// The console names a release of pi-rukas by its tag. The release workflow
/// takes a published one, so the command asks for that before the gate starts.
#[test]
fn a_pi_rukas_that_is_tagged_and_not_published_tags_nothing() {
    let r = Remote::new();
    r.polyfilled();
    let not = "pi-rukas v0.14.0 is tagged and its release is not published";
    for (published, words) in [
        (Ok(vec![]), not),
        (Ok(vec!["v0.13.9", "v0.14.00", "v0.14"]), not),
        (
            Err("later"),
            "cannot list the published releases of pi-rukas: later",
        ),
    ] {
        let list = published.map(|p| p.iter().map(|t| t.to_string()).collect());
        *r.rukas_published.borrow_mut() = list.map_err(str::to_string);
        let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
        assert_eq!(status, 1, "{heard}");
        says(&heard, words);
        if words == not {
            says(&heard, "publish the release of pi-rukas v0.14.0, or wait until it is there, and run this again; nothing was tagged");
        }
        assert!(!r.at("calls/gh").exists(), "no gate is asked for it");
        assert_eq!(r.tags(), "v0.1.0");
    }
    *r.rukas_published.borrow_mut() = Ok(vec!["v0.14.0".to_string()]);
    let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
    assert_eq!(status, 0, "{heard}");
}

#[test]
fn a_polyfill_whose_upstream_pull_request_is_merged_without_the_feature_released_is_said_and_kept()
{
    let r = Remote::new();
    r.polyfilled();
    r.upstream(Some(ChangeState::Merged {
        at: tehas_ports::At::new(1_767_225_600),
        by: None,
        commit: None,
    }));
    let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
    assert_eq!(status, 0, "{heard}");
    says(
        &heard,
        &format!(
            "up-owner/pi-rukas#78 is merged, but the pi-rukas of {} does not set features.someFeature",
            r.caps()
        ),
    );
}

#[test]
fn a_polyfill_whose_upstream_pull_request_was_closed_unmerged_or_cannot_be_found_tags_nothing() {
    let closed = ChangeState::Closed {
        at: tehas_ports::At::new(1_767_225_600),
    };
    for (state, why) in [
        (Some(closed), "was closed without a merge"),
        (None, "cannot be found"),
    ] {
        let r = Remote::new();
        r.polyfilled();
        r.upstream(state);
        let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
        assert_eq!(status, 1, "{heard}");
        says(
            &heard,
            "stand in for no work upstream is doing; nothing was tagged",
        );
        says(
            &heard,
            &format!("someFeature: its upstream pull request up-owner/pi-rukas#78 {why}"),
        );
        assert_eq!(r.tags(), "v0.1.0");
    }
}

#[test]
fn a_polyfill_whose_upstream_issue_cannot_be_found_tags_nothing() {
    let r = Remote::new();
    r.polyfilled();
    *r.up_world.borrow_mut() = World::new().named(UP).change(78, "some-feature", |c| c);
    let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
    assert_eq!(status, 1, "{heard}");
    says(
        &heard,
        "someFeature: its upstream issue up-owner/pi-rukas#77 cannot be found",
    );
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn an_expired_polyfill_is_removed_even_when_its_upstream_pull_request_is_closed() {
    let r = Remote::new();
    r.polyfilled();
    r.upstream(Some(ChangeState::Closed {
        at: tehas_ports::At::new(1_767_225_600),
    }));
    r.write("caps.json", "{\"features\":{\"someFeature\":true}}");
    r.code.push("remove-polyfills-v0.1.1", "pushed", "t");
    let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
    assert_eq!(status, 2, "{heard}");
    says(&heard, "removes them");
}

#[test]
fn pi_rukas_is_asked_through_the_image_of_the_commit_versions_env_follows() {
    let r = Remote::new();
    r.polyfilled();
    r.exe(
        "bin/docker",
        &format!(
            "#!/usr/bin/env bash\necho \"$*\" >>\"{d}/calls/docker\"\n[ \"$1\" != run ] || cat \"{d}/caps.json\"\n",
            d = r.dir.display()
        ),
    );
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 0, "{heard}");
    let image = format!(
        "registry.example.test/up-owner/pi-rukas:sha-{}",
        &RUKAS[..12]
    );
    assert_eq!(
        r.calls("docker"),
        format!(
            "pull -q {image}\nrun --rm --init {image} /opt/pi-rukas/bin/pi-rukas-headless --capabilities\n"
        )
    );
}

#[test]
fn a_pi_rukas_that_cannot_be_asked_tags_nothing() {
    let r = Remote::new();
    r.polyfilled();
    r.write(
        "up/host/versions.env",
        "PI_RUKAS_REPO=https://code.example.test/up-owner/pi-rukas.git\nPI_RUKAS_FOLLOW=nowhere\n",
    );
    r.commit("follow nowhere");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "whether the polyfills of");
    says(&heard, "--rukas-caps <file>");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn without_tehas_console_the_heads_own_console_is_run_with_cargo() {
    let r = Remote::new();
    r.polyfilled();
    fs::remove_file(r.at("bin/console")).unwrap();
    r.exe(
        "bin/cargo",
        &format!(
            "#!/usr/bin/env bash\necho \"$*\" >>\"{}/calls/cargo\"\nexit 101\n",
            r.dir.display()
        ),
    );
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    let cargo = r.calls("cargo");
    assert!(
        cargo.contains("run --quiet --locked --manifest-path"),
        "{cargo}"
    );
    assert!(
        cargo.contains(
            "/console/Cargo.toml -p console -- rukas target release https://code.example.test/up-owner/pi-rukas.git"
        ),
        "{cargo}"
    );
    says(&heard, "whether the polyfills of");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_polyfill_pi_rukas_no_longer_needs_is_removed_in_a_pull_request_and_nothing_is_tagged() {
    let r = Remote::new();
    r.polyfilled();
    r.write("caps.json", "{\"features\":{\"someFeature\":true}}");
    // The branch the task pushes, as the code host then has it.
    r.code.push("remove-polyfills-v0.1.1", "pushed", "t");
    let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
    assert_eq!(status, 2, "{heard}");
    says(&heard, "removes them; merge it, then tag");
    says(&heard, "removed from lib/polyfill-someFeature.sh");
    assert_eq!(r.tags(), "v0.1.0");
    assert_eq!(r.calls("verify"), "ran\n");
    let opened = r.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(
        (opened[0].head.as_str(), opened[0].base.as_str()),
        ("remove-polyfills-v0.1.1", "main")
    );
    assert_eq!(
        opened[0].title,
        "Remove the polyfills pi-rukas no longer needs"
    );
    let Body::Text(body) = &opened[0].body else {
        panic!("a body as text")
    };
    assert!(
        body.contains(
            "features.someFeature, upstream up-owner/pi-rukas#77 and up-owner/pi-rukas#78"
        ),
        "{body}"
    );
    let fixed = r.origin(&["ls-tree", "-r", "--name-only", "remove-polyfills-v0.1.1"]);
    assert!(!fixed.contains("polyfill-someFeature"), "{fixed}");
    assert!(!fixed.contains("polyfill_someFeature"), "{fixed}");
    assert_eq!(
        r.origin(&["show", "remove-polyfills-v0.1.1:libexec/run"]),
        "#!/usr/bin/env bash\necho native"
    );
    assert_eq!(
        r.origin(&["log", "-1", "--format=%s", "remove-polyfills-v0.1.1"]),
        "Remove the polyfills pi-rukas no longer needs"
    );
    assert_eq!(
        r.origin(&["rev-parse", "remove-polyfills-v0.1.1^"]),
        r.origin(&["rev-parse", "main"])
    );
    assert_eq!(
        r.git(&["-C", "work", "worktree", "list"]).lines().count(),
        1
    );
    assert_eq!(
        r.git(&["-C", "work", "branch", "--list", "remove-polyfills-*"]),
        ""
    );
}

#[test]
fn an_open_pull_request_that_removes_polyfills_holds_the_tag_and_nothing_is_pushed_again() {
    let r = Remote::new();
    r.polyfilled();
    r.write("caps.json", "{\"features\":{\"someFeature\":true}}");
    // The world is shared by its clones: the change is the code host's.
    let _ = r.code.clone().change(9, "remove-polyfills-v0.1.1", |c| c);
    let link = format!("https://fake.test/{PROJECT}/c/9");
    let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
    assert_eq!(status, 2, "{heard}");
    says(
        &heard,
        &format!("{link} removes polyfills; merge it, then tag"),
    );
    assert!(r.opened().is_empty());
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_gate_that_fails_with_the_polyfills_removed_pushes_nothing_and_keeps_a_branch_it_did_not_make()
{
    let r = Remote::new();
    r.polyfilled();
    r.git(&["-C", "work", "branch", "remove-polyfills-v0.1.1"]);
    r.write("caps.json", "{\"features\":{\"someFeature\":true}}");
    r.write("verify_rc", "1");
    let (status, heard) = r.tag(&["--rukas-caps", &r.caps()]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "the gate failed with the polyfills removed");
    assert_eq!(r.origin(&["branch", "--list", "remove-polyfills-*"]), "");
    assert!(r.opened().is_empty());
    assert!(r
        .git(&["-C", "work", "branch", "--list", "remove-polyfills-*"])
        .contains("remove-polyfills-v0.1.1"));
}

// --- The pinned tools, on the ports' fake (from test/tag_release_test.sh) ----

impl Remote {
    /// A head that carries the pinned tools the pins module moves: its
    /// `host/versions.env` and the kit's Solid pins file. The module runs in
    /// the task's own process, so a pins file the module cannot read plays
    /// the part the old scripts/pins.sh stub did: the move stops where the
    /// test wants it, before any read.
    fn pinned(&self) {
        self.released();
        self.write("up/host/versions.env", "JQ_VERSION=1.8.1\n");
        self.write("up/tools/vendor-solid/src/main.rs", "// the kit's pins\n");
        self.commit("carry pins");
    }

    /// A head whose pinned tools the module really moves in process: every
    /// pin at the newest its source has and `jq` alone at `jq_from`, so
    /// `jq` is the one tool the move takes, over the pins module's own
    /// world answering every read. This is the seam the three laws of the
    /// moved flow run on: no stub of pins stands on the road.
    fn pinned_moving(&self, jq_from: &str) {
        self.planted(crate::pins::tests::moving_rig(jq_from));
    }

    /// A head where every pinned tool stands at the newest its source has
    /// and none is held back: the move reads every source, writes nothing,
    /// and the head goes on to its tag.
    fn pinned_newest(&self) {
        self.planted(crate::pins::tests::newest_rig());
    }

    fn planted(&self, (rig, files): (crate::pins::tests::Fake, Vec<(&'static str, String)>)) {
        self.released();
        for (path, text) in files {
            self.write(&format!("up/{path}"), &text);
        }
        self.commit("carry pins");
        *self.pins.borrow_mut() = Some(rig);
    }
}

#[test]
fn pinned_tools_that_move_go_to_a_pull_request_and_nothing_is_tagged() {
    let r = Remote::new();
    r.pinned_moving("1.8.1");
    // The branch the task pushes, as the code host then has it.
    r.code.push("pins-v0.1.1", "pushed", "t");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 2, "{heard}");
    says(&heard, "tag-release: moved jq: 1.8.1 to 1.8.2");
    let link = &r.opened_links()[0];
    says(
        &heard,
        &format!("{link} moves them; merge it, then tag. Nothing was tagged"),
    );
    assert_eq!(r.tags(), "v0.1.0");
    assert_eq!(r.calls("verify"), "ran\n");
    let opened = r.opened();
    assert_eq!(opened.len(), 1);
    assert_eq!(
        (opened[0].head.as_str(), opened[0].base.as_str()),
        ("pins-v0.1.1", "main")
    );
    assert_eq!(
        opened[0].title,
        "Move the pinned tools to the newest minor and patch"
    );
    let Body::Text(body) = &opened[0].body else {
        panic!("a body as text")
    };
    assert!(body.contains("- moved jq: 1.8.1 to 1.8.2"), "{body}");
    let env = r.origin(&["show", "pins-v0.1.1:host/versions.env"]);
    assert!(env.contains("JQ_VERSION=1.8.2\n"), "{env}");
    assert_eq!(
        r.origin(&["rev-parse", "pins-v0.1.1^"]),
        r.origin(&["rev-parse", "main"])
    );
    assert_eq!(
        r.git(&["-C", "work", "worktree", "list"]).lines().count(),
        1
    );
}

#[test]
fn pinned_tools_that_are_all_at_their_newest_let_the_head_be_tagged() {
    let r = Remote::new();
    r.pinned_newest();
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 0, "{heard}");
    assert_eq!(r.tags(), "v0.1.0 v0.1.1");
    assert!(r.opened().is_empty());
}

#[test]
fn a_gate_that_fails_with_the_pinned_tools_moved_pushes_nothing() {
    let r = Remote::new();
    r.pinned_moving("1.8.1");
    r.write("verify_rc", "1");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "the gate failed with the pinned tools moved");
    assert_eq!(r.origin(&["branch", "--list", "pins-*"]), "");
    assert!(r.opened().is_empty());
}

#[test]
fn a_run_that_asked_for_pins_says_so_when_the_head_carries_none() {
    let r = Remote::new();
    r.released();
    let (status, heard) = r.tag(&[]);
    // The step is there to be skipped, not to vanish: a head without the
    // pinned tools is tagged, but the run names the skip in one line.
    assert_eq!(status, 0, "{heard}");
    says(&heard, "the pins step was skipped");
    assert_eq!(r.tags(), "v0.1.0 v0.1.1");
}

#[test]
fn a_pinned_tool_that_cannot_be_moved_stops_the_release() {
    let r = Remote::new();
    r.pinned();
    let (status, heard) = r.tag(&[]);
    // Had the step been silently skipped while the run asked for pins, the
    // head would stand tagged here. The pins module says why it stopped,
    // in the task's own words.
    assert_eq!(status, 1, "{heard}");
    says(&heard, "pins: tools/vendor-solid/src/main.rs names no PINS");
    says(
        &heard,
        "a pinned tool could not be moved; nothing was tagged",
    );
    says(&heard, "--no-pins tags without moving them");
    assert_eq!(r.tags(), "v0.1.0");
    assert_eq!(r.calls("verify"), "");
}

#[test]
fn an_open_pull_request_that_moves_the_pinned_tools_holds_the_tag() {
    let r = Remote::new();
    r.pinned();
    let _ = r.code.clone().change(12, "pins-v0.1.1", |c| c);
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 2, "{heard}");
    says(
        &heard,
        &format!("https://fake.test/{PROJECT}/c/12 moves the pinned tools; merge it, then tag"),
    );
    assert!(r.opened().is_empty());
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn no_pins_tags_without_moving_the_pinned_tools() {
    let r = Remote::new();
    r.pinned();
    let (status, heard) = r.tag(&["--no-pins"]);
    assert_eq!(status, 0, "{heard}");
    assert_eq!(r.tags(), "v0.1.0 v0.1.1");
    assert!(!heard.contains("pinned tools"), "{heard}");
    assert!(!heard.contains("pins step"), "{heard}");
}

// --- The changelog fragments and a release's section, on the ports' fake ----
// (from test/tag_release_test.sh)

/// CHANGELOG.md once the fragments are collected into Unreleased.
const COLLECTED: &str = "# Changelog\n\n## Unreleased\n\n### Changes\n\n- in the file\n- from three\n- from twelve\n\n### Adopter action\n\nSet TEHAS_TWELVE.\n\n## v0.1.0 (2026-01-01)\n\n### Adopter action\n\nNone.\n";

impl Remote {
    /// The shell's `fragmented`: a head whose Unreleased section has no
    /// Adopter action of its own, and two fragments that bring one. The
    /// head's scripts/collect-changelog.sh records its arguments and collects
    /// them; the operator's checkout has one that fails, which must not run.
    fn fragmented(&self) {
        self.released();
        let d = self.dir.display();
        self.write(
            "up/CHANGELOG.md",
            "# Changelog\n\n## Unreleased\n\n### Changes\n\n- in the file\n\n## v0.1.0 (2026-01-01)\n\n### Adopter action\n\nNone.\n",
        );
        self.write(
            "up/changelog.d/12.md",
            "### Changes\n\n- from twelve\n\n### Adopter action\n\nSet TEHAS_TWELVE.\n",
        );
        self.write("up/changelog.d/3.md", "### Changes\n\n- from three\n");
        // `xtask collect-changelog` (src/changelog.rs) is the real one; this
        // stand-in gives its answer for these two fragments: the file with
        // them collected into the section, the fragments gone, and their
        // paths said.
        let collected = COLLECTED.replace('\n', "\\n");
        self.exe(
            "up/scripts/collect-changelog.sh",
            &format!(
                "#!/usr/bin/env bash\necho \"head $*\" >>\"{d}/calls/collect\"\nfile=$3 dir=$(dirname \"$3\")\nprintf '{collected}' >\"$file\"\nrm \"$dir/changelog.d/3.md\" \"$dir/changelog.d/12.md\"\nprintf '%s\\n' \"$dir/changelog.d/3.md\" \"$dir/changelog.d/12.md\"\n"
            ),
        );
        self.commit("carry fragments");
        self.exe(
            "work/scripts/collect-changelog.sh",
            &format!("#!/usr/bin/env bash\necho \"operator $*\" >>\"{d}/calls/collect\"\nexit 1\n"),
        );
    }

    /// The shell's `named`: changes under Unreleased only, no fragments.
    fn named(&self) {
        self.released();
        self.changelog("# Changelog\n\n## Unreleased\n\n### Changes\n\n- one\n\n### Adopter action\n\nNone.\n\n## v0.1.0 (2026-01-01)\n\n### Adopter action\n\nNone.\n");
    }

    /// The pull request the task opened, merged on the code host and into
    /// the remote's main, as a person would.
    fn merge(&self, branch: &str) {
        let site = FakeSite::new(&self.code);
        let mut host = site.code_host(&BY, CALLER).unwrap();
        let open = host
            .changes(
                &ChangeFilter {
                    states: ChangeStates::Open,
                    ..Default::default()
                },
                ALL_MAX,
            )
            .unwrap();
        let d = open
            .items()
            .iter()
            .find(|d| d.head.as_str() == branch)
            .unwrap()
            .clone();
        let mut writes = site.code_host_writes(&BY, CALLER).unwrap();
        writes
            .merge(d.no, &d.head_commit, tehas_ports::MergeHow::Merge)
            .unwrap();
        self.git(&["-C", "up", "fetch", "--quiet", "origin", branch]);
        self.git(&["-C", "up", "merge", "--quiet", "--ff-only", "FETCH_HEAD"]);
        self.git(&["-C", "up", "push", "--quiet", "origin", "main"]);
    }

    /// The release notes of `tag`, as release-notes.sh gives them, from
    /// up/CHANGELOG.md.
    fn notes(&self, tag: &str) -> String {
        self.git(&["-C", "up", "fetch", "--quiet", "--tags", "origin"]);
        let file = self.at("up/CHANGELOG.md").display().to_string();
        let a = crate::notes::Args {
            name: tag.into(),
            file: Some(file.clone()),
        };
        crate::notes::notes(&a, Path::new(&file))
            .ok()
            .unwrap()
            .trim_end()
            .to_string()
    }
}

/// The date a section was named with, from its heading: today, or the
/// day before when the run spanned midnight.
fn named_on(text: &str, version: &str) -> String {
    let head = format!("## {version} (");
    let line = text.lines().find(|l| l.starts_with(&head)).unwrap();
    let day = line[head.len()..line.len() - 1].to_string();
    let today = tehas_core::time::iso(tehas_core::time::now())[..10].to_string();
    let yesterday = tehas_core::time::iso(tehas_core::time::now() - 86_400)[..10].to_string();
    assert!(day == today || day == yesterday, "{line}");
    day
}

#[test]
fn dry_run_counts_the_fragments_adopter_action_and_shows_the_collected_section() {
    let r = Remote::new();
    r.fragmented();
    let (status, heard) = r.tag(&["--dry-run"]);
    assert_eq!(status, 0, "{heard}");
    says(
        &heard,
        "would collect 2 changelog fragments into the Unreleased section of CHANGELOG.md:",
    );
    says(
        &heard,
        "    ### Changes\n    \n    - in the file\n    - from three\n    - from twelve\n    \n    ### Adopter action\n    \n    Set TEHAS_TWELVE.",
    );
    let line = heard
        .lines()
        .find(|l| l.contains("would name the Unreleased section of CHANGELOG.md v0.1.1 ("))
        .unwrap_or_else(|| panic!("no naming said:\n{heard}"));
    let said = line
        .split_once("CHANGELOG.md ")
        .and_then(|(_, rest)| rest.split_once(" in a pull request"))
        .map(|(named, _)| named)
        .unwrap_or_else(|| panic!("{line}"));
    named_on(&format!("## {said}"), "v0.1.1");
    assert_eq!(
        r.origin(&["show", "HEAD:changelog.d/3.md"]).lines().next(),
        Some("### Changes")
    );
    assert_eq!(r.calls("collect"), "");
}

#[test]
fn fragments_without_an_adopter_action_and_none_in_the_file_make_no_tag() {
    let r = Remote::new();
    r.fragmented();
    r.git(&["-C", "up", "rm", "--quiet", "changelog.d/12.md"]);
    r.commit("one fragment");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "needs an \"### Adopter action\"");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_fragment_with_text_outside_its_headings_makes_no_tag_and_says_why() {
    let r = Remote::new();
    r.fragmented();
    r.write("up/changelog.d/5.md", "Stray text.\n");
    r.commit("a bad fragment");
    let (status, heard) = r.tag(&["--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "changelog.d/5.md line 1: text outside");
}

#[test]
fn fragments_are_collected_by_the_heads_own_script_in_a_pull_request_and_then_tagged() {
    let r = Remote::new();
    r.fragmented();
    // The branch the task pushes, as the code host then has it.
    r.code.push("changelog-v0.1.1", "pushed", "t");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 2, "{heard}");
    let link = &r.opened_links()[0];
    says(
        &heard,
        &format!("{link} readies CHANGELOG.md for v0.1.1; merge it, then tag. Nothing was tagged"),
    );
    assert_eq!(r.tags(), "v0.1.0");
    assert_eq!(r.calls("verify"), "ran\n");
    let collect = r.calls("collect");
    assert!(collect.contains("head --section Unreleased "), "{collect}");
    assert!(!collect.contains("operator"), "{collect}");
    let opened = r.opened();
    assert_eq!(
        (opened[0].head.as_str(), opened[0].title.as_str()),
        (
            "changelog-v0.1.1",
            "Name the v0.1.1 section of CHANGELOG.md"
        )
    );
    let Body::Text(body) = &opened[0].body else {
        panic!("a body as text")
    };
    assert!(
        body.contains("- changelog.d/3.md\n- changelog.d/12.md"),
        "{body}"
    );
    // A release: the section the fragments went into is named for it, and
    // a new empty Unreleased goes above it.
    let file = r.origin(&["show", "changelog-v0.1.1:CHANGELOG.md"]);
    let day = named_on(&file, "v0.1.1");
    assert_eq!(
        file,
        format!(
            "# Changelog\n\n## Unreleased\n\n## v0.1.1 ({day})\n\n### Changes\n\n- in the file\n- from three\n- from twelve\n\n### Adopter action\n\nSet TEHAS_TWELVE.\n\n## v0.1.0 (2026-01-01)\n\n### Adopter action\n\nNone."
        )
    );
    assert_eq!(
        r.origin(&["ls-tree", "--name-only", "changelog-v0.1.1", "changelog.d/"]),
        ""
    );
    assert_eq!(
        r.origin(&["rev-parse", "changelog-v0.1.1^"]),
        r.origin(&["rev-parse", "main"])
    );
    assert_eq!(
        r.git(&["-C", "work", "worktree", "list"]).lines().count(),
        1
    );

    // The head with the fragments collected is tagged, and the release's
    // notes are its own section.
    r.merge("changelog-v0.1.1");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 0, "{heard}");
    assert_eq!(r.tags(), "v0.1.0 v0.1.1");
    assert_eq!(
        r.notes("v0.1.1"),
        "### Changes\n\n- in the file\n- from three\n- from twelve\n\n### Adopter action\n\nSet TEHAS_TWELVE."
    );
}

#[test]
fn an_open_pull_request_that_collects_the_fragments_holds_the_tag() {
    let r = Remote::new();
    r.fragmented();
    let _ = r.code.clone().change(14, "changelog-v0.1.1", |c| c);
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 2, "{heard}");
    says(
        &heard,
        &format!(
            "https://fake.test/{PROJECT}/c/14 readies CHANGELOG.md for the release; merge it, then tag"
        ),
    );
    assert!(r.opened().is_empty());
    assert_eq!(r.calls("collect"), "");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_prereleases_fragments_go_into_unreleased_which_keeps_its_name() {
    let r = Remote::new();
    r.fragmented();
    r.code.push("changelog-v0.1.1-rc.1", "pushed", "t");
    let (status, heard) = r.tag(&["--pre", "rc"]);
    assert_eq!(status, 2, "{heard}");
    says(
        &heard,
        "readies CHANGELOG.md for v0.1.1-rc.1; merge it, then tag. Nothing was tagged",
    );
    let opened = r.opened();
    assert_eq!(
        (opened[0].head.as_str(), opened[0].title.as_str()),
        (
            "changelog-v0.1.1-rc.1",
            "Collect the changelog fragments into CHANGELOG.md"
        )
    );
    assert_eq!(
        r.origin(&["show", "changelog-v0.1.1-rc.1:CHANGELOG.md"]),
        COLLECTED.trim_end()
    );
}

#[test]
fn a_gate_that_fails_with_the_fragments_collected_pushes_nothing() {
    let r = Remote::new();
    r.fragmented();
    r.write("verify_rc", "1");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(
        &heard,
        "the gate failed with CHANGELOG.md readied for the release",
    );
    assert_eq!(r.origin(&["branch", "--list", "changelog-*"]), "");
    assert!(r.opened().is_empty());
}

#[test]
fn a_head_with_fragments_and_no_collect_script_of_its_own_makes_no_tag() {
    let r = Remote::new();
    r.fragmented();
    r.git(&["-C", "up", "rm", "--quiet", "scripts/collect-changelog.sh"]);
    r.commit("no collector");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 1, "{heard}");
    says(
        &heard,
        "has changelog fragments but no scripts/collect-changelog.sh",
    );
    assert_eq!(r.calls("collect"), "");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_release_without_a_section_gets_one_in_a_pull_request_then_a_prerelease_publishes_only_what_is_new(
) {
    let r = Remote::new();
    r.named();
    r.code.push("changelog-v0.1.1", "pushed", "t");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 2, "{heard}");
    says(
        &heard,
        "readies CHANGELOG.md for v0.1.1; merge it, then tag. Nothing was tagged",
    );
    assert_eq!(r.tags(), "v0.1.0");
    assert_eq!(r.calls("verify"), "ran\n");
    let opened = r.opened();
    assert_eq!(
        (opened[0].head.as_str(), opened[0].title.as_str()),
        (
            "changelog-v0.1.1",
            "Name the v0.1.1 section of CHANGELOG.md"
        )
    );
    let Body::Text(body) = &opened[0].body else {
        panic!("a body as text")
    };
    assert!(!body.contains("changelog.d/"), "{body}");
    let file = r.origin(&["show", "changelog-v0.1.1:CHANGELOG.md"]);
    let day = named_on(&file, "v0.1.1");
    assert_eq!(
        file,
        format!(
            "# Changelog\n\n## Unreleased\n\n## v0.1.1 ({day})\n\n### Changes\n\n- one\n\n### Adopter action\n\nNone.\n\n## v0.1.0 (2026-01-01)\n\n### Adopter action\n\nNone."
        )
    );

    // The named head is tagged; the new Unreleased is empty, so there is
    // nothing to tag a prerelease of yet.
    r.merge("changelog-v0.1.1");
    let (status, heard) = r.tag(&[]);
    assert_eq!(status, 0, "{heard}");
    assert_eq!(r.tags(), "v0.1.0 v0.1.1");
    let (status, heard) = r.tag(&["--pre", "rc"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "no section for v0.1.2-rc.1 or Unreleased");
    let text = fs::read_to_string(r.at("up/CHANGELOG.md"))
        .unwrap()
        .replace(
            "## Unreleased\n",
            "## Unreleased\n\n### Changes\n\n- two\n\n### Adopter action\n\nRun two.\n",
        );
    r.changelog(&text);
    let (status, heard) = r.tag(&["--pre", "rc"]);
    assert_eq!(status, 0, "{heard}");
    assert_eq!(r.tags(), "v0.1.0 v0.1.1 v0.1.2-rc.1");
    assert!(r
        .opened()
        .iter()
        .all(|o| !o.head.as_str().starts_with("changelog-v0.1.2")));
    assert_eq!(
        r.notes("v0.1.2-rc.1"),
        "New since v0.1.1.\n\n### Changes\n\n- two\n\n### Adopter action\n\nRun two."
    );
    assert_eq!(
        r.notes("v0.1.1"),
        "### Changes\n\n- one\n\n### Adopter action\n\nNone."
    );
}

#[test]
fn a_prerelease_whose_tag_before_has_no_unreleased_section_is_not_tagged() {
    let r = Remote::new();
    r.named();
    r.changelog("# Changelog\n\n## v0.1.0 (2026-01-01)\n\n### Adopter action\n\nNone.\n");
    r.git(&["-C", "up", "tag", "--force", "v0.1.0"]);
    r.git(&["-C", "up", "push", "--quiet", "--force", "origin", "v0.1.0"]);
    r.changelog(
        "# Changelog\n\n## Unreleased\n\n### Changes\n\n- one\n\n### Adopter action\n\nNone.\n",
    );
    let (status, heard) = r.tag(&["--pre", "beta"]);
    assert_eq!(status, 1, "{heard}");
    says(
        &heard,
        "the release notes of v0.1.1-beta.1 cannot be made: CHANGELOG.md at v0.1.0, the tag before it, has no Unreleased section",
    );
    assert_eq!(r.tags(), "v0.1.0");
}

/// git as the fixtures run it: in `dir`, with no global identity.
fn git_in(dir: &Path, a: &[&str]) -> String {
    let o = Command::new("git")
        .current_dir(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(a)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {a:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// A checkout of its own, its remote origin at `url`.
fn checkout_with_remote(dir: &TestDir, url: &str) -> PathBuf {
    let repo = dir.join("repo");
    fs::create_dir(&repo).unwrap();
    git_in(&repo, &["init", "--quiet"]);
    git_in(&repo, &["remote", "add", "origin", url]);
    repo
}

/// The release tool over the checkout at `root`, its code host `asks`.
fn tool_over<'a>(
    root: &'a Path,
    asks: &'a Asks,
    programs: &'a Programs,
    pins_world: &'a dyn crate::pins::World,
) -> Ctx<'a> {
    Ctx {
        root,
        tree: root,
        remote: "origin",
        branch: "main",
        verify: false,
        code_host: asks,
        programs,
        pins_world,
    }
}

#[test]
fn a_plain_remote_line_names_the_project_with_no_call_to_the_code_host() {
    for url in [
        "https://github.com/acme/widget",
        "https://github.com/acme/widget.git",
        "https://github.com/acme/widget/",
        "HTTPS://GitHub.com/acme/widget.git",
        "git@github.com:acme/widget",
        "git@github.com:acme/widget.git",
        "github.com:acme/widget.git",
    ] {
        let d = TestDir::new("xtask-tag-line");
        let repo = checkout_with_remote(&d, url);
        // The view would answer even if reached: the empty `views` below is
        // the proof that it was not.
        let asks = Asks::plain(World::new().named(PROJECT), World::new().named(UP));
        let programs = Programs::default();
        assert_eq!(
            tool_over(&repo, &asks, &programs, &crate::pins::tests::mute_rig()).project(),
            Ok(PROJECT.to_string()),
            "{url}"
        );
        assert!(
            asks.views.borrow().is_empty(),
            "{url} reached the code host"
        );
    }
}

#[test]
fn a_line_the_parse_cannot_read_still_asks_the_code_host_view() {
    for url in [
        "ssh://git@github.com/acme/widget.git",
        "file:///srv/acme/widget",
        "plain-string",
    ] {
        let d = TestDir::new("xtask-tag-view");
        let repo = checkout_with_remote(&d, url);
        let asks = Asks::plain(World::new().named(PROJECT), World::new().named(UP));
        let programs = Programs::default();
        assert_eq!(
            tool_over(&repo, &asks, &programs, &crate::pins::tests::mute_rig()).project(),
            Ok(PROJECT.to_string()),
            "{url}"
        );
        assert_eq!(*asks.views.borrow(), vec![url.to_string()], "{url}");
    }
}

#[test]
fn a_view_that_names_no_project_still_refuses_with_78() {
    listen();
    let d = TestDir::new("xtask-tag-refuse");
    let repo = checkout_with_remote(&d, "ssh://git@github.com/acme/widget.git");
    let asks = Asks {
        view: None,
        ..Asks::plain(World::new(), World::new())
    };
    let programs = Programs::default();
    assert_eq!(
        tool_over(&repo, &asks, &programs, &crate::pins::tests::mute_rig()).project(),
        Err(78)
    );
    assert_eq!(
        heard(),
        "tag-release: the remote origin names no project of the code host; nothing was tagged\n"
    );
    assert_eq!(asks.views.borrow().len(), 1);
}

// --- The tag gate of the RipHub plan (measures 1 to 6) ----------------------

use super::riphub::{
    built_in_held, count_whys, ledger_gap, measure_whys, proof_fault, red_list_refusal,
    workspace_members, COUNTER,
};
use tehas_core::call::Ran;

/// A proof the gate holds: the digest is 64 lowercase hex characters and
/// the day sits far in the past.
const PROOF_OK: &str = "fixture=plain-component\ndigest=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\nhost=gate-host\nday=2026-01-01\n";
const LEDGER_OK: &str = "method\tfirst_served_day\nsite.open\t2026-01-02\n";
const INDUSTRY_OK: &str = "method\tfirst_served_day\nsite.configure-instance\t2026-01-02\n";
const WORKSPACE_OK: &str = "[workspace]\nmembers = [\"core\", \"xtask\"]\n";
/// The same workspace while measure 1 is unmet.
const WORKSPACE_HELD: &str = "[workspace]\nmembers = [\"core\", \"github\", \"xtask\"]\n";
/// The head's counter in a fixture: the stub python3 of `bin/` runs it.
const COUNTER_TEXT: &str = "# the counter of the head\n";
const GATE_FILES: [&str; 7] = [
    ".tehas/riphub-neutral.proof",
    ".tehas/riphub-live-ledger.tsv",
    ".tehas/riphub-live-ledger-industry.tsv",
    ".tehas/riphub-count.max",
    ".tehas/riphub-red.list",
    "console/Cargo.toml",
    "scripts/riphub-count.py",
];

#[test]
fn an_alpha_tags_with_no_riphub_gate_file_at_the_head() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    for f in GATE_FILES {
        r.drop_file(f);
    }
    let (status, heard) = r.tag(&["--major", "--pre", "alpha"]);
    assert_eq!(status, 0, "{heard}");
    assert!(r.tags().contains("v1.0.0-alpha.1"), "{heard}");
}

#[test]
fn a_beta_is_refused_without_the_fixture_proof_and_names_it() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.drop_file(".tehas/riphub-neutral.proof");
    let (status, heard) = r.tag(&["--major", "--pre", "beta", "--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, ".tehas/riphub-neutral.proof");
    says(&heard, "nothing was tagged");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_beta_is_refused_while_the_ledger_has_rows_naming_the_lacking_ones() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.write(
        "up/.tehas/riphub-live-ledger.tsv",
        "method\tfirst_served_day\nsite.open\t2026-01-02\ntickets.list\t\ntickets.note\t\n",
    );
    r.commit("the ledger waits for two days");
    let (status, heard) = r.tag(&["--major", "--pre", "beta", "--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "2 rows without a first served day");
    says(&heard, "tickets.list, tickets.note");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_beta_is_tagged_with_the_proof_and_the_ledger_held() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    let (status, heard) = r.tag(&["--major", "--pre", "beta"]);
    assert_eq!(status, 0, "{heard}");
    assert!(r.tags().contains("v1.0.0-beta.1"), "{heard}");
}

#[test]
fn a_beta_is_tagged_while_the_industry_rows_stand_undated() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.write(
        "up/.tehas/riphub-live-ledger-industry.tsv",
        "method\tfirst_served_day\nsite.configure-instance\t\nsite.realms\t\n",
    );
    r.commit("the industry rows wait for their beta");
    let (status, heard) = r.tag(&["--major", "--pre", "beta"]);
    assert_eq!(status, 0, "{heard}");
    assert!(r.tags().contains("v1.0.0-beta.1"), "{heard}");
}

#[test]
fn an_rc_is_refused_while_an_industry_row_lacks_its_day() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.write(
        "up/.tehas/riphub-live-ledger-industry.tsv",
        "method\tfirst_served_day\nsite.undated\t\n",
    );
    r.commit("one industry row waits");
    let (status, heard) = r.tag(&["--pre", "rc", "--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, ".tehas/riphub-live-ledger-industry.tsv");
    says(&heard, "site.undated");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_release_candidate_is_refused_while_the_crate_stands_in_the_workspace() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.write("up/console/Cargo.toml", WORKSPACE_HELD);
    r.commit("the crate is still a member");
    let (status, heard) = r.tag(&["--pre", "rc", "--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "measure 1 is unmet");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_release_candidate_is_refused_while_the_red_list_holds_a_row() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.write(
        "up/.tehas/riphub-red.list",
        "# a comment is not a row\nconsole/dispatch dispatch_checkout\n",
    );
    r.commit("one red row");
    let (status, heard) = r.tag(&["--pre", "rc", "--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "console/dispatch dispatch_checkout");
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_release_candidate_is_refused_with_each_line_of_the_heads_counter() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.write(
        "count_says",
        "package console/core counts 3 at the head and has no row\npackage docs counts 1 at the head and has no row\n",
    );
    r.write("count_rc", "1\n");
    let (status, heard) = r.tag(&["--pre", "rc", "--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(
        &heard,
        "    package console/core counts 3 at the head and has no row\n",
    );
    says(
        &heard,
        "    package docs counts 1 at the head and has no row\n",
    );
    let head = r.git(&["-C", "origin.git", "rev-parse", "main"]);
    let work = r.at("work").display().to_string();
    assert_eq!(
        r.calls("python3"),
        format!("-I - --repo {work} --commit {} --gate\n", head.trim())
    );
    assert_eq!(
        fs::read_to_string(r.at("count_stdin")).unwrap(),
        COUNTER_TEXT
    );
    assert_eq!(r.tags(), "v0.1.0");
}

#[test]
fn a_release_candidate_is_refused_without_the_counter_at_the_head() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.drop_file("scripts/riphub-count.py");
    let (status, heard) = r.tag(&["--pre", "rc", "--dry-run"]);
    assert_eq!(status, 1, "{heard}");
    says(&heard, "the head has no scripts/riphub-count.py");
    assert_eq!(r.calls("python3"), "");
}

#[test]
fn a_beta_does_not_run_the_heads_counter() {
    let r = Remote::new();
    r.changelog("## Unreleased\n\n### Changes\n\n- x\n\n### Adopter action\n\nNone.\n");
    r.write("count_says", "a refusal a beta never hears\n");
    r.write("count_rc", "1\n");
    let (status, heard) = r.tag(&["--major", "--pre", "beta"]);
    assert_eq!(status, 0, "{heard}");
    assert_eq!(r.calls("python3"), "");
}

/// The blobs of a head that holds every measure, the counter's among them.
fn head_held(path: &str) -> Option<Vec<u8>> {
    let text = match path {
        ".tehas/riphub-neutral.proof" => PROOF_OK,
        ".tehas/riphub-live-ledger.tsv" => LEDGER_OK,
        ".tehas/riphub-live-ledger-industry.tsv" => INDUSTRY_OK,
        "console/Cargo.toml" => WORKSPACE_OK,
        "scripts/riphub-count.py" => COUNTER_TEXT,
        _ => return None,
    };
    Some(text.as_bytes().to_vec())
}

fn ran(status: Option<i32>, out: &str, err: &str) -> Ran {
    Ran {
        status,
        out: out.to_string(),
        err: err.to_string(),
        truncated: false,
        unread: false,
    }
}

#[test]
fn the_counters_refusals_reach_the_whys_of_an_rc_and_a_final_only() {
    let said = "package console/core counts 3 at the head and has no row\n.tehas/riphub-count.max differs\n";
    for pre in [Some(Pre::Rc), None] {
        let given = std::cell::RefCell::new(None);
        let whys = measure_whys(
            head_held,
            |script| {
                *given.borrow_mut() = Some(script.to_string());
                ran(Some(1), said, "")
            },
            "2026-12-21",
            pre,
        );
        assert_eq!(
            whys,
            [
                "package console/core counts 3 at the head and has no row",
                ".tehas/riphub-count.max differs"
            ],
            "{pre:?}"
        );
        assert_eq!(given.into_inner().as_deref(), Some(COUNTER_TEXT));
        let held = measure_whys(head_held, |_| ran(Some(0), "", ""), "2026-12-21", pre);
        assert!(held.is_empty(), "{held:?}");
    }
    for pre in [Some(Pre::Alpha), Some(Pre::Beta)] {
        let whys = measure_whys(
            head_held,
            |_| panic!("an alpha and a beta do not run the counter"),
            "2026-12-21",
            pre,
        );
        assert!(whys.is_empty(), "{pre:?}: {whys:?}");
    }
}

#[test]
fn a_counter_that_cannot_measure_is_one_refusal_that_says_so() {
    let one = |r: Ran| count_whys(Some(COUNTER_TEXT.to_string()), move |_| r);
    let whys = one(ran(None, "", "python3 could not be run"));
    assert_eq!(whys.len(), 1);
    says(
        &whys[0],
        "could not run scripts/riphub-count.py of the head under python3: python3 could not be run",
    );
    for (n, err) in [
        (2, "riphub-count: no commit abc in /w\n"),
        (64, "usage: x\nriphub-count: --gate takes no --json\n"),
    ] {
        let whys = one(ran(Some(n), "half a line\n", err));
        assert_eq!(whys.len(), 1, "{whys:?}");
        says(&whys[0], &format!("could not measure the head (exit {n})"));
        says(&whys[0], err.lines().next().unwrap());
    }
    assert_eq!(
        one(ran(Some(1), "\n", "")),
        [
            "scripts/riphub-count.py of the head could not measure the head (exit 1): it said nothing"
        ]
    );
    let cut = Ran {
        unread: true,
        ..ran(Some(0), "", "")
    };
    says(&one(cut)[0], "could not read the answer");
    let whys = count_whys(None, |_| panic!("no counter, no run"));
    assert_eq!(whys.len(), 1);
    says(&whys[0], &format!("the head has no {COUNTER}"));
}

#[test]
fn the_fixture_proof_is_refused_with_the_reason_of_its_shape() {
    let digest = "a".repeat(64);
    let good = |day: &str| format!("fixture=plain\ndigest={digest}\nhost=gate\nday={day}\n");
    for day in ["2026-01-01", "2026-12-15", "2026-12-16"] {
        assert_eq!(proof_fault(Some(good(day)), "2026-12-16"), None, "{day}");
    }
    says(
        &proof_fault(None, "2026-12-16").unwrap(),
        "riphub-neutral.proof",
    );
    says(
        &proof_fault(Some(good("2026-01-01") + "extra=1\n"), "2026-12-16").unwrap(),
        "unknown key extra",
    );
    says(
        &proof_fault(
            Some(good("2026-01-01").replacen("host=gate", "host=", 1)),
            "2026-12-16",
        )
        .unwrap(),
        "gives no value for host",
    );
    says(
        &proof_fault(
            Some(good("2026-01-01").replacen("host=gate\n", "", 1)),
            "2026-12-16",
        )
        .unwrap(),
        "no line for host",
    );
    says(
        &proof_fault(
            Some("fixture=plain\ndigest=DEADBEEF\nhost=gate\nday=2026-01-01\n".to_string()),
            "2026-12-16",
        )
        .unwrap(),
        "not 64 lowercase hex characters",
    );
    for day in ["2026-12-17", "2999-01-01", "2026-1-01", "20261216", "today"] {
        says(
            &proof_fault(Some(good(day)), "2026-12-16").unwrap(),
            &format!(
                "the day in the fixture proof at the head is not a UTC day up to today: {day}"
            ),
        );
    }
    says(
        &proof_fault(Some(good("2026-01-01") + "fixture=plain\n"), "2026-12-16").unwrap(),
        "names fixture on two lines",
    );
    says(
        &proof_fault(Some("fixture=plain\nnonsense\n".to_string()), "2026-12-16").unwrap(),
        "not key=value",
    );
}

#[test]
fn the_live_ledger_is_refused_while_a_row_lacks_its_day() {
    let gap = |t: &str| ledger_gap(LEDGER_PATH, Some(t.to_string())).unwrap();
    assert!(ledger_gap(LEDGER_PATH, Some(LEDGER_OK.to_string())).is_none());
    says(
        &ledger_gap(LEDGER_PATH, None).unwrap(),
        "no .tehas/riphub-live-ledger.tsv",
    );
    says(
        &gap("method\tfirst_served\n"),
        "does not start with its header line",
    );
    says(
        &gap("method\tfirst_served_day\na.one\t\n"),
        "1 row without a first served day, starting with a.one",
    );
}

const LEDGER_PATH: &str = ".tehas/riphub-live-ledger.tsv";
const LEDGER_INDUSTRY_PATH: &str = ".tehas/riphub-live-ledger-industry.tsv";
/// The 123 methods the live ledger holds today, sorted: the two ledger
/// files together are exactly these, by name, none twice.
const LEDGER_NAMES: &str = "blueprint-writes.comment blueprint-writes.edit blueprint-writes.edit-comment blueprint-writes.open blueprint-writes.open-blueprint blueprint-writes.take-reports blueprints.attachments blueprints.attachments-in blueprints.blueprint blueprints.body-edits-together blueprints.comments blueprints.comments-by-id blueprints.delta blueprints.fetch blueprints.open blueprints.search blueprints.several blueprints.take-reports board.as-blockers board.closed-work board.open board.open-changes board.open-work board.take-reports board.target-work board.work-item board.work-items code-host-writes.close-change code-host-writes.comment-change code-host-writes.edit-change code-host-writes.mark-change code-host-writes.merge code-host-writes.merge-as code-host-writes.open code-host-writes.open-change code-host-writes.propose code-host-writes.tag code-host-writes.take-reports code-host-writes.unmark-change code-host.activity code-host.branch code-host.branch-checks code-host.change code-host.changed-files code-host.changes code-host.checks code-host.cite code-host.conversation code-host.delta code-host.diff code-host.download code-host.facts code-host.file code-host.latest-release code-host.link code-host.may-write code-host.merge-ways code-host.open code-host.recent-releases code-host.recent-tags code-host.release code-host.releases code-host.remote code-host.resolve-tag code-host.review-comments code-host.reviews code-host.tags code-host.take-reports identity.account-by-login identity.assignable identity.me identity.open identity.standing identity.take-reports runs.recent runs.run site.configure-instance site.mark-name site.names-in site.page site.realms ticket-writes.add-part ticket-writes.apply ticket-writes.assign ticket-writes.close ticket-writes.close-at ticket-writes.edit ticket-writes.edit-target ticket-writes.ensure-mark ticket-writes.file ticket-writes.mark ticket-writes.new-target ticket-writes.note ticket-writes.open ticket-writes.prepare ticket-writes.prepare-one ticket-writes.set-kind ticket-writes.set-target ticket-writes.take-reports ticket-writes.unmark tickets.closed-since tickets.count tickets.delta tickets.find-marked tickets.history tickets.kinds tickets.label-names tickets.link tickets.list tickets.marks tickets.note-edits tickets.notes tickets.open tickets.parts tickets.recent tickets.search tickets.several tickets.several-with-closers tickets.take-reports tickets.targets tickets.ticket tickets.what-are tickets.what-is";

/// The method names of one live ledger file of the repository, after its header.
fn ledger_rows(path: &str) -> Vec<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(root.join(path)).unwrap();
    text.lines()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.split('\t').next().unwrap_or(l).to_string())
        .collect()
}

#[test]
fn no_ledger_row_stands_in_both_ledger_files() {
    let factory = ledger_rows(LEDGER_PATH);
    let industry = ledger_rows(LEDGER_INDUSTRY_PATH);
    assert_eq!((factory.len(), industry.len()), (87, 36));
    assert!(factory.iter().all(|m| !industry.contains(m)));
}

#[test]
fn the_two_ledger_files_together_hold_the_123_methods_of_today() {
    let mut all = ledger_rows(LEDGER_PATH);
    all.extend(ledger_rows(LEDGER_INDUSTRY_PATH));
    all.sort();
    assert_eq!(all.join(" "), LEDGER_NAMES);
}

/// The crates whose calls are not the factory's: they hold the ports, carry
/// a call between processes, or check the tree.
const NO_CORE: [&str; 5] = [
    "adapter",
    "adapter-api",
    "forge-supervise",
    "ports",
    "xtask",
];

/// The Rust files under `dir` that ship, `tests` and what is built aside.
fn shipped(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.is_dir() {
            if !name.ends_with("tests") && !["target", "node_modules"].contains(&name.as_str()) {
                shipped(&path, out);
            }
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            out.push(path);
        }
    }
}

/// `text` without its items for tests alone, which stand at a line's start.
pub(crate) fn without_tests(text: &str) -> String {
    let mut parts = text.split("\n#[cfg(test)]\n");
    let mut kept = parts.next().unwrap_or_default().to_string();
    for part in parts {
        let one_line = part.lines().find(|l| !l.starts_with("#[")).unwrap_or("");
        let end = match one_line.chars().last() {
            Some(last @ (';' | '}')) => format!("{last}\n"),
            _ => "\n}\n".to_string(),
        };
        kept.push('\n');
        kept.push_str(part.split_once(&end).map_or("", |(_, rest)| rest));
    }
    kept
}

/// Whether `text` asks `method`, written `port.method-name`: by a call on a
/// handle or by its path, by the words of `tehas-forge`, or by a write it
/// makes. A pattern that only reads a write ends in `..`, or an arm or another
/// pattern follows.
fn asks(text: &str, method: &str) -> bool {
    let camel = |s: &str| -> String {
        let up = |w: &str| w[..1].to_uppercase() + &w[1..];
        s.split('-').map(up).collect()
    };
    let (port, name) = method.split_once('.').unwrap();
    let call = format!(".{}(", name.replace('-', "_"));
    let path = format!("::{}", &call[1..]);
    let dense: String = text.split_whitespace().collect();
    let made = format!("made(Port::{},\"{name}\"", camel(port));
    let write = format!("Write::{}{{", camel(name));
    text.match_indices(&call)
        .any(|(at, _)| !text[..at].ends_with("self"))
        || text.contains(&path)
        || dense.contains(&made)
        || dense.split(&write).skip(1).any(|rest| {
            let (fields, after) = rest.split_once('}').unwrap_or((rest, ""));
            !fields.ends_with("..") && !["=", "|"].iter().any(|s| after.starts_with(s))
        })
}

#[test]
fn a_method_that_a_core_calls_has_its_row_in_a_live_ledger() {
    let console = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut files = Vec::new();
    for entry in fs::read_dir(&console).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if path.join("Cargo.toml").is_file() && !NO_CORE.contains(&name.as_str()) {
            shipped(&path, &mut files);
        }
    }
    shipped(&console.join("src"), &mut files);
    let texts: Vec<(PathBuf, String)> = files
        .into_iter()
        .map(|path| {
            let text = without_tests(&fs::read_to_string(&path).unwrap());
            (path, text)
        })
        .collect();
    let table = console.join("adapter/tests/fixtures/recorded/github-replay/routes.json");
    let table: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(table).unwrap()).unwrap();
    let methods: Vec<String> = table["methods"]
        .as_object()
        .unwrap()
        .keys()
        .map(|m| m.replace('_', "-"))
        .collect();
    // The search finds a call, a call of tehas-forge and a write that stand.
    for known in [
        "board.work-item",
        "code-host.merge-ways",
        "ticket-writes.mark",
    ] {
        assert!(methods.iter().any(|m| m == known) && texts.iter().any(|(_, t)| asks(t, known)));
    }
    let mut rows = ledger_rows(LEDGER_PATH);
    rows.extend(ledger_rows(LEDGER_INDUSTRY_PATH));
    for method in methods.iter().filter(|m| !rows.contains(m)) {
        for (path, text) in &texts {
            assert!(
                !asks(text, method),
                "{} asks {method}: add its row to {LEDGER_PATH}, with no day",
                path.display()
            );
        }
    }
}

#[test]
fn the_red_list_holds_when_it_holds_nothing_and_names_its_rows() {
    assert!(red_list_refusal(None).is_none());
    assert!(red_list_refusal(Some("# one comment\n\n".to_string())).is_none());
    says(
        &red_list_refusal(Some("console cycle_front\n".to_string())).unwrap(),
        "1 row, starting with console cycle_front",
    );
    says(
        &red_list_refusal(Some(
            "# c\nconsole/dispatch d\nconsole cycle_front\n".to_string(),
        ))
        .unwrap(),
        "2 rows",
    );
}

#[test]
fn the_workspace_read_names_members_and_sees_the_crate_leave() {
    assert_eq!(
        workspace_members(WORKSPACE_HELD),
        ["core", "github", "xtask"]
    );
    let gone = "[workspace]\nmembers = [\n  \"core\",\n  \"xtask\"\n]\ndefault-members = [\".\"]\n[dependencies]\ntehas-store = { path = \"store\" }\n";
    assert!(
        !workspace_members(gone).iter().any(|m| m == "github"),
        "{gone}"
    );
    says(
        &built_in_held(Some(WORKSPACE_HELD.to_string())).unwrap(),
        "measure 1 is unmet",
    );
    assert!(built_in_held(Some(gone.to_string())).is_none());
    says(
        &built_in_held(None).unwrap(),
        "the head has no console/Cargo.toml",
    );
}

#[test]
fn a_failed_call_of_gh_is_its_first_line_or_its_exit() {
    let ran = |status, out: &str, err: &str| tehas_core::call::Ran {
        status,
        out: out.to_string(),
        err: err.to_string(),
        truncated: false,
        unread: false,
    };
    assert_eq!(answer(ran(Some(0), "[]", "a note")), Ok("[]".to_string()));
    for (status, err, why) in [
        (
            Some(1),
            "\n  no pull request found \nmore\n",
            "no pull request found",
        ),
        (Some(4), "", "gh exited 4"),
        (Some(137), "", "gh gave no answer"),
        (None, "", "gh gave no answer"),
    ] {
        assert_eq!(answer(ran(status, "half", err)), Err(why.to_string()));
    }
    let cut = tehas_core::call::Ran {
        unread: true,
        ..ran(Some(0), "half", "")
    };
    assert_eq!(answer(cut), Err("gh gave no answer".to_string()));
}

/// Of the cases of the container that reads a kept workspace.
const THROUGH_DOCKER: &str =
    "wants docker and an image with git: by hand, when that container or its words change";

/// The ignored tests that no script runs, each with the reason.
const RUN_BY_NOBODY: [(&str, &str); 15] = [
    (
        "finish::tests::real::a_sound_workspace_is_taken_through_the_container",
        THROUGH_DOCKER,
    ),
    (
        "finish::tests::real::a_shallow_workspace_is_taken_through_the_container",
        THROUGH_DOCKER,
    ),
    (
        "finish::tests::real::a_branch_of_large_files_is_taken_through_the_container",
        THROUGH_DOCKER,
    ),
    (
        "finish::tests::real::an_object_that_is_missing_comes_from_no_other_place",
        THROUGH_DOCKER,
    ),
    (
        "finish::tests::real::a_reader_that_nobody_ends_ends_itself",
        THROUGH_DOCKER,
    ),
    (
        "finish::tests::real::nothing_of_another_repository_comes_out_of_the_container",
        THROUGH_DOCKER,
    ),
    (
        "finish::tests::real::the_settings_of_a_workspace_end_at_the_workspace",
        THROUGH_DOCKER,
    ),
    (
        "finish::tests::real::a_list_of_packs_brings_nothing_out_of_the_container",
        THROUGH_DOCKER,
    ),
    (
        "finish::tests::real::a_container_that_still_reads_is_ended_by_its_name",
        THROUGH_DOCKER,
    ),
    (
        "finish::tests::real::an_image_that_is_not_on_the_host_is_not_fetched_and_nothing_is_read",
        THROUGH_DOCKER,
    ),
    (
        "git_pins::tests::the_real_versions_run_no_hook_that_the_settings_name",
        "needs docker and two images of git: by hand, when a newer git is tried",
    ),
    (
        "the_proof_writer_writes_the_digest_of_the_bytes_that_ran",
        "writes the committed proof: by hand, when the bytes change",
    ),
    (
        "setup::tests::the_release_read_of_a_setups_child_reaches_its_host",
        "reaches the network from an optimized release: by hand",
    ),
    (
        "setup::tests::the_component_beside_the_program_is_the_pinned_one",
        "reads an optimized release: by hand, beside the two that do",
    ),
    (
        "setup::tests::the_made_up_code_leaves_the_setups_own_opener_and_comes_back_forbidden",
        "reaches the network from an optimized release: by hand",
    ),
];

/// Every `.rs` file under `dir`, the tests among them.
fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.ends_with("target") && !path.ends_with("node_modules") {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The names that the lists of `script` hold, with the module that a
/// `name=` line gives a word like `$name`.
fn listed(script: &str) -> Vec<String> {
    let lines: Vec<&str> = script.lines().filter(|l| !l.starts_with('#')).collect();
    let mut text = lines.join("\n");
    for (name, module) in lines.iter().filter_map(|l| l.split_once('=')) {
        if module.contains("::") && !module.contains(['$', ' ', '"']) {
            text = text.replace(&format!("${name}::"), &format!("{module}::"));
        }
    }
    text.split(|c: char| !c.is_alphanumeric() && !"_:".contains(c))
        .map(str::to_string)
        .collect()
}

/// The ignored tests of the file at `at` under console/, as nextest names
/// them with their modules, and the line that marks each. rustfmt sets a
/// module's closing brace at the module's own indent.
fn ignored(at: &str, text: &str) -> Vec<(String, String)> {
    let file = at.split_once("src/").map_or("", |(_, f)| f);
    let file = file.trim_end_matches(".rs").trim_end_matches("/mod");
    let mut of: Vec<(usize, &str)> = file
        .split('/')
        .filter(|m| !["", "lib", "main"].contains(m))
        .map(|m| (usize::MAX, m))
        .collect();
    let (mut out, mut mark) = (Vec::new(), None);
    for line in text.lines() {
        let code = line.trim_start();
        let depth = line.len() - code.len();
        let module = code.strip_suffix(" {").and_then(|c| c.split_once("mod "));
        if code == "}" && of.last().is_some_and(|(d, _)| *d == depth) {
            of.pop();
        } else if code.starts_with("#[ignore")
            || (code.starts_with("#[cfg_attr(") && code.contains(" ignore"))
        {
            mark = Some(code);
        } else if let Some(("" | "pub " | "pub(super) " | "pub(crate) ", name)) = module {
            of.push((depth, name));
        } else if let (Some(by), Some((_, rest))) = (mark, code.split_once("fn ")) {
            let mut name: Vec<&str> = of.iter().map(|(_, m)| *m).collect();
            name.push(rest.split('(').next().unwrap());
            out.push((name.join("::"), by.to_string()));
            mark = None;
        }
    }
    assert!(mark.is_none(), "{at}: a mark over no test");
    out
}

/// An ignored test is green in no whole run and red in none, so each has a
/// script that names it with its module, by the setting its reason names, or
/// a row above.
#[test]
fn an_ignored_test_is_run_by_a_script_or_says_why_nobody_runs_it() {
    let console = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let names = |script: &str| {
        listed(&fs::read_to_string(console.join("../scripts").join(script)).unwrap())
    };
    let (staged, plugin) = (names("pinworld-laws.sh"), names("plugin-laws.sh"));
    let mut files = Vec::new();
    sources(&console, &mut files);
    let (mut lost, mut by_hand) = (Vec::new(), Vec::new());
    for file in files {
        let at = file.strip_prefix(&console).unwrap().to_str().unwrap();
        for (name, mark) in ignored(at, &fs::read_to_string(&file).unwrap()) {
            let (run, place) = if mark.contains("TEHAS_PINWORLD_DIR") {
                (staged.contains(&name), "scripts/pinworld-laws.sh")
            } else if mark.contains("TEHAS_PLUGIN_ADAPTER_") {
                (plugin.contains(&name), "scripts/plugin-laws.sh")
            } else {
                by_hand.push(name.clone());
                let row = RUN_BY_NOBODY.iter().any(|(n, _)| *n == name);
                (row, "RUN_BY_NOBODY, with the reason")
            };
            if !run {
                lost.push(format!("{name}: name it in {place}"));
            }
        }
    }
    assert!(lost.is_empty(), "ignored, and no script runs: {lost:#?}");
    for (name, why) in RUN_BY_NOBODY {
        assert!(by_hand.iter().any(|n| n == name), "{name} ({why}) is gone");
    }
}
