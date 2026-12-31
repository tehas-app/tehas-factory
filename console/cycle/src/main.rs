//! tehas-cycle: a cycle's start, its supervision and its report.
//!
//! Usage:
//!   tehas-cycle report <facts.json>   print the report of an ended cycle,
//!                                     as JSON, from the facts in the file
//!                                     (src/facts.rs) and the answers of
//!                                     GitHub it holds under "github"
//!   tehas-cycle report <issue> --attempt <n> --rc <n> --started <s>
//!       --signalled 0|1 --by <login> --how <how> --approval-at <s>
//!       --requeued 0|1 [--now <s>] --console <path> --status-cmd <path>
//!       [--status-arg <word>]...
//!                                     report an ended cycle, every GitHub
//!                                     write through the action journal, then
//!                                     what follows its end (src/apply.rs), as
//!                                     `cycle` does once tehas work is over
//!   tehas-cycle approved <issue> <attempt>
//!                                     print {at, how, driver} of the approval
//!                                     that attempt used, or null: read
//!                                     before cycle-end, which removes the
//!                                     record of a start that never ran
//!   tehas-cycle after <issue>         standard input holds, each word ended
//!                                     by a NUL as a status can pass what one
//!                                     argument may hold: --attempt <n>
//!       --started <s> --rc <n> --status <word> --step <step> --cap <cap> --park-reason <word>
//!       --failure-kind <word> --failure-cause <word> --provider 0|1
//!       --parked true|false --pr <url> --by <login> --how <how>
//!       --approved <json> --image <id> --image-built <time>
//!       --rukas-image <commit> --oom <n> --forks <n> --reason <text>
//!       --handoff-delivered true|false --signalled 0|1
//!       --workdir <dir> --console <path>
//!       --status-cmd <path>
//!                                     what follows a cycle's record, each
//!                                     step's failure a WARN line: the live
//!                                     view, the run and its end in the
//!                                     analytics, the workspace's build
//!                                     output, the status unless a signal
//!                                     stopped the cycle, and
//!                                     the next poll (src/after.rs). A flag
//!                                     with nothing to say may be left out
//!   tehas-cycle last-attempt <issue> <result.json> <workspace>
//!                                     the issue as GitHub's REST API answers
//!                                     it on standard input: what a cycle
//!                                     that ended at child-timeout:develop
//!                                     does with its body, as JSON
//!                                     {"action": "none"|"edit"|"repeat",
//!                                     "body": <the body to write>,
//!                                     "say": <a repeat's words for the park>}
//!                                     (src/last_attempt.rs)
//!   tehas-cycle cycle <issue> --work <path> [--work-arg <word>]...
//!       --status-cmd <path> [--status-arg <word>]... --console <path>
//!                                     tehasbot cycle, which the console execs
//!                                     with the settings loaded: the issue's
//!                                     lock, waited for 5 s (3 when another
//!                                     holds it), the start on record, what
//!                                     the number is, tehas work to its end and
//!                                     the report (src/supervise.rs). Exits as
//!                                     tehasbot cycle does
//!   tehas-cycle run <issue>           what tehas-cycle@.service starts:
//!                                     copy the install's code for this
//!                                     cycle and run tehasbot cycle from the
//!                                     copy (src/pin.rs)
//!   tehas-cycle pin plan <issue> <command> [args...]
//!                                     what the dispatcher starts a planning
//!                                     turn with: the same copy, and run
//!                                     bin/tehas <command> of it with the args
//!   tehas-cycle clock now             print the seconds of the monotonic
//!                                     clock: seconds since boot, read from
//!                                     the first number of /proc/uptime
//!                                     (src/clock.rs)
//!   tehas-cycle clock mark <file>     write that number into <file>, for
//!                                     the mark of a cycle's start and the
//!                                     mark of its last log growth
//!   tehas-cycle clock check <file> --limit <s> --stall <s> --since <s>
//!                                     <file> holds the mark of the start and
//!                                     <s> after --since is a number from
//!                                     `clock now`, the mark of the last growth
//!                                     of the cycle's logs: print `ok`,
//!                                     `stalled` or `over` and exit 0, 1 or 2.
//!                                     The limit is counted before the stall.
//!                                     A mark that is missing or not a number,
//!                                     or a time that would go backwards,
//!                                     prints `unknown` and exits 3: nothing
//!                                     is stopped on a guess. It reads no wall
//!                                     clock, so a VM that was saved is not
//!                                     counted against a cycle
//!   tehas-cycle private <models.json> <email>
//!                                     the names a mask hides, two lines each:
//!                                     `--private` and the name, for a command
//!                                     to read into its arguments
//!   tehas-cycle renew --cmd <path> [--arg <word>]... --every <s> --retry <s>
//!                     [--parent <pid>]
//!                                     the renewer of a cycle's GitHub token:
//!                                     run <path> with the words of --arg, in
//!                                     their order, with its output discarded,
//!                                     wait --every seconds after a success
//!                                     and --retry after a failure, and say
//!                                     one line on standard error for each
//!                                     failure, never the command's output
//!                                     (src/renew.rs). One run of <path> is
//!                                     stopped after 60 seconds, its group
//!                                     sent TERM and then KILL, and counted
//!                                     a failure. It ends 0 on TERM, at once
//!                                     even while <path> runs, and within a
//!                                     second once its parent is not <pid>
//!                                     (its parent at start when not given).
//!   tehas-cycle finish <issue> --home <dir> --repo <owner/name> --default <branch>
//!       --reason <text>
//!                                     the factory opens the draft pull
//!                                     request of a stopped cycle: the kept
//!                                     workspace `<home>/work/<name>-<issue>`,
//!                                     its branch `feature/issue-<issue>-*`
//!                                     or `lean/issue-<issue>`
//!                                     rebased onto `origin/<branch>` in a
//!                                     temporary worktree, pushed as
//!                                     `finish/issue-<issue>`, and opened with
//!                                     `gh pr create --draft`. The workspace and
//!                                     its branch never move. It prints the URL,
//!                                     or one line on standard error and exits 1
//!                                     for a refusal that changed nothing, or
//!                                     78 when TEHAS_ALLOWED_LABELERS names no
//!                                     account or the ids under --home cannot
//!                                     be read (src/finish.rs)
//!   tehas-cycle caps unsupported <flags> <names> [<features>]
//!                                     the image's --capabilities answer on
//!                                     standard input, as every caps verb
//!                                     takes it: what it does not support,
//!                                     one line each (src/caps.rs). <flags>
//!                                     are the arguments of the lean driver's
//!                                     verb, which this verb asks of
//!                                     the image, <names> the
//!                                     inputs, <features> the features, each
//!                                     space separated. Exits 1 on an answer
//!                                     that cannot be read
//!   tehas-cycle caps expired <workarounds>
//!                                     which NAME@VERSION entries the image's
//!                                     pi-rukas no longer needs, one line each
//!   tehas-cycle caps mode <feature>   how tehas gets a feature: `native`,
//!                                     `polyfill` when lib/polyfill-<feature>.sh
//!                                     stands beside this program's libexec/,
//!                                     or `off`. `error` and exit 1 on an
//!                                     answer that cannot be read, `off` and
//!                                     exit 1 on no feature name
//!   tehas-cycle caps reads-images     1 when the runner reads the image
//!                                     manifest tehas writes, else 0
//!   tehas-cycle runner outcome <result> <issue>
//!                                     the issue's entry of a schema 5 result
//!                                     as one JSON object. Exits 4 when there
//!                                     is none, 2 when the file or the number
//!                                     cannot be read
//!   tehas-cycle runner progress <ndjson> [<result> <issue>]
//!                                     the summary of a run, one JSON object:
//!                                     what state/cycles/<issue>.progress.json
//!                                     holds (src/progress.rs)
//!   tehas-cycle runner error-only <result>
//!                                     exit 0 when <result> is a schema 5
//!                                     result with no issue entry at all
//!   tehas-cycle runner run <ndjson> <issue>
//!                                     three lines of a run log: the last
//!                                     step started, the branch of its last
//!                                     push when it is the issue's, and
//!                                     `whole` or, past 200 KB read from its
//!                                     end, `truncated`. Exits 1 with nothing
//!                                     printed when <issue> is no number or
//!                                     the log is no file it can read
//!   tehas-cycle sandbox limits <who> <what>
//!                                     one systemctl and one docker info: the
//!                                     14 limit words, the 10 security words,
//!                                     NUL separated. Without a usable slice
//!                                     one line on standard error
//!                                     that starts with <who>, and exit 78;
//!                                     <what> names what does not start
//!   tehas-cycle sandbox table         the rows of the containers tehas work
//!                                     starts, for the table of runs
//!   tehas-cycle sandbox retry <host>  the provider retry a container's Pi runs
//!                                     with, as one line
//!   tehas-cycle sandbox smoke-run <image> <uid>
//!                                     one offline lean work turn in <image>,
//!                                     at most 40 s, for
//!                                     `host/sandbox/build.sh` before it moves
//!                                     the uid tag, then vipune
//!                                     as <uid> on one CPU of a cpuset. Prints
//!                                     `answered`, `crashed`, `silent` or
//!                                     `noisy`. Exit 0 only for a lean turn
//!                                     that reached its own end with a result
//!                                     document and a vipune that
//!                                     wrote nothing to stderr; 64 for a uid
//!                                     that is not a number
//!   tehas-cycle sandbox verify <limit words>
//!                                     how many runs of the gate one container
//!                                     runs at once. Exit 1 with nothing
//!                                     printed when the words have no quota or
//!                                     ceiling
//!   tehas-cycle push-probe --console <path> | --clean
//!                                     what tehasbot push-probe runs: a start's
//!                                     push check for no issue. 0 the sandbox
//!                                     can push, 1 another probe runs, 3 it
//!                                     cannot push, 78 it could not be asked.
//!                                     --clean removes what a killed one left
//!                                     (src/push_probe.rs)
//!   tehas-cycle work <issue> --console <path> [--restart] [--driver lean|classic]
//!                                     tehas work, which the console execs
//!                                     with the settings loaded: the issue's
//!                                     lock, or the one tehasbot cycle handed
//!                                     down (5 when another holds it), the
//!                                     start held to its approval, the issue's files, the
//!                                     workspace, the container watched to its
//!                                     end and the cycle's notes
//!                                     (src/work.rs). Exits as tehas work does
//!   tehas-cycle index [--before-cycle]
//!                                     tehas index, which the console execs
//!                                     with the settings loaded: the run
//!                                     below at the tip of the product's
//!                                     branch the checkout last fetched; 78
//!                                     for a checkout of another repository
//!                                     or a branch it does not know
//!   tehas-cycle index <branch> <commit> [--before-cycle]
//!                                     one run of the code indexer at <commit>,
//!                                     the tip of <branch>, under
//!                                     state/index.lock, which its docker
//!                                     client inherits (src/index.rs). 3 when
//!                                     another run holds it. Exit 0, 1, 3, 78
//!                                     as tehas index says
//!   tehas-cycle index table           its row of the table of runs
//!   tehas-cycle -h|--help             print this text
//!
//! last-attempt reads what it is given and changes nothing.
//!
//! run hardlinks $TEHAS_HOME's bin/, libexec/ and lib/ into
//! $TEHAS_HOME/run/cycle-<issue>-<pid>/, removes the copies of processes that
//! are gone, and execs <copy>/bin/tehasbot cycle <issue>. A copy it cannot make is said on standard error and the install's
//! tehasbot runs instead. It returns only when neither could be run. pin plan
//! does the same under $TEHAS_HOME/run/plan-<issue>-<pid>/.
//!
//! The work, cycle, report and finish verbs take their ports from the
//! operator's adapter only where the adapter host is installed and the
//! host's own units give the verb its socket directory: the adapter is on
//! and the verb's home holds `tehas-adapter` in its libexec directory,
//! where install.sh puts it. The units give it where the plugin part is
//! installed (`bootstrap.sh plugins <user>` writes the drop in); elsewhere
//! they give none. A verb whose preflight kept no site opens no handle,
//! and its steps stop with the words they already have for it. The ports
//! come over the cycle caller's own socket
//! (console/adapter-api, 10.5): the realm question is asked on the bare
//! connection when the verb starts, and a host that is down, silent or
//! unreadable stops the command there, with no request of its own sent and
//! no write handle asked anywhere.
//!
//! cycle and report <issue> read $TEHAS_HOME, TEHAS_REPO and TEHAS_WORK_DIR
//! from the environment, as tehas_load leaves them, what after reads, and
//! TEHAS_CYCLE_RETRY_WAIT and TEHAS_CYCLE_STOP_GH_WAIT; they call gh and the
//! store.
//!
//! after and approved read $TEHAS_HOME, TEHAS_ANALYTICS, TEHAS_ANALYTICS_WAIT,
//! TEHAS_CLEAN_DIRS and TEHAS_SCRATCH_DIR.
//!
//! Exit: 0 it printed or kept its answer; 70 report: the end of the cycle, or
//! the record of its failed GitHub step, is not on record; 1 what it reads could not be
//! read, said on standard error, or run could not exec, or `clock check` said
//! `stalled`, or `finish` refused, or a caps or runner verb said no as above;
//! 2 `clock check` said `over`; 3 `clock check` said `unknown`; 64 an argument
//! it does not know; 78 run without an absolute TEHAS_HOME, or `finish` with
//! a TEHAS_ALLOWED_LABELERS that names no account or ids under --home that
//! cannot be read, or a work, cycle, report or finish verb whose operator's
//! adapter host is installed, its socket directory is given, and it is
//! empty, not readable as text, or cannot be reached, or `finish` whose code
//! host remote is refused.
//!
//! finish is asked the whole of its words and reads no setting of its own, so it
//! takes no TEHAS_HOME: part 2's poll step, the only caller today, passes the
//! four it needs. Its reason is one argument and never a file of the asker's.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tehas_core::cycle_notes::Note;
use tehas_core::driver::Driver;
use tehas_core::home::{Home, State};
use tehas_cycle::after::{self, After};
use tehas_cycle::host::Start;
use tehas_cycle::last_attempt::{self, Action};
use tehas_cycle::loose::Node;
use tehas_cycle::report::{last_attempts, to_json, Given};
use tehas_cycle::{apply, finish, lock, pin, progress, push_probe, renew, report};
use tehas_cycle::{caps, clock, events, index, runner, sandbox, supervise, work, Facts};

