//! Turn a running /work cycle into one readable, append-only console file
//! for the dashboard.
//!
//!   console --progress <work-N.ndjson> --runs <ensemble-runs dir>
//!     --out <console.txt> --since <epoch seconds> [--private <name>]...
//!
//! Follows two sources until it is told to stop (TERM or INT):
//!   - the headless runner's NDJSON progress, its stable kinds only: driver
//!     notices, step boundaries, agents started and done, caps, the handoff,
//!     CI and the merge,
//!   - every agent transcript touched since the cycle began: what each agent
//!     said, the commands it ran and the start of what came back.
//!
//! Output is plain text. Tokens, database passwords and private network
//! addresses are masked, see core/src/mask.rs, and so is each name given with
//! --private, as text in any case. A name is not a secret: it is on the
//! command line.
//!
//!   console --progress <ndjson> ... --now <file>
//!
//! With --now the console also keeps the cycle's step and the driver's last
//! notice in that file, two lines rewritten whenever they change, so the
//! watch loop of tehas work reads them instead of starting processes over the
//! log every tick, see src/now.rs.
//!
//!   console --mask [--private <name>]...
//!
//! The mask alone: standard input to standard output, for tehas-cycle work's own
//! line on the dashboard, so that the mask is written in one place.
//!
//!   console preview run|sweep
//!   console preview choose <repo> [max] <pull requests
//!   console preview network check|create|ensure <network>
//!
//! A preview of every open pull request and which ones get one, see
//! src/preview.rs, and whether the previews' network keeps the host out, see
//! ops/src/edge.rs.
//!
//!   console plan update|descriptor ...
//!
//! What a planning turn says and does on the host, see src/plan.rs; `tehas
//! plan` itself runs through `console run`.
//!
//!   console top reading|snapshot|frame ...
//!
//! The snapshot behind tehas top, its host section and the frame drawn from
//! it, see src/top.rs, src/snapshot.rs and src/frame.rs.
//!
//!   console health run <home> [--budget <spec>] | report ...
//!
//! The health file tehasbot health writes, see ops/src/health.rs.
//!
//!   console status show|json ...
//!
//! The lines and the object of tehas status, see src/status.rs.
//!
//!   console dev table
//!
//! The row of the table of runs of a manual session, see src/dev.rs.
//!
//!   console clean run ...
//!
//! What tehasbot clean removes, see ops/src/clean.rs.
//!
//!   console rukas target <follow> <repo> | image <repo> <commit> | fetch <clone> <commit>
//!
//! Which pi-rukas commit a host follows, the image upstream publishes for it,
//! and that commit fetched into the host's clone, for the sandbox build,
//! bootstrap.sh and tag-release.sh, see ops/src/rukas.rs.
//!
//!   console sandbox recipe <dir> <mode> | stage <dir> | current ...
//!
//! The sandbox build's check and cut of its recipe, and whether the image is
//! on the commit followed, see ops/src/sandbox.rs.
//!
//!   console disk <home> [--full] [--json] [--publish]
//!
//! How full this host is and what fills it, for tehas disk and the MCP tool
//! factory_disk, see ops/src/disk.rs.
//!
//!   console disk free <path> [<seconds>]
//!
//! The free kilobytes a command holds work on, see ops/src/disk.rs.
//!
//!   console epics <owner/name> <out>
//!
//! The open epics and their sub-issues, live/epics.json, for tehasbot status,
//! see src/epics.rs. A run of tehasbot status calls this with a time limit.
//!
//!   console tickets <owner/name> <dir>
//!
//! The issues and pull requests changed since the last run, one file each, for
//! the MCP server's ticket tools: see src/tickets.rs.
//!
//!   console flags limit show|set|clear|read ...
//!
//! The holds under state/ of one instance: the limit tehas limit sets, see
//! ops/src/holds.rs.
//!
//!   console state pack|unpack ... | check [--json]
//!
//! A stopped factory's state as one tar, and the store's check, see
//! src/state.rs.
//!
//!   console settings load <euid> [<bash>] | valid [<name> <value>] | words <name> | rules --json | required
//!
//! What tehas_load does and what a setting may hold, see ops/src/settings.rs.
//!
//!   console setup run <libexec dir> <euid> <bash> [options]...
//!
//! tehas setup, once libexec/setup has a console, see ops/src/setup.rs.
//!
//!   console shipped page
//!
//! What closed an issue: the page and the GraphQL query of the read, and what its
//! answer says, see ops/src/shipped.rs.
//!
//!   console tidy run [--dry-run]
//!
//! The poll's tidy of closed issues: their state labels come off, and tehas:shipped
//! goes on the ones a merged pull request closed, see ops/src/tidy.rs.
//!
//!   console label actor|allowed|pause-holds ...
//!
//! Who applied a label, read from the label events, see src/label.rs.
//!
//!   console slice ok|limits|cpus|verify|room|pressure ...
//!
//! tehas.slice as the shell reads it, see ops/src/slice.rs.
//!
//!   console check-product [--sandbox] | table
//!   console init-product <branch> [--dry-run]
//!
//! The product against the contract, and the files it is missing proposed in a
//! pull request, see src/product.rs.
//!
//!   console tehas status|disk|state|limit|pause|analytics|top|api|labels|resume|drain|history|export|stop|dev|dev-login|mcp ...
//!   console tehasbot health|status|mcp
//!   console usage <command>
//!
//! The commands of bin/tehas and bin/tehasbot that are verbs of this program,
//! and the text of tehas help, see src/commands.rs.
//!
//!   console front <libexec dir> <euid> <bash> tehas|tehasbot [words]
//!
//! What bin/tehas and bin/tehasbot exec: which command a word names, its text,
//! and what runs it, see src/front.rs.
//!
//!   console run <libexec dir> <euid> <bash> tehas|tehasbot <command> ...
//!
//! A command under the instance's settings: its check, the load, what it
//! requires, then the verb, see src/run.rs.
//!
//!   console update args|gate|prepare|api|finish|release|steps ...
//!
//! What tehas update decides and does, see ops/src/update/mod.rs.
//!
//! Exit: 0 stopped by a signal or masked, 1 the console file or standard
//! output cannot be written, 2 usage.

