//! `tehas labels`: make the tehas labels in the product repository, or bring
//! their colours and descriptions back to the table. The text of the
//! command is src/usage/labels.txt.
//!
//! The labels are the factory's marks, named by the table `host/labels.tsv`
//! this console was built with. The command reads the marks the site holds
//! through the marks read of the tickets port, and brings each row the site
//! does not hold yet through the port's `ensure_mark`, the table giving its
//! name, colour and text: a mark that cannot be made stops none of the
//! others, and the first that failed is the one said. The ids and the made
//! times of the pins come from the same read, so the command asks the
//! provider nothing of its own.
//!
//! Once the labels are made it pins each granting label to its id on the
//! site in `$TEHAS_HOME/state/labels` (tehas_core::label_pins), so every
//! such label has its pin before the dispatcher reads one, and a label
//! renamed to one of those names later grants nothing. Once the file exists it
//! pins only a label it made this run, and never changes a pin: a label with
//! no pin that was already there, or one that is not the pinned one, is said,
//! and the command fails. A pins file that is there and cannot be read stops
//! it with 78 before it asks the site anything, and it never writes over one.
//! A marks read the site does not answer pins nothing and fails the command.
//!
//! With an upstream named the industry makes the labels: the command makes
//! none, names each row the site does not hold, and pins the granting
//! labels the site holds, read through the operator's site as above. The
//! industry runs it after each step that makes a label, so once the file
//! exists a label the site says was made in the minute before the run is
//! pinned as one made by this run.

use std::env;
use std::path::Path;
use tehas_core::label_pins::site::{self, holds, rows};
use tehas_core::read_only::was_held;
use tehas_ports::{MarkHeld, Outcome, TicketWrites, Tickets};

/// 64 with the usage: this command takes no argument.
pub fn words(given: &[String]) -> Result<(), u8> {
    if given.is_empty() {
        return Ok(());
    }
    eprintln!("usage: tehas labels");
    Err(64)
}

/// The marks the site holds, each with its id and its made time; None,
/// the read said, when the site cannot say: nothing is pinned from a read
/// that did not answer.
fn read(tickets: &mut dyn Tickets) -> Option<Vec<MarkHeld>> {
    site::read(tickets)
        .map_err(|why| {
            eprintln!(
                "tehas labels: the marks could not be read: {}",
                tehas_adapter_api::caller::said(&why)
            )
        })
        .ok()
}

/// What a pin said, printed: each label pinned on the output, the rest on
/// the error output. 0 when every granting label is pinned, 1 when one is
/// not, 78 when the pins cannot be read.
fn told(pinned: Result<(Vec<String>, bool), tehas_core::label_pins::Unreadable>) -> u8 {
    let (said, whole) = match pinned {
        Ok(r) => r,
        Err(u) => return unreadable(&u),
    };
    for l in &said {
        if l.starts_with("pinned ") {
            tehas_core::outln!("{l}");
        } else {
            eprintln!("tehas labels: {l}");
        }
    }
    u8::from(!whole)
}

/// 78 with the line: pins that cannot be read stop the command, and
/// nothing is written over them.
fn unreadable(u: &tehas_core::label_pins::Unreadable) -> u8 {
    eprintln!("tehas labels: {u}");
    78
}

/// Err(78) when the pins are there and cannot be read: checked before any
/// label is asked about or made.
fn readable(home: &Path) -> Result<(), u8> {
    tehas_core::label_pins::load(home)
        .map(drop)
        .map_err(|u| unreadable(&u))
}

/// The factory's labels brought to the table through `tickets`: each row
/// the read does not hold yet is the port's one `ensure_mark`; one that
/// cannot be made stops none of the others. 0, or 1 when one could not be
/// made.
fn make(tickets: &mut dyn TicketWrites, held: &[MarkHeld]) -> u8 {
    let mut first: Option<(String, Outcome)> = None;
    let mut read_only = false;
    for row in rows() {
        if held.iter().any(|h| holds(h, &row)) {
            continue;
        }
        let made = tickets.ensure_mark(&row.spec());
        if was_held(&made) {
            read_only = true;
        } else if let Err(why) = made {
            if first.is_none() {
                first = Some((row.name.as_str().to_string(), why));
            }
        }
    }
    match first {
        None => {
            if !read_only {
                tehas_core::outln!("made the tehas labels");
            }
            0
        }
        Some((name, why)) => {
            eprintln!("{}", failed(Some(&name), &why));
            1
        }
    }
}

