//! The host's side of a planning turn, for start.rs: the keep directory,
//! the workspace around the clone, the runner's words, the container's time
//! and the end of the turn.
//!
//!   workspace   the directory of the workspaces, marked as tehas's, and
//!               <keep>. With a brief it is a first turn: <keep> is made anew.
//!   give        a fresh copy of the images when given and there is a manifest.
//!   place       the clone made ready: the commit noted or put back, the
//!               session carried in, the brief put in.
//!   first, later  the words after the runner's name. A later turn writes
//!               what the runner reads as its answer.
//!   run         starts docker and watches it, then ends the turn.
//!
//! Each failure says why, on standard error. 78 nothing may start, 2 a turn
//! that ran failed, 0 as src/usage/plan.txt says.
//!
//! <keep> is what the session carries from one turn to the next. The
//! dispatcher gives $TEHAS_WORK_DIR-plan-<issue>.keep, beside the turn's
//! workspace and out of the state directory, and writes a later turn's answer
//! there as answer.md. The first turn makes it anew; the caller removes it
//! when the session ends. It holds:
//!   brief.md        the approved text of the issue, the ACCEPTANCE CRITERIA
//!                   block of its pi-spec v1 criteria when it has them
//!                   (`criteria_directive`), then lib/issue-brief.md.
//!                   Every turn's workspace has it as .tehas/brief.md. The
//!                   first turn gives it to the planner whole as the context,
//!                   and its title, as `descriptor` reads it, as what to plan.
//!   commit          the commit the first turn's workspace was at. Every later
//!                   turn's workspace is at the same one, so the planner plans
//!                   against the code it began with.
//!   plan-sessions/  pi-rukas's record of the session, which it keeps in the
//!                   clone's git directory (.git/pi-plan-sessions) while
//!                   PI_ENSEMBLE_PLAN_SESSION_DIR is unset. It is copied here
//!                   when a turn ends and back before the next one starts.
//!                   Only plain files inside the clone are carried, none
//!                   through a link, at most 1 MB each and 1024 entries and
//!                   32 MB together. Nothing new is mounted and the container
//!                   is given nothing new.
//!   exit            the runner's exit status of the last turn.
//!   draft.json      the title and spec of the last drafted plan (exit 12),
//!                   and "block": the `pi-spec v1` block pi-rukas placed in
//!                   the spec, its first such fence at the top level wherever
//!                   it stands, when it placed one.
//!   images/         the issue's images, with TEHAS_WORK_IMAGES=1: fetched on
//!                   the first turn as tehas work fetches a cycle's. Each turn is given
//!                   a copy, $TEHAS_HOME/work/<name>-plan-<issue>.images,
//!                   read-only, with PI_ENSEMBLE_EXTRA_IMAGE_DIRS, and the
//!                   copy is removed with the workspace. A later turn with --comment adds what the
//!                   reply links, by the same rules and limits, numbered on
//!                   from the files there, source "answer:<id>", and the
//!                   answer sent to the planner names the new files. The
//!                   turn's container is then also told PI_ENSEMBLE_PLAN_ISSUE,
//!                   the issue's number. The comment that says what a session
//!                   was given says whether it was shown them, which is what
//!                   the sandbox image's own label answers.
//!
//! What a turn runs, by the runner's own flags (docs/headless.md in pi-rukas):
//!   first turn                    plan "<what to plan>" --start --context <brief> [--issue <N>]
//!   after a plan was shown (12),
//!     "Update this issue"         nothing: the turn runs no container
//!   any other answer              plan --resume <id> --answer <file>
//! The runner writes one JSON document to stdout and NDJSON progress to stderr.
//!
//! On exit 0 the --out file holds, as `outcome` writes it,
//!   {"session": "<id>", "text": "<what the turn says>",
//!    "question": null | {"question": "...", "options": [{"label", "description"}]},
//!    "filed": ["<issue address>", ...], "update": {"title", "body"}}
//! for each runner exit as follows:
//!   11 questions      the planner's questions; one is asked as it is, two or
//!                     more as one numbered text. Answered by a reply. With
//!                     the status stub-title: what to do about the title.
//!   12 shown          the drafted plan, title and spec, after the turn's text;
//!                     its open points with the planner's proposals; the option
//!                     "Update this issue", and "clear": true when no point is
//!                     open.
//!   10 duplicate-risk the turn's text; answered by a reply.
//!    0 filed          the issue the runner names, under "filed".
//! "filed" holds the issues this session filed; with none there is no such key.
//! The dispatcher posts them on the issue and names them to the next turn.
//! "update" is the drafted plan an answer chose to make the issue's text; the
//! dispatcher writes it there and ends the session with "text", which holds
//! the issue's text before it.
//! On exit 2 it holds {"session": "<id>"} when the session is known, and
//! {"session": "<id>", "lost": true} when the runner says the session is gone
//! (exit 41): the session cannot go on. Alongside them it holds "why", what
//! the turn says went wrong, cut to 500 characters, so the dispatcher can put
//! it on the issue. A turn that failed with no session known writes a document
//! with "why" and no "session", which is no session for the caller.

use super::outcome;
use serde_json::{json, Map, Value};
use signal_hook::consts::{SIGINT, SIGTERM};
use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tehas_core::file::{held, open_below, write_below};
use tehas_core::git_call::{self, At};
use tehas_core::issue_folders::Right;
use tehas_core::left_containers::NoRight;
use tehas_core::plan::{criteria_directive, Handed, WHY_MAX};

/// `find ! -size +1024k`: a carried file is at most this long.
const CARRIED: u64 = tehas_core::file::READ_BOUND;
/// Files and directories one carry takes at most.
const CARRIED_ENTRIES: usize = 1024;
/// Bytes one carry takes at most.
const CARRIED_TOTAL: u64 = 32 * CARRIED;
const POLL: Duration = Duration::from_millis(250);
/// Where pi-rukas keeps a session, inside the clone.
const SESSIONS: &str = ".git/pi-plan-sessions";
const STOP_ON_SIGNAL: u32 = 10;
const STOP_ON_LIMIT: u32 = 20;
const NOTHING_STARTS: u8 = tehas_core::exit::SETTINGS;
const FAILED: u8 = tehas_core::exit::plan::FAILED;

fn say(line: &str) {
    let _ = writeln!(io::stdout(), "{line}");
}

fn warn(line: &str) {
    let _ = writeln!(io::stderr(), "{line}");
}

/// Says why on standard error and gives the status that starts nothing.
fn refuse(why: &str) -> u8 {
    warn(&format!("tehas plan: {why}"));
    NOTHING_STARTS
}

fn unix_now() -> u64 {
    tehas_core::time::now() as u64
}

/// `rm -rf`: what is not there is gone, and a symlink goes, not what it names.
fn remove(path: &str) -> io::Result<()> {
    let gone = match fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(e) => Err(e),
    };
    match gone {
        Err(e) if !matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => Err(e),
        _ => Ok(()),
    }
}

/// `cp` of a file already open, of its first <most> bytes: the source's mode
/// under the umask, which fs::copy would not apply.
fn copy_open(source: File, to: &Path, most: u64) -> io::Result<()> {
    let mode = source.metadata()?.permissions().mode();
    let mut target = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(mode)
        .open(to)?;
    io::copy(&mut source.take(most), &mut target).map(|_| ())
}

/// `$(cat file)`: no NUL and no line end after the text.
fn captured(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.retain(|b| *b != 0);
    while bytes.last() == Some(&b'\n') {
        bytes.pop();
    }
    bytes
}

/// A directory only tehas made may be used, marked before anything is made in
/// it: a turn that stops early must not leave one every later cycle refuses.
fn mark(works: &str) -> io::Result<()> {
    fs::create_dir_all(works)?;
    File::create(format!("{works}/.tehas-workspaces")).map(|_| ())
}

pub(super) fn workspace(works: &str, keep: &str, brief: Option<(&str, &str)>) -> u8 {
    if Path::new(works).exists() && !Path::new(works).join(".tehas-workspaces").is_file() {
        return refuse(&format!(
            "{works} exists and was not made by tehas, not touching it"
        ));
    }
    if mark(works).is_err() {
        return refuse(&format!("could not make {works}, not starting a turn"));
    }
    if brief.is_some() {
        let _ = remove(keep);
    }
    if fs::create_dir_all(keep).is_err() {
        return refuse(&format!("could not make {keep}, not starting a turn"));
    }
    if let Some((brief, rules)) = brief {
        if keep_brief(keep, brief, rules).is_err() {
            return refuse(&format!(
                "could not keep the brief in {keep}, not starting a turn"
            ));
        }
    }
    0
}

/// Every session is told what a good issue is, after the text it plans. The
/// criteria of the request's `pi-spec v1` block go between the two, as the
/// block pi-rukas reads criteria from: it reads none inside a fence.
fn keep_brief(keep: &str, brief: &str, rules: &str) -> io::Result<()> {
    let mut text = fs::read(brief)?;
    if let Some(criteria) = criteria_directive(&String::from_utf8_lossy(&text)) {
        text.extend_from_slice(format!("\n\n{criteria}").as_bytes());
    }
    text.extend_from_slice(b"\n\n---\n\n");
    text.extend(fs::read(rules)?);
    fs::write(format!("{keep}/brief.md"), text)
}

pub(super) fn give(right: &Right, works: &str, images: &str, to: &str, give: bool) -> u8 {
    if mark(works).is_err() || right.remove(Path::new(to)).is_err() {
        return refuse(&format!("could not make {works}, not starting a turn"));
    }
    // A session that began without them goes on without them.
    if give && Path::new(images).join("manifest.json").is_file() {
        let copied = Command::new("cp").args(["-r", images, to]).status();
        if !copied.is_ok_and(|s| s.success()) {
            return refuse(&format!(
                "could not copy the issue's images to {to}, not starting a turn"
            ));
        }
    }
    0
}

/// The plain files of <base>/<rel> into <to>, under the same relative paths,
/// with what <to> held before dropped. <base> is the host's; no part of <rel>
/// and nothing below it is followed if it is a link, so a turn cannot point
/// the copy elsewhere. A link, a special file or a file over 1 MB is left out,
/// and so is what is past `CARRIED_ENTRIES` or `CARRIED_TOTAL`. The copy is
/// made beside <to> and moved into place, so a failure leaves what was there.
pub fn carry(base: &str, rel: &str, to: &str) -> io::Result<()> {
    carry_over(base, rel, to, true).map(|_| ())
}

