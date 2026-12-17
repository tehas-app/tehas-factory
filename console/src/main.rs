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

    /// The read-only door a child host binds for the release reads, named
    /// as the adapter's socket table names it: the socket that serves reads
    /// and no writes (DS4 3.1, rows 7 and 10).
    const CHILD_SOCKET: &str = "mcp.sock";

    /// The release's own default entries and signing identities, compiled
    /// in with it: two of the three homes of the closed set of DS8 3.3,
    /// the third being the release repository itself.
    const RELEASE_DEFAULTS: &str = include_str!("../../api/plugins-default");
    const RELEASE_SIGNERS: &str = include_str!("../../api/plugins-signers");

    /// The caller's side of a child host, the shape F-CH
    /// (tehas-app/tehas-factory#5200) gives
    /// `tehas_adapter_api::child::Child`: start the program for one project
    /// on the socket named, as `as_user` when the caller is root, wait for
    /// the one ready line, and hand the site over the child's socket
    /// (DS4 3.2). The console names these words and no others: the child
    /// answers on the ports, the plugin owns the call to the provider, and
    /// the site is a second instance beside the operator's. A child that
    /// does not stand is down, and its read answers that nothing was
    /// sent.
    pub(crate) type ChildStarter = dyn Fn(
            &std::path::Path,
            &str,
            &tehas_ports::RepoName,
            Option<(u32, u32)>,
        ) -> Result<std::sync::Arc<dyn tehas_ports::Site + Send + Sync>, String>
        + Send
        + Sync;

    /// The children of this run, one per project asked and not one per read
    /// (DS4 3.2): each starts at its first read and lives as long as the
    /// command does. The release project and, in an update with plugins on,
    /// each default entry's repository: two, in practice.
    type Children = std::sync::Mutex<
        std::collections::HashMap<String, std::sync::Arc<dyn tehas_ports::Site + Send + Sync>>,
    >;
    static CHILDREN: std::sync::OnceLock<Children> = std::sync::OnceLock::new();

    /// The map of this run's children.
    fn children() -> &'static Children {
        CHILDREN.get_or_init(Default::default)
    }

    /// The adapter program of the command's own `libexec`: the installed
    /// one for `tehas update`, as DS4 3.2 has it. A checkout carries no
    /// component beside the program, and the feature's own words say which
    /// tree lacks it.
    fn child_program() -> Result<std::path::PathBuf, String> {
        let home = tehas_core::home::Home::from_env()
            .ok_or_else(|| "the release reads ask an installed host: no TEHAS_HOME".to_string())?;
        let program = home.root().join("libexec").join("tehas-adapter");
        program
            .is_file()
            .then_some(program)
            .ok_or_else(|| tehas_core::features::ADAPTER_LEFT_OUT.to_string())
    }

    /// The children this run has started: each lives as long as the
    /// process, since dropping one ends the child and takes its directory
    /// with it (DS4 3.2). A command is short-lived and asks at most two
    /// projects, so the run's holds stay two.
    static CHILD_HOLD: std::sync::OnceLock<
        std::sync::Mutex<Vec<tehas_adapter_api::child::Child>>,
    > = std::sync::OnceLock::new();

    /// The starter of the run: the two calls the child host gives beside
    /// the site — start the program on the named socket for the one
    /// project, as `as_user` when the caller is root, and hand the site
    /// over the child's directory with no pin (the release project is none
    /// of the instance's records), no lender (the reads go out as nobody)
    /// and no bot. The child goes to the run's holds before its site
    /// leaves this function, so it stands while the command does. A child
    /// that says nothing, says anything else, or ends before it is ready
    /// is the down a caller answers with before anything is sent.
    fn start_child(
        program: &std::path::Path,
        socket: &str,
        project: &tehas_ports::RepoName,
        as_user: Option<(u32, u32)>,
    ) -> Result<std::sync::Arc<dyn tehas_ports::Site + Send + Sync>, String> {
        let socket = tehas_adapter_api::sockets::Socket::parse(socket)
            .ok_or_else(|| format!("no child socket named {socket}"))?;
        let child = tehas_adapter_api::child::Child::start(program, socket, project, as_user)
            .map_err(|down| down.why)?;
        let site = child
            .site(Ok(None), None, None)
            .map_err(|down| down.why)?;
        CHILD_HOLD
            .get_or_init(Default::default)
            .lock()
            .map_err(|_| "the child holds of the run are closed".to_string())?
            .push(child);
        Ok(std::sync::Arc::new(site))
    }

    /// The projects a release read may ask and no other, the closed set of
    /// DS8 3.3: the release repository (`TEHAS_RELEASE_REPO`, else the
    /// built-in one), each entry's repository of the release's
    /// `api/plugins-default`, and each signer's repository of its
    /// `api/plugins-signers`. A file that does not parse adds nothing, as
    /// the moments that read it refuse themselves beside it.
    fn release_projects() -> Vec<tehas_ports::RepoName> {
        use tehas_core::plugin::vetted;
        let mut names: Vec<String> = Vec::new();
        names.extend(tehas_core::release::repo());
        if let Ok(defaults) = vetted::parse_defaults(RELEASE_DEFAULTS.as_bytes()) {
            names.extend(defaults.entries.into_iter().map(|d| d.entry.repo));
        }
        if let Ok(signers) = vetted::parse_signers(RELEASE_SIGNERS.as_bytes()) {
            names.extend(signers.into_iter().map(|s| s.repository));
        }
        names
            .into_iter()
            .filter_map(|name| tehas_ports::RepoName::new(name).ok())
            .collect()
    }

    /// The answer of a read the child cannot serve: the child that does
    /// not stand, says nothing, or ends before it is ready is down, and
    /// the read answers before anything is sent (DS4 3.2).
    fn child_down() -> tehas_ports::Outcome {
        tehas_ports::Outcome::Unavailable {
            why: tehas_ports::Passing::Unreachable,
            sent: tehas_ports::Sent::No,
        }
    }

    /// The code host handle of one release read of `repo`: the child host
    /// of DS4 over the closed set, asked as nobody, the second site
    /// instance beside the operator's. `starter`, `children` and
    /// `program` are the run's own for the makers below; a law hands its
    /// own, as the plan's laws drive their settle.
    fn release_host(
        starter: &ChildStarter,
        children: &Children,
        program: &std::path::Path,
        by: &tehas_ports::Actor,
        repo: &str,
        caller: &'static str,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        use tehas_ports::{Actor, Caller, Outcome, Refusal, RepoName, Site};
        if *by != Actor::Anonymous {
            // The release project is none of the instance's projects, so
            // the child has no narrowed token to lend until DS1's stands
            // (DS4 3.3). "No token to lend, nothing sent" is the outcome
            // the road gave when it had no gh to run, and the caller's
            // second try of `first` follows on it.
            return Err(child_down());
        }
        let Ok(project) = RepoName::new(repo) else {
            return Err(Outcome::Refused(Refusal::Unsupported));
        };
        // Outside the closed set nothing is asked: no child stands for the
        // stranger, and no other road to the provider stands here.
        if !release_projects().contains(&project) {
            return Err(Outcome::Refused(Refusal::Unsupported));
        }
        let mut held = children
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let site = match held.get(project.as_str()) {
            Some(site) => site.clone(),
            None => match starter(program, CHILD_SOCKET, &project, None) {
                Ok(site) => {
                    held.insert(project.as_str().to_string(), site.clone());
                    site
                }
                Err(_) => return Err(child_down()),
            },
        };
        drop(held);
        // The child holds its own bounds, a call's time and bytes and its
        // thirty minutes (DS4 3.2 and 3.6), so the maker asks nothing of
        // the caller's bound of it.
        site.code_host(&Actor::Anonymous, Caller::new(caller))
    }

    /// One release read of the run: the run's starter, the run's children
    /// and the program of the run's own `libexec`. A tree that carries no
    /// program answers as a child that is down, saying nothing of its own.
    fn release_read(
        by: &tehas_ports::Actor,
        repo: &str,
        caller: &'static str,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        match child_program() {
            Ok(program) => release_host(&start_child, children(), &program, by, repo, caller),
            Err(_) => Err(child_down()),
        }
    }

    /// The code host handle of `tehas update` on tehas's own release
    /// project and on the default entries' repositories: the child host
    /// over the closed set, asked as nobody (DS4 3.1, rows 7 and 8).
    pub(crate) fn releases(
        by: &tehas_ports::Actor,
        repo: &str,
        _bound: Duration,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        release_read(by, repo, "update")
    }

    /// The code host handle of the status platform read on tehas's own
    /// release project: the same child road as `releases`, its own caller
    /// (DS4 3.1, row 10).
    pub(crate) fn platform_releases(
        by: &tehas_ports::Actor,
        repo: &str,
        _bound: Duration,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        release_read(by, repo, "platform")
    }

    /// One asset of the newest release of `repo`, asked without a
    /// credential on the child host of the closed set: the signed vetted
    /// list and its bundle ride a public release (DS8 3.3, item 3). Its
    /// `starter`, `children` and `program` are a law's own here, and the
    /// run's own below.
    pub(crate) fn vetted_asset_on(
        starter: &ChildStarter,
        children: &Children,
        program: &std::path::Path,
        repo: &str,
        name: &str,
    ) -> Result<Vec<u8>, String> {
        let mut host = release_host(
            starter,
            children,
            program,
            &tehas_ports::Actor::Anonymous,
            repo,
            "vetted",
        )
        .map_err(|o| o.line().to_string())?;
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

    /// The vetted asset of the run's own child host.
    pub(crate) fn vetted_asset(repo: &str, name: &str) -> Result<Vec<u8>, String> {
        match child_program() {
            Ok(program) => vetted_asset_on(&start_child, children(), &program, repo, name),
            Err(why) => Err(why),
        }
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

    #[cfg(test)]
    mod tests {
        /// A site that keeps who asked its code host port, over `inner`:
        /// the laws of the release reads read the actor and the caller
        /// back, so the anonymous road is pinned and not assumed.
        struct Asked {
            inner: std::sync::Arc<dyn tehas_ports::Site + Send + Sync>,
            asks: std::sync::Mutex<Vec<(tehas_ports::Actor, String)>>,
        }

        impl Asked {
            fn over(world: &tehas_ports::fake::World) -> std::sync::Arc<Asked> {
                std::sync::Arc::new(Asked {
                    inner: std::sync::Arc::new(tehas_ports::fake::FakeSite::new(world)),
                    asks: std::sync::Mutex::new(Vec::new()),
                })
            }
            fn asked(&self) -> Vec<(tehas_ports::Actor, String)> {
                self.asks.lock().unwrap().clone()
            }
        }

        /// Every method forwards, and the code host hand keeps who asked.
        impl tehas_ports::Site for Asked {
            fn realms(&self) -> &[tehas_ports::Realm] {
                self.inner.realms()
            }
            fn tickets(
                &self,
                by: &tehas_ports::Actor,
                caller: tehas_ports::Caller,
            ) -> tehas_ports::Got<Box<dyn tehas_ports::Tickets + Send>> {
                self.inner.tickets(by, caller)
            }
            fn ticket_writes(
                &self,
                by: &tehas_ports::Actor,
                caller: tehas_ports::Caller,
            ) -> tehas_ports::Got<Box<dyn tehas_ports::TicketWrites + Send>> {
                self.inner.ticket_writes(by, caller)
            }
            fn blueprints(
                &self,
                by: &tehas_ports::Actor,
                caller: tehas_ports::Caller,
            ) -> tehas_ports::Got<Box<dyn tehas_ports::Blueprints + Send>> {
                self.inner.blueprints(by, caller)
            }
            fn blueprint_writes(
                &self,
                by: &tehas_ports::Actor,
                caller: tehas_ports::Caller,
            ) -> tehas_ports::Got<Box<dyn tehas_ports::BlueprintWrites + Send>> {
                self.inner.blueprint_writes(by, caller)
            }
            fn code_host(
                &self,
                by: &tehas_ports::Actor,
                caller: tehas_ports::Caller,
            ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
                self.asks
                    .lock()
                    .unwrap()
                    .push((by.clone(), caller.as_str().to_string()));
                self.inner.code_host(by, caller)
            }
            fn code_host_writes(
                &self,
                by: &tehas_ports::Actor,
                caller: tehas_ports::Caller,
            ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHostWrites + Send>> {
                self.inner.code_host_writes(by, caller)
            }
            fn identity(
                &self,
                by: &tehas_ports::Actor,
                caller: tehas_ports::Caller,
            ) -> tehas_ports::Got<Box<dyn tehas_ports::Identity + Send>> {
                self.inner.identity(by, caller)
            }
            fn board(
                &self,
                by: &tehas_ports::Actor,
                caller: tehas_ports::Caller,
            ) -> tehas_ports::Got<Box<dyn tehas_ports::Board + Send>> {
                self.inner.board(by, caller)
            }
            fn meter(&self) -> Vec<tehas_ports::MeterRow> {
                self.inner.meter()
            }
            fn mark_name(&self, mark: &tehas_ports::Mark) -> String {
                self.inner.mark_name(mark)
            }
            fn until(&self, until: tehas_ports::At) -> std::sync::Arc<dyn tehas_ports::Site> {
                self.inner.until(until)
            }
        }

        /// The release project of the closed set, as this run reads it.
        fn release_project() -> tehas_ports::RepoName {
            tehas_ports::RepoName::new(tehas_core::release::repo().unwrap()).unwrap()
        }

        /// The words of a program: the laws' starter is handed a program's
        /// name and reads nothing of it, as the run's own starter is handed
        /// the program of its `libexec` (DS4 3.2).
        fn program() -> std::path::PathBuf {
            std::path::Path::new("tehas-adapter").to_path_buf()
        }

        /// One repository of the release's default entries, and one of its
        /// signers: the other two members of the closed set, taken from
        /// the compiled-in files and never named here.
        fn entry_project() -> tehas_ports::RepoName {
            let d = tehas_core::plugin::vetted::parse_defaults(super::RELEASE_DEFAULTS.as_bytes())
                .expect("the release's own defaults parse");
            tehas_ports::RepoName::new(d.entries[0].entry.repo.clone()).unwrap()
        }
        fn signer_project() -> tehas_ports::RepoName {
            let s = tehas_core::plugin::vetted::parse_signers(super::RELEASE_SIGNERS.as_bytes())
                .expect("the release's own signers parse");
            tehas_ports::RepoName::new(s[0].repository.clone()).unwrap()
        }

        /// The release read asks the second site as nobody, under its own
        /// caller, and the handle answers the release list: the plugin owns
        /// the call and the console named no provider. The factory's actor
        /// answers before the child starts, as nothing can be lent to it.
        #[test]
        fn the_release_read_asks_the_second_site_as_nobody() {
            use tehas_ports::{Actor, ALL_MAX};
            let world = tehas_ports::fake::World::new().release("v9.9.9", &[]);
            let asked = Asked::over(&world);
            let handed = asked.clone();
            let starter = move |_p: &std::path::Path,
                                _s: &str,
                                _pr: &tehas_ports::RepoName,
                                _u: Option<(u32, u32)>| {
                Ok(handed.clone() as std::sync::Arc<dyn tehas_ports::Site + Send + Sync>)
            };
            let children: super::Children = std::sync::Mutex::new(std::collections::HashMap::new());
            let repo = release_project();
            let mut got = super::release_host(
                &starter,
                &children,
                &program(),
                &Actor::Anonymous,
                repo.as_str(),
                "update",
            )
            .expect("the child's site answers the read");
            assert!(got.releases(ALL_MAX).is_ok(), "the list rides the handle");
            assert_eq!(
                asked.asked(),
                vec![(Actor::Anonymous, "update".to_string())],
                "the release read was not asked as nobody, under its own caller"
            );
            // The factory's actor: nothing to lend, nothing sent, and no
            // child stood for it (DS4 3.3).
            let by = Actor::Ours(tehas_ports::Scope::Read);
            let got = super::release_host(
                &starter,
                &children,
                &program(),
                &by,
                repo.as_str(),
                "update",
            );
            assert!(
                matches!(
                    got,
                    Err(tehas_ports::Outcome::Unavailable {
                        why: tehas_ports::Passing::Unreachable,
                        sent: tehas_ports::Sent::No,
                    })
                ),
                "the factory's try answered otherwise"
            );
            assert_eq!(asked.asked().len(), 1, "the factory's try asked the site");
        }

        /// One child per repository the command asks, not one per read
        /// (DS4 3.2): the release project and an entry's repository stand
        /// once each, however often they are read.
        #[test]
        fn a_child_stands_once_per_project() {
            use tehas_ports::Actor;
            let world = tehas_ports::fake::World::new().release("v1.0.0", &[]);
            let site = Asked::over(&world);
            let handed = site.clone();
            let started = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let counter = started.clone();
            let starter = move |p: &std::path::Path,
                                _s: &str,
                                project: &tehas_ports::RepoName,
                                _u: Option<(u32, u32)>| {
                counter.lock().unwrap().push((
                    project.as_str().to_string(),
                    p.to_string_lossy().into_owned(),
                ));
                Ok(handed.clone() as std::sync::Arc<dyn tehas_ports::Site + Send + Sync>)
            };
            let children: super::Children = std::sync::Mutex::new(std::collections::HashMap::new());
            let repo = release_project();
            let entry = entry_project();
            for _ in 0..2 {
                super::release_host(
                    &starter,
                    &children,
                    &program(),
                    &Actor::Anonymous,
                    repo.as_str(),
                    "update",
                )
                .unwrap();
            }
            super::release_host(
                &starter,
                &children,
                &program(),
                &Actor::Anonymous,
                entry.as_str(),
                "update",
            )
            .unwrap();
            assert_eq!(
                *started.lock().unwrap(),
                vec![
                    (repo.as_str().to_string(), "tehas-adapter".to_string()),
                    (entry.as_str().to_string(), "tehas-adapter".to_string()),
                ],
                "not one child per project asked, at the handed program"
            );
        }

        /// The closed set of DS8 3.3 is the release repository, every
        /// default entry's repository and every signer's repository, and
        /// nothing else. A stranger outside it is refused before a child
        /// starts: nothing is asked of it.
        #[test]
        fn the_closed_set_answers_and_no_stranger_is_asked() {
            use tehas_ports::Actor;
            let projects = super::release_projects();
            for in_set in [release_project(), entry_project(), signer_project()] {
                assert!(
                    projects.contains(&in_set),
                    "{} is not read on the child host, though it stands in the closed set",
                    in_set.as_str()
                );
            }
            let stranger = tehas_ports::RepoName::new("someone/else").unwrap();
            assert!(
                !projects.contains(&stranger),
                "a stranger stands in the set"
            );
            let started = std::sync::Arc::new(std::sync::Mutex::new(0usize));
            let counter = started.clone();
            let starter = move |_p: &std::path::Path,
                                _s: &str,
                                _pr: &tehas_ports::RepoName,
                                _u: Option<(u32, u32)>| {
                *counter.lock().unwrap() += 1;
                Ok(std::sync::Arc::new(tehas_ports::fake::FakeSite::new(
                    &tehas_ports::fake::World::new(),
                ))
                    as std::sync::Arc<dyn tehas_ports::Site + Send + Sync>)
            };
            let children: super::Children = std::sync::Mutex::new(std::collections::HashMap::new());
            for outside in ["someone/else", "no a name"] {
                let got = super::release_host(
                    &starter,
                    &children,
                    &program(),
                    &Actor::Anonymous,
                    outside,
                    "update",
                );
                assert!(
                    matches!(
                        got,
                        Err(tehas_ports::Outcome::Refused(
                            tehas_ports::Refusal::Unsupported
                        ))
                    ),
                    "{outside} was not refused as nothing this read does"
                );
            }
            assert_eq!(*started.lock().unwrap(), 0, "a stranger made a child start");
        }

        /// The child that cannot be had stops the read before anything is
        /// sent: the starter's own refusal reaches the caller as the child
        /// that says nothing is down (DS4 3.2), and nothing is kept of a
        /// child that did not stand.
        #[test]
        fn a_child_that_does_not_start_answers_that_nothing_was_sent() {
            use tehas_ports::Actor;
            let starter = |_p: &std::path::Path,
                           _s: &str,
                           _pr: &tehas_ports::RepoName,
                           _u: Option<(u32, u32)>|
             -> Result<
                std::sync::Arc<dyn tehas_ports::Site + Send + Sync>,
                String,
            > { Err("the child said nothing".to_string()) };
            let children: super::Children = std::sync::Mutex::new(std::collections::HashMap::new());
            let repo = release_project();
            let got = super::release_host(
                &starter,
                &children,
                &program(),
                &Actor::Anonymous,
                repo.as_str(),
                "update",
            );
            assert!(
                matches!(
                    got,
                    Err(tehas_ports::Outcome::Unavailable {
                        why: tehas_ports::Passing::Unreachable,
                        sent: tehas_ports::Sent::No,
                    })
                ),
                "a down child answered otherwise"
            );
            assert!(children.lock().unwrap().is_empty(), "a down child was kept");
        }

        /// The vetted list rides the newest release of its signer's
        /// repository, on the same child road: the bytes come through the
        /// plugin's download, and a repository outside the closed set is
        /// refused in its own words.
        #[test]
        fn the_vetted_list_rides_the_newest_release_of_its_signer() {
            let world = tehas_ports::fake::World::new()
                .release("v1.0.0", &[("tehas-vetted.json", b"the list".as_slice())]);
            let site = Asked::over(&world);
            let handed = site.clone();
            let starter = move |_p: &std::path::Path,
                                _s: &str,
                                _pr: &tehas_ports::RepoName,
                                _u: Option<(u32, u32)>| {
                Ok(handed.clone() as std::sync::Arc<dyn tehas_ports::Site + Send + Sync>)
            };
            let children: super::Children = std::sync::Mutex::new(std::collections::HashMap::new());
            let signer = signer_project();
            let bytes = super::vetted_asset_on(
                &starter,
                &children,
                &program(),
                signer.as_str(),
                "tehas-vetted.json",
            )
            .expect("the list came off the release");
            assert_eq!(bytes, b"the list");
            assert!(
                site.asked()
                    .iter()
                    .all(|(by, caller)| *by == tehas_ports::Actor::Anonymous && caller == "vetted"),
                "the vetted read was not asked as nobody: {:?}",
                site.asked()
            );
            let refused = super::vetted_asset_on(
                &starter,
                &children,
                &program(),
                "someone/else",
                "tehas-vetted.json",
            );
            assert!(refused.is_err(), "a stranger served the list");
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
                    &wiring::releases,
                    &wiring::carry_tickets,
                    &wiring::vetted_asset,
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
