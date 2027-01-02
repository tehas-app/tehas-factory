//! The gate of a cycle start (docs/specs/2026-11-25-plugins-operator-floating.md,
//! part 1.2; decisions 30 and 32): before a cycle of a gated plugin starts,
//! the poll asks the door once, and no answer in any way starts nothing.
//!
//! A plugin is gated when its manifest at its pinned commit holds a hook at
//! the point `hook:before:cycle.started` — the point the plugin asks for by
//! its whole word — and the instance serves it: a plugin the host keeps off
//! on `TEHAS_PLUGINS_OFF`, or one whose `enablement.json` is no record of
//! enabled, serves nothing, so its hook code runs nowhere and the gate asks
//! nothing of it. An enabled pinned plugin the poll cannot read at its pin
//! holds its starts rather than passing them: no manifest the poll cannot
//! read, no ready `state.json` at the pin and no host grants for the pin is
//! ever an answer that nothing stands gated. The one exception is the pin
//! this host has not fetched yet — the window `tehas update` itself opens
//! by writing enablement before the fetch — and every way a plugin is
//! skipped writes a line to the poll's log. The window opens only when
//! two answers agree that nothing was fetched at the pin: the fetch's
//! own record is cleanly not there, or reads and is neither ready at
//! the pin's commit nor naming a manifest read there; and the
//! repository is cleanly not there, or answers clean and silent that it
//! holds neither the commit nor the kept ref that only a succeeded
//! fetch writes. The exit code of the check of the commit is no answer
//! by itself: a repository damaged past reading fails that selfsame
//! check the way a missing object does, and only its kept ref still
//! answers, without needing the object. A record that cannot be read or
//! parsed holds, as does any other answer, with its reason; a git that
//! was killed or could not start holds everything. The manifest is read
//! first: a plugin whose readable manifest names no hook at the point
//! is passed over with its line before its readiness is asked, while a plugin that
//! names the hook and is not ready holds. A lift that stands is honoured on
//! every path that holds, and spent where its start has claimed the issue. The poll reads each gated manifest from the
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

use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::ErrorKind;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::json;

use tehas_core::features;
use tehas_core::hold::{Held as ReportHeld, HELD_GATE};
use tehas_core::plugin::apart;
use tehas_core::plugin::cache;
use tehas_core::plugin::channel::{serve, ErrorName, Reply};
use tehas_core::plugin::door::{
    self, Ask, Code, Grant, ModuleBytes, GRANTS_MAX, MODULES_MAX, MODULE_BYTES_MAX, NAME_MAX,
};
use tehas_core::plugin::exec::{self, Cmd, Exec, Git};
use tehas_core::plugin::fetch;
use tehas_core::plugin::gate::{self, Gated, NoAnswer};
use tehas_core::plugin::manifest::{self, Manifest};
use tehas_core::plugin::state::{State, Word};
use tehas_core::plugin::supervise;
use tehas_core::plugin::{
    enablement, grants, grants_setting, off_list, pinned_of, Grants, Pin, MAX_DEFAULT,
};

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

/// The setting naming the door's component cap, read like the pins and
/// the off list: what the poll cannot read as a cap holds every start,
/// never sending an ask the door may refuse.
pub const COMPONENT_MAX_VAR: &str = "TEHAS_PLUGIN_COMPONENT_MAX";

/// The seconds one git read of the pinned commit waits before it is
/// killed. The reads are of a local repository and finish in moments;
/// the wait is the bound against a wedged one, in the fetch's own
/// shape — `timeout` with the wait before the command (msg 5382).
const READ_WAIT: &str = "30";

/// The longest one walk of a hook's code may take, its git reads among it.
/// Real hooks take milliseconds.
const WALK_WAIT: Duration = Duration::from_secs(60);

/// The bound on one host file of a plugin read by the gate. `state.json`
/// and `enablement.json` are written by the updater and are small; the
/// size is asked before the bytes, so a file grown past the bound by any
/// hand is refused without its bytes filling the poll's memory.
const HOST_FILE_MAX: u64 = 1 << 20;

/// A host file, read whole within its bound: `Ok(None)` when it is
/// cleanly not there, `Err` when it is there and unreadable, too big or
/// unread — never a default, never an unbounded read.
fn read_bounded(path: &Path) -> Result<Option<String>, String> {
    match fs::metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("it could not be read: {e}")),
        Ok(md) if md.len() > HOST_FILE_MAX => return Err("it is over its bound".to_string()),
        Ok(_) => {}
    }
    match fs::read_to_string(path) {
        Ok(text) if (text.len() as u64) <= HOST_FILE_MAX => Ok(Some(text)),
        Ok(_) => Err("it is over its bound".to_string()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("it could not be read: {e}")),
    }
}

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
    /// The issues whose start goes by because the person's lift stands for
    /// it: the start spends the lift once it has claimed the issue ([`spend`]).
    pub lifted: Vec<u64>,
    /// The words of every plugin the poll skipped, each naming the plugin
    /// and the reason: kept off, serving nothing, not yet fetched at its
    /// pin, or holding no hook at the point. Every skip writes a line here,
    /// and the poll's log carries them all.
    pub skipped: Vec<String>,
}

impl GateStep {
    /// Whether the poll applies the action at `i`: every action but a start
    /// the gate held or refused.
    pub fn keeps(&self, action: usize) -> bool {
        !self.held.iter().any(|h| h.action == action)
            && !self.refused.iter().any(|(i, _)| *i == action)
    }

    /// The issue whose retry `d` ended on, where the gate let no start of it through.
    pub fn stopped_retry(&self, d: &Decision) -> Option<u64> {
        let n = d.ends_on?;
        let mut starts = (d.actions.iter().enumerate())
            .filter(|(i, a)| d.may_apply(*i) && a.is_start() && a.issue() == Some(n))
            .peekable();
        starts.peek()?;
        (!starts.any(|(i, _)| self.keeps(i))).then_some(n)
    }

