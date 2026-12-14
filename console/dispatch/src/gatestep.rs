//! The gate of a cycle start (docs/specs/2026-11-25-plugins-operator-floating.md,
//! part 1.2; decisions 30 and 32): before a cycle of a gated plugin starts,
//! the poll asks the door once, and no answer in any way starts nothing.
//!
//! A plugin is gated when its manifest at its pinned commit holds a hook at
//! the point `hook:before:cycle.started` — the point the plugin asks for by
//! its whole word — and the instance serves it: a plugin the host keeps off
//! on `TEHAS_PLUGINS_OFF`, or one whose `enablement.json` is no record of
//! enabled, serves nothing, so its hook code runs nowhere and the gate asks
//! nothing of it. What the poll cannot read of the pinned commit gates
//! nothing blind either. The poll reads each gated manifest from the
//! plugin's own `repo.git` at its pinned commit, asks the door of the start
//! on that plugin's behalf with the hook's own component, and applies what
//! came back: an allow lets the start through, a refusal drops it as the
//! plugin's answer refused it, and every way of no answer — a door that is
//! down, stopped, silent, full, trapped, failed, or answered nonsense —
//! drops the start and books the issue for the kept hold. The gate asks
//! once per issue and plugin per tick; the next tick asks again, and the
//! kept book of the hold dedups what it names. The asks run one after
//! another within one bound of the poll's own: past it, an ask that did not
//! run ends as the no answer it would have become, holding, never letting
//! the start through. The pins and the off list are read as the plugins'
//! own load reads them, with the instance's own bound on their number; a
//! value the poll cannot read holds every start rather than reading as
//! nothing gated or nothing kept.
//!
//! With the plugins switch off the step reads no manifest and connects the
//! door no once: every start proceeds as it did before the gate.

use std::collections::HashMap;
use std::fs;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;

use tehas_core::features;
use tehas_core::hold::{Held as ReportHeld, HELD_GATE};
use tehas_core::plugin::channel::{serve, ErrorName, Reply};
use tehas_core::plugin::door::{self, Ask, Grant, GRANTS_MAX, NAME_MAX};
use tehas_core::plugin::exec::{self, Cmd, Done, Exec, Git};
use tehas_core::plugin::fetch;
use tehas_core::plugin::gate::{self, Gated, NoAnswer};
use tehas_core::plugin::manifest::{self, Manifest};
use tehas_core::plugin::{enablement, off_list, pins_of, Pin, MAX_DEFAULT};

use crate::decide::Decision;
use crate::settings::Settings;

/// The environment that names the pinned plugins.
pub const PLUGINS_VAR: &str = "TEHAS_PLUGINS";

/// The environment that names the plugins the host keeps off, the same one
/// the plugins' load reads.
pub const PLUGINS_OFF_VAR: &str = "TEHAS_PLUGINS_OFF";

/// The run's time when the manifest names none, in seconds, as the
/// operator's own default.
const TIMEOUT_SECONDS: u64 = 60;

/// The asker's patience past the run's own time: an answer that comes after
/// it reads as `Late`, which is no answer.
const PATIENCE_MS: u64 = 2_000;

/// The whole poll's own bound, in seconds: the asks run one after another,
/// and a poll whose every ask met its full patience must still end well
/// inside the poll's own hour. Past the bound the asks that did not run
/// stand held, which is no answer, never a start.
const POLL_BUDGET: Duration = Duration::from_secs(1_500);

/// The least time an ask may be given before the poll's bound stands in
/// its way: an ask with less to live in than this does not start at all.
const MIN_ASK: Duration = Duration::from_secs(1);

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

/// Every start the poll would apply, held for want of a setting the poll
/// cannot read: an unreadable pins value or off list is no answer that
/// nothing stands gated or kept, so each start stands held, named for the
/// setting that could not be read, until it can be.
fn held_all(starts: &[(usize, u64)], what: &str, plugin: &str, why: &str) -> GateStep {
    GateStep {
        proceed: Vec::new(),
        held: starts
            .iter()
            .map(|(i, issue)| GateHold {
                action: *i,
                issue: *issue,
                plugin: plugin.to_string(),
                text: format!("the gate cannot read {what}: {why}"),
            })
            .collect(),
        refused: Vec::new(),
        spent: Vec::new(),
    }
}

/// The gate of the decision's starts, read as the host's environment gives
/// it: the switch, the pins and the door's socket. The poll calls this one
/// before it applies any start.
pub fn poll_the_gate(home: &Path, settings: &Settings, d: &Decision, now: i64) -> GateStep {
    let begun = Instant::now();
    let get = |k: &str| std::env::var(k).unwrap_or_default();
    let mut host = exec::Host;
    poll_the_gate_with(home, settings, d, now, &get, &mut host, &|| begun.elapsed())
}