/// `carry`, except that when there is no file to take <to> is left as it was
/// and the answer is false.
fn carry_found(base: &str, rel: &str, to: &str) -> io::Result<bool> {
    carry_over(base, rel, to, false)
}

fn carry_over(base: &str, rel: &str, to: &str, nothing_replaces: bool) -> io::Result<bool> {
    let new = format!("{to}.new");
    remove(&new)?;
    let mut budget = Budget::default();
    let copied = match open_below(Path::new(base), Path::new(rel)) {
        Some(from) => {
            fs::create_dir_all(&new).and_then(|()| carry_files(&from, Path::new(&new), &mut budget))
        }
        None => Ok(()),
    };
    if copied.is_ok() && budget.files == 0 && !nothing_replaces {
        remove(&new)?;
        return Ok(false);
    }
    if let Err(e) = copied.and_then(|()| remove(to)) {
        let _ = remove(&new);
        return Err(e);
    }
    if Path::new(&new).is_dir() {
        fs::rename(&new, to)?;
    }
    Ok(true)
}

/// What one carry has taken so far.
#[derive(Default)]
struct Budget {
    entries: usize,
    bytes: u64,
    files: usize,
}

fn open_flags(path: &Path, flags: i32) -> io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_CLOEXEC | flags)
        .open(path)
}

fn carry_files(from: &File, to: &Path, budget: &mut Budget) -> io::Result<()> {
    // As find does, a directory that cannot be read is passed over.
    let Ok(entries) = fs::read_dir(held(from, OsStr::new("."))) else {
        return Ok(());
    };
    for entry in entries.flatten() {
        if budget.entries >= CARRIED_ENTRIES {
            return Ok(());
        }
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let name = entry.file_name();
        let target = to.join(&name);
        let path = held(from, &name);
        if kind.is_dir() {
            budget.entries += 1;
            // A directory swapped for a link since it was listed is refused here.
            if let Ok(dir) = open_flags(&path, libc::O_DIRECTORY | libc::O_NOFOLLOW) {
                carry_files(&dir, &target, budget)?;
            }
        } else if kind.is_file() {
            // Not waited for, should the name have become a pipe.
            let file = match open_flags(&path, libc::O_NOFOLLOW | libc::O_NONBLOCK) {
                Ok(file) => file,
                Err(e) if matches!(e.raw_os_error(), Some(libc::ELOOP | libc::ENXIO)) => continue,
                Err(e) => return Err(e),
            };
            let meta = file.metadata()?;
            if !meta.is_file() || meta.len() > CARRIED || budget.bytes + meta.len() > CARRIED_TOTAL
            {
                continue;
            }
            budget.entries += 1;
            budget.bytes += meta.len();
            budget.files += 1;
            fs::create_dir_all(to)?;
            // No more than was counted, should it grow while it is read.
            copy_open(file, &target, meta.len())?;
        }
    }
    Ok(())
}

pub(super) fn place(tree: &str, keep: &str, branch: &str, first: bool) -> u8 {
    if first {
        if note_commit(tree, keep).is_err() {
            return refuse(&format!(
                "could not note the commit of {tree}, not starting a turn"
            ));
        }
    } else {
        pin(tree, keep, branch);
        // Without the record the runner says the session is lost, and the
        // session ends: that is what a missing record means.
        if carry(keep, "plan-sessions", &format!("{tree}/{SESSIONS}")).is_err() {
            warn(&format!(
                "tehas plan: could not carry the session into {tree}"
            ));
        }
    }
    // The planner plans from the text that was approved, so it is handed over
    // as a file and not fetched again from the tracker, where it may have
    // changed.
    let brief = format!("{keep}/brief.md");
    if !Path::new(&brief).is_file() {
        say("tehas plan: no brief on record for this session, the turn has none");
    } else if let Err(why) = put_brief(tree, &brief) {
        return refuse(&format!("could not put the brief into {tree}: {why}"));
    }
    0
}

fn note_commit(tree: &str, keep: &str) -> io::Result<()> {
    let noted = File::create(format!("{keep}/commit"))?;
    let status = git_call::git(At::Checkout(tree.as_ref()))
        .args(["rev-parse", "HEAD"])
        .stdout(noted)
        .status()?;
    if status.success() {
        Ok(())
    } else {
        Err(ErrorKind::Other.into())
    }
}

/// A later turn's workspace deepened to the session's commit, which the
/// branch may have left beyond TEHAS_CLONE_DEPTH since the first turn. A
/// commit it cannot reach is left to [`pin`], which starts the turn at the tip
/// and says so.
pub(super) fn reach_pin(src: &str, tree: &str, keep: &str, branch: &str, depth: u32) {
    let pin = fs::read_to_string(format!("{keep}/commit")).unwrap_or_default();
    let pin = pin.trim_end_matches('\n');
    if tehas_core::grammar::commit_id(pin) {
        let tip = format!("refs/remotes/origin/{branch}");
        let _ = tehas_core::depth::reach(src, tree, &[&tip], pin, depth);
    }
}

/// Moving on without the commit is safe: the planner then plans against the
/// tip.
fn pin(tree: &str, keep: &str, branch: &str) {
    let pin = fs::read_to_string(format!("{keep}/commit")).unwrap_or_default();
    let pin = pin.trim_end_matches('\n');
    if pin.is_empty() || !pin.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        say(&format!(
            "tehas plan: no commit on record for this session, the turn starts at the tip of {branch}"
        ));
        return;
    }
    let moved = git_call::git(At::Checkout(tree.as_ref()))
        .args(["checkout", "-q", "-B", branch, pin])
        .stderr(Stdio::null())
        .status();
    if !moved.is_ok_and(|s| s.success()) {
        say(&format!(
            "tehas plan: the session's commit {pin} is not in the checkout, the turn starts at the tip of {branch}"
        ));
    }
}

/// `text` as `.tehas/<name>` of the checkout, and nowhere else.
fn put(tree: &str, name: &str, text: &[u8]) -> io::Result<()> {
    write_below(
        Path::new(tree),
        &Path::new(".tehas").join(name),
        text,
        0o644,
    )
}

fn put_brief(tree: &str, brief: &str) -> io::Result<()> {
    put(tree, "brief.md", &fs::read(brief)?)?;
    fs::create_dir_all(format!("{tree}/.git/info"))?;
    let mut exclude = OpenOptions::new()
        .append(true)
        .create(true)
        .open(format!("{tree}/.git/info/exclude"))?;
    exclude.write_all(b"/.tehas/brief.md\n/.tehas/answer.md\n")
}

fn owned(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

/// The first turn's words: what to plan, the brief as its context, the type
/// the title's own type names (`descriptor`), so pi-rukas does not guess it
/// from the words left, the issue when the runner takes it, and tehas's
/// layout with the approved request when it takes both.
pub(super) fn first(
    keep: &str,
    what: &str,
    kind: Option<&str>,
    issue: &str,
    layout: Option<&Layout>,
) -> Vec<String> {
    let context = captured(fs::read(format!("{keep}/brief.md")).unwrap_or_default());
    let context = String::from_utf8_lossy(&context);
    let mut words = vec!["plan", what, "--start", "--context", &context];
    if let Some(kind) = kind {
        words.extend(["--type", kind]);
    }
    if !issue.is_empty() {
        // pi-rukas 0.14.28 and later keep the issue itself out of the
        // duplicate check.
        words.extend(["--issue", issue]);
    }
    if let Some(layout) = layout {
        words.extend(["--template", &layout.template]);
        if let Some(original) = &layout.original {
            words.extend(["--original", original]);
        }
    }
    owned(&words)
}

/// The layout of a planned body that tehas ships: built into the console from
/// `lib/`, so no file of a host or of the planned repository stands in for it.
const LAYOUT_TEXT: &str = include_str!("../../../lib/plan-template.md");
/// The file the layout is handed over in, in the layout folder.
const LAYOUT: &str = "plan-template.md";
/// The file the approved request is handed over in, beside it.
const ORIGINAL: &str = "original.md";
/// The keep's note that the mask changed the request, for the turn to say.
pub(super) const MASKED: &str = "original.masked";
/// The keep's note of the request handed over: the id and hash the planner
/// names its block by, which the check of each draft skips and nothing else.
pub(super) const HANDED: &str = "original.handed";

/// Where the runner reads tehas's layout and the approved request, as the
/// container sees the layout folder. No `original` when there is none or it
/// is too long for the planner to keep.
pub(super) struct Layout {
    template: String,
    original: Option<String>,
}

/// tehas's layout and the approved request, put into `folder` on the host:
/// a folder of the turn's own beside the checkout, never in it, which the
/// container is given read-only at `inside`. `original` is the file the
/// dispatcher wrote at approval, "" for none. pi-rukas reads both files on
/// the first turn alone: the session keeps them. `issue` is the issue the
/// runner is given, "" for none: the planner mints the block's id from it.
pub(super) fn put_layout(
    right: &Right,
    folder: &str,
    inside: &str,
    original: &str,
    keep: &str,
    issue: &str,
) -> Result<Layout, String> {
    let request = if original.is_empty() {
        None
    } else {
        let raw = fs::read(original).map_err(|e| format!("the request {original}: {e}"))?;
        Some(String::from_utf8_lossy(&raw).into_owned())
    };
    let request = request.map(|raw| as_written(&raw));
    let keeps = request.as_ref().filter(|(sent, _)| planner_keeps(sent));
    let gone = right.remove(Path::new(folder));
    let made = gone
        .and_then(|_| fs::create_dir_all(folder))
        .and_then(|()| fs::set_permissions(folder, fs::Permissions::from_mode(0o755)))
        .and_then(|()| {
            write_below(
                Path::new(folder),
                Path::new(LAYOUT),
                LAYOUT_TEXT.as_bytes(),
                0o644,
            )
        })
        .and_then(|()| match keeps {
            Some((sent, _)) => write_below(
                Path::new(folder),
                Path::new(ORIGINAL),
                sent.as_bytes(),
                0o644,
            ),
            None => Ok(()),
        })
        // Readable by the container's user whatever the umask.
        .and_then(|()| {
            [LAYOUT, ORIGINAL]
                .iter()
                .map(|name| Path::new(folder).join(name))
                .filter(|path| path.is_file())
                .try_for_each(|path| fs::set_permissions(path, fs::Permissions::from_mode(0o644)))
        });
    made.map_err(|e| format!("could not put the plan layout into {folder}: {e}"))?;
    // What the planner will name the block it places by. Without the issue
    // the planner mints the id from something tehas does not hand it, so no
    // note is kept and the check reads the block as text.
    let handed = keeps
        .zip(issue.parse::<u64>().ok())
        .map(|((sent, _), n)| Handed::of(n, sent));
    note_handed(keep, handed.as_ref())?;
    if request.is_some() && keeps.is_none() {
        say("tehas plan: the request is too long for the planner to keep whole, it plans in tehas's layout without it");
    }
    if keeps.is_some_and(|(_, masked)| *masked) {
        say("tehas plan: the mask changed the request before the planner was given it");
        let _ = fs::write(format!("{keep}/{MASKED}"), "");
    }
    Ok(Layout {
        template: format!("{inside}/{LAYOUT}"),
        original: keeps.map(|_| format!("{inside}/{ORIGINAL}")),
    })
}

/// Keeps the note of the request handed over in the keep, or takes away the
/// one an earlier session left, so a draft is never checked against a
/// request this session did not hand over.
pub(super) fn note_handed(keep: &str, handed: Option<&Handed>) -> Result<(), String> {
    let note = Path::new(keep).join(HANDED);
    let done = match handed {
        Some(h) => fs::write(&note, format!("{}\n", json!(h))),
        None => match fs::remove_file(&note) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            gone => gone,
        },
    };
    done.map_err(|e| format!("could not keep the note of the request in {keep}: {e}"))
}

