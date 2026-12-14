//! The gate of a cycle start (docs/specs/2026-11-25-plugins-operator-floating.md,
//! part 1.2; decisions 30 and 32): before a cycle of a gated plugin starts,
//! the poll asks the door once, and no answer in any way starts nothing.
//!
//! A plugin is gated when its manifest at its pinned commit holds a hook at
//! the point `hook:before:cycle.started` — the point the plugin asks for by
//! its whole word. The poll reads each pinned manifest from the plugin's own
//! `repo.git` at its pinned commit, asks the door of the start on that
//! plugin's behalf, and applies what came back: an allow lets the start
//! through, a refusal drops it as the plugin's answer refused it, and every
//! way of no answer — a door that is down, stopped, silent, full, trapped,
//! failed, or answered nonsense — drops the start and books the issue for
//! the kept hold. The gate asks once per issue and plugin per tick; the next
//! tick asks again, and the kept book of the hold dedups what it names.
//!
//! With the plugins switch off the step reads no manifest and connects the
//! door no once: every start proceeds as it did before the gate.

use std::collections::HashMap;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use serde_json::json;

use tehas_core::features;
use tehas_core::hold::{Held as ReportHeld, HELD_GATE};
use tehas_core::plugin::channel::{serve, ErrorName, Reply};
use tehas_core::plugin::door::{self, Ask, Grant, GRANTS_MAX, NAME_MAX};
use tehas_core::plugin::exec::{self, Cmd, Done, Exec, Git};
use tehas_core::plugin::fetch;
use tehas_core::plugin::gate::{self, Gated, NoAnswer};
use tehas_core::plugin::manifest::{self, Manifest};
use tehas_core::plugin::{pins_of, Pin, MAX_DEFAULT};

use crate::decide::Decision;
use crate::settings::Settings;

/// The environment that names the pinned plugins.
pub const PLUGINS_VAR: &str = "TEHAS_PLUGINS";

/// The run's time when the manifest names none, in seconds, as the
/// operator's own default.
const TIMEOUT_SECONDS: u64 = 60;

/// The asker's patience past the run's own time: an answer that comes after
/// it reads as `Late`, which is no answer.
const PATIENCE_MS: u64 = 2_000;

/// The most bytes of one component read for a gate ask.
const COMPONENT_MAX: usize = 16 << 20;

/// A start the gate holds: the action it stood on, the issue, the plugin
/// whose answer is wanted, and the text the held book carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GateHold {
    /// The index of the start's action in the decision.
    pub action: usize,
    pub issue: u64,
    pub plugin: String,
    pub text: String,
}

/// What the gate step decided of the decision's starts this tick.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GateStep {
    /// The indices of the starts the gate lets through. A start the gate
    /// never saw (no gated plugin at all) stands here too.
    pub proceed: Vec<usize>,
    /// The starts held for want of an answer, in the order first held.
    pub held: Vec<GateHold>,
    /// The starts the plugin's own answer refused: the action's index and
    /// the text of the refusal.
    pub refused: Vec<(usize, String)>,
    /// The issues whose start went because the person's lift stood for it:
    /// the kept book spends each lift once it has carried a start.
    pub spent: Vec<u64>,
}

impl GateStep {
    /// Whether the poll applies the action at `i`: every action but a start
    /// the gate held or refused.
    pub fn keeps(&self, action: usize) -> bool {
        !self.held.iter().any(|h| h.action == action)
            && !self.refused.iter().any(|(i, _)| *i == action)
    }
}

/// The gate of the decision's starts, read as the host's environment gives
/// it: the switch, the pins and the door's socket. The poll calls this one
/// before it applies any start.
pub fn poll_the_gate(home: &Path, settings: &Settings, d: &Decision, now: i64) -> GateStep {
    let get = |k: &str| std::env::var(k).unwrap_or_default();
    let mut host = exec::Host;
    poll_the_gate_with(home, settings, d, now, &get, &mut host)
}

