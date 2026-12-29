//! The links of the read interface (`tehas_core::links`), made here after the
//! sessions snapshot was written. A link is made of the repository's name and a
//! number of the snapshot, and of no text of it: whoever writes an issue has no say
//! in where a reader is sent.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tehas_core::file::{write_atomic, Temp};
use tehas_core::links::{Links, FILE};
use tehas_ports::{BlueprintNo, ChangeNo, Cite, Cites, Ref};

use crate::publish::log;

/// How long a run makes links. Those that are left come with the next one.
const WITHIN: Duration = Duration::from_secs(2);
/// How often it looks whether it is to stop.
const LOOKS: Duration = Duration::from_millis(50);

/// What is read of a session: its two numbers.
#[derive(Deserialize)]
struct Numbers {
    issue: Option<u64>,
    change: Option<u64>,
}

/// The issues and the changes of the snapshot, the latest session first.
fn numbers(snapshot: &str) -> (Vec<u64>, Vec<u64>) {
    let (mut issues, mut changes) = (Vec::new(), Vec::new());
    let mut seen = (BTreeSet::new(), BTreeSet::new());
    // The first line is the header.
    for line in snapshot.lines().skip(1) {
        let Ok(of) = serde_json::from_str::<Numbers>(line) else {
            continue;
        };
        issues.extend(of.issue.filter(|n| seen.0.insert(*n)));
        changes.extend(of.change.filter(|n| seen.1.insert(*n)));
    }
    (issues, changes)
}

fn issue_link(cites: &dyn Cites, n: u64) -> Option<String> {
    let what = Cite::Blueprint(Ref::Here(BlueprintNo::new(n)?));
    Some(cites.link(&what)?.as_str().to_string())
}

fn change_link(cites: &dyn Cites, n: u64) -> Option<String> {
    let what = Cite::Change(Ref::Here(ChangeNo::new(n)?));
    Some(cites.link(&what)?.as_str().to_string())
}

/// One of the two lists of links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Issue,
    Change,
}

impl Kind {
    fn of(self, links: &mut Links) -> &mut BTreeMap<u64, String> {
        match self {
            Kind::Issue => &mut links.issues,
            Kind::Change => &mut links.changes,
        }
    }

    fn link(self, cites: &dyn Cites, n: u64) -> Option<String> {
        match self {
            Kind::Issue => issue_link(cites, n),
            Kind::Change => change_link(cites, n),
        }
    }
}

/// What the thread that asks has found.
enum Found {
    Link(Kind, u64, String),
    /// The adapter is set to another address by now: no kept link of the kind is good.
    Moved(Kind),
    /// It gave no address. That says nothing of the links that are there.
    None(Kind, u64),
    /// It cannot be asked.
    Shut(String),
}

/// Ask for what `had` does not have, until there is no answer or nobody listens. The
/// first number of each kind that `had` has is asked for again and compared.
fn ask(cites: &dyn Cites, numbers: &[(Kind, Vec<u64>)], mut had: Links, tell: &Sender<Found>) {
    for (kind, wanted) in numbers {
        let kept = kind.of(&mut had);
        let known = wanted.iter().copied().find(|n| kept.contains_key(n));
        let mut to_ask: Vec<u64> = known.into_iter().collect();
        to_ask.extend(wanted.iter().filter(|n| !kept.contains_key(n)));
        let mut at = 0;
        while let Some(n) = to_ask.get(at).copied() {
            at += 1;
            let Some(link) = kind.link(cites, n) else {
                let _ = tell.send(Found::None(*kind, n));
                return;
            };
            if Some(n) == known && kept.get(&n) != Some(&link) {
                if tell.send(Found::Moved(*kind)).is_err() {
                    return;
                }
                to_ask.extend(
                    wanted
                        .iter()
                        .filter(|other| kept.contains_key(other) && **other != n),
                );
            }
            if tell.send(Found::Link(*kind, n, link)).is_err() {
                return;
            }
        }
    }
}

