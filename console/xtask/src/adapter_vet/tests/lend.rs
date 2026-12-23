//! The laws of the one exception, the grant `cycle-lend` the entry holds
//! before the plugin's manifest asks for it (../lend.rs). Each runs the
//! whole command over a real package whose manifest has the two rows of a
//! mint and a third row that holds grants beside them.

use super::*;
use tehas_ports::{Class, Exact, Reach};

/// The places of the fixture's rows that hold grants, in `reach.exact`.
const FIND: usize = 1;
const MAKE: usize = 2;
const BESIDE: usize = 3;

type Permissions = BTreeMap<String, String>;

fn permissions(pairs: &[(&str, &str)]) -> Permissions {
    pairs
        .iter()
        .map(|(n, l)| (n.to_string(), l.to_string()))
        .collect()
}

/// The factory's own table.
fn lent() -> Permissions {
    permissions(tehas_adapter_api::stamp::lent(false))
}

fn grants(row: &mut Exact) -> &mut BTreeMap<String, Permissions> {
    row.grants.as_mut().expect("the row holds grants")
}

fn reach_of(entry: &mut Entry) -> &mut Reach {
    entry.reach.as_mut().expect("the entry has a reach")
}

/// Put `held` on the rows at `places`.
fn give(entry: &mut Entry, places: &[usize], held: &Permissions) {
    for i in places {
        grants(&mut reach_of(entry).exact[*i]).insert("cycle-lend".to_string(), held.clone());
    }
}

/// The places whose rows hold the grant in `entry`.
fn holding(entry: &Entry) -> Vec<usize> {
    let rows = &entry.reach.as_ref().expect("a reach").exact;
    (0..rows.len())
        .filter(|i| {
            rows[*i]
                .grants
                .as_ref()
                .is_some_and(|g| g.contains_key("cycle-lend"))
        })
        .collect()
}

/// A release whose manifest mints, `edit` made to its reach.
fn release(edit: impl FnOnce(&mut Reach)) -> asset::Asset {
    let full = json!({
        "contents": "write", "issues": "write", "pull_requests": "write", "metadata": "read",
        "actions": "read", "checks": "read", "statuses": "read"
    });
    let app = json!({
        "assertion": "jwt-rs256", "levels": ["read", "write", "admin"],
        "beside": {"metadata": "read"}
    });
    let needs = json!({"contents": "write", "issues": "write", "pull_requests": "write"});
    let held = json!({"full": full, "read": {"contents": "read"}});
    let mut r = reach();
    r["exact"].as_array_mut().unwrap().extend([
        json!({
            "origin": "api", "method": "GET", "path": "/v9/keyrings/{owner}/{name}",
            "vars": {
                "name": {"ty": "tag", "source": "instance"},
                "owner": {"ty": "login", "source": "instance"}
            },
            "keys": {}, "body": null, "credential": "app",
            "methods": ["credentials.mint", "credentials.app"],
            "answer": {"take": {"grant": ["id"], "granted": ["permissions"]}},
            "app": app, "grants": held, "needs": needs
        }),
        json!({
            "origin": "api", "method": "POST", "path": "/v9/rings/{grant}/keys",
            "vars": {
                "grant": {"ty": "number", "source": "taken"},
                "name": {"ty": "text(100)", "source": "instance"}
            },
            "keys": {},
            "body": {"permissions": "{scope}", "repositories": ["{name}"]},
            "credential": "app", "methods": ["credentials.mint"],
            "answer": {
                "take": {
                    "permissions": ["permissions"], "project": ["sheds", 0, "full_name"],
                    "project-id": ["sheds", 0, "id"], "token": ["token"], "until": ["ends"]
                },
                "equal": {"selection": "selected"}, "show": ["ends"]
            },
            "app": app, "grants": held, "needs": needs
        }),
        json!({
            "origin": "api", "method": "GET", "path": "/v9/keeper",
            "vars": {}, "keys": {}, "body": null, "credential": "app",
            "methods": ["credentials.app"],
            "answer": {"take": {"login": ["slug"]}},
            "app": app, "grants": held, "needs": needs
        }),
    ]);
    let mut typed: Reach = serde_json::from_value(r).expect("the fixture's reach reads");
    edit(&mut typed);
    let mut table = routes(true);
    for row in &typed.exact[FIND..] {
        let variables: Vec<_> = row
            .vars
            .iter()
            .map(|(n, v)| json!({"name": n, "ty": v.ty, "source": v.source}))
            .collect();
        table["routes"].as_array_mut().unwrap().push(json!({
            "operation": format!("credentials.{}", row.path.len()), "kind": "rest",
            "method": row.method, "path": row.path, "origin": row.origin,
            "pools": ["calls"], "credential": row.credential, "variables": variables
        }));
    }
    let m = m_with_reach(&manifest(None), serde_json::to_value(&typed).unwrap());
    files(&m, &table, &operations(KEEP), None)
}