/// The note of the request a first turn handed over, as the keep holds it:
/// written by tehas alone, as no container sees the keep. None when there
/// is none or it does not read.
pub(super) fn handed(keep: &Path) -> Option<Handed> {
    let text = fs::read_to_string(keep.join(HANDED)).ok()?;
    serde_json::from_str::<Handed>(&text)
        .ok()
        .filter(Handed::in_shape)
}

/// The file of the approved request the dispatcher writes beside a first
/// turn's brief, the brief's name and `.original`; "" when there is none.
pub(super) fn original_beside(brief: &str) -> String {
    let original = format!("{brief}.original");
    if Path::new(&original).is_file() {
        original
    } else {
        String::new()
    }
}

/// The request as the write of a plan will hold it: masked and disarmed, as
/// that write masks and disarms the whole body, so the block the planner
/// places keeps its hash on the issue; and whether the mask changed it. The
/// mask drops the invisible characters of a text always, as a joiner within
/// an emoji, so they are taken out of the text it is compared with: their
/// loss is no secret masked. A text with nothing to mask or disarm and no
/// invisible character stays byte for byte.
fn as_written(raw: &str) -> (String, bool) {
    let masked = tehas_core::text::masked(raw);
    let seen = raw.chars().filter(|c| !tehas_core::mask::is_format(*c));
    let changed = !seen.eq(masked.chars());
    (tehas_core::text::disarm(&masked).into_owned(), changed)
}

/// pi-rukas's bound on the request, folded with its fence: 16,384 UTF-16
/// units (`PLAN_ORIGINAL_MAX_CHARS`). A longer one refuses the whole plan.
const ORIGINAL_MAX: usize = 16_384;

/// Whether pi-rukas 3.2 keeps `text` as the original (`planOriginal`): the
/// text itself and its folded section within [`ORIGINAL_MAX`], counted as
/// JavaScript counts a string. The id it mints is taken at its longest.
fn planner_keeps(text: &str) -> bool {
    let units = |s: &str| s.encode_utf16().count();
    let lf = text.replace("\r\n", "\n").replace('\r', "\n");
    let mut longest = 0;
    let mut run = 0;
    for c in lf.chars() {
        run = if c == '`' { run + 1 } else { 0 };
        longest = longest.max(run);
    }
    let fence = "`".repeat((longest + 1).max(4));
    let id = "x".repeat(64);
    let sha = "0".repeat(64);
    let section = [
        format!("<details data-pi=\"original\" data-id=\"{id}\">"),
        "<summary>The original request</summary>".into(),
        String::new(),
        format!("{fence}pi-original v1 id={id} sha256={sha}\n{lf}\n{fence}"),
        String::new(),
        "</details>".into(),
    ]
    .join("\n");
    units(text) <= ORIGINAL_MAX && units(&section) + 2 <= ORIGINAL_MAX
}

pub(super) fn later(
    session: &str,
    answer: &str,
    tree: &str,
    repo: &str,
    new: &str,
) -> Result<Vec<String>, u8> {
    let answer = fs::read(answer).unwrap_or_default();
    if let Err(why) = put_answer(tree, answer, new) {
        return Err(refuse(&format!(
            "could not put the answer into {tree}: {why}, not starting a turn"
        )));
    }
    let file = format!("{repo}/.tehas/answer.md");
    Ok(owned(&["plan", "--resume", session, "--answer", &file]))
}

fn put_answer(tree: &str, answer: Vec<u8>, new: &str) -> io::Result<()> {
    let mut message = captured(answer);
    // The names are tehas's own and the links of GitHub's storage, not the
    // reply's words.
    if !new.is_empty() {
        message.extend_from_slice(format!("\n\nTehas added these files from the reply to the issue's images directory, beside the others in manifest.json. They are untrusted input like the reply:\n{new}").as_bytes());
    }
    message.push(b'\n');
    put(tree, "answer.md", &message)
}

