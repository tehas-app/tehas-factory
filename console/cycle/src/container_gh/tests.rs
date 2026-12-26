//! Each reason against tehas-forge as a container's `gh`, and none.

use super::*;
use tehas_ports::{Account, AccountKind, Login, Passing, Realm, Refusal, Sent};

const IMAGE: &str = "tehas/sandbox:t1";

fn facts(container_words: bool, grants: &[(&str, &str)]) -> AppFacts {
    let bot = Account::new(Realm::CodeHost, Login::new("tehas[bot]"), AccountKind::Bot);
    let held = grants.iter().map(|(n, l)| (n.to_string(), l.to_string()));
    let mut facts = AppFacts::new(bot, held.collect(), Vec::new());
    facts.container_words = container_words;
    facts
}

/// What the App of a gateway that lacks nothing holds.
const ALL: [(&str, &str); 6] = [
    ("contents", "write"),
    ("pull_requests", "write"),
    ("issues", "write"),
    ("actions", "read"),
    ("checks", "read"),
    ("statuses", "read"),
];

fn down() -> Outcome {
    Outcome::Unavailable {
        why: Passing::Unreachable,
        sent: Sent::No,
    }
}

#[test]
fn an_image_without_the_switch_or_with_a_gh_of_its_own_keeps_what_it_has() {
    let of = |asked| of_image(IMAGE, Path::new("/h"), asked);
    assert_eq!(of(Ok(ImageGh::Switch)), Ok(()));
    let none = of(Ok(ImageGh::None)).unwrap_err();
    assert!(none.contains("has no switch") && none.contains("build it with /h/sandbox/build.sh"));
    let own = of(Ok(ImageGh::Own)).unwrap_err();
    assert!(own.contains("a gh of its own"), "{own}");
    assert!(!own.contains("plugin's kit"), "it is neither: {own}");
    let asked = of(Err("docker is not there".into())).unwrap_err();
    assert!(asked.contains("could not be asked for its gh (docker is not there)"));
    for line in [none, own, asked] {
        assert!(line.contains(IMAGE) && !line.contains('\n'), "{line}");
    }
}

/// A gateway that does not know the words, one that cannot be asked, and an App
/// that lacks a read keep the kit's; none of them says that a right is granted.
#[test]
fn a_gateway_keeps_the_kits_gh_where_it_serves_less() {
    for read_only in [false, true] {
        assert_eq!(gateway(Ok(facts(true, &ALL)), read_only), Ok(()));
    }
    let old = [
        Ok(facts(false, &ALL)),
        Err(Outcome::Refused(Refusal::Unsupported)),
    ];
    for asked in old {
        let said = gateway(asked, false).unwrap_err();
        assert!(said.contains("does not know the words"), "{said}");
        assert!(!said.contains("grant") && !said.contains("right"), "{said}");
    }
    let said = gateway(Err(down()), false).unwrap_err();
    assert!(said.contains("is not known"), "{said}");
}

#[test]
fn each_read_the_app_lacks_is_named() {
    let without = |name: &str| -> Vec<(&str, &str)> {
        ALL.iter().filter(|(n, _)| *n != name).copied().collect()
    };
    for name in ["actions", "checks", "statuses"] {
        let said = gateway(Ok(facts(true, &without(name))), false).unwrap_err();
        assert!(said.contains(&format!("lacks {name} read; give")), "{said}");
    }
    let read = [&without("contents")[..], &[("contents", "read")]].concat();
    let said = gateway(Ok(facts(true, &read)), false).unwrap_err();
    assert!(said.contains("lacks contents write; give"), "{said}");
    assert_eq!(gateway(Ok(facts(true, &read)), true), Ok(()));

    // The direct path has the token command's own words.
    let line = "tehas: the installation lacks checks read, so no token with it is lent";
    let said = lend(Err(Refused::NotGranted(line.into()))).unwrap_err();
    assert!(said.contains("not tehas-forge: the installation lacks checks read"));
    assert!(said.contains(GRANT), "{said}");
    assert_eq!(lend(Ok(())), Ok(()));
}

/// Asked again while the host does not answer, and no other time.
#[test]
fn a_full_host_is_asked_again_and_no_more_than_three_times() {
    for (fails, asks, known) in [(0, 1, true), (2, 3, true), (9, 3, false)] {
        let mut made = 0;
        let app = || {
            made += 1;
            match made > fails {
                true => Ok(facts(true, &ALL)),
                false => Err(down()),
            }
        };
        assert_eq!(asked(app, Duration::ZERO).is_ok(), known);
        assert_eq!(made, asks);
    }
    let mut made = 0;
    let app = || {
        made += 1;
        Err::<AppFacts, _>(Outcome::Refused(Refusal::Unsupported))
    };
    assert!(asked(app, Duration::ZERO).is_err());
    assert_eq!(made, 1);
}

#[test]
fn the_line_is_kept_for_the_status_until_a_start_finds_it_well() {
    let d = tehas_core::testdir::TestDir::new("container-gh");
    let path = Home::new(d.path()).state(State::ContainerGh);
    record(d.path(), None);
    assert!(!path.exists());
    record(d.path(), Some("why \"it\" is"));
    let kept: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(kept["line"], "why \"it\" is");
    assert!(kept["at"].as_str().unwrap().ends_with('Z'));
    record(d.path(), None);
    assert!(!path.exists());
}