/// Write the links beside the snapshot of `home`. None are kept while the read
/// interface is off, or there is no snapshot. `with` gives what makes links to its
/// argument, and is called when there is something to link.
///
/// It is called on a thread of its own, which nobody waits for once `within` is over
/// or `stop` is set: an adapter that hangs, at the opening too, does not hold up the
/// run. The flag that `with` is given is set then, for the calls to end by.
pub fn publish(
    home: &Path,
    repo: &str,
    is_on: bool,
    stop: &AtomicBool,
    with: impl FnOnce(&dyn Fn(&dyn Cites), Arc<AtomicBool>) -> Result<(), String> + Send + 'static,
) {
    let dir = home.join("mcp");
    let file = dir.join(FILE);
    let snapshot = is_on
        .then(|| fs::read_to_string(dir.join("sessions.jsonl")).ok())
        .flatten();
    let Some(snapshot) = snapshot else {
        let _ = fs::remove_file(&file);
        return;
    };
    let was = fs::read(&file).ok().and_then(|text| Links::read(&text));
    let (issues, changes) = numbers(&snapshot);
    let mut links = was
        .clone()
        .filter(|was| was.repo == repo)
        .unwrap_or_default();
    links.repo = repo.to_string();
    links.issues.retain(|n, _| issues.contains(n));
    links.changes.retain(|n, _| changes.contains(n));

    let numbers = [(Kind::Issue, issues), (Kind::Change, changes)];
    let (tell, told) = mpsc::channel();
    let is_over = Arc::new(AtomicBool::new(false));
    let (flag, had) = (Arc::clone(&is_over), links.clone());
    let asks = thread::Builder::new()
        .name("links".to_string())
        .spawn(move || {
            let done = with(&|cites| ask(cites, &numbers, had.clone(), &tell), flag);
            if let Err(why) = done {
                let _ = tell.send(Found::Shut(why));
            }
        });
    if let Err(e) = asks {
        log(&format!("WARN no new links for the read interface: {e}"));
    }
    if let Some(why) = gather(&told, &mut links, stop) {
        log(&format!("WARN no new links for the read interface: {why}"));
    }
    is_over.store(true, Ordering::SeqCst);
    if was.as_ref() == Some(&links) {
        return;
    }
    if let Err(e) = write_atomic(&file, &links.text(), 0o600, &Temp::Pid) {
        log(&format!(
            "WARN the links of the read interface were not written: {e}"
        ));
    }
}

