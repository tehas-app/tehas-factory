//! The factory's state as the health file says it: the lines of `tehas
//! status` and its `--json` object.
//!
//!   console status show <health file> <now> [--poll <line>] [--product <file>]
//!     The lines of `tehas status`: the factory, the poll line given, the
//!     queue, what holds it, each cycle, each planning turn in flight, the
//!     slice, the platform, and the last check of the product when <file>
//!     holds one.
//!   console status json <health file> <now>
//!     The object of `tehas status --json`, one line. host/docs/api.md has
//!     its fields; a nullable field says null when it has no value, as
//!     the manual says for each, and any other field without a value is
//!     left out.
//!
//!   console tehas status [--json]
//!     The command a person types (`print`): the lines or the object of the
//!     health file of this home, at this moment, with the poll line the store
//!     gives. No network, no model, no instance settings, and it writes
//!     nothing. A state store that is damaged is its first line.
//!
//! The files of live/ beside the health file are read when they are there:
//! previews.json, which the factory writes only with previews on, as
//! `previews`.
//!
//! <now> is epoch seconds; the command a person types reads the clock of
//! `store::now`. A health file older than ten minutes is not believed: its
//! first line says stale.
//!
//! Exit: 0 the factory is taking work or is paused (pass, warn); 3 it is not
//! (fail), the file is stale, the state store is damaged, or there is no health file with a status in it;
//! 2 usage; 64 an argument of `tehas status` other than --json, or a test clock
//! that is not a Unix time.

use crate::jq::{first, obj, J};
use crate::store;
use crate::update::release::{older, prerelease, tag_ok};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use tehas_core::adapter_fails;
use tehas_core::carry::Row;
use tehas_core::exit;
use tehas_core::hold::{KEY_CEILING_BYTES, KEY_MAX_CYCLES, KEY_SLICE_CONTAINERS};
use tehas_core::home::{Home, Live, State};
use tehas_core::limit::Limit;
use tehas_core::queue_lists;
use tehas_core::text::to_space;
use tehas_core::time::from_iso_jq;
use tehas_core::unread::{self, Field, Unread};
use tehas_core::verb::Verb;

/// The age after which a health file is not believed.
pub const MAX_AGE: i64 = 600;
/// How far ahead of the clock its time may be: one written while it is read is
/// a second ahead.
const AHEAD: i64 = 60;

pub fn main(given: &[String]) -> u8 {
    let usage = || {
        eprintln!(
            "console status: usage: show <health file> <now> [--poll <line>] [--product <file>] [--limit <file>] | json <health file> <now> [--limit <file>]"
        );
        2
    };
    let (verb, file, now, rest) = match given {
        [verb, file, now, rest @ ..] => match now.parse::<i64>() {
            Ok(now) => (verb.as_str(), file, now, rest),
            Err(_) => return usage(),
        },
        _ => return usage(),
    };
    let (mut poll, mut product, mut limit) = (String::new(), None, None);
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        match (verb, flag.as_str(), it.next()) {
            ("show", "--poll", Some(v)) => poll = v.clone(),
            ("show", "--product", Some(v)) => product = Some(v.clone()),
            (_, "--limit", Some(v)) => limit = Some(PathBuf::from(v)),
            _ => return usage(),
        }
    }
    match verb {
        "show" => answer(
            file,
            now,
            limit.as_deref(),
            Some((&poll, product.as_deref(), &Default::default())),
            &[],
        ),
        "json" => answer(file, now, limit.as_deref(), None, &[]),
        _ => usage(),
    }
}

/// `tehas status [--json]`.
pub fn print(given: &[String]) -> u8 {
    let json = match given {
        [] => false,
        [flag] if flag == "--json" => true,
        _ => {
            eprintln!("usage: tehas status [--json]");
            return 64;
        }
    };
    let Some(home) = home() else {
        eprintln!("tehas status: neither TEHAS_HOME nor HOME is set");
        return 1;
    };
    let file = Home::new(&home).live(Live::Health).display().to_string();
    let now = match ::store::now() {
        Ok(t) => t,
        Err(why) => {
            eprintln!("tehas status: {why}");
            return 64;
        }
    };
    let limit = Home::new(&home).state(State::Limit);
    if json {
        return answer(&file, now, Some(&limit), None, &[]);
    }
    let every = tehas_ops::poll_timer::user_units()
        .and_then(|units| tehas_ops::poll_timer::written(&units));
    let poll = with_interval(poll_line(&home), every);
    let product = Home::new(&home).state(State::CheckProduct);
    // Before the health file, which may be old or not there for this reason.
    let damaged = damaged_line(&home);
    if let Some(line) = &damaged {
        tehas_core::outln!("{line}");
    }
    let mut ends = host_lines(&home, now);
    ends.extend(end_lines(&tehas_core::end_fault::all(&home), now));
    ends.extend(owed_lines(&home));
    ends.extend(gh_line(&home));
    ends.extend(merge_line(env::var("TEHAS_CYCLE_MERGE").ok().as_deref()));
    let rc = answer(
        &file,
        now,
        Some(&limit),
        Some((&poll, product.to_str(), &Failing::of(&home, now, every))),
        &ends,
    );
    let left = tehas_core::left_containers::read(&home);
    if left.silent {
        tehas_core::outln!("container {}", tehas_core::left_containers::SILENT);
    }
    for (issue, names) in left.left {
        for (name, whose) in names {
            let said = tehas_core::left_containers::said(issue, &name, &whose);
            tehas_core::outln!("container {said}");
        }
    }
    // Whatever the health file says, or where there is none.
    for line in tree_lines(&home) {
        tehas_core::outln!("{line}");
    }
    match damaged {
        Some(_) => exit::NO,
        None => rc,
    }
}

/// The line of a store that is damaged or cannot be read, from the store's own
/// check of the whole file: its reads may still answer while no write goes. A
/// store that is busy, not installed or of another schema is no line.
fn damaged_line(home: &Path) -> Option<String> {
    let no = store::call(home, &Verb::Check).err()?;
    if !matches!(no.word.as_str(), "corrupt" | "unreadable") {
        return None;
    }
    Some(format!(
        "store     the state store is damaged or cannot be read ({}). Until it is mended nothing starts and no label changes: an issue whose cycle ended may keep its running label. \"Backups and restore\" in the manual puts a copy back; tehas state check says when it is whole",
        oneline(&no.line)
    ))
}

/// The starts `tehas start` asked for (#1967): each cycle one started that
/// still runs, then each approval that waits for a poll. A store that cannot
/// answer is no line.
fn host_lines(home: &Path, now: i64) -> Vec<String> {
    let Ok(v) = store::call(home, &Verb::ApprovalHosts) else {
        return Vec::new();
    };
    host_lines_of(&J::parse(&v.to_string()).unwrap_or(J::Null), now)
}

fn host_lines_of(v: &J, now: i64) -> Vec<String> {
    let when = |t: &J| {
        t.as_f64()
            .map_or("at an unknown time".to_string(), |s| ago(s as i64, now))
    };
    let mut lines: Vec<String> = v
        .get("running")
        .items()
        .iter()
        .map(|r| {
            let n = r.get("issue").text();
            // An open record whose lock is free: the cycle died without a report.
            let state = match r.get("lock").as_str() {
                Some("free") => {
                    format!("killed before it reported: tehas stop {n} ends its record")
                }
                _ => "running".to_string(),
            };
            format!(
                "start     #{n} started from the host {}, {state}",
                when(r.get("started_at"))
            )
        })
        .collect();
    lines.extend(v.get("waiting").items().iter().map(|w| {
        format!(
            "start     #{} approved from the host {}, waits for the next poll",
            w.get("issue").text(),
            when(w.get("at"))
        )
    }));
    lines
}

/// The cycles whose last GitHub step failed (#1726): the next try of the poll,
/// or why it does not try.
pub fn end_lines(records: &[tehas_core::end_fault::EndFault], now: i64) -> Vec<String> {
    use tehas_core::end_fault::{Due, TRIES};
    records
        .iter()
        .map(|r| {
            let tried = format!("{} of {TRIES} tries made", r.tries.len());
            let state = match r.due(now) {
                Due::Now => format!("the poll finishes it at its next run, {tried}"),
                Due::At(t) => format!("the poll tries to finish it {}, {tried}", in_time(t, now)),
                Due::Never(why) => format!("waits for tehas:finish: {why}"),
            };
            format!("finish    #{}: {}; {state}", r.issue, r.failure())
        })
        .collect()
}

/// The issues whose cycle's closing note got no answer
/// (tehas-app/tehas-factory#5844).
fn owed_lines(home: &Path) -> Vec<String> {
    tehas_core::owed::issues(home)
        .iter()
        .map(|n| {
            let notes = tehas_core::owed::read(home, *n).unwrap_or_default();
            let since = notes.iter().filter_map(|o| o.tried_since).min();
            let then = match since {
                Some(t) => format!(
                    "since {} the poll could neither send it nor tell whether it is there; it is dropped a day after that",
                    tehas_core::time::iso(t)
                ),
                None => "the poll looks for it, and sends it again once a read shows that it is not there".into(),
            };
            format!("owed      #{n}: a note of its cycle got no answer; {then}")
        })
        .collect()
}

/// Where the trees of each issue are in which a cycle may have worked.
fn tree_lines(home: &Path) -> Vec<String> {
    let works = home.join("work");
    let all = match tehas_core::issue_folders::trees_in(&works) {
        Ok(all) => all,
        Err(e) => return vec![format!("trees     {} cannot be read: {e}", works.display())],
    };
    let line = |(n, trees): &(u64, Vec<PathBuf>)| {
        let at: Vec<String> = trees.iter().map(|t| t.display().to_string()).collect();
        format!("trees     #{n}: {}", at.join(", "))
    };
    all.iter().map(line).collect()
}

/// Why a container's `gh` is not tehas-forge, as the last start of a cycle or
/// a planning turn found it. A file that does not read is no line.
fn gh_line(home: &Path) -> Option<String> {
    let text = std::fs::read(Home::new(home).state(State::ContainerGh)).ok()?;
    let v: serde_json::Value = serde_json::from_slice(&text).ok()?;
    let (at, line) = (v["at"].as_str()?, v["line"].as_str()?);
    Some(format!("gh        since {at}: {}", oneline(line)))
}

/// That this factory's cycles may merge, by the loaded setting. They may not
/// where the line is not there, and a cycle still asks its repository's file.
fn merge_line(setting: Option<&str>) -> Option<String> {
    (setting == Some("1")).then(|| {
        "merge     a cycle may merge its own pull request where the repository asks for it (TEHAS_CYCLE_MERGE=on)".into()
    })
}

fn in_time(t: i64, now: i64) -> String {
    let m = (t - now).max(0) / 60;
    if m < 1 {
        "in under a minute".into()
    } else {
        format!("in {m} min")
    }
}