use tehas_ops::{
    account, clean, disk, edge, forge, freeze, github, health, holds, host_message, ids, mcp,
    rukas, sandbox, settings, setup, shipped, slice, stop, store, tidy, update,
};
mod answer;
mod api;
mod attach;
mod blockers;
mod commands;
mod console;
mod dev;
mod epics;
mod export;
mod frame;
mod front;
mod history;
mod label;
mod labels;
mod notice;
mod now;
mod order;
mod phase;
mod plan;
mod platform;
mod preview;
mod product;
mod publish;
mod question;
mod queue;
mod remote;
mod render;
mod review;
mod run;
mod snapshot;
mod start;
mod state;
mod status;
mod tail;
mod tickets;
mod top;
mod wake;

use render::Entry;
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tehas_core::mask;

pub use tehas_core::jq;

const POLL: Duration = Duration::from_millis(1500);
// How often a stop is looked for between two polls.
const TICK: Duration = Duration::from_millis(100);

struct Args {
    progress: String,
    runs: String,
    out: String,
    since: SystemTime,
    // The file of the step and the notice, when one was asked for.
    now: Option<String>,
}

// Takes every `--private <name>` out of the arguments.
fn private(given: &mut Vec<String>) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    while let Some(i) = given.iter().position(|a| a == "--private") {
        if i + 1 >= given.len() {
            return Err("console: --private needs a name".to_string());
        }
        names.push(given.remove(i + 1));
        given.remove(i);
    }
    Ok(names)
}