fn usage() -> String {
    include_str!("main.rs")
        .lines()
        .skip(2)
        .take_while(|l| l.starts_with("//!"))
        .map(|l| l.trim_start_matches("//!").strip_prefix(' ').unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

fn wrong(args: &[String]) -> ! {
    eprintln!(
        "tehas-cycle: unknown invocation: {}\n\n{}",
        args.join(" "),
        usage()
    );
    std::process::exit(64);
}

fn fail(e: String) -> ! {
    eprintln!("tehas-cycle: {e}");
    std::process::exit(1);
}

fn issue(s: &str, args: &[String]) -> u64 {
    s.parse()
        .ok()
        .filter(|n| *n > 0)
        .unwrap_or_else(|| wrong(args))
}

/// The cycle's mark on this process: set first, while the process is
/// still single-threaded, so every program it starts carries it, by
/// every road (the status pass, the console's commands, the attachment
/// checker, the token renewer, git, docker and the rest). A caller of
/// those that would ride the console's socket rides the cycles' instead
/// (`tehas_adapter_api::sockets::console_cycle_or_dispatch`), and counts with the
/// cycles'. The one start that closes its environment, the checker's,
/// sets the mark again after the close (src/gives.rs). A mark the cycle
/// was started with of any other word is replaced, never passed on.
fn mark_the_cycles() {
    use tehas_adapter_api::sockets::{Socket, CYCLE_MARK};
    std::env::set_var(CYCLE_MARK, Socket::Cycle.name());
}

fn main() {
    mark_the_cycles();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let home = PathBuf::from(std::env::var("TEHAS_HOME").unwrap_or_default());
    match a.as_slice() {
        ["-h" | "--help"] => tehas_core::outln!("{}", usage()),
        ["report", file] => print_report(file),
        ["index", "table"] => tehas_core::outln!("{}", index::table()),
        ["push-probe", "--clean"] => {
            let _held = one_run(
                &home,
                State::PushProbeLock,
                tehas_core::exit::FAILED,
                "tehasbot push-probe: another push probe runs, nothing was removed",
            );
            push_probe::clean(&home);
        }
        ["push-probe", "--console", console] => {
            let _held = one_run(
                &home,
                State::PushProbeLock,
                tehas_core::exit::FAILED,
                "tehasbot push-probe: another push probe runs, nothing was asked",
            );
            std::process::exit(push_probe::run(&home, console).into())
        }
        ["index"] => index_verb(&home, || index::here(false)),
        ["index", "--before-cycle"] => index_verb(&home, || index::here(true)),
        ["index", branch, base] => index_verb(&home, || index::main(branch, base, false)),
        ["index", branch, base, "--before-cycle"] => {
            index_verb(&home, || index::main(branch, base, true))
        }
        ["sandbox", ..] => match sandbox::main(&args[1..]) {
            Some(status) => std::process::exit(status),
            None => wrong(&args),
        },
        ["last-attempt", n, result, workspace] => {
            last_attempt(issue(n, &args), result, Path::new(workspace))
        }
        ["approved", n, attempt] => {
            let attempt = attempt
                .parse()
                .ok()
                .filter(|a| *a > 0)
                .unwrap_or_else(|| wrong(&args));
            tehas_core::outln!("{}", after::approved(&home, issue(n, &args), attempt));
        }
        ["after", n] => after_verb(&home, issue(n, &args), &args),
        ["report", n, rest @ ..] if !rest.is_empty() => {
            let start = start(issue(n, &args), &args, rest);
            if start.console.is_empty() || start.status_cmd.is_empty() {
                wrong(&args);
            }
            // What the end removes wants the issue's lock. A report by itself takes it.
            // Where it cannot, the end says so and leaves the folders: the report is
            // owed all the same.
            let path = Home::new(&home).cycle_note(start.issue, Note::Lock);
            let own = !lock::held_here(&path);
            let held = own.then(|| lock::take(&path, Duration::ZERO));
            let held = held.and_then(|taken| taken.ok().flatten());
            if let Some(f) = &held {
                lock::hand_down(f).unwrap_or_else(|e| fail(e));
            }
            ports_start(&home);
            std::process::exit(apply::run(&home, &start, handles));
        }
        ["clock", "now"] => {
            if clock::print_now(clock::boot_seconds).is_none() {
                fail("the clock could not be read".to_string());
            }
        }
        ["clock", "mark", file] => {
            clock::mark(Path::new(file), clock::boot_seconds).unwrap_or_else(|e| fail(e));
        }
        ["clock", "check", file, rest @ ..] => {
            let mut limit = None;
            let mut stall = None;
            let mut since = None;
            let secs = |v: &str| v.parse::<u64>().unwrap_or_else(|_| wrong(&args));
            let mut it = rest.iter();
            while let Some(flag) = it.next() {
                let v = it.next().unwrap_or_else(|| wrong(&args));
                match *flag {
                    "--limit" => limit = Some(secs(v)),
                    "--stall" => stall = Some(secs(v)),
                    "--since" => since = Some(secs(v)),
                    _ => wrong(&args),
                }
            }
            let (Some(limit), Some(stall), Some(since)) = (limit, stall, since) else {
                wrong(&args)
            };
            let v = clock::check(Path::new(file), limit, stall, since, clock::boot_seconds);
            tehas_core::outln!("{}", v.word());
            std::process::exit(i32::from(v.exit()));
        }
        ["run", n] => {
            let n = issue(n, &args);
            pinned(
                &home,
                "cycle",
                n,
                "bin/tehasbot",
                &["cycle", &n.to_string()],
            )
        }
        ["pin", "plan", n, program, rest @ ..] => {
            let n = issue(n, &args);
            if program.is_empty() || program.contains('/') || program.starts_with('.') {
                wrong(&args);
            }
            let mut words = vec![*program];
            words.extend_from_slice(rest);
            pinned(&home, "plan", n, "bin/tehas", &words)
        }
        ["renew", rest @ ..] => {
            let mut cmd = None;
            let mut words = Vec::new();
            let mut every = None;
            let mut retry = None;
            let mut parent = None;
            let secs = |v: &str| v.parse::<u64>().unwrap_or_else(|_| wrong(&args));
            let mut it = rest.iter();
            while let Some(flag) = it.next() {
                let v = it.next().unwrap_or_else(|| wrong(&args));
                match *flag {
                    "--cmd" => cmd = Some(PathBuf::from(v)),
                    "--arg" => words.push(v.to_string()),
                    "--every" => every = Some(secs(v)),
                    "--retry" => retry = Some(secs(v)),
                    "--parent" => parent = Some(v.parse::<u32>().unwrap_or_else(|_| wrong(&args))),
                    _ => wrong(&args),
                }
            }
            let (Some(cmd), Some(every), Some(retry)) = (cmd, every, retry) else {
                wrong(&args)
            };
            let parent = parent.unwrap_or_else(std::os::unix::process::parent_id);
            renew_verb(&cmd, &words, every, retry, parent);
        }
        ["finish", n, rest @ ..] => finish_verb(issue(n, &args), &args, rest),
        ["caps", rest @ ..] => caps_verb(rest, &args),
        ["runner", "outcome", result, n] => outcome_verb(result, n),
        ["runner", "progress", log] => {
            tehas_core::outln!("{}", progress::summary(Path::new(log), None))
        }
        ["runner", "progress", log, result, n] => tehas_core::outln!(
            "{}",
            progress::summary(
                Path::new(log),
                n.parse().ok().map(|n| (Path::new(*result), n))
            )
        ),
        ["runner", "error-only", result] => {
            let text = std::fs::read(result).unwrap_or_default();
            let only = progress::error_only(&String::from_utf8_lossy(&text));
            std::process::exit(i32::from(!only));
        }
        ["cycle", n, rest @ ..] => cycle_verb(&home, issue(n, &args), &args, rest),
        ["work", n, rest @ ..] => work_verb(&home, issue(n, &args), &args, rest),
        ["runner", "run", log, n] => match runner::run_log(Path::new(log), n) {
            Some(r) => tehas_core::outln!("{}\n{}\n{}", r.step, r.branch, r.read),
            None => std::process::exit(1),
        },
        ["private", models, email] => {
            for name in tehas_core::mask::host_names(models, email) {
                tehas_core::outln!("--private\n{name}");
            }
        }
        _ => wrong(&args),
    }
}

/// One run of the indexer under state/index.lock, which its docker client
/// inherits: a client that outlives the run still writes the index.
fn index_verb(home: &Path, run: impl FnOnce() -> u8) -> ! {
    let _held = one_run(home, State::CodeIndexLock, tehas_core::exit::NO, "tehas index: another index run holds its lock, nothing was indexed; run it again in a moment");
    std::process::exit(run().into());
}

/// The lock of a program that runs once at a time, taken now and handed down.
/// When another run holds it `busy` is said and the program ends with `rc`.
fn one_run(home: &Path, which: State, rc: u8, busy: &str) -> std::fs::File {
    let home = Home::new(home);
    let _ = std::fs::create_dir_all(home.state_dir());
    let held = match lock::take(&home.state(which), Duration::ZERO) {
        Ok(Some(f)) => f,
        Ok(None) => {
            eprintln!("{busy}");
            std::process::exit(i32::from(rc))
        }
        Err(e) => fail(e),
    };
    lock::hand_down(&held).unwrap_or_else(|e| fail(e));
    held
}

/// The words of a cycle's supervision. The store is asked for before the
/// lock is opened, and the lock is waited for up to five seconds: a second
/// start of the same issue is 3.
fn cycle_verb(home: &Path, n: u64, args: &[String], rest: &[&str]) -> ! {
    let mut g = supervise::Given {
        issue: n,
        work: String::new(),
        work_args: Vec::new(),
        status_cmd: String::new(),
        status_args: Vec::new(),
        console: String::new(),
        handles,
        merge_at,
        served: false,
    };
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        let v = it.next().unwrap_or_else(|| wrong(args)).to_string();
        match *flag {
            "--work" => g.work = v,
            "--work-arg" => g.work_args.push(v),
            "--status-cmd" => g.status_cmd = v,
            "--status-arg" => g.status_args.push(v),
            "--console" => g.console = v,
            _ => wrong(args),
        }
    }
    if g.work.is_empty() || g.status_cmd.is_empty() || g.console.is_empty() {
        wrong(args);
    }
    if !work::store_ready(home) {
        after::log("ERROR: the state store is not installed (run install.sh)");
        std::process::exit(78);
    }
    ports_start(home);
    g.served = served();
    let cycles = Home::new(home).cycles_dir();
    let _ = std::fs::create_dir_all(&cycles);
    let _ = std::fs::create_dir_all(home.join("logs"));
    // tehas work and the docker client it starts inherit this lock. If this
    // process is killed outright the place stays taken until they are gone too.
    let lock = Home::new(home).cycle_note(n, Note::Lock);
    let held = match lock::take(&lock, Duration::from_secs(5)) {
        Ok(Some(f)) => f,
        Ok(None) => {
            after::log(&format!("a cycle for #{n} is already running"));
            std::process::exit(3)
        }
        Err(e) => fail(e),
    };
    lock::hand_down(&held).unwrap_or_else(|e| fail(e));
    let raised = events::wiring();
    std::process::exit(supervise::run(home, &g, &raised));
}

/// Whether the verb takes the operator's adapter host: only where it is
/// installed and the host's own units give the verb its socket directory;
/// otherwise it keeps no site and its steps stop with the ports' own
/// refusal (`tehas_core::features::adapter_host_in`).
fn adapter_on(lookup: &dyn Fn(&str) -> Option<String>, home: &Path) -> bool {
    tehas_core::features::adapter_host_in(lookup, Some(home))
}

/// The command's 78 where the usage line is no help: the operator's
/// adapter, which the command was told to read its ports from and cannot
/// reach. Nothing was written: the realm question went on the bare
/// connection and came back with no answer.
fn stop(why: &str) -> ! {
    eprintln!("tehas-cycle: {why}");
    std::process::exit(78);
}

/// The site the operator's adapter gave at the verb's preflight, kept for
/// the process. The wiring below opens every handle from this one site,
/// so the answer of the one realm question serves them all instead of a
/// connection and a realm question per handle. A test of the served path
/// puts its own site here, under `ADAPTER_TEST` with the assertions that
/// depend on it.
static OPERATOR: std::sync::Mutex<Option<Arc<dyn tehas_ports::Site>>> = std::sync::Mutex::new(None);

/// The cycle caller's site over the socket directory the operator gives in
/// the environment (10.6, `Socket::Cycle`). The realm question is the
/// preflight, asked on the bare connection before any handle opens: `Err`
/// names a host that is down, silent or unreadable. Its writes are pinned
/// by the id on record under `home` (#3437).
fn adapter_site(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: &Path,
) -> Result<Arc<dyn tehas_ports::Site>, String> {
    tehas_adapter_api::operator::connect_with(
        lookup,
        tehas_adapter_api::sockets::Socket::Cycle,
        tehas_core::call::project_pin(home),
        // The bot id on record: the host reads the factory's own account
        // by it.
        tehas_core::accounts::bot(home).1,
        cycle_lender(lookup),
    )
    .map(|site| Arc::new(site) as Arc<dyn tehas_ports::Site>)
    .map_err(|down| down.why)
}

/// The cycle supervisor's lender (10.4): on the upstream path the
/// stamping lender, which stamps the Cycle socket's scope word and the
/// addresses the factory resolved for the upstream's host, and lends no
/// token; on the direct path the entry's lender: the supervisor cannot
/// reach the app's mint, which is ops'. The law in the tests below
/// reads the scope this one function gives, so a wrong socket at the
/// connect site goes red.
fn cycle_lender(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    tehas_adapter_api::stamp::lender(tehas_adapter_api::sockets::Socket::Cycle, lookup).or_else(
        || {
            tehas_adapter_api::direct::lender(
                tehas_core::features::release_entry_hosts(),
                cycle_token(lookup),
                &|why| eprintln!("tehas-cycle: {why}, so the supervisor dials no host"),
            )
        },
    )
}

/// The supervisor's token half of the direct arm: the host's own row asked
/// of the console of this host, through the one lender of the holder, as the
/// dispatcher asks it. The supervisor labels and comments, which the
/// cycle's row may not: that row is the container's, asked in work.rs.
fn cycle_token(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    Some(tehas_cycle::forge::held(
        tehas_core::token_ask::Row::Host,
        lookup,
    ))
}

/// The operator's adapter, asked before the verb's work: the realm question
/// goes on the bare connection here and the site is kept for the wiring
/// below; a host that is down, silent or unreadable is the `Err` the verb
/// stops on with 78, with no request of its own sent and no write handle
/// asked anywhere. On the direct path it keeps no site, and under a test's
/// gh stub it asks the environment for the stub alone.
fn preflight(lookup: &dyn Fn(&str) -> Option<String>, home: &Path) -> Result<(), String> {
    if !adapter_on(lookup, home) {
        return Ok(());
    }
    let site = adapter_site(lookup, home)?;
    *OPERATOR.lock().unwrap() = Some(site);
    Ok(())
}

/// What the verbs start their ports on: the operator's preflight where the
/// adapter host is installed and its socket directory given. The same
/// question serves the whole process, asked before the verb's first write.
/// `home` is the one the verb's sites are pinned by and the adapter host is
/// looked for in.
fn ports_start(home: &Path) {
    if let Err(why) = preflight(&tehas_core::features::env_lookup, home) {
        stop(&format!("the adapter is not reachable: {why}"));
    }
}

/// Whether the verb's preflight kept the operator's site, which then serves
/// its ports and the start holds no app GH_TOKEN. The cycle token is still
/// minted. The attach fetch runs with no token, a named limit until it moves
/// to the ports.
fn served() -> bool {
    OPERATOR.lock().unwrap().is_some()
}

/// The site the wiring opens its handles on: the operator's, when the
/// verb's preflight kept it. The wiring builds no site of its own and
/// hands no runner: the operator runs the gh it holds, under the bounds it
/// serves, so the caller's bound and the relay's token go unused there. A
/// run whose preflight kept none gets the one refused outcome: its steps
/// stop with the words they already have for a handle that cannot be made.
fn ports_site() -> tehas_ports::Got<Arc<dyn tehas_ports::Site>> {
    match OPERATOR.lock().unwrap().clone() {
        Some(site) => Ok(site),
        None => Err(tehas_ports::Outcome::Refused(
            tehas_ports::Refusal::Unsupported,
        )),
    }
}

/// The relay's blueprints write handle, from the operator's site: no token
/// of the relay crosses the socket. Its calls end by `until`.
fn writes(
    _home: &Path,
    _repo: &str,
    until: tehas_ports::At,
) -> tehas_ports::Got<Box<dyn tehas_ports::BlueprintWrites>> {
    use tehas_ports::{Actor, Caller, Scope, Site};
    let site = ports_site()?.until(until);
    let writes: Box<dyn tehas_ports::BlueprintWrites> =
        site.blueprint_writes(&Actor::Ours(Scope::Full), Caller::new("relay"))?;
    Ok(writes)
}

/// The host a finish run asks, from a `PATH` value: git is the one lookup,
/// whatever the preflight kept. The tool of the command line client is
/// wanted nowhere: the preflight's site answers the rest through the ports,
/// and a call that names the tool is refused by the host itself. The push
/// keeps the host's git credential.
fn finish_host(path: &str, reader: finish::sender::Sandbox) -> Result<finish::Live, String> {
    finish::Live::on_path(path, reader)
}

/// What a finish asks of the code host, from the operator's site acting as
/// the factory's account; the finish's bound is the operator's to keep. The
/// run's own accounts, the ids under --home, count the open pull requests.
fn finish_ports(
    home: &Path,
    accounts: tehas_core::accounts::Accounts,
) -> tehas_ports::Got<finish::Ports> {
    use tehas_ports::{Actor, Caller, Scope, Site};
    let id = tehas_core::accounts::bot(home).1;
    let site = ports_site()?;
    let (by, c) = (Actor::Ours(Scope::Full), Caller::new("finish"));
    Ok(finish::Ports {
        code_host: site.code_host(&by, c)?,
        writes: site.code_host_writes(&by, c)?,
        accounts,
        bot_id: id,
    })
}

/// The handles a cycle's report writes through, from the operator's site.
/// Their calls end `bound` from now: the deadline goes with each call to the
/// host. A bound at or past the host's own of one call names no deadline,
/// since each call ends by the host's and the handles serve the next one.
fn handles(
    _home: &Path,
    _repo: &str,
    bound: Duration,
) -> tehas_ports::Got<tehas_cycle::apply::Handles> {
    handles_on(ports_site()?, bound)
}

/// The handles the start of `tehas work` reads its issue and comments
/// through, as [`handles`] makes them, save that what a first open pays
/// once, the connection, the addresses of the names and the token, is paid
/// before `bound` begins: on a view of the host's own bound, which the view
/// of `bound` is made of and takes its names from. That open only
/// prepares, so its failure is left to the handles.
fn start_handles(
    _home: &Path,
    _repo: &str,
    bound: Duration,
) -> tehas_ports::Got<tehas_cycle::apply::Handles> {
    use tehas_adapter_api::caller::SERVED_CALL_CAP;
    use tehas_ports::{Actor, At, Caller, Scope, Site};
    let mut site = ports_site()?;
    if bound < SERVED_CALL_CAP {
        let cap = i64::try_from(SERVED_CALL_CAP.as_secs()).unwrap_or(i64::MAX);
        site = site.until(At::new(tehas_core::time::now() + cap + 1));
        drop(site.blueprints(&Actor::Ours(Scope::Full), Caller::new("report")));
    }
    handles_on(site, bound)
}

fn handles_on(
    mut site: Arc<dyn tehas_ports::Site>,
    bound: Duration,
) -> tehas_ports::Got<tehas_cycle::apply::Handles> {
    use tehas_ports::{Actor, At, Caller, Scope, Site};
    if bound < tehas_adapter_api::caller::SERVED_CALL_CAP {
        // A deadline is whole seconds: the one begun is not taken off.
        let secs = i64::try_from(bound.as_secs()).unwrap_or(i64::MAX);
        site = site.until(At::new(tehas_core::time::now() + secs + 1));
    }
    let (by, c) = (Actor::Ours(Scope::Full), Caller::new("report"));
    let writes: Box<dyn tehas_ports::Writes> = if tehas_core::read_only::on() {
        Box::new(tehas_ports::ReadOnly)
    } else {
        Box::new(tehas_ports::Writer {
            tickets: site.ticket_writes(&by, c)?,
            blueprints: site.blueprint_writes(&by, c)?,
            code_host: site.code_host_writes(&by, c)?,
        })
    };
    Ok(tehas_cycle::apply::Handles {
        writes,
        tickets: site.tickets(&by, c)?,
        blueprints: site.blueprints(&by, c)?,
        code_host: site.code_host(&by, c)?,
        board: site.board(&by, c)?,
    })
}

/// The site's time of a merged change, asked of the code-host port: one
/// question for the one number. The raise of `change.merged` asks it once
/// for the merged line, and falls back to the line's end when it answers
/// nothing.
fn merge_at(home: &Path) -> Box<dyn FnMut(tehas_ports::ChangeNo) -> Option<tehas_ports::At>> {
    let repo = std::env::var("TEHAS_REPO").unwrap_or_default();
    // The very handles the report writes through: a cycle holds one set of
    // runner settings, and a read that cannot even be wired answers nothing.
    let mut h = match handles(home, &repo, Duration::from_secs(30)) {
        Ok(h) => h,
        Err(_) => return Box::new(|_| None),
    };
    Box::new(move |no| apply::merge_time(&mut *h.code_host, no))
}

/// The words of tehas work.
fn work_verb(home: &Path, n: u64, args: &[String], rest: &[&str]) -> ! {
    let mut g = work::Given {
        issue: n,
        restart: false,
        driver: None,
        console: String::new(),
        writes,
        handles: start_handles,
        site: ports_site,
        served: false,
    };
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        match *flag {
            "--restart" => g.restart = true,
            "--driver" => {
                let word = it.next().unwrap_or_else(|| wrong(args));
                // The word stays in the usage as an inert name, and asking
                // for it at the flag is what the operator sees.
                if *word == tehas_core::driver::CLASSIC_WORD {
                    eprintln!(
                        "tehas work: --driver is classic and lean has been the only driver since 2.4: take --driver out or pass --driver lean"
                    );
                    std::process::exit(64)
                }
                g.driver = Some(Driver::named(word).unwrap_or_else(|| {
                    eprintln!("tehas work: --driver takes lean or classic, not {word}");
                    std::process::exit(64)
                }));
            }
            "--console" => g.console = it.next().unwrap_or_else(|| wrong(args)).to_string(),
            _ => wrong(args),
        }
    }
    if g.console.is_empty() || !home.is_absolute() {
        wrong(args);
    }
    ports_start(home);
    g.served = served();
    // Under tehasbot cycle the lock comes down already held. Taken here, it is
    // handed down: every program of the cycle, the docker client among them,
    // holds it, so a run by hand and the unit's cycle never share a workspace.
    let path = Home::new(home).cycle_note(n, Note::Lock);
    let _ = std::fs::create_dir_all(Home::new(home).cycles_dir());
    let _held = if lock::held_here(&path) {
        None
    } else {
        match lock::take(&path, Duration::ZERO) {
            Ok(Some(f)) => {
                lock::hand_down(&f).unwrap_or_else(|e| fail(e));
                Some(f)
            }
            Ok(None) => {
                eprintln!("tehas work: a cycle for #{n} is running, not starting another");
                std::process::exit(i32::from(tehas_core::exit::work::BUSY))
            }
            Err(e) => fail(e),
        }
    };
    std::process::exit(work::run(home, &g));
}