/// The instance's home, as `lib/config.sh` resolves it.
pub(crate) fn home() -> Option<PathBuf> {
    let set = |name| {
        env::var_os(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    set("TEHAS_HOME").or_else(|| set("HOME").map(|h| h.join("tehas")))
}

/// The store's line for the last poll. No store, or none on record, is no line.
fn poll_line(home: &Path) -> String {
    store::call(home, &Verb::PollShow { api_now: None })
        .ok()
        .and_then(|v| v["line"].as_str().map(str::to_string))
        .unwrap_or_default()
}

/// The poll line with the timer's interval when TEHAS_POLL_SECS moved it off
/// the default, as the drop-in tehas setup and tehas update write says.
fn with_interval(poll: String, every: Option<u64>) -> String {
    match every {
        None => poll,
        Some(n) if poll.is_empty() => format!("poll      every {n} s"),
        Some(n) => format!("{poll}; every {n} s"),
    }
}

/// Print the health file: the object, or with `lines` (the poll line and the
/// file of the product's check, and the adapter's failed calls) the lines. `limit` is the limit's own file.
fn answer(
    file: &str,
    now: i64,
    limit: Option<&Path>,
    lines: Option<(&str, Option<&str>, &Failing)>,
    ends: &[String],
) -> u8 {
    let mut health = match fs::read_to_string(file).ok().and_then(|t| J::parse(&t)) {
        Some(h) if h.get("status").as_str().is_some() => h,
        _ => {
            eprintln!("tehas status: no health file at {file} yet: the dispatcher has not run");
            return exit::NO;
        }
    };
    if let Some(limit) = limit {
        mark_limit(&mut health, limit, now);
    }
    let stale = stale(&health, now);
    match lines {
        Some((poll, product, failed)) => {
            let mut lines = state_lines(&health, now, stale, poll);
            if let Some(line) = unread_line(&health, now, stale, failed) {
                lines[0] = line;
            }
            lines.extend(cycles(&health).iter().map(|c| cycle_line(c, now)));
            lines.extend(ends.iter().cloned());
            lines.extend(plan_lines(&health, now));
            lines.push(slice_line(&health, now));
            lines.extend(counts_line(&health));
            lines.extend(platform_line(&health, now));
            lines.extend(product.and_then(|p| product_line(Path::new(p), now)));
            for line in lines {
                tehas_core::outln!("{line}");
            }
        }
        None => {
            let mut said = status_json(&health, now, stale);
            let shown = fs::read_to_string(beside(file, "previews.json"))
                .ok()
                .and_then(|t| J::parse(&t));
            if let (J::Obj(o), Some(p)) = (&mut said, shown.as_ref().and_then(previews)) {
                o.push(("previews".to_string(), p));
            }
            // The queue's own file beside the health file carries what the
            // dashboard draws of the queue itself (#3897). The starts are
            // there only when the health record says read-only, as is the
            // readOnly field itself (#4080).
            let queue = fs::read_to_string(beside(file, "status.json"))
                .ok()
                .and_then(|t| J::parse(&t));
            if let (J::Obj(o), Some(q)) = (&mut said, queue.as_ref()) {
                let read_only = health.get("checks").get("readOnly").is_true();
                titled(o, q);
                o.extend(queue_fields(q, read_only));
            }
            tehas_core::outln!("{}", said.dump())
        }
    }
    if stale || health.get("status").as_str() == Some("fail") {
        exit::NO
    } else {
        exit::OK
    }
}

/// A file of live/ beside the health file: live/previews.json for
/// live/health.json, and so for a sample's <name>.health.json.
fn beside(file: &str, name: &str) -> String {
    match file.strip_suffix("health.json") {
        Some(stem) => format!("{stem}{name}"),
        None => Path::new(file).with_file_name(name).display().to_string(),
    }
}

/// Marks the limit of the health file when `file`, the limit's own, holds
/// another one by now (`limit_marks`).
fn mark_limit(health: &mut J, file: &Path, now: i64) {
    let there = tehas_core::limit::read(file, now);
    let marks = limit_marks(health.at(&["checks", "limit"]), &there);
    let J::Obj(top) = health else { return };
    let checks = top.iter_mut().find(|(k, _)| k == "checks");
    let Some((_, J::Obj(checks))) = checks else {
        return;
    };
    if let Some((_, J::Obj(limit))) = checks.iter_mut().find(|(k, _)| k == "limit") {
        limit.extend(marks);
    }
}

/// `outdated` when the limit `there` is not the one `shown`, and `changedAt`
/// when it was set. `Limit::same` says which limits are one, so a renewed one
/// is no change, save one shown as expired that is in force again: what the
/// line says of it is untrue. One that ran out since keeps a true line, which
/// names its end. A cleared limit, one that cannot be read, a file that keeps
/// no `set` and a limit in force again, whose `set` is of before, give no time.
fn limit_marks(shown: &J, there: &Limit) -> Vec<(String, J)> {
    if !shown.truthy() {
        return Vec::new();
    }
    let same = match shown.get("state").as_str() {
        Some("ok" | "expired") => there.same(
            &shown.get("cycles").dump(),
            shown.get("plan").is_true(),
            shown.get("reason").as_str().unwrap_or(""),
        ),
        state => state == Some(there.state),
    };
    let again = shown.get("state").as_str() == Some("expired") && there.state == "ok";
    if same && !again {
        return Vec::new();
    }
    let mut marks = vec![("outdated".to_string(), J::Bool(true))];
    if let Some(set) = there.set.as_ref().filter(|_| !same) {
        marks.push(("changedAt".to_string(), J::Str(set.clone())));
    }
    marks
}

/// Older than the rule, or written at a time that cannot be read.
pub fn stale(health: &J, now: i64) -> bool {
    let written = health
        .get("time")
        .as_str()
        .and_then(from_iso_jq)
        .unwrap_or(0);
    now - written > MAX_AGE
}

/// An age in the words tehas status has always used.
pub fn ago(then: i64, now: i64) -> String {
    let d = (now - then).max(0);
    if d < 120 {
        format!("{d} s ago")
    } else if d < 7200 {
        format!("{} min ago", d / 60)
    } else {
        format!("{} h ago", d / 3600)
    }
}

/// The age of a time the health file wrote.
pub fn age(t: &J, now: i64) -> String {
    match t.as_str().and_then(from_iso_jq) {
        Some(e) => ago(e, now),
        None => "at an unknown time".to_string(),
    }
}

/// A run of control characters, U+2028 or U+2029 is one space, and the
/// spaces at the ends go: a reason is printed as one line.
pub fn oneline(s: &str) -> String {
    let mut out = String::new();
    let mut run = false;
    for c in s.chars() {
        if to_space(c) {
            if !run {
                out.push(' ');
            }
            run = true;
        } else {
            out.push(c);
            run = false;
        }
    }
    out.trim_matches(' ').to_string()
}

/// A text a person wrote, as a terminal prints it: one line, with no
/// direction override or zero-width character to make it read as another.
fn shown(v: &J) -> String {
    oneline_of(v)
        .chars()
        .filter(|c| !tehas_core::mask::is_format(*c))
        .collect()
}

fn oneline_of(v: &J) -> String {
    match v {
        J::Null | J::Bool(false) => String::new(),
        v => oneline(&v.text()),
    }
}

/// The adapter's failed calls, and the time in which two polls are due.
#[derive(Default)]
struct Failing {
    calls: adapter_fails::Recent,
    two_polls: i64,
}

impl Failing {
    /// What the record of `home` holds, for a timer of `every` seconds.
    fn of(home: &Path, now: i64, every: Option<u64>) -> Failing {
        let every = every.and_then(|n| i64::try_from(n).ok()).unwrap_or(0);
        Failing {
            calls: adapter_fails::recent(home, now),
            two_polls: every.saturating_mul(2).max(300),
        }
    }
}

/// The factory line while no poll reads the queue. A poll that cannot read
/// it writes no health file, so the file is as old as the last one that did.
/// Calls of the adapter that failed since then say what may be wrong: enough
/// of them to warn of, or any where the file is stale, and none before two
/// polls were due. The record names no caller, and other commands note their
/// calls too: on a stale file the timer may stand as well, so the line asks
/// for it where the log is silent. The poll that reads the queue again writes
/// the file, and its own line is back.
fn unread_line(h: &J, now: i64, stale: bool, failing: &Failing) -> Option<String> {
    let read = h.get("time").as_str().and_then(from_iso_jq)?;
    let calls = &failing.calls;
    let (at, last) = calls.last.as_ref()?;
    let last = match calls.unknown_query {
        true => tehas_ports::UNKNOWN_QUERY,
        false => last.as_str(),
    };
    if *at <= read || now - read < failing.two_polls || !(stale || calls.outage()) {
        return None;
    }
    let (word, timer) = match stale {
        true => (
            "stale",
            "; where that log has no line of a poll since then, is the timer running?",
        ),
        false => ("warn", "."),
    };
    Some(format!(
        "factory   {word}: no poll has read the queue since {}, {}, and nothing starts. The reason is in logs/dispatch.log{timer} Failed calls of the adapter in the last {} min: {}, the last: {last}. Before that it said {}: {}",
        h.get("time").text(),
        ago(read, now),
        adapter_fails::WINDOW / 60,
        calls.count,
        h.get("status").text(),
        h.get("output").text_or_empty(),
    ))
}

/// The factory line, the poll line, the queue, each switch that holds the
/// factory, the limit and a held refresh.
pub fn state_lines(h: &J, now: i64, stale: bool, poll: &str) -> Vec<String> {
    let mut lines = Vec::new();
    let output = h.get("output").text_or_empty();
    let status = h.get("status").text();
    lines.push(if stale {
        format!(
            "factory   stale: the dispatcher last reported {}, is its timer running? It said {status}: {output}",
            age(h.get("time"), now)
        )
    } else {
        format!("factory   {status}: {output} ({})", age(h.get("time"), now))
    });
    if !poll.is_empty() {
        lines.push(poll.to_string());
    }
    let checks = h.get("checks");
    let q = checks.get("queue");
    lines.push(if !q.truthy() {
        "queue     no snapshot yet".to_string()
    } else {
        format!(
            "queue     {} in line, {} building, {} in review, {} stopped{} ({})",
            q.get("inLine").text(),
            q.get("building").text(),
            q.get("review").text(),
            q.get("stopped").text(),
            if q.get("paused").truthy() {
                ", paused"
            } else {
                ""
            },
            age(q.get("time"), now)
        )
    });
    let stale: Vec<String> = q
        .get("stale")
        .items()
        .iter()
        .filter_map(|p| p.as_str().map(oneline))
        .collect();
    if !stale.is_empty() {
        let why = match q.get("staleWhy").as_str() {
            Some(why) => oneline(why),
            None => "the adapter did not answer".to_string(),
        };
        lines.push(format!(
            "queue     stale: {} kept from an earlier read, {why}",
            stale.join(" and ")
        ));
    }
    // The failed adapter calls answer under `checks.adapter` since 2.2
    // merged the old `checks.github` into it. A health file of a host that
    // has not updated yet still carries them under the old name: still
    // read, with a notice.
    let g = checks.get("adapter");
    let carried = g.get("failed").is_null() && checks.get("github").truthy();
    let g = if carried { checks.get("github") } else { g };
    if g.get("failed").above_zero() {
        if carried {
            lines.push(format!("adapter   {}", CHECK_KEY.notice()));
        }
        lines.push(format!(
            "adapter   {} failed calls in the last {} min, the last {}: {}",
            g.get("failed").text(),
            g.get("windowSeconds").as_f64().unwrap_or(600.0) as i64 / 60,
            age(g.get("lastAt"), now),
            oneline_of(g.get("last"))
        ));
    }
    lines.extend(pause_lines(checks.get("pause"), now));
    let push = checks.get("pushFault");
    if !push.is_null() {
        // The host's own record of a sandbox that cannot push: the poll holds
        // every start while it stands, so the person reading this knows why
        // nothing moves. Its words came from a container's output, so they go
        // through `shown` as every other value this page prints does.
        lines.push(format!(
            "push      the sandbox cannot push: {}",
            shown(&J::Str(tehas_ops::health::push_fault_line(push)))
        ));
    }
    if let Some((read, _, named)) = test_features(checks) {
        let var = tehas_core::features::TEST_VAR;
        lines.push(match (read, named.is_empty()) {
            (false, _) => {
                format!("features  {var} is set and this build does not read it: take it out")
            }
            (true, true) => format!("features  a lab build: {var} names no building feature"),
            (true, false) => format!(
                "features  a lab build: {var} names {}, still being built",
                named.join(", ")
            ),
        });
    }
    // The reason is this release's own, never the file's words.
    if let J::Bool(installed) = checks.get("adapter").get("installed") {
        lines.push(if *installed {
            "adapter   on".to_string()
        } else {
            format!("adapter   {}", tehas_core::features::ADAPTER_LEFT_OUT)
        });
    }
    let limit = checks.get("limit");
    let outdated = limit.get("outdated").is_true();
    if limit.truthy() && (outdated || limit.get("state").as_str() != Some("none")) {
        lines.push(limit_line(limit));
    }
    for m in checks.at(&["hostMessages", "list"]).items() {
        lines.push(format!(
            "message   {}: {}",
            shown(m.get("level")),
            shown(m.get("text"))
        ));
    }
    let order = checks.get("order");
    if let Some(state) = order.get("state").as_str().filter(|s| *s != "none") {
        lines.push(order_line(order, state));
    }
    if let Some(held) = checks.at(&["demand", "refreshHold"]).as_str() {
        lines.push(format!("refresh   held: {held}"));
    }
    for h in checks.at(&["slice", "held"]).items() {
        lines.push(format!(
            "held      #{}: {}; {}",
            h.get("issue").text(),
            oneline_of(h.get("text")),
            oneline_of(h.get("clear"))
        ));
    }
    let alone = label_alone(checks.at(&["demand", "labelAlone"]));
    if !alone.is_empty() {
        let list: Vec<String> = alone.iter().map(|n| format!("#{n}")).collect();
        lines.push(format!(
            "blocked   by the label alone, no blockers named: {}. Each waits until an allowed account comments a `<!-- tehas:blocked by=N -->` marker on it or a person takes tehas:blocked off",
            list.join(", ")
        ));
    }
    lines
}

/// The issues the health file lists as held by `tehas:blocked` alone: its
/// issue numbers, at most 50, and nothing when it lists anything else.
fn label_alone(v: &J) -> Vec<u64> {
    let n: Vec<u64> = v
        .items()
        .iter()
        .filter_map(|x| match x {
            J::Num(t) => t.parse::<u64>().ok().filter(|n| *n > 0),
            _ => None,
        })
        .collect();
    if n.len() != v.items().len() {
        return Vec::new();
    }
    n.into_iter().take(50).collect()
}

/// What holds the factory paused: one line when the host's pause flag is
/// set. The object is {flag: {at, reason} or null}.
fn pause_lines(p: &J, now: i64) -> Vec<String> {
    let flag = p.get("flag");
    let mut lines = Vec::new();
    if p.is_null() || flag.is_null() {
        return lines;
    }
    let reason = oneline_of(flag.get("reason"));
    lines.push(format!(
        "pause     flag, written {}{}",
        age(flag.get("at"), now),
        if reason.is_empty() {
            String::new()
        } else {
            format!(": {reason}")
        }
    ));
    lines
}

/// The start order tehas order sets, as the health file holds it.
fn order_line(o: &J, state: &str) -> String {
    let words = match state {
        "ok" => {
            let list: Vec<String> = o
                .get("issues")
                .items()
                .iter()
                .map(|n| format!("#{}", n.text()))
                .collect();
            let first = if list.is_empty() {
                "no issue".to_string()
            } else {
                list.join(", ")
            };
            let rest = if o.get("only").is_true() {
                "nothing else starts"
            } else {
                "then the rest"
            };
            let until = match o.get("until").as_str() {
                Some(u) => format!("until {u}"),
                None => "until cleared".to_string(),
            };
            match o.get("reason").as_str() {
                Some(r) => format!(
                    "{first} first, {rest}, {until}: {}",
                    oneline_of(&J::Str(r.to_string()))
                ),
                None => format!("{first} first, {rest}, {until}"),
            }
        }
        "expired" => format!(
            "expired at {}: ready issues start lowest number first",
            o.get("until").as_str().unwrap_or("?")
        ),
        _ => "unreadable: taken as none, so ready issues start lowest number first".to_string(),
    };
    format!("order     {words}")
}

/// The limit tehas limit sets, as the health file holds it, marked when that
/// is no longer the limit in force (`mark_limit`).
fn limit_line(l: &J) -> String {
    let words = match l.get("state").as_str() {
        Some("none") => "none".to_string(),
        Some("unreadable") => {
            "unreadable: nothing starts until it is set again or cleared".to_string()
        }
        Some("expired") => format!(
            "expired at {}: nothing starts until it is set again or cleared",
            l.get("until").text()
        ),
        _ => {
            let cycles = l.get("cycles");
            format!(
                "{} cycle{} at once, planning {}, {}{}",
                cycles.text(),
                if cycles.as_f64() == Some(1.0) {
                    ""
                } else {
                    "s"
                },
                if l.get("plan").truthy() { "on" } else { "off" },
                match l.get("until") {
                    J::Null => "until cleared".to_string(),
                    u => format!("until {}", u.text()),
                },
                match l.get("reason") {
                    J::Null => String::new(),
                    r => format!(": {}", oneline_of(r)),
                }
            )
        }
    };
    let mark = match (l.get("outdated").is_true(), l.get("changedAt").as_str()) {
        (false, _) => String::new(),
        (true, None) => "read before the last change of the limit: ".to_string(),
        (true, Some(at)) => format!("read before the last change of the limit, made at {at}: "),
    };
    format!("limit     {mark}{words}")
}

/// The cycles of the health file: each one when it lists more than one,
/// otherwise the current or last one, null for none yet.
fn cycles(h: &J) -> Vec<J> {
    let all = h.at(&["checks", "cycles"]);
    if all.len() > 1 {
        all.items().to_vec()
    } else {
        vec![h.at(&["checks", "cycle"]).or(&J::Null).clone()]
    }
}

/// One cycle, as the health file writes it: issue, running, status, step,
/// startedAt, time. null is a factory with no cycle yet.
pub fn cycle_line(c: &J, now: i64) -> String {
    let step = c.get("step").or(&J::Str("-".to_string())).text();
    if c.is_null() {
        "cycle     none yet".to_string()
    } else if c.get("running").truthy() {
        format!(
            "cycle     #{} running, step {step}, started {}",
            c.get("issue").text(),
            age(c.get("startedAt"), now)
        )
    } else {
        format!(
            "cycle     #{} {} at step {step}, {}",
            c.get("issue").text(),
            c.get("status").or(&J::Str("unknown".to_string())).text(),
            age(c.get("time"), now)
        )
    }
}

/// A line for each planning turn in flight, and for each open session whose
/// last turn ended in error and waits for a person.
fn plan_lines(h: &J, now: i64) -> Vec<String> {
    h.at(&["checks", "plans"])
        .items()
        .iter()
        .map(|p| {
            let what = if in_flight(p) {
                "running"
            } else {
                "ended in error, waits for a person"
            };
            format!(
                "plan      #{} turn {} {what}, started {}",
                p.get("issue").text(),
                p.get("turn").text(),
                age(p.get("startedAt"), now)
            )
        })
        .collect()
}

/// Whether a session of health's `plans` is a turn in flight: `running`, or
/// no state at all in a report written before sessions had one.
fn in_flight(p: &J) -> bool {
    matches!(p.get("state"), J::Null) || p.get("state").as_str() == Some("running")
}

/// Bytes in GiB to one decimal, 0 when `v` is no number.
fn gib(v: &J) -> J {
    J::num((v.as_f64().unwrap_or(0.0) / 1_073_741_824.0 * 10.0).round() / 10.0)
}

/// The slice check of the dispatcher's last poll.
fn slice_line(h: &J, now: i64) -> String {
    let s = h.at(&["checks", "slice"]);
    let resources = match s.get("why") {
        J::Null | J::Bool(false) => true,
        why => matches!(why.as_str(), Some("" | "resources")),
    };
    if !s.truthy() {
        "slice     unknown: no poll has reported in 10 min".to_string()
    } else if !resources {
        format!(
            "slice     {} ({})",
            s.get("hold").or(&J::Str("holding".to_string())).text(),
            age(s.get("time"), now)
        )
    } else {
        format!(
            "slice     room for {} cycles ({} GiB of {} GiB promised, reserve {}{}, {})",
            s.get("room").or(&J::num(0.0)).text(),
            gib(s.get("committed")).text(),
            gib(s.get("max")).text(),
            s.get("reserve").or(&J::Str("unknown".to_string())).text(),
            match s.get("refreshRoom") {
                J::Null => String::new(),
                r => format!(", refresh lane {} free", r.text()),
            },
            age(s.get("time"), now)
        )
    }
}

/// The counts the last poll ran under: `capacity` of `--json`, null when the
/// poll is too old or did not say them.
fn capacity(slice: &J) -> J {
    let whole = |key: &str| {
        slice
            .get(key)
            .as_f64()
            .filter(|n| *n >= 0.0 && n.fract() == 0.0)
    };
    let (Some(cycles), Some(containers)) = (whole(KEY_MAX_CYCLES), whole(KEY_SLICE_CONTAINERS))
    else {
        return J::Null;
    };
    obj(vec![
        ("maxCycles", J::num(cycles)),
        ("sliceContainers", J::num(containers)),
        (
            "ceilingBytes",
            whole(KEY_CEILING_BYTES).map_or(J::Null, J::num),
        ),
    ])
}

/// The line of [`capacity`], none when it is null.
fn counts_line(h: &J) -> Option<String> {
    let c = capacity(h.at(&["checks", "slice"]));
    if c.is_null() {
        return None;
    }
    let ceiling = match c.get("ceilingBytes") {
        J::Null => "a ceiling the slice did not give".to_string(),
        b => format!("{} GiB each", gib(b).text()),
    };
    let cycles = match c.get("maxCycles").text().as_str() {
        "1" => "1 cycle".to_string(),
        n => format!("{n} cycles"),
    };
    Some(format!(
        "counts    at most {cycles}, {} containers of {ceiling}",
        c.get("sliceContainers").text()
    ))
}

/// Whether version a is newer than version b, both released versions: a
/// prerelease is older than its version. Anything else is never newer.
fn newer(a: &J, b: &J) -> bool {
    match (a.as_str(), b.as_str()) {
        (Some(x), Some(y)) => tag_ok(x) && tag_ok(y) && older(y, x),
        _ => false,
    }
}

/// The platform the host runs: the release under ~/tehas/current, or the
/// checkout under ~/tehas/platform against origin. Nothing on a host that
/// reported neither.
fn platform_line(h: &J, now: i64) -> Option<String> {
    let p = h.at(&["checks", "platform"]);
    if !p.truthy() {
        return None;
    }
    let fetched = match p.get("fetchedAt") {
        J::Null => ", never fetched".to_string(),
        t => format!(", fetched {}", age(t, now)),
    };
    let release = p.get("release");
    Some(if !release.is_null() {
        let newest = p.get("newest");
        let said = if newest.is_null() {
            "newest unknown".to_string()
        } else if newer(newest, release) {
            format!("{} is out", newest.text())
        } else if newer(release, newest) && release.as_str().is_some_and(prerelease) {
            format!("newest {}, the prerelease is newer", newest.text())
        } else {
            format!("newest {}", newest.text())
        };
        format!("platform  {}, {said}{fetched}", release.text())
    } else {
        let commit = p.get("commit").or(&J::Str("unknown".to_string())).text();
        let behind = if p.get("behind").above_zero() {
            format!(
                "{} commits behind {} since {}",
                p.get("behind").text(),
                p.get("upstream").text(),
                first(&p.get("behindSince").or(&J::Str(String::new())).text(), 10)
            )
        } else {
            format!("up to date with {}", p.get("upstream").text())
        };
        format!("platform  {}, {behind}{fetched}", first(&commit, 7))
    })
}

/// The last tehas check-product, when one ran and its file can be read.
fn product_line(file: &Path, now: i64) -> Option<String> {
    let p = J::parse(&fs::read_to_string(file).ok()?)?;
    let said = if p.get("ok").truthy() {
        "keeps the contract".to_string()
    } else {
        let failures = match p.get("failures") {
            J::Arr(a) => a,
            _ => return None,
        };
        let joined: Option<Vec<String>> = failures
            .iter()
            .map(|f| match f {
                J::Null => Some(String::new()),
                J::Str(_) | J::Num(_) | J::Bool(_) => Some(f.text()),
                _ => None,
            })
            .collect();
        format!("{} to fix: {}", failures.len(), joined?.join("; "))
    };
    Some(format!(
        "product   {said}, checked {}",
        age(p.get("at"), now)
    ))
}

/// Seconds since a time the health file wrote, null when it cannot be read.
fn since(t: &J, now: i64) -> J {
    t.as_str()
        .and_then(from_iso_jq)
        .map_or(J::Null, |e| J::num((now - e).max(0) as f64))
}

/// A text the health file wrote, null when it wrote none.
fn text_or_null(v: &J) -> J {
    match v {
        J::Str(_) => v.clone(),
        _ => J::Null,
    }
}

/// `versions`: the platform, the harness and the managing program, as
/// health read them (#1534), each value null when it cannot be read and
/// never left out (#1680). The platform's commit is the one its release was
/// built from, or the checkout's. The harness is the program the cycles run
/// in, by name, with the version and commit it runs, the name of the image
/// the sandbox runs and the release followed (#4241).
fn versions(checks: &J) -> J {
    let p = checks.get("platform");
    let release = text_or_null(p.get("release"));
    let latest = text_or_null(p.get("newest"));
    let behind = match (&release, &latest, p.get("behind")) {
        (J::Str(_), J::Str(_), _) => J::Bool(newer(&latest, &release)),
        (J::Str(_), _, _) => J::Null,
        (_, _, b @ J::Num(_)) => J::Bool(b.above_zero()),
        _ => J::Null,
    };
    obj(vec![
        (
            "platform",
            obj(vec![
                ("release", release),
                ("commit", text_or_null(p.get("commit"))),
                ("latest", latest),
                ("behind", behind),
            ]),
        ),
        ("harness", harness(checks.get("harness"))),
        (
            "manager",
            obj(vec![
                ("name", text_or_null(checks.get("manager").get("name"))),
                (
                    "version",
                    text_or_null(checks.get("manager").get("version")),
                ),
            ]),
        ),
    ])
}

/// `versions.harness` from the health file's `checks.harness`: a value of
/// another shape than the schema's is null, as one not read.
fn harness(h: &J) -> J {
    let shaped = |key: &str, ok: fn(&str) -> bool| match h.get(key).as_str() {
        Some(s) if ok(s) => J::str(s),
        _ => J::Null,
    };
    let name = |s: &str| {
        let mut b = s.bytes();
        s.len() <= 64
            && b.next().is_some_and(|c| c.is_ascii_lowercase())
            && b.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
    };
    let behind = match h.get("behind") {
        b @ J::Bool(_) => b.clone(),
        _ => J::Null,
    };
    obj(vec![
        ("name", shaped("name", name)),
        ("version", text_or_null(h.get("version"))),
        (
            "commit",
            shaped("commit", |s| tehas_core::grammar::is_hex(s, 7, 64)),
        ),
        ("image", text_or_null(h.get("image"))),
        ("latest", text_or_null(h.get("latest"))),
        ("behind", behind),
    ])
}

/// `checks.testFeatures` of the health file: whether the build reads
/// TEHAS_TEST_FEATURES, whether it is a lab build (false from a health that
/// does not say) and the building features the variable names. None when the
/// check is not there or not what health writes.
fn test_features(checks: &J) -> Option<(bool, bool, Vec<String>)> {
    let t = checks.get("testFeatures");
    let J::Bool(read) = t.get("read") else {
        return None;
    };
    let lab = t.get("lab").is_true();
    let named = t
        .get("features")
        .items()
        .iter()
        .filter_map(|f| f.as_str().map(|n| shown(&J::str(n))))
        .filter(|n| !n.is_empty())
        .collect();
    Some((*read, lab, named))
}

/// Whether `rows` are all the cycles that run: true, or false when they are at
/// least those. None when that cannot be told: the health file is stale, of a
/// time that is not yet or of a factory that does not say, it says so in a way
/// this does not know, or it has a cycle that is no row of the answer.
fn is_running_known(h: &J, rows: &[J], now: i64, stale: bool) -> Option<bool> {
    let checks = h.get("checks");
    let unread: Unread = serde_json::from_str(&checks.get(unread::KEY).dump()).ok()?;
    // A clock that was set back makes no file old.
    let is_ahead = h.get("time").as_str().and_then(from_iso_jq) > Some(now + AHEAD);
    if stale || is_ahead {
        return None;
    }
    if unread.contains(&Field::Cycles) {
        return Some(false);
    }
    matches!(checks.get("cycles"), J::Arr(all) if all.len() == rows.len()).then_some(true)
}

/// The object tehas status --json prints.
pub fn status_json(h: &J, now: i64, stale: bool) -> J {
    let checks = h.get("checks");
    let empty = obj(vec![]);
    let p = checks.get("pause").or(&empty);
    let s = checks.get("slice").or(&J::Null);
    let flag = p.get("flag");
    let status = h.get("status");
    let reasons = if status.as_str() == Some("pass") {
        vec![]
    } else {
        vec![h.get("output").or(&J::Str(String::new())).clone()]
    };
    let limit = match checks.get("limit") {
        J::Null | J::Bool(false) => J::Null,
        J::Obj(o) => J::Obj(o.iter().filter(|(k, _)| k != "reason").cloned().collect()),
        other => other.clone(),
    };
    let running: Vec<J> = checks
        .get("cycles")
        .items()
        .iter()
        .filter_map(cycle_row)
        .collect();
    let running_known = is_running_known(h, &running, now, stale).map_or(J::Null, J::Bool);
    let planning = checks
        .get("plans")
        .items()
        .iter()
        .filter(|c| in_flight(c))
        .map(|c| {
            let mut f = vec![
                ("issue", c.get("issue").clone()),
                ("turn", c.get("turn").clone()),
            ];
            if !c.get("startedAt").is_null() {
                f.push(("since", c.get("startedAt").clone()));
            }
            obj(f)
        })
        .collect();
    let demand = match checks.get("demand") {
        J::Null | J::Bool(false) => J::Null,
        d => {
            let mut f = vec![("waiting", d.get("waiting").clone())];
            if !d.get("oldest").is_null() {
                f.push(("oldestWait", since(d.get("oldest"), now)));
            }
            if !d.get("refreshHold").is_null() {
                f.push(("refreshHold", J::Str(oneline_of(d.get("refreshHold")))));
            }
            let alone = label_alone(d.get("labelAlone"));
            if !alone.is_empty() {
                f.push((
                    "labelAlone",
                    J::Arr(alone.iter().map(|n| J::Num(n.to_string())).collect()),
                ));
            }
            obj(f)
        }
    };
    let pause = |text: String| obj(vec![("why", J::str("pause")), ("text", J::Str(text))]);
    let hold = if !flag.is_null() {
        let reason = oneline_of(flag.get("reason"));
        pause(format!(
            "paused by the flag tehas pause wrote{}",
            if reason.is_empty() {
                String::new()
            } else {
                format!(": {reason}")
            }
        ))
    } else if !s.is_null() && !s.get("why").or(&J::Str(String::new())).text().is_empty() {
        obj(vec![
            ("why", s.get("why").clone()),
            ("text", s.get("hold").or(&J::Str(String::new())).clone()),
        ])
    } else {
        J::Null
    };
    let held = J::Arr(
        s.get("held")
            .items()
            .iter()
            .map(|h| {
                obj(vec![
                    ("issue", h.get("issue").clone()),
                    ("why", h.get("why").clone()),
                    ("text", J::Str(oneline_of(h.get("text")))),
                    ("clear", J::Str(oneline_of(h.get("clear")))),
                ])
            })
            .collect(),
    );
    let room = if s.is_null() {
        J::Null
    } else {
        obj([
            ("cycles", "free"),
            ("refreshes", "refreshRoom"),
            ("maxAwaiting", "awaitRoom"),
            ("slice", "room"),
            ("limit", "limitRoom"),
        ]
        .into_iter()
        .map(|(name, key)| (name, s.get(key).clone()))
        .filter(|(_, v)| !v.is_null())
        .collect())
    };
    // The last start's entry of the health file, in a running row's shape.
    // A file that names no last, or one whose number cannot be a row the
    // contract allows, is null here and the key is left out below: the
    // field is never null in the answer.
    let last = checks.get("last");
    let last_row = match last {
        J::Obj(_) => cycle_row(last).unwrap_or(J::Null),
        _ => J::Null,
    };
    let mut fields = vec![
        ("api", J::num(1.0)),
        ("time", h.get("time").clone()),
        ("age", since(h.get("time"), now)),
        ("stale", J::Bool(stale)),
        ("state", status.clone()),
        ("reasons", J::Arr(reasons)),
        (
            "paused",
            obj(vec![
                ("local", J::Bool(!flag.is_null())),
                // A public 2.x name, always false from 2.0 on: kept for the
                // 2.x promise and removed in 3.0. Read `local`.
                ("label", J::Bool(false)),
            ]),
        ),
        // The fault of a sandbox that cannot push, as health read it off the
        // host's file: the panel asks the same question of it as of `limit`.
        ("pushFault", checks.get("pushFault").clone()),
        ("limit", limit),
        ("order", checks.get("order").or(&J::Null).clone()),
        ("running", J::Arr(running)),
        ("runningKnown", running_known),
        // Left out when the health file names no last, as files written
        // before it did not, and when its last is no row the contract
        // allows. The schema types it an object, never null.
        ("last", last_row),
        ("planning", J::Arr(planning)),
        ("demand", demand),
        ("hold", hold),
        ("held", held),
        ("room", room),
        ("capacity", capacity(s)),
        ("versions", versions(checks)),
    ];
    fields.retain(|(k, v)| {
        !matches!(
            *k,
            "limit" | "order" | "pushFault" | "last" | "runningKnown"
        ) || !v.is_null()
    });
    // A read-only instance (#608) says so; any other leaves the key out.
    if checks.get("readOnly").is_true() {
        fields.push(("readOnly", J::Bool(true)));
    }
    // Only where TEHAS_TEST_FEATURES is set or the build is a lab build, as
    // health says it.
    if let Some((read, lab, named)) = test_features(checks) {
        fields.push((
            "testFeatures",
            obj(vec![
                ("read", J::Bool(read)),
                ("features", J::Arr(named.into_iter().map(J::Str).collect())),
                ("lab", J::Bool(lab)),
            ]),
        ));
    }
    obj(fields)
}

/// The previews of the open pull requests, from the list the previews write
/// beside the health file: each pull request's number, the preview's own word
/// for its state, and its address while it serves. The default branch's
/// preview has no number and is not one of them. None when there is no list
/// to read, as on a host without previews.
pub fn previews(list: &J) -> Option<J> {
    let J::Arr(rows) = list.get("previews") else {
        return None;
    };
    Some(J::Arr(
        rows.iter()
            .filter(|r| {
                r.get("number")
                    .as_f64()
                    .is_some_and(|n| n >= 1.0 && n.fract() == 0.0)
                    && r.get("state").as_str().is_some_and(|s| !s.is_empty())
            })
            .map(|r| {
                let mut f = vec![
                    ("number", r.get("number").clone()),
                    ("state", r.get("state").clone()),
                ];
                // An address only while it serves, as the schema says: a
                // program shows it to a person as the place to try the
                // change, so one left from another state is not given.
                if r.get("state").as_str() == Some("serving")
                    && r.get("address")
                        .as_str()
                        .is_some_and(|a| a.starts_with("https://"))
                {
                    f.push(("url", r.get("address").clone()));
                }
                obj(f)
            })
            .collect(),
    ))
}

/// A whole number the contract allows for a cycle's number or its attempt:
/// an integer, at least one (api/status.schema.json). A copy keeps this
/// limit rather than the file's value (#4080).
fn whole_at_least_one(v: &J) -> bool {
    v.as_f64().is_some_and(|n| n.fract() == 0.0 && n >= 1.0)
}

/// A word the contract asks to say something: a string that is not empty
/// (api/status.schema.json). A copy keeps this limit (#4080).
fn not_empty(v: &J) -> bool {
    v.as_str().is_some_and(|s| !s.is_empty())
}

/// One cycle of the health file as the answer lists it: a running cycle, or
/// the last one. The same shape for both, so one reader serves them. The
/// copies keep the limits the schema declares for their fields, and a row
/// whose number cannot be one the contract allows is no row (None): the
/// field is required (#4080).
fn cycle_row(c: &J) -> Option<J> {
    if !whole_at_least_one(c.get("issue")) {
        return None;
    }
    let mut f = vec![("issue", c.get("issue").clone())];
    let part = |k: &str| c.get(k).as_f64().filter(|n| n.fract() == 0.0);
    if let Some(id) = part("issue")
        .zip(part("attempt"))
        .and_then(|(i, a)| crate::history::cycle_id(i as i64, a as i64))
    {
        f.push(("cycle", J::Str(id)));
    }
    // The field is required: an unreadable start says null, as the
    // schema allows beside the date-time string.
    let since = match c.get("startedAt").as_str().and_then(from_iso_jq) {
        Some(_) => c.get("startedAt").clone(),
        None => J::Null,
    };
    f.push(("since", since));
    for k in ["how", "by"] {
        if matches!(c.get(k), J::Str(_)) {
            f.push((k, c.get(k).clone()));
        }
    }
    // status and console say something or are left out; statusText has no
    // floor of its own.
    if not_empty(c.get("status")) {
        f.push(("status", c.get("status").clone()));
    }
    if matches!(c.get("statusText"), J::Str(_)) {
        f.push(("statusText", c.get("statusText").clone()));
    }
    if not_empty(c.get("console")) {
        f.push(("console", c.get("console").clone()));
    }
    // The view's time of the last report, named as the queue's rows name it.
    if matches!(c.get("time"), J::Str(_)) {
        f.push((queue_lists::UPDATED_AT, c.get("time").clone()));
    }
    if whole_at_least_one(c.get("attempt")) {
        f.push(("attempt", c.get("attempt").clone()));
    }
    // Where the step is, each only when known. Driver-specific, so it
    // is one object the contract marks "may change".
    let mut p = Vec::new();
    if !c.get("step").is_null() {
        p.push(("step", c.get("step").clone()));
    }
    for k in ["stepNumber", "stepTotal", "round", "roundLimit"] {
        if matches!(c.get(k), J::Num(_)) {
            p.push((k, c.get(k).clone()));
        }
    }
    if c.get("stepSince").as_str().and_then(from_iso_jq).is_some() {
        p.push(("stepSince", c.get("stepSince").clone()));
    }
    if !p.is_empty() {
        f.push(("progress", obj(p)));
    }
    Some(obj(f))
}

/// One start of a read-only instance as the answer lists it. A row the
/// dashboard cannot show is left out: no number, no word for how it started.
/// The copies keep the schema's limits; an empty workspace, or a change
/// whose body is too long, is left out rather than the whole start (#4277).
fn start_row(r: &J) -> Option<J> {
    if !whole_at_least_one(r.get("issue"))
        || !r
            .get("how")
            .as_str()
            .is_some_and(|how| (1..=40).contains(&how.chars().count()))
    {
        return None;
    }
    let mut f = vec![
        ("issue", r.get("issue").clone()),
        ("how", r.get("how").clone()),
    ];
    if matches!(r.get("at"), J::Str(_)) {
        f.push(("at", r.get("at").clone()));
    }
    if not_empty(r.get("workspace")) {
        f.push(("workspace", r.get("workspace").clone()));
    }
    let c = r.get("change");
    if ["title", "branch", "body"]
        .iter()
        .all(|k| matches!(c.get(k), J::Str(_)))
        && c.get("body")
            .as_str()
            .is_some_and(|body| body.chars().count() <= 4000)
    {
        f.push((
            "change",
            obj(["title", "branch", "body"]
                .iter()
                .map(|k| (*k, c.get(k).clone()))
                .collect()),
        ));
    }
    Some(obj(f))
}

/// The health file's key of the failed adapter calls, which 2.2 renamed.
const CHECK_KEY: Row = Row {
    old: "checks.github",
    new: "checks.adapter",
    kind: "field",
    note: "the failed adapter calls of the health file",
};

/// The lists of the queue's own file a cycle's title is looked up in, in
/// the order the dashboard looks: the running list first.
const TITLED: [&str; 6] = [
    queue_lists::RUNNING,
    queue_lists::QUEUED,
    queue_lists::STOPPED,
    queue_lists::AWAITING,
    queue_lists::COMPLETED,
    queue_lists::PLANNED,
];

/// The title of `issue` in the queue's own file: the first row of its lists
/// that carries the number and a title that says something.
fn title_of(q: &J, issue: &J) -> Option<J> {
    let n = issue.as_f64()?;
    TITLED.iter().find_map(|name| match q.get(name) {
        J::Arr(rows) => rows
            .iter()
            .filter(|r| r.get(queue_lists::NUMBER).as_f64() == Some(n))
            .find_map(|r| {
                not_empty(r.get(queue_lists::TITLE)).then(|| r.get(queue_lists::TITLE).clone())
            }),
        _ => None,
    })
}

/// Each running cycle and the last one take the title of their issue from
/// the queue's own file, as the dashboard shows it beside the console
/// (#3897), right after the issue. A row whose issue no list names is left
/// as it is.
fn titled(said: &mut [(String, J)], q: &J) {
    let mut put = |row: &mut J| {
        if let Some(t) = title_of(q, row.get("issue")) {
            if let J::Obj(f) = row {
                f.insert(1, (queue_lists::TITLE.to_string(), t));
            }
        }
    };
    for (k, v) in said.iter_mut() {
        match (k.as_str(), v) {
            ("running", J::Arr(rows)) => rows.iter_mut().for_each(&mut put),
            ("last", row @ J::Obj(_)) => put(row),
            _ => {}
        }
    }
}

/// The queue facts of the queue's own file beside the health file, as the
/// dashboard draws them: the four lists, the links beside them, whether the
/// last round found no resources, the time the file was written
/// (`queueTime`), and the starts of a read-only instance. A list is there
/// when the file names it as an array; the links carry the pages the site
/// answered and leave out the ones it did not, and the object is left out
/// whole when the file gives it incompletely; the word is left out when the
/// file gives it incompletely; the time when it does not read as
/// one (it stands alone when the file gives nothing else), and all of it
/// when the file is not there, cannot be read, or is not valid JSON, as on
/// a host that never polled. `read_only` is what the health record says,
/// and the starts follow it rather than the queue file's own word (#4080).
fn queue_fields(q: &J, read_only: bool) -> Vec<(String, J)> {
    let mut out = Vec::new();
    for (name, closed) in [
        (queue_lists::QUEUED, false),
        (queue_lists::AWAITING, false),
        (queue_lists::STOPPED, false),
        (queue_lists::COMPLETED, true),
    ] {
        if let J::Arr(rows) = q.get(name) {
            out.push((
                name.to_string(),
                J::Arr(
                    rows.iter()
                        .filter_map(|r| queue_lists::dash_row(r, closed))
                        .collect(),
                ),
            ));
        }
    }
    // The links carry the pages the site answered and leave out the ones it
    // did not, as the schema allows: a null of `page_link` is no answer to
    // show, but it hides none of the others. The object is left out whole
    // only when the queue's own file gives it incompletely: not an object,
    // or a key missing, or a key that is neither a page's link nor null.
    let l = q.get("links");
    let keys = [
        queue_lists::QUEUED,
        queue_lists::AWAITING,
        queue_lists::STOPPED,
        queue_lists::COMPLETED,
        "all",
    ];
    // A key the file does not give at all is no null of `page_link`: the
    // object stands incomplete. `J::get` answers null for both, so the
    // object's own pairs are read for the difference.
    let complete = matches!(l, J::Obj(o) if keys.iter().all(|k| o
        .iter()
        .find(|(key, _)| key == k)
        .is_some_and(|(_, v)| matches!(v, J::Null)
            || v.as_str().is_some_and(|s| s.starts_with("https://")))));
    if complete {
        out.push((
            "links".to_string(),
            obj(keys
                .iter()
                .filter(|k| l.get(k).as_str().is_some_and(|s| s.starts_with("https://")))
                .map(|k| (*k, l.get(k).clone()))
                .collect()),
        ));
    }
    if matches!(q.get("noResources"), J::Bool(_)) {
        out.push(("noResources".to_string(), q.get("noResources").clone()));
    }
    // When the file was written, so a reader can tell how old the lists
    // are: the dashboard's "queue read" (#3897). The health file's own
    // time is another file's.
    if q.get("generatedAt")
        .as_str()
        .and_then(from_iso_jq)
        .is_some()
    {
        out.push(("queueTime".to_string(), q.get("generatedAt").clone()));
    }
    // The starts a read-only instance left. The word `readOnly` is what
    // health says, and this table follows it rather than the queue file's
    // own word (#4080): the field sits beside readOnly and the two say the
    // same thing. The rows come from the queue's own file, and a file that
    // is missing or malformed holds no table, as does an instance that is
    // not read-only.
    if read_only {
        if let J::Arr(rows) = q.get("readOnly").get("starts") {
            out.push((
                "starts".to_string(),
                J::Arr(rows.iter().filter_map(start_row).collect()),
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_792_245_620; // 2026-10-17T14:00:20Z

    fn h(text: &str) -> J {
        J::parse(text).unwrap()
    }

    /// A pinned answer row, as the bytes of its fixture beside the status
    /// tests' fixtures.
    fn answer(name: &str) -> String {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../test/fixtures/status-json");
        fs::read_to_string(format!("{dir}/{name}")).expect(name)
    }

    /// A row of the queue's file, its fields of the list owner's order given
    /// by position: number, title, address, creation time, move time, close
    /// time.
    fn issue(number: f64, title: &str, url: J, created: J, updated: &str, closed: J) -> J {
        queue_lists::listed([
            J::num(number),
            J::str(title),
            url,
            created,
            J::str(updated),
            closed,
        ])
    }

    #[test]
    fn the_queue_file_gives_the_lists_their_links_and_the_resources_word() {
        let q = obj(vec![
            (
                queue_lists::QUEUED,
                J::Arr(vec![
                    issue(
                        7.,
                        "Fix",
                        J::str("https://github.com/t/t/issues/7"),
                        J::str("2026-10-01T00:00:00Z"),
                        "2026-10-02T00:00:00Z",
                        J::Null,
                    ),
                    issue(
                        8.,
                        "",
                        J::str("https://github.com/t/t/issues/8"),
                        J::Null,
                        "2026-10-02T00:00:00Z",
                        J::Null,
                    ),
                    issue(
                        9.,
                        "No address",
                        J::Null,
                        J::Null,
                        "2026-10-02T00:00:00Z",
                        J::Null,
                    ),
                ]),
            ),
            (queue_lists::AWAITING, J::Arr(vec![])),
            (
                queue_lists::COMPLETED,
                J::Arr(vec![issue(
                    4.,
                    "Done",
                    J::str("https://github.com/t/t/issues/4"),
                    J::Null,
                    "2026-10-03T00:00:00Z",
                    J::str("2026-10-04T00:00:00Z"),
                )]),
            ),
            (
                "links",
                obj(vec![
                    (
                        queue_lists::QUEUED,
                        J::str("https://github.com/t/t/labels/a"),
                    ),
                    (
                        queue_lists::AWAITING,
                        J::str("https://github.com/t/t/pulls"),
                    ),
                    (
                        queue_lists::STOPPED,
                        J::str("https://github.com/t/t/issues?q=stopped"),
                    ),
                    (
                        queue_lists::COMPLETED,
                        J::str("https://github.com/t/t/issues?q=closed"),
                    ),
                    ("all", J::str("https://github.com/t/t/issues")),
                ]),
            ),
            ("noResources", J::Bool(true)),
        ]);
        let f = queue_fields(&q, false);
        let names: Vec<&str> = f.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(
            names,
            [
                queue_lists::QUEUED,
                queue_lists::AWAITING,
                queue_lists::COMPLETED,
                "links",
                "noResources"
            ]
        );
        // A row is slimmed to what shows and follows it: its creation time
        // is not asked for. A row that cannot be shown is dropped.
        assert_eq!(
            f[0].1,
            J::Arr(vec![obj(vec![
                (queue_lists::NUMBER, J::num(7.)),
                (queue_lists::TITLE, J::str("Fix")),
                (queue_lists::URL, J::str("https://github.com/t/t/issues/7")),
                (queue_lists::UPDATED_AT, J::str("2026-10-02T00:00:00Z")),
            ])])
        );
        // A completed row keeps its closed date.
        let done = f[2].1.items();
        assert_eq!(
            done[0].get(queue_lists::CLOSED_AT).as_str(),
            Some("2026-10-04T00:00:00Z")
        );
        // A links object the file gives incompletely (a key of the five is
        // not there at all) gives no links; a word that is no bool gives no
        // word.
        let q = h(r#"{"queued":[],"links":{"queued":"https://a"},"noResources":"yes"}"#);
        let f = queue_fields(&q, false);
        let names: Vec<&str> = f.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, [queue_lists::QUEUED]);
        // A page the site answered with null is left out of the links and
        // hides none of the others: the object carries the pages answered.
        let q = h(
            r#"{"queued":[],"links":{"queued":"https://a","awaiting":null,"stopped":"https://b","completed":null,"all":"https://c"}}"#,
        );
        let f = queue_fields(&q, false);
        let links = f.iter().find(|(k, _)| k == "links").map(|(_, v)| v);
        assert_eq!(
            links.map(J::dump).as_deref(),
            Some(r#"{"queued":"https://a","stopped":"https://b","all":"https://c"}"#)
        );
        // A links object complete but answered with nothing at all is there,
        // carrying nothing.
        let q = h(
            r#"{"queued":[],"links":{"queued":null,"awaiting":null,"stopped":null,"completed":null,"all":null}}"#,
        );
        let f = queue_fields(&q, false);
        assert!(f.iter().any(|(k, v)| k == "links" && v.dump() == "{}"));
        // A file that holds only its time gives that time as queueTime and
        // nothing else: no lists, no links, no word (#3897).
        let f = queue_fields(&h(r#"{"generatedAt":"2026-10-17T13:58:00Z"}"#), false);
        assert_eq!(
            f,
            vec![("queueTime".to_string(), J::str("2026-10-17T13:58:00Z"))]
        );
        // A time that does not read as one gives nothing, and a file that
        // is none of these gives nothing, as on a host that never polled.
        assert!(queue_fields(&h(r#"{"generatedAt":"soon"}"#), false).is_empty());
        assert!(queue_fields(&h(r#"{"generatedAt":7}"#), false).is_empty());
        assert!(queue_fields(&h("{}"), false).is_empty());
    }

    #[test]
    fn versions_carries_the_manager_and_the_harness() {
        let v = versions(&h(r#"{"manager":{"name":"obeya","version":"v1.2.3"},
                "harness":{"name":"pi-rukas","version":"v0.14.1","commit":"0123456789abcdef0123456789abcdef01234567",
                           "image":"tehas/pi-rukas:uid1000","latest":"v0.14.2","behind":false,"detail":{"follow":"release:0"}}}"#));
        assert_eq!(v.get("manager").get("name").as_str(), Some("obeya"));
        assert_eq!(v.get("manager").get("version").as_str(), Some("v1.2.3"));
        assert_eq!(
            v.get("harness").dump(),
            r#"{"name":"pi-rukas","version":"v0.14.1","commit":"0123456789abcdef0123456789abcdef01234567","image":"tehas/pi-rukas:uid1000","latest":"v0.14.2","behind":false}"#
        );
        // Never left out: a reading that is not there is null (#1680).
        let v = versions(&h("{}"));
        assert!(v.get("manager").get("name").is_null());
        assert!(v.get("manager").get("version").is_null());
        assert_eq!(
            v.get("harness").dump(),
            r#"{"name":null,"version":null,"commit":null,"image":null,"latest":null,"behind":null}"#
        );
        // A value of another shape than the schema's is null.
        let v = versions(&h(
            r#"{"harness":{"name":"Pi Rukas","commit":"not hex","version":7,"behind":"yes"}}"#,
        ));
        assert_eq!(
            v.get("harness").dump(),
            r#"{"name":null,"version":null,"commit":null,"image":null,"latest":null,"behind":null}"#
        );
    }

    #[test]
    fn the_poll_line_says_an_interval_off_the_default() {
        let last = "poll      last 2.0 s wall, 1.5 s CPU, 0 gh".to_string();
        assert_eq!(with_interval(last.clone(), None), last);
        assert_eq!(
            with_interval(last.clone(), Some(600)),
            format!("{last}; every 600 s")
        );
        assert_eq!(
            with_interval(String::new(), Some(600)),
            "poll      every 600 s"
        );
        assert_eq!(with_interval(String::new(), None), "");
    }

    #[test]
    fn why_the_containers_gh_is_the_kits_has_its_line() {
        let d = tehas_core::testdir::TestDir::new("status-gh");
        assert_eq!(super::gh_line(d.path()), None);
        let p = tehas_core::home::Home::new(d.path()).state(tehas_core::home::State::ContainerGh);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, "{").unwrap();
        assert_eq!(super::gh_line(d.path()), None);
        std::fs::write(&p, r#"{"at":"2026-12-01T10:00:00Z","line":"the\nkit's"}"#).unwrap();
        let said = "gh        since 2026-12-01T10:00:00Z: the kit's";
        assert_eq!(super::gh_line(d.path()).as_deref(), Some(said));
    }

    #[test]
    fn only_a_factory_whose_cycles_may_merge_says_so() {
        for off in [None, Some(""), Some("0")] {
            assert_eq!(super::merge_line(off), None, "{off:?}");
        }
        let said = super::merge_line(Some("1")).unwrap();
        assert!(said.starts_with("merge     a cycle may merge"), "{said}");
    }

    #[test]
    fn a_note_owed_has_its_line() {
        let d = tehas_core::testdir::TestDir::new("status-owed");
        assert!(super::owed_lines(d.path()).is_empty());
        let p = tehas_core::owed::path(d.path(), 7);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "[]").unwrap();
        let said = super::owed_lines(d.path());
        assert_eq!(said.len(), 1);
        assert!(said[0].starts_with("owed      #7: "), "{said:?}");
        let stuck = tehas_core::owed::Owed {
            attempt: 1,
            started: None,
            note: tehas_ports::Write::Prepare,
            since: 1,
            ended: 1,
            offers: None,
            known: None,
            tried_since: Some(0),
        };
        tehas_core::owed::keep(d.path(), 7, &[stuck]).unwrap();
        let said = super::owed_lines(d.path());
        assert!(
            said[0].contains("since 1970-01-01T00:00:00Z the poll could neither"),
            "{said:?}"
        );
        assert!(!said[0].contains("sends it again"), "{said:?}");
    }

    #[test]
    fn a_cycle_waiting_to_be_finished_has_its_next_try_or_why_not() {
        use tehas_core::end_fault::EndFault;
        use tehas_ports::{Outcome, Passing, Pool, Refusal, Sent};
        // The records are replanted from typed answers, as the cycle's
        // report writes them: whose fault a failure was is the answer's,
        // never read out of words.
        let site = Outcome::Unavailable {
            why: Passing::Server,
            sent: Sent::Maybe,
        };
        let spent = Outcome::Spent {
            pool: Pool::Writes,
            until: tehas_ports::At::new(NOW),
        };
        let own = Outcome::Refused(Refusal::Invalid);
        let seen = |n, step, answer: &Outcome, at| EndFault {
            host: true,
            ..EndFault::of_outcome(n, 1, step, answer, at)
        };
        let mut push = seen(7, "push", &site, NOW - 60);
        push.tries.push(NOW - 60);
        let fresh = seen(8, "pr", &spent, NOW);
        let request_own = EndFault::of_outcome(9, 1, "pr", &own, NOW);
        let told = EndFault::of_outcome(10, 1, "push", &site, NOW);
        assert_eq!(
            end_lines(&[push, fresh, request_own, told], NOW),
            vec![
                "finish    #7: its push failed on the code host's side (the site failed; it may have been sent); the poll tries to finish it in 9 min, 1 of 3 tries made",
                "finish    #8: its pull request failed on the code host's side (the budget is spent until later); the poll finishes it at its next run, 0 of 3 tries made",
                "finish    #9: its pull request failed (refused: an input is not valid); waits for tehas:finish: the host did not see the step fail, so only tehas:finish finishes it",
                "finish    #10: its push failed (the site failed; it may have been sent); waits for tehas:finish: the host did not see the step fail, so only tehas:finish finishes it",
            ]
        );
    }

    #[test]
    fn a_planning_session_that_failed_has_its_line_and_is_no_turn_in_flight() {
        let health = h(
            r#"{"status":"pass","time":"2026-10-17T14:00:00Z","checks":{"plans":[
              {"issue":7,"turn":2,"startedAt":"2026-10-17T13:48:20Z","state":"running"},
              {"issue":8,"turn":1,"startedAt":"2026-10-17T13:00:20Z","state":"failed"},
              {"issue":9,"turn":3,"startedAt":"2026-10-17T13:58:20Z"}]}}"#,
        );
        assert_eq!(
            plan_lines(&health, NOW),
            [
                "plan      #7 turn 2 running, started 12 min ago",
                "plan      #8 turn 1 ended in error, waits for a person, started 60 min ago",
                "plan      #9 turn 3 running, started 2 min ago",
            ]
        );
        // The API's planning is the turns in flight: a failed session is not.
        assert_eq!(
            status_json(&health, NOW, false).get("planning").dump(),
            r#"[{"issue":7,"turn":2,"since":"2026-10-17T13:48:20Z"},{"issue":9,"turn":3,"since":"2026-10-17T13:58:20Z"}]"#
        );
    }

    #[test]
    fn the_hosts_starts_have_a_line_each() {
        let v =
            h(r#"{"running":[{"issue":12,"started_at":1000}],"waiting":[{"issue":14,"at":1540}]}"#);
        assert_eq!(
            host_lines_of(&v, 1600),
            [
                "start     #12 started from the host 10 min ago, running",
                "start     #14 approved from the host 60 s ago, waits for the next poll",
            ]
        );
        assert!(host_lines_of(&h(r#"{"running":[],"waiting":[]}"#), 1600).is_empty());
    }

    #[test]
    fn a_hosts_start_whose_lock_is_free_is_not_running() {
        let v = h(r#"{"running":[{"issue":12,"started_at":1000,"lock":"free"},
            {"issue":13,"started_at":1000,"lock":"held"}],"waiting":[]}"#);
        assert_eq!(
            host_lines_of(&v, 1600),
            [
                "start     #12 started from the host 10 min ago, killed before it reported: tehas stop 12 ends its record",
                "start     #13 started from the host 10 min ago, running",
            ]
        );
    }

    #[test]
    fn ages_in_seconds_minutes_and_hours() {
        assert_eq!(ago(NOW - 40, NOW), "40 s ago");
        assert_eq!(ago(NOW + 5, NOW), "0 s ago");
        assert_eq!(ago(NOW - 600, NOW), "10 min ago");
        assert_eq!(ago(NOW - 7200, NOW), "2 h ago");
        assert_eq!(age(&J::str("not a time"), NOW), "at an unknown time");
        assert_eq!(age(&J::Null, NOW), "at an unknown time");
    }

    #[test]
    fn ten_minutes_is_the_rule() {
        assert!(!stale(&h(r#"{"time":"2026-10-17T13:50:20Z"}"#), NOW));
        assert!(stale(&h(r#"{"time":"2026-10-17T13:50:19Z"}"#), NOW));
        assert!(stale(&h(r#"{"time":"yesterday"}"#), NOW));
    }

    #[test]
    fn issues_held_by_the_label_alone_are_one_line_of_what_to_do() {
        let health = h(
            r#"{"status":"pass","output":"Idle.","time":"2026-10-17T14:00:00Z",
          "checks":{"demand":{"waiting":0,"labelAlone":[7,9]}}}"#,
        );
        let lines = state_lines(&health, NOW, false, "poll      last 1 s");
        assert!(lines.contains(&"blocked   by the label alone, no blockers named: #7, #9. Each waits until an allowed account comments a `<!-- tehas:blocked by=N -->` marker on it or a person takes tehas:blocked off".to_string()), "{lines:?}");
        let many: Vec<String> = (1..=80).map(|n| n.to_string()).collect();
        assert_eq!(label_alone(&h(&format!("[{}]", many.join(",")))).len(), 50);
        assert!(label_alone(&h(r#"[7,"9"]"#)).is_empty());
        assert!(label_alone(&J::Null).is_empty());
    }

    #[test]
    fn an_issue_that_waits_for_a_ticket_nobody_here_can_see_says_so() {
        let (text, clear) = tehas_core::hold::unseen(1).unwrap();
        let health = h(&format!(
            r#"{{"status":"pass","output":"Idle.","time":"2026-10-17T14:00:00Z",
          "checks":{{"slice":{{"why":"","held":[{{"issue":7,"why":"unseen-ticket","text":"{text}","clear":"{clear}"}}]}}}}}}"#
        ));
        let lines = state_lines(&health, NOW, false, "poll      last 1 s");
        let want = "held      #7: it waits for a ticket that this factory cannot see; somebody who can see it closes it or takes the link away";
        assert!(lines.iter().any(|l| l == want), "{lines:?}");
    }

    #[test]
    fn a_reason_is_one_line() {
        assert_eq!(oneline("  a\n\n\tb\u{2028}c  "), "a b c");
    }

    /// The fault's line comes from a file the host wrote from what a container
    /// printed, so the status page does not print it raw: the one helper that
    /// cleans a person's own text for the terminal cleans it too. An escape of
    /// an ANSI sequence or an invisible override cannot repaint what a person
    /// is reading.
    #[test]
    fn the_push_line_reaches_the_terminal_as_it_was_written() {
        let health = h(
            r##"{"status":"fail","output":"The sandbox cannot push.","time":"2026-10-17T14:00:00Z","checks":{"pushFault":{"at":"2026-10-17T14:00:00Z","login":"teh\u202eas-bot","line":"denied\u001b[31mred\u202e"}}}"##,
        );
        let lines = state_lines(&health, NOW, false, "");
        assert_eq!(
            lines.last().unwrap(),
            "push      the sandbox cannot push: denied [31mred (tehas-bot)"
        );
    }

    #[test]
    fn polls_that_fail_to_read_the_queue_say_since_when() {
        // 380 s old.
        let health = h(r#"{"status":"pass","output":"Idle.","time":"2026-10-17T13:54:00Z"}"#);
        let line = |stale, count, after, two_polls| {
            let calls = adapter_fails::Recent {
                count,
                unknown_query: false,
                last: Some((NOW + after, "the adapter did not answer in time".into())),
            };
            unread_line(&health, NOW, stale, &Failing { calls, two_polls })
        };
        let says = |word: &str, timer: &str, count: usize| {
            Some(format!("factory   {word}: no poll has read the queue since 2026-10-17T13:54:00Z, 6 min ago, and nothing starts. The reason is in logs/dispatch.log{timer} Failed calls of the adapter in the last 10 min: {count}, the last: the adapter did not answer in time. Before that it said pass: Idle."))
        };
        let timer = "; where that log has no line of a poll since then, is the timer running?";
        assert_eq!(line(false, 3, 0, 300), says("warn", ".", 3));
        assert_eq!(line(false, 2, 0, 300), None);
        // A stale file: any call says it, whoever made it, and the timer is
        // asked for as well.
        assert_eq!(line(true, 3, 0, 300), says("stale", timer, 3));
        assert_eq!(line(true, 1, 0, 300), says("stale", timer, 1));
        for stale in [false, true] {
            // No two polls were due since, or every call failed before the
            // last poll that read the queue.
            assert_eq!(line(stale, 3, 0, 400), None);
            assert_eq!(line(stale, 3, -380, 300), None);
            let none = Failing::default();
            assert_eq!(unread_line(&health, NOW, stale, &none), None);
        }
        let home = Path::new("/nonexistent");
        for (every, two) in [(None, 300), (Some(60), 300), (Some(900), 1800)] {
            assert_eq!(Failing::of(home, NOW, every).two_polls, two);
        }
    }

    /// One question the industry does not know is enough, and its words stand
    /// where another call has failed since.
    #[test]
    fn a_question_the_industry_does_not_know_is_said_over_a_later_failure() {
        let health = h(r#"{"status":"pass","output":"Idle.","time":"2026-10-17T13:54:00Z"}"#);
        let calls = adapter_fails::Recent {
            count: 2,
            unknown_query: true,
            last: Some((NOW, "the adapter did not answer in time".into())),
        };
        let failing = Failing {
            calls,
            two_polls: 300,
        };
        let line = unread_line(&health, NOW, false, &failing).expect("a line");
        let words = format!(
            "in the last 10 min: 2, the last: {}. Before",
            tehas_ports::UNKNOWN_QUERY
        );
        assert!(line.contains(&words), "{line}");
    }

    #[test]
    fn the_factory_the_queue_and_what_holds_it() {
        let health = h(
            r#"{"status":"warn","output":"Paused.","time":"2026-10-17T14:00:00Z",
          "checks":{"queue":{"inLine":2,"building":0,"review":1,"stopped":0,"paused":true,"time":"2026-10-17T14:00:00Z"},
          "pause":{"flag":{"at":"2026-10-17T13:00:20Z","reason":"a\nb"}},
          "limit":{"state":"ok","cycles":1,"plan":false,"reason":"night"},
          "demand":{"refreshHold":"two in review"},
          "slice":{"why":"","held":[{"issue":7,"why":"parked","text":"its last cycle parked on `gate`","clear":"edit the body"}]}}}"#,
        );
        assert_eq!(
            state_lines(&health, NOW, false, "poll      last 1 s"),
            [
                "factory   warn: Paused. (20 s ago)",
                "poll      last 1 s",
                "queue     2 in line, 0 building, 1 in review, 0 stopped, paused (20 s ago)",
                "pause     flag, written 60 min ago: a b",
                "limit     1 cycle at once, planning off, until cleared: night",
                "refresh   held: two in review",
                "held      #7: its last cycle parked on `gate`; edit the body",
            ]
        );
        assert_eq!(
            state_lines(&health, NOW, true, "")[0],
            "factory   stale: the dispatcher last reported 20 s ago, is its timer running? It said warn: Paused."
        );
    }

    #[test]
    fn each_host_message_has_its_line_after_the_limit() {
        let health = h(
            r#"{"status":"warn","output":"Moving.","time":"2026-10-17T14:00:00Z",
          "checks":{"limit":{"state":"ok","cycles":1,"plan":true},
          "hostMessages":{"list":[{"id":"move","level":"alert","text":"Moving at 18:00","link":null,"at":"2026-10-17T13:00:00Z"},
            {"id":"x","level":"info","text":"a\u202eb\u200bc\nd","link":null,"at":"2026-10-17T13:00:00Z"}]}}}"#,
        );
        let lines = state_lines(&health, NOW, false, "");
        assert_eq!(
            lines[2..],
            [
                "limit     1 cycle at once, planning on, until cleared",
                "message   alert: Moving at 18:00",
                "message   info: abc d",
            ]
        );
    }

    #[test]
    fn stale_lists_and_failed_adapter_calls_have_their_lines() {
        let health = h(
            r#"{"status":"warn","output":"x","time":"2026-10-17T14:00:00Z","checks":{"queue":{"time":"2026-10-17T13:40:20Z","inLine":0,"building":0,"review":0,"stopped":0,"stale":["queue","completed"]},"adapter":{"on":true,"installed":true,"failed":3,"windowSeconds":600,"lastAt":"2026-10-17T13:59:20Z","last":"GitHub failed with a server error"}}}"#,
        );
        let lines = state_lines(&health, NOW, false, "");
        assert_eq!(
            &lines[1..4],
            [
                "queue     0 in line, 0 building, 0 in review, 0 stopped (20 min ago)",
                "queue     stale: queue and completed kept from an earlier read, the adapter did not answer",
                "adapter   3 failed calls in the last 10 min, the last 60 s ago: GitHub failed with a server error",
            ]
        );
        let quiet = h(
            r#"{"status":"pass","output":"x","time":"2026-10-17T14:00:00Z","checks":{"queue":{"inLine":0},"adapter":{"failed":0}}}"#,
        );
        assert_eq!(state_lines(&quiet, NOW, false, "").len(), 2);
    }

    /// A read the site refused is said as a refusal in the port's words,
    /// in one line, not as a site that did not answer.
    #[test]
    fn a_stale_list_the_site_refused_says_why() {
        let health = h(
            r#"{"status":"warn","output":"x","time":"2026-10-17T14:00:00Z","checks":{"queue":{"time":"2026-10-17T13:40:20Z","inLine":0,"building":0,"review":0,"stopped":0,"stale":["queue"],"staleWhy":"refused: an input is not valid"}}}"#,
        );
        let lines = state_lines(&health, NOW, false, "");
        assert_eq!(
            lines[2],
            "queue     stale: queue kept from an earlier read, refused: an input is not valid"
        );
    }

    #[test]
    fn a_health_file_of_the_old_name_reads_the_failed_calls_with_a_notice() {
        // A host that has not updated yet: 2.1 kept the failed calls in
        // `checks.github`. The line is the same one, and the notice says the
        // old name is still read.
        let old = h(
            r#"{"status":"warn","output":"x","time":"2026-10-17T14:00:00Z","checks":{"queue":{"inLine":0},"adapter":{"on":true,"installed":true},"github":{"failed":3,"windowSeconds":600,"lastAt":"2026-10-17T13:59:20Z","last":"GitHub failed with a server error"}}}"#,
        );
        let lines = state_lines(&old, NOW, false, "");
        assert!(
            lines.contains(&"adapter   field `checks.github` is deprecated since 2.2: use `checks.adapter`. The old name is still read; a later release ends that and says so one release ahead.".to_string()),
            "{lines:?}"
        );
        assert!(
            lines.contains(&"adapter   3 failed calls in the last 10 min, the last 60 s ago: GitHub failed with a server error".to_string()),
            "{lines:?}"
        );
    }

    #[test]
    fn a_cycle_running_ended_or_none() {
        let running =
            h(r#"{"issue":12,"running":true,"step":"develop","startedAt":"2026-10-17T13:50:20Z"}"#);
        assert_eq!(
            cycle_line(&running, NOW),
            "cycle     #12 running, step develop, started 10 min ago"
        );
        let ended = h(
            r#"{"issue":12,"running":false,"status":"handoff","step":"review","time":"2026-10-17T13:58:20Z"}"#,
        );
        assert_eq!(
            cycle_line(&ended, NOW),
            "cycle     #12 handoff at step review, 2 min ago"
        );
        assert_eq!(cycle_line(&J::Null, NOW), "cycle     none yet");
    }

    #[test]
    fn the_slice_with_room_holding_or_unknown() {
        let room = h(
            r#"{"checks":{"slice":{"why":"","room":2,"committed":4294967296,"max":21474836480,"reserve":"2g","refreshRoom":1,"time":"2026-10-17T14:00:00Z"}}}"#,
        );
        assert_eq!(
            slice_line(&room, NOW),
            "slice     room for 2 cycles (4 GiB of 20 GiB promised, reserve 2g, refresh lane 1 free, 20 s ago)"
        );
        let held = h(
            r#"{"checks":{"slice":{"why":"count","hold":"holding: two running","time":"2026-10-17T14:00:00Z"}}}"#,
        );
        assert_eq!(
            slice_line(&held, NOW),
            "slice     holding: two running (20 s ago)"
        );
        assert_eq!(
            slice_line(&h("{}"), NOW),
            "slice     unknown: no poll has reported in 10 min"
        );
    }

    #[test]
    fn the_counts_are_those_of_the_last_poll_and_null_without_them() {
        let poll = |slice: &str| h(&format!(r#"{{"checks":{{"slice":{slice}}}}}"#));
        let full = poll(&format!(
            r#"{{"why":"","{KEY_MAX_CYCLES}":4,"{KEY_SLICE_CONTAINERS}":4,"{KEY_CEILING_BYTES}":6442450944}}"#
        ));
        assert_eq!(
            capacity(full.at(&["checks", "slice"])).dump(),
            r#"{"maxCycles":4,"sliceContainers":4,"ceilingBytes":6442450944}"#
        );
        assert_eq!(
            counts_line(&full).as_deref(),
            Some("counts    at most 4 cycles, 4 containers of 6 GiB each")
        );
        let unusable = poll(&format!(
            r#"{{"why":"","{KEY_MAX_CYCLES}":1,"{KEY_SLICE_CONTAINERS}":4}}"#
        ));
        assert_eq!(
            capacity(unusable.at(&["checks", "slice"])).dump(),
            r#"{"maxCycles":1,"sliceContainers":4,"ceilingBytes":null}"#
        );
        assert_eq!(
            counts_line(&unusable).as_deref(),
            Some("counts    at most 1 cycle, 4 containers of a ceiling the slice did not give")
        );
        for old in [
            poll(r#"{"why":""}"#),
            poll(&format!(r#"{{"why":"","{KEY_MAX_CYCLES}":4}}"#)),
            poll(&format!(
                r#"{{"why":"","{KEY_MAX_CYCLES}":"4","{KEY_SLICE_CONTAINERS}":4}}"#
            )),
            h("{}"),
        ] {
            assert!(capacity(old.at(&["checks", "slice"])).is_null());
            assert_eq!(counts_line(&old), None);
        }
    }

    #[test]
    fn the_platform_a_release_or_a_checkout() {
        let out = h(
            r#"{"checks":{"platform":{"release":"v0.16.1","newest":"v0.16.2","fetchedAt":"2026-10-17T13:40:20Z"}}}"#,
        );
        assert_eq!(
            platform_line(&out, NOW).unwrap(),
            "platform  v0.16.1, v0.16.2 is out, fetched 20 min ago"
        );
        let same = h(r#"{"checks":{"platform":{"release":"v0.16.1","newest":"v0.16.1"}}}"#);
        assert_eq!(
            platform_line(&same, NOW).unwrap(),
            "platform  v0.16.1, newest v0.16.1, never fetched"
        );
        let behind = h(
            r#"{"checks":{"platform":{"commit":"cb6912a0","behind":19,"upstream":"origin/main","behindSince":"2026-10-13T00:00:00Z"}}}"#,
        );
        assert_eq!(
            platform_line(&behind, NOW).unwrap(),
            "platform  cb6912a, 19 commits behind origin/main since 2026-10-13, never fetched"
        );
        assert_eq!(platform_line(&h("{}"), NOW), None);
    }

    #[test]
    fn a_prerelease_ahead_of_the_newest_release_says_so() {
        let rc = h(r#"{"checks":{"platform":{"release":"v0.23.0-rc.2","newest":"v0.22.1"}}}"#);
        assert_eq!(
            platform_line(&rc, NOW).unwrap(),
            "platform  v0.23.0-rc.2, newest v0.22.1, the prerelease is newer, never fetched"
        );
        let out = h(r#"{"checks":{"platform":{"release":"v0.23.0-rc.2","newest":"v0.23.0"}}}"#);
        assert_eq!(
            platform_line(&out, NOW).unwrap(),
            "platform  v0.23.0-rc.2, v0.23.0 is out, never fetched"
        );
    }

    #[test]
    fn newer_compares_released_versions() {
        assert!(newer(&J::str("v0.16.2"), &J::str("v0.16.1")));
        assert!(!newer(&J::str("v0.16.1"), &J::str("v0.16.1")));
        assert!(!newer(&J::str("v0.16.2"), &J::str("v0.17.0")));
        assert!(!newer(&J::str("main"), &J::str("v0.16.1")));
        assert!(!newer(&J::str("v0.16.1"), &J::str("main")));
        assert!(newer(&J::str("v0.22.0"), &J::str("v0.22.0-rc.1")));
        assert!(!newer(&J::str("v0.22.0-rc.1"), &J::str("v0.22.0")));
        assert!(!newer(&J::str("v0.21.0"), &J::str("v0.22.0-rc.1")));
    }

    #[test]
    fn the_json_object_leaves_out_what_has_no_value() {
        let health =
            h(r#"{"status":"pass","output":"Idle.","time":"2026-10-17T14:00:00Z","checks":{}}"#);
        assert_eq!(
            status_json(&health, NOW, false).dump(),
            r#"{"api":1,"time":"2026-10-17T14:00:00Z","age":20,"stale":false,"state":"pass","reasons":[],"paused":{"local":false,"label":false},"running":[],"planning":[],"demand":null,"hold":null,"held":[],"room":null,"capacity":null,"versions":{"platform":{"release":null,"commit":null,"latest":null,"behind":null},"harness":{"name":null,"version":null,"commit":null,"image":null,"latest":null,"behind":null},"manager":{"name":null,"version":null}}}"#
        );
    }

    #[test]
    fn the_versions_are_what_health_read_and_null_where_it_read_nothing() {
        let v = |checks: &str| versions(&h(checks)).dump();
        let none = r#"{"platform":{"release":null,"commit":null,"latest":null,"behind":null},"harness":{"name":null,"version":null,"commit":null,"image":null,"latest":null,"behind":null},"manager":{"name":null,"version":null}}"#;
        assert_eq!(v("{}"), none);
        assert_eq!(v(r#"{"platform":null,"harness":null}"#), none);
        assert_eq!(
            v(
                r#"{"platform":{"release":"v0.24.0","newest":"v0.25.0","behind":0,"upstream":"releases"},
                 "harness":{"name":"pi-rukas","version":"v0.14.53","commit":"def5678","image":null,
                            "latest":"v0.14.54","behind":true,"detail":{"follow":"release:0","target":"abc1234","clone":"abc1234"}}}"#
            ),
            r#"{"platform":{"release":"v0.24.0","commit":null,"latest":"v0.25.0","behind":true},"harness":{"name":"pi-rukas","version":"v0.14.53","commit":"def5678","image":null,"latest":"v0.14.54","behind":true},"manager":{"name":null,"version":null}}"#
        );
        // A release with no newest known; a pi-rukas with commits and no
        // versions, as on a host that follows a branch.
        assert_eq!(
            v(
                r#"{"platform":{"release":"v0.25.0","newest":null,"behind":0},
                 "harness":{"name":"pi-rukas","version":null,"commit":"abc1234","image":null,"latest":null,"behind":false,"detail":{"target":"abc1234"}}}"#
            ),
            r#"{"platform":{"release":"v0.25.0","commit":null,"latest":null,"behind":null},"harness":{"name":"pi-rukas","version":null,"commit":"abc1234","image":null,"latest":null,"behind":false},"manager":{"name":null,"version":null}}"#
        );
        // A prerelease ahead of the newest release is not behind, and the
        // commit it was built from is named.
        assert_eq!(
            v(
                r#"{"platform":{"release":"v1.0.0-alpha.1","commit":"0123456789abcdef0123456789abcdef01234567","newest":"v0.30.7"}}"#
            ),
            r#"{"platform":{"release":"v1.0.0-alpha.1","commit":"0123456789abcdef0123456789abcdef01234567","latest":"v0.30.7","behind":false},"harness":{"name":null,"version":null,"commit":null,"image":null,"latest":null,"behind":null},"manager":{"name":null,"version":null}}"#
        );
        // A commit that is no text is null.
        assert_eq!(
            v(r#"{"platform":{"release":"v0.25.0","commit":7}}"#),
            r#"{"platform":{"release":"v0.25.0","commit":null,"latest":null,"behind":null},"harness":{"name":null,"version":null,"commit":null,"image":null,"latest":null,"behind":null},"manager":{"name":null,"version":null}}"#
        );
        // A prerelease ahead of the newest release is not behind.
        assert_eq!(
            v(r#"{"platform":{"release":"v0.26.0-rc.1","newest":"v0.25.0"}}"#),
            r#"{"platform":{"release":"v0.26.0-rc.1","commit":null,"latest":"v0.25.0","behind":false},"harness":{"name":null,"version":null,"commit":null,"image":null,"latest":null,"behind":null},"manager":{"name":null,"version":null}}"#
        );
        // A checkout host: no release, behind by its commit count.
        assert_eq!(
            v(r#"{"platform":{"commit":"cb6912a0","behind":19,"upstream":"origin/main"}}"#),
            r#"{"platform":{"release":null,"commit":"cb6912a0","latest":null,"behind":true},"harness":{"name":null,"version":null,"commit":null,"image":null,"latest":null,"behind":null},"manager":{"name":null,"version":null}}"#
        );
        assert_eq!(
            v(r#"{"platform":{"commit":"cb6912a0","behind":0,"upstream":"origin/main"}}"#),
            r#"{"platform":{"release":null,"commit":"cb6912a0","latest":null,"behind":false},"harness":{"name":null,"version":null,"commit":null,"image":null,"latest":null,"behind":null},"manager":{"name":null,"version":null}}"#
        );
    }

    #[test]
    fn a_read_only_health_file_makes_the_object_say_read_only() {
        let health = h(
            r#"{"status":"pass","output":"Idle.","time":"2026-10-17T14:00:00Z","checks":{"readOnly":true}}"#,
        );
        assert_eq!(
            status_json(&health, NOW, false).get("readOnly"),
            &J::Bool(true)
        );
        let other = h(r#"{"status":"pass","time":"2026-10-17T14:00:00Z","checks":{}}"#);
        assert!(status_json(&other, NOW, false).get("readOnly").is_null());
    }

    #[test]
    fn a_running_row_carries_the_words_of_the_view_and_last_shares_its_shape() {
        let health = h(
            r#"{"status":"pass","output":"Working.","time":"2026-10-17T14:00:00Z","checks":{
                "cycles":[
                  {"issue":12,"running":true,"status":"running","step":"review",
                   "startedAt":"2026-10-17T11:20:00Z","time":"2026-10-17T13:58:00Z",
                   "attempt":3,"how":"approved","by":"alice",
                   "statusText":"Reviewing.","console":"console-12.txt"},
                  {"issue":15,"running":true,"startedAt":"2026-10-17T13:59:00Z","how":"hand"}],
                "last":{"issue":11,"running":false,"status":"merged","step":"end",
                        "startedAt":"2026-10-17T09:05:00Z","time":"2026-10-17T11:15:00Z",
                        "attempt":2,"how":"approved","by":"alice",
                        "statusText":"Merged.","console":"console-11.txt"}
            }}"#,
        );
        let said = status_json(&health, NOW, false);
        let running = answer("running-answer.json");
        assert_eq!(said.get("running").dump(), running.trim_end());
        let last = answer("last-answer.json");
        assert_eq!(said.get("last").dump(), last.trim_end());
        // A health file that names no last leaves the key out, as before.
        let other = h(r#"{"status":"pass","time":"2026-10-17T14:00:00Z","checks":{"cycles":[]}}"#);
        assert!(status_json(&other, NOW, false).get("last").is_null());
    }

    #[test]
    fn the_queue_file_of_a_read_only_instance_gives_the_starts_beside_read_only() {
        let q = h(
            r#"{"generatedAt":"2026-10-17T13:58:00Z","readOnly":{"on":true,"starts":[
                {"issue":7,"how":"cycle","at":"2026-10-16T15:00:00Z","workspace":"factory-7",
                 "change":{"title":"A fix","branch":"v2/a-fix","body":"Why.","extra":"gone"}},
                {"issue":9,"how":"refresh","at":"2026-10-17T08:00:00Z"},
                {"how":"cycle"},
                "not a row"
            ]}}"#,
        );
        let f = queue_fields(&q, true);
        assert_eq!(
            f.iter()
                .find(|(k, _)| k == "starts")
                .map(|(_, v)| v.dump())
                .as_deref(),
            Some(
                r#"[{"issue":7,"how":"cycle","at":"2026-10-16T15:00:00Z","workspace":"factory-7","change":{"title":"A fix","branch":"v2/a-fix","body":"Why."}},{"issue":9,"how":"refresh","at":"2026-10-17T08:00:00Z"}]"#
            )
        );
        // The table follows what health says, not the queue file's own
        // word: the same file on an instance that is not read-only gives
        // no starts (#4080).
        assert!(queue_fields(&q, false).iter().all(|(k, _)| k != "starts"));
        // A queue file that is none of these gives nothing, as on a host
        // that never polled; a missing one (null) and one of another shape
        // are no file at all for this table (#4080).
        for q in [
            h(r#"{"generatedAt":"2026-10-17T13:58:00Z"}"#),
            J::Null,
            h(r#"["not","an","object"]"#),
            h(r#""read only, says the file""#),
            h(r#"{"readOnly":{"on":true,"starts":"not a list"}}"#),
            h(r#"{"readOnly":{"on":true,"starts":{"issue":7}}}"#),
        ] {
            assert!(
                queue_fields(&q, true).iter().all(|(k, _)| k != "starts"),
                "{}",
                q.dump()
            );
        }
        // The queue file's own word asks for nothing the health record
        // refuses: a section whose `on` says false still gives its rows
        // when the instance is read-only, for rows is all the word holds.
        let f = queue_fields(
            &h(r#"{"readOnly":{"on":false,"starts":[{"issue":7,"how":"cycle"}]}}"#),
            true,
        );
        assert_eq!(
            f.iter()
                .find(|(k, _)| k == "starts")
                .map(|(_, v)| v.dump())
                .as_deref(),
            Some(r#"[{"issue":7,"how":"cycle"}]"#)
        );
    }

    #[test]
    fn start_rows_keep_the_issue_and_how_limits() {
        for row in [
            h(r#"{"issue":0,"how":"cycle"}"#),
            h(r#"{"issue":-1,"how":"cycle"}"#),
            h(r#"{"issue":1.5,"how":"cycle"}"#),
            h(r#"{"issue":1,"how":""}"#),
            h(&format!(r#"{{"issue":1,"how":"{}"}}"#, "x".repeat(41))),
            h(&format!(r#"{{"issue":1,"how":"{}"}}"#, "é".repeat(41))),
        ] {
            assert!(start_row(&row).is_none(), "{}", row.dump());
        }
        for row in [
            h(r#"{"issue":1,"how":"x"}"#),
            h(&format!(r#"{{"issue":1,"how":"{}"}}"#, "x".repeat(40))),
            h(&format!(r#"{{"issue":1,"how":"{}"}}"#, "é".repeat(40))),
        ] {
            assert!(start_row(&row).is_some(), "{}", row.dump());
        }
    }

    #[test]
    fn start_rows_keep_the_workspace_and_change_limits() {
        let empty = start_row(&h(r#"{"issue":7,"how":"cycle","workspace":""}"#)).unwrap();
        assert!(empty.get("workspace").is_null());
        let with_body = |body: String| {
            start_row(&obj(vec![
                ("issue", J::num(7.)),
                ("how", J::str("cycle")),
                (
                    "change",
                    obj(vec![
                        ("title", J::str("A fix")),
                        ("branch", J::str("v2/a-fix")),
                        ("body", J::str(&body)),
                    ]),
                ),
            ]))
            .unwrap()
        };
        let exact = with_body("é".repeat(4000));
        assert_eq!(
            exact
                .get("change")
                .get("body")
                .as_str()
                .map(|body| body.chars().count()),
            Some(4000)
        );
        let over = with_body("x".repeat(4001));
        assert!(over.get("change").is_null());
    }

    #[test]
    fn the_adapter_is_said_on_or_on_and_not_installed_with_the_reason() {
        let with = |check: &str| {
            let text = format!(
                r#"{{"status":"pass","output":"Idle.","time":"2026-10-17T14:00:00Z","checks":{{"adapter":{check}}}}}"#
            );
            state_lines(&h(&text), NOW, false, "")
        };
        let reason = tehas_core::features::ADAPTER_LEFT_OUT;
        let out = with(&format!(
            r#"{{"on":true,"installed":false,"reason":"{reason}"}}"#
        ));
        assert!(out.contains(&format!("adapter   {reason}")), "{out:?}");
        // The reason is the release's own, not the file's.
        let out = with(r#"{"on":true,"installed":false,"reason":"\u001b[2Jx"}"#);
        assert!(out.contains(&format!("adapter   {reason}")), "{out:?}");
        let out = with(r#"{"on":true,"installed":true}"#);
        assert!(out.contains(&"adapter   on".to_string()), "{out:?}");
        for other in ["null", r#"{"on":"yes"}"#] {
            let out = with(other);
            assert!(!out.iter().any(|l| l.starts_with("adapter")), "{out:?}");
        }
    }

    #[test]
    fn the_test_variable_is_a_line_and_a_field_only_where_health_says_it() {
        let lab = h(
            r#"{"status":"warn","output":"A lab build.","time":"2026-10-17T14:00:00Z","checks":{"testFeatures":{"read":true,"features":["work-orders","lean",7]}}}"#,
        );
        assert_eq!(
            status_json(&lab, NOW, false).get("testFeatures").dump(),
            r#"{"read":true,"features":["work-orders","lean"],"lab":false}"#
        );
        assert!(state_lines(&lab, NOW, false, "").contains(
            &"features  a lab build: TEHAS_TEST_FEATURES names work-orders, lean, still being built"
                .to_string()
        ));
        let release = h(
            r#"{"status":"warn","output":"x","time":"2026-10-17T14:00:00Z","checks":{"testFeatures":{"read":false,"features":[]}}}"#,
        );
        assert!(state_lines(&release, NOW, false, "").contains(
            &"features  TEHAS_TEST_FEATURES is set and this build does not read it: take it out"
                .to_string()
        ));
        let unset = h(
            r#"{"status":"warn","output":"A lab build.","time":"2026-10-17T14:00:00Z","checks":{"testFeatures":{"read":true,"features":[],"lab":true}}}"#,
        );
        assert_eq!(
            status_json(&unset, NOW, false).get("testFeatures").dump(),
            r#"{"read":true,"features":[],"lab":true}"#
        );
        assert!(state_lines(&unset, NOW, false, "").contains(
            &"features  a lab build: TEHAS_TEST_FEATURES names no building feature".to_string()
        ));
        for other in [
            r#"{"status":"pass","time":"2026-10-17T14:00:00Z","checks":{}}"#,
            r#"{"status":"pass","time":"2026-10-17T14:00:00Z","checks":{"testFeatures":{"read":"yes"}}}"#,
        ] {
            let other = h(other);
            assert!(status_json(&other, NOW, false)
                .get("testFeatures")
                .is_null());
            assert!(!state_lines(&other, NOW, false, "")
                .iter()
                .any(|l| l.starts_with("features")));
        }
    }

    /// #5759: another limit is marked with the time it was set. The end of a
    /// limit is no part of the question: moved or passed, it is the same one.
    #[test]
    fn a_limit_is_marked_when_the_one_in_force_is_another() {
        const SET: &str = "2026-10-17T14:00:10Z";
        let file = |cycles: u8, plan: bool, until: &str, reason: &str| {
            format!(
                r#"{{"v":1,"cycles":{cycles},"plan":{plan},"until":{until},"reason":{reason},"set":"{SET}"}}"#
            )
        };
        let (end, later) = (r#""2026-10-17T14:05:00Z""#, r#""2026-10-17T15:00:00Z""#);
        let night = r#""night""#;
        let one = file(1, false, end, night);
        let marked = format!(r#"{{"outdated":true,"changedAt":"{SET}"}}"#);
        let (marked, bare) = (marked.as_str(), r#"{"outdated":true}"#);
        let shown = r#"{"state":"ok","cycles":1,"plan":false,"until":"2026-10-17T14:05:00Z","reason":"night"}"#;
        let expired = &shown.replace("ok", "expired");
        let bare_of_reason = &shown.replace(r#","reason":"night""#, "");
        let (none, unreadable) = (r#"{"state":"none"}"#, r#"{"state":"unreadable"}"#);
        for (shown, there, want) in [
            // The same limit: as it was, renewed, with no end, and run out.
            (shown, one.clone(), "{}"),
            (shown, file(1, false, later, night), "{}"),
            (shown, file(1, false, "null", night), "{}"),
            (
                shown,
                file(1, false, r#""2026-10-17T13:00:00Z""#, night),
                "{}",
            ),
            (bare_of_reason, file(1, false, end, "null"), "{}"),
            // Read as expired: still so, and in force again by a renewal.
            (
                expired,
                file(1, false, r#""2026-10-17T13:00:00Z""#, night),
                "{}",
            ),
            (expired, file(1, false, later, night), bare),
            (expired, file(1, false, "null", night), bare),
            (expired, file(2, false, later, night), marked),
            // Another limit, by each of its parts.
            (shown, file(2, false, end, night), marked),
            (shown, file(1, true, end, night), marked),
            (shown, file(1, false, end, r#""day""#), marked),
            (shown, file(1, false, end, "null"), marked),
            (bare_of_reason, one.clone(), marked),
            (none, one.clone(), marked),
            (unreadable, one.clone(), marked),
            // One written before tehas kept the time, or by hand.
            (shown, r#"{"v":1,"cycles":2,"plan":false}"#.into(), bare),
            (
                shown,
                r#"{"v":1,"cycles":1,"plan":false,"reason":"night"}"#.into(),
                "{}",
            ),
            // A file that is no limit, and one that stays none.
            (shown, "cut off".into(), bare),
            (unreadable, "cut off".into(), "{}"),
            // A health file of a release that wrote no limit says nothing.
            ("null", one.clone(), "{}"),
        ] {
            let read = tehas_core::limit::parse(there.as_bytes(), NOW);
            let marks = limit_marks(&J::parse(shown).unwrap(), &read);
            assert_eq!(J::Obj(marks).dump(), want, "{shown} {there}");
        }
        // A cleared limit leaves no file.
        for (shown, want) in [(shown, bare), (none, "{}")] {
            let marks = limit_marks(&J::parse(shown).unwrap(), &Limit::of("none"));
            assert_eq!(J::Obj(marks).dump(), want, "{shown}");
        }
    }

    #[test]
    fn the_json_limit_keeps_its_order_without_the_reason() {
        let health = h(
            r#"{"status":"warn","checks":{"limit":{"state":"ok","cycles":1,"plan":true,"reason":"x"}}}"#,
        );
        let v = status_json(&health, NOW, true);
        assert_eq!(
            v.get("limit").dump(),
            r#"{"state":"ok","cycles":1,"plan":true}"#
        );
        assert_eq!(v.get("reasons").dump(), r#"[""]"#);
    }

    #[test]
    fn a_running_cycle_says_where_its_step_is_as_far_as_it_is_known() {
        let health = h(r#"{"status":"pass","checks":{"cycles":[
              {"issue":12,"startedAt":"2026-10-17T13:50:20Z","step":"lens-review","stepNumber":7,"stepTotal":9,"round":2,"roundLimit":3,"stepSince":"2026-10-17T13:58:00Z"},
              {"issue":13,"startedAt":"2026-10-17T13:50:20Z","step":"develop","stepNumber":"7","stepSince":"soon"},
              {"issue":14,"startedAt":"2026-10-17T13:50:20Z","step":null}]}}"#);
        assert_eq!(
            status_json(&health, NOW, false).get("running").dump(),
            r#"[{"issue":12,"since":"2026-10-17T13:50:20Z","progress":{"step":"lens-review","stepNumber":7,"stepTotal":9,"round":2,"roundLimit":3,"stepSince":"2026-10-17T13:58:00Z"}},{"issue":13,"since":"2026-10-17T13:50:20Z","progress":{"step":"develop"}},{"issue":14,"since":"2026-10-17T13:50:20Z"}]"#
        );
    }

    // Harm: a program takes an empty list for an idle factory while a cycle
    // runs, and updates or stops the host.
    #[test]
    fn the_running_cycles_are_said_to_be_all_only_when_that_is_known() {
        let known = |checks: &str, stale: bool| {
            let health = h(&format!(r#"{{"status":"warn","checks":{{{checks}}}}}"#));
            let said = status_json(&health, NOW, stale);
            let J::Obj(fields) = &said else {
                panic!("no object: {}", said.dump())
            };
            fields
                .iter()
                .find(|(k, _)| k == "runningKnown")
                .map(|(_, v)| v.dump())
        };
        let (yes, no) = (Some("true".to_string()), Some("false".to_string()));
        let one = r#""cycles":[{"issue":12}]"#;
        for (checks, want) in [
            (r#""cycles":[],"unknown":[]"#.to_string(), &yes),
            (format!(r#"{one},"unknown":[]"#), &yes),
            (format!(r#"{one},"unknown":["queue","demand"]"#), &yes),
            (r#""cycles":[],"unknown":["cycles"]"#.to_string(), &no),
            (format!(r#"{one},"unknown":["queue","cycles"]"#), &no),
            // A factory before 2.4 does not say.
            (r#""cycles":[]"#.to_string(), &None),
            (one.to_string(), &None),
            // Said in a way that is not known.
            (r#""cycles":[],"unknown":null"#.to_string(), &None),
            (r#""cycles":[],"unknown":{}"#.to_string(), &None),
            (r#""cycles":[],"unknown":"cycles""#.to_string(), &None),
            (r#""cycles":[],"unknown":["later"]"#.to_string(), &None),
            // A cycle that is no row of the answer, and no list of them.
            (
                r#""cycles":[{"issue":12},{"issue":0}],"unknown":[]"#.to_string(),
                &None,
            ),
            (r#""cycles":null,"unknown":[]"#.to_string(), &None),
            (r#""unknown":[]"#.to_string(), &None),
        ] {
            assert_eq!(&known(&checks, false), want, "{checks}");
            assert_eq!(known(&checks, true), None, "stale: {checks}");
        }
        // A time well ahead is that of a clock that was set back since.
        for (time, want) in [(NOW + AHEAD, Some(true)), (NOW + AHEAD + 1, None)] {
            let time = tehas_core::time::iso(time);
            let health = h(&format!(
                r#"{{"status":"pass","time":"{time}","checks":{{"cycles":[],"unknown":[]}}}}"#
            ));
            let said = status_json(&health, NOW, false);
            assert_eq!(
                said.get("runningKnown").dump(),
                want.map_or("null".into(), |w: bool| w.to_string()),
                "{time}"
            );
        }
    }

    /// A running cycle's id, how and by (T11.5), from the health file's
    /// attempt, how and by; an attempt the file does not hold gives no id,
    /// and a cycle run by hand no `by`.
    #[test]
    fn a_running_cycle_says_its_id_how_and_by() {
        let health = h(r#"{"status":"pass","checks":{"cycles":[
              {"issue":12,"startedAt":"2026-10-17T13:50:20Z","attempt":3,"how":"approved","by":"alice"},
              {"issue":13,"startedAt":"2026-10-17T13:50:20Z","attempt":1,"how":"hand"},
              {"issue":14,"startedAt":"2026-10-17T13:50:20Z","attempt":"2","how":7}]}}"#);
        assert_eq!(
            status_json(&health, NOW, false).get("running").dump(),
            r#"[{"issue":12,"cycle":"12-3","since":"2026-10-17T13:50:20Z","how":"approved","by":"alice","attempt":3},{"issue":13,"cycle":"13-1","since":"2026-10-17T13:50:20Z","how":"hand","attempt":1},{"issue":14,"since":"2026-10-17T13:50:20Z"}]"#
        );
    }

    /// A running cycle always says `since`: a start the file leaves out,
    /// nulls, or holds of another shape is said as null, which the schema
    /// now allows beside the date-time string. A row is never left out and
    /// the field is never omitted, as the contract keeps an existing field.
    #[test]
    fn a_running_cycle_says_since_null_when_the_start_cannot_be_read() {
        let health = h(r#"{"status":"pass","checks":{"cycles":[
              {"issue":12},
              {"issue":13,"startedAt":null},
              {"issue":14,"startedAt":"soon"},
              {"issue":15,"startedAt":1760709020},
              {"issue":16,"startedAt":"2026-10-17T13:50:20Z"}],
            "last":{"issue":11,"startedAt":"soon"}}}"#);
        let said = status_json(&health, NOW, false);
        assert_eq!(
            said.get("running").dump(),
            r#"[{"issue":12,"since":null},{"issue":13,"since":null},{"issue":14,"since":null},{"issue":15,"since":null},{"issue":16,"since":"2026-10-17T13:50:20Z"}]"#
        );
        // The last start shares the running row's shape, so it says null too.
        assert_eq!(said.get("last").dump(), r#"{"issue":11,"since":null}"#);
    }

    /// The copies keep the limits the schema declares for their fields
    /// (#4080): a number that is no whole number at least one is not
    /// copied, a word that says nothing is not copied, and a row whose
    /// number the contract cannot carry is no row at all. A last that is
    /// no row is no field either, so the answer never says last null.
    #[test]
    fn the_copies_keep_the_limits_the_schema_declares() {
        let health = h(r#"{"status":"pass","checks":{"cycles":[
              {"issue":12,"startedAt":"2026-10-17T13:50:20Z","attempt":0},
              {"issue":13,"startedAt":"2026-10-17T13:50:20Z","attempt":-2},
              {"issue":14,"startedAt":"2026-10-17T13:50:20Z","attempt":1.5},
              {"issue":15,"startedAt":"2026-10-17T13:50:20Z","status":"","console":""},
              {"issue":16,"startedAt":"2026-10-17T13:50:20Z","status":"running","statusText":"","console":"c-16.txt"},
              {"issue":17,"startedAt":"2026-10-17T13:50:20Z","statusText":""},
              {"issue":0,"startedAt":"2026-10-17T13:50:20Z"},
              {"issue":-1,"startedAt":"2026-10-17T13:50:20Z"},
              {"issue":3.5,"startedAt":"2026-10-17T13:50:20Z"},
              {"startedAt":"2026-10-17T13:50:20Z","attempt":2},
              {"issue":null,"startedAt":"2026-10-17T13:50:20Z"},
              {"issue":"7","startedAt":"2026-10-17T13:50:20Z"}]}}"#);
        assert_eq!(
            status_json(&health, NOW, false).get("running").dump(),
            r#"[{"issue":12,"since":"2026-10-17T13:50:20Z"},{"issue":13,"since":"2026-10-17T13:50:20Z"},{"issue":14,"since":"2026-10-17T13:50:20Z"},{"issue":15,"since":"2026-10-17T13:50:20Z"},{"issue":16,"since":"2026-10-17T13:50:20Z","status":"running","statusText":"","console":"c-16.txt"},{"issue":17,"since":"2026-10-17T13:50:20Z","statusText":""}]"#
        );
        // The last start is said in the same shape, so its number carries
        // the same weight: a last the contract cannot carry leaves the key
        // out, and the answer never holds a last that is null.
        let keys = |v: &J| -> Vec<String> {
            match v {
                J::Obj(o) => o.iter().map(|(k, _)| k.clone()).collect(),
                _ => vec![],
            }
        };
        let good = h(
            r#"{"status":"pass","checks":{"last":{"issue":18,"startedAt":"2026-10-17T09:00:00Z","attempt":2}}}"#,
        );
        assert_eq!(
            status_json(&good, NOW, false).get("last").dump(),
            r#"{"issue":18,"cycle":"18-2","since":"2026-10-17T09:00:00Z","attempt":2}"#
        );
        for last in [
            r#"{"issue":0,"startedAt":"2026-10-17T09:00:00Z"}"#,
            r#"{"startedAt":"2026-10-17T09:00:00Z"}"#,
            r#"{"issue":null,"startedAt":"2026-10-17T09:00:00Z"}"#,
            r#"{"issue":"7","startedAt":"2026-10-17T09:00:00Z"}"#,
        ] {
            let said = status_json(
                &h(&format!(
                    r#"{{"status":"pass","checks":{{"last":{last}}}}}"#
                )),
                NOW,
                false,
            );
            assert!(
                !keys(&said).contains(&"last".to_string()),
                "the answer names a last it cannot carry: {}",
                said.dump()
            );
        }
    }

    #[test]
    fn the_previews_are_the_pull_requests_of_the_list_with_an_address_only_while_serving() {
        let list = h(r#"{"generatedAt":"2026-10-17T14:00:00Z","previews":[
              {"number":null,"name":"main","state":"serving","address":"https://uat-main.example.org/"},
              {"number":31,"state":"serving","reason":"","title":"T","url":"u","address":"https://uat-31.example.org/"},
              {"number":30,"state":"no-space","reason":"Low on disk.","address":null},
              {"number":29,"state":"building","address":"uat-29"},
              {"number":26,"state":"build-failed","address":"https://uat-26.example.org/"},
              {"number":28,"state":""},
              {"number":"27","state":"serving"}]}"#);
        assert_eq!(
            previews(&list).unwrap().dump(),
            r#"[{"number":31,"state":"serving","url":"https://uat-31.example.org/"},{"number":30,"state":"no-space"},{"number":29,"state":"building"},{"number":26,"state":"build-failed"}]"#
        );
        assert_eq!(previews(&h(r#"{"previews":[]}"#)).unwrap().dump(), "[]");
        assert!(previews(&h("{}")).is_none());
    }
}