fn args(given: &[String]) -> Result<Args, String> {
    let value = |name: &str| -> Result<String, String> {
        let flag = format!("--{name}");
        given
            .iter()
            .position(|a| *a == flag)
            .and_then(|i| given.get(i + 1))
            .filter(|v| !v.is_empty())
            .cloned()
            .ok_or(format!("console: {flag} is required"))
    };
    let since = value("since")?;
    let since = since
        .parse()
        .ok()
        .and_then(|seconds| UNIX_EPOCH.checked_add(Duration::from_secs(seconds)))
        .ok_or(format!(
            "console: --since is not a time in seconds: {since}"
        ))?;
    Ok(Args {
        progress: value("progress")?,
        runs: value("runs")?,
        out: value("out")?,
        since,
        now: given
            .iter()
            .position(|a| *a == "--now")
            .and_then(|i| given.get(i + 1))
            .filter(|v| !v.is_empty())
            .cloned(),
    })
}

fn write(out: &mut File, entry: &Entry) -> io::Result<()> {
    let now = tehas_core::time::now().rem_euclid(86_400);
    out.write_all(render::format(entry, now as u32).as_bytes())
}

fn open_out(path: &str) -> io::Result<File> {
    OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o644)
        .open(path)
}

// How much of a console file's end its key state is read from when the
// file is opened.
const KEYS_SEED: u64 = 256 * 1024;

// The key state of the console file as it stands: its last lines read
// after their console prefix as the writer reads them, the written status
// lines among them.
fn keys_of(path: &str) -> mask::KeyState {
    let Some((bytes, whole)) = tehas_core::tail::read_tail(std::path::Path::new(path), KEYS_SEED)
    else {
        return mask::KeyState::new();
    };
    let text = String::from_utf8_lossy(&bytes);
    // A first line the read cut is left out.
    match text.split_once('\n') {
        Some((_, rest)) if !whole => mask::KeyState::seeded(rest),
        _ => mask::KeyState::seeded(&text),
    }
}

// A line the file gets without going through the mask's entry path: the
// state is moved past it by hand, so the seed of a later open counts every
// line the file holds. A status line holds no marker, so this only keeps
// the count with the file.
fn write_status(out: &mut File, keys: &mut mask::KeyState, said: String) -> io::Result<()> {
    for line in said.split('\n') {
        keys.step(line);
    }
    write(out, &Entry::new("tehas", said, None))
}

// A console file removed or replaced while the cycle runs is opened again by
// its name, or the rest of the cycle would go to a file no one can read. The
// key state is read again from the file opened.
fn reopened(out: File, path: &str, keys: &mut mask::KeyState) -> io::Result<File> {
    let same = match (fs::metadata(path), out.metadata()) {
        (Ok(named), Ok(held)) => named.dev() == held.dev() && named.ino() == held.ino(),
        _ => false,
    };
    if same {
        Ok(out)
    } else {
        let out = open_out(path)?;
        *keys = keys_of(path);
        Ok(out)
    }
}