/// The start and end of a cycle, as tehas-cycle holds them.
fn start(n: u64, args: &[String], rest: &[&str]) -> Start {
    let mut start = Start {
        issue: n,
        attempt: 0,
        rc: 0,
        started: 0,
        signalled: false,
        by: String::new(),
        how: String::new(),
        approval_at: String::new(),
        requeued: false,
        attention: false,
        now: None,
        console: String::new(),
        status_cmd: String::new(),
        status_args: Vec::new(),
        stop: None,
    };
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        let v = it.next().unwrap_or_else(|| wrong(args)).to_string();
        let num = |v: &str| v.parse::<i64>().unwrap_or_else(|_| wrong(args));
        match *flag {
            "--attempt" => start.attempt = num(&v).try_into().unwrap_or_else(|_| wrong(args)),
            "--rc" => start.rc = num(&v),
            "--started" => start.started = num(&v),
            "--signalled" => start.signalled = v == "1",
            "--by" => start.by = v,
            "--how" => start.how = v,
            "--approval-at" => start.approval_at = v,
            "--requeued" => start.requeued = v == "1",
            "--now" => start.now = Some(num(&v)),
            "--console" => start.console = v,
            "--status-cmd" => start.status_cmd = v,
            "--status-arg" => start.status_args.push(v),
            _ => wrong(args),
        }
    }
    if start.attempt == 0 {
        wrong(args);
    }
    start
}