    /// This step with what the gate stopped in the `earlier` decisions of the same poll,
    /// first. Their actions are none of this decision's, so they stand at [`EARLIER`], and
    /// no start of this one goes by a lift that only an earlier one needed.
    pub fn behind(mut self, earlier: GateStep) -> GateStep {
        let held = (earlier.held.into_iter()).map(|h| GateHold {
            action: EARLIER,
            ..h
        });
        self.held = held.chain(self.held).collect();
        let refused = earlier.refused.into_iter().map(|(_, text)| (EARLIER, text));
        self.refused = refused.chain(self.refused).collect();
        for line in earlier.skipped {
            if !self.skipped.contains(&line) {
                self.skipped.push(line);
            }
        }
        self
    }
}

/// The index of an action of an earlier decision, which no action of this one has.
const EARLIER: usize = usize::MAX;

/// Every start the poll would apply, held for want of a setting the poll
/// cannot read: an unreadable pins value or off list is no answer that
/// nothing stands gated or kept, so each start stands held, named for the
/// setting that could not be read, until it can be. The person's lifts
/// that stand are honoured first, as they are on the asking path: a
/// lifted start goes by on its lift, and what no lift stands for keeps
/// holding. The skip lines the loop has already
/// earned ride along: a hold answers nothing of them, and a skip the poll
/// already made keeps its line in the poll's log.
fn held_all(
    starts: &[(usize, u64)],
    what: &str,
    plugin: &str,
    why: &str,
    skipped: Vec<String>,
    home: &Path,
    entries: &[gate::HeldEntry],
) -> GateStep {
    let start_issues: Vec<u64> = starts.iter().map(|(_, n)| *n).collect();
    let honoured = honour_lifts(home, entries, &lifted_standing(entries, &start_issues));
    GateStep {
        proceed: starts
            .iter()
            .filter(|(_, issue)| honoured.contains(issue))
            .map(|(i, _)| *i)
            .collect(),
        held: starts
            .iter()
            .filter(|(_, issue)| !honoured.contains(issue))
            .map(|(i, issue)| GateHold {
                action: *i,
                issue: *issue,
                plugin: plugin.to_string(),
                text: format!(
                    "the gate cannot read {what}: {}",
                    tehas_core::text::masked_seen(why)
                ),
            })
            .collect(),
        refused: Vec::new(),
        lifted: honoured,
        skipped,
    }
}

/// [`held_all`] for a plugin that cannot be asked: the hold names the command
/// that ends it for every issue, unless the why has it already: a lift is of
/// one alone. Another plugin can hold the starts after it.
fn held_plugin(
    starts: &[(usize, u64)],
    what: &str,
    plugin: &str,
    why: &str,
    skipped: Vec<String>,
    home: &Path,
    entries: &[gate::HeldEntry],
) -> GateStep {
    let off = format!("tehas plugin disable {plugin}");
    // A refusal can hold a text of the plugin or of git.
    let why = tehas_core::text::coded(&tehas_core::text::masked_seen(why));
    let why = if why.contains(&off) {
        why
    } else {
        format!("{why}; to end this hold for every issue, turn the plugin off: {off}")
    };
    held_all(starts, what, plugin, &why, skipped, home, entries)
}

/// The person's lifts that stand for these starts: the issues the kept
/// book marks lifted, among the starts of this tick, in the order the
/// book gives them.
fn lifted_standing(entries: &[gate::HeldEntry], start_issues: &[u64]) -> Vec<u64> {
    entries
        .iter()
        .filter(|e| e.lifted && start_issues.contains(&e.issue))
        .map(|e| e.issue)
        .collect()
}

/// Honour the standing lifts of these starts, where the kept book can be
/// written: it is written back as it stands, for a lift that cannot be
/// spent would carry every later start too. With a book that takes no
/// write no lift is honoured, and each stands on for a later tick. A path
/// that proceeds holds nothing and asks for no lift.
fn honour_lifts(home: &Path, entries: &[gate::HeldEntry], wanted: &[u64]) -> Vec<u64> {
    if wanted.is_empty() {
        return Vec::new();
    }
    if gate::write_book(home, entries).is_ok() {
        wanted.to_vec()
    } else {
        Vec::new()
    }
}

/// Spend the lift that carried the issue's start, in the book as it stands
/// now: a start that stops before its claim leaves the lift for the next poll.
pub fn spend(home: &Path, issue: u64) -> std::io::Result<()> {
    let mut entries = gate::read_book_file(home).1;
    if gate::spend_lifted(&mut entries, issue) {
        gate::write_book(home, &entries)?;
    }
    Ok(())
}