/// [`poll_the_gate`] with its three host seams given: `get` reads the host's
/// environment, `x` runs the reads of the pinned commits, and `clock` says
/// how long this poll has been asking, so a law can answer for the host,
/// for git and for the poll's own bound without the world.
pub fn poll_the_gate_with(
    home: &Path,
    _settings: &Settings,
    d: &Decision,
    now: i64,
    get: &dyn Fn(&str) -> String,
    x: &mut dyn Exec,
    clock: &dyn Fn() -> Duration,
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
    // The plugins pinned for this instance, with the bound the instance
    // itself names, read the way the plugins' own load reads it. Pins
    // nothing sane names gate nothing; pins the poll cannot read are no
    // pins of none either: a value that will not parse is not an answer
    // that nothing stands gated, so every start the poll would apply
    // stands held until the pins can be read again.
    let max = get("TEHAS_PLUGINS_MAX").parse().unwrap_or(MAX_DEFAULT);
    let pins = match pins_of(&get(PLUGINS_VAR), max) {
        Ok(pins) => pins,
        Err(why) => {
            return held_all(
                &starts,
                &format!("the pins of {PLUGINS_VAR}"),
                PLUGINS_VAR,
                &why,
            )
        }
    };
    // The host's own off list: a plugin named on it is kept, its hook
    // asked nothing of the door and its code sent nowhere. And here too an
    // unreadable value is no answer that nothing stands off: what the poll
    // cannot read as kept is kept by holding every start, never by sending
    // code the host may well have kept.
    let off = match off_list(&get(PLUGINS_OFF_VAR)) {
        Ok(names) => names,
        Err(why) => {
            return held_all(
                &starts,
                &format!("the off list of {PLUGINS_OFF_VAR}"),
                PLUGINS_OFF_VAR,
                &why,
            )
        }
    };
    let mut gated: Vec<(Pin, Manifest)> = Vec::new();
    for pin in pins {
        if off.iter().any(|name| name == &pin.name) {
            continue;
        }
        // Only a plugin the instance serves stands gated: no enablement
        // record, none readable, and a record of off each serve nothing,
        // so their hook code runs nowhere and the gate holds no start for
        // the want of an answer it would never ask.
        let record =
            fs::read_to_string(home.join("plugins").join(&pin.name).join("enablement.json")).ok();
        if !enablement::serves(record) {
            continue;
        }
        let Ok(m) = pinned_manifest(home, x, &pin) else {
            // The commit is not there, or holds no readable manifest: the
            // poll cannot know whether it names the hook, and a plugin it
            // cannot read gates nothing blind — it starts as if it were
            // not the gate's.
            continue;
        };
        if manifest::cycle_started_hooks(&m).is_empty() {
            continue;
        }
        gated.push((pin, m));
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
            let key = (pin.name.clone(), *issue);
            let gate = match asked.get(&key) {
                Some(g) => g.clone(),
                None => {
                    // The asks run one after another within the poll's own
                    // bound: past it, the ask that does not run ends as
                    // the no answer it would have become, holding the
                    // start, never letting it through.
                    let left = POLL_BUDGET.saturating_sub(clock());
                    let g = if left < MIN_ASK {
                        Gated::Unavailable(NoAnswer::Late)
                    } else {
                        ask_the_door(home, &sock, x, pin, m, *issue, now, left)
                    };
                    asked.insert(key, g.clone());
                    g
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
/// Err: the plugin is not there, not readable, or not a manifest. What the
/// poll cannot read gates nothing blind: the caller leaves such a plugin
/// ungated rather than holding a start for the want of a manifest it
/// cannot read.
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
/// hook component read at the entry its hook at the point names, at the
/// pinned commit, its run asked with the manifest's grants and time and
/// bounded by the time `left` the poll still has, and its channel served
/// the refusal of every call — the gate run answers from its own code.
/// Whatever the ask ends as, it ends as a gate: only an answer that came
/// back and says `allow` allows.
// The ask needs every word of one plugin's run and none of them is spare:
// the same shape the poll's own body keeps.
#[allow(clippy::too_many_arguments)]
fn ask_the_door(
    home: &Path,
    sock: &Path,
    x: &mut dyn Exec,
    pin: &Pin,
    m: &Manifest,
    issue: u64,
    now: i64,
    left: Duration,
) -> Gated {
    if sock.as_os_str().is_empty() {
        return Gated::Unavailable(NoAnswer::Down);
    }
    // The gate run is the plugin's own hook code: the component its hook
    // at the point names by its entry, read at the pinned commit. That is
    // the one file of the plugin the operator can compile and drive; the
    // manifest's driver names what the browser runs, not what the door can
    // run, and is never the ask's component. Without the entry's component
    // at the pinned commit the plugin cannot answer, which is no answer.
    let entry = match manifest::cycle_started_hooks(m).first() {
        Some(hook) => hook.entry.clone(),
        None => return Gated::Unavailable(NoAnswer::Failed),
    };
    let component = match blob(home, x, pin, &entry, COMPONENT_MAX) {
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
    // The ctx as the run's own schema reads it: the item's number is a
    // string there, as every issue number is on the wire — the door
    // reads this ctx whole before it runs a byte, and a number where the
    // schema says text is no ctx at all.
    let ctx = json!({"trigger": "gate", "item": {"number": issue.to_string()}}).to_string();
    let mut a = Ask::new(
        pin.name.clone(),
        wire_grants(&m.asks),
        timeout_ms,
        ctx,
        component,
    );
    a.key = (now.unsigned_abs() << 8) ^ issue;
    a.id = 1;
    // The ask's own time, and never more than the time the poll has left.
    let limit = Duration::from_millis(timeout_ms.saturating_add(PATIENCE_MS)).min(left);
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