/// What follows a cycle's record, from what tehas-cycle holds of its end.
fn after_verb(home: &Path, n: u64, args: &[String]) {
    let mut bytes = vec![];
    let read = std::io::Read::read_to_end(&mut std::io::stdin(), &mut bytes);
    read.unwrap_or_else(|e| fail(format!("the words cannot be read: {e}")));
    let text = String::from_utf8_lossy(&bytes);
    let mut a = After::default();
    a.ended.issue = n;
    let num = |v: &str| v.parse::<i64>().unwrap_or_else(|_| wrong(args));
    let mut it = text.split_terminator('\0');
    while let Some(flag) = it.next() {
        let v = it.next().unwrap_or_else(|| wrong(args)).to_string();
        let e = &mut a.ended;
        match flag {
            "--attempt" => a.attempt = num(&v).try_into().unwrap_or_else(|_| wrong(args)),
            "--started" => e.started = num(&v),
            "--rc" => e.rc = num(&v),
            "--status" => e.status = v,
            "--step" => e.step = v,
            "--cap" => e.cap = v,
            "--park-reason" => a.park_reason = v,
            "--failure-kind" => a.failure_kind = v,
            "--failure-cause" => a.failure_cause = v,
            "--provider" => a.provider = v == "1",
            "--parked" => a.parked = v == "true",
            "--pr" => e.pr = v,
            "--by" => a.by = v,
            "--how" => a.how = v,
            "--approved" => a.approved = v,
            "--image" => e.image = v,
            "--image-built" => a.image_built = v,
            "--rukas-image" => e.rukas = v,
            "--oom" => e.kills = v,
            "--forks" => a.forks = v,
            "--reason" => e.reason = v,
            "--handoff-delivered" => e.handoff_delivered = Some(v == "true"),
            "--signalled" => a.signalled = v == "1",
            "--workdir" => a.workdir = v,
            "--console" => a.console = v,
            "--status-cmd" => a.status_cmd = v,
            "--status-arg" => a.status_args.push(v),
            _ => wrong(args),
        }
    }
    if a.attempt == 0 || a.ended.started == 0 || a.console.is_empty() || a.status_cmd.is_empty() {
        wrong(args);
    }
    after::after(home, &a);
}