/// Whether a commit of the plugin was brought here before: its repository
/// and the record of an update both stand. What cannot be looked at counts
/// as there.
fn was_here(home: &Path, name: &str) -> bool {
    let at = home.join("plugins").join(name);
    ["repo.git", "state.json"].iter().all(|f| {
        !matches!(at.join(f).symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
    })
}

/// The window or the hold, for a pin whose manifest or readiness the poll
/// cannot read: the one exception is the pin this host has not fetched,
/// and [`commit_fetched`] opens it only when the fetch's own record and
/// the repository's checks all answer clean that nothing was fetched at
/// the pin — then the plugin is passed over with its line and nothing is
/// held. When an answer cannot be made at all, no window opens:
/// every start stands held with the why of the read and the answer's own
/// reason, the lifts that stand notwithstanding.
fn window_or_hold(
    home: &Path,
    x: &mut dyn Exec,
    starts: &[(usize, u64)],
    pin: &Pin,
    why: String,
    skipped: &mut Vec<String>,
    entries: &[gate::HeldEntry],
) -> Option<GateStep> {
    match commit_fetched(home, x, pin) {
        Ok(false) => {
            skipped.push(format!(
                "{}: its pinned commit is not fetched here",
                pin.name
            ));
            None
        }
        Ok(true) => Some(held_plugin(
            starts,
            &format!("plugin {}", pin.name),
            &pin.name,
            &why,
            std::mem::take(skipped),
            home,
            entries,
        )),
        Err(probe) => Some(held_plugin(
            starts,
            &format!("plugin {}", pin.name),
            &pin.name,
            &format!("{why}; {probe}"),
            std::mem::take(skipped),
            home,
            entries,
        )),
    }
}

/// The gate of the decision's starts, read as the host's environment gives
/// it: the switch, the pins and the door's socket. The poll calls this one
/// before it applies any start, and again for each decision that it takes without a retry
/// that the gate stopped. `begun` is when this poll asked first: its bound is one for all.
pub fn poll_the_gate(
    home: &Path,
    settings: &Settings,
    d: &Decision,
    now: i64,
    begun: Instant,
) -> GateStep {
    let get = |k: &str| std::env::var(k).unwrap_or_default();
    let mut host = exec::Host;
    let door = supervise::door_socket(
        Path::new(supervise::RECORDS),
        Path::new(supervise::VAR),
        Path::new(&settings.instance_dir),
    );
    let clock = || begun.elapsed();
    poll_the_gate_with(home, door.as_deref(), d, now, &get, &mut host, &clock)
}

/// [`poll_the_gate`] with its host seams given: `sock` is the door's socket,
/// none where the instance has no record, `get` reads the host's environment, `x` runs the reads of the pinned commits, and `clock` says
/// how long this poll has been asking, so a law can answer for the host,
/// for git and for the poll's own bound without the world.
pub fn poll_the_gate_with(
    home: &Path,
    sock: Option<&Path>,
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
            lifted: Vec::new(),
            skipped: Vec::new(),
        };
    }
    // The person's lifts that stand in the kept book, read once for the
    // tick: a lift is honoured on every path that holds a start — a path
    // that proceeds holds nothing, so no start goes by on a lift there.
    let entries = gate::read_book_file(home).1;
    // The plugins pinned for this instance, with the bound the instance
    // itself names, read the way the plugins' own load reads it. Pins
    // nothing sane names gate nothing; pins the poll cannot read are no
    // pins of none either: a value that will not parse is not an answer
    // that nothing stands gated, so every start the poll would apply
    // stands held until the pins can be read again.
    let max = get("TEHAS_PLUGINS_MAX").parse().unwrap_or(MAX_DEFAULT);
    let pinned = match pinned_of(get, max) {
        Ok(pinned) => pinned,
        Err(why) => {
            return held_all(
                &starts,
                &format!("the pins of {PLUGINS_VAR}"),
                PLUGINS_VAR,
                &why,
                Vec::new(),
                home,
                &entries,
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
                Vec::new(),
                home,
                &entries,
            )
        }
    };
    // The door's component cap, the one the door itself reads: an ask is
    // bounded, written and read, by the same number on both sides. A
    // value the poll cannot read as a cap is no answer that any ask
    // would do: every start stands held until it can be read again.
    let Some(component_max) = door::component_max_of(&get(COMPONENT_MAX_VAR)) else {
        return held_all(
            &starts,
            &format!("the cap of {COMPONENT_MAX_VAR}"),
            COMPONENT_MAX_VAR,
            "it names no component cap the door could carry",
            Vec::new(),
            home,
            &entries,
        );
    };
    let mut gated: Vec<(Pin, Manifest, Grants)> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    for p in pinned {
        // The tick's bound covers the reading of the pins too: past it
        // the poll reads no further and holds every start of the tick,
        // never letting one pass whose pins it did not finish reading.
        if clock() >= POLL_BUDGET {
            return held_all(
                &starts,
                "the bound of the poll's own tick",
                "",
                "the tick spent its bound while the gated plugins were read",
                skipped,
                home,
                &entries,
            );
        }
        let name = &p.entry.name;
        if off.iter().any(|n| n == name) {
            skipped.push(format!("{name}: kept off on {PLUGINS_OFF_VAR}"));
            continue;
        }
        // Only a plugin the instance serves stands gated: no enablement
        // record, none readable, and a record of off each serve nothing,
        // so their hook code runs nowhere and the gate holds no start for
        // the want of an answer it would never ask.
        let record = read_bounded(&home.join("plugins").join(name).join("enablement.json"))
            .ok()
            .flatten();
        if !enablement::serves(record) {
            skipped.push(format!("{name}: the instance serves it not"));
            continue;
        }
        // A version's tag can refuse it before anything of its commit is
        // fetched, for as long as nobody acts, so an unfetched commit is no
        // passing window there: a version whose plugin was here before may
        // have had a gate, and holds. One that never was is passed over.
        let shut = p.version().is_some() && was_here(home, name);
        let why = p.not_granted();
        let Some(pin) = p.pin else {
            if !shut {
                skipped.push(format!("{name}: {why}"));
                continue;
            }
            return held_plugin(
                &starts,
                &format!("plugin {name}"),
                name,
                &why,
                skipped,
                home,
                &entries,
            );
        };
        // The manifest is read first, from the plugin's own `repo.git`
        // at its pinned commit: a plugin the poll can read and whose own
        // words name no hook at the point gates nothing, and its
        // readiness is asked no further. What the poll cannot read is no
        // answer that nothing stands gated, except the one window.
        let m = match pinned_manifest(home, x, &pin) {
            Ok(m) => m,
            Err(why) => {
                if shut {
                    // The refusal says more than the read that failed.
                    let why = ready_at_pin(home, get, &pin).err().unwrap_or(why);
                    return held_plugin(
                        &starts,
                        &format!("plugin {}", pin.name),
                        &pin.name,
                        &why,
                        skipped,
                        home,
                        &entries,
                    );
                }
                if let Some(step) =
                    window_or_hold(home, x, &starts, &pin, why, &mut skipped, &entries)
                {
                    return step;
                }
                continue;
            }
        };
        if manifest::cycle_started_hooks(&m).is_empty() {
            skipped.push(format!("{}: no hook at the point", pin.name));
            continue;
        }
        // The host's own readiness at the pin, asked only of a plugin
        // that named its hook: the same two reads every other run of the
        // plugin's code requires, the state its fetch wrote, ready at
        // the pin's own commit, and the host's grants for that commit.
        // Neither is an answer that nothing stands gated, and no code
        // runs on the manifest's own asks when the host has granted
        // nothing: a plugin that named its gate and is not ready holds.
        let grants = match ready_at_pin(home, get, &pin) {
            Ok(grants) => grants,
            Err(why) => {
                if let Some(step) =
                    window_or_hold(home, x, &starts, &pin, why, &mut skipped, &entries)
                {
                    return step;
                }
                continue;
            }
        };
        // The door compiles components and runs the plugin's own
        // JavaScript: a gated hook is gateable when its entry is a
        // module the manifest itself lists under `wasm` (the one the
        // door compiles as a component, the same question vetting asks
        // of core), or ends `.js` (the manifest's own reading keeps
        // every hook entry a file under `dist/`). Any other entry gives
        // the plugin no way to answer its gate: that holds, with the
        // reason said, and never passes.
        if !gateable_entry(&m) {
            let entry = manifest::cycle_started_hooks(&m)[0].entry.clone();
            let why = if entry.ends_with(".wasm") {
                format!("{entry} is not a module the manifest lists under wasm")
            } else {
                format!("{entry} names neither a listed module nor JavaScript")
            };
            return held_plugin(
                &starts,
                &format!("the gate hook of plugin {}", pin.name),
                &pin.name,
                &why,
                skipped,
                home,
                &entries,
            );
        }
        gated.push((pin, m, grants));
    }
    if gated.is_empty() {
        return GateStep {
            proceed: starts.iter().map(|(i, _)| *i).collect(),
            held: Vec::new(),
            refused: Vec::new(),
            lifted: Vec::new(),
            skipped,
        };
    }
    // The operator's build as core reads the installed program, once
    // for the poll: the stamp of the record file and the fact the
    // records are pruned on. Read once, so every ask of one tick
    // stamps alike.
    let operator = cache::operator_stamp(home).unwrap_or_default();
    // A lifted issue goes by without the door being asked at all, which
    // is how the lift always works, with the operator down or not.
    let start_issues: Vec<u64> = starts.iter().map(|(_, n)| *n).collect();
    let honoured = honour_lifts(home, &entries, &lifted_standing(&entries, &start_issues));
    // One ask per issue and plugin per tick: the same issue asked twice by
    // two starts of one tick is asked once.
    let mut asked: HashMap<(String, u64), Gated> = HashMap::new();
    let walks = RefCell::new(HashMap::new());
    let mut step = GateStep {
        skipped,
        ..Default::default()
    };
    for (i, issue) in &starts {
        if honoured.contains(issue) {
            step.proceed.push(*i);
            step.lifted.push(*issue);
            continue;
        }
        let mut held: Option<(String, String)> = None;
        let mut refused: Option<String> = None;
        for (pin, m, grants) in &gated {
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
                        ask_the_door(
                            home,
                            sock,
                            x,
                            AskOf {
                                pin,
                                m,
                                grants,
                                issue: *issue,
                                now,
                                left,
                                clock,
                                component_max,
                                operator: &operator,
                                walks: &walks,
                            },
                        )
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
/// Err is why not, in words the hold names: a plugin the poll cannot read
/// at a pin this host has fetched holds its starts, never passes them.
fn pinned_manifest(home: &Path, x: &mut dyn Exec, pin: &Pin) -> Result<Manifest, String> {
    let bytes = blob(home, x, pin, fetch::MANIFEST, manifest::BYTES_MAX)
        .ok_or_else(|| "its pinned commit holds no manifest the poll can read".to_string())?;
    manifest::read(&bytes, &pin.name).map_err(|why| why.join("; "))
}

/// Whether the hook at the point names bytes the door can compile: its
/// entry is a module the manifest itself lists under `wasm` (which the
/// door compiles as a component, the one question owned by core's
/// [`manifest::gate_component`] and asked by vetting too), or it ends
/// `.js`, the JavaScript the door joins and runs. The manifest reader
/// asks nothing of an entry's kind, so the gate asks it here.
fn gateable_entry(m: &Manifest) -> bool {
    match manifest::cycle_started_hooks(m).first() {
        Some(hook) => hook.entry.ends_with(".js") || manifest::gate_component(m).is_some(),
        None => false,
    }
}

/// Whether this host has fetched the pin, read as two answers that must
/// agree, never as one: the record the fetch left of this pin, and the
/// repository's own clean words. The window the update itself opens by
/// writing enablement before its fetch (the only way an unreadable pin
/// is that window) stands only when both say nothing was fetched here.
///
/// The fetch's record: `state.json` is cleanly not there, or reads and
/// is no evidence of a fetch of this pin. Evidence is a record naming
/// the pin's own commit that is ready or carries a manifest hash: a
/// fetch that refused wrote its refusal at the new commit and read no
/// manifest, so it is no evidence and the window stays open while a
/// fetch keeps failing. A record that cannot be read or parsed holds.
///
/// The repository: `repo.git` is cleanly not there, or the check of the
/// commit answers clean, by its code and by its silence, that no such
/// object is there, and the check of the kept ref answers clean and
/// silent that that ref is not there either. The code alone is no
/// answer: a repository damaged past reading fails the check of the
/// commit exactly as a missing object does. The kept ref is written by
/// no fetch that did not succeed, and its check answers without needing
/// the object, so a fetched plugin whose objects cannot be read still
/// says it was fetched.
///
/// Any other answer — another code, words on a check that should be
/// silent, no code at all, git killed or unable to start, or any other
/// error of a path's own — is an answer failing, which opens no window:
/// the caller holds with the words it said. Every other failure of the
/// readiness or the manifest holds too.
fn commit_fetched(home: &Path, x: &mut dyn Exec, pin: &Pin) -> Result<bool, String> {
    // The fetch's own record of this pin, asked first: its readiness is
    // the word the fetch wrote when it ended, and neither a refusal at
    // the new commit nor a record of another commit says anything was
    // fetched here. A record that cannot be read or parsed is no answer.
    let state_path = home.join("plugins").join(&pin.name).join("state.json");
    match read_bounded(&state_path) {
        Err(e) => {
            return Err(format!("the record of the fetch could not be read: {e}"));
        }
        Ok(None) => {}
        Ok(Some(text)) => {
            let state = State::read(&text)
                .ok_or_else(|| "its state.json is no state: run tehas update".to_string())?;
            let evidence = state.commit == pin.commit
                && (state.state == Word::Ready || state.manifest_sha256.is_some());
            if evidence {
                return Ok(true);
            }
        }
    }
    // A plugin never fetched here has no repository at all: with the
    // record already read as no fetch, the clean reading that the path
    // is simply not there opens the window. Any other reading of the
    // path is an answer failing.
    let repo = home.join("plugins").join(&pin.name).join("repo.git");
    match fs::metadata(&repo) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(false),
        Err(e) => {
            return Err(format!(
                "the check of the pinned commit could not be made: {e}"
            ))
        }
        Ok(_) => {}
    }
    // A clean absence is the code and the silence: a damaged repository
    // of a fetched plugin can fail this check with the code of a missing
    // object, with words or without. Words on a silent answer, another
    // code, or no code at all is the check going blind, which opens no
    // window.
    // Under `timeout` like every other gate git: a repository wedged on
    // a lock answers in silence forever otherwise, and this check sits
    // on the path of every gated start.
    let cmd = git_read(
        &repo.display().to_string(),
        &["cat-file", "-e", &pin.commit],
    );
    let done = x.run(&cmd);
    if done.exit == Some(0) {
        return Ok(true);
    }
    if done.exit != Some(1) || !done.silent() {
        return Err(format!(
            "the check of the pinned commit could not be made: {} (exit {:?})",
            done.told(),
            done.exit
        ));
    }
    // The kept ref of a fetch that succeeded: only such a fetch writes
    // it, and its check answers it without needing the object, so it
    // reads even when the objects themselves cannot. With the ref
    // standing the pin was fetched, however clean the check of the
    // commit was about the object.
    let cmd = git_read(
        &repo.display().to_string(),
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &fetch::keep_ref(&pin.commit),
        ],
    );
    let done = x.run(&cmd);
    if done.exit == Some(0) {
        return Ok(true);
    }
    if done.exit != Some(1) || !done.silent() {
        return Err(format!(
            "the check of the kept ref could not be made: {} (exit {:?})",
            done.told(),
            done.exit
        ));
    }
    Ok(false)
}