fn plain() -> asset::Asset {
    release(|_| {})
}

/// One run of the command and what it left in the checkout.
struct Run {
    end: Result<super::super::Report, (u8, Vec<String>)>,
    /// Whether the pin and the list are the bytes they were.
    untouched: bool,
    /// The entry of the list after the run.
    entry: Entry,
    /// The entry the asset gives.
    own: Entry,
}

impl Run {
    fn refused(&self) -> &[String] {
        match &self.end {
            Err((2, why)) => why,
            Err((code, why)) => panic!("exit {code}: {why:?}"),
            Ok(report) => panic!("not refused: {:?}", report.lines),
        }
    }

    fn passed(&self) -> &super::super::Report {
        self.end.as_ref().unwrap_or_else(|why| panic!("{why:?}"))
    }

    /// The exception was used, and the first line says so.
    fn excused(&self) -> bool {
        self.passed()
            .lines
            .first()
            .is_some_and(|l| l.starts_with("exception used: ") && l.contains("cycle-lend"))
    }

    /// Refused in the words an entry of any foreign field is refused in,
    /// against the entry the asset gives.
    fn refused_as_foreign(&self) {
        let why = self.refused();
        assert_eq!(why[0], "entry not the asset's own: entry.reach");
        assert_eq!(why.len(), 3, "{why:?}");
        assert!(why[1].starts_with("> was "), "{why:?}");
        assert_eq!(why[2], format!("> now {:?}", self.own.reach));
    }
}

/// Vet `asset` in a checkout whose entry is the asset's own with `now`
/// made to it, against a base whose entry has `base` made to it.
fn run(
    asset: &asset::Asset,
    write: bool,
    now: impl FnOnce(&mut Entry),
    base: impl FnOnce(&mut Entry),
) -> Run {
    static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = RUNS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tgz = packed(&format!("lend-pkg-{n}"), asset).expect("tar packs the fixture");
    let want = sha(&tgz);
    let dir = tempdir(&format!("lend-{n}"));
    let root = dir.join("checkout");
    std::fs::create_dir_all(root.join("api/adapter")).unwrap();
    std::fs::write(dir.join("package.tgz"), &tgz).unwrap();
    let own = derive::entry(asset, &pin_for(&want))
        .expect("the release derives")
        .entry;
    let (mut current, mut before) = (standing(&own), standing(&own));
    now(&mut current);
    base(&mut before);
    let (list, pin, base_list) = (defaults_of(&current), pin_text(&want), defaults_of(&before));
    let (list_at, pin_at) = (
        root.join("api/plugins-default"),
        root.join("api/adapter/component.pin"),
    );
    std::fs::write(&list_at, &list).unwrap();
    std::fs::write(&pin_at, &pin).unwrap();
    let opts = Options {
        package: dir.join("package.tgz"),
        write,
        base: "base".to_string(),
        root,
    };
    let end = vet(&opts, &effects(&base_list, &pin, &tgz));
    let left = std::fs::read(&list_at).unwrap();
    let untouched = left == list && std::fs::read(&pin_at).unwrap() == pin.as_bytes();
    let entry = serde_json::from_slice::<Defaults>(&left).unwrap().entries[0]
        .entry
        .clone();
    let _ = std::fs::remove_dir_all(&dir);
    Run {
        end,
        untouched,
        entry,
        own,
    }
}

/// The entry as the shipped one holds the grant.
fn as_shipped(entry: &mut Entry) {
    give(entry, &[FIND, MAKE], &lent());
}

