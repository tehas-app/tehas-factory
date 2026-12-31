//! `tehas-cycle work`: tehas work, one pi-rukas /work cycle run headless in the
//! sandbox image, to its end.
//!
//! The container's command is pi-rukas's one-shot runner, `pi-rukas-headless
//! work-lean <issue> --timeout <minutes> --json --base <branch>`, the verb of the one driver.
//! It writes one JSON result to its
//! standard output and NDJSON progress to its error stream, and exits with a
//! status of its own. Nothing is read from the cycle's tree: the outcome is the
//! result, which this command writes to state/cycles/<issue>.result.json.
//!
//! Before anything is moved or fetched, the image is asked what it supports
//! (`pi-rukas-headless --capabilities`). The cycle starts only when the image
//! speaks the contract versions read here (exit codes 2 or 3, result schema 5, stable
//! NDJSON 1), takes the flags passed, lists every PI_ENSEMBLE_* variable the
//! container is given as an input a host may set, and has the features this
//! command relies on: the flags are the work-lean verb's, the features
//! leanHandoffHost and leanDeadline, workLeanResultSchema is 5 and pi-rukas is
//! at rukas::LEAN_FLOOR or later; an image without them leaves
//! state/cycles/<issue>.lean-refused, as there is no other driver.
//! A restart passes no --restart: work-lean takes none, and every cycle is
//! a fresh clone with no lean state to discard.
//! A refresh, a start whose approval record has how "refresh", passes
//! --continue-pr (pi-rukas#1468): the cycle checks out the issue's open pull
//! request, merges the branch into it and pushes to the same branch. An image
//! that does not take the flag refuses the refresh with 78, before anything is
//! moved; no other start passes it.
//! Anything else is exit 78. So is an entry of TEHAS_RUKAS_WORKAROUNDS whose
//! release the image's pi-rukas has reached: the workaround has expired.
//!
//! Five PI_ENSEMBLE_* values are this command's, whatever the instance says:
//!   PI_ENSEMBLE_HANDOFF_CHANNEL=host  pi-rukas posts no handoff comment and
//!                       applies no label; tehasbot cycle posts the one comment
//!                       from the result's handoff and labels the issue.
//!   PI_ENSEMBLE_HANDOFF_TIMEOUT_MS  the handoff allowance, 480000 (8 minutes,
//!                       pi-rukas's own default): the time the cycle's handoff
//!                       may take. The deadline below is the limit less this,
//!                       so the handoff never lands on the container's stop.
//!   PI_ENSEMBLE_CYCLE_DEADLINE   the time after which the cycle starts no new
//!                       step and parks with cap "deadline", in milliseconds
//!                       since the epoch: the start, plus TEHAS_WORK_TIMEOUT,
//!                       less the handoff allowance: the runner bounds every
//!                       step by the deadline. None when that leaves no time.
//!                       PI_ENSEMBLE_CYCLE_BUDGET_MS is not passed.
//!   PI_ENSEMBLE_VERIFY_CONCURRENCY  runs of the gate at once, from the
//!                       container's share of the CPUs and memory ceiling
//!                       (tehas-cycle sandbox verify).
//!   PI_ENSEMBLE_SPAWN_TIMEOUT_MS  one child's bound in ms from
//!                       TEHAS_CHILD_TIMEOUT: pi-rukas's backstop for a child
//!                       nothing else ended.
//!
//! Usage: tehas work <issue-number> [--restart] [--driver lean|classic]
//!
//! ```text
//! Exit status: the runner's own when it ran and wrote its result:
//!               0 merged, 10 handoff, 11 handoff for clarification,
//!              20 aborted, 21 interrupted, 30 crash or its own time limit,
//!              40 refused to start.
//!              2 the cycle was stopped here as stalled or at the time limit
//!                (status "timeout", state/cycles/<issue>.timed),
//!                or the runner ended without a result.
//!              A stall file holds the seconds and, on a second line, the step
//!              in flight as the runner's progress last said it, or "-".
//!              A runner that stopped itself at the time limit, its result
//!              naming no cap and no end, keeps its own exit status; its status
//!              is "timeout" and it leaves state/cycles/<issue>.timed too.
//!              That file holds the limit in seconds, who stopped the cycle
//!              (tehas or runner) and the step it was in.
//!              3 the sandbox cannot push to the repository; no cycle was started.
//!              4 no cycle was started. Where the dispatcher recorded its
//!                approval: the issue's text is not the text it approved, the
//!                approval could not be read, or the issue could not be read for
//!                its text. Under tehasbot cycle (TEHAS_CYCLE_ATTEMPT set): no
//!                approval of that start is on record and it was no start by
//!                hand, the state store could not be read, or the image the
//!                container starts from could not be put on the cycle's
//!                record. Where the instance gives a cycle the issue's
//!                images: one could not be fetched, the issue could not
//!                be read for them, or a file is not the one first fetched for
//!                that approval. Where an issue links a plugin's filed files:
//!                they are not the ones their record pins, which leaves
//!                state/cycles/<issue>.plugin-files-changed. In every case the
//!                issue is told which, with no host path in what it is told.
//!              5 a cycle for this issue is running already; nothing was
//!                touched.
//!
//!              It leaves state/cycles/<issue>.runner_exit beside the result:
//!              the runner's own exit status, whatever this command exits with.
//!              tehasbot cycle names that in its comment, not this status. A
//!              container it saw killed leaves state/cycles/<issue>.status with
//!              the word `killed`, which is the only account of the end when the
//!              runner wrote no result at all. A container it watched to its end
//!              that wrote no byte of its result and no line of its stream leaves
//!              state/cycles/<issue>.nostart with the container's own exit
//!              status: one line, plain digits, 1 to 999, no sign and no leading
//!              zero. tehasbot cycle makes that as tehas's own cap
//!              `runner-never-started`. One this command stopped, killed outright
//!              with no result, or ended at the time limit leaves no such note.
//!
//!             64 no bot token or no git identity, or --driver names neither
//!                lean nor classic; no cycle was started.
//!             78 the instance settings are invalid, the state store is not
//!                installed, tehas.slice is not usable on this host, the
//!                approval names the old driver or a driver this tehas does
//!                not know, the driver
//!                is lean (by hand or by the approval) and the lean feature is
//!                not on, the image
//!                does not support what the cycle is given (on driver lean
//!                state/cycles/<issue>.lean-refused says so), the image gave
//!                no capabilities answer, the workspaces' directory was not
//!                made by tehas or the cycle's scratch could not be made
//!                (these four say why in
//!                state/cycles/<issue>.refused), the product's install failed
//!                (said there too), or the product names no gate
//!                in .pi/verify-cmd and holds neither package.json nor Cargo.toml
//!                at the commit the cycle's clone was made at; no cycle was
//!                started, nothing was pushed, and the workspace made for the
//!                cycle is left where it is.
//!            137 the container was killed while the cycle was running: out of
//!                memory, or stopped from outside. Not by this command's own
//!                stop, and not once the runner wrote its result.
//! ```
//!
//! Instance settings (lib/config.sh; defaults in brackets):
//!   TEHAS_WORK_REPO     the product checkout a cycle is cloned from
//!                       [$TEHAS_HOME/repos/<name>]
//!   TEHAS_WORK_TIMEOUT  seconds a cycle may take [21600]. The runner is given
//!                       them in whole minutes, at least 1, and stops itself;
//!                       this command stops the container TEHAS_WORK_GRACE
//!                       seconds later if it has not.
//!   TEHAS_WORK_STALL    seconds with no line added to any of the cycle's logs
//!                       before it is stopped as stalled [3600]
//!   TEHAS_CHILD_TIMEOUT seconds one child may take, as
//!                       PI_ENSEMBLE_SPAWN_TIMEOUT_MS [7200]
//!   TEHAS_CYCLE_RESERVE the container's memory floor [2g]
//!   TEHAS_SCRATCH_MAX   what the cycle's scratch may hold [20g]
//!   TEHAS_CYCLE_STOP_FREE  free disk of the scratch below which the cycle with
//!                       the largest scratch stops [5g] (src/scratch.rs)
//!   TEHAS_RUKAS_WORKAROUNDS  settings that work around a pi-rukas defect, as
//!                       NAME@VERSION: VERSION is the release that fixes it []
//!   TEHAS_WORK_IMAGES   1 gives the cycle the images its issue links [0]
//! From the environment, for tests: TEHAS_PREFLIGHT_WAIT (seconds the push check
//! may take [300]), TEHAS_WORK_GRACE (seconds past the time limit [300]),
//! TEHAS_STOP_WAIT (seconds a docker stop may take before the container is
//! killed [60]), TEHAS_CONSOLE_WAIT (seconds the console may take to stop before
//! it is killed [30]) and TEHAS_TEXT_WAIT (seconds the
//! read of the issue's text may take, and every comment that names why a start
//! stopped [60]).
//!
//! TEHAS_WORK_TIMEOUT bounds the watch loop. Every call to Docker or git
//! outside it is bounded too: a dockerd that stops answering, or a network
//! that swallows the push check, must not hold the issue's lock and its slot
//! for ever.
//!
//! What the container is given is deliberate and pinned by tests/work_container.rs:
//! the bot token (pi-rukas pushes and opens the pull request from inside), the
//! PI_ENSEMBLE_* settings, the bot's git identity, the cycle's workspace, and a
//! directory of its own for what it writes: its copy of the code index, its
//! memory and Pi's sessions. Nothing it writes there is what a later cycle of
//! another issue reads. Not the Docker socket, SSH keys or ~/.config/tehas.
//! The token reads issues only: the container's issue writes go to this
//! command through the relay directory in its state, `relay`, mounted
//! read-write at /run/tehas/relay, which src/relay.rs serves while the
//! container runs. A request still there when the container ends is answered
//! with 1.
//!
//! With TEHAS_WORK_IMAGES=1 it is given two things more: the issue's images,
//! read-only, and PI_ENSEMBLE_EXTRA_IMAGE_DIRS, their path inside the container.
//! The images are fetched here, before anything starts:
//!   which     Links to GitHub's own attachment storage in the issue's text,
//!             not its comments. Only when an allowed
//!             account approved the start, or the issue was opened by an owner,
//!             member or collaborator. Where the dispatcher recorded its
//!             approval on the state store, the links are the approval's and
//!             the approver its own; a body whose hash is not the approval's
//!             stops the start. By hand, without one, the links are the body's
//!             and the approver is who applied the last tehas:ready.
//!   types     png, jpg, webp and gif, told by the file's first bytes. Not svg:
//!             it is text and can carry instructions.
//!   how much  At most 8 images and 10 megabytes together.
//!
//! They go to $TEHAS_HOME/work/<name>-<issue>.images, beside the workspace and
//! not in it, so a patch cannot commit them, under names made here, with a
//! manifest.json that lists each file, the link it came from, its type, size
//! and sha256, the approval, and what was left out and why. The directory is
//! remade for every cycle. The manifest is kept as
//! state/cycles/<issue>.manifest.json, with comments.json beside it as
//! <issue>.comments.json when the cycle has it, and a later fetch of the same
//! approval whose link gives other bytes stops the start. An image that is left
//! out is said in a comment on the issue, and each one given with its sha256.
//! That comment says whether the cycle was shown them, which is what the sandbox
//! image's own label answers: only when it says its pi-rukas reads the manifest
//! does tehas say a cycle was given images. An image that could not be fetched
//! stops the start: a cycle that works without a picture the issue relies on
//! builds the wrong thing. In a private repository, which the code host's
//! facts name, the code host gives the factory no file of an issue, so there
//! such a link is left out with that reason and the cycle starts.
//!
//! Every manifest entry has the source "body": an issue's images come from its
//! text alone. By hand there is no record, and the body is read the same way.
//!
//! A record whose retry_context holds anything gives the cycle comments: the
//! comments a comments retry recorded at its tick (the issue's and its pull
//! requests', by allowed accounts that may write) or a refresh's task.
//! console/attach writes them to comments.json in the same directory, in the
//! format of trail-openers/pi-rukas#2020, and names it under "comments" in the
//! manifest:
//! each item cut at 4000 characters, the blob at 64 KB with the oldest dropped
//! and counted. With TEHAS_WORK_IMAGES=0 the directory is still mounted and named in PI_ENSEMBLE_EXTRA_IMAGE_DIRS, and
//! holds the manifest and comments.json alone. A blob that cannot be written
//! starts no cycle.
//!
//! The image's word on comments goes to state/cycles/<issue>.comments:
//! `native` when its runner lists issueComments, `polyfill` when its
//! tehas.rukas.polyfills label carries issue-comments@<version>, else `off`. A
//! park offers "Retry with the issue and all its comments" only with the first
//! two. A comments retry on the polyfill alone runs with
//! PI_ENSEMBLE_REPEAT_PARK=0 where the image takes it: the polyfill's comments
//! do not reach the repeat-park guard.
//!
//! With no images and no comments a cycle is given nothing: no
//! directory is mounted and no PI_ENSEMBLE_EXTRA_IMAGE_DIRS is passed on,
//! whatever the instance file says. The issue is still read once, for its text, and held to the
//! dispatcher's record (exit 4). That one read is the one the images are
//! fetched from too, so a start asks GitHub for the issue once
//! whatever it is given. By hand, where this host holds no record, the run is
//! its own approval and GitHub is asked for nothing.
//! When the dispatcher's approval record lists attachment links, the gap is said
//! rather than left for an agent to find from a file that is not there: one line
//! naming how many links and which approval it read, on this command's error
//! stream and in $log.err, and
//! a manifest kept as state/cycles/<issue>.manifest.json. What the line and the
//! manifest say, and why, is console/attach's (src/gives.rs, left_out).
//!
//! A cycle that ended at a cap, or was aborted, with nothing in $log.err gets that
//! account there: the cap with the reason the progress read for it, or the abort
//! that ended the cycle with no cap, the lines of the cycle's own stream that carry
//! the driver's own warning, kill, failure or cancellation, and the name of the
//! file that holds them all. Never a claim that the record says nothing more
//! without looking at the stream first.
//!
//! tehas work also bounds one child of a cycle, from TEHAS_CHILD_TIMEOUT, so a
//! fixer still making progress is not stopped at pi-rukas's own default with
//! hours of the cycle's budget left.
//!
//! The container runs in tehas.slice, as every sandbox container does, with the
//! limits tehas-cycle sandbox makes: a memory ceiling of 1/TEHAS_SLICE_CONTAINERS of the
//! slice, no swap, the reserve as its floor, a CPU quota of the host less one CPU,
//! a pids limit that follows its share of that and a CPU weight.
//! It has an init (--init): Pi collects only its own children, and a process
//! that outlives its parent would count against the pids limit until the
//! container ends. A pass of the shell tests leaves several hundred.
//! Without a usable slice nothing is cloned and nothing starts. The check that
//! the sandbox can push is a container of a few seconds and is not in the slice.
//!
//! Which approval is this start's: under tehasbot cycle, TEHAS_CYCLE_ATTEMPT
//! names the attempt the state store gave the start, and only the approval that
//! attempt used counts (the store's approval-view). A start the store
//! has on record as one by hand is a run by hand. Anything else stops the start
//! with exit 4: a store that cannot be read is never taken for a run by hand.
//! Run on its own (tehas work by hand), the approval of the issue's latest start
//! counts, and none is a run by hand.
//!
//! As the container starts, the image's id and the pi-rukas commit of its label
//! tehas.rukas go on the cycle's record on the state store (cycle-image), for
//! the cycle's report. So do the PI_ENSEMBLE_* values the container is given,
//! the TEHAS_* settings that shape a cycle and how many cycles hold their lock,
//! this one with them (console/cycle/src/ran_with.rs). Only under tehasbot cycle: a run on its
//! own has no attempt to put them on.
//!
//! What the steps before the container work out for each other is in
//! state/cycles/<issue>.prepared, under the lock. It goes before the container
//! starts.
//!
//! Docker writes the container's id to state/cycles/<issue>.cid, which is how
//! the dispatcher tells this cycle's container from the others in the slice.
//! The file is removed at the end. This command counts the processes the kernel
//! killed for memory in the container from its cgroup while it runs, and from
//! the kernel log when it has ended. A count above 0 is printed and left in
//! state/cycles/<issue>.oom for tehasbot cycle. The starts of a process that the
//! pids limit refused are counted the same way, into state/cycles/<issue>.forks.
//!
//! It holds the issue's lock, state/cycles/<issue>.lock, for as long as it
//! runs, so a run by hand and the unit's cycle never share a workspace.
//! `console run` loads the settings and execs `tehas-cycle work`, which takes
//! the lock and hands it down (src/lock.rs); under tehasbot cycle the lock
//! comes down from the cycle already held. Every program this starts, the
//! docker client among them, inherits it, so a cycle killed outright keeps its
//! place until they are gone too. The docker client ends with its container,
//! and the token renewer and the console within a second or two of this process.
//!
//! A TERM, INT or HUP before the container starts ends the start after the
//! command it is in, with 143 and no container. Once the container runs, the
//! watch stops it and the cycle ends interrupted.
//!
//! The workspace is $TEHAS_HOME/work/<name>-<issue>, a fresh clone made here for
//! every cycle under <name>-<issue>.starting.<time> and brought to that name right
//! before its container runs. What the last cycle of the issue left there is set aside
//! then as <name>-<issue>.before-retry.<time>; the poll's sweep removes it by its age,
//! and nothing else does. Every cycle has its workspace at the
//! same path inside its container, $TEHAS_HOME/work/<name>: the code index is kept
//! under that path, so one index serves all cycles. The container never sees the
//! product checkout: an agent can write anything into the tree it works in, hooks
//! and git configuration included, and the host runs git in the product checkout.
//! So the host runs git only in a tree no container has touched, and reads nothing
//! from the workspace afterwards.
//!
//! Beside the workspace is <name>-<issue>.state, the cycle's own: cache holds its
//! copy of the code index $TEHAS_HOME/state/index, memory its own store of what
//! its agents learned, sessions Pi's session files. It is made fresh for every
//! cycle and removed with the workspace by tehasbot cycle. The cycle's agents
//! index nothing of another cycle's and their caches start cold.
//!
//! The agents' transcripts go to ~/.pi/agent/ensemble-runs/issue-<issue>, so a
//! cycle sees its own and the console shows no other cycle's agents.
//!
//! A cycle that writes nothing is stopped before its time limit. While the
//! runner's progress, its error stream and the agents' transcripts all stay as
//! they are for TEHAS_WORK_STALL seconds, the cycle is taken as stalled: a step
//! that hangs on a child process, or a gate that never returns, does not hold a
//! slot for hours. The status is then "stalled", and state/cycles/<issue>.stalled
//! holds the seconds and the step in flight for tehasbot cycle, as .timed does.
//! The limit is longer than one run of the product's gate may take, which can
//! print nothing.
//!
//! The console and the dashboard's line are fed from the stable kinds of the
//! runner's NDJSON only. At the end, the per-role usage and why the cycle
//! stopped at its cap go to state/cycles/<issue>.progress.json for the report
//! (console/cycle/src/progress.rs). They come from the issue's entry of the schema 5
//! result, which every image tehas starts a cycle on is checked for before the
//! cycle starts. A runner that wrote no result leaves the usage of the stable
//! dispatch-completed lines and a reason read from lines the runner marks
//! unstable, which may be empty.

