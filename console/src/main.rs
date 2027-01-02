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
//!   console --progress <ndjson> ... --parent <pid>
//!
//! With --parent it ends too when the process of that number is no longer the one
//! that started it. It holds the lock of the cycle, as every program that a cycle
//! starts does, so one that went on after a cycle was killed would hold the issue.
//!
//!   console --mask [--private <name>]...
//!
//! The mask alone: standard input to standard output, for tehas-cycle work's own
//! line on the dashboard, so that the mask is written in one place. The input
//! is read in pieces of about 1 MiB, cut only at a line end that no key
//! block and no secret value runs over, and written as the mask of the whole
//! text writes it, so less than 8 MiB of it is held at once. What stays
//! open past 4 MiB is hidden whole: a key block to its footer, and a secret
//! value, a line longer than 4 MiB or text not yet cut to the end of the
//! input. With a secret value of several lines held, an end is cut only once
//! the text read past it is long enough to tell, which grows with the square
//! of the longest value: past a few KiB, an input of short lines longer than
//! 4 MiB is hidden whole. See core/src/mask/read.rs.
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
//!   console rukas target <follow> <repo> | image <repo> <commit> | fetch <clone> <commit> | reason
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
//!   console tehas status|disk|state|limit|pause|analytics|api|labels|resume|drain|history|export|stop|dev|dev-login|mcp|version ...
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
    account, clean, disk, edge, freeze, github, health, holds, host_message, ids, mcp, read_cert,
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
mod forge;
mod front;
mod history;
mod label;
mod labels;
mod links;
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
mod session;
mod snapshot;
mod start;
mod state;
mod status;
mod tail;
mod tickets;
mod version;
mod wake;