/// One way to hold the grant, with its name.
type Way = (&'static str, Box<dyn Fn(&mut Entry)>);

/// Every way to hold the grant that the exception does not cover.
fn odd_ways() -> Vec<Way> {
    let with = |name: &str, level: &str| {
        let mut p = lent();
        p.insert(name.to_string(), level.to_string());
        p
    };
    let mut less = lent();
    less.remove("statuses").expect("the table lends statuses");
    let mut out: Vec<Way> = Vec::new();
    for (why, held) in [
        ("one permission more", with("metadata", "read")),
        ("one permission less", less),
        ("a higher level", with("issues", "write")),
        ("a lower level", with("contents", "read")),
    ] {
        out.push((
            why,
            Box::new({
                let held = held.clone();
                move |e| give(e, &[FIND, MAKE], &held)
            }),
        ));
        for odd in [FIND, MAKE] {
            let held = held.clone();
            out.push((
                why,
                Box::new(move |e| {
                    as_shipped(e);
                    give(e, &[odd], &held);
                }),
            ));
        }
    }
    for (why, places) in [
        ("the first row alone", vec![FIND]),
        ("the second row alone", vec![MAKE]),
        ("a third row beside the two", vec![FIND, MAKE, BESIDE]),
        ("another row alone", vec![BESIDE]),
        ("another row in place of the first", vec![MAKE, BESIDE]),
        ("another row in place of the second", vec![FIND, BESIDE]),
    ] {
        out.push((why, Box::new(move |e| give(e, &places, &lent()))));
    }
    out
}

#[test]
fn the_lend_grant_passes_before_the_manifest_asks_and_the_log_says_so() {
    let r = run(&plain(), false, as_shipped, as_shipped);
    assert!(r.excused(), "{:?}", r.passed().lines);
    let lines = &r.passed().lines;
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].contains(TAG), "{lines:?}");
    assert!(lines[0].contains("tehas-app/tehas-plugin-github#371"));
    assert_eq!(r.passed().last, "same");
    assert!(r.untouched);
}

#[test]
fn an_entry_without_the_grant_uses_no_exception() {
    let r = run(&plain(), false, |_| {}, |_| {});
    assert!(r.passed().lines.is_empty(), "{:?}", r.passed().lines);
    assert_eq!(r.passed().last, "same");
}

#[test]
fn a_second_foreign_grant_is_refused_with_the_lend_beside_it() {
    for places in [&[FIND][..], &[MAKE], &[FIND, MAKE], &[BESIDE]] {
        let second = |e: &mut Entry| {
            as_shipped(e);
            for i in places {
                grants(&mut reach_of(e).exact[*i])
                    .insert("files".to_string(), permissions(&[("contents", "read")]));
            }
        };
        run(&plain(), false, second, as_shipped).refused_as_foreign();
    }
}

#[test]
fn any_other_foreign_word_of_the_reach_is_refused_with_the_lend_beside_it() {
    let wider_full = |e: &mut Entry| {
        as_shipped(e);
        grants(&mut reach_of(e).exact[MAKE])
            .get_mut("read")
            .unwrap()
            .insert("issues".to_string(), "read".to_string());
    };
    run(&plain(), false, wider_full, as_shipped).refused_as_foreign();
    let another_field = |e: &mut Entry| {
        as_shipped(e);
        e.grants.push("feed:advisories".to_string());
    };
    let r = run(&plain(), false, another_field, as_shipped);
    assert!(
        r.refused()
            .contains(&"entry not the asset's own: entry.grants".to_string()),
        "{:?}",
        r.refused()
    );
}

#[test]
fn the_grant_held_in_any_other_way_is_refused_as_a_foreign_one() {
    let mut let_by = Vec::new();
    for (why, odd) in odd_ways() {
        let r = run(&plain(), false, odd, as_shipped);
        if r.end.is_ok() {
            let_by.push(why);
        } else {
            r.refused_as_foreign();
        }
    }
    assert!(let_by.is_empty(), "the vet let these by: {let_by:?}");
}

#[test]
fn a_row_of_another_upstream_verb_or_credential_may_not_hold_the_grant() {
    // The manifest itself has the other row, so the grant alone is
    // foreign: the exception must know its rows by more than their place.
    type Change = fn(&mut Exact);
    let others: [(&str, Change); 3] = [
        ("another upstream", |r| r.origin = "web".to_string()),
        ("another verb", |r| r.method = "PUT".to_string()),
        ("another credential", |r| r.credential = Class::None),
    ];
    for (why, change) in others {
        for place in [FIND, MAKE] {
            let own = derived(&plain()).entry;
            let mut moved = own.clone();
            change(&mut reach_of(&mut moved).exact[place]);
            let mut current = moved.clone();
            as_shipped(&mut current);
            assert!(
                matches!(
                    super::super::lend::held(&current, &moved),
                    super::super::lend::Held::Otherwise
                ),
                "{why} at {place}"
            );
        }
    }
    // And a row that answers one port method more.
    let answers_more = |r: &mut Reach| r.exact[MAKE].methods.push("credentials.app".to_string());
    run(&release(answers_more), false, as_shipped, as_shipped).refused_as_foreign();
}