/// The host's readiness for the plugin at its pin, the same two reads every
/// other run of its code requires: the state its fetch wrote, ready at the
/// pin's own commit, and the host's grants for that commit. Err is why not,
/// in the words the ready load uses; the caller holds on any of them,
/// except for the pin not yet fetched.
fn ready_at_pin(home: &Path, get: &dyn Fn(&str) -> String, pin: &Pin) -> Result<Grants, String> {
    let grants = grants(&get(&grants_setting(&pin.name)))?;
    if grants.commit != pin.commit {
        return Err("the grants are not for the pin".to_string());
    }
    let text = match read_bounded(&home.join("plugins").join(&pin.name).join("state.json")) {
        Ok(Some(text)) => text,
        Ok(None) => return Err("it is unbuilt at its pin: run tehas update".to_string()),
        Err(why) => return Err(format!("its state.json is not readable: {why}")),
    };
    let state = State::read(&text).ok_or("its state.json is no state: run tehas update")?;
    if state.commit != pin.commit {
        return Err("its state is of another commit: run tehas update".to_string());
    }
    if state.state != Word::Ready {
        let word = state.state.word();
        return Err(match &state.refusal {
            Some(why) => format!("it is {word}: {why}"),
            None => format!("it is {word}"),
        });
    }
    Ok(grants)
}