/// What a failed make says: the label, when a row named it, and why, in
/// tehas's words.
fn failed(name: Option<&str>, why: &Outcome) -> String {
    match name {
        Some(name) => format!(
            "tehas labels: could not make the label {name}: {}",
            tehas_adapter_api::caller::said(why)
        ),
        None => format!(
            "tehas labels: could not make the labels: {}",
            tehas_adapter_api::caller::said(why)
        ),
    }
}

/// With an upstream named the industry makes the labels: the command makes
/// none, says so, names each row the site does not hold, and pins the
/// granting labels the site holds. 1 when a row is missing.
fn pin_only(home: &Path) -> u8 {
    let mut tickets = match crate::wiring::tickets_over("labels") {
        Ok(handle) => handle,
        Err(why) => {
            eprintln!("console labels: {why}");
            return 78;
        }
    };
    let Some(held) = read(&mut *tickets) else {
        return 1;
    };
    tehas_core::outln!("no labels made: {}", tehas_ops::setup::LABELS_LEFT_OUT);
    let mut missing = 0;
    for row in rows() {
        if !held.iter().any(|h| holds(h, &row)) {
            eprintln!(
                "tehas labels: the label {} is not in the repository",
                row.name.as_str()
            );
            missing = 1;
        }
    }
    let now = tehas_core::time::now();
    missing.max(told(site::pin_after_maker(home, &held, now)))
}