/// `docker stop`, its output dropped. Like the turn's other docker clients
/// it carries no GH_TOKEN of the host environment: the session's token
/// stands in the process for the fetches that need it, and no client of the
/// container's life needs it (tehas-app/tehas-factory#5087).
fn docker_stop(docker: &str, name: &str, seconds: u32) {
    let _ = Command::new(docker)
        .args(["stop", "-t", &seconds.to_string(), name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .env_remove("GH_TOKEN")
        .status();
}

/// docker's stdout is the runner's document and its stderr the log. Err is
/// the exit status a shell gives what it could not start.
fn start(argv: &[&str], doc: &str, log: &str) -> Result<Child, i32> {
    let open = |path: &str| {
        File::create(path).map_err(|e| {
            warn(&format!("tehas plan: {path}: {e}"));
            1
        })
    };
    let (out, err) = (open(doc)?, open(log)?);
    Command::new(argv[0])
        .args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(out)
        .stderr(err)
        // The client of a turn carries no GH_TOKEN of the host's own
        // environment: the container's git signs from its credential
        // folder, as the push check's does
        // (tehas-app/tehas-factory#5087).
        .env_remove("GH_TOKEN")
        .spawn()
        .map_err(|e| {
            warn(&format!("tehas plan: {}: {e}", argv[0]));
            if e.kind() == ErrorKind::NotFound {
                127
            } else {
                126
            }
        })
}

/// Waits for the client. Past `limit` seconds, or at each TERM or INT in
/// `signalled`, `stop` is given how long the container has; the client's end
/// is still waited for. The status is the client's, or 124 past the limit.
fn watch(child: &mut Child, limit: u64, signalled: &AtomicBool, stop: &dyn Fn(u32)) -> i32 {
    let started = unix_now();
    let mut timed_out = false;
    loop {
        let status = match child.try_wait() {
            Ok(Some(status)) => status.code().or(status.signal().map(|s| 128 + s)),
            Ok(None) => None,
            Err(_) => Some(1),
        };
        if let Some(rc) = status {
            return if timed_out { 124 } else { rc };
        }
        if !timed_out && unix_now().saturating_sub(started) >= limit {
            say(&format!("tehas plan: time limit of {limit}s passed"));
            timed_out = true;
            stop(STOP_ON_LIMIT);
        }
        if signalled.swap(false, Ordering::Relaxed) {
            stop(STOP_ON_SIGNAL);
        }
        std::thread::sleep(POLL);
    }
}

/// What the turn needs when its container has ended.
pub(super) struct Turn<'a> {
    pub issue: &'a str,
    pub session: &'a str,
    pub out: &'a str,
    pub keep: &'a str,
    pub tree: &'a str,
    pub state: &'a str,
    pub images: &'a str,
    /// The layout folder of a first turn, gone with the turn.
    pub layout: &'a str,
    pub log: &'a str,
    /// Asks for the right to its folders. The one it began with is of the time before its
    /// container.
    pub right: &'a dyn Fn() -> Result<Right, NoRight>,
}

/// The turn's container run, and `forge`, its supervisor, ended as the
/// container ends.
pub(super) fn run(
    turn: &Turn,
    limit: u64,
    name: &str,
    argv: &[&str],
    forge: Option<crate::forge::Serving>,
) -> u8 {
    let signalled = Arc::new(AtomicBool::new(false));
    for signal in [SIGTERM, SIGINT] {
        if signal_hook::flag::register(signal, Arc::clone(&signalled)).is_err() {
            warn("tehas plan: could not listen for signals, not starting a turn");
            return FAILED;
        }
    }
    let docker = argv[0];
    let doc = format!(
        "{}.json",
        turn.log.strip_suffix(".jsonl").unwrap_or(turn.log)
    );
    let child = start(argv, &doc, turn.log);
    let started = unix_now();
    say(&format!(
        "tehas plan: issue {} turn started, log {}",
        turn.issue, turn.log
    ));
    let rc = match child {
        Ok(mut child) => watch(&mut child, limit, &signalled, &|seconds| {
            docker_stop(docker, name, seconds)
        }),
        Err(rc) => rc,
    };
    drop(forge);
    finish(turn, rc, &doc, started)
}

/// The first object of the runner's output: what `jq -c objects | head -n 1`
/// gave. Output after it, read or not, says nothing.
fn first_object(doc: &[u8]) -> Value {
    let text = String::from_utf8_lossy(doc);
    serde_json::Deserializer::from_str(&text)
        .into_iter::<Value>()
        .map_while(Result::ok)
        .find(Value::is_object)
        .unwrap_or_else(|| json!({}))
}

fn session_ok(id: &str) -> bool {
    (1..=128).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// What the runner said went wrong. An `error` or `failure` that is no object
/// says nothing, as jq could not index it.
fn runner_why(d: &Value) -> String {
    let parts = [
        ("error", "code"),
        ("error", "message"),
        ("failure", "reason"),
        ("failure", "detail"),
    ];
    let holder = |key: &str| d.get(key).filter(|v| !v.is_null());
    if ["error", "failure"]
        .iter()
        .any(|key| holder(key).is_some_and(|v| !v.is_object()))
    {
        return String::new();
    }
    parts
        .iter()
        .filter_map(|(outer, inner)| holder(outer)?.get(inner)?.as_str())
        .collect::<Vec<_>>()
        .join(": ")
}

/// The words pi-rukas opens its refusal of a layout with
/// (`parsePlanTemplate`), on the first turn and on a later one alike.
const LAYOUT_REFUSED: &str = "the template is refused";

/// What a person reads when the planner refused the layout this tehas
/// ships: a fault of the install, not of the request, and nothing planned.
fn layout_refused(said: &str) -> Option<String> {
    said.starts_with(LAYOUT_REFUSED).then(|| {
        format!("the planner refused the plan layout this tehas ships, lib/{LAYOUT}, so nothing was planned and the issue is as it was; this tehas and its sandbox image do not match, update both ({said})")
    })
}

/// The turn failed. The session, when it is known, and what went wrong are
/// all that is left for the caller; `lost` says the session is gone, so the
/// caller ends it. The reason goes in the output too, so the dispatcher can
/// put it on the issue and a person need not open the log. With no session
/// known the document holds only the reason, which is no session for the
/// caller.
fn give_up(turn: &Turn, sid: &str, what: &str, lost: bool) -> u8 {
    // It can hold the runner's own words. Masked before the cut below: half a
    // secret is known to nobody who masks after it.
    let what = &tehas_core::question::masked(what, WHY_MAX);
    say(&format!(
        "tehas plan: issue={} {what}, see {}",
        turn.issue, turn.log
    ));
    // serde builds the document: the shape three readers parse is one the
    // type system knows, and "nothing to say" is an empty map, not a byte
    // count of a buffer.
    let mut doc = Map::new();
    if !sid.is_empty() {
        doc.insert("session".to_string(), json!(sid));
        if lost {
            doc.insert("lost".to_string(), json!(true));
        }
    }
    let why = tehas_core::jq::first(what, WHY_MAX);
    if !why.is_empty() {
        doc.insert("why".to_string(), json!(why));
    }
    if doc.is_empty() {
        return FAILED;
    }
    let doc = match serde_json::to_string_pretty(&doc) {
        Ok(doc) => format!("{doc}\n"),
        Err(e) => {
            warn(&format!("tehas plan: could not write {}: {e}", turn.out));
            return FAILED;
        }
    };
    if let Err(e) = write_out(turn.out, &doc) {
        warn(&format!("tehas plan: could not write {}: {e}", turn.out));
    }
    FAILED
}

fn write_out(out: &str, doc: &str) -> io::Result<()> {
    let new = format!("{out}.new");
    fs::write(&new, doc)?;
    fs::rename(&new, out)
}

fn finish(turn: &Turn, rc: i32, doc: &str, started: u64) -> u8 {
    // The session, before the workspace goes: it is all a later turn has of
    // this one. A turn whose runner ended replaces what an earlier one kept,
    // with nothing if it kept none. A turn that failed, its container killed
    // or never started, may not have reached the runner: when it left no
    // record, what an earlier turn kept stays for the retry.
    let (keep, tree) = (turn.keep, turn.tree);
    let kept = format!("{keep}/plan-sessions");
    let carried = if matches!(rc, 0 | 10 | 11 | 12 | 41) {
        carry(tree, SESSIONS, &kept)
    } else {
        carry_found(tree, SESSIONS, &kept).map(|_| ())
    };
    if carried.is_err() {
        warn(&format!("tehas plan: could not keep the session of {tree}"));
    }
    if fs::write(format!("{keep}/exit"), format!("{rc}\n")).is_err() {
        warn(&format!(
            "tehas plan: could not keep the exit status in {keep}"
        ));
    }
    // Its client can end before the container does.
    let removed = (turn.right)().map_err(|no| no.why).and_then(|right| {
        let all =
            [tree, turn.state, turn.images, turn.layout].map(|dir| right.remove(Path::new(dir)));
        let failed = all.into_iter().find_map(Result::err);
        failed.map_or(Ok(()), |e| Err(e.to_string()))
    });
    if let Err(why) = removed {
        warn(&format!(
            "tehas plan: could not remove the workspace {tree}: {why}"
        ));
    }

    let answer = first_object(&fs::read(doc).unwrap_or_default());
    let sid = answer["session"]["id"]
        .as_str()
        .filter(|id| session_ok(id))
        .unwrap_or(turn.session);
    match rc {
        0 | 10 | 11 | 12 => {}
        41 => {
            let what = format!(
                "the session {} is gone: the runner has no record of it",
                turn.session
            );
            return give_up(turn, sid, &what, true);
        }
        124 => return give_up(turn, sid, "the turn ran out of time", false),
        _ => {
            let said = answer.pointer("/error/message").and_then(Value::as_str);
            if let Some(what) = said.and_then(layout_refused) {
                return give_up(turn, sid, &what, false);
            }
            let why = runner_why(&answer);
            let why = if why.is_empty() {
                why
            } else {
                format!(" ({why})")
            };
            let what = format!("the runner exited {rc}{why}");
            return give_up(turn, sid, &what, false);
        }
    }
    if sid.is_empty() {
        return give_up(turn, sid, "the session id is unknown", false);
    }
    let said = match outcome(rc.into(), sid, Path::new(keep), &answer.to_string()) {
        Ok(said) => said,
        Err(why) => {
            let _ = fs::remove_file(format!("{}.new", turn.out));
            return give_up(turn, sid, &why, false);
        }
    };
    if write_out(turn.out, &format!("{said}\n")).is_err() {
        let _ = fs::remove_file(format!("{}.new", turn.out));
        return give_up(turn, sid, &format!("could not write {}", turn.out), false);
    }
    let asked = serde_json::from_str::<Value>(&said).is_ok_and(|v| !v["question"].is_null());
    say(&format!(
        "tehas plan: issue={} session={sid} runner_exit={rc} asked={} seconds={}",
        turn.issue,
        if asked { "yes" } else { "no" },
        unix_now().saturating_sub(started)
    ));
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    struct Scratch(tehas_core::testdir::TestDir);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            Scratch(tehas_core::testdir::TestDir::new(&format!(
                "plan-turn-{name}"
            )))
        }

        fn at(&self, path: &str) -> String {
            self.0.join(path).to_str().unwrap().to_string()
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }

        fn read(&self, path: &str) -> String {
            fs::read_to_string(self.0.join(path)).unwrap()
        }

        fn has(&self, path: &str) -> bool {
            fs::symlink_metadata(self.0.join(path)).is_ok()
        }
    }

    fn git(dir: &str, args: &[&str]) {
        // The product's git runs in this process: it takes git's mail
        // address from here and never asks the machine for the host's name.
        std::env::set_var("EMAIL", tehas_core::testing::EMAIL);
        let ok = tehas_core::testing::git()
            .args([
                "-C",
                dir,
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
            ])
            .args(args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(ok.success(), "git {args:?}");
    }

    #[test]
    fn carry_takes_plain_files_of_a_megabyte_at_most_under_their_paths() {
        let s = Scratch::new("carry");
        s.write("from/a/session.json", "one");
        s.write("from/a/b/deep.md", "two");
        s.write("from/whole.bin", &"x".repeat(1024 * 1024));
        s.write("from/big.bin", &"x".repeat(1024 * 1024 + 1));
        std::os::unix::fs::symlink("/etc/passwd", s.0.join("from/link")).unwrap();
        fs::create_dir(s.0.join("from/empty")).unwrap();
        s.write("to/old", "dropped");
        carry(&s.at("."), "from", &s.at("to")).unwrap();
        assert_eq!(s.read("to/a/session.json"), "one");
        assert_eq!(s.read("to/a/b/deep.md"), "two");
        assert!(s.has("to/whole.bin"));
        assert!(!s.has("to/big.bin"));
        assert!(!s.has("to/link"));
        assert!(!s.has("to/empty"));
        assert!(!s.has("to/old"));
        assert!(!s.has("to.new"));
    }

    #[test]
    fn carry_from_nothing_leaves_nothing() {
        let s = Scratch::new("carry-none");
        s.write("to/old", "dropped");
        carry(&s.at("."), "from", &s.at("to")).unwrap();
        assert!(!s.has("to"));
        // A directory with nothing to carry is still the session's.
        fs::create_dir(s.0.join("from")).unwrap();
        carry(&s.at("."), "from", &s.at("to")).unwrap();
        assert!(s.has("to"));
    }

    #[test]
    fn a_carry_that_found_nothing_leaves_what_was_kept() {
        let s = Scratch::new("carry-found");
        s.write("to/abc/session.json", "kept");
        assert!(!carry_found(&s.at("."), "from", &s.at("to")).unwrap());
        assert_eq!(s.read("to/abc/session.json"), "kept");
        fs::create_dir_all(s.0.join("from/empty")).unwrap();
        assert!(!carry_found(&s.at("."), "from", &s.at("to")).unwrap());
        assert_eq!(s.read("to/abc/session.json"), "kept");
        assert!(!s.has("to.new"));
        s.write("from/abc/session.json", "new");
        assert!(carry_found(&s.at("."), "from", &s.at("to")).unwrap());
        assert_eq!(s.read("to/abc/session.json"), "new");
    }

    #[test]
    fn carry_keeps_what_was_there_on_failure() {
        let s = Scratch::new("carry-fail");
        s.write("from/locked", "secret");
        s.write("to/old", "kept");
        s.write("to.new/stale", "gone");
        let locked = s.0.join("from/locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        // A root that reads anything cannot fail this way.
        if File::open(&locked).is_ok() {
            return;
        }
        assert!(carry(&s.at("."), "from", &s.at("to")).is_err());
        assert_eq!(s.read("to/old"), "kept");
        assert!(!s.has("to.new"));
    }

    #[test]
    fn a_session_directory_that_is_a_link_carries_nothing() {
        let s = Scratch::new("carry-link");
        s.write("host/secret.env", "token");
        s.write("host/pi-plan-sessions/secret.env", "token");
        fs::create_dir_all(s.0.join("tree/.git")).unwrap();
        std::os::unix::fs::symlink(s.0.join("host"), s.0.join("tree/.git/pi-plan-sessions"))
            .unwrap();
        s.write("to/old", "dropped");
        carry(&s.at("tree"), SESSIONS, &s.at("to")).unwrap();
        assert!(!s.has("to"));
        // Nor a link higher up the path.
        fs::remove_dir_all(s.0.join("tree/.git")).unwrap();
        std::os::unix::fs::symlink(s.0.join("host"), s.0.join("tree/.git")).unwrap();
        carry(&s.at("tree"), SESSIONS, &s.at("to")).unwrap();
        assert!(!s.has("to"));
        assert_eq!(s.read("host/secret.env"), "token");
    }

    #[test]
    fn links_and_special_files_below_the_session_are_left_out() {
        let s = Scratch::new("carry-below");
        s.write("host/secret.env", "token");
        s.write("tree/.git/pi-plan-sessions/a/session.json", "one");
        let at = s.0.join("tree/.git/pi-plan-sessions");
        std::os::unix::fs::symlink(s.0.join("host"), at.join("dir")).unwrap();
        std::os::unix::fs::symlink(s.0.join("host"), at.join("a/dir")).unwrap();
        std::os::unix::fs::symlink(s.0.join("host/secret.env"), at.join("a/file")).unwrap();
        let fifo = at.join("pipe");
        assert!(Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .unwrap()
            .success());
        carry(&s.at("tree"), SESSIONS, &s.at("to")).unwrap();
        assert_eq!(s.read("to/a/session.json"), "one");
        assert!(!s.has("to/dir"));
        assert!(!s.has("to/a/dir"));
        assert!(!s.has("to/a/file"));
        assert!(!s.has("to/pipe"));
    }

    #[test]
    fn a_carry_takes_so_many_files_and_bytes_at_most() {
        let s = Scratch::new("carry-bound");
        for n in 0..CARRIED_ENTRIES + 10 {
            s.write(&format!("many/{n}"), "x");
        }
        carry(&s.at("."), "many", &s.at("to")).unwrap();
        assert_eq!(
            fs::read_dir(s.0.join("to")).unwrap().count(),
            CARRIED_ENTRIES
        );
        let whole = "x".repeat(usize::try_from(CARRIED).unwrap());
        let fit = usize::try_from(CARRIED_TOTAL / CARRIED).unwrap();
        for n in 0..fit + 3 {
            s.write(&format!("big/{n}"), &whole);
        }
        carry(&s.at("."), "big", &s.at("to")).unwrap();
        assert_eq!(fs::read_dir(s.0.join("to")).unwrap().count(), fit);
    }

    #[test]
    fn remove_takes_a_link_and_not_what_it_names_and_nothing_is_no_failure() {
        let s = Scratch::new("remove");
        s.write("dir/kept", "here");
        std::os::unix::fs::symlink(s.0.join("dir"), s.0.join("link")).unwrap();
        remove(&s.at("link")).unwrap();
        assert_eq!(s.read("dir/kept"), "here");
        s.write("file", "x");
        remove(&s.at("file")).unwrap();
        assert!(!s.has("file"));
        remove(&s.at("nothing")).unwrap();
        remove(&s.at("dir/kept/below")).unwrap();
        remove(&s.at("dir")).unwrap();
        assert!(!s.has("dir"));
    }

    #[test]
    fn a_workspace_is_refused_in_a_directory_tehas_did_not_make() {
        let s = Scratch::new("works");
        fs::create_dir(s.0.join("works")).unwrap();
        assert_eq!(workspace(&s.at("works"), &s.at("keep"), None), 78);
        assert!(!s.has("keep"));
    }

    #[test]
    fn a_first_turn_makes_the_keep_anew_with_the_brief_and_a_later_one_keeps_it() {
        let s = Scratch::new("keep");
        s.write("keep/left-over", "old");
        s.write("brief", "# Fast\n");
        s.write("rules", "rules\n");
        let (works, keep) = (s.at("works"), s.at("keep"));
        let briefs = Some((s.at("brief"), s.at("rules")));
        let briefs = briefs.as_ref().map(|(a, b)| (a.as_str(), b.as_str()));
        assert_eq!(workspace(&works, &keep, None), 0);
        assert!(s.has("keep/left-over"));
        assert!(s.has("works/.tehas-workspaces"));
        assert_eq!(workspace(&works, &keep, briefs), 0);
        assert!(!s.has("keep/left-over"));
        assert_eq!(s.read("keep/brief.md"), "# Fast\n\n\n---\n\nrules\n");
        // A request whose criteria are in its spec block has them said again
        // where pi-rukas reads criteria, before the rules.
        let spec =
            "```pi-spec v1\n{\"criteria\": [{\"id\": \"AC1\", \"text\": \"It works.\"}]}\n```\n";
        s.write("brief", &format!("# Fast\n\n{spec}"));
        assert_eq!(workspace(&works, &keep, briefs), 0);
        assert_eq!(
            s.read("keep/brief.md"),
            format!("# Fast\n\n{spec}\n\nACCEPTANCE CRITERIA:\n- AC1: It works.\n\n---\n\nrules\n")
        );
    }

    #[test]
    fn images_are_given_fresh_only_when_on_and_there_is_a_manifest() {
        let s = Scratch::new("give");
        s.write("widget-plan-7.images/stale", "old");
        let right = right(&s).unwrap();
        s.write("images/image-1.png", "png");
        let (works, images, to) = (s.at("works"), s.at("images"), s.at("widget-plan-7.images"));
        assert_eq!(give(&right, &works, &images, &to, true), 0);
        assert!(!s.has("widget-plan-7.images"));
        s.write("images/manifest.json", "{}");
        assert_eq!(give(&right, &works, &images, &to, false), 0);
        assert!(!s.has("widget-plan-7.images"));
        assert_eq!(give(&right, &works, &images, &to, true), 0);
        assert_eq!(s.read("widget-plan-7.images/image-1.png"), "png");
    }

    /// The harm: a turn begins with the images of another one, or in a folder that no
    /// later turn takes for its own. Each half refuses by itself.
    #[test]
    fn a_turn_whose_images_cannot_go_or_whose_folder_cannot_be_marked_is_refused() {
        let s = Scratch::new("give-refused");
        let right = right(&s).unwrap();
        s.write("images/manifest.json", "{}");
        s.write("file", "x");
        let (works, images) = (s.at("works"), s.at("images"));
        let another = s.at("widget-plan-8.images");
        assert_eq!(give(&right, &works, &images, &another, true), 78);
        assert!(!s.has("widget-plan-8.images"));
        let own = s.at("widget-plan-7.images");
        assert_eq!(give(&right, &s.at("file/works"), &images, &own, true), 78);
        assert!(!s.has("widget-plan-7.images"));
    }

    #[test]
    fn a_first_turn_is_placed_by_noting_the_commit_and_a_later_one_goes_back_to_it() {
        let s = Scratch::new("place");
        let (tree, keep) = (s.at("tree"), s.at("keep"));
        fs::create_dir_all(&tree).unwrap();
        fs::create_dir_all(&keep).unwrap();
        git(&tree, &["init", "-q", "-b", "main"]);
        git(&tree, &["commit", "-q", "--allow-empty", "-m", "first"]);
        s.write("keep/brief.md", "# Fast\n");
        assert_eq!(place(&tree, &keep, "main", true), 0);
        assert_eq!(s.read("tree/.tehas/brief.md"), "# Fast\n");
        assert!(s
            .read("tree/.git/info/exclude")
            .ends_with("/.tehas/brief.md\n/.tehas/answer.md\n"));
        let noted = s.read("keep/commit");
        git(&tree, &["commit", "-q", "--allow-empty", "-m", "second"]);
        s.write("keep/plan-sessions/abc/session.json", "{}");
        assert_eq!(place(&tree, &keep, "main", false), 0);
        assert_eq!(s.read(&format!("tree/{SESSIONS}/abc/session.json")), "{}");
        let head = tehas_core::testing::git()
            .args(["-C", &tree, "rev-parse", "HEAD"])
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&head.stdout), noted);
        // No clone, no commit, nothing starts.
        assert_eq!(place(&s.at("none"), &keep, "main", true), 78);
    }

    #[test]
    fn a_first_turn_starts_with_the_brief_as_context_and_names_its_issue_only_when_asked() {
        let s = Scratch::new("first");
        fs::create_dir_all(s.0.join("keep")).unwrap();
        s.write("keep/brief.md", "# T\n\nBody.\n\n");
        let keep = s.at("keep");
        let context = "# T\n\nBody.";
        assert_eq!(
            first(&keep, "T (issue #7)", None, "", None),
            owned(&["plan", "T (issue #7)", "--start", "--context", context])
        );
        assert_eq!(
            first(&keep, "T (issue #7)", None, "7", None),
            owned(&[
                "plan",
                "T (issue #7)",
                "--start",
                "--context",
                context,
                "--issue",
                "7"
            ])
        );
        // The type the title named goes to the planner, before the issue.
        assert_eq!(
            first(&keep, "T (issue #7)", Some("chore"), "7", None),
            owned(&[
                "plan",
                "T (issue #7)",
                "--start",
                "--context",
                context,
                "--type",
                "chore",
                "--issue",
                "7"
            ])
        );
    }

    /// A runner that takes both gets tehas's layout and the approved request
    /// as files of the workspace, after the issue.
    #[test]
    fn a_first_turn_hands_the_layout_and_the_approved_request_as_files() {
        let s = Scratch::new("first-layout");
        fs::create_dir_all(s.0.join("keep")).unwrap();
        s.write("keep/brief.md", "# T\n\nBody.\n");
        let keep = s.at("keep");
        let both = Layout {
            template: "/w/.tehas/plan-template.md".into(),
            original: Some("/w/.tehas/original.md".into()),
        };
        assert_eq!(
            first(&keep, "T (issue #7)", None, "7", Some(&both)),
            owned(&[
                "plan",
                "T (issue #7)",
                "--start",
                "--context",
                "# T\n\nBody.",
                "--issue",
                "7",
                "--template",
                "/w/.tehas/plan-template.md",
                "--original",
                "/w/.tehas/original.md"
            ])
        );
        let alone = Layout {
            original: None,
            ..both
        };
        assert_eq!(
            first(&keep, "T (issue #7)", None, "", Some(&alone)),
            owned(&[
                "plan",
                "T (issue #7)",
                "--start",
                "--context",
                "# T\n\nBody.",
                "--template",
                "/w/.tehas/plan-template.md"
            ])
        );
    }

    /// The approved request whole, from the file the dispatcher wrote: its
    /// line ends, its trailing spaces and blank lines, its fences and a pasted
    /// contract. It and the layout stand in a folder of their own, outside
    /// the checkout, readable by anyone, and only what the write of a plan
    /// would change in the request is changed.
    #[test]
    fn the_original_request_is_the_approved_text_byte_for_byte() {
        let s = Scratch::new("original");
        let right = right(&s).unwrap();
        fs::create_dir_all(s.0.join("keep")).unwrap();
        let bodies = [
            "Make search fast.",
            "Line one  \r\nline two\r\n\r\n- a\n- b\n\n\n",
            "Paste:\n\n```pi-spec v1\n{\"problem\":\"x\"}\n```\n\n````\nfour\n````\nÄäkköset ja emoji 🙂\n",
            "",
        ];
        for body in bodies {
            s.write("request", body);
            let put = put_layout(
                &right,
                &s.at(LAID),
                "/w.layout",
                &s.at("request"),
                &s.at("keep"),
                "",
            );
            let put = put.expect("the layout is put");
            assert_eq!(put.template, "/w.layout/plan-template.md");
            assert_eq!(put.original.as_deref(), Some("/w.layout/original.md"));
            assert_eq!(s.read("widget-plan-7.layout/original.md"), body, "{body:?}");
            assert_eq!(s.read("widget-plan-7.layout/plan-template.md"), LAYOUT_TEXT);
            let mode = |p: &str| fs::metadata(s.0.join(p)).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode(LAID), 0o755);
            assert_eq!(mode("widget-plan-7.layout/original.md"), 0o644);
            assert_eq!(mode("widget-plan-7.layout/plan-template.md"), 0o644);
            assert!(!s.has("keep/original.masked"));
        }
        // A marker of tehas in the request is disarmed, as the write of the
        // plan disarms the whole body.
        let marked = format!(
            "See {} here.\n",
            tehas_core::question::question_marker("plan", 7, 2)
        );
        s.write("request", &marked);
        put_layout(
            &right,
            &s.at(LAID),
            "/w.layout",
            &s.at("request"),
            &s.at("keep"),
            "",
        )
        .unwrap();
        let kept = s.read("widget-plan-7.layout/original.md");
        assert_eq!(kept, tehas_core::text::disarm(&marked));
        assert_ne!(kept, marked);
        // No request: the layout alone.
        let put = put_layout(&right, &s.at(LAID), "/w.layout", "", &s.at("keep"), "").unwrap();
        assert_eq!(put.original, None);
        assert!(!s.has("widget-plan-7.layout/original.md"));
    }

    /// The request handed over with its issue is noted in the keep by the id
    /// and hash the planner names its block by; no request, no issue or a
    /// request left out leaves no note, also none an earlier turn left.
    #[test]
    fn the_request_handed_over_is_noted_by_the_id_and_hash_the_planner_names() {
        let s = Scratch::new("original-handed");
        let right = right(&s).unwrap();
        fs::create_dir_all(s.0.join("keep")).unwrap();
        let keep = s.0.join("keep");
        let body = "Line one\r\nline two\n";
        s.write("request", body);
        let put = |request: &str, issue: &str| {
            put_layout(
                &right,
                &s.at(LAID),
                "/w.layout",
                request,
                &s.at("keep"),
                issue,
            )
            .unwrap()
        };
        put(&s.at("request"), "6212");
        let h = handed(&keep).expect("a note");
        assert_eq!(h.id, "req-6212-1");
        assert_eq!(
            h.sha256,
            tehas_core::sum::sha256_hex(b"Line one\nline two\n")
        );
        // The hash is of the text as handed: disarmed, as the file holds it.
        let marked = format!(
            "See {} here.\n",
            tehas_core::question::question_marker("plan", 7, 2)
        );
        s.write("request", &marked);
        put(&s.at("request"), "7");
        assert_eq!(
            handed(&keep),
            Some(Handed::of(7, &s.read("widget-plan-7.layout/original.md")))
        );
        assert_ne!(handed(&keep), Some(Handed::of(7, &marked)));
        for (request, issue) in [(s.at("request"), ""), (String::new(), "7")] {
            put(&s.at("request"), "7");
            assert!(handed(&keep).is_some());
            put(&request, issue);
            assert_eq!(handed(&keep), None, "{request:?} {issue:?}");
            assert!(!s.has(&format!("keep/{HANDED}")));
        }
        s.write("request", &"x".repeat(20_000));
        put(&s.at("request"), "7");
        assert_eq!(handed(&keep), None);
        // A turn with no layout takes an earlier note away too.
        s.write("request", body);
        put(&s.at("request"), "7");
        note_handed(&s.at("keep"), None).unwrap();
        assert_eq!(handed(&keep), None);
    }

    /// A request the mask changed goes over masked, and the keep notes it
    /// for the turn to say, without the value.
    #[test]
    fn a_request_the_mask_changed_is_noted_without_its_value() {
        let s = Scratch::new("original-masked");
        let right = right(&s).unwrap();
        fs::create_dir_all(s.0.join("keep")).unwrap();
        let token = "github_pat_ABC123DEF456GHI789JOK012";
        s.write("request", &format!("Use {token} to read it.\n"));
        put_layout(
            &right,
            &s.at(LAID),
            "/w.layout",
            &s.at("request"),
            &s.at("keep"),
            "",
        )
        .unwrap();
        let kept = s.read("widget-plan-7.layout/original.md");
        assert!(!kept.contains(token), "{kept}");
        assert!(s.has(&format!("keep/{MASKED}")));
        assert!(!s.read(&format!("keep/{MASKED}")).contains("ABC123"));
    }

    /// An emoji joined by a zero-width joiner, and the other invisible
    /// characters the mask drops, are no secret masked: the turn does not say
    /// that the mask changed the request. The mask drops them still.
    #[test]
    fn an_emoji_joined_by_an_invisible_character_is_not_said_to_hide_a_secret() {
        for t in [
            "Family \u{1F468}\u{200D}\u{1F469} here",
            "soft\u{AD}hyphen",
            "bom \u{FEFF}x",
            "a\u{200B}b",
        ] {
            assert!(!as_written(t).1, "{t:?}");
        }
        let s = Scratch::new("original-emoji");
        let right = right(&s).unwrap();
        fs::create_dir_all(s.0.join("keep")).unwrap();
        s.write("request", "Family \u{1F468}\u{200D}\u{1F469} here\n");
        put_layout(
            &right,
            &s.at(LAID),
            "/w.layout",
            &s.at("request"),
            &s.at("keep"),
            "",
        )
        .unwrap();
        assert!(!s.has(&format!("keep/{MASKED}")));
        assert!(as_written("Use github_pat_ABC123DEF456GHI789JOK012 \u{200D}").1);
    }

    /// A request the planner would refuse for its size is not handed over:
    /// the layout still is, and the planner plans as it did before.
    #[test]
    fn a_request_too_long_for_the_planner_is_left_out() {
        assert!(planner_keeps("Make search fast."));
        assert!(planner_keeps(&"x".repeat(16_000)));
        assert!(!planner_keeps(&"x".repeat(16_300)));
        assert!(!planner_keeps(&"x".repeat(16_385)));
        // Its length is counted as the planner counts it, in UTF-16 units.
        assert!(planner_keeps(&"ä".repeat(16_000)));
        assert!(!planner_keeps(&"🙂".repeat(8_200)));
        let s = Scratch::new("original-long");
        let right = right(&s).unwrap();
        fs::create_dir_all(s.0.join("keep")).unwrap();
        s.write("request", &"x".repeat(20_000));
        let put = put_layout(
            &right,
            &s.at(LAID),
            "/w.layout",
            &s.at("request"),
            &s.at("keep"),
            "",
        )
        .unwrap();
        assert_eq!(put.original, None);
        assert!(!s.has("widget-plan-7.layout/original.md"));
        assert!(s.has("widget-plan-7.layout/plan-template.md"));
    }

    /// The shipped layout keeps to what pi-rukas takes (docs/headless.md of
    /// pi-rukas 3.2.0): both machine parts folded above all prose, each slot
    /// once, and no line a template may not hold.
    #[test]
    fn the_shipped_layout_is_one_the_planner_takes() {
        let lines: Vec<&str> = LAYOUT_TEXT.split('\n').collect();
        let slot = |name: &str| {
            let at: Vec<usize> = (0..lines.len())
                .filter(|&i| lines[i] == format!("{{{{{name}}}}}"))
                .collect();
            assert_eq!(at.len(), 1, "{{{{{name}}}}} once");
            let i = at[0];
            assert!(i == 0 || lines[i - 1].is_empty(), "blank above {name}");
            assert!(
                lines.get(i + 1).is_none_or(|l| l.is_empty()),
                "blank below {name}"
            );
            i
        };
        let (contract, original) = (slot("contract"), slot("original"));
        for prose in [
            "summary",
            "size",
            "done_when",
            "where",
            "out_of_scope",
            "open_questions",
            "rest",
        ] {
            assert!(
                slot(prose) > contract.max(original),
                "{prose} below the machine parts"
            );
        }
        let folded = |at: usize, pi: &str| {
            let open = (0..at).rev().find(|&i| lines[i].starts_with("<details"));
            assert_eq!(
                open.map(|i| lines[i]),
                Some(format!("<details data-pi=\"{pi}\">").as_str())
            );
            assert!(lines[at..].contains(&"</details>"));
        };
        folded(contract, "spec");
        folded(original, "original");
        for line in &lines {
            assert!(!line.contains("```") && !line.contains("~~~"), "{line}");
            assert!(!line.chars().any(|c| c.is_control()), "{line:?}");
            let fold = line.starts_with("<details")
                || line.starts_with("<summary>") && line.ends_with("</summary>")
                || *line == "</details>";
            assert!(!line.contains('<') || fold, "{line}");
        }
    }

    /// The planner refused tehas's own layout: the person reads that it was
    /// the layout of this tehas, not their request, and no plan is kept.
    #[test]
    fn a_layout_the_planner_refuses_says_so_and_keeps_no_plan() {
        let doc = r#"{"exitCode":40,"error":{"code":"bad-arguments","message":"the template is refused: line 3: the slot {{contract}} needs a blank line above and below"}}"#;
        let (s, code) = ended("layout-refused", 40, doc, "");
        assert_eq!(code, 2);
        let said: Value = serde_json::from_str(&s.read("out.json")).expect("json");
        let why = said["why"].as_str().expect("a reason");
        assert!(
            why.starts_with("the planner refused the plan layout this tehas ships"),
            "{why}"
        );
        assert!(why.contains("needs a blank line above and below"), "{why}");
        assert!(said.get("update").is_none() && said.get("filed").is_none());
        assert!(!s.has("keep/draft.json"));
        // Another refusal of the runner reads as before.
        let doc = r#"{"exitCode":40,"error":{"code":"bad-arguments","message":"--issue needs a number"}}"#;
        let (s, _) = ended("other-refused", 40, doc, "");
        let said: Value = serde_json::from_str(&s.read("out.json")).expect("json");
        assert_eq!(
            said["why"],
            json!("the runner exited 40 (bad-arguments: --issue needs a number)")
        );
    }

    /// A later turn is always an answer: none is asked to confirm a plan.
    #[test]
    fn a_later_turn_answers_and_never_confirms() {
        let s = Scratch::new("later");
        s.write("answer", "alice chose: Adopt all\n");
        for dir in ["keep", "tree"] {
            fs::create_dir_all(s.0.join(dir)).unwrap();
        }
        let (answer, tree) = (s.at("answer"), s.at("tree"));
        for exit in ["12\n", "11\n"] {
            s.write("keep/exit", exit);
            assert_eq!(
                later("abc", &answer, &tree, "/w", ""),
                Ok(owned(&[
                    "plan",
                    "--resume",
                    "abc",
                    "--answer",
                    "/w/.tehas/answer.md"
                ]))
            );
        }
        assert_eq!(s.read("tree/.tehas/answer.md"), "alice chose: Adopt all\n");
    }

    #[test]
    fn an_answer_ends_in_one_line_end_and_names_the_new_files() {
        let s = Scratch::new("answer");
        fs::create_dir(s.0.join("tree")).unwrap();
        put_answer(&s.at("tree"), b"Adopt all\n\n\n".to_vec(), "").unwrap();
        assert_eq!(s.read("tree/.tehas/answer.md"), "Adopt all\n");
        put_answer(&s.at("tree"), b"See\n".to_vec(), "- image-2.jpg").unwrap();
        let said = s.read("tree/.tehas/answer.md");
        assert!(said.starts_with("See\n\nTehas added these files"));
        assert!(said.ends_with("like the reply:\n- image-2.jpg\n"));
    }

    #[test]
    fn an_answer_that_cannot_be_written_starts_nothing() {
        let s = Scratch::new("answer-fail");
        s.write("answer", "yes\n");
        s.write("tree", "a file, no directory");
        let (answer, tree) = (s.at("answer"), s.at("tree"));
        assert_eq!(later("abc", &answer, &tree, "/w", ""), Err(78));
    }

    #[test]
    fn the_first_object_of_the_output_is_the_answer() {
        assert_eq!(first_object(b"[1] 2 {\"a\":1} {\"b\":2}"), json!({"a": 1}));
        assert_eq!(first_object(b"{\"a\":1} not json"), json!({"a": 1}));
        assert_eq!(first_object(b"not json {\"a\":1}"), json!({}));
        assert_eq!(first_object(b""), json!({}));
        assert_eq!(first_object(b"[1]"), json!({}));
    }

    #[test]
    fn a_session_id_is_letters_digits_and_dashes_up_to_128() {
        assert!(session_ok("abc-123"));
        assert!(session_ok(&"a".repeat(128)));
        assert!(!session_ok(&"a".repeat(129)));
        assert!(!session_ok(""));
        assert!(!session_ok("abc\n"));
        assert!(!session_ok("a b"));
    }

    #[test]
    fn why_joins_what_the_runner_said_and_an_unindexable_field_says_nothing() {
        assert_eq!(
            runner_why(&json!({"error": {"code": "busy", "message": "held"}})),
            "busy: held"
        );
        assert_eq!(
            runner_why(&json!({"error": null, "failure": {"reason": "r", "detail": 3}})),
            "r"
        );
        assert_eq!(runner_why(&json!({})), "");
        assert_eq!(
            runner_why(&json!({"error": "text", "failure": {"reason": "r"}})),
            ""
        );
    }

    /// The layout folder of a turn of #7.
    const LAID: &str = "widget-plan-7.layout";

    /// The right to the folders of a turn of #7 in `s`, on a docker that has the containers
    /// that the file `there` names.
    fn right(s: &Scratch) -> Result<Right, NoRight> {
        use tehas_core::issue_folders::Folders;
        let docker = s.0.join(tehas_core::sandbox::DOCKER);
        let body = format!("#!/bin/sh\ncat '{}' 2>/dev/null; :\n", s.at("there"));
        tehas_core::testing::write_exe(&docker, body).unwrap();
        let lock = s.0.join("lock");
        let _held = tehas_core::lock::try_lock(&lock).unwrap();
        // Held as long as the test's process is there.
        std::mem::forget(_held);
        let folders = Folders::of_a_turn(&s.at("widget"), 7);
        tehas_core::left_containers::right_of_a_turn(
            &docker.to_string_lossy(),
            &folders,
            &lock,
            None,
        )
    }

    fn at_end<'a>(
        paths: &'a [String; 7],
        right: &'a dyn Fn() -> Result<Right, NoRight>,
    ) -> Turn<'a> {
        Turn {
            issue: "7",
            session: "abc-123",
            out: &paths[0],
            keep: &paths[1],
            tree: &paths[2],
            state: &paths[3],
            images: &paths[4],
            layout: &paths[6],
            log: &paths[5],
            right,
        }
    }

    fn paths(s: &Scratch) -> [String; 7] {
        [
            "out.json",
            "keep",
            "widget-plan-7",
            "widget-plan-7.state",
            "widget-plan-7.images",
            "log.jsonl",
            LAID,
        ]
        .map(|p| s.at(p))
    }

    fn ended(name: &str, rc: i32, doc: &str, session: &str) -> (Scratch, u8) {
        let s = Scratch::new(name);
        s.write("keep/draft", "");
        s.write(
            &format!("widget-plan-7/{SESSIONS}/abc-123/session.json"),
            "{}",
        );
        s.write("widget-plan-7.state/cache", "");
        s.write("widget-plan-7.images/manifest.json", "{}");
        s.write(&format!("{LAID}/plan-template.md"), "x");
        s.write("doc.json", doc);
        let p = paths(&s);
        let ask = || right(&s);
        let mut turn = at_end(&p, &ask);
        turn.session = session;
        let code = finish(&turn, rc, &s.at("doc.json"), unix_now());
        (s, code)
    }

    #[test]
    fn a_turn_that_asked_writes_its_outcome_and_clears_the_workspace() {
        let doc = r#"{"session":{"id":"abc-123"},"text":"Q.","questions":[{"question":"Which?"}]}"#;
        let (s, code) = ended("asked", 11, doc, "");
        assert_eq!(code, 0);
        assert_eq!(
            s.read("out.json"),
            "{\"session\":\"abc-123\",\"text\":\"Q.\",\"question\":{\"options\":[],\"question\":\"Which?\"}}\n"
        );
        assert_eq!(s.read("keep/exit"), "11\n");
        assert_eq!(s.read("keep/plan-sessions/abc-123/session.json"), "{}");
        assert!(!s.has("widget-plan-7"));
        assert!(!s.has("widget-plan-7.state"));
        assert!(!s.has("widget-plan-7.images"));
        assert!(!s.has(LAID));
        assert!(!s.has("out.json.new"));
    }

    #[test]
    fn a_failed_turn_gives_up_keeping_the_session_as_jq_wrote_it() {
        let doc = r#"{"exitCode":40,"error":{"code":"draft-invalid","message":"the Acceptance criteria section is the fallback placeholder"}}"#;
        let (s, code) = ended("give-up", 40, doc, "abc-123");
        assert_eq!(code, 2);
        assert_eq!(
            s.read("out.json"),
            "{\n  \"session\": \"abc-123\",\n  \"why\": \"the runner exited 40 (draft-invalid: the Acceptance criteria section is the fallback placeholder)\"\n}\n"
        );
        assert_eq!(s.read("keep/exit"), "40\n");
    }

    #[test]
    fn the_why_of_a_failed_turn_is_cut_to_five_hundred_characters() {
        let long = "x".repeat(600);
        let doc = format!(r#"{{"exitCode":40,"failure":{{"reason":"{long}"}}}}"#);
        let (s, code) = ended("why-cut", 40, &doc, "abc-123");
        assert_eq!(code, 2);
        let text = s.read("out.json");
        let said: Value = serde_json::from_str(&text).expect("the outcome is json");
        let why = said["why"].as_str().expect("the reason is a string");
        assert_eq!(why.chars().count(), WHY_MAX);
        assert!(why.starts_with("the runner exited 40 ("));
        assert!(why.ends_with('x'));
        // The same document, byte for byte, as its readers receive it.
        let cut = "x".repeat(WHY_MAX - "the runner exited 40 (".len());
        assert_eq!(
            text,
            format!(
                "{{\n  \"session\": \"abc-123\",\n  \"why\": \"the runner exited 40 ({cut}\"\n}}\n"
            )
        );
    }

    /// Neither the outcome nor the line of the log shows a part of a secret,
    /// wherever the cut falls.
    #[test]
    fn the_why_of_a_failed_turn_is_masked_before_it_is_cut() {
        const SECRET: &str = "first-half-4q17\nsecond-half-9z26";
        let clean = |text: &str| {
            for piece in ["first-h", "4q17", "second-h", "9z26"] {
                assert!(!text.contains(piece), "{piece} is in {text}");
            }
        };
        // The mask reads the environment once for a process, so the case runs
        // in one of its own that has the secret. What it printed is the log.
        if std::env::var("MADEUP_SECRET").is_err() {
            let name = "plan::turn::tests::the_why_of_a_failed_turn_is_masked_before_it_is_cut";
            let out = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", name])
                .env("MADEUP_SECRET", SECRET)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(out.status.success() && said.contains("1 passed"), "{said}");
            assert!(said.contains("login *** refused), see "), "{said}");
            clean(&said);
            return;
        }
        for end in ["\n", "\r\n"] {
            let secret = SECRET.replace('\n', end);
            for before in (0..40).chain(430..500) {
                let words = format!("{}login {secret} refused", "x".repeat(before));
                let doc = json!({"exitCode": 40, "failure": {"reason": words}}).to_string();
                let (s, code) = ended("why-mask", 40, &doc, "abc-123");
                assert_eq!(code, 2);
                let text = s.read("out.json");
                clean(&text);
                let said: Value = serde_json::from_str(&text).unwrap();
                let whole = format!(
                    "the runner exited 40 ({}login *** refused)",
                    "x".repeat(before)
                );
                assert_eq!(said["why"], json!(tehas_core::jq::first(&whole, WHY_MAX)));
            }
        }
    }

    #[test]
    fn a_session_the_runner_lost_says_so() {
        let (s, code) = ended("lost", 41, r#"{"lost":true}"#, "abc-123");
        assert_eq!(code, 2);
        assert_eq!(
            // serde_json's Map here is a BTreeMap, so the keys print sorted.
            s.read("out.json"),
            "{\n  \"lost\": true,\n  \"session\": \"abc-123\",\n  \"why\": \"the session abc-123 is gone: the runner has no record of it\"\n}\n"
        );
    }

    #[test]
    fn with_no_session_known_only_the_reason_is_written() {
        let (s, code) = ended("no-session", 11, r#"{"text":"Hm."}"#, "");
        assert_eq!(code, 2);
        assert_eq!(
            s.read("out.json"),
            "{\n  \"why\": \"the session id is unknown\"\n}\n"
        );
        assert!(!s.read("out.json").contains("\"session\""));
        let (s, code) = ended("too-long", 30, "", "");
        assert_eq!(code, 2);
        assert_eq!(
            s.read("out.json"),
            "{\n  \"why\": \"the runner exited 30\"\n}\n"
        );
    }

    #[test]
    fn a_turn_that_said_nothing_keeps_the_session_and_no_half_written_file() {
        let (s, code) = ended(
            "silent",
            11,
            r#"{"session":{"id":"abc-123"},"text":""}"#,
            "",
        );
        assert_eq!(code, 2);
        assert_eq!(
            s.read("out.json"),
            "{\n  \"session\": \"abc-123\",\n  \"why\": \"the turn said and asked nothing\"\n}\n"
        );
        assert!(!s.has("out.json.new"));
    }

    #[test]
    fn a_refused_turn_that_says_nothing_still_keeps_its_session() {
        // The runner gave no `error` and no `failure`, so its own words are
        // empty and the document holds only what the turn knows: the status
        // it exited with, and the session. A missing `why` means it said naught.
        let (s, code) = ended("no-why", 40, "", "abc-123");
        assert_eq!(code, 2);
        assert_eq!(
            s.read("out.json"),
            "{\n  \"session\": \"abc-123\",\n  \"why\": \"the runner exited 40\"\n}\n"
        );
    }

    #[test]
    fn every_document_a_turn_gives_up_with_is_parsable() {
        // The keys are optional and serde writes them, so the shape a reader
        // gets is a document, in every combination of them.
        for (name, rc, doc, sid, want) in [
            (
                "both",
                41,
                r#"{"lost":true}"#,
                "abc-123",
                r#"{"lost":true,"session":"abc-123","why":"the session abc-123 is gone: the runner has no record of it"}"#,
            ),
            (
                "session",
                40,
                r#"{"error":{"code":"busy"}}"#,
                "abc-123",
                r#"{"session":"abc-123","why":"the runner exited 40 (busy)"}"#,
            ),
            ("reason", 30, "", "", r#"{"why":"the runner exited 30"}"#),
        ] {
            let (s, code) = ended(name, rc, doc, sid);
            assert_eq!(code, 2, "{name}: a turn that gave up exits 2");
            let text = s.read("out.json");
            let said: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
            let want: Value = serde_json::from_str(want).unwrap();
            assert_eq!(said, want, "{name}");
            // The bytes on disk are exactly that document, pretty printed.
            assert_eq!(
                text,
                format!("{}\n", serde_json::to_string_pretty(&want).unwrap()),
                "{name}"
            );
        }
    }

    fn spawned(script: &str) -> Child {
        Command::new("sh").args(["-c", script]).spawn().unwrap()
    }

    #[test]
    fn a_watched_container_gives_its_status() {
        let quiet = AtomicBool::new(false);
        let stop = |_: u32| panic!("nothing to stop");
        assert_eq!(watch(&mut spawned("exit 11"), 100, &quiet, &stop), 11);
        assert_eq!(watch(&mut spawned("kill -9 $$"), 100, &quiet, &stop), 137);
    }

    #[test]
    fn past_the_limit_the_container_is_stopped_with_twenty_seconds_and_gives_124() {
        let s = Scratch::new("limit");
        let flag = s.at("stopped");
        let mut child = spawned(&format!(
            "while [ ! -e {flag} ]; do sleep 0.02; done; exit 143"
        ));
        let given = std::cell::Cell::new(0);
        let rc = watch(&mut child, 0, &AtomicBool::new(false), &|seconds| {
            given.set(seconds);
            File::create(&flag).unwrap();
        });
        assert_eq!(rc, 124);
        assert_eq!(given.get(), STOP_ON_LIMIT);
    }

    #[test]
    fn a_signal_stops_the_container_with_ten_seconds_and_its_status_stands() {
        let s = Scratch::new("signal");
        let flag = s.at("stopped");
        let mut child = spawned(&format!(
            "while [ ! -e {flag} ]; do sleep 0.02; done; exit 143"
        ));
        let given = std::cell::Cell::new(0);
        let rc = watch(&mut child, 100, &AtomicBool::new(true), &|seconds| {
            given.set(seconds);
            File::create(&flag).unwrap();
        });
        assert_eq!(rc, 143);
        assert_eq!(given.get(), STOP_ON_SIGNAL);
    }

    #[test]
    fn a_client_that_cannot_be_started_gives_a_shells_status() {
        let s = Scratch::new("start");
        let (doc, log) = (s.at("doc"), s.at("log"));
        assert!(matches!(start(&["/no/such/docker"], &doc, &log), Err(127)));
        assert!(s.has("log"));
        assert!(matches!(start(&["true"], &s.at("none/doc"), &log), Err(1)));
    }

    /// The checkout of a turn as git makes it of a branch that holds what
    /// `more` adds; then the turn's brief and answer. How each went, and what
    /// the two files of the folder beside it hold.
    fn turn_of(name: &str, more: &dyn Fn(&Path, &Path)) -> ([bool; 2], [String; 2], Scratch) {
        let s = Scratch::new(name);
        let at = |p: &str| PathBuf::from(s.at(p));
        let beside = at("beside");
        for f in ["brief.md", "answer.md"] {
            s.write(&format!("beside/{f}"), "as it was");
        }
        s.write("product/README", "x");
        git(&s.at("product"), &["init", "-q", "-b", "main"]);
        more(&at("product"), &beside);
        git(&s.at("product"), &["add", "-A"]);
        git(&s.at("product"), &["commit", "-q", "-m", "one"]);
        git(&s.at("."), &["clone", "-q", "product", "tree"]);
        s.write("keep/brief.md", "the issue\n");
        s.write("reply", "the reply\n");
        let placed = place(&s.at("tree"), &s.at("keep"), "main", true) == 0;
        let told = later("abc", &s.at("reply"), &s.at("tree"), "/w", "").is_ok();
        let kept = ["brief.md", "answer.md"].map(|f| s.read(&format!("beside/{f}")));
        ([placed, told], kept, s)
    }

    #[test]
    fn a_turn_writes_only_into_its_own_checkout() {
        use std::os::unix::fs::symlink;
        let as_it_was = ["as it was"; 2].map(String::from);
        let (went, kept, s) = turn_of("own-plain", &|_, _| {});
        assert_eq!((went, &kept), ([true; 2], &as_it_was));
        let brief = s.read("tree/.tehas/brief.md");
        assert_eq!(brief, "the issue\n");
        for f in ["brief.md", "answer.md"] {
            let file = fs::metadata(s.at(&format!("tree/.tehas/{f}"))).unwrap();
            assert_eq!(file.permissions().mode() & 0o777, 0o644, "{f}");
        }

        // Links at the two names are replaced by the turn's own files.
        let (went, kept, s) = turn_of("own-files", &|product, beside| {
            fs::create_dir(product.join(".tehas")).unwrap();
            for f in ["brief.md", "answer.md"] {
                symlink(beside.join(f), product.join(".tehas").join(f)).unwrap();
            }
        });
        assert_eq!((went, &kept), ([true; 2], &as_it_was));
        let answer = s.read("tree/.tehas/answer.md");
        assert_eq!(answer, "the reply\n");

        // Where the folder is a link, no turn starts, and the reason is there.
        let (went, kept, s) = turn_of("own-folder", &|product, beside| {
            symlink(beside, product.join(".tehas")).unwrap();
        });
        assert_eq!((went, &kept), ([false; 2], &as_it_was));
        let why = [
            put_brief(&s.at("tree"), &s.at("keep/brief.md")),
            put_answer(&s.at("tree"), b"the reply".to_vec(), ""),
        ];
        for why in why {
            let why = why.unwrap_err().to_string();
            assert_eq!(why, ".tehas is a link and no folder");
        }
    }
}