/// One git command of the local repository, under `timeout`: the words
/// are the fetch's own shape — the wait, then `git`, the repository and
/// its config, then the command — and the command is given git's
/// environment, as the updater's reads are.
fn git_read(repo: &str, args: &[&str]) -> Cmd {
    let mut words = vec![READ_WAIT.to_string(), "git".to_string()];
    words.extend(fetch::git(repo, args));
    Cmd {
        git: Git::Local,
        ..Cmd::new("timeout", words)
    }
}

/// One file of the pinned commit, at most `max` bytes, each git read
/// under `READ_WAIT`. None: the commit holds no such file, its object
/// is empty or bigger than its place, or git could not read it. The
/// size is asked before the bytes, as the updater reads a file: an
/// object bigger than its place is refused before it is buffered, so
/// an author's oversized blob never fills the poll's memory on its way
/// to the cap.
fn blob(home: &Path, x: &mut dyn Exec, pin: &Pin, path: &str, max: usize) -> Option<Vec<u8>> {
    let repo = home.join("plugins").join(&pin.name).join("repo.git");
    let repo = repo.display().to_string();
    let spec = format!("{}:{}", pin.commit, path);
    let done = x.run(&git_read(&repo, &["cat-file", "-s", &spec]));
    if !done.ok {
        return None;
    }
    let size = String::from_utf8(done.out)
        .ok()?
        .trim()
        .parse::<usize>()
        .ok()?;
    if size > max {
        return None;
    }
    if size == 0 {
        // An empty file is legal bytes: the joiner reads a zero-byte
        // module as the empty program, and an empty module is refused
        // by the audit on its own. Its bytes are nothing, so no blob
        // read is asked; the refusal of an oversized one still is.
        return Some(Vec::new());
    }
    let done = x.run(&git_read(&repo, &["cat-file", "blob", &spec]));
    if !done.ok || done.out.is_empty() || done.out.len() > max {
        return None;
    }
    Some(done.out)
}

