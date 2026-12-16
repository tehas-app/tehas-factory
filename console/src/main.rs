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
//!   console pins check|move --root <dir> ...
//!
//! The release's move of the pinned tools to the newest minor and patch of
//! their major, see ops/src/pins/mod.rs.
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
//!   console gh <real gh> <log> [words]
//!
//! What host/shim/gh execs: a read execs gh, a write runs it and leaves a line
//! in the write log, see github/src/gh_shim.rs.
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
    account, clean, disk, edge, forge, freeze, github, health, holds, host_message, ids, mcp, pins,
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
mod login_token;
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
    use tehas_core::forge::{Bounded, Retried};
    use tehas_ports::{Mark, MarkName, TicketWrites};

    type Runner = Box<dyn tehas_core::forge::GhRunner>;

    /// The host's own gh, named once in the adapter. A module of this
    /// program asks wiring for it and never spells the word.
    pub(crate) fn host_gh() -> &'static str {
        tehas_github::host_gh()
    }

    /// The three answers of the operator's site kept apart for the console's
    /// reads: where no site stands the caller builds the direct handle as
    /// today, a refusal refuses with the site's own reason and makes no
    /// runner of gh, and where a site stands it answers the reads, its
    /// refusal of a port refused too and GitHub asked no other way.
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

    /// A tickets handle on `repo`, asking the site through `program`, each
    /// call in `bound`: the console's one write handle of the instance's
    /// repository, so it carries the pin of the id on record (#3437,
    /// `tehas_ops::operator::project_pin` of the home `TEHAS_HOME` names).
    /// With no home set, or with no id on record, nothing pins it and it
    /// writes as it did before the record. Where the store could not be read
    /// at all, the pin refuses its writes before anything is sent. The
    /// handle is the operator's `ticket_writes` where the instance has a
    /// site, asked as the factory by `caller`.
    pub(crate) fn tickets(
        repo: &str,
        program: &str,
        bound: Duration,
        caller: &'static str,
    ) -> Result<Box<dyn TicketWrites>, String> {
        use tehas_ports::{Actor, Caller, Scope};
        let (home, pin) = home_pin();
        match operator_settle(home.as_deref(), pin.clone()) {
            // The operator's site answers: the caller's maker of a gh handle
            // never runs, and a site that serves no writes port is refused,
            // not asked GitHub another way.
            Settled::Site(site) => site
                .ticket_writes(&Actor::Ours(Scope::Full), Caller::new(caller))
                .map(|h| h as Box<dyn TicketWrites>)
                .map_err(|_| "no site serves the ticket writes port".to_string()),
            // No site answers: the direct handle, made only here.
            Settled::Direct => {
                let runner = Box::new(Bounded::new(program, bound));
                Ok(Box::new(
                    tehas_github::GitHub::new(repo, runner).with_pin(pin),
                ))
            }
            Settled::Refused(why) => Err(why),
        }
    }

    /// The handle `console update carry` reads the live pause of the old
    /// control issue with, for install.sh: the instance's own repository,
    /// asked through the host's gh, each call bounded like a poll's read.
    /// None when the instance names no repository to ask. The read gets
    /// the credential the rest of the install uses: the one mint owner
    /// gives this process the app's token when the person gave none, so
    /// an app-only host's first install reads the issue like everything
    /// else. No token to make is no stop: a gh that logs in by itself
    /// works, and a read that cannot be had fails closed.
    pub(crate) fn carry_tickets() -> Option<Box<dyn tehas_ports::Tickets>> {
        let repo = tehas_ops::forge::repo()?;
        let _ = tehas_ops::github::give_gh_the_app();
        let runner = Box::new(Bounded::new(host_gh(), tehas_ops::forge::CALL_BOUND));
        Some(Box::new(tehas_github::GitHub::new(&repo, runner)))
    }

    /// A tickets handle on `repo`, asking the site through `runner`: the
    /// tidy's, whose runner holds its bound and its retry. The operator's
    /// `tickets` where the instance has a site, asked by `caller`.
    pub(crate) fn tickets_over(
        repo: &str,
        runner: Runner,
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
            Settled::Direct => Ok(plain_tickets(repo, runner)),
            Settled::Refused(why) => Err(why),
        }
    }

    /// The direct path's read handle over the caller's own runner.
    pub(crate) fn plain_tickets(repo: &str, runner: Runner) -> Box<dyn tehas_ports::Tickets> {
        Box::new(tehas_github::GitHub::new(repo, runner))
    }

    /// A tickets handle on `repo` for the reads a person waits on, asking
    /// the site through `program`, each call tried again on a bad minute
    /// from one shared budget. A write is never asked twice: a command that
    /// writes takes the plain handle.
    pub(crate) fn tickets_retried(
        repo: &str,
        program: &str,
        bound: Duration,
    ) -> Box<dyn tehas_ports::Tickets> {
        let runner: Box<dyn tehas_core::forge::GhRunner> = Box::new(Retried {
            inner: Bounded::new(program, bound),
            budget: tehas_core::retry::Budget::new(),
            sleep: |secs| std::thread::sleep(Duration::from_secs(secs)),
        });
        Box::new(tehas_github::GitHub::new(repo, runner))
    }

    /// The blueprints handles on `repo` as the factory, asking the site
    /// through `program`, each call in `bound`: the site knows the factory's
    /// account by what `home` records of its bot. The operator's handles
    /// where the instance has a site.
    pub(crate) fn blueprints(
        repo: &str,
        program: &str,
        bound: Duration,
        home: &std::path::Path,
    ) -> tehas_ports::Got<(
        Box<dyn tehas_ports::Blueprints>,
        Box<dyn tehas_ports::BlueprintWrites>,
    )> {
        use tehas_ports::{Actor, Caller, Outcome, Passing, Scope, Sent, Site};
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("plan"));
        let pin = tehas_ops::operator::project_pin(home);
        match operator_settle(Some(home), pin.clone()) {
            // The operator's site answers, and its refusal of a port passes
            // through as it is: the direct build never stands behind it.
            Settled::Site(site) => Ok((site.blueprints(&by, c)?, site.blueprint_writes(&by, c)?)),
            Settled::Direct => {
                let (login, id) = tehas_core::accounts::bot(home);
                let program = program.to_string();
                let make: tehas_github::MakeRunner = std::sync::Arc::new(move |_| {
                    Ok(Box::new(Bounded::new(program.clone(), bound))
                        as Box<dyn tehas_core::forge::GhRunner>)
                });
                let site = tehas_github::GitHubSite::new(repo, &login, id, make).with_pin(pin);
                Ok((site.blueprints(&by, c)?, site.blueprint_writes(&by, c)?))
            }
            Settled::Refused(_) => Err(Outcome::Unavailable {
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
    /// `Direct` is today's path, the host's gh and the handles of
    /// `blueprints`; `Refused` is the line naming why the operator's site
    /// cannot be had, and on a refusal no gh runs; `Site` is the operator's
    /// site, whose handles the notices and the filing ask.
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

    /// The gh of the release read: the host's, handed the release read's own
    /// token when the instance has one (`github::release_token`, Contents
    /// read on TEHAS_RELEASE_REPO alone), so it asks the host's token of
    /// none of its calls.
    fn release_gh(bound: Duration, token: Option<String>) -> tehas_github::MakeRunner {
        std::sync::Arc::new(move |_| {
            let mut runner = Bounded::new(host_gh(), bound);
            runner.token.clone_from(&token);
            Ok(Box::new(runner) as Box<dyn tehas_core::forge::GhRunner>)
        })
    }

    /// The runner maker of one bound's calls on `gh`: the one place of this
    /// wiring the program's own reads name that program, so a caller asks
    /// for a bound and never names it.
    fn gh_make(bound: Duration) -> tehas_github::MakeRunner {
        std::sync::Arc::new(move |_| {
            Ok(Box::new(Bounded::new(host_gh(), bound)) as Box<dyn tehas_core::forge::GhRunner>)
        })
    }

    /// The preview's one reader of changes, asked on the code-host port:
    /// the site of `repo` acting as the factory, whose bot `home` records,
    /// or the operator's handle where the instance has a site. None when it
    /// cannot even be wired or where the operator's site refuses, which the
    /// sweep reads as no answer and keeps every preview; the direct build
    /// never stands behind a refusal.
    pub(crate) fn preview_host(
        home: &std::path::Path,
        repo: &str,
    ) -> Option<Box<dyn tehas_ports::CodeHost + Send>> {
        use tehas_ports::{Actor, Caller, Scope, Site};
        let (by, c) = (Actor::Ours(Scope::Full), Caller::new("preview"));
        let pin = tehas_ops::operator::project_pin(home);
        match operator_settle(Some(home), pin.clone()) {
            Settled::Site(site) => site.code_host(&by, c).ok(),
            Settled::Direct => {
                let (login, id) = tehas_core::accounts::bot(home);
                let site = tehas_github::GitHubSite::new(
                    repo,
                    &login,
                    id,
                    gh_make(tehas_core::call::GH_BOUND),
                )
                .with_pin(pin);
                site.code_host(&by, c).ok()
            }
            Settled::Refused(_) => None,
        }
    }

    /// The code host handle of `tehas update` on tehas's own release
    /// project `repo`, a site of its own (Decided 23), acting as `by`:
    /// `Actor::Ours(Scope::Read)` asks through the gh the host finds, which
    /// acts as the factory's App where host/env.sh is loaded, each call in
    /// `bound`; `Actor::Anonymous` through curl with no
    /// credential, its budget kept in the home's ledger and its reads
    /// together held to `bound` by the site's deadline. No account of that
    /// project is the factory's.
    pub(crate) fn releases(
        by: &tehas_ports::Actor,
        repo: &str,
        bound: Duration,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        releases_as(by, repo, bound, "update")
    }

    /// The code host handle of the status platform read on tehas's own
    /// release project: the same site as `releases`, its own caller.
    pub(crate) fn platform_releases(
        by: &tehas_ports::Actor,
        repo: &str,
        bound: Duration,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        releases_as(by, repo, bound, "platform")
    }

    fn releases_as(
        by: &tehas_ports::Actor,
        repo: &str,
        bound: Duration,
        caller: &'static str,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        use tehas_ports::{Actor, Caller, Site};
        let caller = Caller::new(caller);
        if *by != Actor::Anonymous {
            let make = release_gh(bound, tehas_ops::github::release_token());
            let site = tehas_github::GitHubSite::new(repo, "", None, make);
            return site.code_host(by, caller);
        }
        let site = tehas_github::GitHubSite::new(repo, "", None, gh_make(bound));
        anonymous(site, caller, false, Some(bound))
    }

    /// The code host handle of `console pins` for the public project `repo`
    /// (`owner/name`), for its releases and tags: no credential and no gh
    /// to run. Its budget is kept in the home's ledger when a home is set,
    /// and, when none is, in a fresh private place of its own under the
    /// system's temp directory that the run removes when it ends, so a
    /// release run needs no home to move the pins. The runner source
    /// refuses, since an anonymous handle runs no gh.
    pub(crate) fn anon_code_host(
        repo: &str,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        use tehas_ports::{Caller, Outcome, Refusal};
        let make: tehas_github::MakeRunner =
            std::sync::Arc::new(|_| Err(Outcome::Refused(Refusal::Unsupported)));
        let site = tehas_github::GitHubSite::new(repo, "", None, make);
        anonymous(site, Caller::new("pins"), true, None)
    }

    /// The anonymous code host handle of a site's project: curl, a ledger
    /// and a notice sink. With no home set it refuses, which is the guard
    /// the update and platform callers lean on: no home, no handle. A
    /// caller that needs only a throwaway place for its budget passes
    /// `scratch`, and the ledger is then kept in a fresh private directory
    /// under the system's temp dir that goes away with the handle. A
    /// caller with a `bound` of its own has it as the site's deadline, so
    /// its reads together stay inside it, as its gh's calls do; with none
    /// each request has curl's own bound (tehas-app/tehas-factory#4427).
    fn anonymous(
        site: tehas_github::GitHubSite,
        caller: tehas_ports::Caller,
        scratch: bool,
        bound: Option<Duration>,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        use std::sync::Arc;
        use tehas_ports::{Actor, At, Outcome, Refusal, Site};
        let ledger: Arc<dyn tehas_ports::Ledger> = match tehas_core::home::Home::from_env() {
            Some(home) => Arc::new(tehas_core::ledger::FileLedger::new(&home)),
            None if !scratch => return Err(Outcome::Refused(Refusal::Unsupported)),
            None => Arc::new(
                ScratchLedger::fresh().map_err(|_| Outcome::Refused(Refusal::Unsupported))?,
            ),
        };
        let site = site.with_anonymous_curl(curl(), ledger, Arc::new(JournalNotices));
        let Some(bound) = bound else {
            return site.code_host(&Actor::Anonymous, caller);
        };
        let secs = i64::try_from(bound.as_secs()).unwrap_or(i64::MAX);
        let until = At::new(tehas_core::time::now().saturating_add(secs));
        site.until(until).code_host(&Actor::Anonymous, caller)
    }

    /// The file ledger of a place of its own that goes away with it: the
    /// pins budget place when no home is set. Its directory is made afresh
    /// for every handle, so no name exists for another account to plant
    /// anything at, and its `state/` is made too, so the ledger is up from
    /// the first read. The whole directory is removed when the handle
    /// drops, so a run leaves nothing behind.
    struct ScratchLedger {
        ledger: tehas_core::ledger::FileLedger,
        dir: std::path::PathBuf,
    }

    impl ScratchLedger {
        /// A fresh private directory under the system's temp dir with its
        /// `state/` made inside, mode 700. Making it fails when anything
        /// already holds the name, which is what O_EXCL does for a file: a
        /// name won here belongs to this run alone, so nothing could have
        /// been planted in it. A name already held is dropped rather than
        /// cleared, since it is not this run's to touch. The mode is only
        /// ever narrowed by the umask, never widened, so another account
        /// can never enter the place.
        fn fresh() -> std::io::Result<ScratchLedger> {
            use std::fs;
            use std::os::unix::fs::DirBuilderExt;
            use std::sync::atomic::{AtomicU32, Ordering};
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let base = std::env::temp_dir();
            let me = std::process::id();
            // The name is not a secret, it does not need to be: making the
            // directory fails when anything already holds the name, so a
            // held name is passed over and the next one tried. A place is
            // never opened where this run did not make it.
            for _ in 0..32u32 {
                let number = NEXT.fetch_add(1, Ordering::Relaxed);
                let dir = base.join(format!("tehas-pins-ledger-{me}-{number}"));
                match fs::DirBuilder::new().mode(0o700).create(&dir) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(e),
                }
                let home = tehas_core::home::Home::new(&dir);
                let state = home.state_dir();
                if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&state) {
                    let _ = fs::remove_dir_all(&dir);
                    return Err(e);
                }
                return Ok(ScratchLedger {
                    ledger: tehas_core::ledger::FileLedger::new(&home),
                    dir,
                });
            }
            Err(std::io::Error::other(
                "no private place is free for the pins budget",
            ))
        }
    }

    impl Drop for ScratchLedger {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    impl tehas_ports::Ledger for ScratchLedger {
        fn budget(
            &self,
            host: &tehas_ports::HostId,
            holder: &tehas_ports::Holder,
            pool: tehas_ports::Pool,
        ) -> Result<Option<tehas_ports::Budget>, tehas_ports::LedgerDown> {
            self.ledger.budget(host, holder, pool)
        }

        fn put_budget(
            &self,
            host: &tehas_ports::HostId,
            holder: &tehas_ports::Holder,
            pool: tehas_ports::Pool,
            b: tehas_ports::Budget,
        ) -> Result<(), tehas_ports::LedgerDown> {
            self.ledger.put_budget(host, holder, pool, b)
        }

        fn health(
            &self,
            host: &tehas_ports::HostId,
            whose: &tehas_ports::Whose,
        ) -> Result<tehas_ports::HealthState, tehas_ports::LedgerDown> {
            self.ledger.health(host, whose)
        }

        fn swap_health(
            &self,
            host: &tehas_ports::HostId,
            whose: &tehas_ports::Whose,
            expect: &tehas_ports::HealthState,
            new: &tehas_ports::HealthState,
        ) -> Result<bool, tehas_ports::LedgerDown> {
            self.ledger.swap_health(host, whose, expect, new)
        }

        fn failed(
            &self,
            host: &tehas_ports::HostId,
            f: tehas_ports::Failure,
            keep: u32,
        ) -> Result<(), tehas_ports::LedgerDown> {
            self.ledger.failed(host, f, keep)
        }

        fn failures(
            &self,
            host: &tehas_ports::HostId,
            since: tehas_ports::At,
        ) -> Result<Vec<tehas_ports::Failure>, tehas_ports::LedgerDown> {
            self.ledger.failures(host, since)
        }
    }

    /// The `Notices` of the anonymous reads: each is written to stderr in
    /// plain words, where the unit's journal keeps it. The anonymous
    /// reader's health notices have no other home on a host yet.
    struct JournalNotices;

    impl tehas_ports::Notices for JournalNotices {
        fn notice(&self, n: tehas_ports::Notice) {
            use std::io::Write;
            let _ = writeln!(std::io::stderr(), "tehas: {}", notice_words(&n));
        }
    }

    /// One notice as one plain line, in the order its fields read: the
    /// host, the realm that saw it, who it is about, what changed, and
    /// when it was seen. No debug shapes: a person reads this line in the
    /// unit's journal.
    fn notice_words(n: &tehas_ports::Notice) -> String {
        use tehas_ports::{Health, Passing, Pool, Realm, Whose};
        let realm = match n.realm {
            Realm::CodeHost => "code host",
            Realm::Issues => "issues",
            Realm::Tickets => "tickets",
        };
        let whose = match &n.whose {
            Whose::Host => "the host".to_string(),
            Whose::Holder(_) => "a holder".to_string(),
            Whose::Pool(_, pool) => format!(
                "the {} pool",
                match pool {
                    Pool::Calls => "calls",
                    Pool::Priced => "priced",
                    Pool::Search => "search",
                    Pool::Writes => "writes",
                    _ => "unknown",
                }
            ),
        };
        let state = match &n.what {
            Health::Unavailable(why) => format!(
                "is out ({})",
                match why {
                    Passing::Timeout => "it took too long",
                    Passing::Unreachable => "it could not be reached",
                    Passing::Server => "the site failed",
                    Passing::Broken => "a check run failed",
                }
            ),
            Health::Spent { until, .. } => {
                format!("is spent until {}", until.secs())
            }
            Health::SignedOut => "is signed out".to_string(),
            Health::Recovered => "is healthy again".to_string(),
            Health::LedgerDown => {
                "cannot be checked: the ledger is down, so a change may be told twice".to_string()
            }
            Health::TokenNotDropped => {
                "keeps a refused token: it could not be dropped, so it may be read until it expires"
                    .to_string()
            }
            _ => "reports a state this copy does not know".to_string(),
        };
        format!(
            "{} ({}): {whose} {state}, seen at {}",
            n.host.as_str(),
            realm,
            n.at.secs()
        )
    }

    /// curl as the operator's PATH finds it, as gh is found, else as the
    /// adapter finds it: in /usr/bin or /bin. It runs with the adapter's
    /// own environment either way.
    fn curl() -> tehas_github::Curl {
        curl_on_path().map_or_else(tehas_github::Curl::new, tehas_github::Curl::at)
    }

    fn curl_on_path() -> Option<std::path::PathBuf> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&path)
            .map(|d| d.join("curl"))
            .find(|p| tehas_core::file::runnable(p))
    }

    /// Who a person's token is: the login GitHub's `GET /user` names, asked
    /// through the adapter's authorised curl, found as [`curl`] finds it.
    /// None for a repository that is not `owner/name`.
    pub(crate) fn token_login(repo: &str) -> Option<Box<crate::login_token::Whose>> {
        use tehas_github::Trade;
        let curl = curl_on_path().map_or_else(
            tehas_github::AuthorisedCurl::default,
            tehas_github::AuthorisedCurl::at,
        );
        let access = tehas_github::Access::new(curl, repo)?;
        Some(Box::new(move |token: &str| {
            access.user(token).map(|person| person.login)
        }))
    }

    /// A mark as the site spells it, for a command that writes its label
    /// itself: the tidy's search and edit. The operator's word where the
    /// instance has a site, and its refusal of the answer is a refusal of
    /// the write, not the table's word.
    pub(crate) fn mark_name(mark: &Mark) -> Result<String, String> {
        let (home, pin) = home_pin();
        match operator_settle(home.as_deref(), pin) {
            Settled::Site(site) => {
                let word = site.mark_name(mark);
                // The site spells no word of this mark: today's table
                // answers, as it does where no site stands.
                Ok(if word.is_empty() {
                    tehas_github::table::mark_name(mark)
                } else {
                    word
                })
            }
            Settled::Direct => Ok(tehas_github::table::mark_name(mark)),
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

    /// Today's rule for a label name given on a command line: one of
    /// tehas's own words, or a project's own mark by its name.
    fn today_mark(label: &str) -> Option<Mark> {
        tehas_github::table::word(label).or_else(|| MarkName::new(label).ok().map(Mark::Project))
    }

    /// `tehas github writes` and `tehasbot github-writes`: the day's writes
    /// as the gh shim's log tells them.
    pub(crate) fn github_writes(given: &[String]) -> u8 {
        tehas_github::gh_writes::main(given)
    }

    #[cfg(test)]
    mod tests {
        use super::notice_words;
        use tehas_ports::{
            At, Budget, Health, HealthState, Holder, HolderId, HostId, Ledger, Notice, Passing,
            Pool, Realm, Whose,
        };

        fn notice(whose: Whose, what: Health) -> Notice {
            Notice::new(
                HostId::new("github.com"),
                whose,
                Realm::CodeHost,
                what,
                At::new(1795530000),
            )
        }

        fn caller() -> Holder {
            Holder::Anonymous(HolderId::new("caller"))
        }

        /// One line per state, in plain words: the journal is read by a
        /// person, not a debugger.
        #[test]
        fn notices_are_written_in_plain_words() {
            let host = Whose::Host;
            assert_eq!(
                notice_words(&notice(host.clone(), Health::Unavailable(Passing::Server))),
                "github.com (code host): the host is out (the site failed), seen at 1795530000"
            );
            assert_eq!(
                notice_words(&notice(host.clone(), Health::Unavailable(Passing::Timeout))),
                "github.com (code host): the host is out (it took too long), seen at 1795530000"
            );
            assert_eq!(
                notice_words(&notice(
                    Whose::Pool(caller(), Pool::Calls),
                    Health::Spent {
                        pool: Pool::Calls,
                        until: At::new(1795531000),
                    },
                )),
                "github.com (code host): the calls pool is spent until 1795531000, seen at 1795530000"
            );
            assert_eq!(
                notice_words(&notice(host.clone(), Health::Recovered)),
                "github.com (code host): the host is healthy again, seen at 1795530000"
            );
            for (realm, word) in [(Realm::Issues, "issues"), (Realm::Tickets, "tickets")] {
                let mut n = notice(host.clone(), Health::Recovered);
                n.realm = realm;
                assert_eq!(
                    notice_words(&n),
                    format!("github.com ({word}): the host is healthy again, seen at 1795530000")
                );
            }
            assert_eq!(
                notice_words(&notice(host.clone(), Health::LedgerDown)),
                "github.com (code host): the host cannot be checked: the ledger is down, so a change may be told twice, seen at 1795530000"
            );
            assert_eq!(
                notice_words(&notice(
                    Whose::Holder(Holder::Ours(HolderId::new("ours"))),
                    Health::SignedOut
                )),
                "github.com (code host): a holder is signed out, seen at 1795530000"
            );
            assert_eq!(
                notice_words(&notice(
                    Whose::Holder(caller()),
                    Health::Unavailable(Passing::Unreachable)
                )),
                "github.com (code host): a holder is out (it could not be reached), seen at 1795530000"
            );
            assert_eq!(
                notice_words(&notice(
                    Whose::Holder(caller()),
                    Health::Unavailable(Passing::Broken)
                )),
                "github.com (code host): a holder is out (a check run failed), seen at 1795530000"
            );
            assert_eq!(
                notice_words(&notice(
                    Whose::Holder(caller()),
                    Health::TokenNotDropped
                )),
                "github.com (code host): a holder keeps a refused token: it could not be dropped, so it may be read until it expires, seen at 1795530000"
            );
            for state in [
                Health::Unavailable(Passing::Timeout),
                Health::Unavailable(Passing::Server),
                Health::SignedOut,
                Health::Recovered,
                Health::LedgerDown,
                Health::TokenNotDropped,
                Health::Unknown(tehas_ports::Word::Health),
            ] {
                let line = notice_words(&notice(Whose::Holder(caller()), state));
                assert!(!line.contains('{') && !line.contains('"'), "{line}");
            }
        }

        /// `console pins` makes a working anonymous handle even with no home
        /// set: the pins caller gives its budget a place of its own, so a
        /// release run needs no home to move the pins. The home is taken
        /// away in the environment of a child of this test binary, as the
        /// plan's shim test does: a process-wide unset in the parallel run
        /// would race any other test that reads TEHAS_HOME.
        #[test]
        fn pins_wiring_makes_a_handle_without_a_home() {
            let ran = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "wiring::tests::the_child_pins_wiring_makes_a_handle",
                ])
                .env("TEHAS_PINS_LEDGER_CHILD", "1")
                .env_remove("TEHAS_HOME")
                .output()
                .unwrap();
            // stdout pins that the filter matched a test at all: 0 passed is a
            // green run of nothing.
            let out = String::from_utf8_lossy(&ran.stdout);
            assert!(
                ran.status.success() && out.contains("1 passed"),
                "the child did not pass: {out}{}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }

        #[test]
        fn the_child_pins_wiring_makes_a_handle() {
            // Only the parent above runs it with the marker; alone it is nothing.
            if std::env::var("TEHAS_PINS_LEDGER_CHILD").is_err() {
                return;
            }
            assert!(
                std::env::var_os("TEHAS_HOME").is_none(),
                "the child must run with no home set"
            );
            assert!(
                super::anon_code_host("cli/cli").is_ok(),
                "the pins wiring refused with no home set"
            );
            // The budget ledger of a pins place is up, not merely built: on a
            // clean scratch place the health reads answer Healthy rather than
            // say the ledger is down, a budget round trip keeps its value, and
            // the whole place is gone once the handle drops.
            let place = super::ScratchLedger::fresh().expect("a fresh private place for a budget");
            let dir = place.dir.clone();
            assert!(dir.is_dir(), "the place is not a directory");
            let home = tehas_core::home::Home::new(&dir);
            assert!(home.state_dir().is_dir(), "the place has no state");
            let host = HostId::new("github.com");
            let holder = Holder::Anonymous(HolderId::new("pins"));
            assert_eq!(
                place.health(&host, &Whose::Host),
                Ok(HealthState::Healthy),
                "the pins budget ledger is down"
            );
            assert_eq!(place.budget(&host, &holder, Pool::Calls), Ok(None));
            let budget = Budget::new(59, At::new(1795531000));
            assert_eq!(
                place.put_budget(&host, &holder, Pool::Calls, budget),
                Ok(())
            );
            assert_eq!(
                place.budget(&host, &holder, Pool::Calls),
                Ok(Some(budget)),
                "the pins budget did not stay kept"
            );
            drop(place);
            assert!(!dir.exists(), "the pins place was left behind");
        }

        /// The update path still refuses with no home set: it passes no
        /// place of its own, so the guard that no home means no handle
        /// still holds for it and for the platform caller beside it. The
        /// home is taken away in the environment of a child, as above.
        #[test]
        fn update_wiring_refuses_without_a_home() {
            let ran = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "wiring::tests::the_child_update_refuses_without_a_home",
                ])
                .env("TEHAS_UPDATE_REFUSAL_CHILD", "1")
                .env_remove("TEHAS_HOME")
                .output()
                .unwrap();
            // stdout pins that the filter matched a test at all: 0 passed is a
            // green run of nothing.
            let out = String::from_utf8_lossy(&ran.stdout);
            assert!(
                ran.status.success() && out.contains("1 passed"),
                "the child did not pass: {out}{}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }

        #[test]
        fn the_child_update_refuses_without_a_home() {
            // Only the parent above runs it with the marker; alone it is nothing.
            if std::env::var("TEHAS_UPDATE_REFUSAL_CHILD").is_err() {
                return;
            }
            assert!(
                std::env::var_os("TEHAS_HOME").is_none(),
                "the child must run with no home set"
            );
            use tehas_ports::{Actor, Outcome, Refusal};
            let got = super::releases(
                &Actor::Anonymous,
                "cli/cli",
                std::time::Duration::from_secs(10),
            );
            assert!(
                matches!(got, Err(Outcome::Refused(Refusal::Unsupported))),
                "the update path made a handle with no home set"
            );
        }

        /// The anonymous reads of `tehas update` and of the platform read
        /// stay inside the bound each caller gives, 60 seconds, through
        /// the site's deadline, so a stalled host holds neither past it;
        /// the pins read has no deadline and keeps its 120 seconds a page
        /// (tehas-app/tehas-factory#4427). A stub curl on the PATH keeps
        /// each call's `--max-time`; the home and the PATH go into the
        /// environment of a child of this test binary, as above.
        #[test]
        fn update_and_platform_hold_their_anonymous_reads_to_their_bound() {
            let place = std::env::temp_dir().join(format!(
                "tehas-anon-bound-{}-{}",
                std::process::id(),
                tehas_core::time::now()
            ));
            let bin = place.join("bin");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::create_dir_all(place.join("home/state")).unwrap();
            let kept = place.join("max-times");
            let stub = format!(
                "#!/bin/sh\nwas=\nfor a in \"$@\"; do [ \"$was\" = --max-time ] && \
                 printf '%s\\n' \"$a\" >> '{}'; was=$a; done\n\
                 printf 'HTTP/2 200 \\r\\n\\r\\n[]'\n",
                kept.display()
            );
            let program = bin.join("curl");
            std::fs::write(&program, stub).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            let path = format!(
                "{}:{}",
                bin.display(),
                std::env::var("PATH").unwrap_or_default()
            );
            let ran = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "wiring::tests::the_child_reads_anonymously_within_each_bound",
                ])
                .env("TEHAS_ANON_BOUND_CHILD", "1")
                .env("TEHAS_HOME", place.join("home"))
                .env("PATH", path)
                .output()
                .unwrap();
            let out = String::from_utf8_lossy(&ran.stdout);
            let times = std::fs::read_to_string(&kept).unwrap_or_default();
            let _ = std::fs::remove_dir_all(&place);
            assert!(
                ran.status.success() && out.contains("1 passed"),
                "the child did not pass: {out}{}",
                String::from_utf8_lossy(&ran.stderr)
            );
            let times: Vec<u64> = times.lines().map(|t| t.parse().unwrap()).collect();
            assert_eq!(times.len(), 3, "{times:?}");
            for (t, whose) in times[..2].iter().zip(["update", "platform"]) {
                assert!((1..=60).contains(t), "the {whose} read was given {t} s");
            }
            assert_eq!(times[2], 120, "the pins read");
        }

        #[test]
        fn the_child_reads_anonymously_within_each_bound() {
            // Only the parent above runs it with the marker; alone it is nothing.
            if std::env::var("TEHAS_ANON_BOUND_CHILD").is_err() {
                return;
            }
            use std::num::NonZeroU32;
            use tehas_ports::{Actor, ALL_MAX};
            let bound = std::time::Duration::from_secs(60);
            let mut update = super::releases(&Actor::Anonymous, "o/r", bound).unwrap();
            assert!(update.releases(ALL_MAX).is_ok(), "the update read");
            let mut platform = super::platform_releases(&Actor::Anonymous, "o/r", bound).unwrap();
            let first = NonZeroU32::new(5).unwrap();
            assert!(platform.recent_releases(first).is_ok(), "the platform read");
            let mut pins = super::anon_code_host("o/r").unwrap();
            assert!(pins.releases(ALL_MAX).is_ok(), "the pins read");
        }

        /// The console's one ticket write handle carries the pin of the id
        /// on record (#3437): through `tickets`, a write of a repository
        /// that answers another id is refused before anything is sent, and
        /// the repository of the id on record still writes. The home goes
        /// into the environment of a child of this test binary, as the
        /// plan's shim test does: a process-wide set_var in the parallel
        /// run would race any other test that reads TEHAS_HOME.
        #[test]
        fn the_ticket_writes_of_the_console_are_pinned_to_the_id_on_record() {
            let ran = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "wiring::tests::the_child_writes_under_a_recorded_id",
                ])
                .env("TEHAS_TICKETS_PIN_CHILD", "1")
                .env_remove("TEHAS_HOME")
                .output()
                .unwrap();
            // stdout pins that the filter matched a test at all: 0 passed is a
            // green run of nothing.
            let out = String::from_utf8_lossy(&ran.stdout);
            assert!(
                ran.status.success() && out.contains("1 passed"),
                "the child did not pass: {out}{}",
                String::from_utf8_lossy(&ran.stderr)
            );
        }

        #[test]
        fn the_child_writes_under_a_recorded_id() {
            // Only the parent above runs it with the marker; alone it is nothing.
            if std::env::var("TEHAS_TICKETS_PIN_CHILD").is_err() {
                return;
            }
            use std::num::NonZeroU64;
            use std::time::Duration;
            use tehas_ports::{Mark, Outcome, TicketKey, Unread};
            const REPO: &str = "acme/widget";
            let key = |n| TicketKey::Number(NonZeroU64::new(n).unwrap());
            let dir = tehas_core::testdir::TestDir::new("wiring-tickets-pin");
            let libexec = dir.path().join("libexec");
            std::fs::create_dir_all(&libexec).unwrap();
            // The store of the home answers the record with an id of its own,
            // the shape `project_pin` reads.
            let store = libexec.join("store");
            write_script(
                &store,
                "#!/bin/sh\nprintf '%s\\n' \
                 '{\"api\":1,\"ok\":true,\"verb\":\"project-pin\",\"id\":\"7001\"}'\n",
            );
            std::env::set_var("TEHAS_HOME", dir.path());
            // The stub that answers the question of the name with the id
            // `TEHAS_PIN_ANSWER` holds, and writes every call's words down.
            let asker = dir.path().join("asker");
            write_script(
                &asker,
                "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"$TEHAS_PIN_CALL_LOG\"\n\
                 case \"$*\" in\n\
                 *\"databaseId nameWithOwner\"*) \
                 printf '%s\\n' \
                 \"{\\\"data\\\":{\\\"repository\\\":{\\\"databaseId\\\":$TEHAS_PIN_ANSWER,\
                 \\\"nameWithOwner\\\":\\\"acme/widget\\\"}}}\" ;;\n\
                 *) printf '%s\\n' '{}' ;;\n\
                 esac\n",
            );
            let asker = asker.to_str().unwrap().to_string();
            // The pin refuses the write of a name that moved: the handle
            // asked only the read of the pin, and no write crossed.
            let moved = dir.path().join("calls-moved");
            std::env::set_var("TEHAS_PIN_CALL_LOG", &moved);
            std::env::set_var("TEHAS_PIN_ANSWER", "999");
            let mut h = super::tickets(REPO, &asker, Duration::from_secs(20), "law").unwrap();
            assert_eq!(
                h.mark(&key(7), &Mark::Epic),
                Err(Outcome::Unread(Unread::Inconsistent))
            );
            let calls = std::fs::read_to_string(&moved).unwrap_or_default();
            assert_eq!(calls.lines().count(), 1, "beyond the read: {calls}");
            assert!(
                calls.contains("databaseId nameWithOwner"),
                "the one call is no read of the pin: {calls}"
            );
            // The id on record is the id of the repository: the same handle
            // writes, after the one read of the pin.
            let stood = dir.path().join("calls-stood");
            std::env::set_var("TEHAS_PIN_CALL_LOG", &stood);
            std::env::set_var("TEHAS_PIN_ANSWER", "7001");
            let mut h = super::tickets(REPO, &asker, Duration::from_secs(20), "law").unwrap();
            assert_eq!(h.mark(&key(7), &Mark::Epic), Ok(()));
            let calls = std::fs::read_to_string(&stood).unwrap_or_default();
            let lines: Vec<&str> = calls.lines().collect();
            assert_eq!(lines.len(), 2, "the read and the write: {calls}");
            assert!(
                lines[1].contains("labels"),
                "the second call is no write: {}",
                lines[1]
            );
        }

        /// A script of `text`, executable by its owner alone.
        fn write_script(at: &std::path::Path, text: &str) {
            std::fs::write(at, text).unwrap();
            std::fs::set_permissions(at, std::os::unix::fs::PermissionsExt::from_mode(0o700))
                .unwrap();
        }
    }
}