fn run(args: &Args, stop: &AtomicBool) -> io::Result<()> {
    let mut out = open_out(&args.out)?;
    // One key state for the file: a key printed over several entries is
    // masked in each.
    let mut keys = keys_of(&args.out);
    let mut follower = tail::Follower::default();
    let mut seen: HashSet<String> = HashSet::new();
    // The last two lines written, so a tick that changed nothing writes the
    // file again not at all.
    let mut written: Option<now::Now> = None;
    write_status(
        &mut out,
        &mut keys,
        "console attached, waiting for the cycle".to_string(),
    )?;
    loop {
        // Read before the lines are: a stop that arrives during a pass is
        // followed by one more pass, so the last lines are not lost.
        let stopping = stop.load(Ordering::Relaxed);
        out = reopened(out, &args.out, &mut keys)?;
        // The progress lines are read once a pass and given to both readers:
        // the console file and, for --now, the step and the notice. Reading the
        // log again for those two would read the same bytes twice, and the
        // follower is what knows which lines are new.
        let fresh = follower.new_lines(&args.progress);
        for line in &fresh {
            if let Some(key) = render::progress_key(line) {
                if !seen.insert(key) {
                    continue;
                }
            }
            if let Some(entry) = render::progress_line(&mut keys, line) {
                write(&mut out, &entry)?;
            }
        }
        if let Some(path) = &args.now {
            // Written only when this pass moved one of the two lines: with a
            // cycle that says nothing the loop reads the same file each tick.
            // A now file that cannot be written ends the console as an
            // unwritable console file does, and the work script says so.
            let next = written
                .as_ref()
                .unwrap_or(&now::Now::default())
                .later(&now::read(&fresh));
            if written.as_ref() != Some(&next) {
                now::write(path, &next)?;
                written = Some(next);
            }
        }
        for transcript in follower.transcripts(&args.runs, args.since) {
            // A stop that arrives now goes straight to the last pass.
            if !stopping && stop.load(Ordering::Relaxed) {
                break;
            }
            let role = tail::role(&transcript.path);
            let who = mask::mask(&role);
            for line in follower.transcript_lines(&transcript) {
                for entry in render::transcript_line(&mut keys, &who, &line) {
                    write(&mut out, &entry)?;
                }
            }
        }
        let skipped = follower.take_skipped();
        if skipped > 0 {
            let said = format!("log lines over 1 MiB left out: {skipped}");
            write_status(&mut out, &mut keys, said)?;
        }
        let unheld = follower.take_unheld();
        if unheld > 0 {
            let said = format!("unfinished log lines left out, 16 MiB of them held: {unheld}");
            write_status(&mut out, &mut keys, said)?;
        }
        if stopping {
            break;
        }
        let mut waited = Duration::ZERO;
        while waited < POLL && !stop.load(Ordering::Relaxed) {
            sleep(TICK);
            waited += TICK;
        }
    }
    write_status(
        &mut out,
        &mut keys,
        "cycle ended, console detached".to_string(),
    )
}

// To stderr, and no matter if it cannot be written: with a full disk it
// cannot, and the exit status must still be the one this file promises.
fn complain(message: &str) {
    let _ = writeln!(io::stderr(), "{message}");
}

/// The console's wiring: the one module of the program that names the
/// adapter. A command that reads or writes tickets takes its handle from
/// here, and its own code and tests know the port alone.
mod wiring {
    use std::time::Duration;
    use tehas_ports::{Mark, MarkName, TicketWrites};

    type Runner = Box<dyn tehas_core::forge::GhRunner>;