/// [`poll_the_gate`] with its two host seams given: `get` reads the host's
/// environment and `x` runs the reads of the pinned commits, so a law can
/// answer for the host and for git without the world.
pub fn poll_the_gate_with(
    home: &Path,
    _settings: &Settings,
    d: &Decision,
    now: i64,
    get: &dyn Fn(&str) -> String,
    x: &mut dyn Exec,
) -> GateStep {
    // Only the starts the poll would apply are the gate's at all.
    let starts: Vec<(usize, u64)> = d
        .actions
        .iter()
        .enumerate()
        .filter(|(i, _)| d.may_apply(*i))
        .filter_map(|(i, a)| a.is_start().then(|| a.issue()).flatten().map(|n| (i, n)))
        .collect();
    if starts.is_empty() {
        return GateStep::default();
    }
    // The switch: off, nothing of the gate is read at all and no start is
    // the gate's.
    if features::needs("plugins", "the gate of a cycle start", get).is_err() {
        return GateStep {
            proceed: starts.iter().map(|(i, _)| *i).collect(),
            held: Vec::new(),
            refused: Vec::new(),
            spent: Vec::new(),
        };
    }
    // The plugins pinned for this instance. Pins nothing sane names gate
    // nothing.
    let pins = pins_of(&get(PLUGINS_VAR), MAX_DEFAULT).unwrap_or_default();
    let mut gated: Vec<(Pin, Option<Manifest>)> = Vec::new();
    for pin in pins {
        let m = pinned_manifest(home, x, &pin);
        if let Ok(m) = &m {
            if manifest::cycle_started_hooks(m).is_empty() {
                continue;
            }
        }
        // An unreadable manifest is no answer of its own: the poll cannot
        // know whether it holds the hook, so the plugin stands gated blind
        // and the ask below answers for it with no answer, never an allow.
        gated.push((pin, m.ok()));
    }
    if gated.is_empty() {
        return GateStep {
            proceed: starts.iter().map(|(i, _)| *i).collect(),
            held: Vec::new(),
            refused: Vec::new(),
            spent: Vec::new(),
        };
    }
    let sock = PathBuf::from(get(features::ADAPTER_SOCK_VAR));
    // The person's lifts that stand in the kept book, read once for the
    // tick: a lifted issue goes by without the door being asked at all,
    // which is how the lift always works, with the operator down or not.
    // A lift is honoured only once its spend stands in the book: a start
    // carried by a lift alone stands on nothing else, so a spend the book
    // could not record honours no lift — its start falls through to the
    // door as if never lifted, and the lift is left standing for a later
    // tick whose book can be written.
    let entries = gate::read_book_file(home).1;
    let lifted: Vec<u64> = entries
        .iter()
        .filter(|e| e.lifted)
        .map(|e| e.issue)
        .collect();
    let start_issues: Vec<u64> = starts.iter().map(|(_, n)| *n).collect();
    let lift_of_starts: Vec<u64> = lifted
        .into_iter()
        .filter(|n| start_issues.contains(n))
        .collect();
    let honoured: Vec<u64> = if lift_of_starts.is_empty() {
        Vec::new()
    } else {
        let mut entries = entries.clone();
        for issue in &lift_of_starts {
            gate::spend_lifted(&mut entries, *issue);
        }
        if gate::write_book(home, &entries).is_ok() {
            lift_of_starts
        } else {
            Vec::new()
        }
    };
    // One ask per issue and plugin per tick: the same issue asked twice by
    // two starts of one tick is asked once.
    let mut asked: HashMap<(String, u64), Gated> = HashMap::new();
    let mut step = GateStep::default();
    for (i, issue) in &starts {
        if honoured.contains(issue) {
            step.proceed.push(*i);
            step.spent.push(*issue);
            continue;
        }
        let mut held: Option<(String, String)> = None;
        let mut refused: Option<String> = None;
        for (pin, m) in &gated {
            // A manifest the poll cannot read is no answer: the plugin is
            // gated blind, held for want of the answer it cannot give, and
            // the door is asked nothing of it.
            let gate = match m {
                None => Gated::Unavailable(NoAnswer::Failed),
                Some(m) => {
                    let key = (pin.name.clone(), *issue);
                    match asked.get(&key) {
                        Some(g) => g.clone(),
                        None => {
                            let g = ask_the_door(home, &sock, x, pin, m, *issue, now);
                            asked.insert(key, g.clone());
                            g
                        }
                    }
                }
            };
            match gate {
                Gated::Allow => {}
                Gated::Refused(why) => {
                    if refused.is_none() {
                        refused = Gated::Refused(why).text(&pin.name);
                    }
                }
                Gated::Unavailable(no) => {
                    // No answer holds harder than a refusal: the health
                    // step names the issue for want of the door.
                    if held.is_none() {
                        held = Gated::Unavailable(no)
                            .text(&pin.name)
                            .map(|text| (pin.name.clone(), text));
                    }
                }
            }
        }
        if let Some((plugin, text)) = held {
            step.held.push(GateHold {
                action: *i,
                issue: *issue,
                plugin,
                text,
            });
        } else if let Some(text) = refused {
            step.refused.push((*i, text));
        } else {
            step.proceed.push(*i);
        }
    }
    step
}

