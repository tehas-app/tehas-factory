//! The tag gate of the RipHub plan, measures 1 to 6: a beta and later are
//! refused without the fixture proof of the neutral adapter host and a
//! complete live ledger; a release candidate and a final are refused
//! further while the built-in code host crate stands in the console
//! workspace, the head's own counter refuses the head (its count ceiling
//! and the exception rows of the packages that still name the code host),
//! or the red list holds a row. An alpha carries no extra refusal. Every
//! read is of the tree at the head being tagged; the counter's run is
//! handed in by the caller.

use super::needs_proofs;
use tehas_core::call::Ran;
use tehas_core::version::Stage as Pre;

/// The live ledger of measure 5: one row per site-interface method, the
/// day it was first served live, empty until it has been.
const LEDGER: &str = ".tehas/riphub-live-ledger.tsv";
/// The rows of the calls that only the industry makes, proven at the
/// industry's beta.1: a beta asks this file to stand, a release candidate
/// and a final ask it whole.
const LEDGER_INDUSTRY: &str = ".tehas/riphub-live-ledger-industry.tsv";
const LEDGER_HEADER: &str = "method\tfirst_served_day";
/// The fixture proof of measure 4a, one key=value line each: written by
/// the neutral-host work when the fixture component that is not the
/// built-in one has loaded and been gated by a host that names no paths,
/// query list or plugin name of it.
const PROOF: &str = ".tehas/riphub-neutral.proof";
const PROOF_KEYS: [&str; 4] = ["fixture", "digest", "host", "day"];
/// The counter of measure 2, run from its blob at the head with `--gate`:
/// it refuses a count ceiling that is not the head's measurement, and a
/// package still counted without its row of exceptions.
pub const COUNTER: &str = "scripts/riphub-count.py";
/// The red test targets of the alpha stage; its tolerated rows are
/// cut-ledger entries, gone before a freeze tag.
const RED_LIST: &str = ".tehas/riphub-red.list";
const WORKSPACE: &str = "console/Cargo.toml";
/// The directory of the built-in code host crate, as the workspace lists
/// it while measure 1 is unmet.
const BUILT_IN: &str = "github";
/// How many lacking or red rows a refusal names before counting.
const NAMED_MAX: usize = 5;

/// Why the head does not hold the release measures at this stage, one
/// line per unmet reading. An alpha asks nothing; a beta asks the fixture
/// proof of measure 4a, the complete factory ledger of measure 5, and the
/// industry ledger to stand; the kinds the proofs bind ask further that
/// the built-in code host crate has left the console workspace (measure
/// 1), that the head's counter holds the head (measure 2, [`count_whys`]),
/// that the red list holds nothing, and that the industry ledger is whole
/// too. `read` gives the blob of one path at the head being tagged; `count`
/// runs the counter's text with `--gate` on the head and is called only for
/// those kinds; `today` is the UTC day, YYYY-MM-DD.
pub fn measure_whys(
    read: impl Fn(&str) -> Option<Vec<u8>>,
    count: impl FnOnce(&str) -> Ran,
    today: &str,
    pre: Option<Pre>,
) -> Vec<String> {
    if pre == Some(Pre::Alpha) {
        return Vec::new();
    }
    // A file whose bytes are not UTF-8 reads as lines that are not one.
    let text = |path: &str| read(path).map(|b| String::from_utf8_lossy(&b).into_owned());
    let mut whys = proof_fault(text(PROOF), today)
        .into_iter()
        .chain(ledger_gap(LEDGER, text(LEDGER)))
        .chain(industry_gap(text(LEDGER_INDUSTRY), needs_proofs(pre)))
        .collect::<Vec<_>>();
    // A release candidate and a final read the rest of what the head shows.
    if !needs_proofs(pre) {
        return whys;
    }
    whys.extend(built_in_held(text(WORKSPACE)));
    whys.extend(count_whys(text(COUNTER), count));
    whys.extend(red_list_refusal(text(RED_LIST)));
    whys
}