#[test]
fn the_exception_fails_once_the_manifest_asks_for_the_grant() {
    let narrow = permissions(&[("contents", "read")]);
    for (places, asked) in [
        (&[FIND, MAKE][..], lent()),
        (&[FIND], lent()),
        (&[MAKE], lent()),
        (&[BESIDE], lent()),
        (&[FIND, MAKE], narrow),
    ] {
        let asks = release(|r| {
            for i in places {
                grants(&mut r.exact[*i]).insert("cycle-lend".to_string(), asked.clone());
            }
        });
        for write in [false, true] {
            let r = run(&asks, write, |_| {}, |_| {});
            let why = r.refused();
            assert_eq!(why.len(), 1, "{why:?}");
            for word in [
                TAG,
                "asks for cycle-lend itself",
                "the exception for that grant must go",
                "adapter_vet/lend.rs",
                "tehas-app/tehas-plugin-github#371",
            ] {
                assert!(why[0].contains(word), "{word}: {why:?}");
            }
            assert!(r.untouched, "a refused run writes nothing");
        }
    }
}

#[test]
fn write_keeps_the_grant_and_drops_any_other_foreign_word() {
    // The entry of an older release: other hashes, another label, and a
    // grant a hand typed.
    let older = |e: &mut Entry| {
        as_shipped(e);
        e.label = Some("Older".to_string());
        e.version = "1.9.0".to_string();
        e.grants.push("feed:advisories".to_string());
        for i in [FIND, MAKE] {
            grants(&mut reach_of(e).exact[i])
                .insert("files".to_string(), permissions(&[("contents", "read")]));
        }
    };
    let r = run(&plain(), true, older, as_shipped);
    assert!(r.excused(), "{:?}", r.passed().lines);
    assert_eq!(r.passed().last, "same", "{:?}", r.passed().lines);
    let mut want = standing(&r.own);
    as_shipped(&mut want);
    assert_eq!(r.entry, want);
}

#[test]
fn write_adds_the_grant_to_no_entry_that_lacks_it() {
    let r = run(&plain(), true, |e| e.version = "1.9.0".to_string(), |_| {});
    assert!(r.passed().lines.is_empty(), "{:?}", r.passed().lines);
    assert_eq!(holding(&r.entry), Vec::<usize>::new());
    assert_eq!(r.entry, standing(&r.own));
}

#[test]
fn write_refuses_a_grant_it_may_not_keep_and_writes_nothing() {
    for (why, odd) in odd_ways() {
        let r = run(&plain(), true, odd, as_shipped);
        let said = r.refused();
        assert!(
            said.len() == 1
                && said[0].contains("cycle-lend")
                && said[0].contains("nothing was written"),
            "{why}: {said:?}"
        );
        assert!(r.untouched, "{why}");
    }
}

#[test]
fn the_entry_with_the_grant_keeps_the_laws_of_the_reach() {
    // A full that does not hold what the lend holds: the asset's own
    // entry stands, the entry with the grant on it does not (H20).
    let short = release(|r| {
        for i in [FIND, MAKE] {
            grants(&mut r.exact[i])
                .get_mut("full")
                .unwrap()
                .remove("checks");
        }
    });
    run(&short, false, |_| {}, |_| {}).passed();
    let from_a_fuller_release = |e: &mut Entry| {
        *e = standing(&derived(&plain()).entry);
        as_shipped(e);
    };
    let r = run(&short, true, from_a_fuller_release, |_| {});
    let why = r.refused();
    assert!(why.iter().any(|w| w.contains("(H20)")), "{why:?}");
    assert!(r.untouched, "a refused run writes nothing");
}

#[test]
fn the_base_judges_the_grant_as_any_other_difference() {
    let joins = run(&plain(), false, as_shipped, |_| {});
    assert!(joins.excused());
    assert_eq!(joins.passed().last, "wider");
    assert!(joins
        .passed()
        .lines
        .contains(&"wider: entry.reach".to_string()));
    let leaves = run(&plain(), false, |_| {}, as_shipped);
    assert_eq!(leaves.passed().last, "wider");
}

#[test]
fn the_shipped_entry_holds_the_grant_on_the_rows_of_the_exception() {
    let mut entry = derived(&plain()).entry;
    entry.reach = Some(shipped_reach());
    let mut own = entry.clone();
    for row in &mut reach_of(&mut own).exact {
        if let Some(g) = &mut row.grants {
            g.remove("cycle-lend");
        }
    }
    assert_eq!(holding(&entry).len(), 2);
    let super::super::lend::Held::AsLent(with) = super::super::lend::held(&entry, &own) else {
        panic!("the shipped entry holds the grant as the exception names it");
    };
    assert_eq!(*with, entry);
}