use crate::container_gh;
use crate::forge;
use crate::gives::{self, Gap, NoAnswer};
use crate::merge_hold;
use crate::merges;
use crate::prepare::{self, Stop, STOPPED};
use crate::relay;
use crate::renew;
use crate::start;
use crate::watch;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;
use tehas_core::cycle_notes::Note;
use tehas_core::driver::Driver;
use tehas_core::exit::work::NOT_STARTED;
use tehas_core::home::{Home, State};
use tehas_core::sandbox::{Kind, Misshaped};
use tehas_core::text::disarm;
use tehas_core::{self, sandbox, slice, time};

/// What tehas work gives this.
pub struct Given {
    pub issue: u64,
    pub restart: bool,
    /// The driver a person asked for with --driver, if any.
    pub driver: Option<Driver>,
    /// The console beside the script, which the watch runs.
    pub console: String,
    /// The blueprints write handle of a repository the relay's writes go
    /// through, over the gh runner given.
    pub writes: relay::WritesOf,
    /// The handles the start reads its issue through.
    pub handles: crate::apply::HandlesOf,
    /// The operator's site, asked anew right before a merge of the cycle.
    pub site: merge_hold::SiteOf,
    /// The operator's adapter serves the ports (src/main.rs).
    pub served: bool,
}

impl Given {
    /// The handles the no cycle comment is a note through, where the adapter serves them.
    pub fn notes(&self) -> Option<crate::apply::HandlesOf> {
        self.served.then_some(self.handles)
    }
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

/// What a start does with a caps wait it cannot read: refuse with 78,
/// naming the setting and the shape. The value itself belongs to the core.
fn caps_wait_or_refuse() -> Result<u64, i32> {
    sandbox::caps_wait().map_err(|shape| {
        eprintln!("tehas work: TEHAS_CAPS_WAIT must be {shape}, not starting a cycle");
        78
    })
}

/// A wait a test may set, one to four digits and not 0, else the default.
fn short_wait(name: &str, default: u64) -> u64 {
    let v = env(name);
    let shaped =
        (1..=4).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit()) && !v.starts_with('0');
    if shaped {
        v.parse().unwrap_or(default)
    } else {
        default
    }
}