    /// The host's own gh: the word core names. A module of this program asks
    /// wiring for it and never spells the word.
    pub(crate) fn host_gh() -> &'static str {
        tehas_core::forge::GH
    }

    /// The three answers of the operator's site kept apart for the console's
    /// reads: where no site stands there is no handle and the answer is the
    /// port's own refusal, a refusal refuses with the site's own reason and
    /// makes no runner of gh, and where a site stands it answers the reads,
    /// its refusal of a port refused too and GitHub asked no other way.
    fn operator_settle(
        home: Option<&std::path::Path>,
        pin: Result<Option<tehas_ports::ProjectId>, String>,
    ) -> Settled {
        settle(
            &tehas_core::features::env_lookup,
            home,
            pin,
            tehas_ops::operator::operator_site_in,
        )
    }

    /// The instance's home and the project's id on record read there: the
    /// pair an operator's site asks of its caller, which the start hands
    /// the adapter's side of its read. No home names no id.
    pub(crate) fn home_pin() -> (
        Option<std::path::PathBuf>,
        Result<Option<tehas_ports::ProjectId>, String>,
    ) {
        match tehas_core::home::Home::from_env() {
            Some(home) => (
                Some(home.root().to_path_buf()),
                tehas_ops::operator::project_pin(home.root()),
            ),
            None => (None, Ok(None)),
        }
    }

    /// The console's one ticket write handle of the instance's repository:
    /// the operator's `ticket_writes` where the instance has a site, asked
    /// as the factory by `caller` and pinned by the id on record (#3437,
    /// `tehas_ops::operator::project_pin` of the home `TEHAS_HOME` names).
    /// The direct handle of the built-in code host left with that crate, so
    /// where no site stands there is no handle and the refusal says so.
    pub(crate) fn tickets(
        _repo: &str,
        _program: &str,
        _bound: Duration,
        caller: &'static str,
    ) -> Result<Box<dyn TicketWrites>, String> {
        use tehas_ports::{Actor, Caller, Scope};
        let (home, pin) = home_pin();
        match operator_settle(home.as_deref(), pin) {
            // The operator's site answers: the caller's maker of a gh handle
            // never runs, and a site that serves no writes port is refused,
            // not asked GitHub another way.
            Settled::Site(site) => site
                .ticket_writes(&Actor::Ours(Scope::Full), Caller::new(caller))
                .map(|h| h as Box<dyn TicketWrites>)
                .map_err(|_| "no site serves the ticket writes port".to_string()),
            // The direct handle of the built-in code host left with that
            // crate: with no site standing no site serves the port, and
            // GitHub is asked no other way.
            Settled::Direct => Err("no site serves the ticket writes port".to_string()),
            Settled::Refused(why) => Err(why),
        }
    }

    /// The handle `console update carry` reads the live pause of the old
    /// control issue with: the operator's site, as the other reads of this
    /// program have it. None when the instance names no repository, no
    /// site stands, or the standing site serves no tickets port: the carry
    /// reads the pause no other way, so it says what it cannot read and
    /// fails closed, as it did when no repository stood.
    pub(crate) fn carry_tickets() -> Option<Box<dyn tehas_ports::Tickets>> {
        let repo = tehas_ops::forge::repo()?;
        let runner = Box::new(tehas_core::forge::Bounded::new(
            host_gh(),
            tehas_ops::forge::CALL_BOUND,
        ));
        tickets_over(&repo, runner, "update carry").ok()
    }

    /// A tickets handle on the instance's repository from the operator's
    /// site, asked by `caller`. The tidy gave its own runner for the direct
    /// build; with that build gone the runner asks nothing, and with no
    /// site standing no site serves the port and the handle is refused.
    pub(crate) fn tickets_over(
        _repo: &str,
        _runner: Runner,
        caller: &'static str,
    ) -> Result<Box<dyn tehas_ports::Tickets>, String> {
        use tehas_ports::{Actor, Caller, Scope};
        let (home, pin) = home_pin();
        match operator_settle(home.as_deref(), pin) {
            // A standing site that serves no tickets port is refused here,
            // as the operator module's own reader refuses it: the caller's
            // runner is no other way to GitHub.
            Settled::Site(site) => site
                .tickets(&Actor::Ours(Scope::Full), Caller::new(caller))
                .map(|h| h as Box<dyn tehas_ports::Tickets>)
                .map_err(|_| "no site serves the tickets port".to_string()),
            Settled::Direct => Err("no site serves the tickets port".to_string()),
            Settled::Refused(why) => Err(why),
        }
    }

    /// The read handle of the snapshot's reads from the operator's site
    /// alone, asked as the factory by `caller`, over the `lookup`, `home`
    /// and `pin` the caller read: the retried build of the direct path left
    /// with the built-in code host crate, so where no site stands the port's
    /// own refusal answers and GitHub is asked no other way.
    pub(crate) fn tickets_read(
        lookup: &dyn Fn(&str) -> Option<String>,
        home: Option<&std::path::Path>,
        pin: Result<Option<tehas_ports::ProjectId>, String>,
        caller: &'static str,
    ) -> Result<Box<dyn tehas_ports::Tickets>, String> {
        use tehas_ports::{Actor, Caller, Scope};
        match settle(lookup, home, pin, tehas_ops::operator::operator_site_in) {
            Settled::Site(site) => site
                .tickets(&Actor::Ours(Scope::Full), Caller::new(caller))
                .map(|h| h as Box<dyn tehas_ports::Tickets>)
                .map_err(|_| "no site serves the tickets port".to_string()),
            Settled::Direct => Err("no site serves the tickets port".to_string()),
            Settled::Refused(why) => Err(why),
        }
    }

    /// The blueprints handles as the factory, from the operator's site the
    /// instance has: the site knows the factory's account by what `home`
    /// records of its bot. The in-process site of the built-in code host
    /// left with that crate, so where no site stands the handles are
    /// refused as an unreachable host answers, and gh runs on no other way.
    pub(crate) fn blueprints(
        _repo: &str,
        _program: &str,
        _bound: Duration,
        home: &std::path::Path,
    ) -> tehas_ports::Got<(
        Box<dyn tehas_ports::Blueprints>,
        Box<dyn tehas_ports::BlueprintWrites>,
    )> {
        use tehas_ports::{Actor, Caller, Outcome, Passing, Scope, Sent};
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("plan"));
        let pin = tehas_ops::operator::project_pin(home);
        match operator_settle(Some(home), pin) {
            // The operator's site answers, and its refusal of a port passes
            // through as it is: the direct build never stands behind it.
            Settled::Site(site) => Ok((site.blueprints(&by, c)?, site.blueprint_writes(&by, c)?)),
            Settled::Direct | Settled::Refused(_) => Err(Outcome::Unavailable {
                why: Passing::Unreachable,
                sent: Sent::No,
            }),
        }
    }

    /// The settle of the operator's site, the shape of
    /// `tehas_ops::github::operator_site_in`: the environment `lookup`, the
    /// instance's `home` and the project's `pin` on record answer the site,
    /// its absence, or the refusal. A law of the plan drives its own settle,
    /// as the start's laws drive the read beside it.
    pub(crate) type Settle = fn(
        &dyn Fn(&str) -> Option<String>,
        Option<&std::path::Path>,
        Result<Option<tehas_ports::ProjectId>, String>,
    )
        -> Result<Option<std::boxed::Box<dyn tehas_ports::Site>>, String>;

    /// What the settle of the plan's writes gave, the three answers:
    /// `Direct` is the absence of an operator's site, which now answers the
    /// refusals beside `Refused` since the built-in code host left; `Refused`
    /// is the line naming why the operator's site cannot be had, and on a
    /// refusal no gh runs; `Site` is the operator's site, whose handles the
    /// notices and the filing ask.
    pub(crate) enum Settled {
        Direct,
        Refused(String),
        Site(std::boxed::Box<dyn tehas_ports::Site>),
    }

    /// The one settle the plan's writes follow, beside `blueprints`: the
    /// branch of the start, held as one function a law can drive. The pair
    /// (`home`, `pin`) is `home_pin`'s, given by the caller so a law hands
    /// its own, and `ask` is `tehas_ops::github::operator_site_in` where the
    /// command runs. The console reads no socket directory of its own: the
    /// settle is the start's rule, the environment first and then the
    /// dispatcher's drop in, and its refusals pass through in their own
    /// words.
    pub(crate) fn settle(
        lookup: &dyn Fn(&str) -> Option<String>,
        home: Option<&std::path::Path>,
        pin: Result<Option<tehas_ports::ProjectId>, String>,
        ask: Settle,
    ) -> Settled {
        match ask(lookup, home, pin) {
            Ok(None) => Settled::Direct,
            Ok(Some(site)) => Settled::Site(site),
            Err(why) => Settled::Refused(why),
        }
    }

    /// The preview's one reader of changes, asked on the code-host port of
    /// the operator's site. None when the instance has no site, it cannot
    /// even be wired or its site refuses, which the sweep reads as no
    /// answer and keeps every preview: the direct build of the built-in
    /// code host left with that crate and stands behind nothing now.
    pub(crate) fn preview_host(
        home: &std::path::Path,
        _repo: &str,
    ) -> Option<Box<dyn tehas_ports::CodeHost + Send>> {
        use tehas_ports::{Actor, Caller, Scope};
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("preview"));
        let pin = tehas_ops::operator::project_pin(home);
        match operator_settle(Some(home), pin) {
            Settled::Site(site) => site.code_host(&by, c).ok(),
            Settled::Direct | Settled::Refused(_) => None,
        }
    }

    /// A mark as the site spells it, for a command that writes its label
    /// itself: the tidy's search and edit. The operator's word where the
    /// instance has a site, and its refusal of the answer is a refusal of
    /// the write: the built-in adapter's own table left with that crate, so
    /// where no site stands no word is spelled and the write is refused.
    pub(crate) fn mark_name(mark: &Mark) -> Result<String, String> {
        let (home, pin) = home_pin();
        match operator_settle(home.as_deref(), pin) {
            Settled::Site(site) => Ok(site.mark_name(mark)),
            Settled::Direct => Err("no site answers the mark's word".to_string()),
            Settled::Refused(why) => Err(why),
        }
    }

    /// The mark a label name given on a command line is: one of tehas's
    /// words, or a project's own mark, the site's word where the instance
    /// has one. None for a name no mark can have; Err where the operator's
    /// site refuses, which the command says and does nothing else about.
    pub(crate) fn mark_of(label: &str) -> Result<Option<Mark>, String> {
        use tehas_ports::Marks;
        let (home, pin) = home_pin();
        match operator_settle(home.as_deref(), pin) {
            Settled::Site(site) => match Marks::open(&*site).word(label) {
                // The site knows no such word: today's rule reads the name,
                // as it does where no site stands.
                Some(mark) => Ok(Some(mark)),
                None => Ok(today_mark(label)),
            },
            Settled::Direct => Ok(today_mark(label)),
            Settled::Refused(why) => Err(why),
        }
    }

    /// The rule for a label name the site does not know: a project's own
    /// mark by its name. The words of tehas are the site's table alone now.
    fn today_mark(label: &str) -> Option<Mark> {
        MarkName::new(label).ok().map(Mark::Project)
    }
}