/// The plugin's manifest at its pinned commit, read from its own `repo.git`.
/// Err: the plugin is not there, not readable, or not a manifest. An
/// unreadable manifest is no answer of its own, so the caller gates the
/// plugin blind rather than reading it as one that holds no hook.
fn pinned_manifest(home: &Path, x: &mut dyn Exec, pin: &Pin) -> Result<Manifest, ()> {
    let bytes = blob(home, x, pin, fetch::MANIFEST, manifest::BYTES_MAX).ok_or(())?;
    manifest::read(&bytes, &pin.name).map_err(|_| ())
}

/// One file of the pinned commit, at most `max` bytes. None: the commit
/// holds no such file, or git could not read it.
fn blob(home: &Path, x: &mut dyn Exec, pin: &Pin, path: &str, max: usize) -> Option<Vec<u8>> {
    let repo = home.join("plugins").join(&pin.name).join("repo.git");
    let spec = format!("{}:{}", pin.commit, path);
    let cmd = Cmd::git(
        Git::Local,
        fetch::git(&repo.display().to_string(), &["cat-file", "blob", &spec]),
    );
    let Done { ok, out, .. } = x.run(&cmd);
    if !ok || out.is_empty() || out.len() > max {
        return None;
    }
    Some(out)
}

/// The one ask of the door for one issue on one gated plugin: the plugin's
/// component read at its pinned commit, its run asked with the manifest's
/// grants and time, and its channel served the refusal of every call — the
/// gate run answers from its own code. Whatever the ask ends as, it ends as
/// a gate: only an answer that came back and says `allow` allows.
fn ask_the_door(
    home: &Path,
    sock: &Path,
    x: &mut dyn Exec,
    pin: &Pin,
    m: &Manifest,
    issue: u64,
    now: i64,
) -> Gated {
    if sock.as_os_str().is_empty() {
        return Gated::Unavailable(NoAnswer::Down);
    }
    // The gate run is the plugin's own code: without its driver, or its
    // component at the pinned commit, the plugin cannot answer, which is
    // no answer.
    let component = match m
        .driver
        .as_deref()
        .and_then(|d| blob(home, x, pin, d, COMPONENT_MAX))
    {
        Some(c) => c,
        None => return Gated::Unavailable(NoAnswer::Failed),
    };
    let mut stream = match door::connect(&door::door_sock_path(sock)) {
        Ok(s) => s,
        Err(stopped) => return door::gate_of(Err(&stopped)),
    };
    let timeout_ms = m.timeout.unwrap_or(TIMEOUT_SECONDS).saturating_mul(1000);
    // One end is gifted to the door for its calls; the poll serves the
    // other, and keeps one more handle of its own to end the server with.
    let (gifted, serving) = match UnixStream::pair() {
        Ok(p) => p,
        Err(_) => return Gated::Unavailable(NoAnswer::Crashed),
    };
    let end = match serving.try_clone() {
        Ok(h) => h,
        Err(_) => return Gated::Unavailable(NoAnswer::Crashed),
    };
    // The run's channel is served from here: the gate answers its calls
    // from its own code, and the poll carries no views of the issue.
    let served = thread::spawn(move || {
        let mut serving = serving;
        let _ = serve(&mut serving, |_| {
            Reply::Failure(
                ErrorName::Unavailable,
                "the gate answers no calls".to_string(),
            )
        });
    });
    let ctx = json!({"trigger": "gate", "item": {"number": issue}}).to_string();
    let mut a = Ask::new(
        pin.name.clone(),
        wire_grants(&m.asks),
        timeout_ms,
        ctx,
        component,
    );
    a.key = (now.unsigned_abs() << 8) ^ issue;
    a.id = 1;
    let limit = Duration::from_millis(timeout_ms.saturating_add(PATIENCE_MS));
    let answer = door::ask(&mut stream, &a, &gifted, limit);
    drop(gifted);
    let gated = door::gate_of(answer.as_ref().map(|b| b.as_slice()));
    // The ask is over: the channel ends with it, however quiet the door
    // was, and its server ends with the channel.
    let _ = end.shutdown(Shutdown::Both);
    let _ = served.join();
    gated
}