/// What the start leaves until the watch: the approval, the issue's answer and
/// the plan of the steps. They go however the start ends.
struct Leftovers(Vec<PathBuf>);

impl Drop for Leftovers {
    fn drop(&mut self) {
        for f in &self.0 {
            let _ = fs::remove_file(f);
        }
    }
}

/// The state store is installed: the program and its database.
pub fn store_ready(home: &Path) -> bool {
    let bin = home.join("libexec/store");
    let db = Home::new(home).state(State::StoreDb);
    !home.as_os_str().is_empty()
        && tehas_core::file::runnable(Path::new(&*bin.to_string_lossy()))
        && fs::symlink_metadata(&db).is_ok_and(|m| m.is_file())
}

/// The product checkout is there and is TEHAS_REPO's. Docker would make a
/// missing mount source as a root-owned directory. tehas_core::settings holds
/// the rule, with the same line lib/config.sh gives.
fn checkout_ok() -> bool {
    match tehas_core::settings::checkout() {
        Ok(()) => true,
        Err(line) => {
            eprintln!("{line}");
            false
        }
    }
}

/// The branch cycles start from: TEHAS_BRANCH, else the checkout's
/// origin/HEAD, which install.sh sets. Never looked up here.
fn branch() -> Option<String> {
    match tehas_core::settings::branch() {
        Ok(name) => Some(name),
        Err(line) => {
            eprintln!("{line}");
            None
        }
    }
}

/// Why the limits and security options a slice gave are not the documented
/// ones. A list that drifted starts nothing.
fn misshaped(limits: &[String], security: &[String]) -> Option<String> {
    match sandbox::shape(limits, security).err()? {
        Misshaped::Limits => {
            Some("tehas work: the container limits could not be made, not starting".into())
        }
        Misshaped::Security => Some(format!(
            "tehas work: tehas_sandbox_security gave {} words, wants 10: not starting a cycle",
            security.len()
        )),
    }
}

/// The container's limits and security options, as the slice gives them.
fn limits() -> Option<Vec<String>> {
    let load = slice::Load::from_env();
    let taken = match sandbox::take(&slice::Host::here(), &load, "tehas work", "a cycle") {
        Ok(t) => t,
        Err(line) => {
            eprintln!("{line}");
            return None;
        }
    };
    if let Some(why) = misshaped(&taken.limits, &taken.security) {
        eprintln!("{why}");
        return None;
    }
    let mut words = taken.limits;
    words.extend(taken.security);
    Some(words)
}

/// The cycle's token, had from the command through the one asker of the
/// token command: the console's `tehasbot adapter-token` asked with the
/// cycle's row, its standard input closed and the ask bounded. Err is the
/// command's own line, which the caller says with the refusal.
pub(crate) fn app_token(console: &str) -> Result<String, String> {
    tehas_core::token_ask::token_of_the_command(
        &tehas_core::token_ask::Program::Console(console.into()),
        tehas_core::token_ask::Row::Cycle,
        None,
    )
    .map(|secret| secret.expose().to_string())
}

/// The cycle's token: the app's narrowed one. The adapter's host makes the writes.
fn github_token(console: &str) -> i32 {
    // Before any thread: the process is still single-threaded.
    std::env::remove_var(sandbox::CYCLE_TOKEN);
    std::env::remove_var("GH_TOKEN");
    match app_token(console) {
        Ok(token) => {
            std::env::set_var(sandbox::CYCLE_TOKEN, token);
            0
        }
        Err(said) => {
            eprintln!("{}\n{said}", no_cycle_token(mint_path()));
            1
        }
    }
}

/// The line of a failed cycle mint: it names the path the token was
/// asked along and never the token. The cause the command gave stands on
/// its own lines, as the command's standard error is inherited.
fn no_cycle_token(from: &str) -> String {
    format!("tehas work: no cycle token from {from}, not starting a cycle")
}

/// The word for the path the token of a cycle or a session is asked along:
/// read through the one reader of the upstream setting, so nothing else
/// decides it.
pub fn mint_path() -> &'static str {
    if tehas_adapter_api::stamp::Stamped::of(
        tehas_adapter_api::sockets::Socket::Cycle,
        &|name| std::env::var(name).ok(),
        None,
    )
    .is_some()
    {
        "the upstream"
    } else {
        "the app"
    }
}