/// The release reads of tehas's own release project stand with no served
/// answer: the read stops with the refusal the anonymous road already
/// gave when it could wire no handle, in its own words. A follow-up unit
/// brings the read back on a served port.
fn no_releases(
    _by: &tehas_ports::Actor,
    _repo: &str,
    _bound: Duration,
) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
    Err(tehas_ports::Outcome::Refused(
        tehas_ports::Refusal::Unsupported,
    ))
}

/// One asset of the newest release of `repo`, asked without a credential:
/// the signed vetted list and its bundle ride a public release. The
/// anonymous read on another project stands with no served answer now, so
/// the fetch stops with the refusal the road already gave when it could
/// wire no handle.
fn vetted_asset(_repo: &str, _name: &str) -> Result<Vec<u8>, String> {
    Err(
        tehas_ports::Outcome::Refused(tehas_ports::Refusal::Unsupported)
            .line()
            .to_string(),
    )
}

/// Whether a fetched list and bundle stand for the release's allowed
/// identities. Until a release ships the pinned trust root the signature
/// check needs, nothing verifies, and the host keeps the list it last
/// accepted. Answering yes without a root would take the gate off its
/// signing, so this answers no.
fn vetted_check(
    _: &[u8],
    _: &[u8],
    _: &[tehas_core::plugin::vetted::AllowedIdentity],
) -> Result<(), String> {
    Err("this release builds no verifier for the vetted list".to_string())
}