/// Everything the bounded ask of one issue on one gated plugin needs of
/// the step's reading: the pin, its manifest and the host's grants at
/// that pin, the issue, the tick's stamp and the time the poll still has.
struct AskOf<'a> {
    pin: &'a Pin,
    m: &'a Manifest,
    grants: &'a Grants,
    issue: u64,
    now: i64,
    left: Duration,
    clock: &'a dyn Fn() -> Duration,
    /// The door's component cap, as the instance's setting gives it.
    component_max: usize,
    /// The operator's build as core read it from the installed program
    /// ([`cache::operator_stamp`]): the stamp of the record file and
    /// the fact the records are pruned on, read once for the poll.
    /// Empty when the program is not there or does not read — the door
    /// is down whenever it is not, so no ask rides on that word.
    operator: &'a str,
    /// The files each plugin's JavaScript hook reaches, as this poll walked
    /// them, by the plugin's name; None where the walk failed. The commit
    /// is pinned, so one walk a poll answers for every issue, and code that
    /// is slow to read is read once.
    walks: &'a RefCell<HashMap<String, Option<Vec<String>>>>,
}

/// The one ask of the door for one issue on one gated plugin: the plugin's
/// hook code, component or JavaScript, read at the entry its hook at the
/// point names, at the pinned commit, its run asked with the host's grants
/// for the pin —
/// never the manifest's own asks, which grant nothing — and the time and
/// bounded by the time `left` the poll still has, and its channel served
/// the refusal of every call — the gate run answers from its own code.
/// Whatever the ask ends as, it ends as a gate: only an answer that came
/// back and says `allow` allows.
///
/// Everything the bounded ask needs of the step's reading travels in one
/// [`AskOf`], so the fn takes four words and needs no escape from the
/// argument bound.
fn ask_the_door(home: &Path, sock: Option<&Path>, x: &mut dyn Exec, a: AskOf<'_>) -> Gated {
    let AskOf {
        pin,
        m,
        grants,
        issue,
        now,
        left,
        clock,
        component_max,
        operator,
        walks,
    } = a;
    let Some(sock) = sock else {
        return Gated::Unavailable(NoAnswer::Down);
    };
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
    // A hook whose entry is JavaScript travels as itself: the entry and
    // the files it reaches through its imports, each read at the pinned
    // commit, the door joining them when it runs the ask. A compiled
    // entry travels as its bytes. A file the pinned commit does not
    // answer for is no code: the plugin cannot answer the gate.
    // The modules of the manifest ride with either kind of ask: the
    // operator reads no repository, so `wasm.load` and `run.module`
    // answer only what the ask carried, a component's own code among
    // the rest.
    //
    // What the ask can carry is bounded whole, not file by file: every
    // read, code or module, draws from one budget of the door's
    // component cap, so a set that fits each on its own but not
    // together fails as no answer before any of it is carried to the
    // door. A module is further held to its own bytes, and a path read
    // once answers its second asking from the cache.
    let reads: RefCell<HashMap<String, Option<Vec<u8>>>> = RefCell::new(HashMap::new());
    let bytes_left = RefCell::new(component_max);
    let runner = RefCell::new(&mut *x);
    // The tick's bound covers the reading as it covers the ask:
    // past the deadline every read answers nothing, so the walk or
    // the module set ends as the failed no answer and the start
    // holds. Each read is timed; this keeps their worst case from
    // stacking into hours for one plugin, the F3 tightening.
    let deadline = clock().saturating_add(left);
    let read_bytes = |path: &str, each: usize| -> Option<Vec<u8>> {
        if clock() >= deadline {
            return None;
        }
        if let Some(seen) = reads.borrow().get(path) {
            return seen.clone();
        }
        let left = (*bytes_left.borrow()).min(each);
        let got = blob(home, *runner.borrow_mut(), pin, path, left).inspect(|bytes| {
            *bytes_left.borrow_mut() -= bytes.len();
        });
        reads.borrow_mut().insert(path.to_string(), got.clone());
        got
    };
    let read = |path: &str| -> Option<String> {
        read_bytes(path, component_max).and_then(|bytes| String::from_utf8(bytes).ok())
    };
    // The manifest's module set, whole or nothing: more modules than
    // one run could ever load, or a module the read cannot answer at
    // its size or in its bytes, is the gate's failed no answer: the
    // start holds, the door hears nothing, and never a half set. A
    // component ask carries its code beside the set, so it skips
    // exactly the module whose path is the entry: those bytes ride once,
    // as the ask's code at the component cap, and `wasm.load` and
    // `run.module` answer no component whatever the set held.
    let the_modules = |skip: Option<&str>| -> Option<Vec<ModuleBytes>> {
        if m.wasm.len() > MODULES_MAX {
            return None;
        }
        let mut modules: Vec<ModuleBytes> = Vec::new();
        for module in &m.wasm {
            if skip == Some(module.path.as_str()) {
                continue;
            }
            modules.push(ModuleBytes {
                name: module.name.clone(),
                bytes: read_bytes(&module.path, MODULE_BYTES_MAX)?,
            });
        }
        Some(modules)
    };
    let mut code_key_of: Option<String> = None;
    let (code, modules) = if entry.ends_with(".js") {
        let known = walks.borrow().get(&pin.name).cloned();
        let walked = known.unwrap_or_else(|| {
            let within = deadline.saturating_sub(clock()).min(WALK_WAIT);
            let walked = apart::reaches(&entry, &read, within).ok();
            walks.borrow_mut().insert(pin.name.clone(), walked.clone());
            walked
        });
        match walked {
            None => return Gated::Unavailable(NoAnswer::Failed),
            Some(paths) => {
                let Some(modules) = the_modules(None) else {
                    return Gated::Unavailable(NoAnswer::Failed);
                };
                (
                    Code::Script {
                        entry: entry.clone(),
                        files: paths
                            .into_iter()
                            .filter_map(|p| read(&p).map(|text| (p, text)))
                            .collect(),
                    },
                    modules,
                )
            }
        }
    } else {
        let Some(code) = read_bytes(&entry, component_max) else {
            return Gated::Unavailable(NoAnswer::Failed);
        };
        // The key of the record: the sha256 of these very bytes, the
        // one word the asker and the operator agree on without the
        // engine (H5). The entry the operator keeps is named by it.
        let code_key = tehas_core::sum::sha256_hex(&code);
        let Some(modules) = the_modules(Some(&entry)) else {
            return Gated::Unavailable(NoAnswer::Failed);
        };
        code_key_of = Some(code_key);
        (Code::Component(code), modules)
    };
    let mut stream = match door::connect(sock) {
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
    let mut a = gate_ask(pin, &grants.words, (issue, now), timeout_ms, code, modules);
    // The records of the entry, when core kept any for these bytes
    // (H5): the ask carries every name the record holds under the
    // key, so the door may deserialize only the one whose
    // compatibility tag is its engine's (H4). A component the door
    // has never stored carries nothing, compiles, and its answer
    // reports the new record.
    if let Some(key) = &code_key_of {
        // The records are brought to what core knows of its own before
        // the ask goes out (J1): the stamp of the installed operator,
        // and this pin's own bytes as core read them — never a word an
        // operator reported. A file of another build, or one that
        // keeps nothing of the pinned bytes, answers no ask: its
        // records go, and the fresh key lands on first use.
        cache::align(home, &pin.name, key, operator);
        a.cache = cache::records(home, &pin.name, key);
    }
    // The ask's own time, and never more than the time the poll has
    // left. The door's cold compile stands outside it: the asker waits
    // the compile's bound (never past what the poll has left) for the
    // door's word that the component is ready, and the run's limit
    // starts from that word — a component slower than any run's timeout
    // is answered, not lost to a compile it can never record.
    let limit = Duration::from_millis(timeout_ms.saturating_add(PATIENCE_MS)).min(left);
    let (receipt, reported) = door::ask_report_at(
        &mut stream,
        &a,
        &gifted,
        limit,
        component_max,
        Some(door::COMPILE_MAX.min(left)),
    );
    drop(gifted);
    let gated = door::gate_of(receipt.as_ref().map(|r| r.bytes.as_slice()));
    // An entry the door stored is recorded here, where the operator's
    // user cannot write, for the next ask to carry: seen from the
    // answer or from the door's word that the component was ready, so
    // the record stands even when the run itself then failed, passed
    // its time or crashed — it vouches for the compile, not the run. A
    // note that cannot land is a missed record, never a failed ask.
    if let Some(key) = &code_key_of {
        let entry = receipt
            .as_ref()
            .ok()
            .and_then(|r| r.entry.clone())
            .or(reported);
        if let Some(entry) = entry {
            let _ = cache::note(home, &pin.name, key, operator, &entry);
        }
    }
    // The ask is over: the channel ends with it, however quiet the door
    // was, and its server ends with the channel.
    let _ = end.shutdown(Shutdown::Both);
    let _ = served.join();
    gated
}

/// The ask of one gate run, but for the records of its compile.
fn gate_ask(
    pin: &Pin,
    words: &[String],
    (issue, now): (u64, i64),
    timeout_ms: u64,
    code: Code,
    modules: Vec<ModuleBytes>,
) -> Ask {
    // The ctx as the run's own schema reads it: the item's number is a
    // string there, as every issue number is on the wire — the door
    // reads this ctx whole before it runs a byte, and a number where the
    // schema says text is no ctx at all.
    let ctx = json!({"trigger": "gate", "item": {"number": issue.to_string()}}).to_string();
    let mut a = Ask::new(pin.name.clone(), wire_grants(words), timeout_ms, ctx, code);
    a.key = (now.unsigned_abs() << 8) ^ issue;
    a.id = 1;
    a.modules = modules;
    // What a plugin keeps is of its name and this address. An ask without
    // `keep` has no use for it, and stays the bytes it was.
    a.repo = a.grants.contains(&Grant::Keep).then(|| pin.url.clone());
    a
}

/// The host's grant words for the pin, as far as the wire can carry them:
/// the closed grants of the plain words, the token budget and the feed,
/// each as the operator's own mapper reads them. A word that gives a run
/// nothing to reach — a view, a hook, a skill — rides as nothing, and
/// `live:` is left out: its name belongs to a closed list the poll cannot
/// name. The gate run reaches no further than the host granted at the pin.
fn wire_grants(words: &[String]) -> Vec<Grant> {
    let mut out: Vec<Grant> = Vec::new();
    for word in words {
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
    for w in &step.skipped {
        lines.push(format!("skipped: {w}"));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::plugin::exec::Done;

    /// No setting grants `keep` yet, so this law stands below the settings.
    #[test]
    fn an_ask_names_the_repository_only_where_the_plugin_may_keep_files() {
        let pin = Pin {
            name: "guard".to_string(),
            url: "https://law.example/guard".to_string(),
            commit: "0123456789abcdef0123456789abcdef01234567".to_string(),
        };
        let of = |words: &[&str]| {
            let words: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            let code = Code::Component(Vec::new());
            gate_ask(&pin, &words, (7, 1), 1000, code, Vec::new()).repo
        };
        assert_eq!(of(&["product", "keep"]), Some(pin.url.clone()));
        assert_eq!(of(&["product"]), None);
        assert_eq!(of(&[]), None);
    }

    /// The size is asked first, and the bytes are held to it again: an answer that failed, that
    /// is empty or that is bigger than its place is no file.
    #[test]
    fn bytes_that_are_not_what_their_size_said_are_no_file() {
        /// The size that git names, then the answer to the read itself.
        struct Says(Vec<Done>);
        impl Exec for Says {
            fn run(&mut self, _: &Cmd) -> Done {
                self.0.remove(0)
            }
            fn run_all(&mut self, cmds: &[Cmd]) -> Vec<Done> {
                cmds.iter().map(|c| self.run(c)).collect()
            }
        }
        let pin = Pin {
            name: "guard".to_string(),
            url: "https://law.example/guard".to_string(),
            commit: "0123456789abcdef0123456789abcdef01234567".to_string(),
        };
        let says = |ok, out: &str| Done {
            ok,
            out: out.into(),
            ..Done::default()
        };
        let read = |ok, out| {
            let mut git = Says(vec![says(true, "3"), says(ok, out)]);
            blob(Path::new("/h"), &mut git, &pin, "a.js", 4)
        };
        assert_eq!(read(true, "four"), Some(b"four".to_vec()));
        assert_eq!(read(false, "abc"), None);
        assert_eq!(read(true, ""), None);
        assert_eq!(read(true, "above"), None);
    }

    /// The poll's own road to a plugin's repository, with a real git. A pin that was never
    /// fetched opens its window; an answer that another program holds opens none.
    #[test]
    fn a_real_git_tells_a_fetched_pin_and_a_held_answer_tells_nothing() {
        use std::process::Stdio;
        /// Each command as it is, and a program that one of them leaves behind on its answer.
        struct Leaves(&'static str);
        impl Exec for Leaves {
            fn run(&mut self, cmd: &Cmd) -> Done {
                let line = r#""$0" "$@"; rc=$?; sleep 60 2>/dev/null & exit $rc"#;
                if !cmd.args.iter().any(|word| word == self.0) {
                    return exec::Host.run(cmd);
                }
                let mut left = cmd.clone();
                left.args = ["-c", line, &cmd.program].map(String::from).to_vec();
                left.args.extend(cmd.args.iter().cloned());
                left.program = "sh".into();
                exec::Host.run(&left)
            }
            fn run_all(&mut self, cmds: &[Cmd]) -> Vec<Done> {
                cmds.iter().map(|c| self.run(c)).collect()
            }
        }
        let home = tehas_core::testdir::TestDir::new("gate-real-git");
        let repo = home.path().join("plugins/guard/repo.git");
        fs::create_dir_all(&repo).unwrap();
        let git = |args: &[&str]| {
            let mut git = tehas_core::testing::git();
            git.arg("-C").arg(&repo);
            git.args(["-c", "user.name=t", "-c", "user.email=t@example.com"]);
            let out = git.args(args).stdin(Stdio::null()).output().unwrap();
            assert!(out.status.success(), "{args:?}: {out:?}");
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        git(&["init", "--quiet", "--bare", "."]);
        let tree = git(&["hash-object", "-t", "tree", "-w", "--stdin"]);
        let there = git(&["commit-tree", "-m", "one", &tree]);
        let pin = |commit: &str| Pin {
            name: "guard".to_string(),
            url: "https://law.example/guard".to_string(),
            commit: commit.to_string(),
        };
        let absent = pin("0123456789abcdef0123456789abcdef01234567");
        let mut host = exec::Host;
        assert_eq!(
            commit_fetched(home.path(), &mut host, &pin(&there)),
            Ok(true)
        );
        assert_eq!(commit_fetched(home.path(), &mut host, &absent), Ok(false));
        let held = commit_fetched(home.path(), &mut Leaves("cat-file"), &pin(&there));
        let why = held.expect_err("a held answer is none");
        assert!(why.contains("may not be whole"), "{why}");
        // Nor does its silence say that the commit is absent, as it may have more to say.
        for (asks, check) in [("cat-file", "pinned commit"), ("rev-parse", "kept ref")] {
            let held = commit_fetched(home.path(), &mut Leaves(asks), &absent);
            let why = held.expect_err("a silence that may not be whole is none");
            let want = format!("the check of the {check} could not be made");
            assert!(why.contains(&want), "{why}");
        }
    }

    /// The mask comes before the codes: a character that is not seen, written as
    /// its code, would part a value for the mask.
    #[test]
    fn a_hold_masks_its_reason_before_it_writes_codes() {
        let token = format!("ghp_{}", "madeUp0123456789".repeat(3).split_at(36).0);
        let (a, b) = token.split_at(9);
        let why = format!("git says {a}\u{200b}{b} here");
        let home = Path::new("/nonexistent/tehas");
        let step = held_plugin(&[(0, 7)], "plugin guard", "guard", &why, vec![], home, &[]);
        let text = &step.held[0].text;
        assert!(text.contains("plugin guard: ***; to end"), "{text}");
        assert!(!text.contains(&token[12..24]), "{text}");
    }
}