/// One asset of the newest release of `repo`, asked without a credential:
/// the signed vetted list and its bundle ride a public release, so no
/// token is needed and none is sent. The console's wiring brings the code
/// host, as ops names none of its own.
fn vetted_asset(repo: &str, name: &str) -> Result<Vec<u8>, String> {
    let mut host = wiring::anon_code_host(repo).map_err(|o| o.line().to_string())?;
    let release = host
        .latest_release()
        .map_err(|o| o.line().to_string())?
        .ok_or_else(|| "the repository has no release".to_string())?;
    let file = tehas_ports::FileName::new(name).map_err(|_| "not a file name".to_string())?;
    // A list is a few kilobytes and its bundle the size of a certificate
    // chain: one megabyte is far above both, and far below anything that
    // is no list.
    let mut bytes: Vec<u8> = Vec::new();
    host.download(&release.tag, &file, 1 << 20, &mut bytes)
        .map_err(|o| o.line().to_string())?;
    Ok(bytes)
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
    if words.first().is_some_and(|w| w == tehas_github::host_gh()) {
        let given: Vec<std::ffi::OsString> = std::env::args_os().skip(2).collect();
        return ExitCode::from(tehas_github::gh_shim::main(&given));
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
            Some("pins") => {
                return ExitCode::from(pins::main(&given[1..], &wiring::anon_code_host))
            }
            Some("plan") => return ExitCode::from(plan::main(&given[1..])),
            Some("tehas") => return ExitCode::from(commands::tehas(&given[1..])),
            Some("tehasbot") => return ExitCode::from(commands::tehasbot(&given[1..])),
            Some("top") => return ExitCode::from(top::main(&given[1..])),
            Some("update") => {
                return ExitCode::from(update::main(
                    &given[1..],
                    &wiring::releases,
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