/// The caps verbs. The answer comes on standard input: it can pass what one
/// argument may hold.
fn caps_verb(rest: &[&str], args: &[String]) {
    let mut bytes = vec![];
    let read = std::io::Read::read_to_end(&mut std::io::stdin(), &mut bytes);
    read.unwrap_or_else(|e| fail(format!("the answer cannot be read: {e}")));
    let text = String::from_utf8_lossy(&bytes);
    match rest {
        ["unsupported", flags, names, features @ ..] if features.len() < 2 => {
            let features = features.first().copied().unwrap_or("");
            match caps::unsupported(&text, Driver::Lean.verb(), flags, names, features) {
                Some(lines) => tehas_core::out!("{lines}"),
                None => std::process::exit(1),
            }
        }
        ["expired", workarounds] => {
            for line in caps::expired(&text, workarounds) {
                tehas_core::outln!("{line}");
            }
        }
        ["mode", feature] => {
            let lib = std::env::current_exe()
                .ok()
                .and_then(|p| Some(p.parent()?.parent()?.join("lib")));
            let (word, code) = caps::mode(&text, feature, lib.as_deref());
            tehas_core::outln!("{word}");
            std::process::exit(code);
        }
        ["reads-images"] => tehas_core::outln!("{}", u8::from(caps::reads_images(&text))),
        _ => wrong(args),
    }
}

/// The statuses are jq's, which is what this verb replaced.
fn outcome_verb(result: &str, n: &str) {
    let Ok(n) = n.parse::<u64>() else {
        std::process::exit(2)
    };
    let Ok(bytes) = std::fs::read(result) else {
        std::process::exit(2)
    };
    match runner::outcome(&String::from_utf8_lossy(&bytes), n) {
        Some(o) => tehas_core::outln!("{}", json!(o)),
        None => std::process::exit(4),
    }
}

/// The ask of part 2's poll step: the words of one finish, and the run of them.
///
/// The kept workspace is `TEHAS_WORK_DIR` with the issue's number on the end,
/// the name `tehas work` gave the tree the cycle worked in and the name the poll
/// keeps when the cycle stops. The rest are given, so the command reads no
/// setting but that one, and it is refused when the host has none. The poll
/// step of part 2 has it, as every command that works on a workspace has. The
/// poll's environment also gives `TEHAS_BOT_LOGIN` and `TEHAS_ALLOWED_LABELERS`,
/// whose open pull requests count; a run with no allowed account, or with
/// ids under `--home` that cannot be read, exits 78 before any call. The ids
/// under `--home` are the one source: the run's own count and the code host's
/// list of pull requests both read them, never TEHAS_HOME's.
fn finish_verb(n: u64, args: &[String], rest: &[&str]) -> ! {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    let mut home = None;
    let mut repo = None;
    let mut default = None;
    let mut reason = None;
    let mut it = rest.iter();
    while let Some(flag) = it.next() {
        let Some(v) = it.next() else { wrong(args) };
        let v = v.to_string();
        match *flag {
            "--home" => home = Some(PathBuf::from(v)),
            "--repo" => repo = Some(v),
            "--default" => default = Some(v),
            "--reason" => reason = Some(v),
            _ => wrong(args),
        }
    }
    let (Some(home), Some(repo), Some(default), Some(reason)) = (home, repo, default, reason)
    else {
        wrong(args)
    };
    let work_dir = match std::env::var("TEHAS_WORK_DIR") {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => fail("TEHAS_WORK_DIR is not set".to_string()),
    };
    let setting = |k: &str| std::env::var(k).unwrap_or_default();
    // A finish run by hand has no poll environment: the bot is the login the
    // App's mint kept, as the poll reads it.
    let bot = match setting("TEHAS_BOT_LOGIN") {
        b if b.is_empty() => tehas_core::settings::bot_login(&home).unwrap_or_default(),
        b => b,
    };
    let plan = finish::Plan {
        issue: n,
        repo,
        home,
        work_dir,
        default,
        reason,
        remote: None,
        bot,
        allowed: setting("TEHAS_ALLOWED_LABELERS")
            .split_whitespace()
            .map(str::to_string)
            .collect(),
    };
    // A list of no allowed account, or ids under --home that cannot be read,
    // is a missing setting: refused with 78 before any handle is made or any
    // call asked (AGENTS.md hard rule 2).
    let accounts = match finish::plan::accounts_of(&plan, &setting("TEHAS_MILLWRIGHT_LOGIN")) {
        Ok(a) => a,
        Err(why) => {
            finish::say(n, &why);
            std::process::exit(78);
        }
    };
    // So is an image that is not named: the workspace is read in no other way.
    let image = setting("PI_ENSEMBLE_IMAGE");
    if image.is_empty() {
        finish::say(n, "PI_ENSEMBLE_IMAGE names no sandbox image");
        std::process::exit(78);
    }
    // A cycle of the issue writes the workspace, and one started by hand is
    // held off by this. The lock goes with this process alone.
    let held = Home::new(&plan.home).cycle_note(n, Note::Lock);
    let _ = std::fs::create_dir_all(Home::new(&plan.home).cycles_dir());
    let _held = match lock::take(&held, Duration::ZERO) {
        Ok(Some(f)) => f,
        Ok(None) => {
            finish::say(n, "a cycle of the issue or another finish of it is running");
            std::process::exit(1);
        }
        Err(e) => fail(e),
    };
    ports_start(&plan.home);
    let reader = finish::sender::Sandbox {
        image,
        user: tehas_core::sandbox::user(),
        name: tehas_core::finish_folder::container(n, std::process::id()),
        build: plan.home.join("sandbox/build.sh").display().to_string(),
    };
    let path = std::env::var("PATH").unwrap_or_default();
    let mut host = match finish_host(&path, reader) {
        Ok(host) => host,
        Err(e) => fail(e),
    };
    // A stop ends the git under way, and the run takes its folder with it.
    for signal in [SIGTERM, SIGINT, SIGHUP] {
        if signal_hook::flag::register(signal, finish::Host::stop(&host)).is_err() {
            fail(format!("cannot listen for signal {signal}"));
        }
    }
    let mut ports = match finish_ports(&plan.home, accounts) {
        Ok(p) => p,
        Err(e) => fail(format!("the code host gives no handle: {}", e.line())),
    };
    let done = finish::finish(&plan, &mut host, &mut ports);
    if done.url.is_empty() {
        if !done.said.is_empty() {
            finish::say(n, &format!("{}{}", finish::SAID, done.said));
        }
        finish::say(n, &done.why);
        std::process::exit(exit_of(&done));
    }
    tehas_core::outln!("{}", done.url);
    std::process::exit(0);
}

/// The exit of a finish that refused: the configuration error when the
/// code host refused its remote, and the plain 1 for every other why, as
/// it has been. The refusal is decided where the remote is answered,
/// never here; this only reads the word that carries it.
fn exit_of(done: &finish::Finished) -> i32 {
    if done.why == finish::run::REFUSED_REMOTE {
        tehas_core::exit::SETTINGS as i32
    } else {
        1
    }
}

/// The renewer of a cycle's GitHub token: it runs to the end of the cycle and
/// ends 0 when a signal asks it to stop. The flag is what `renew` counts its
/// waits against, as `console`'s review does.
fn renew_verb(cmd: &Path, words: &[String], every: u64, retry: u64, parent: u32) -> ! {
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    for signal in [signal_hook::consts::SIGTERM, signal_hook::consts::SIGINT] {
        if signal_hook::flag::register(signal, Arc::clone(&stop)).is_err() {
            fail(format!("cannot listen for signal {signal}"));
        }
    }
    renew::stop_when_orphaned(parent, Arc::clone(&stop));
    renew::renew(cmd, words, every, retry, &stop, renew::epoch_seconds);
    std::process::exit(0);
}

/// Runs `program` of the copy of the install made for this `kind` of `n`,
/// or the install's own when the copy cannot be made: `bin/tehasbot` for a
/// cycle, `bin/tehas` and a command of it for a planning turn.
fn pinned(home: &Path, kind: &str, n: u64, program: &str, args: &[&str]) -> ! {
    use std::os::unix::process::CommandExt;
    let say = |s: String| {
        eprintln!(
            "{} tehas-cycle: {s}",
            tehas_core::time::iso(tehas_core::time::now())
        )
    };
    if !home.is_absolute() {
        eprintln!("tehas-cycle: TEHAS_HOME is not an absolute path");
        std::process::exit(78);
    }
    let what = if kind == "plan" {
        "the planning turn of "
    } else {
        ""
    };
    pin::sweep(home, pin::alive);
    let root = match pin::make(home, kind, n, std::process::id()) {
        Ok(dir) => {
            say(format!("{what}#{n} runs from {}", dir.display()));
            dir
        }
        Err(e) => {
            say(format!(
                "{what}#{n} runs from the install: its own copy could not be made ({e})"
            ));
            home.to_path_buf()
        }
    };
    let e = std::process::Command::new(root.join(program))
        .args(args)
        .exec();
    fail(format!("{}: {e}", root.join(program).display()));
}

fn print_report(file: &str) {
    let v: Value = std::fs::read_to_string(file)
        .map_err(|e| e.to_string())
        .and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string()))
        .unwrap_or_else(|e| fail(format!("the facts in {file} cannot be read: {e}")));
    let facts = Facts::from_json(&v).unwrap_or_else(|e| fail(e));
    let mut gh = Given(v.get("github").cloned().unwrap_or(json!({})));
    let mut r = report(&facts, &mut gh);
    last_attempts(&mut r, &facts, &mut gh);
    tehas_core::outln!("{}", to_json(&r, facts.issue));
}