pub fn main(given: &[String]) -> u8 {
    if let Err(rc) = words(given) {
        return rc;
    }
    let home = env::var("TEHAS_HOME").unwrap_or_default();
    if let Err(rc) = readable(Path::new(&home)) {
        return rc;
    }
    let upstream = env::var("TEHAS_ADAPTER_UPSTREAM").unwrap_or_default();
    if tehas_core::settings::load::names_upstream(&upstream) {
        return pin_only(Path::new(&home));
    }
    let mut tickets = match crate::wiring::tickets("labels") {
        Ok(handle) => handle,
        Err(why) => {
            eprintln!("console labels: {why}");
            return 78;
        }
    };
    let Some(before) = read(&mut *tickets) else {
        return 1;
    };
    let made = make(&mut *tickets, &before);
    let Some(after) = read(&mut *tickets) else {
        return 1;
    };
    made.max(told(site::pin_reads(Path::new(&home), &before, &after)))
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::BTreeMap;
    use std::fs;
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp, World};
    use tehas_ports::{Actor, Caller, Mark, MarkId, MarkName, Passing, Scope, Sent, Site, Write};

    /// `told` of the core's pin: `before` each granting label's id before
    /// the labels were made, `id_of` now, and `made` their made times.
    fn pin(
        home: &Path,
        before: Vec<Option<String>>,
        id_of: &mut dyn FnMut(&str) -> Option<String>,
        made: &BTreeMap<String, i64>,
    ) -> u8 {
        told(site::pin_seen(home, before, id_of, made))
    }

    /// The factory's own table, as the core's rows read it.
    const THE_TABLE: &str = include_str!("../../host/labels.tsv");

    /// The label names of the table, its first column.
    fn names() -> Vec<&'static str> {
        THE_TABLE
            .lines()
            .filter_map(|l| l.split('\t').next())
            .collect()
    }

    fn writes(site: &impl Site) -> Box<dyn TicketWrites + Send> {
        site.ticket_writes(&Actor::Ours(Scope::Full), Caller::new("labels"))
            .unwrap()
    }

    #[test]
    fn every_row_of_the_table_is_read() {
        // A row that cannot be made into a mark or a spec is a row the
        // command would leave out in silence: the table's own law holds
        // them all.
        assert_eq!(rows().len(), names().len());
    }

    #[test]
    fn the_labels_are_the_factorys_marks_ensured_one_by_one() {
        let world = World::new();
        assert_eq!(make(&mut *writes(&FakeSite::new(&world)), &[]), 0);
        let wrote: Vec<Write> = world.wrote().into_iter().map(|w| w.what).collect();
        let table: Vec<Write> = rows()
            .into_iter()
            .map(|r| Write::EnsureMark(r.spec()))
            .collect();
        assert_eq!(wrote, table);
    }

    #[test]
    fn a_mark_the_site_holds_is_not_ensured_again() {
        // The read of the site is the one that says what the site holds:
        // a row whose mark the read names, or whose name the read carries
        // as the project's own mark, is left alone.
        use tehas_core::label_pins::GRANTING;
        let world = World::new();
        let site = FakeSite::new(&world);
        let mut t = writes(&site);
        let running = Mark::State(tehas_ports::State::Running);
        let plan = MarkName::new(GRANTING[1]).unwrap();
        let held: Vec<MarkHeld> = vec![
            MarkHeld::new(running.clone(), MarkId::new("LA_1")),
            MarkHeld::new(Mark::Project(plan), MarkId::new("LA_2")),
        ];
        assert_eq!(make(&mut *t, &held), 0);
        let names: Vec<String> = world
            .wrote()
            .into_iter()
            .filter_map(|w| match w.what {
                Write::EnsureMark(spec) => Some(spec.name.as_str().to_string()),
                _ => None,
            })
            .collect();
        let as_held = MarkHeld::new(running.clone(), MarkId::new("LA_x"));
        let running_name = rows()
            .into_iter()
            .find(|r| holds(&as_held, r))
            .expect("the table's running row")
            .name
            .as_str()
            .to_string();
        assert!(!names.contains(&running_name), "{names:?}");
        assert!(!names.iter().any(|n| n == GRANTING[1]), "{names:?}");
        assert!(names.iter().any(|n| n == GRANTING[0]), "{names:?}");
    }

    #[test]
    fn a_label_that_cannot_be_made_fails_the_command() {
        let world = World::new();
        let site = Faulty::new(FakeSite::new(&world)).on(
            Op::Tickets(TicketsOp::EnsureMark),
            Fault::Server { applied: false },
        );
        assert_eq!(make(&mut *writes(&site), &[]), 1);
    }

    #[test]
    fn a_failure_names_the_label_that_failed_in_tehass_words() {
        let server = Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        };
        let line = failed(Some("a-label"), &server);
        assert!(
            line.starts_with("tehas labels: could not make the label a-label: "),
            "{line}"
        );
        assert!(line.ends_with(server.line()), "{line}");
        assert_eq!(
            failed(None, &server),
            format!("tehas labels: could not make the labels: {}", server.line())
        );
    }

    /// The labels a program names without the `tehas:` prefix.
    const UNPREFIXED: [&str; 2] = ["needs-human-attention", "epic"];

    /// Each label name quoted in the code of `file` before its tests.
    fn named_in(file: &str, out: &mut Vec<String>) {
        let code = file.split("#[cfg(test)]").next().unwrap_or_default();
        for (at, _) in code.match_indices("\"tehas:") {
            let rest = &code[at + 1..];
            let len = "tehas:".len()
                + rest["tehas:".len()..]
                    .find(|c: char| !(c.is_ascii_lowercase() || c == '-'))
                    .unwrap_or(0);
            if len > "tehas:".len() && rest[len..].starts_with('"') {
                out.push(rest[..len].to_string());
            }
        }
        for name in UNPREFIXED {
            if code.contains(&format!("\"{name}\"")) {
                out.push(name.to_string());
            }
        }
    }

    fn walk(dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            let name = entry.file_name();
            if path.is_dir() {
                if name != "target" && name != "tests" {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
                named_in(&fs::read_to_string(&path).unwrap(), out);
            }
        }
    }

    /// The labels the table retired: the rows of `api/renames-1.0.tsv` and
    /// those of `api/frozen-2.x.txt`, the two places that say a label left the
    /// table. A program may still name one.
    fn retired_labels() -> Vec<String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../api/renames-1.0.tsv");
        fs::read_to_string(&path)
            .unwrap()
            .lines()
            .filter_map(|line| {
                let cols: Vec<&str> = line.split('\t').collect();
                (cols.first() == Some(&"label") && cols.get(2) == Some(&""))
                    .then(|| cols[1].to_string())
            })
            .chain(frozen_labels())
            .collect()
    }

    fn frozen_labels() -> Vec<String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../api/frozen-2.x.txt");
        fs::read_to_string(&path)
            .unwrap()
            .lines()
            .filter_map(|line| line.strip_prefix("label ")?.split_once('\t'))
            .map(|(name, _)| name.to_string())
            .collect()
    }

    #[test]
    fn every_label_a_program_names_is_in_the_table() {
        let table = names();
        let retired = retired_labels();
        let mut named = Vec::new();
        walk(Path::new(env!("CARGO_MANIFEST_DIR")), &mut named);
        named.sort_unstable();
        named.dedup();
        assert!(named.len() > 10, "{named:?}");
        // The plugins' prefix is named, and is no label of the table.
        let missing: Vec<&String> = named
            .iter()
            .filter(|n| *n != tehas_core::label_pins::PLUGIN_PHASE)
            .filter(|n| !table.contains(&n.as_str()) && !retired.contains(n))
            .collect();
        assert!(
            missing.is_empty(),
            "not in host/labels.tsv nor a retired label: {missing:?}"
        );
    }

    #[test]
    fn a_name_in_the_code_is_found_and_one_in_its_tests_is_not() {
        let mut out = Vec::new();
        named_in(
            "const A: &str = \"tehas:ready\";\nsay(\"tehas: no\");\nlet b = [\"epic\", \"tehas:{x}\"];\n#[cfg(test)]\nmod tests { \"tehas:x\" }\n",
            &mut out,
        );
        assert_eq!(out, ["tehas:ready", "epic"]);
    }

    #[test]
    fn the_pinned_labels_are_pinned_after_they_are_made() {
        let d = tehas_core::testdir::TestDir::new("labels-pin");
        let mut asked = Vec::new();
        let none = vec![None; tehas_core::label_pins::GRANTING.len()];
        let rc = pin(
            d.path(),
            none.clone(),
            &mut |n| {
                asked.push(n.to_string());
                Some(format!("LA_{}", n.trim_start_matches("tehas:")))
            },
            &BTreeMap::new(),
        );
        assert_eq!(rc, 0);
        assert_eq!(asked.len(), tehas_core::label_pins::GRANTING.len());
        let pins = tehas_core::label_pins::load(d.path()).unwrap().pins();
        assert_eq!(pins["tehas:ready"], "LA_ready");
        assert_eq!(pins.len(), tehas_core::label_pins::GRANTING.len());
        // A label the site cannot name fails the command and pins nothing for it.
        let d = tehas_core::testdir::TestDir::new("labels-pin-missing");
        let rc = pin(
            d.path(),
            none,
            &mut |n| (n != "tehas:plan").then(|| format!("LA_{n}")),
            &BTreeMap::new(),
        );
        assert_eq!(rc, 1);
        assert!(!tehas_core::label_pins::load(d.path())
            .unwrap()
            .pins()
            .contains_key("tehas:plan"));
    }

    // A link (dangling or not), a line of another shape, or a file tehas may
    // not read: the command stops with 78 before it asks the site, and after
    // making the labels it writes nothing over the file.
    #[test]
    fn pins_that_cannot_be_read_stop_the_command_and_are_kept_as_they_are() {
        use std::os::unix::fs::{symlink, PermissionsExt};
        use tehas_core::label_pins::{FILE, GRANTING};
        const READY: &str = GRANTING[0];
        type Case = (&'static str, fn(&Path));
        let mut cases: Vec<Case> = vec![
            ("a dangling link", |h| {
                symlink(h.join("gone"), h.join(FILE)).unwrap()
            }),
            ("a live link", |h| {
                fs::write(h.join("elsewhere"), format!("{READY}\tLA_ready\n")).unwrap();
                symlink(h.join("elsewhere"), h.join(FILE)).unwrap();
            }),
            ("a line of another shape", |h| {
                fs::write(
                    h.join(FILE),
                    format!("{READY}\tLA_ready\n{READY}x LA_plan\n"),
                )
                .unwrap()
            }),
        ];
        let probe = tehas_core::testdir::TestDir::new("labels-probe");
        fs::write(probe.path().join("f"), "x").unwrap();
        fs::set_permissions(probe.path().join("f"), fs::Permissions::from_mode(0o000)).unwrap();
        if fs::read(probe.path().join("f")).is_err() {
            cases.push(("permission denied", |h| {
                fs::write(h.join(FILE), format!("{READY}\tLA_ready\n")).unwrap();
                fs::set_permissions(h.join(FILE), fs::Permissions::from_mode(0o000)).unwrap();
            }));
        }
        // What is at the path, without following a link.
        let as_is = |h: &Path| -> (Option<std::path::PathBuf>, Option<Vec<u8>>) {
            let f = h.join(FILE);
            if let Ok(to) = fs::read_link(&f) {
                return (Some(to), fs::read(h.join("elsewhere")).ok());
            }
            let mode = fs::metadata(&f).unwrap().permissions().mode();
            fs::set_permissions(&f, fs::Permissions::from_mode(0o600)).unwrap();
            let bytes = fs::read(&f).unwrap();
            fs::set_permissions(&f, fs::Permissions::from_mode(mode)).unwrap();
            (None, Some(bytes))
        };
        for (why, make) in cases {
            let d = tehas_core::testdir::TestDir::new("labels-pin-unreadable");
            fs::create_dir_all(d.path().join(FILE).parent().unwrap()).unwrap();
            make(d.path());
            let was = as_is(d.path());
            assert_eq!(readable(d.path()), Err(78), "{why}");
            let rc = pin(
                d.path(),
                vec![None; GRANTING.len()],
                &mut |n| Some(format!("LA_{}", n.replace(':', "_"))),
                &BTreeMap::new(),
            );
            assert_eq!(rc, 78, "{why}");
            assert_eq!(as_is(d.path()), was, "{why}");
            assert!(!d.path().join(FILE).with_extension("new").exists(), "{why}");
        }
        let bare = tehas_core::testdir::TestDir::new("labels-pin-absent");
        assert_eq!(readable(bare.path()), Ok(()));
    }

    // CRLF line ends, spaces or tabs after an id and blank lines: the
    // command goes on, keeps the pins and writes the file plain.
    #[test]
    fn pins_with_trailing_damage_pass_and_are_written_plain() {
        use tehas_core::label_pins::{FILE, GRANTING};
        let (ready, plan) = (GRANTING[0], GRANTING[1]);
        let id = |n: &str| format!("LA_{}", n.replace(':', "_"));
        let fill = |t: &str| {
            t.replace("{R}", &format!("{ready}\t{}", id(ready)))
                .replace("{P}", &format!("{plan}\t{}", id(plan)))
        };
        for text in ["{P}\r\n{R}\r\n", "{P} \n{R}\t\n", "\n{P}\n\n{R}\n\n"] {
            let d = tehas_core::testdir::TestDir::new("labels-pin-lenient");
            fs::create_dir_all(d.path().join(FILE).parent().unwrap()).unwrap();
            fs::write(d.path().join(FILE), fill(text)).unwrap();
            assert_eq!(readable(d.path()), Ok(()), "{text:?}");
            let before: Vec<Option<String>> = GRANTING
                .iter()
                .map(|n| [ready, plan].contains(n).then(|| id(n)))
                .collect();
            let rc = pin(d.path(), before, &mut |n| Some(id(n)), &BTreeMap::new());
            assert_eq!(rc, 0, "{text:?}");
            let got = fs::read_to_string(d.path().join(FILE)).unwrap();
            assert!(
                !got.contains(['\r', ' ']) && !got.contains("\n\n"),
                "{got:?}"
            );
            assert!(got.contains(&fill("{P}\n")), "{got:?}");
            assert!(got.contains(&fill("{R}\n")), "{got:?}");
        }
    }

    /// A plugin phase's label: no core label takes the prefix, and `tehas
    /// labels` neither makes, recolours nor pins one. It brings only the
    /// table's rows and pins only `GRANTING`, so a phase label the site
    /// holds, its made time read beside the others, is never asked about.
    #[test]
    fn a_plugin_phase_label_is_neither_made_nor_pinned() {
        use tehas_core::label_pins::{GRANTING, PLUGIN_PHASE};
        let phase = |n: &str| n.starts_with(PLUGIN_PHASE);
        assert!(!names().iter().any(|n| phase(n)));
        assert!(!rows().iter().any(|r| phase(r.name.as_str())));
        let d = tehas_core::testdir::TestDir::new("labels-pin-phase");
        let mut asked = Vec::new();
        let mut at = BTreeMap::new();
        at.insert("LA_px".to_string(), 1_760_000_001);
        at.insert("LA_0".to_string(), 1_760_000_002);
        let none = vec![None; GRANTING.len()];
        pin(
            d.path(),
            none,
            &mut |n| {
                asked.push(n.to_string());
                Some(format!("LA_{}", GRANTING.iter().position(|g| *g == n)?))
            },
            &at,
        );
        assert!(!asked.iter().any(|n| phase(n)), "{asked:?}");
        let pins = tehas_core::label_pins::load(d.path()).unwrap().pins();
        assert!(!pins.keys().any(|n| phase(n)), "{pins:?}");
        assert!(!pins.values().any(|id| id == "LA_px"), "{pins:?}");
    }
}