/// What the head's counter refuses at the head: each line it printed is one
/// refusal. A counter missing at the head, one that could not run (no
/// python3, out of time), and one that could not measure (exit 2 or 64)
/// are one refusal each, which says so.
pub fn count_whys(script: Option<String>, count: impl FnOnce(&str) -> Ran) -> Vec<String> {
    let Some(script) = script else {
        return vec![format!(
            "the head has no {COUNTER}: measure 2 is held by the head's own counter, run with --gate"
        )];
    };
    let ran = count(&script);
    let said = || {
        ran.err
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("it said nothing")
            .to_string()
    };
    let lines = || {
        ran.out
            .lines()
            .map(str::trim_end)
            .filter(|l| !l.trim().is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>()
    };
    match ran.status {
        _ if ran.unread => vec![format!(
            "the count gate of measure 2 could not read the answer of {COUNTER} of the head: {}",
            said()
        )],
        None => vec![format!(
            "the count gate of measure 2 could not run {COUNTER} of the head under python3: {}",
            said()
        )],
        Some(0) => lines(),
        Some(1) if !lines().is_empty() => lines(),
        Some(n) => vec![format!(
            "{COUNTER} of the head could not measure the head (exit {n}): {}",
            said()
        )],
    }
}

/// Why the live ledger at `path` does not stand complete, or None: the
/// file must be there, carry the header the live-run script writes, and
/// hold a day on every row. A refusal names its file, the first rows that
/// lack their day, and says how many there are.
pub fn ledger_gap(path: &str, ledger: Option<String>) -> Option<String> {
    let Some(text) = ledger else {
        return Some(format!(
            "the head has no {path}: the live ledger of measure 5 is complete only when every row holds the day its method was first served live"
        ));
    };
    let mut lines = text.lines();
    if lines.next() != Some(LEDGER_HEADER) {
        return Some(format!(
            "the live ledger {path} at the head does not start with its header line, a method name, a tab and the day it was served"
        ));
    }
    let lacking: Vec<&str> = lines
        .filter(|l| !l.trim().is_empty())
        .filter(|l| {
            !l.split_once('\t')
                .is_some_and(|(_, day)| !day.trim().is_empty())
        })
        .map(|l| l.split('\t').next().unwrap_or(l))
        .collect();
    if lacking.is_empty() {
        return None;
    }
    Some(format!(
        "the live ledger {path} at the head has {} without a first served day, starting with {}",
        counted(lacking.len()),
        naming(&lacking)
    ))
}

/// Why the industry ledger does not stand, or None. Its rows are the calls
/// that only the industry makes, proven at the industry's beta.1: a beta
/// asks only that the file is there with its header, its rows may stand
/// undated; `whole`, a release candidate and a final, asks it as the
/// factory ledger is asked.
fn industry_gap(file: Option<String>, whole: bool) -> Option<String> {
    let Some(text) = file else {
        return Some(format!(
            "the head has no {LEDGER_INDUSTRY}: its rows are the calls that only the industry makes, proven at the industry's beta.1"
        ));
    };
    if whole {
        return ledger_gap(LEDGER_INDUSTRY, Some(text));
    }
    match text.lines().next() {
        Some(LEDGER_HEADER) => None,
        _ => Some(format!(
            "the live ledger {LEDGER_INDUSTRY} at the head does not start with its header line, a method name, a tab and the day it was served"
        )),
    }
}

/// Why the fixture proof of measure 4a is unmet, or None. An absent proof
/// reports the measure unmet; its content is not invented here. A malformed
/// proof is refused with its reason: a line that is not key=value, an
/// unknown key, a key on two lines, an empty value, a digest that is not 64
/// lowercase hex characters, or a day that is no UTC day up to today.
/// `today` is the UTC day, YYYY-MM-DD.
pub fn proof_fault(proof: Option<String>, today: &str) -> Option<String> {
    let Some(text) = proof else {
        return Some(format!(
            "the head has no {PROOF}: measure 4a, the foreign fixture loaded and gated by a neutral adapter host, is unmet"
        ));
    };
    let mut held: Vec<(&str, &str)> = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let Some((key, value)) = line.split_once('=') else {
            return Some(format!(
                "the fixture proof at the head has a line that is not key=value: {line}"
            ));
        };
        let (key, value) = (key.trim(), value.trim());
        if !PROOF_KEYS.contains(&key) {
            return Some(format!(
                "the fixture proof at the head has an unknown key {key}"
            ));
        }
        if value.is_empty() {
            return Some(format!(
                "the fixture proof at the head gives no value for {key}"
            ));
        }
        if held.iter().any(|(k, _)| *k == key) {
            return Some(format!(
                "the fixture proof at the head names {key} on two lines"
            ));
        }
        held.push((key, value));
    }
    for key in PROOF_KEYS {
        let Some((_, value)) = held.iter().find(|(k, _)| *k == key) else {
            return Some(format!(
                "the fixture proof at the head has no line for {key}"
            ));
        };
        if key == "digest" && !is_digest(value) {
            return Some(format!(
                "the digest in the fixture proof at the head is not 64 lowercase hex characters: {value}"
            ));
        }
        if key == "day" && !is_day_up_to(value, today) {
            return Some(format!(
                "the day in the fixture proof at the head is not a UTC day up to today: {value}"
            ));
        }
    }
    None
}