fn last_attempt(n: u64, result: &str, workspace: &Path) {
    let mut stdin = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut stdin)
        .unwrap_or_else(|e| fail(format!("the issue cannot be read: {e}")));
    let issue = serde_json::from_str::<Node<last_attempt::IssueBody>>(&stdin)
        .unwrap_or_else(|e| fail(format!("the issue cannot be read: {e}")))
        .into_object()
        .unwrap_or_default();
    let text = std::fs::read_to_string(result)
        .unwrap_or_else(|e| fail(format!("the result in {result} cannot be read: {e}")));
    let state = last_attempt::WorkState::read(workspace, n);
    let action =
        last_attempt::of_issue(n, &issue, Some(&text), state.as_ref()).unwrap_or_else(|| {
            fail(format!(
                "the issue or the result in {result} cannot be read"
            ))
        });
    tehas_core::outln!(
        "{}",
        match action {
            Action::Nothing => json!({"action": "none"}),
            Action::Edit(body) => json!({"action": "edit", "body": body}),
            Action::Repeat => json!({"action": "repeat", "say": last_attempt::REPEAT}),
        }
    );
}

#[cfg(test)]
mod tests {
    use super::{adapter_on, finish_ports, handles, preflight, start_handles, writes};
    use std::io::Read as _;
    use std::os::unix::net::UnixListener;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex};
    use tehas_adapter_api::operator::SOCK_DIR;
    use tehas_adapter_api::serve::Served;
    use tehas_adapter_api::sockets::{opened_port, serves, Port, Socket, WORLD_PORTS};
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{
        Actor, At, BlueprintWrites, Blueprints, Board, Caller, CodeHost, CodeHostWrites, Got,
        Identity, Mark, MeterRow, Realm, Scope, Site, TicketWrites, Tickets,
    };

    /// The repository the tests write through.
    const REPO: &str = "acme/widget";

    /// G1: the connect site's lender gives the Cycle socket the writer's
    /// scope on a real setting, and lends no token: a wrong socket at
    /// the site reads a different scope here.
    #[test]
    fn the_connect_site_lender_stamps_the_cycle_scope() {
        let lookup = |name: &str| {
            (name == "TEHAS_ADAPTER_UPSTREAM").then(|| "https://adapter.example.org".to_string())
        };
        let keys = super::cycle_lender(&lookup).expect("an upstream named makes the lender");
        assert!(keys.lend().is_none(), "the upstream path lends no token");
        assert_eq!(
            keys.scope(),
            Some(tehas_ports::Scope::Full),
            "the writer's scope, not the reader's"
        );
    }

    /// The direct path's lender is the one of the checked entry (10.3):
    /// it stands so the host dials by name, and it lends no token and
    /// stamps no scope, as the supervisor lent nothing and stamped
    /// nothing before the wrap.
    #[test]
    fn the_direct_lender_names_the_entrys_hosts() {
        let keys =
            super::cycle_lender(&lookup(&[])).expect("the direct path lends the entry's hosts");
        assert!(keys.lend().is_none(), "the supervisor lends no token");
        assert_eq!(keys.scope(), None, "and stamps no scope");
    }

    /// A token of the laws: about 520 characters of a real shape,
    /// holding dots, as the longest answers of the host are.
    fn law_token() -> String {
        let head = "eyJhbGci0iJzdGEi0IJyczI10iIsInR5cCI6IkpXVCJ9";
        let body = "eyJpYXQiOjE3NjAwMDAwMDAsImV4cCI6MTc2MDAwMzYwMH0";
        format!(
            "{head}.{body}.{}",
            "Z".repeat(520 - head.len() - body.len() - 2)
        )
    }

    /// The console of the laws: it records each ask and answers with a
    /// token of the laws. It stands under `libexec`, as install.sh puts
    /// it, so the home whose kept folder holds the pair is this directory.
    fn law_console(dir: &std::path::Path, body: &str) -> PathBuf {
        let bin = dir.join("libexec/console");
        std::fs::create_dir_all(bin.parent().expect("the folder of the console"))
            .expect("the libexec folder is made");
        tehas_core::testing::write_exe(&bin, format!("#!/bin/sh\n{body}\n"))
            .expect("the law's console stands");
        bin
    }

    /// A console body that records each ask, keeps the token and its true
    /// end in the row's folder as the host's console does, and answers
    /// with a token.
    fn answer(record: &std::path::Path, kept: &std::path::Path) -> String {
        let until = tehas_core::time::now() + 86400;
        format!(
            "mkdir -p '{}'\necho \"$0 $*\" >> '{}'\nprintf '%s\\n' '{}' > '{}/token'\nprintf '%s\\n' '{}' > '{}/token.expires'\nprintf '%s\\n' '{}'",
            kept.display(),
            record.display(),
            law_token(),
            kept.display(),
            until,
            kept.display(),
            law_token()
        )
    }

    /// The direct arm lends the host's row of the token command: the
    /// record of the command shows the bare ask, and the entry's lender
    /// stands beside the token.
    #[test]
    fn the_direct_lender_lends_the_hosts_row_of_the_token_command() {
        let dir = tehas_core::testdir::TestDir::new("token-row");
        let record = dir.join("asked");
        let kept = tehas_core::home::Home::new(dir.path().to_path_buf())
            .token_dir(tehas_core::token_ask::Row::Host.kept_dir());
        let bin = law_console(&dir, &answer(&record, &kept));
        let keys = super::cycle_lender(&lookup(&[("TEHAS_CONSOLE_CMD", bin.to_str().unwrap())]))
            .expect("the direct path lends the entry's hosts and the token");
        let token = keys
            .lend()
            .expect("the token had under the host's row is lent");
        assert_eq!(
            token.secret.expose(),
            law_token(),
            "the very token of the law"
        );
        assert_eq!(
            std::fs::read_to_string(&record)
                .expect("the command said what it was asked")
                .trim(),
            format!("{} tehasbot adapter-token", bin.display()),
            "the host's row alone"
        );
        assert_eq!(
            keys.scope(),
            None,
            "the entry's lender still stamps no scope"
        );
        assert_eq!(
            keys.resolved(Some(std::time::Duration::ZERO)),
            Vec::new(),
            "and answers past its time"
        );
    }

    /// The whole law of the direct arm: a copy of this law binary beside
    /// its own console, both test names unset, lends the token of that console.
    #[test]
    fn the_direct_lender_lends_the_console_beside_the_running_program() {
        let dir = tehas_core::testdir::TestDir::new("token-beside");
        let record = dir.join("asked");
        let kept = tehas_core::home::Home::new(dir.path().to_path_buf())
            .token_dir(tehas_core::token_ask::Row::Host.kept_dir());
        let bin = law_console(&dir, &answer(&record, &kept));
        let child = dir.join("libexec/law-child");
        tehas_core::testing::copy_exe(std::env::current_exe().unwrap(), &child).expect("a copy");
        let out = dir.join("found");
        let ran = std::process::Command::new(&child)
            .args(["--exact", "tests::the_child_lends_beside_it"])
            .env("TEHAS_CYCLE_LAW_CHILD", &out)
            .stdin(std::process::Stdio::null())
            .output()
            .expect("the child runs");
        assert!(ran.status.success(), "the child law ran to its end");
        let spoke = std::fs::read_to_string(&out).expect("the child spoke");
        let kept = std::fs::read_to_string(&record).expect("the ask was kept");
        let tok = law_token();
        let cmd = bin.display().to_string();
        let want = format!("{tok}|{cmd} tehasbot adapter-token");
        assert_eq!(format!("{}|{}", spoke.trim(), kept.trim()), want, "one ask");
    }

    /// The child's half, run by the law above: lends from the console beside it.
    #[test]
    fn the_child_lends_beside_it() {
        let out = match std::env::var("TEHAS_CYCLE_LAW_CHILD") {
            Ok(o) if !o.is_empty() => o,
            _ => return,
        };
        let keys = super::cycle_lender(&lookup(&[])).expect("the direct path lends");
        let token = keys.lend().expect("the console beside the program answers");
        let _ = std::fs::write(&out, token.secret.expose());
    }

    /// A lookup over fixed pairs: what tehas_load and the operator leave in
    /// the environment for a test.
    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let owned: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name| {
            owned
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        }
    }

    /// The names a test's lookup was asked for, so one can say that the
    /// direct path went looking for no socket directory at all.
    static ASKED: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// The held site is one choice for the whole process: every test that
    /// settles, reads or clears it holds this guard for its whole run, so
    /// no test reads a site another one left or leaves one behind.
    static ADAPTER_TEST: Mutex<()> = Mutex::new(());

    fn clear() {
        *super::OPERATOR.lock().unwrap() = None;
    }

    fn temp(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        std::env::temp_dir().join(format!(
            "cy-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            name
        ))
    }

    /// The test variable naming the adapter, so that it is on.
    const NAMED: (&str, &str) = (tehas_core::features::TEST_VAR, "adapter");

    /// A home where install.sh put the adapter host's program. This
    /// process asks the direct path's names itself, so it takes the tests'
    /// resolver and never asks the machine's.
    fn installed() -> PathBuf {
        std::env::set_var(
            tehas_adapter_api::names::TEST_RESOLVER,
            tehas_core::testing::RESOLVER,
        );
        let home = temp("home");
        std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
        std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
        home
    }

    /// A directory holding a `cycle.sock` that takes the bytes sent and
    /// answers nothing: a host that is up and broken.
    fn broken_host() -> PathBuf {
        let dir = temp("broken");
        std::fs::create_dir_all(&dir).expect("the directory is made");
        let listener =
            UnixListener::bind(dir.join(Socket::Cycle.name())).expect("the socket binds");
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 256];
                let _ = stream.read(&mut buf);
            }
        });
        dir
    }

    /// The accounts a test hands the finish: one listed login, no ids.
    fn accounts() -> tehas_core::accounts::Accounts {
        tehas_core::accounts::Accounts::new(vec!["millwright".to_string()], Default::default())
    }

    /// The handles the wiring asked of the kept site, by port and by the
    /// repository they were asked for.
    static OPENED: Mutex<Vec<(&'static str, String)>> = Mutex::new(Vec::new());

    fn opened(repo: &str) -> Vec<&'static str> {
        OPENED
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, r)| r == repo)
            .map(|(port, _)| *port)
            .collect()
    }

    /// A site that writes down the handle it was asked for, so a test can
    /// name the ports the wiring opened and hold each to the table of 10.5.
    struct Recorded {
        repo: String,
        inner: Arc<dyn Site>,
    }

    impl Recorded {
        fn note(&self, port: &'static str) {
            OPENED.lock().unwrap().push((port, self.repo.clone()));
        }
    }

    impl Site for Recorded {
        fn realms(&self) -> &[Realm] {
            self.inner.realms()
        }
        fn tickets(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Tickets + Send>> {
            self.note("tickets");
            self.inner.tickets(by, caller)
        }
        fn ticket_writes(&self, by: &Actor, caller: Caller) -> Got<Box<dyn TicketWrites + Send>> {
            self.note("ticket-writes");
            self.inner.ticket_writes(by, caller)
        }
        fn blueprints(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Blueprints + Send>> {
            self.note("blueprints");
            self.inner.blueprints(by, caller)
        }
        fn blueprint_writes(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> Got<Box<dyn BlueprintWrites + Send>> {
            self.note("blueprint-writes");
            self.inner.blueprint_writes(by, caller)
        }
        fn code_host(&self, by: &Actor, caller: Caller) -> Got<Box<dyn CodeHost + Send>> {
            self.note("code-host");
            self.inner.code_host(by, caller)
        }
        fn code_host_writes(
            &self,
            by: &Actor,
            caller: Caller,
        ) -> Got<Box<dyn CodeHostWrites + Send>> {
            self.note("code-host-writes");
            self.inner.code_host_writes(by, caller)
        }
        fn identity(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Identity + Send>> {
            self.note("identity");
            self.inner.identity(by, caller)
        }
        fn board(&self, by: &Actor, caller: Caller) -> Got<Box<dyn Board + Send>> {
            self.note("board");
            self.inner.board(by, caller)
        }
        fn meter(&self) -> Vec<MeterRow> {
            self.inner.meter()
        }
        fn mark_name(&self, mark: &Mark) -> String {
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
        fn until(&self, until: At) -> Arc<dyn Site> {
            self.note("until");
            Arc::new(Recorded {
                repo: self.repo.clone(),
                inner: self.inner.until(until),
            })
        }
    }

    /// The bound of the report's calls goes to the site as a deadline. One
    /// past the host's own bound of a call says nothing, or it would end the
    /// calls after the first.
    #[test]
    fn a_bound_shorter_than_the_hosts_is_the_deadline_of_the_calls() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let home = temp("home");
        for (bound, asked) in [(20, 1), (60, 0), (120, 0)] {
            let repo = format!("acme/bound-{bound}");
            *super::OPERATOR.lock().unwrap() = Some(Arc::new(Recorded {
                repo: repo.clone(),
                inner: Arc::new(FakeSite::new(&World::new())),
            }));
            handles(&home, &repo, std::time::Duration::from_secs(bound)).expect("the handles");
            let untils = opened(&repo).iter().filter(|p| **p == "until").count();
            assert_eq!(untils, asked, "{bound}");
        }
        clear();
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The start of tehas work opens one handle on a view of the host's own
    /// bound before the view of its bound is made of it, so that view's time
    /// is its calls'. The report opens none first, and a bound at or past
    /// the host's own makes no view.
    #[test]
    fn the_start_pays_for_a_first_open_before_its_bound_and_the_report_does_not() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let home = temp("home");
        let seven = [
            "ticket-writes",
            "blueprint-writes",
            "code-host-writes",
            "tickets",
            "blueprints",
            "code-host",
            "board",
        ];
        type Of = tehas_cycle::apply::HandlesOf;
        for (name, of, bound, want) in [
            (
                "start-20",
                start_handles as Of,
                20,
                [&["until", "blueprints", "until"], &seven[..]].concat(),
            ),
            (
                "report-20",
                handles as Of,
                20,
                [&["until"], &seven[..]].concat(),
            ),
            ("start-60", start_handles as Of, 60, seven.to_vec()),
        ] {
            let repo = format!("acme/{name}");
            *super::OPERATOR.lock().unwrap() = Some(Arc::new(Recorded {
                repo: repo.clone(),
                inner: Arc::new(FakeSite::new(&World::new())),
            }));
            of(&home, &repo, std::time::Duration::from_secs(bound)).expect("the handles");
            assert_eq!(opened(&repo), want, "{name}");
        }
        clear();
        let _ = std::fs::remove_dir_all(&home);
    }

    /// A minute from now, the time a relayed write is given here.
    fn soon() -> tehas_ports::At {
        tehas_ports::At::new(tehas_core::time::now() + 60)
    }

    /// The time of a relayed request goes to the site as the deadline.
    #[test]
    fn the_relays_calls_carry_the_time_of_their_request() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let home = temp("home");
        let repo = "acme/relay-until".to_string();
        *super::OPERATOR.lock().unwrap() = Some(Arc::new(Recorded {
            repo: repo.clone(),
            inner: Arc::new(FakeSite::new(&World::new())),
        }));
        writes(&home, &repo, soon()).expect("the handle");
        assert!(opened(&repo).contains(&"until"));
        clear();
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The variables of a case, the home, and whether the adapter is taken.
    type Case<'a> = (&'a [(&'a str, &'a str)], &'a PathBuf, bool);

    #[test]
    fn the_adapter_is_taken_only_where_its_host_is_installed() {
        // The truth table in this (test) build. The adapter is taken only
        // when it is on, so install.sh installs its program, the program
        // is in the home, and the host's own units give it its socket
        // directory; never under the gh stub. The adapter is on by
        // default; a checkout installs no program for it, and so takes
        // the direct path, as does an install whose units give it none,
        // one without the plugin part.
        let stub = tehas_core::features::GH_STUB_VAR;
        let named = tehas_core::features::TEST_VAR;
        let sock = (SOCK_DIR, "/run/tehas-adapter");
        let (home, bare) = (installed(), temp("bare"));
        let cases: &[Case] = &[
            // On by default, its program in the home and its directory
            // given: installed.
            (&[sock], &home, true),
            (&[("TEHAS_ADAPTER", ""), sock], &home, true),
            (&[(named, "adapter-upstream"), sock], &home, true),
            // Installed, but the units give no directory: direct.
            (&[], &home, false),
            (&[("TEHAS_ADAPTER", "")], &home, false),
            (&[(named, "adapter-upstream")], &home, false),
            (&[NAMED], &home, false),
            // Given but empty: taken, and the preflight stops on it.
            (&[(SOCK_DIR, "")], &home, true),
            (&[NAMED, (SOCK_DIR, "")], &home, true),
            // On by default, but its program is not in the home.
            (&[], &bare, false),
            (&[sock], &bare, false),
            // On, but its program is not in the home.
            (&[NAMED], &bare, false),
            (&[NAMED, sock], &bare, false),
            // Installed.
            (&[NAMED, sock], &home, true),
            (&[NAMED, ("TEHAS_ADAPTER", ""), sock], &home, true),
            (&[NAMED, (stub, ""), sock], &home, true),
            (&[NAMED, (stub, " "), sock], &home, true),
            // The selector given a value turns it off.
            (&[NAMED, ("TEHAS_ADAPTER", "1"), sock], &home, false),
            // The gh stub keeps the direct path.
            (&[NAMED, (stub, "1"), sock], &home, false),
            (&[(stub, "1"), sock], &home, false),
            (&[(stub, "1")], &home, false),
        ];
        for (pairs, at, want) in cases {
            assert_eq!(
                adapter_on(&lookup(pairs), at),
                *want,
                "for {pairs:?} at {at:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn an_adapter_not_installed_or_not_named_is_direct_and_one_not_ready_stops() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let home = installed();
        // The gh stub: direct, whatever else is named.
        let stub = (tehas_core::features::GH_STUB_VAR, "1");
        preflight(&lookup(&[NAMED, stub, (SOCK_DIR, "")]), &home).expect("the gh stub, direct");
        // Not installed: its program not in the home, by default too.
        // The direct path needs no socket directory and keeps no site.
        preflight(&lookup(&[]), &temp("bare")).expect("by default, no program, the direct path");
        preflight(&lookup(&[NAMED]), &temp("bare")).expect("no program, the direct path");
        // Installed, and the host's own units give no socket directory:
        // direct, as an install without the plugin part is.
        preflight(&lookup(&[]), &home).expect("installed, unset, the direct path");
        preflight(&lookup(&[NAMED]), &home).expect("installed, unset, the direct path");
        assert!(super::OPERATOR.lock().unwrap().is_none());
        // Installed and named empty: a stop with its own reason.
        let Err(why) = preflight(&lookup(&[NAMED, (SOCK_DIR, "")]), &home) else {
            panic!("an installed adapter named empty ran direct");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is set but empty")),
            "{why}"
        );
        // Installed and set to bytes that are no text: a stop with the
        // named reason, never direct, whatever the read of the variable.
        use std::os::unix::ffi::OsStrExt as _;
        let odd = std::ffi::OsStr::from_bytes(b"/run/\xff")
            .to_string_lossy()
            .into_owned();
        let Err(why) = preflight(&lookup(&[NAMED, (SOCK_DIR, odd.as_str())]), &home) else {
            panic!("an installed adapter set to bytes that are no text ran direct");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is not readable as text")),
            "{why}"
        );
        assert!(super::OPERATOR.lock().unwrap().is_none());
        // Installed, named and reachable: the operator's site is kept.
        let w = World::new().named(REPO);
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        preflight(&lookup(&[NAMED, (name, dir.to_str().unwrap())]), &home)
            .expect("installed, named and reachable");
        assert!(super::OPERATOR.lock().unwrap().is_some());
        clear();
        drop(served);
        // Installed and not ready: a directory where nothing listens. The
        // verb stops with the reason, never direct.
        let empty = temp("empty");
        std::fs::create_dir_all(&empty).expect("the directory is made");
        let Err(why) = preflight(
            &lookup(&[NAMED, (SOCK_DIR, empty.to_str().unwrap())]),
            &home,
        ) else {
            panic!("an installed adapter that serves nothing ran direct");
        };
        assert!(why.contains(Socket::Cycle.name()), "{why}");
        assert!(super::OPERATOR.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_gh_stub_keeps_no_site_and_asks_no_socket_directory() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        ASKED.lock().unwrap().clear();
        let stub = tehas_core::features::GH_STUB_VAR;
        let found = |name: &str| -> Option<String> {
            ASKED.lock().unwrap().push(name.to_string());
            (name == stub).then(|| "1".to_string())
        };
        let home = installed();
        preflight(&found, &home).expect("the direct path needs no adapter");
        // The one question the environment was asked was the stub: the
        // direct path looks for no socket directory of the operator,
        // and keeps no site: the wiring opens no handle.
        assert_eq!(*ASKED.lock().unwrap(), vec![stub.to_string()]);
        assert!(super::OPERATOR.lock().unwrap().is_none());
        // So the verbs take the direct path: the gh of their PATH.
        assert!(!super::served());
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The wiring builds no site of its own: a run whose preflight kept
    /// none opens no handle, and each wiring answers with the one refusal
    /// its steps already stop on.
    #[test]
    fn the_wiring_opens_no_handle_without_a_kept_site() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let home = temp("nosite");
        let got = [
            writes(&home, REPO, soon()).map(|_| ()),
            handles(&home, REPO, std::time::Duration::from_secs(30)).map(|_| ()),
            finish_ports(&home, accounts()).map(|_| ()),
        ];
        for o in got {
            let Err(e) = o else {
                panic!("a handle opened over no socket");
            };
            assert_eq!(e.line(), "refused: not supported here", "{e:?}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_ports_come_over_the_seam() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        // The change the test opens merges the issue's branch into the
        // default one: both exist, as they do when the factory finishes.
        let w = World::new()
            .named(REPO)
            .blueprint(1, |b| b.title("a plan").body("the body"));
        w.push("main", "one", "millwright");
        w.push("finish/issue-7", "the work", "millwright");
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let installed_home = installed();
        preflight(
            &lookup(&[NAMED, (name, dir.to_str().unwrap())]),
            &installed_home,
        )
        .expect("the operator answers");
        // The realms came from the preflight on the bare connection.
        let held = super::OPERATOR
            .lock()
            .unwrap()
            .clone()
            .expect("the preflight kept its site");
        assert!(!held.realms().is_empty());
        // So the verbs write through it, and the start holds no app GH_TOKEN.
        assert!(super::served());
        let home = temp("home");
        let mut ports = finish_ports(&home, accounts()).expect("the finish gets its handles");
        assert!(ports.code_host.facts().is_ok(), "the read crossed");
        ports
            .writes
            .open_change(&tehas_ports::NewChange {
                head: tehas_ports::Branch::new("finish/issue-7").unwrap(),
                base: tehas_ports::Branch::new("main").unwrap(),
                title: "the issue's change".to_string(),
                body: tehas_ports::Body::Text("opened over the seam".to_string()),
                draft: true,
                closes: Vec::new(),
            })
            .expect("the served host opens the change");
        // The relay's handle: the read crosses. The handle's
        // own write method is named `open`, which the in process host
        // reads as a port open before it looks at the handle (serve.rs),
        // so a blueprint write cannot cross this host yet: the change
        // write above is the proof that a write crosses, and the ask to
        // route the method by its handle is in the run's report.
        let mut relay = writes(&home, REPO, soon()).expect("the relay gets its handle");
        let plan = relay
            .blueprint(
                tehas_ports::BlueprintNo::new(1).unwrap(),
                tehas_ports::Depth::All,
            )
            .expect("the served host answers the relay's read");
        assert_eq!(plan.title, "a plan");
        // The report's handles open over the socket too, its writer with
        // them: a read-only instance is not asked here.
        let h = handles(&home, REPO, std::time::Duration::from_secs(30))
            .expect("the report gets its handles");
        assert!(!h.writes.read_only());
        assert_eq!(w.wrote().len(), 1, "the change write crossed the socket");
        clear();
        drop(served);
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&installed_home);
    }

    /// A `PATH` value of one directory holding the git program and nothing
    /// else: the path the lookups are asked with when the other tool is
    /// meant not to stand.
    fn toolless_path(dir: &Path) -> String {
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).expect("the directory is made");
        let git = std::env::var("PATH")
            .unwrap_or_default()
            .split(':')
            .map(|d| PathBuf::from(d).join(tehas_core::testing::GIT_BIN))
            .find(|p| p.is_file())
            .expect("git is on PATH");
        std::os::unix::fs::symlink(&git, bin.join(tehas_core::testing::GIT_BIN))
            .expect("git stands in the directory");
        bin.display().to_string()
    }

    /// A container that no case starts.
    fn no_reader() -> super::finish::sender::Sandbox {
        super::finish::sender::Sandbox {
            image: "none".into(),
            user: "1:1".into(),
            name: "none".into(),
            build: "none".into(),
        }
    }

    /// The finish's host and its ports follow the verb's preflight: served,
    /// the host is built with the tool not on the path and the ports give
    /// their handles; with no site kept the host still builds, the tool
    /// wanted nowhere, and it is the ports that refuse the run.
    #[test]
    fn the_finish_host_follows_the_verb_preflight() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let dir = temp("finishhost");
        let path = toolless_path(&dir);
        let home = installed();
        let w = World::new().named(REPO);
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, sock) = served.env();
        preflight(&lookup(&[NAMED, (name, sock.to_str().unwrap())]), &home)
            .expect("the operator answers");
        assert!(super::served());
        super::finish_host(&path, no_reader())
            .expect("served, the finish builds its host without the tool");
        super::finish_ports(&home, accounts()).expect("served, the finish gets its handles");
        // With no site kept the host still builds: the tool is wanted
        // nowhere. The ports are what stops the run, refused closed.
        clear();
        super::finish_host(&path, no_reader()).expect("the host builds with no site kept");
        let Err(e) = super::finish_ports(&home, accounts()) else {
            panic!("a finish over no kept site opened a handle");
        };
        assert_eq!(e.line(), "refused: not supported here");
        clear();
        drop(served);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The verb's exit of a refused remote is the configuration error;
    /// every other why ends on the plain 1 it has always had.
    #[test]
    fn a_refused_remote_exits_the_configuration_error() {
        let refused = super::finish::Finished {
            url: String::new(),
            why: super::finish::run::REFUSED_REMOTE.to_string(),
            said: String::new(),
        };
        assert_eq!(super::exit_of(&refused), 78);
        let other = super::finish::Finished {
            why: "the remote could not be named".to_string(),
            ..refused
        };
        assert_eq!(super::exit_of(&other), 1);
    }

    #[test]
    fn a_down_or_broken_adapter_is_a_stop_before_any_write() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        // A live host sits in another directory: none of the paths below
        // reaches it, so nothing is sent to it and nothing is written.
        let w = World::new().named(REPO);
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");

        // Installed, and the operator named the directory empty.
        let home = installed();
        assert!(preflight(&lookup(&[NAMED, (SOCK_DIR, "")]), &home).is_err());

        // A directory given that holds no sockets.
        let empty = temp("empty");
        std::fs::create_dir_all(&empty).expect("the directory is made");
        assert!(preflight(
            &lookup(&[NAMED, (SOCK_DIR, empty.to_str().unwrap())]),
            &home
        )
        .is_err());

        // A host bound that takes the bytes and answers nothing.
        let broken = broken_host();
        let Err(why) = preflight(
            &lookup(&[NAMED, (SOCK_DIR, broken.to_str().unwrap())]),
            &home,
        ) else {
            panic!("a silent host answered");
        };
        // The realm preflight refused it, before any handle of the caller.
        assert!(why.contains("adapter"), "{why}");

        // Nothing was kept: the wiring opens no handle and builds no site
        // on a path that stopped here, so no byte went to any host and no
        // write was asked.
        assert!(super::OPERATOR.lock().unwrap().is_none());
        assert_eq!(w.sent(), 0);
        assert!(w.wrote().is_empty());
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&broken);
        let _ = std::fs::remove_dir_all(&home);
        drop(served);
    }

    #[test]
    fn the_cycle_socket_serves_every_port() {
        // Every port the world exports, opened as the cycle caller over its
        // own socket, answers: 10.5 gives the cycle every handle the world
        // exports.
        let w = World::new().named(REPO);
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let site = served.site(Socket::Cycle);
        let by = Actor::Ours(Scope::Full);
        let caller = Caller::new("test.cycle");
        for word in WORLD_PORTS {
            let port = Port::parse(word).expect(word);
            let opened = opened_port(&site, &by, caller, served.dir(), Socket::Cycle, port);
            assert_eq!(opened, serves(Socket::Cycle, port), "{word}");
        }
        drop(served);
    }

    #[test]
    fn the_caller_opens_only_served_ports() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        OPENED.lock().unwrap().clear();
        let w = World::new().named(REPO);
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let (name, dir) = served.env();
        let installed_home = installed();
        preflight(
            &lookup(&[NAMED, (name, dir.to_str().unwrap())]),
            &installed_home,
        )
        .expect("the operator answers");
        // A recording site in the caller's place, so the handles the wiring
        // asks for are named port by port.
        let held = super::OPERATOR
            .lock()
            .unwrap()
            .clone()
            .expect("the preflight kept its site");
        *super::OPERATOR.lock().unwrap() = Some(Arc::new(Recorded {
            repo: REPO.to_string(),
            inner: held,
        }));
        let home = temp("home");
        let _ports = finish_ports(&home, accounts()).expect("the finish gets its handles");
        let _relay = writes(&home, REPO, soon()).expect("the relay gets its handle");
        let _report = handles(&home, REPO, std::time::Duration::from_secs(30))
            .expect("the report gets its handles");
        // The finish opens the code host's two handles, the relay the
        // blueprints' write handle, the report the writes of all three and
        // the reads of tickets, blueprints, code host and board. Every one
        // of them is a port the caller's own socket serves (10.5).
        let ports = opened(REPO);
        assert!(!ports.is_empty());
        for word in ports.iter().filter(|w| **w != "until") {
            let port = Port::parse(word).expect(word);
            assert!(
                serves(Socket::Cycle, port),
                "{word} is not served on the cycle socket"
            );
        }
        for word in [
            "tickets",
            "ticket-writes",
            "blueprints",
            "blueprint-writes",
            "code-host",
            "code-host-writes",
            "board",
        ] {
            assert!(ports.contains(&word), "the caller never opens {word}");
        }
        // Identity is the one served port the cycle asks nowhere: it never
        // crosses the caller's set.
        assert!(!ports.contains(&"identity"));
        assert!(w.wrote().is_empty(), "opening handles writes nothing");
        clear();
        drop(served);
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&installed_home);
    }
}