use render::Entry;
use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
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
    // The process it ends with, when one was named.
    parent: Option<u32>,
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
    let parent = match given.iter().any(|a| a == "--parent") {
        false => None,
        true => {
            let pid = value("parent")?;
            let read = pid.parse().ok();
            Some(read.ok_or(format!("console: --parent is not a process: {pid}"))?)
        }
    };
    Ok(Args {
        parent,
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
    render::written_to(Path::new(&args.out));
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
    use tehas_ops::NoAsset;
    use tehas_ports::{Mark, MarkName, TicketWrites};

    /// The words the github entry of the shipped defaults speaks of
    /// itself: the label a person reads, and the shapes of the tokens it
    /// takes. None when the entries hold no github entry that says both.
    pub(crate) fn github_words() -> Option<(String, Vec<tehas_core::plugin::vetted::TokenShape>)> {
        let defaults =
            tehas_core::plugin::vetted::parse_defaults(RELEASE_DEFAULTS.as_bytes()).ok()?;
        let entry = defaults.entries.iter().find(|d| d.plugin == "github")?;
        Some((
            entry.entry.label.clone()?,
            entry.entry.token_shapes.clone()?,
        ))
    }

    /// Whose a person's token is, over the identity port: the brought
    /// token is lent to one call, `me` of the identity port on a handle
    /// opened as the person, and the answer says whose it is. The console
    /// lends no factory token with it, and a call that cannot be made as
    /// the person is never made as the App. None for a repository that is
    /// not `owner/name`.
    pub(crate) fn token_login(repo: &str) -> Option<Box<crate::login_token::Whose>> {
        let (owner, name) = repo.split_once('/')?;
        if owner.is_empty() || name.is_empty() {
            return None;
        }
        Some(Box::new(|login: &str, token: &str| {
            use tehas_adapter_api::site::AdapterSite;
            use tehas_ports as p;
            use tehas_ports::Site;

            let gone = || p::Outcome::Unavailable {
                why: p::Passing::Unreachable,
                sent: p::Sent::No,
            };
            let dir = tehas_adapter_api::operator::sock_dir(&tehas_core::features::env_lookup)
                .map_err(|_| gone())?;
            let keys = login_keys(
                &tehas_core::features::env_lookup,
                login.to_string(),
                token.to_string(),
                None,
            )
            .ok_or_else(gone)?;
            let site = AdapterSite::connect_lending(
                &dir,
                tehas_adapter_api::sockets::Socket::Console,
                Ok(None),
                keys,
            )
            .map_err(|_| gone())?;
            let mut identity = site.identity(
                &p::Actor::Person(p::PersonKey::new(login)),
                p::Caller::new("dev.token"),
            )?;
            identity.me()
        }))
    }

    /// The resolver of an upstream's name: the system's answers for a
    /// real run, and a law hands in its own, which sees no real DNS.
    type Resolve = std::sync::Arc<dyn Fn(&str) -> Vec<std::net::IpAddr> + Send + Sync>;

    /// The one settle of the login check: the lender its connect carries,
    /// lending the person's brought token alone and never a kept one.
    /// `resolve` is the answer of the upstream's name the laws hand in;
    /// the system's resolver answers for a real run. None when nothing
    /// stands to be dialed with the brought token.
    pub(crate) fn login_keys(
        lookup: &dyn Fn(&str) -> Option<String>,
        login: String,
        token: String,
        resolve: Option<Resolve>,
    ) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
        use tehas_adapter_api::site::Lender;
        use tehas_ports as p;

        /// The caller's desk of the one question: it lends no factory
        /// token, and the brought one for this login alone, which is
        /// what the handle opened as that person asks with.
        struct Brought {
            login: String,
            token: String,
        }

        impl Lender for Brought {
            fn lend(&self) -> Option<p::Token> {
                None
            }

            fn person(&self, key: &p::PersonKey) -> Option<p::PersonToken> {
                (key.as_str() == self.login).then(|| {
                    p::PersonToken::new(
                        p::Token::new(
                            p::Secret::new(self.token.clone()),
                            p::At::new(tehas_core::time::now() + 600),
                        ),
                        p::AccountId::new(self.login.clone()),
                    )
                })
            }
        }

        let person = Brought { login, token };
        // Behind an industry the host dials only the addresses it is
        // handed, so the stamp's lender rides with the brought token: its
        // scope and its resolved names go along, the person's own token
        // stays the only one this desk lends.
        if let Some(stamped) = tehas_adapter_api::stamp::Stamped::of(
            tehas_adapter_api::sockets::Socket::Console,
            lookup,
            resolve,
        ) {
            /// The desk of the login check behind an industry: token
            /// from the person's desk, scope and addresses from the
            /// stamp, each whole and neither replaced.
            struct Along {
                person: Brought,
                along: tehas_adapter_api::stamp::Stamped,
            }

            impl Lender for Along {
                fn lend(&self) -> Option<p::Token> {
                    None
                }

                fn person(&self, key: &p::PersonKey) -> Option<p::PersonToken> {
                    self.person.person(key)
                }

                fn scope(&self) -> Option<p::Scope> {
                    self.along.scope()
                }

                fn resolved(
                    &self,
                    within: Option<Duration>,
                ) -> Vec<(String, Vec<std::net::IpAddr>)> {
                    self.along.resolved(within)
                }
            }

            return Some(std::sync::Arc::new(Along {
                person,
                along: stamped,
            }) as std::sync::Arc<dyn Lender>);
        }
        // The plain shell's question: the instance's own file keeps the
        // direct path off a factory behind an industry, refusal said in
        // its own sentence naming what is missing.
        if let Err(why) = tehas_core::features::direct_allowed(lookup) {
            eprintln!("tehas: {why}, so the login check dials no host");
            return None;
        }
        // The addresses of the entry ride with the brought token and
        // never replace it: the person's own token is the only one this
        // desk lends.
        tehas_adapter_api::direct::lender(
            tehas_core::features::release_entry_hosts(),
            Some(std::sync::Arc::new(person)),
            &|why| eprintln!("tehas: {why}, so the login check dials no host"),
        )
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
    pub(crate) fn tickets(caller: &'static str) -> Result<Box<dyn TicketWrites>, String> {
        use tehas_ports::{Actor, Caller, Scope};
        let (home, pin) = home_pin();
        match operator_settle(home.as_deref(), pin) {
            // A site that serves no writes port is refused, not asked GitHub
            // another way.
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

    /// One operator's site for a whole run, settled at its first ask and
    /// kept: every handle the run opens and every word it asks rides the
    /// one host link that site holds, so the run holds one link at a time
    /// however many handles it takes. Dropped, the link goes with it. Each
    /// ask keeps its own words for a host where no site stands, as the
    /// makers above say them.
    pub(crate) struct OneSite {
        ask: Settle,
        settled: std::cell::OnceCell<Settled>,
    }

    impl Default for OneSite {
        fn default() -> OneSite {
            OneSite::asking(tehas_ops::operator::operator_site_in)
        }
    }

    impl OneSite {
        /// The run's site, settled by `ask`.
        pub(crate) fn asking(ask: Settle) -> OneSite {
            OneSite {
                ask,
                settled: std::cell::OnceCell::new(),
            }
        }

        /// The run's one site, settled at the first ask; `direct` is the
        /// refusal where none stands.
        fn site(&self, direct: &str) -> Result<&dyn tehas_ports::Site, String> {
            let settled = self.settled.get_or_init(|| {
                let (home, pin) = home_pin();
                settle(
                    &tehas_core::features::env_lookup,
                    home.as_deref(),
                    pin,
                    self.ask,
                )
            });
            match settled {
                Settled::Site(site) => Ok(site.as_ref()),
                Settled::Direct => Err(direct.to_string()),
                Settled::Refused(why) => Err(why.clone()),
            }
        }

        /// The site itself, for the pure answers a handle does not give,
        /// the pages among them.
        pub(crate) fn pages(&self) -> Result<&dyn tehas_ports::Site, String> {
            self.site("no site stands to answer the pages")
        }

        /// A tickets handle on the run's one site, asked as the factory
        /// by `caller`, as [`tickets_over`] asks it.
        pub(crate) fn tickets(
            &self,
            caller: &'static str,
        ) -> Result<Box<dyn tehas_ports::Tickets>, String> {
            use tehas_ports::{Actor, Caller, Scope};
            let refused = "no site serves the tickets port";
            self.site(refused)?
                .tickets(&Actor::Ours(Scope::Full), Caller::new(caller))
                .map(|h| h as Box<dyn tehas_ports::Tickets>)
                .map_err(|_| refused.to_string())
        }

        /// What makes the links on the run's one site: the code host's read
        /// handle, as the MCP server has it, so both give one link.
        pub(crate) fn cites(
            &self,
            caller: &'static str,
        ) -> Result<Box<dyn tehas_ports::Cites + '_>, String> {
            use tehas_ports::{Actor, Caller, Scope};
            let refused = "no site serves the code host port";
            self.site(refused)?
                .code_host(&Actor::Ours(Scope::Read), Caller::new(caller))
                .map(|h| h as Box<dyn tehas_ports::Cites>)
                .map_err(|_| refused.to_string())
        }

        /// The ticket write handle on the run's one site, asked as the
        /// factory by `caller`, as [`tickets`] asks it.
        pub(crate) fn ticket_writes(
            &self,
            caller: &'static str,
        ) -> Result<Box<dyn TicketWrites>, String> {
            use tehas_ports::{Actor, Caller, Scope};
            let refused = "no site serves the ticket writes port";
            self.site(refused)?
                .ticket_writes(&Actor::Ours(Scope::Full), Caller::new(caller))
                .map(|h| h as Box<dyn TicketWrites>)
                .map_err(|_| refused.to_string())
        }

        /// A mark as the run's one site spells it, for a command that
        /// writes its label itself: the tidy's search and edit. The
        /// operator's word where the instance has a site, and its refusal
        /// of the answer is a refusal of the write: the built-in adapter's
        /// own table left with that crate, so where no site stands no word
        /// is spelled and the write is refused.
        pub(crate) fn mark_name(&self, mark: &Mark) -> Result<String, String> {
            Ok(self
                .site("no site answers the mark's word")?
                .mark_name(mark))
        }
    }

    /// The pair a history listing reads on: the site and the tickets
    /// handle of its factory actor.
    type Listing = (
        std::boxed::Box<dyn tehas_ports::Site>,
        std::boxed::Box<dyn tehas_ports::Tickets + Send>,
    );

    /// The readings a history listing owes the site: the site itself, whose
    /// reading of a whole address names what a plan filed, and the
    /// factory's read handle of the tickets port on it, whose cites answer
    /// a change's own address. Where no site stands the answer is `Ok(None)`:
    /// the listing reads the store alone and prints what is stored, as its
    /// page promises no network. A standing site that serves no such port,
    /// and a host that answers nothing, come back as the refusal's line:
    /// the listing says it once on the error output, prints the store
    /// alone, and ends 0; GitHub is asked no other way.
    pub(crate) fn listing_reads() -> Result<Option<Listing>, String> {
        use tehas_ports::{Actor, Caller, Scope};
        let (home, pin) = home_pin();
        match operator_settle(home.as_deref(), pin) {
            Settled::Site(site) => site
                .tickets(&Actor::Ours(Scope::Full), Caller::new("history"))
                .map(|h| Some((site, h)))
                .map_err(|_| "no site serves the history's readings".to_string()),
            Settled::Direct => Ok(None),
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
        tehas_core::settings::repo()?;
        tickets_over("update carry").ok()
    }

    /// A tickets handle on the instance's repository from the operator's
    /// site, asked by `caller`. With no site standing no site serves the
    /// port and the handle is refused.
    pub(crate) fn tickets_over(
        caller: &'static str,
    ) -> Result<Box<dyn tehas_ports::Tickets>, String> {
        use tehas_ports::{Actor, Caller, Scope};
        let (home, pin) = home_pin();
        match operator_settle(home.as_deref(), pin) {
            // A standing site that serves no tickets port is refused here,
            // as the operator module's own reader refuses it.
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
    /// and `pin` the caller read, settled by `ask`: the retried build of the direct path left
    /// with the built-in code host crate, so where no site stands the port's
    /// own refusal answers and GitHub is asked no other way.
    pub(crate) fn tickets_read(
        lookup: &dyn Fn(&str) -> Option<String>,
        home: Option<&std::path::Path>,
        pin: Result<Option<tehas_ports::ProjectId>, String>,
        caller: &'static str,
        ask: Settle,
    ) -> Result<Box<dyn tehas_ports::Tickets>, String> {
        use tehas_ports::{Actor, Caller, Scope};
        match settle(lookup, home, pin, ask) {
            Settled::Site(site) => site
                .tickets(&Actor::Ours(Scope::Full), Caller::new(caller))
                .map(|h| h as Box<dyn tehas_ports::Tickets>)
                .map_err(|_| "no site serves the tickets port".to_string()),
            Settled::Direct => Err("no site serves the tickets port".to_string()),
            Settled::Refused(why) => Err(why),
        }
    }

    /// The operator's site, for what a hold comment asks: the comments of an
    /// issue and what an account may do on the project.
    pub(crate) fn hold_site() -> tehas_ports::Got<Box<dyn tehas_ports::Site>> {
        let (home, pin) = home_pin();
        let lookup = &tehas_core::features::env_lookup;
        let ask = tehas_ops::operator::operator_site_in;
        match settle(lookup, home.as_deref(), pin, ask) {
            Settled::Site(site) => Ok(site),
            _ => Err(tehas_ports::Outcome::Refused(
                tehas_ports::Refusal::Unsupported,
            )),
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

    /// The one settle the plan's writes follow: the branch of the start,
    /// held as one function a law can drive. The pair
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

    /// The adapter program of the release the command belongs to, else the
    /// installed one of the home, as DS4 3.2 has it. A checkout carries no
    /// component beside the program, and the feature's own words say which
    /// tree lacks it.
    fn child_program() -> Result<std::path::PathBuf, String> {
        let home = tehas_core::home::Home::from_env()
            .ok_or_else(|| "the release reads ask an installed host: no TEHAS_HOME".to_string())?;
        let program = home.root().join("libexec").join("tehas-adapter");
        tehas_ops::ids::release_program(home.root())
            .or_else(|| program.is_file().then_some(program))
            .ok_or_else(|| tehas_core::features::ADAPTER_LEFT_OUT.to_string())
    }

    /// The children this run has started: each lives as long as the
    /// process, since dropping one ends the child and takes its directory
    /// with it (DS4 3.2). A command is short-lived and asks at most two
    /// projects, so the run's holds stay two.
    static CHILD_HOLD: std::sync::OnceLock<std::sync::Mutex<Vec<tehas_adapter_api::child::Child>>> =
        std::sync::OnceLock::new();

    /// The release-token roads this run has chosen, one entry per project
    /// asked: Some when the read of that project rides the App's own
    /// token, None when it goes out as nobody. The entry is made the
    /// first time a read names the project, so the child of a road stands
    /// with its lender and every later handle of the run opens on the one
    /// answer (tehas-app/tehas-factory#5622).
    type ReleaseRoads = std::sync::Mutex<std::collections::HashMap<String, Road>>;

    /// The road of one release project: the App's lender, none where the
    /// read goes out as nobody, or the cause a failed ask of the token
    /// ended the read with (tehas-app/tehas-factory#5622).
    pub(crate) type Road =
        Result<Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>>, String>;
    static RELEASE_ROADS: std::sync::OnceLock<ReleaseRoads> = std::sync::OnceLock::new();

    fn release_roads() -> &'static ReleaseRoads {
        RELEASE_ROADS.get_or_init(Default::default)
    }

    /// Whether the release read of `repo` rides the App's token, and the
    /// lender that carries it: asked of `first` only when the instance
    /// names `repo` itself in `named` (TEHAS_RELEASE_REPO), `named` reads
    /// as a repository and is not the built-in one, and no industry is
    /// named in `upstream` (its gateway mints its own repository alone, so
    /// a token for another has no route there). `first` answers the token
    /// command's first ask: a lender with a token, none where the App is
    /// not installed on the repository, or the cause of any other failure,
    /// which ends the read (tehas-app/tehas-factory#5622). Ok(None) says
    /// the read goes out as nobody, as today: the built-in repository is
    /// public and never gets a token.
    fn release_road(
        repo: &str,
        named: Option<String>,
        upstream: bool,
        first: &dyn Fn() -> Road,
    ) -> Road {
        let Some(setting) = named.map(|n| n.trim().to_string()) else {
            return Ok(None);
        };
        if setting.is_empty() || !tehas_core::release::repo_ok(&setting) {
            return Ok(None);
        }
        if !setting.eq_ignore_ascii_case(repo) {
            return Ok(None);
        }
        if setting.eq_ignore_ascii_case(tehas_core::release::pinned_repo()) {
            return Ok(None);
        }
        if upstream {
            return Ok(None);
        }
        first()
    }

    /// The key of the road of `repo`: the project with the two settings the
    /// ask reads, so a second scenario in one process that names another
    /// repository or an industry asks afresh instead of riding the first
    /// answer.
    fn road_key(repo: &str) -> String {
        let named = tehas_core::features::env_lookup("TEHAS_RELEASE_REPO");
        let upstream = tehas_ops::github::names_upstream();
        format!(
            "{repo}\u{1}{}\u{1}{upstream}",
            named.as_deref().unwrap_or("")
        )
    }

    /// The road of `repo` for this run: asked once, kept, and read by the
    /// starter and every open alike under the same `road_key`.
    /// A failed ask says its cause once, as a warning, when it is had.
    fn release_road_of(repo: &str) -> Road {
        let mut roads = release_roads()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let key = road_key(repo);
        if let Some(seen) = roads.get(&key) {
            return seen.clone();
        }
        let road = release_road(
            repo,
            tehas_core::features::env_lookup("TEHAS_RELEASE_REPO"),
            tehas_ops::github::names_upstream(),
            &|| {
                tehas_ops::github::release_ask_lender(&tehas_core::features::env_lookup)
                    .map_or(Ok(None), |lender| lender.first())
            },
        );
        if let Err(why) = &road {
            eprintln!(
                "tehas: warning: the app's token for the releases of {repo} could not be had, so they are read as nobody: {why}"
            );
        }
        roads.insert(key, road.clone());
        road
    }

    /// Whether the factory's release read stands on `road`: only where the
    /// App's lender has a token. With no road the release project is none
    /// of the instance's projects with an App on it, or an industry is
    /// named, whose gateway mints its own repository alone; with a failed
    /// one the token could not be had for another cause than the App's
    /// absence, said as a warning when it was had. Either way the child has
    /// no token to lend, and "no token to lend, nothing sent" sends the
    /// caller to its one try as nobody. A token that was had and that
    /// GitHub refuses answers on the read itself, and ends it (#5622).
    pub(crate) fn factory_road(road: &Road) -> Result<(), tehas_ports::Outcome> {
        match road {
            Ok(Some(_)) => Ok(()),
            Ok(None) | Err(_) => Err(child_down()),
        }
    }

    /// The starter of the run: the two calls the child host gives beside
    /// the site — start the program on the named socket for the one
    /// project, as `as_user` when the caller is root, and hand the site
    /// over the child's directory with no pin (the release project is none
    /// of the instance's records), the entry's lender (it names the
    /// entry's hosts, 10.3, and lends a token only on the road the
    /// instance's release repository rode: other reads go out as nobody)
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
        let child = tehas_adapter_api::child::Child::start(
            program,
            socket,
            project,
            as_user,
            tehas_core::read_folder::sum_of,
        )
        .map_err(|down| down.why)?;
        // The road was chosen by the read that stands this child: its
        // lender, when the App's token rides this project's reads
        // (#5622), and none where they go out as nobody. The read asked
        // under this very key, so the answer is there to be had.
        let road = release_roads()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&road_key(project.as_str()))
            .cloned()
            .and_then(Result::ok)
            .flatten();
        let keys = tehas_adapter_api::direct::lender(
            tehas_core::features::release_entry_hosts(),
            road,
            &|why| eprintln!("tehas: {why}, so the release read dials no host"),
        );
        let site = child.site(Ok(None), keys, None).map_err(|down| down.why)?;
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
    /// of DS4 over the closed set, the second site instance beside the
    /// operator's. Asked as nobody, or as the factory's account when the
    /// release road stands (the instance names `repo` of its own, no
    /// industry is named, and the App is installed on it): the child then
    /// lends the App's own token, and the host sends it on the API's own
    /// host alone (tehas-app/tehas-factory#5622). `starter`, `children`
    /// and `program` are the run's own for the makers below; a law hands
    /// its own, as the plan's laws drive their settle.
    fn release_host(
        starter: &ChildStarter,
        children: &Children,
        program: &std::path::Path,
        by: &tehas_ports::Actor,
        repo: &str,
        caller: &'static str,
    ) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
        use tehas_ports::{Actor, Caller, Outcome, Refusal, RepoName, Site};
        // The read that names this project chooses its road first, so the
        // child it stands carries the App's lender when the road holds.
        let road = release_road_of(repo);
        if *by != Actor::Anonymous {
            factory_road(&road)?;
        }
        // Where the road holds, the read goes out as the factory's
        // account and the child lends the App's token for `repo` alone.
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
        site.code_host(by, Caller::new(caller))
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
    ) -> Result<Vec<u8>, NoAsset> {
        let failed = |o: tehas_ports::Outcome| NoAsset::Failed(o.line().to_string());
        let mut host = release_host(
            starter,
            children,
            program,
            &tehas_ports::Actor::Anonymous,
            repo,
            "vetted",
        )
        .map_err(failed)?;
        let release = host
            .latest_release()
            .map_err(failed)?
            .ok_or_else(|| NoAsset::Failed("the repository has no release".to_string()))?;
        let file = tehas_ports::FileName::new(name)
            .map_err(|_| NoAsset::Failed("not a file name".to_string()))?;
        // A list is a few kilobytes and its bundle the size of a certificate
        // chain: one megabyte is far above both, and far below anything that
        // is no list.
        let mut bytes: Vec<u8> = Vec::new();
        host.download(&release.tag, &file, 1 << 20, &mut bytes)
            .map_err(|o| match o {
                tehas_ports::Outcome::NotFound => NoAsset::NotThere,
                o => failed(o),
            })?;
        Ok(bytes)
    }

    /// The vetted asset of the run's own child host.
    pub(crate) fn vetted_asset(repo: &str, name: &str) -> Result<Vec<u8>, NoAsset> {
        match child_program() {
            Ok(program) => vetted_asset_on(&start_child, children(), &program, repo, name),
            Err(why) => Err(NoAsset::Failed(why)),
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
            fn read_names(&self, text: &str) -> tehas_ports::Got<Vec<tehas_ports::Named>> {
                self.inner.read_names(text)
            }
            fn read_page(
                &self,
                page: &tehas_ports::SitePage,
            ) -> tehas_ports::Got<Option<tehas_ports::WebLink>> {
                self.inner.read_page(page)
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

        /// The road's yes and no, at the one pure decision: the App's token
        /// rides the release read only where the instance names that
        /// repository itself, no industry stands, and the lender has a
        /// token to lend; everywhere else the read goes out as nobody,
        /// and the built-in repository gets no token on any road (#5622).
        #[test]
        fn the_road_stands_only_where_the_instance_names_its_own_repository() {
            use tehas_adapter_api::site::Lender;
            struct Lends(bool);
            impl Lender for Lends {
                fn lend(&self) -> Option<tehas_ports::Token> {
                    self.0.then(|| {
                        tehas_ports::Token::new(
                            tehas_ports::Secret::new("t".to_string()),
                            tehas_ports::At::new(1),
                        )
                    })
                }
            }
            type Boxed = std::sync::Arc<dyn Lender>;
            let named = |s: &str| Some(s.to_string());
            let yes = || Ok(Some(std::sync::Arc::new(Lends(true)) as Boxed));
            let stands = |road: super::Road| matches!(road, Ok(Some(_)));
            let nobody = |road: super::Road| matches!(road, Ok(None));
            assert!(stands(super::release_road(
                "acme/widget",
                named("acme/widget"),
                false,
                &yes
            )));
            assert!(
                nobody(super::release_road("acme/widget", None, false, &yes)),
                "nothing named"
            );
            assert!(
                nobody(super::release_road("acme/widget", named(""), false, &yes)),
                "an empty line"
            );
            assert!(
                nobody(super::release_road(
                    "acme/widget",
                    named("not a repo"),
                    false,
                    &yes
                )),
                "a name that is not owner/name"
            );
            assert!(
                nobody(super::release_road(
                    "acme/widget",
                    named("acme/other"),
                    false,
                    &yes
                )),
                "another repository than the one read"
            );
            let pinned = tehas_core::release::pinned_repo();
            assert!(
                nobody(super::release_road(pinned, named(pinned), false, &yes)),
                "the built-in repository gets no token"
            );
            assert!(
                nobody(super::release_road(
                    "acme/widget",
                    named("acme/widget"),
                    true,
                    &yes
                )),
                "behind an industry the gateway mints its own repository alone"
            );
            // The token command's first answer is the road: the App not
            // installed sends the read out as nobody, and any other cause
            // ends it with that cause, never a try as nobody (#5622).
            let asked = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let witness = asked.clone();
            let none = || {
                witness.store(true, std::sync::atomic::Ordering::Relaxed);
                Ok(None)
            };
            assert!(
                nobody(super::release_road(
                    "acme/widget",
                    named("acme/widget"),
                    false,
                    &none
                )),
                "the App not installed stood a road"
            );
            assert!(
                asked.load(std::sync::atomic::Ordering::Relaxed),
                "the lender was never asked"
            );
            let failed = || Err("GitHub could not be reached".to_string());
            assert_eq!(
                super::release_road("acme/widget", named("acme/widget"), false, &failed)
                    .map(|_| ())
                    .unwrap_err(),
                "GitHub could not be reached"
            );
        }

        /// The factory's release read on each road (#5622): it stands only
        /// where the lender has a token. With no road, and with a token
        /// that could not be had for another cause than the App's absence,
        /// it answers "nothing sent", which sends the update's read and
        /// the status platform read to their one try as nobody.
        #[test]
        fn a_token_that_could_not_be_had_sends_the_read_to_nobody_once() {
            use tehas_adapter_api::site::Lender;
            use tehas_ops::update::release::anonymous_instead;
            struct Lends;
            impl Lender for Lends {
                fn lend(&self) -> Option<tehas_ports::Token> {
                    None
                }
            }
            let lent: super::Road = Ok(Some(std::sync::Arc::new(Lends)));
            assert_eq!(super::factory_road(&lent), Ok(()));
            for road in [Ok(None), Err("GitHub could not be reached".to_string())] {
                let Err(o) = super::factory_road(&road) else {
                    panic!("the factory's read stood with no token to lend");
                };
                assert_eq!(o, super::child_down());
                assert!(anonymous_instead(&o), "{o:?} ends the read");
            }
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
            // A file the release does not have is told apart from a read
            // that failed: the update asks on only after the first.
            let absent = super::vetted_asset_on(
                &starter,
                &children,
                &program(),
                signer.as_str(),
                "tehas-other.json",
            );
            assert_eq!(absent, Err(super::NoAsset::NotThere));
            let refused = super::vetted_asset_on(
                &starter,
                &children,
                &program(),
                "someone/else",
                "tehas-vetted.json",
            );
            assert!(
                matches!(refused, Err(super::NoAsset::Failed(_))),
                "a stranger served the list"
            );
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
    mask::mask_stream(&mut io::stdin().lock(), &mut io::stdout().lock())
}

fn main() -> ExitCode {
    if let Some(rc) = tehas_core::plugin::apart::asked() {
        return ExitCode::from(rc);
    }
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
                // The words, the reads and the writes of the tidy share one
                // site, and so one host link.
                let site = wiring::OneSite::default();
                return ExitCode::from(tidy::main(
                    &given[1..],
                    &|| site.tickets("tidy"),
                    &|| site.ticket_writes("tidy"),
                    &|mark| site.mark_name(mark),
                ));
            }
            Some("plan") => return ExitCode::from(plan::main(&given[1..])),
            Some("tehas") => return ExitCode::from(commands::tehas(&given[1..])),
            Some("tehasbot") => return ExitCode::from(commands::tehasbot(&given[1..])),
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
    if let Some(parent) = args.parent {
        tehas_cycle::renew::stop_when_orphaned(parent, Arc::clone(&stop));
    }
    match run(&args, &stop) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            complain(&format!("console: {}: {e}", args.out));
            ExitCode::FAILURE
        }
    }
}