fn mask_stdin() -> io::Result<()> {
    let mut given = Vec::new();
    io::stdin().read_to_end(&mut given)?;
    let masked = mask::mask(&String::from_utf8_lossy(&given));
    io::stdout().write_all(masked.as_bytes())
}

fn main() -> ExitCode {
    // No command takes a word that is not text: `run` refuses it, with the usage
    // of its command when that command has one.
    let words = std::env::args_os().skip(1);
    let words: Vec<String> = words.map(|a| a.to_string_lossy().into_owned()).collect();
    if words.first().is_some_and(|w| w == "front") {
        let given: Vec<std::ffi::OsString> = std::env::args_os().skip(2).collect();
        return ExitCode::from(front::main(&given));
    }
    if words.first().is_some_and(|w| w == "run") {
        let text = std::env::args_os().all(|a| a.to_str().is_some());
        return ExitCode::from(run::main(&words[1..], text));
    }
    let given = std::env::args_os()
        .skip(1)
        .map(|a| a.into_string())
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| "console: an argument is not UTF-8".to_string());
    if let Ok(given) = &given {
        match given.first().map(String::as_str) {
            Some("check-product") => return ExitCode::from(product::check(&given[1..])),
            Some("clean") => return ExitCode::from(clean::main(&given[1..])),
            Some("disk") => return ExitCode::from(disk::main(&given[1..])),
            Some("epics") => return ExitCode::from(epics::main(&given[1..])),
            Some("tickets") => return ExitCode::from(tickets::main(&given[1..])),
            Some("flags") => return ExitCode::from(holds::main(&given[1..])),
            Some("init-product") => return ExitCode::from(product::init(&given[1..])),
            Some("dev") => return ExitCode::from(dev::main(&given[1..])),
            Some("rukas") => return ExitCode::from(rukas::main(&given[1..])),
            Some("sandbox") => return ExitCode::from(sandbox::main(&given[1..])),
            Some("preview") => {
                return ExitCode::from(preview::main(&given[1..], crate::wiring::preview_host))
            }
            Some("settings") => return ExitCode::from(settings::main(&given[1..])),
            Some("setup") => return ExitCode::from(setup::main(&given[1..])),
            Some("slice") => return ExitCode::from(slice::main(&given[1..])),
            Some("health") => return ExitCode::from(health::main(&given[1..])),
            Some("ids") => return ExitCode::from(ids::main(&given[1..])),
            Some("label") => return ExitCode::from(label::main(&given[1..])),
            Some("state") => return ExitCode::from(state::main(&given[1..])),
            Some("status") => return ExitCode::from(status::main(&given[1..])),
            Some("shipped") => return ExitCode::from(shipped::main(&given[1..])),
            Some("tidy") => {
                return ExitCode::from(tidy::main(
                    &given[1..],
                    &|repo, runner| wiring::tickets_over(repo, runner, "tidy"),
                    &wiring::mark_name,
                    wiring::host_gh(),
                ))
            }
            Some("plan") => return ExitCode::from(plan::main(&given[1..])),
            Some("tehas") => return ExitCode::from(commands::tehas(&given[1..])),
            Some("tehasbot") => return ExitCode::from(commands::tehasbot(&given[1..])),
            Some("top") => return ExitCode::from(top::main(&given[1..])),
            Some("update") => {
                return ExitCode::from(update::main(
                    &given[1..],
                    &no_releases,
                    &wiring::carry_tickets,
                    &vetted_asset,
                    &vetted_check,
                ))
            }
            Some("usage") => return ExitCode::from(commands::usage(&given[1..])),
            _ => {}
        }
    }
    let given = given.and_then(|mut given| {
        mask::set_private(&private(&mut given)?)?;
        Ok(given)
    });
    let given = match given {
        Ok(given) => given,
        Err(message) => {
            complain(&message);
            return ExitCode::from(2);
        }
    };
    if given == ["--mask"] {
        return match mask_stdin() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                complain(&format!("console: --mask: {e}"));
                ExitCode::FAILURE
            }
        };
    }
    let args = match args(&given) {
        Ok(args) => args,
        Err(message) => {
            complain(&message);
            return ExitCode::from(2);
        }
    };
    let stop = Arc::new(AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        if let Err(e) = signal_hook::flag::register(signal, Arc::clone(&stop)) {
            complain(&format!("console: cannot listen for signal {signal}: {e}"));
            return ExitCode::FAILURE;
        }
    }
    match run(&args, &stop) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            complain(&format!("console: {}: {e}", args.out));
            ExitCode::FAILURE
        }
    }
}