/// Take in what is found, for as long as [`WITHIN`], and say why there is no more,
/// if that is a fault. Links that the time does not reach are none.
fn gather(told: &Receiver<Found>, links: &mut Links, stop: &AtomicBool) -> Option<String> {
    let until = Instant::now() + WITHIN;
    let mut has_heard = false;
    while !stop.load(Ordering::SeqCst) {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return (!has_heard).then(|| format!("the adapter gave no answer within {WITHIN:?}"));
        }
        match told.recv_timeout(left.min(LOOKS)) {
            Ok(Found::Link(kind, n, link)) => {
                kind.of(links).insert(n, link);
            }
            Ok(Found::Moved(kind)) => kind.of(links).clear(),
            Ok(Found::None(kind, n)) => {
                return Some(format!("the adapter gave no address for {kind:?} {n}"))
            }
            Ok(Found::Shut(why)) => return Some(why),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return None,
        }
        has_heard = true;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use tehas_core::testdir::TestDir;
    use tehas_ports::WebLink;

    /// It links what it is asked, at `site`, and keeps what that was. After `answers`
    /// of them it `waits` each time, and gives none.
    #[derive(Clone)]
    struct Site {
        site: &'static str,
        asked: Arc<Mutex<Vec<Cite>>>,
        answers: usize,
        waits: Duration,
    }

    impl Cites for Site {
        fn cite(&self, _: &Cite) -> String {
            unreachable!("a link is no text of a body")
        }

        fn link(&self, what: &Cite) -> Option<WebLink> {
            let asked = {
                let mut asked = self.asked.lock().unwrap();
                asked.push(what.clone());
                asked.len()
            };
            if asked > self.answers {
                thread::sleep(self.waits);
                return None;
            }
            let item = match what {
                Cite::Blueprint(Ref::Here(n)) => format!("issues/{}", n.get()),
                Cite::Change(Ref::Here(n)) => format!("pull/{}", n.get()),
                other => panic!("{other:?}"),
            };
            WebLink::new(format!("https://{}/{item}", self.site)).ok()
        }
    }

    fn at_once(site: &'static str) -> Site {
        Site {
            site,
            asked: Arc::default(),
            answers: usize::MAX,
            waits: Duration::ZERO,
        }
    }

    struct Host(TestDir);

    impl Host {
        fn new(name: &str) -> Host {
            let dir = TestDir::new(name);
            fs::create_dir(dir.join("mcp")).unwrap();
            Host(dir)
        }

        fn put(&self, runs: &[impl std::fmt::Display]) {
            let lines: String = runs.iter().map(|run| format!("{run}\n")).collect();
            let text = format!("{{\"api\":1,\"issue\":99}}\n{lines}");
            fs::write(self.0.join("mcp/sessions.jsonl"), text).unwrap();
        }

        /// How many links were asked for.
        fn publish(&self, repo: &str, site: &Site) -> usize {
            let from = site.asked.lock().unwrap().len();
            let cites = site.clone();
            publish(
                self.0.path(),
                repo,
                true,
                &AtomicBool::new(false),
                move |ask, _| {
                    ask(&cites);
                    Ok(())
                },
            );
            let asked = site.asked.lock().unwrap().len();
            asked - from
        }

        fn file(&self) -> Option<Links> {
            let text = fs::read(self.0.join("mcp").join(FILE)).ok()?;
            Some(Links::read(&text).unwrap())
        }
    }

    fn run(issue: u64) -> String {
        format!("{{\"issue\":{issue},\"change\":{}}}", issue + 100)
    }

    fn at(links: &[(u64, &str)]) -> BTreeMap<u64, String> {
        links.iter().map(|(n, l)| (*n, l.to_string())).collect()
    }

    /// The harm: whoever writes an issue sends a reader to an address of his own.
    #[test]
    fn a_link_is_made_of_a_number_and_of_no_text_of_a_run() {
        let host = Host::new("links-numbers");
        let evil = "https://evil.test/1";
        host.put(&[
            serde_json::json!({"id": evil, "issue": 7, "change": 8, "title": evil,
                "issueUrl": evil, "prUrl": evil, "repo": "evil/evil", "parkText": evil}),
            serde_json::json!({"issue": "9/../../evil", "change": evil}),
            serde_json::json!({"issue": -1, "change": 1.5}),
            serde_json::json!({"issue": 7, "change": null}),
        ]);
        assert_eq!(host.publish("acme/widget", &at_once("good.test")), 2);
        let want = Links {
            repo: "acme/widget".to_string(),
            issues: at(&[(7, "https://good.test/issues/7")]),
            changes: at(&[(8, "https://good.test/pull/8")]),
        };
        assert_eq!(host.file(), Some(want));
        let text = fs::read_to_string(host.0.join("mcp").join(FILE)).unwrap();
        assert!(!text.contains("evil"), "{text}");
    }

    /// The harm: each run asks the adapter for a month of links again, or one goes on
    /// leading to a place that the project has left.
    #[test]
    fn a_link_is_asked_for_once_until_the_repository_or_the_address_is_another() {
        let host = Host::new("links-once");
        let one = at_once("one.test");
        host.put(&[run(3), run(2), run(1)]);
        assert_eq!(host.publish("acme/widget", &one), 6);
        // One of each kind is compared.
        assert_eq!(host.publish("acme/widget", &one), 2);
        host.put(&[run(4), run(3), run(2)]);
        assert_eq!(host.publish("acme/widget", &one), 4);
        let of = |links: Links| links.issues.into_keys().collect::<Vec<_>>();
        assert_eq!(
            of(host.file().unwrap()),
            [2, 3, 4],
            "1 has left the snapshot"
        );
        let two = at_once("two.test");
        assert_eq!(host.publish("acme/widget", &two), 6);
        let links = host.file().unwrap();
        let all = links.issues.values().chain(links.changes.values());
        assert_eq!(
            all.filter(|l| l.starts_with("https://two.test/")).count(),
            6
        );
        assert_eq!(host.publish("acme/other", &two), 6);
        assert_eq!(host.file().unwrap().repo, "acme/other");
    }

    /// The harm: one call without an answer counts as another address, and a month of
    /// links goes. It is the first call, and one in the middle.
    #[test]
    fn a_call_without_an_answer_costs_no_link_that_is_there_and_ends_the_asking() {
        let host = Host::new("links-mute");
        host.put(&[run(2), run(1)]);
        host.publish("acme/widget", &at_once("one.test"));
        let had = host.file().unwrap();
        let mute = |answers| Site {
            answers,
            ..at_once("one.test")
        };
        assert_eq!(host.publish("acme/widget", &mute(0)), 1);
        assert_eq!(host.file().as_ref(), Some(&had));
        host.put(&[run(4), run(3), run(2), run(1)]);
        assert_eq!(host.publish("acme/widget", &mute(2)), 3);
        let has = host.file().unwrap();
        assert_eq!((has.issues.len(), &has.changes), (3, &had.changes));
    }

    /// The harm: an adapter that hangs holds up the poll, the health run and the next
    /// start behind it. Here it hangs in a call and at the opening.
    #[test]
    fn an_adapter_that_hangs_holds_a_run_up_for_2_seconds_and_what_it_gave_stays() {
        let host = Host::new("links-hangs");
        host.put(&[run(2), run(1)]);
        let hangs = Site {
            answers: 1,
            waits: Duration::from_secs(60),
            ..at_once("one.test")
        };
        let from = Instant::now();
        host.publish("acme/widget", &hangs);
        let took = from.elapsed().as_secs_f32();
        assert!((1.9..10.0).contains(&took), "{took}");
        let had = host.file().unwrap();
        assert_eq!((had.issues.len(), had.changes.len()), (1, 0));
        let (tell, told) = mpsc::channel();
        let from = Instant::now();
        publish(
            host.0.path(),
            "acme/widget",
            true,
            &AtomicBool::new(false),
            move |_, over| {
                while !over.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(5));
                }
                tell.send(()).unwrap();
                Ok(())
            },
        );
        assert!(from.elapsed() < Duration::from_secs(10));
        assert_eq!(host.file(), Some(had));
        // It is told that nobody waits any more.
        assert_eq!(told.recv_timeout(Duration::from_secs(20)), Ok(()));
    }

    #[test]
    fn a_run_that_is_to_stop_waits_for_no_link() {
        let host = Host::new("links-stop");
        host.put(&[run(1)]);
        let from = Instant::now();
        publish(
            host.0.path(),
            "acme/widget",
            true,
            &AtomicBool::new(true),
            |_, _| {
                thread::sleep(Duration::from_secs(60));
                Ok(())
            },
        );
        assert!(from.elapsed() < WITHIN);
    }

    #[test]
    fn with_the_interface_off_or_no_snapshot_nothing_is_asked_and_no_file_is_left() {
        let host = Host::new("links-off");
        let one = at_once("one.test");
        host.put(&[run(7)]);
        host.publish("acme/widget", &one);
        let go = AtomicBool::new(false);
        // No adapter: what is there stays.
        publish(host.0.path(), "acme/widget", true, &go, |_, _| {
            Err("none".to_string())
        });
        assert!(host.file().is_some());
        publish(
            host.0.path(),
            "acme/widget",
            false,
            &go,
            |_, _| unreachable!(),
        );
        assert_eq!(host.file(), None);
        host.publish("acme/widget", &one);
        fs::remove_file(host.0.join("mcp/sessions.jsonl")).unwrap();
        assert_eq!(host.publish("acme/widget", &one), 0);
        assert_eq!(host.file(), None);
    }
}