/// The renewer of the cycle's token while the container reads it. The watch
/// ends it with a TERM, and it ends on its own when this process is gone. A renewer that cannot start is the line the cycle is
/// refused with: without it the app's token ages out during a long run.
fn renewer(home: &Path) -> Result<Child, String> {
    let every = renew::every(&env("TEHAS_ADAPTER_RENEW_EVERY")).to_string();
    let retry = renew::RETRY.to_string();
    let child = Command::new(home.join("libexec/tehas-cycle"))
        .arg("renew")
        .arg("--cmd")
        .arg(home.join("bin/tehasbot"))
        .args(["--arg", "adapter-token", "--arg", "--cycle"])
        .args(["--every", &every, "--retry", &retry])
        .args(["--parent", &std::process::id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn();
    child.map_err(|e| {
        format!("tehas work: the token renewer could not start ({e}), not starting a cycle")
    })
}

/// The cycle's issue relay (src/relay.rs): a thread beside the renewer that
/// runs the container's issue writes with the app's token. `end` stops it once
/// the container is gone and answers what is left with 1. It waits for the
/// thread `wait` at most: a relay held up by gh or the token command never
/// holds up the end of the cycle.
struct Relay {
    dir: PathBuf,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
    wait: Duration,
}

/// Seconds a docker stop, and the kill after it, may take.
const STOP_WAIT: u64 = 60;

/// Seconds the console may take to stop.
const CONSOLE_WAIT: u64 = 30;

/// How long the end of a cycle waits for its relay and its forge.sock
/// together: both are told to stop first, then waited for once.
const RELAY_END_WAIT: Duration = Duration::from_secs(10);

fn start_relay(dir: &Path, repo: &str, via: relay::Via, wait: Duration) -> Relay {
    let stop = Arc::new(AtomicBool::new(false));
    let (d, repo, flag) = (dir.to_path_buf(), repo.to_string(), stop.clone());
    let thread = std::thread::spawn(move || relay::serve_via(&d, &repo, &flag, &via));
    Relay {
        dir: dir.to_path_buf(),
        stop,
        thread,
        wait,
    }
}

impl Relay {
    /// Waited for until `until` at the latest, once told to stop.
    fn end_by(self, until: std::time::Instant) {
        self.stop.store(true, Ordering::SeqCst);
        while !self.thread.is_finished() && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        if self.thread.is_finished() {
            let _ = self.thread.join();
        } else {
            eprintln!(
                "tehas work: the issue relay did not stop; what is left is answered without it"
            );
            relay::answer_left(&self.dir);
        }
    }
}

/// The titles of the opens whose end this cycle never knew, beside its other
/// notes: the report names them on the issue. No titles, `null`, where a write
/// that did not end holds them: the cycle's end does not wait for it.
fn keep_opens(home: &Path, issue: u64, rules: &tehas_forge_supervise::rules::Rules) {
    let state = rules.free();
    let kept = match &state {
        Some(state) => {
            let mut titles: Vec<&String> = state.unknown.keys().collect();
            if titles.is_empty() {
                return;
            }
            titles.sort();
            serde_json::json!(titles)
        }
        None => {
            eprintln!(
                "tehas work: a write of the relay has not ended, so it is not known whether the cycle opened an issue at its end"
            );
            serde_json::Value::Null
        }
    };
    let to = Home::new(home).cycle_note(issue, Note::OpensUnknown);
    if fs::write(&to, kept.to_string()).is_err() {
        eprintln!("tehas work: could not write {}", to.display());
    }
}

/// The relay and the forge supervisor ended together: both told to stop,
/// then waited for once, [`RELAY_END_WAIT`] at the most.
fn end_both(relay: Relay, forge: Option<forge::Supervisor>) {
    relay.stop.store(true, Ordering::SeqCst);
    if let Some(forge) = &forge {
        forge.stop();
    }
    let until = std::time::Instant::now() + relay.wait;
    relay.end_by(until);
    if let Some(forge) = forge {
        if !forge.end(until) {
            eprintln!("tehas work: forge.sock did not stop in time; its socket is gone");
        }
    }
}

/// The renewer gone after the watch's TERM, or killed after five seconds.
fn reap(mut child: Child) {
    for _ in 0..100 {
        if !matches!(child.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The label a person applies to start an issue again, as the refusals name it.
const READY: &str = "`tehas:ready`";

/// The comment of a start that could not get the issue's images.
/// `why` can quote what an issue links, so a marker in it is broken.
fn images_refused(why: &str) -> String {
    format!("Tehas started no cycle: {}. This instance gives a cycle the images an issue links, and a cycle that works without one of them may build the wrong thing. To retry, apply {READY}.", disarm(why))
}

/// The comment of a start whose plugin's files are not the ones a person
/// filed: a retry gives the same files, so a person files them again.
fn files_refused(why: &str) -> String {
    format!("Tehas started no cycle: {}. A plugin's files reach a cycle only as they were when a person filed the issue that links them. File them again from the plugin, then apply {READY}.", disarm(why))
}

/// The words of the comment on a start the issue's files refused.
fn refused_comment(why: &str) -> String {
    if why.starts_with(gives::FILES_CHANGED) {
        files_refused(why)
    } else {
        images_refused(why)
    }
}

/// A start refused for changed plugin files leaves
/// `state/cycles/<issue>.plugin-files-changed`, which the report parks on.
fn note_refusal(home: &Path, issue: u64, why: &str) {
    if why.starts_with(gives::FILES_CHANGED) {
        let _ = fs::write(Home::new(home).cycle_note(issue, gives::FILES_CHANGED), "");
    }
}

/// The comment of a retry that could not get the issue's comments.
fn comments_refused(why: &str) -> String {
    format!("Tehas started no cycle: {}. The retry asked for was the one with the issue and all its comments, and a cycle without them is not that retry. To retry, apply {READY}.", disarm(why))
}

/// The comment on the issue: one note through the tickets port, said on failure.
fn comment(f: &Files, body: &str) {
    if !noted(f, body) {
        eprintln!("tehas work: the comment on #{} failed", f.issue);
    }
}

fn noted(f: &Files, body: &str) -> bool {
    let repo = env("TEHAS_REPO");
    start::note(f.home, f.handles, f.issue, &repo, f.text_wait, body)
}

/// Whether an allowed account approved the text the start works on: yes,
/// no, or the label events could not be read.
enum Approved {
    Yes,
    No,
    Unread,
}

fn approved(issue: u64, record: &str, console: &str) -> Approved {
    if start::is_record(record) {
        // The dispatcher's record of the start: who approved and which links. A
        // millwright's start 1.4.x recorded counts on the person's approval it
        // rests on.
        return if gives::record_approves(record) {
            Approved::Yes
        } else {
            Approved::No
        };
    }
    // By hand. The label approved the text, links and all.
    let console = [env("TEHAS_CONSOLE_CMD"), env("TEHAS_CONSOLE")]
        .into_iter()
        .find(|c| !c.is_empty())
        .unwrap_or_else(|| console.to_string());
    let asked = Command::new(console)
        .args(["label", "allowed", &issue.to_string(), "tehas:ready"])
        .stdin(Stdio::null())
        .status();
    match asked.ok().and_then(|s| s.code()) {
        Some(0) => Approved::Yes,
        Some(2) => Approved::Unread,
        _ => Approved::No,
    }
}

/// What a start is given of its issue's files.
struct Files<'a> {
    home: &'a Path,
    issue: u64,
    record: &'a str,
    dir: &'a Path,
    inside: &'a str,
    kept: &'a Path,
    text_wait: u64,
    /// The ids `state/account-ids` records, read once as the start began.
    ids: &'a std::collections::BTreeMap<String, u64>,
    /// The handles the issue is read through when no answer was kept.
    handles: crate::apply::HandlesOf,
}

/// The issue's images and filed files, fetched before the workspace: a start that
/// fails here must not move aside what the last cycle left. The options that
/// give them to the container, or the exit status.
fn fetch(f: &Files, answer: &str, console: &str) -> Result<Vec<String>, i32> {
    let n = f.issue;
    let ok = match approved(n, f.record, console) {
        Approved::Unread => {
            Err("the issue's label events could not be read for its images".to_string())
        }
        how => {
            let word = if matches!(how, Approved::Yes) {
                "approved"
            } else {
                ""
            };
            let mut read = || {
                let no = tehas_ports::BlueprintNo::new(n).ok_or(tehas_ports::Outcome::NotFound)?;
                let mut h = (f.handles)(f.home, &env("TEHAS_REPO"), tehas_core::call::SITE_BOUND)?;
                h.blueprints
                    .blueprint(no, tehas_ports::Depth::Cut { notes: 0 })
            };
            // The site's word on which files the text links: the reader
            // holds no link rule, and an answer it cannot get starts no
            // checker and says so.
            let mut ask = |text: &str| -> tehas_ports::Got<Vec<tehas_ports::Attachment>> {
                let h = (f.handles)(f.home, &env("TEHAS_REPO"), tehas_core::call::SITE_BOUND)?;
                h.blueprints.attachments_in(text)
            };
            let mut reader = gives::Reader {
                read: &mut read,
                ask: &mut ask,
            };
            gives::issue_images(f.home, n, f.dir, word, f.record, answer, &mut reader)
                .and_then(|()| gives::changed(f.home, f.kept, f.dir))
                .and_then(|()| gives::plugin_files(f.home, n, f.dir, f.record, answer, f.ids))
        }
    };
    if let Err(why) = ok {
        let _ = fs::remove_dir_all(f.dir);
        eprintln!("tehas work: {why}, not starting a cycle");
        note_refusal(f.home, n, &why);
        comment(f, &refused_comment(&why));
        return Err(i32::from(NOT_STARTED));
    }
    let kept_new = f.kept.with_extension("json.new");
    let copied = fs::copy(f.dir.join("manifest.json"), &kept_new).is_ok()
        && fs::rename(&kept_new, f.kept).is_ok();
    if !copied {
        eprintln!(
            "tehas work: could not keep the manifest as {}",
            f.kept.display()
        );
    }
    keep_beside(f);
    let said = gives::said(f.home, f.dir, "cycle", &gives::reads_images());
    if !said.is_empty() {
        comment(f, &said);
    }
    Ok(mounted(f))
}

/// Kept beside the manifest, which outlives the directory: the directory is
/// removed when the cycle ends. Only this cycle's: an earlier one's would
/// mislead.
fn keep_beside(f: &Files) {
    // images.md and retry-context.md are written no more: one an earlier
    // release kept goes.
    for note in [Note::ImagesMd, Note::CommentsJson, Note::RetryContext] {
        let name = note.as_ref();
        let beside = Home::new(f.home).cycle_note(f.issue, note);
        let _ = fs::remove_file(&beside);
        let from = f.dir.join(name);
        if from.is_file() && fs::copy(&from, &beside).is_err() {
            eprintln!(
                "tehas work: could not keep {name} beside {}",
                f.kept.display()
            );
        }
    }
}

/// The directory, read-only, and its path inside the container.
fn mounted(f: &Files) -> Vec<String> {
    vec![
        "-v".to_string(),
        format!("{}:{}:ro", f.dir.display(), f.inside),
        "-e".to_string(),
        format!("PI_ENSEMBLE_EXTRA_IMAGE_DIRS={}", f.inside),
    ]
}

/// A retry's comments for an instance that gives a cycle no images: the
/// directory holds the manifest and comments.json alone. The
/// options that give it to the container, or the exit status.
fn comments_alone(f: &Files) -> Result<Vec<String>, i32> {
    let n = f.issue;
    if let Err(why) = gives::comments_only(f.home, n, f.dir, f.record) {
        let _ = fs::remove_dir_all(f.dir);
        eprintln!("tehas work: {why}, not starting a cycle");
        comment(f, &comments_refused(&why));
        return Err(i32::from(NOT_STARTED));
    }
    keep_beside(f);
    Ok(mounted(f))
}

/// The line that says what a cycle given nothing was not given, on the error
/// stream and in $log.err. Said only once the cycle can start: a start that
/// fails at the workspace or the push check leaves no claim about a cycle that
/// never ran.
fn gap(home: &Path, issue: u64, kept: &Path, record: &str, log: &Path) -> String {
    let said = match gives::left_out(home, issue, kept, record) {
        Gap::Said(gap) => format!("tehas work: {gap}"),
        Gap::Unread(no @ NoAnswer::Exited(_)) => format!("tehas work: the approval record of issue {issue}, or the manifest kept for it, could not be read ({}): nothing is said about what this cycle was not given", no.says("left-out")),
        Gap::Unread(no) => format!("tehas work: what the cycle of issue {issue} was not given could not be asked ({}): nothing is said about what this cycle was not given", no.says("left-out")),
        Gap::Nothing => return String::new(),
    };
    eprintln!("{said}");
    let err = PathBuf::from(format!("{}.err", log.display()));
    let wrote = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&err)
        .and_then(|mut f| writeln!(f, "{said}"));
    if wrote.is_err() {
        eprintln!("tehas work: could not write {}", err.display());
    }
    said
}

fn git_email() -> String {
    tehas_core::git_call::global("user.email", Stdio::null())
}

/// One cycle of tehas work. Its exit status.
pub fn run(home: &Path, g: &Given) -> i32 {
    if let Err(e) =
        tehas_core::issue_folders::begin(&Home::new(home).cycle_note(g.issue, Note::Lock))
    {
        eprintln!("tehas work: the record of the last workspace of #{} could not be cleared: {e}, not starting a cycle", g.issue);
        return 78;
    }
    // The start's caps probe waits by the setting, so one it cannot read
    // starts nothing, before the store, the settings and any call.
    let caps_wait = match caps_wait_or_refuse() {
        Ok(s) => s,
        Err(rc) => return rc,
    };
    let stop = Stop::default();
    for sig in [
        signal_hook::consts::SIGTERM,
        signal_hook::consts::SIGINT,
        signal_hook::consts::SIGHUP,
    ] {
        let which = signal_hook::flag::register_usize(sig, stop.which(), sig as usize);
        if signal_hook::flag::register(sig, stop.flag()).is_err() || which.is_err() {
            eprintln!("tehas work: cannot listen for signal {sig}, not starting a cycle");
            return 78;
        }
    }
    // A call of the start that waits for the adapter host ends with the stop.
    // The relay's writes run on a thread of their own, to the runner's end.
    tehas_adapter_api::caller::stop_on(Some(stop.flag()));
    let n = g.issue;
    // Every start reads an approval from the store.
    if !store_ready(home) {
        eprintln!("tehas work: ERROR: the state store is not installed (run install.sh)");
        return 78;
    }
    if let Err(line) = sandbox::settings_ok() {
        eprintln!("{line}");
        return 78;
    }
    if !checkout_ok() {
        return 78;
    }
    let Some(branch) = branch() else {
        return 78;
    };
    let cmd = env("TEHAS_CONSOLE_CMD");
    let console = if cmd.is_empty() {
        g.console.clone()
    } else {
        cmd
    };
    if !tehas_core::file::runnable(Path::new(&console)) {
        eprintln!(
            "tehas work: no console beside this command at {}, run install.sh",
            g.console
        );
        return 78;
    }
    // No container starts outside the slice, and none with half its limits.
    let Some(words) = limits() else {
        return 78;
    };
    let work_dir = env("TEHAS_WORK_DIR");
    // The issue's images on the host, and where the container has them.
    let images = PathBuf::from(format!("{work_dir}-{n}.images"));
    let images_inside = format!("{work_dir}.images");
    // The runner's NDJSON progress, which it writes to its error stream.
    let log = home.join(format!("logs/work-{n}-{}.jsonl", time::stamp(time::now())));
    let name = format!("tehas-work-{n}");
    let runs = PathBuf::from(format!("{}/.pi/agent/ensemble-runs/issue-{n}", env("HOME")));
    // The manifest of the last fetch, kept.
    let kept = Home::new(home).cycle_note(n, Note::Manifest);
    let number = |name: &str, default: u64| env(name).parse().unwrap_or(default);
    let text_wait = short_wait("TEHAS_TEXT_WAIT", 60);
    let stop_wait = number("TEHAS_STOP_WAIT", STOP_WAIT);
    let grace = env("TEHAS_WORK_GRACE")
        .parse()
        .ok()
        .filter(|s| *s < 100_000)
        .unwrap_or(300);
    let console_wait = env("TEHAS_CONSOLE_WAIT")
        .parse()
        .ok()
        .filter(|s| (1..10_000).contains(s))
        .unwrap_or(CONSOLE_WAIT);
    let seconds = |name: &str| env(name).parse::<u64>().ok();
    let (Some(limit), Some(stall)) = (seconds("TEHAS_WORK_TIMEOUT"), seconds("TEHAS_WORK_STALL"))
    else {
        eprintln!("tehas work: TEHAS_WORK_TIMEOUT and TEHAS_WORK_STALL are not whole seconds, not starting a cycle");
        return 78;
    };
    let made = fs::create_dir_all(home.join("logs"))
        .and_then(|()| fs::create_dir_all(Home::new(home).cycles_dir()));
    if made.is_err() {
        eprintln!(
            "tehas work: could not make the logs and state of {}, not starting a cycle",
            home.display()
        );
        return 78;
    }

    // What the dispatcher approved for this start, as a private file that goes
    // when this command ends, and why a start with none stops, which is said
    // below with the issue's text. Read before anything of the cycle is written.
    let attempt = env("TEHAS_CYCLE_ATTEMPT");
    let prepared = Home::new(home).cycle_note(n, Note::Prepared);
    let mut left = Leftovers(vec![prepared.clone()]);
    let recorded = match start::record(home, n, &attempt, g.driver) {
        Ok(r) => r,
        Err(rc) => return rc,
    };
    let record_why = recorded.why;
    let record = recorded.file.map_or(String::new(), |r| {
        left.0.push(r.clone());
        r.to_string_lossy().into_owned()
    });
    if stop.came() {
        return STOPPED;
    }
    // The ids a plugin's filed files are checked against. A file that is there
    // and cannot be read stops a start with an approval before GitHub is asked.
    let ids = if start::is_record(&record) {
        match tehas_core::accounts::read_checked(home) {
            Ok(ids) => ids,
            Err(u) => {
                let line = u.says(tehas_core::accounts::FILE);
                eprintln!(
                    "tehas work: {}, not starting a cycle",
                    line.trim_start_matches("tehas: ")
                );
                let note = Home::new(home).cycle_note(n, Note::Refused);
                let _ = fs::write(note, format!("{}\n", prepare::IDS_UNREADABLE));
                return 78;
            }
        }
    } else {
        Default::default()
    };
    let rc = github_token(&console);
    if rc != 0 {
        return rc;
    }

    // The images' directory, given to the container when the instance gives
    // images.
    let give = env("TEHAS_WORK_IMAGES") == "1";
    // The bot's identity, what the container is given and what the image
    // supports, before anything is moved or fetched. What the next steps need
    // is in the prepared file.
    let rc = prepare::check(&prepare::Check {
        issue: n,
        file: prepared.clone(),
        record: record.clone(),
        restart: g.restart,
        driver: recorded.driver,
        base: branch.clone(),
        lean_note: Home::new(home).cycle_note(n, Note::LeanRefused),
        refused_note: Home::new(home).cycle_note(n, Note::Refused),
        caps_wait,
        console: console.clone(),
        words,
        stop_wait,
        stop: stop.clone(),
    });
    if rc != 0 {
        return rc;
    }

    // The words a cycle works on are the words somebody approved. This is the
    // last place on the host that can still compare them, and it compares as it
    // starts, so a body or a title edited after the label starts no cycle. A
    // start with an approval reads the issue once, here, for all of it.
    let text = start::Text {
        issue: n,
        repo: env("TEHAS_REPO"),
        record: record.clone(),
        why: record_why.to_string(),
        log: log.clone(),
        wait: text_wait,
        served: g.served,
    };
    let answer = match start::text(home, &text, g.handles) {
        Ok(Some(f)) => {
            left.0.push(f.clone());
            let read = fs::read(&f).unwrap_or_default();
            String::from_utf8_lossy(&read)
                .trim_end_matches('\n')
                .to_string()
        }
        Ok(None) => String::new(),
        // The stop cut the read: no fault of the issue's.
        Err(_) if stop.came() => return STOPPED,
        Err(rc) => return rc,
    };
    if stop.came() {
        return STOPPED;
    }

    let works = images.parent().unwrap_or(Path::new("/"));
    let marked =
        fs::create_dir_all(works).and_then(|()| fs::write(works.join(".tehas-workspaces"), ""));
    if marked.is_err() {
        eprintln!(
            "tehas work: could not make {}, not starting a cycle",
            works.display()
        );
        return 78;
    }
    let mut image_opts = Vec::new();
    // A retry's comments are given whatever the instance gives of images.
    let comments = !give && gives::comments_given(&record);
    if comments {
        let f = Files {
            home,
            issue: n,
            record: &record,
            dir: &images,
            inside: &images_inside,
            kept: &kept,
            text_wait,
            ids: &ids,
            handles: g.handles,
        };
        image_opts = match comments_alone(&f) {
            Ok(o) => o,
            Err(rc) => return rc,
        };
    }
    if give {
        let f = Files {
            home,
            issue: n,
            record: &record,
            dir: &images,
            inside: &images_inside,
            kept: &kept,
            text_wait,
            ids: &ids,
            handles: g.handles,
        };
        image_opts = match fetch(&f, &answer, &g.console) {
            Ok(o) => o,
            Err(_) if stop.came() => return STOPPED,
            Err(rc) => return rc,
        };
        if stop.came() {
            return STOPPED;
        }
    }

    // A fresh workspace for this cycle, the gate it runs, the check that it can
    // push, its copy of the code index and its mounts, all in a clone beside the last
    // workspace, which stays where it is until the container is about to run.
    let notes = g.notes();
    let set = prepare::Starting::new(home, n);
    let rc = prepare::tree(
        home,
        &prepare::Tree {
            issue: n,
            file: prepared.clone(),
            branch: branch.clone(),
            log: log.clone(),
            push_wait: number("TEHAS_PREFLIGHT_WAIT", 300),
            console: console.clone(),
            stop: stop.clone(),
            notes,
        },
        &set,
    );
    if rc != 0 {
        return rc;
    }
    let gap = if give {
        String::new()
    } else {
        gap(home, n, &kept, &record, &log)
    };

    let (merging, own) = prepare::merging(home, n, &prepared, &branch);

    // The cycle's image and settings on its record, the notes of an earlier cycle
    // cleared, and the words of its docker run.
    let mut docker = match prepare::record(
        home,
        &prepare::Record {
            issue: n,
            file: prepared,
            attempt: attempt.clone(),
            log: log.clone(),
            name: name.clone(),
            stop_wait,
            text_wait,
            gap,
            images: image_opts,
            stop: stop.clone(),
            notes,
        },
    ) {
        Ok(words) => words,
        Err(rc) => return rc,
    };
    drop(left);
    if stop.came() {
        return STOPPED;
    }
    let models = format!("{}/.pi/agent/models.json", env("HOME"));
    let email = git_email();
    // The relay masks what it posts with the names the console masks. A
    // mask that cannot be built would post what it was told to hide: the
    // cycle does not start, before the renewer is born and before its start
    // is marked, with the last workspace still in its place, and
    // nothing runs on without the mask.
    if let Err(line) = tehas_core::mask::set_private(&tehas_core::mask::host_names(&models, &email))
    {
        eprintln!("{line}");
        return 78;
    }
    // The last thing of this start that may fail for the folders, right before the
    // container: until here the last workspace is where it was.
    if let Err(why) = set.take_place() {
        eprintln!("tehas work: {why}, not starting a cycle");
        return 78;
    }
    // The container is given the cycle token; the app's token, which the host
    // side acts with after the run, is kept fresh by the renewer, which ends
    // with the container, or with the watch.
    let renew = match renewer(home) {
        Ok(child) => child,
        Err(line) => {
            eprintln!("{line}");
            return 1;
        }
    };
    // Nothing of this cycle can ask yet, so a pull request that is kept for the
    // status is an earlier start's.
    if tehas_core::read_only::on() {
        if let Err(e) = tehas_core::read_only::drop_change(home, n) {
            eprintln!("tehas work: WARN: read-only: the pull request kept of an earlier start of #{n} could not be removed: {e}");
        }
    }

    // The runner is the container's command, so a docker stop reaches it: it
    // ends the cycle as interrupted and still writes its result.
    let state_dir = PathBuf::from(format!("{work_dir}-{n}.state"));
    // The cycle's one state of its write rules: the relay's road and
    // forge.sock's keep one count, one dedupe and one set of issues created.
    let may_merge = matches!(merging, tehas_forge_supervise::rules::Merging::Into(_));
    let rules = Arc::new(
        tehas_forge_supervise::rules::Rules::new(n, tehas_core::read_only::on())
            .merging(merging, own),
    );
    let relay = start_relay(
        &state_dir.join("relay"),
        &env("TEHAS_REPO"),
        relay::Via::new(
            relay::writes_of(home, &env("TEHAS_REPO"), g.writes),
            rules.clone(),
        ),
        RELAY_END_WAIT,
    );
    // forge.sock, after the renewer and beside the relay, where the adapter
    // host serves the cycle's ports.
    let forge = g.served.then(|| {
        let lookup = tehas_core::features::env_lookup;
        let lender = forge::lender(&lookup);
        // Its rows name the cycle, so the poll leaves them while it runs. An
        // attempt that is no number names none, and no merge is sent.
        let merges = attempt.parse().ok().and_then(|attempt| {
            let by = merges::By::Cycle { issue: n, attempt };
            let look = merge_hold::look(merge_hold::Work {
                issue: n,
                attempt,
                home: home.to_path_buf(),
                site: Arc::new(g.site),
                who: merge_hold::Who::of_env(home),
            });
            merges::journal("tehas work", home, &env("TEHAS_REPO"), by, Some(look))
        });
        forge::start(&state_dir, home, rules.clone(), merges, lender, &lookup)
    });
    // Only beside a socket that stands: tehas-forge has no other road.
    let mut by_forge = false;
    if let Some(Some(forge)) = &forge {
        let lookup = tehas_core::features::env_lookup;
        let image = env("PI_ENSEMBLE_IMAGE");
        let sock = forge.sock();
        let gh = container_gh::options("tehas work", Kind::Cycle, &image, home, sock, &lookup);
        by_forge = !gh.is_empty();
        // After `docker run`.
        docker.splice(2..2, gh);
    } else {
        container_gh::unserved(home);
    }
    // A merge is the host's to look at and to make. Another `gh` would make it
    // with the container's own token, so lean is told to leave it.
    if may_merge && !by_forge {
        eprintln!("tehas work: #{n}: this cycle merges nothing, as its gh is not tehas-forge: its pull request waits for a person");
        docker.splice(2..2, ["-e", sandbox::NO_MERGE].map(str::to_string));
    }
    let given = watch::Given {
        issue: n,
        attempt,
        log,
        runs,
        name,
        limit,
        stall,
        grace,
        stop_wait,
        console_wait,
        console: PathBuf::from(&g.console),
        models,
        email,
        renewer: renew.id().to_string(),
        docker,
        signal: stop.which(),
        scratch: crate::scratch::Bounds::from_env(n),
    };
    let rc = watch::run(home, &given, stop.flag());
    end_both(relay, forge.flatten());
    keep_opens(home, n, &rules);
    reap(renew);
    rc
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tehas_core::text::has_marker;

    /// A relay inside a write the site does not answer holds the cycle's state:
    /// the end goes on, and leaves word that an open may be under way.
    #[test]
    fn a_relay_held_up_by_a_write_does_not_hold_the_cycles_end() {
        let d = tehas_core::testdir::TestDir::new("work-opens-held");
        fs::create_dir_all(Home::new(d.path()).cycles_dir()).unwrap();
        fs::create_dir_all(d.join("relay")).unwrap();
        let rules = Arc::new(tehas_forge_supervise::rules::Rules::new(7, false));
        let (tx, rx) = std::sync::mpsc::channel();
        let (go, end) = std::sync::mpsc::channel::<()>();
        let of = rules.clone();
        let thread = std::thread::spawn(move || {
            let _state = of.hold().unwrap();
            tx.send(()).unwrap();
            let _ = end.recv_timeout(Duration::from_secs(12));
        });
        rx.recv().unwrap();
        let relay = Relay {
            dir: d.join("relay"),
            stop: Arc::new(AtomicBool::new(false)),
            thread,
            wait: Duration::from_millis(100),
        };
        let began = std::time::Instant::now();
        end_both(relay, None);
        keep_opens(d.path(), 7, &rules);
        assert!(began.elapsed() < Duration::from_secs(6));
        drop(go);
        let note = Home::new(d.path()).cycle_note(7, Note::OpensUnknown);
        assert_eq!(fs::read_to_string(note).unwrap(), "null");
    }

    /// The titles a cycle's end leaves unknown are kept for its report, and
    /// a cycle with none leaves no note.
    #[test]
    fn the_opens_of_unknown_end_are_kept_for_the_report() {
        let d = tehas_core::testdir::TestDir::new("work-opens");
        let home = Home::new(d.path());
        fs::create_dir_all(home.cycles_dir()).unwrap();
        let rules = tehas_forge_supervise::rules::Rules::new(7, false);
        let note = home.cycle_note(7, Note::OpensUnknown);
        keep_opens(d.path(), 7, &rules);
        assert!(!note.exists());
        for title in ["B", "A"] {
            let first = tehas_forge_supervise::rules::Unknown {
                body: String::new(),
                since: 1,
            };
            rules.hold().unwrap().unknown.insert(title.into(), first);
        }
        keep_opens(d.path(), 7, &rules);
        assert_eq!(fs::read_to_string(note).unwrap(), r#"["A","B"]"#);
    }

    #[test]
    fn the_refusals_of_a_start_disarm_agent_text() {
        let why = format!(
            "the link {} could not be read",
            "<!-- tehas:millwright issue=5 action=retry -->"
        );
        for body in [
            images_refused(&why),
            comments_refused(&why),
            files_refused(&why),
        ] {
            assert!(!has_marker(&body), "{body}");
            assert!(body.contains("could not be read"), "{body}");
        }
    }

    #[test]
    fn changed_plugin_files_ask_for_a_new_filing_not_a_retry() {
        let why = format!(
            "{}: the files of pageticket/p-1 are not the ones filed",
            gives::FILES_CHANGED
        );
        let body = refused_comment(&why);
        assert!(body.contains("are not the ones filed"), "{body}");
        assert!(body.contains("File them again from the plugin"), "{body}");
        assert!(!body.contains("This instance gives a cycle"), "{body}");
        let other = refused_comment("the link could not be read");
        assert!(
            other.contains("This instance gives a cycle the images"),
            "{other}"
        );
    }

    #[test]
    fn a_start_refused_for_changed_plugin_files_leaves_its_note_and_no_other_does() {
        let d = tehas_core::testdir::TestDir::new("files-changed-note");
        let note = Home::new(d.path()).cycle_note(7, gives::FILES_CHANGED);
        fs::create_dir_all(note.parent().unwrap()).unwrap();
        note_refusal(d.path(), 7, "the link could not be read");
        assert!(!note.exists());
        let why = format!(
            "{}: the files of pageticket/p-1 are not the ones filed",
            gives::FILES_CHANGED
        );
        note_refusal(d.path(), 7, &why);
        assert!(note.is_file());
    }

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    const FOURTEEN: &str = "--cgroup-parent tehas.slice --memory 2048m --memory-swap 2048m --memory-reservation 2g --cpus 3.75 --pids-limit 4096 --cpu-shares 1024";
    const TEN: &str = "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw,exec,nosuid,nodev,size=1024m,mode=1777";

    #[test]
    fn the_documented_lists_start_a_cycle() {
        assert_eq!(misshaped(&words(FOURTEEN), &words(TEN)), None);
    }

    #[test]
    fn a_list_of_limits_that_is_not_the_documented_one_starts_no_cycle() {
        for limits in [
            "--cgroup-parent tehas.slice --memory 2048m --memory-swap 2048m --memory-reservation 2g --cpus 3.75 --pids-limit 4096",
            "--cgroup-parent other.slice --memory 2048m --memory-swap 2048m --memory-reservation 2g --cpus 3.75 --pids-limit 4096 --cpu-shares 1024",
            "--memory 2048m --cgroup-parent tehas.slice --memory-swap 2048m --memory-reservation 2g --cpus 3.75 --pids-limit 4096 --cpu-shares 1024",
            "",
        ] {
            assert_eq!(
                misshaped(&words(limits), &words(TEN)).as_deref(),
                Some("tehas work: the container limits could not be made, not starting"),
                "{limits}"
            );
        }
    }

    #[test]
    fn security_options_that_are_not_the_documented_ten_start_no_cycle() {
        for (opts, n) in [
            ("--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true", 8),
            ("--cap-drop NET_RAW --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw,exec,nosuid,nodev,size=1024m,mode=1777", 10),
            ("--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw,exec,nosuid,nodev,size=0m,mode=1777", 10),
            ("--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw,exec,size=1024m,mode=1777", 10),
        ] {
            assert_eq!(
                misshaped(&words(FOURTEEN), &words(opts)),
                Some(format!("tehas work: tehas_sandbox_security gave {n} words, wants 10: not starting a cycle")),
                "{opts}"
            );
        }
    }

    #[test]
    fn a_renewer_that_cannot_start_says_why_and_refuses_the_cycle() {
        let d = tehas_core::testdir::TestDir::new("work-renewer");
        // A half-run install: libexec/tehas-cycle is not there.
        let why = renewer(d.path()).unwrap_err();
        assert!(
            why.starts_with("tehas work: the token renewer could not start ("),
            "{why}"
        );
        assert!(why.ends_with("), not starting a cycle"), "{why}");
        // There but not a program: the same line.
        fs::create_dir(d.join("libexec")).unwrap();
        fs::write(d.join("libexec/tehas-cycle"), "").unwrap();
        let why = renewer(d.path()).unwrap_err();
        assert!(why.contains("could not start"), "{why}");
        // A program: the child, which the cycle reaps.
        tehas_core::testing::write_exe(d.join("libexec/tehas-cycle"), "#!/bin/sh\nexit 0\n")
            .unwrap();
        reap(renewer(d.path()).unwrap());
    }

    /// A cycle's blueprints write handle on a fake site with its issue #3.
    fn fake_writes() -> Box<dyn tehas_ports::BlueprintWrites> {
        use tehas_ports::Site;
        let world = tehas_ports::fake::World::new().ticket(3, |t| t);
        tehas_ports::fake::FakeSite::new(&world)
            .blueprint_writes(
                &tehas_ports::Actor::Ours(tehas_ports::Scope::Cycle),
                tehas_ports::Caller::new("relay"),
            )
            .unwrap()
    }

    /// The worst stop, docker and GitHub hanging at once, ends before systemd
    /// kills the unit, and the manual names its seconds.
    #[test]
    fn the_worst_stop_ends_inside_the_units_bound() {
        use crate::watch::{SETTLE, STOP_KILL};
        let s = Duration::from_secs;
        // One docker call and its kill, the console, the relay and forge.sock
        // in one wait, and the renewer.
        let work =
            (s(STOP_WAIT) + STOP_KILL) * 2 + SETTLE + s(CONSOLE_WAIT) + RELAY_END_WAIT + s(5);
        // The end asks docker once more whether the container is gone.
        let [bound, grace] = tehas_core::sandbox::LISTED_AT_A_STOP;
        let work = work + bound + grace;
        let worst = (work + crate::host::BUILT_WORST + crate::apply::stopped_worst()).as_secs();
        let read = |p: &str| {
            fs::read_to_string(format!("{}/../../{p}", env!("CARGO_MANIFEST_DIR"))).unwrap()
        };
        let unit = read("host/systemd/tehas-cycle@.service");
        let bound = unit
            .lines()
            .find_map(|l| l.strip_prefix("TimeoutStopSec="))
            .and_then(|v| v.parse::<u64>().ok())
            .expect("the unit bounds its stop");
        assert!(worst < bound, "{worst} s of {bound}");
        let said = format!("the worst stop within the bounds above is about {worst} s");
        assert!(read("host/docs/host.md").contains(&said), "{said}");
    }

    #[test]
    fn a_relay_that_is_held_up_does_not_hold_up_the_end() {
        use std::time::Instant;
        let d = tehas_core::testdir::TestDir::new("work-relay-held");
        let dir = d.join("relay");
        fs::create_dir(&dir).unwrap();
        let relay = start_relay(
            &dir,
            "acme/widget",
            relay::Via::new(
                Box::new(|_| {
                    // A write that runs long: the end must not wait for it.
                    std::thread::sleep(Duration::from_secs(60));
                    Ok(fake_writes())
                }),
                Arc::new(tehas_forge_supervise::rules::Rules::new(3, false)),
            ),
            Duration::from_secs(1),
        );
        let ask = |pid: &str| {
            let req = dir.join(format!("req.{pid}"));
            fs::create_dir(&req).unwrap();
            fs::write(req.join("op"), "comment").unwrap();
            fs::write(req.join("no"), "3").unwrap();
            fs::write(req.join("body"), "hi").unwrap();
            fs::write(req.join("ready"), "").unwrap();
        };
        ask("1");
        // The relay takes the first and its write runs long.
        let until = Instant::now() + Duration::from_secs(30);
        while dir.join("req.1").exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!dir.join("req.1").exists());
        ask("2");
        let started = Instant::now();
        end_both(relay, None);
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
        assert_eq!(
            fs::read_to_string(dir.join("res.2/rc")).unwrap_or_default(),
            "1\n"
        );
        assert!(fs::read_to_string(dir.join("res.2/err"))
            .unwrap_or_default()
            .contains("the cycle ended"));
    }

    /// A lender of the tests: one token for every call.
    struct Lends;

    impl tehas_forge_supervise::lend::Lender for Lends {
        fn token(&self, _from: tehas_forge_supervise::lend::Source) -> Option<tehas_ports::Token> {
            let until = tehas_ports::At::new(tehas_core::time::now() + 900);
            Some(tehas_ports::Token::new(
                tehas_ports::Secret::new("lent".to_string()),
                until,
            ))
        }
    }

    /// The relay held up by a long write and forge.sock with a call in
    /// flight on a host that never answers end in one wait together, and
    /// the socket is gone.
    #[test]
    fn the_relay_and_forge_sock_end_in_one_wait() {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        use std::os::unix::net::{UnixListener, UnixStream};
        use std::time::Instant;
        let d = tehas_core::testdir::TestDir::new("work-end-both");
        // Short paths, not under $TMPDIR: the sockets' bound is 107 bytes.
        let short = tehas_core::testdir::TestDir::short();
        fs::set_permissions(&short, fs::Permissions::from_mode(0o700)).unwrap();
        let host = short.join("sock");
        fs::create_dir(&host).unwrap();
        let silent = UnixListener::bind(host.join("cycle.sock")).unwrap();
        let held = Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = held.clone();
        std::thread::spawn(move || {
            for s in silent.incoming().flatten() {
                kept.lock().unwrap().push(s);
            }
        });
        let state = short.join("s.state");
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(state.join("forge"))
            .unwrap();
        let rules = Arc::new(tehas_forge_supervise::rules::Rules::new(3, false));
        let host_dir = host.to_string_lossy().into_owned();
        let lookup = move |name: &str| {
            (name == tehas_adapter_api::operator::SOCK_DIR).then(|| host_dir.clone())
        };
        let forge = forge::start(
            &state,
            d.path(),
            rules.clone(),
            None,
            Arc::new(Lends),
            &lookup,
        )
        .expect("served");
        let sock = state.join("forge/forge.sock");
        let mut client = UnixStream::connect(&sock).unwrap();
        let ask = tehas_forge_supervise::wire::Ask {
            port: tehas_adapter_api::sockets::Port::Identity,
            method: "me".to_string(),
            args: tehas_adapter_api::frame::Item::Null,
        };
        std::io::Write::write_all(&mut client, &tehas_forge_supervise::wire::encode(&ask)).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        while held.lock().unwrap().is_empty() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(held.lock().unwrap().len(), 1, "the call is in flight");
        let dir = d.join("relay");
        fs::create_dir(&dir).unwrap();
        let relay = start_relay(
            &dir,
            "acme/widget",
            relay::Via::new(
                Box::new(|_| {
                    std::thread::sleep(Duration::from_secs(60));
                    Ok(fake_writes())
                }),
                rules,
            ),
            Duration::from_secs(1),
        );
        let req = dir.join("req.1");
        fs::create_dir(&req).unwrap();
        fs::write(req.join("op"), "comment").unwrap();
        fs::write(req.join("no"), "3").unwrap();
        fs::write(req.join("body"), "hi").unwrap();
        fs::write(req.join("ready"), "").unwrap();
        let until = Instant::now() + Duration::from_secs(30);
        while req.exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!req.exists());
        let started = Instant::now();
        end_both(relay, Some(forge));
        // One wait of a second for both, not one each, and no call's bound.
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
        assert!(fs::symlink_metadata(&sock).is_err(), "the socket is gone");
    }

    /// A start's refusal comment on #7: one note through the ticket port.
    #[test]
    fn a_served_refusal_comment_is_a_note_through_the_port_and_runs_no_gh() {
        let d = tehas_core::testdir::TestDir::new("work-comment-served");
        let ids = Default::default();
        let w = tehas_ports::fake::World::new().ticket(7, |t| t.title("T"));
        crate::apply::world::set(&w);
        let f = Files {
            home: d.path(),
            issue: 7,
            record: "",
            dir: &d.join("images"),
            inside: "/in",
            kept: &d.join("kept.json"),
            text_wait: 5,
            ids: &ids,
            handles: crate::apply::world::handles,
        };
        comment(&f, "Tehas started no cycle: why.");
        let notes: Vec<_> = w
            .wrote()
            .into_iter()
            .filter(|x| matches!(x.what, tehas_ports::Write::TicketNote { .. }))
            .collect();
        assert_eq!(notes.len(), 1, "the note went through the port");
    }

    /// The cases that set the process's GH_TOKEN: one at a time, on
    /// the one lock the whole crate holds its tests of the process
    /// environment against ([`crate::testenv`]), beside the fault cases
    /// that set the upstream and the login. One name of it, the one
    /// this helper locks: the law compares handles, so a helper that
    /// drifted to a lock of its own would show.
    fn env_mutex() -> &'static std::sync::Mutex<()> {
        crate::testenv::handle()
    }

    fn tokens() -> std::sync::MutexGuard<'static, ()> {
        env_mutex().lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The lock the token cases hold the process environment against,
    /// for the law that names the one lock every case shares.
    pub(crate) fn token_handle() -> &'static std::sync::Mutex<()> {
        env_mutex()
    }

    /// A refusal comment the port does not take, by refusal or fault, is said and writes nothing.
    #[test]
    fn a_served_refusal_comment_the_port_does_not_take_runs_no_gh() {
        use tehas_ports::fake::{Fault, Op, TicketsOp};
        let d = tehas_core::testdir::TestDir::new("work-comment-refused");
        let ids = Default::default();
        let no = Fault::Refused(tehas_ports::Refusal::Unsupported);
        for fault in [no, Fault::Server { applied: false }] {
            let w = tehas_ports::fake::World::new().ticket(7, |t| t.title("T"));
            crate::apply::world::set_faulty(&w, Op::Tickets(TicketsOp::Note), fault);
            let f = Files {
                home: d.path(),
                issue: 7,
                record: "",
                dir: &d.join("images"),
                inside: "/in",
                kept: &d.join("kept.json"),
                text_wait: 5,
                ids: &ids,
                handles: crate::apply::world::handles,
            };
            comment(&f, "Tehas started no cycle: why.");
            assert!(w.wrote().is_empty(), "{fault:?}");
        }
    }

    /// The attach check moved to the ports: the fetch asks the adapter's
    /// socket as the program's own caller, so no private answer refuses a
    /// start any more. The start gives the child no token: what stands in
    /// the process's GH_TOKEN never reaches it, and the fetch asks the
    /// console for no token of its own.
    #[test]
    fn a_served_start_fetches_attachments_with_no_token_and_is_not_refused() {
        let _held = tokens();
        let d = tehas_core::testdir::TestDir::new("work-attach-served");
        let (asked, seen) = (d.join("asked"), d.join("seen"));
        let console = d.join("console");
        let script = "#!/bin/sh\necho \"$*\" >>'{a}'\ncase \"$*\" in *--cycle*) echo ghs_cycle ;; label*) ;; *) echo ghs_app ;; esac\n";
        let script = script.replace("{a}", &asked.to_string_lossy());
        tehas_core::testing::write_exe(&console, script).unwrap();
        let attach = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$GH_TOKEN\" >'{}'\ngrep -q user-attachments/assets/1 || exit 3\n\
             [ -z \"${{GH_TOKEN:-}}\" ] || why='the child was given a token'\n\
             echo '{{\"api\":1,\"ok\":true,\"verb\":\"issue\",\"why\":\"'\"$why\"'\"}}'\n",
            seen.display()
        );
        fs::create_dir_all(d.join("libexec")).unwrap();
        tehas_core::testing::write_exe(d.join("libexec/attach"), attach).unwrap();
        let console = console.to_string_lossy().into_owned();
        std::env::set_var("GH_TOKEN", "ghs_inherited");
        assert_eq!(github_token(&console), 0);
        let w = tehas_ports::fake::World::new().ticket(7, |t| t.title("T"));
        crate::apply::world::set(&w);
        let ids = Default::default();
        let f = Files {
            home: d.path(),
            issue: 7,
            record: "",
            dir: &d.join("images"),
            inside: "/in",
            kept: &d.join("kept.json"),
            text_wait: 5,
            ids: &ids,
            handles: crate::apply::world::handles,
        };
        let answer = r#"{"body":"See https://github.com/user-attachments/assets/1"}"#;
        let got = fetch(&f, answer, &console);
        std::env::remove_var(sandbox::CYCLE_TOKEN);
        std::env::remove_var("GH_TOKEN");
        assert!(got.is_ok(), "the start was refused: {got:?}");
        assert_eq!(
            fs::read_to_string(&seen).unwrap(),
            "\n",
            "the child's GH_TOKEN"
        );
        let asks = fs::read_to_string(&asked).unwrap();
        assert!(
            !asks.lines().any(|l| l == "tehasbot adapter-token"),
            "{asks}"
        );
        assert!(
            w.wrote().is_empty(),
            "a start with no token wrote a comment"
        );
    }

    /// The start asks the app for the cycle's narrowed token and holds no GH_TOKEN.
    #[test]
    fn a_served_start_holds_no_app_token_and_keeps_the_cycle_token() {
        let _held = tokens();
        let d = tehas_core::testdir::TestDir::new("work-tokens");
        let asked = d.join("asked");
        let console = d.join("console");
        tehas_core::testing::write_exe(
            &console,
            format!(
                "#!/bin/sh\necho \"$*\" >>'{}'\ncase \"$*\" in *--cycle*) echo ghs_cycle ;; *) echo ghs_app ;; esac\n",
                asked.display()
            ),
        )
        .unwrap();
        let console = console.to_string_lossy().into_owned();
        let var = |k: &str| std::env::var(k).ok();
        std::env::set_var("GH_TOKEN", "ghs_inherited");
        assert_eq!(github_token(&console), 0);
        assert_eq!(var(sandbox::CYCLE_TOKEN).as_deref(), Some("ghs_cycle"));
        assert_eq!(var("GH_TOKEN"), None);
        let asks = fs::read_to_string(&asked).unwrap();
        assert_eq!(asks, "tehasbot adapter-token --cycle\n");
        std::env::remove_var("GH_TOKEN");
        std::env::remove_var(sandbox::CYCLE_TOKEN);
    }

    #[test]
    fn a_short_wait_is_one_to_four_digits() {
        let _held = crate::testenv::hold();
        std::env::set_var("TEHAS_TEST_SHORT_WAIT", "0");
        assert_eq!(short_wait("TEHAS_TEST_SHORT_WAIT", 60), 60);
        std::env::set_var("TEHAS_TEST_SHORT_WAIT", "12345");
        assert_eq!(short_wait("TEHAS_TEST_SHORT_WAIT", 60), 60);
        std::env::set_var("TEHAS_TEST_SHORT_WAIT", "7");
        assert_eq!(short_wait("TEHAS_TEST_SHORT_WAIT", 60), 7);
        std::env::remove_var("TEHAS_TEST_SHORT_WAIT");
        assert_eq!(short_wait("TEHAS_TEST_SHORT_WAIT", 60), 60);
    }

    /// A caps wait the start cannot read stops it with 78, before the
    /// store, the settings and any call: a valid value gives its seconds,
    /// an unset one the default.
    #[test]
    fn an_unreadable_caps_wait_refuses_the_start_before_any_call() {
        let _held = crate::testenv::hold();
        std::env::set_var("TEHAS_CAPS_WAIT", "0");
        assert_eq!(caps_wait_or_refuse(), Err(78), "zero is no wait");
        std::env::set_var("TEHAS_CAPS_WAIT", "5");
        assert_eq!(caps_wait_or_refuse(), Ok(5));
        std::env::remove_var("TEHAS_CAPS_WAIT");
        assert_eq!(caps_wait_or_refuse(), Ok(120), "unset waits the default");
    }

    /// The words of a failed cycle mint name the path the token was asked
    /// along, read through the one reader of the upstream setting, and
    /// never the token. (#4421 G2b)
    #[test]
    fn the_failed_cycle_mint_words_name_the_path_and_never_the_token() {
        let _held = tokens();
        std::env::remove_var("TEHAS_ADAPTER_UPSTREAM");
        assert_eq!(mint_path(), "the app");
        std::env::set_var("TEHAS_ADAPTER_UPSTREAM", "https://adapter.example.org");
        assert_eq!(mint_path(), "the upstream");
        let line = no_cycle_token(mint_path());
        assert!(line.contains("from the upstream"), "{line}");
        assert!(
            !line.contains("ghs_") && !line.contains("token: "),
            "{line}"
        );
        std::env::remove_var("TEHAS_ADAPTER_UPSTREAM");
        assert_eq!(no_cycle_token(mint_path()), no_cycle_token("the app"));
    }

    /// The upstream these laws name: a name only; the token command of
    /// the law reads it and answers along that path alone.
    const UPSTREAM: &str = "https://adapter.example.org";

    /// One `github_token` run in a child of this test binary, so its
    /// standard error and the environment it leaves are the law's to
    /// read whole: the child is `the_child_asks_for_the_cycle_token`,
    /// nothing without the marker. `asked` is what the token command
    /// saw, in the child's own environment.
    fn start_in_child(console: &Path, upstream: Option<&str>) -> (i32, String, String) {
        let d = tehas_core::testdir::TestDir::new("work-start-child");
        let said = d.join("said");
        let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
        cmd.args([
            "--exact",
            "work::tests::the_child_asks_for_the_cycle_token",
            "--nocapture",
        ])
        .env("TEHAS_WORK_LAW_CHILD", console)
        .env("TEHAS_WORK_LAW_OUT", &said)
        .env_remove(sandbox::CYCLE_TOKEN)
        .env_remove("GH_TOKEN")
        .env_remove("TEHAS_ADAPTER_UPSTREAM")
        .stdin(std::process::Stdio::null());
        if let Some(url) = upstream {
            cmd.env("TEHAS_ADAPTER_UPSTREAM", url);
        }
        let ran = cmd.output().expect("the child runs");
        (
            ran.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&ran.stderr).into_owned(),
            fs::read_to_string(&said).unwrap_or_default(),
        )
    }

    #[test]
    fn the_child_asks_for_the_cycle_token() {
        let console = match std::env::var("TEHAS_WORK_LAW_CHILD") {
            Ok(c) if !c.is_empty() => c,
            _ => return,
        };
        let rc = github_token(&console);
        let out = std::env::var("TEHAS_WORK_LAW_OUT").unwrap_or_default();
        let token = std::env::var(sandbox::CYCLE_TOKEN).unwrap_or_default();
        let _ = std::fs::write(&out, format!("token={token}"));
        std::process::exit(rc);
    }

    /// A cycle whose upstream mint fails does not start: `github_token`
    /// says 1, holds no cycle token, and its line names the path the
    /// token was asked along. With no upstream named, the same line
    /// names the app.
    #[test]
    fn a_failed_upstream_mint_names_the_upstream_and_starts_no_cycle() {
        let _held = tokens();
        let d = tehas_core::testdir::TestDir::new("work-mint-fail");
        let console = d.join("console");
        tehas_core::testing::write_exe(
            &console,
            "#!/bin/sh\ncase \"$*\" in *--cycle*) exit 1 ;; esac\necho ghs_app\n",
        )
        .unwrap();
        let (rc, err, said) = start_in_child(&console, Some(UPSTREAM));
        assert_eq!(rc, 1, "the start went through a failed mint");
        assert!(err.contains("no cycle token from the upstream"), "{err}");
        assert!(!said.contains("ghs_"), "a token stands: {said}");
        let (rc, err, said) = start_in_child(&console, None);
        assert_eq!(rc, 1, "the start went through a failed mint");
        assert!(err.contains("no cycle token from the app"), "{err}");
        assert!(!said.contains("ghs_"), "a token stands: {said}");
    }

    /// The fake token command of these laws answers the cycle ask only
    /// along the path that mints it: with an upstream named a good mint
    /// starts the cycle and the token it prints becomes the cycle's;
    /// with the mint held off, or with no upstream named, the cycle
    /// does not start and the line names the path.
    #[test]
    fn a_good_upstream_mint_starts_the_cycle_and_the_words_follow_the_path() {
        let _held = tokens();
        let d = tehas_core::testdir::TestDir::new("work-mint-good");
        let asked = d.join("asked");
        let fail = d.join("fail");
        tehas_core::testing::write_exe(
            d.join("console"),
            format!(
                "#!/bin/sh\necho \"$*\" >>'{}'\n\
                 case \"$*\" in\n\
                 \x20*--cycle*) [ -e '{}' ] && exit 1\n\
                 \x20[ -n \"$TEHAS_ADAPTER_UPSTREAM\" ] || exit 1\n\
                 \x20echo ghs_up ;;\n\
                 *) echo ghs_app ;;\n\
                 esac\n",
                asked.display(),
                fail.display()
            ),
        )
        .unwrap();
        let console = d.join("console");
        // A good mint starts the cycle with the token it printed, and
        // the served start asked the cycle alone.
        let (rc, _err, said) = start_in_child(&console, Some(UPSTREAM));
        assert_eq!(rc, 0, "the good upstream mint did not start the cycle");
        assert_eq!(said, "token=ghs_up");
        let asks = fs::read_to_string(&asked).unwrap();
        assert!(
            !asks.lines().any(|l| l == "tehasbot adapter-token"),
            "the served start made the host's own ask: {asks}"
        );
        // Held off, the line names the path the token was asked along.
        fs::write(&fail, "").unwrap();
        let (rc, err, said) = start_in_child(&console, Some(UPSTREAM));
        assert_eq!(rc, 1, "a held-off mint started the cycle");
        assert!(err.contains("no cycle token from the upstream"), "{err}");
        assert!(!said.contains("ghs_"), "a token stands: {said}");
        fs::remove_file(&fail).unwrap();
        // The very same console refuses the cycle ask with no upstream
        // named: the path matters, and the line says the app.
        let (rc, err, _said) = start_in_child(&console, None);
        assert_eq!(rc, 1, "a cycle started where no path mints the token");
        assert!(err.contains("no cycle token from the app"), "{err}");
    }

    /// The renewer renews by the very ask the start makes: its command
    /// is the token command with `--cycle`, its chain runs that ask as
    /// the start runs it, and along the upstream the ask is answered
    /// there alone.
    #[test]
    fn the_renewer_renews_by_the_ask_the_start_makes_under_the_upstream() {
        let _held = tokens();
        let d = tehas_core::testdir::TestDir::new("work-renewer-same");
        fs::create_dir_all(d.join("libexec")).unwrap();
        fs::create_dir_all(d.join("bin")).unwrap();
        let asked = d.join("asked");
        // The renewer program of the law: it records its argv and then
        // runs the command it was given with its arguments, once, the
        // way `tehas-cycle renew` does between its waits.
        tehas_core::testing::write_exe(
            d.join("libexec/tehas-cycle"),
            format!(
                "#!/bin/sh\necho \"$*\" >>'{}'\n\
                 cmd=\"\"\nargs=\"\"\n\
                 while [ $# -gt 0 ]; do\n\
                 \x20case \"$1\" in\n\
                 \x20--cmd) shift; cmd=\"$1\" ;;\n\
                 \x20--arg) shift; args=\"$args $1\" ;;\n\
                 \x20esac\n\
                 \x20shift\n\
                 done\n\
                 [ -n \"$cmd\" ] && $cmd $args >/dev/null 2>&1\n",
                asked.display()
            ),
        )
        .unwrap();
        // The token command of the law: it answers the cycle ask only
        // along the upstream, a marker holds it off, and it records
        // every ask it saw. The same file is the start's console.
        let fail = d.join("fail");
        tehas_core::testing::write_exe(
            d.join("bin/tehasbot"),
            format!(
                "#!/bin/sh\necho \"$*\" >>'{}'\n\
                 case \"$*\" in\n\
                 \x20*--cycle*) [ -e '{}' ] && exit 1\n\
                 \x20[ -n \"$TEHAS_ADAPTER_UPSTREAM\" ] || exit 1\n\
                 \x20echo ghs_up ;;\n\
                 *) echo ghs_app ;;\n\
                 esac\n",
                asked.display(),
                fail.display()
            ),
        )
        .unwrap();
        // The start, along the upstream, makes its ask of the same
        // command and words the renewer will chain to.
        let (rc, err, said) = start_in_child(&d.join("bin/tehasbot"), Some(UPSTREAM));
        assert_eq!(rc, 0, "the start asked another way: {err}");
        assert_eq!(said, "token=ghs_up");
        std::env::set_var("TEHAS_ADAPTER_UPSTREAM", UPSTREAM);
        let mut child = renewer(&d).expect("the renewer starts");
        let until = std::time::Instant::now() + std::time::Duration::from_secs(60);
        while fs::read_to_string(&asked)
            .unwrap_or_default()
            .matches("adapter-token --cycle")
            .count()
            < 2
            && std::time::Instant::now() < until
        {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = child.kill();
        let _ = child.wait();
        std::env::remove_var("TEHAS_ADAPTER_UPSTREAM");
        let asked = fs::read_to_string(&asked).expect("the renewer asked");
        // The renewer's own command names the token ask, and its chain
        // ran that very ask: the start made it once, the chain once
        // more, both along the upstream.
        assert!(
            asked.contains("adapter-token") && asked.contains("--cycle"),
            "the renewer asked another way: {asked}"
        );
        assert!(
            asked.matches("adapter-token --cycle").count() >= 2,
            "the chain did not renew by the start's ask: {asked}"
        );
        // Held off, the same path names itself in the start's refusal.
        fs::write(&fail, "").unwrap();
        let (rc, err, said) = start_in_child(&d.join("bin/tehasbot"), Some(UPSTREAM));
        assert_eq!(rc, 1, "a held-off mint started the cycle");
        assert!(err.contains("no cycle token from the upstream"), "{err}");
        assert!(!said.contains("ghs_"), "a token stands: {said}");
    }
}