/// The manifest's ask words the wire can carry: the closed grants of the
/// plain words, the token budget and the feed, each as the operator's own
/// mapper reads them. A word that gives a run nothing to reach — a view, a
/// hook, a skill — rides as nothing, and `live:` is left out: its name
/// belongs to a closed list the poll cannot name.
fn wire_grants(asks: &[String]) -> Vec<Grant> {
    let mut out: Vec<Grant> = Vec::new();
    for word in asks {
        if out.len() >= GRANTS_MAX {
            break;
        }
        let g = match word.as_str() {
            "product" => Some(Grant::Product),
            "history" => Some(Grant::History),
            "keep" => Some(Grant::Keep),
            "files" => Some(Grant::Files { issues: 1 }),
            _ => match word.split_once(':') {
                Some(("model", tokens))
                    if !tokens.is_empty() && tokens.bytes().all(|b| b.is_ascii_digit()) =>
                {
                    tokens
                        .parse::<u32>()
                        .ok()
                        .map(|tokens| Grant::Model { tokens })
                }
                Some(("feed", name)) if !name.is_empty() && name.chars().count() <= NAME_MAX => {
                    Some(Grant::Feed(name.to_string()))
                }
                _ => None,
            },
        };
        // A grant the wire cannot carry is no grant at all.
        if let Some(g) = g {
            if Grant::from_word(g.to_word()).is_some() {
                out.push(g);
            }
        }
    }
    out
}

/// The `clear` a gate hold gives its issue: the person's lift word, which
/// takes the issue out of the kept book (commit D's `tehas phase lift`).
pub fn clear(issue: u64) -> String {
    format!("`tehas phase lift {issue}`")
}

/// Write the gate's holds into the report's held book, beside the parked
/// holds: the same `held[]` the status and the health page read, each with
/// the gate's why and the person's lift word as its clear. A held issue
/// already in the book stands where it stands.
pub fn book_report(d: &mut Decision, step: &GateStep) {
    let Some(report) = d.report.as_mut() else {
        return;
    };
    for h in &step.held {
        if report
            .held
            .iter()
            .any(|e| e.issue == h.issue && e.why == HELD_GATE)
        {
            continue;
        }
        report.held.push(ReportHeld {
            issue: h.issue,
            why: HELD_GATE,
            text: h.text.clone(),
            clear: clear(h.issue),
        });
    }
}

/// Book the gate's holds in the kept book beside the gate code: the poll
/// keeps what it holds for want of an answer, once, in the order first
/// held, and the health step reads them from there. A tick that holds the
/// issue again books nothing new.
pub fn keep(home: &Path, step: &GateStep) {
    let (mut held, mut entries) = gate::read_book_file(home);
    for issue in &step.spent {
        gate::spend_lifted(&mut entries, *issue);
    }
    for h in &step.held {
        gate::keep(&mut held, &mut entries, h.issue, &h.plugin, &h.text);
    }
    let _ = gate::write_book(home, &entries);
}

/// The words the gate says of its own step, for the poll's log.
pub fn said(step: &GateStep) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for h in &step.held {
        lines.push(format!("held: {}", h.text));
    }
    for (_, text) in &step.refused {
        lines.push(format!("refused: {text}"));
    }
    lines
}