/// A sha256: 64 lowercase hex characters.
fn is_digest(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// A UTC day of its shape that is `today` or came before it.
fn is_day_up_to(day: &str, today: &str) -> bool {
    let b = day.as_bytes();
    b.len() == 10
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..].iter().all(u8::is_ascii_digit)
        && day <= today
}

/// Why the built-in code host crate still stands in the console workspace,
/// or None; measure 1 asks that it is not a member.
pub fn built_in_held(manifest: Option<String>) -> Option<String> {
    let Some(text) = manifest else {
        return Some(format!(
            "the head has no {WORKSPACE}: the gate cannot see whether the built-in code host crate has left the workspace"
        ));
    };
    if workspace_members(&text).iter().any(|m| m == BUILT_IN) {
        return Some(format!(
            "{WORKSPACE} at the head still lists the built-in code host crate among the members of the workspace: measure 1 is unmet"
        ));
    }
    None
}

/// The paths of a workspace manifest's member lists: the items of its
/// members and default-members arrays, in order.
pub fn workspace_members(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or(line).trim();
        let (line, closing) = match line.strip_suffix(']') {
            Some(rest) if inside => (rest, true),
            _ => (line, false),
        };
        if inside {
            out.extend(split_members(line));
            inside = !closing;
            continue;
        }
        if !matches!(
            line.split('=').next().map(str::trim),
            Some("members" | "default-members")
        ) {
            continue;
        }
        match line.find('[').map(|i| &line[i + 1..]) {
            Some(after) => match after.strip_suffix(']') {
                Some(rest) => out.extend(split_members(rest)),
                None => {
                    out.extend(split_members(after));
                    inside = true;
                }
            },
            None => continue,
        }
    }
    out
}

/// The quoted paths of one stretch of a member array.
fn split_members(stretch: &str) -> impl Iterator<Item = String> + '_ {
    stretch
        .split(',')
        .map(|p| p.trim().trim_matches('"').trim().to_string())
        .filter(|p| !p.is_empty())
}

/// Why the red list is not empty, or None. Its lines are read as rows,
/// comments allowed; any row refuses a freeze tag. An absent list holds
/// nothing and refuses nothing.
pub fn red_list_refusal(list: Option<String>) -> Option<String> {
    let rows: Vec<&str> = list
        .as_deref()
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .collect();
    if rows.is_empty() {
        return None;
    }
    Some(format!(
        "{RED_LIST} at the head still holds {}, starting with {}: its tolerated rows are cut-ledger entries, and it holds nothing before a release candidate or a final",
        counted(rows.len()),
        naming(&rows)
    ))
}

/// The first few lines of a list, comma joined, as a refusal names them.
fn naming(rows: &[&str]) -> String {
    rows.iter()
        .take(NAMED_MAX)
        .copied()
        .collect::<Vec<_>>()
        .join(", ")
}

/// A count of rows, said plainly.
fn counted(n: usize) -> String {
    format!("{n} row{}", if n == 1 { "" } else { "s" })
}
