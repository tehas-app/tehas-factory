//! `tehas-cycle sandbox`: the docker options of a container, for the commands
//! that still hold their docker line in bash. The lists are
//! tehas_core::sandbox's. Each verb prints its words NUL separated, so a
//! command reads them with `mapfile -d ''`.
//!
//! `smoke-run` is the build's: one offline work-lean turn started inside an
//! image that would take the uid tag, and the decision on what that turn
//! printed.

use crate::loose::Node;
use crate::runner;
use std::io::{self, Write};
use std::process::{Command, Stdio};
use tehas_core::call;
use tehas_core::driver::Driver;
use tehas_core::sandbox;
use tehas_core::slice::{self, Host, Load};

/// What the output of a sandbox smoke run says of the image. `Answered` is the
/// one answer that lets the uid tag move; the others refuse it, and are told
/// apart only for the line the build says.
#[derive(Debug, PartialEq)]
enum Smoke {
    /// A result document of the schema tehas reads, other than a crash: the
    /// lean turn reached its own end with an answer.
    Answered,
    /// A result document whose `error.code` is `crash`: the runner died and
    /// said so.
    Crashed,
    /// Neither. Of an output with no result document the build cannot tell
    /// a runner that printed nothing from one that died without a document.
    Silent,
    /// The turn answered, but vipune wrote to stderr on one CPU of a cpuset.
    Noisy,
    /// Docker made the container and did not start it, twice: nothing is known of the image.
    Unstarted,
}

impl Smoke {
    fn word(&self) -> &'static str {
        match self {
            Smoke::Answered => "answered",
            Smoke::Crashed => "crashed",
            Smoke::Silent => "silent",
            Smoke::Noisy => "noisy",
            Smoke::Unstarted => "docker did not start its container",
        }
    }
}

/// One document read from the output, judged. Only a document of the schema
/// tehas reads says anything: one that names its `error.code` `crash` is a
/// runner that died and said so, and any other is the turn reaching its own
/// end with an answer. A code that cannot be read names no crash.
fn verdict_of(v: &runner::RunResult) -> Smoke {
    if !v.schema_5() {
        return Smoke::Silent;
    }
    if v.error.object().map(|e| e.code.str()) == Some("crash") {
        Smoke::Crashed
    } else {
        Smoke::Answered
    }
}

/// What the whole output of one offline `work-lean` turn in an image says of it.
///
/// The turn reached its own end when it printed its result document. The NDJSON
/// of a lean turn runs ahead of the document, so a line that is one counts
/// wherever it stands, as a cycle's log reader reads its stream; a line of
/// other text is a warning a tool wrote to the same descriptor. A document
/// printed indented as the whole output is read as one document too. Of an
/// output whose documents are only events the build can tell nothing.
fn smoke_verdict(text: &str) -> Smoke {
    let head = text.trim_start();
    let mut de = serde_json::Deserializer::from_str(head).into_iter::<Node<runner::RunResult>>();
    if let Some(Ok(Node::Object(v))) = de.next() {
        if head[de.byte_offset()..].trim().is_empty() {
            return verdict_of(&v);
        }
    }
    for line in text.lines() {
        if let Ok(Node::Object(v)) = serde_json::from_str::<Node<runner::RunResult>>(line) {
            let found = verdict_of(&v);
            if found != Smoke::Silent {
                return found;
            }
        }
    }
    Smoke::Silent
}

/// The words of the one offline turn the build runs inside a new image before
/// the uid tag moves onto it. The container has no network and small bounds of
/// its own, since it runs outside tehas.slice. The turn makes a commit in
/// `/tmp` and asks the lean runner for issue 1 with its NDJSON (stderr) and its
/// result (stdout) on one stream. A lean turn ends by itself, so nothing cuts
/// the stream short: `timeout` bounds the turn, and the verdict reads the whole
/// of what it printed.
fn smoke_run(image: &str, name: &str) -> Vec<String> {
    let turn = format!(
        "cd /tmp && git init -q r && cd r \
 && git -c user.email=a@b -c user.name=a commit -q --allow-empty -m x \
 && timeout 20 /opt/pi-rukas/bin/pi-rukas-headless {} 1 --json 2>&1",
        Driver::Lean.verb()
    );
    [
        "run",
        sandbox::NEVER_PULL,
        "--rm",
        "--init",
        "--network",
        "none",
        "--name",
        name,
        "--memory",
        "2g",
        "--pids-limit",
        "512",
        "--entrypoint",
        "bash",
        image,
        "-c",
        &turn,
    ]
    .map(String::from)
    .to_vec()
}

/// The words of the build's vipune check: an add and a search on a scratch
/// store, as the cycle's user, offline, under a cpuset of one CPU. vipune sets
/// no onnxruntime thread count of its own, and onnxruntime then pins a thread
/// to each host core; under a cpuset every pin outside it fails and is written
/// to stderr on every call. `taskset` does not show it: only a cpuset refuses
/// the pin. The thread count the image sets stops it, so the run sets none
/// of its own. Their stdout goes nowhere, so the whole output of a good
/// image is the `quiet` line.
fn vipune_run(image: &str, uid: &str, cpu: u32, name: &str) -> Vec<String> {
    let turn = "db=$(mktemp -d) && export HF_HUB_OFFLINE=1 \
 && vipune add 'the sandbox smoke run' --json --db-path \"$db/smoke.db\" >/dev/null \
 && vipune search 'sandbox smoke run' --json --limit 1 --db-path \"$db/smoke.db\" >/dev/null \
 && echo quiet";
    let cpu = cpu.to_string();
    [
        "run",
        sandbox::NEVER_PULL,
        "--rm",
        "--init",
        "--network",
        "none",
        "--name",
        name,
        "--memory",
        "2g",
        "--pids-limit",
        "512",
        "--cpuset-cpus",
        &cpu,
        "--user",
        uid,
        "-e",
        "HOME=/home/vscode",
        "--entrypoint",
        "bash",
        image,
        "-c",
        turn,
    ]
    .map(String::from)
    .to_vec()
}

fn vipune_quiet(text: &str) -> bool {
    text == "quiet\n"
}

/// The CPUs of a list such as `0-3,8,10-11`, as the kernel and docker write
/// them. Anything else is no list.
fn cpu_list(list: &str) -> Option<Vec<u32>> {
    let mut cpus = vec![];
    for part in list.trim().split(',') {
        let (lo, hi) = part.split_once('-').unwrap_or((part, part));
        let (lo, hi) = (lo.parse::<u32>().ok()?, hi.parse::<u32>().ok()?);
        if lo > hi {
            return None;
        }
        cpus.extend(lo..=hi);
    }
    Some(cpus)
}

/// The CPUs of `Cpus_allowed_list` in a `/proc/<pid>/status`.
fn allowed_cpus(status: &str) -> Option<Vec<u32>> {
    cpu_list(
        status
            .lines()
            .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))?,
    )
}

/// The highest CPU of `Cpus_allowed_list` in a `/proc/<pid>/status`.
fn highest_cpu(status: &str) -> Option<u32> {
    allowed_cpus(status)?.into_iter().max()
}

/// The CPUs docker says it has, when it refused a `--cpuset-cpus`. dockerd
/// checks the option against the CPUs it saw when it started, so in a
/// container whose cpuset moved since (Incus with `limits.cpu`) it refuses a
/// CPU the build may run on.
fn docker_cpus(out: &str) -> Option<Vec<u32>> {
    let line = out
        .lines()
        .find(|l| l.contains("Requested CPUs are not available"))?;
    cpu_list(line.split_once("available: ")?.1)
}

/// The highest CPU both this process and docker take, for a second try.
fn shared_cpu(ours: &[u32], docker: &[u32]) -> Option<u32> {
    ours.iter().copied().filter(|c| docker.contains(c)).max()
}

/// What a command printed on both streams, as `2>&1` puts them on one pipe,
/// at most `runner::LOG_TAIL` bytes of it, until it has ended.
fn merged_head(cmd: &mut Command) -> io::Result<Vec<u8>> {
    let most = usize::try_from(runner::LOG_TAIL).unwrap_or(usize::MAX);
    call::both_until_its_end(cmd.stdin(Stdio::null()), most).map(|(_, said, _)| said)
}

/// What docker printed of `words`, which it has 40 s for.
fn docker(words: &[String]) -> io::Result<Vec<u8>> {
    let mut cmd = Command::new("timeout");
    cmd.args(["-k", "5", "40", "docker"]).args(words);
    merged_head(&mut cmd)
}

/// What the run `words` printed, in a container of the name it is given, which has `what` in
/// it: docker may still be at the end of the run before. None: docker made the container and
/// did not start it, as on a disk that stands still, twice. Docker is asked only where the
/// output is not `good`, and only such a run is made again: one that started is judged by
/// what it printed. What was not started is taken away, or it could still start.
fn ran(
    docker: impl Fn(&[String]) -> io::Result<Vec<u8>>,
    what: &str,
    words: impl Fn(&str) -> Vec<String>,
    good: impl Fn(&[u8]) -> bool,
) -> io::Result<Option<Vec<u8>>> {
    for time in 1..=2 {
        let name = format!("tehas-smoke-{}-{what}-{time}", std::process::id());
        let said = docker(&words(&name))?;
        if good(&said) {
            return Ok(Some(said));
        }
        // The list alone answers while a start hangs: an inspect waits for the start.
        let only = format!("name=^{name}$");
        let state = ["ps", "--all", "--filter", &only, "--format", "{{.State}}"];
        if docker(&state.map(String::from))?.trim_ascii() != b"created" {
            return Ok(Some(said));
        }
        eprintln!("tehas-cycle: docker made the container {name} and did not start it");
        let gone = docker(&["rm", "--force", &name].map(String::from));
        if !gone.is_ok_and(|said| said.trim_ascii() == name.as_bytes()) {
            eprintln!("tehas-cycle: nor did it remove {name}; if it stays, remove it by that name");
        }
    }
    Ok(None)
}

/// The `tehas-cycle sandbox smoke-run <image> <uid>` verb: the turn of
/// `smoke_run` in <image>, bounded at 40 s, and the verdict on what it printed;
/// then, on an answered run, the vipune check of `vipune_run` as <uid>, bounded
/// the same, which must print `quiet` alone. Each is made once more where docker did not
/// start its container ([`ran`]). Prints the word of a [`Smoke`] and ends 0 only for
/// `answered`. Docker's own status is not read: the output decides. It reads no settings.
fn smoke_run_verb(image: &str, uid: &str) -> i32 {
    if uid.is_empty() || !uid.bytes().all(|b| b.is_ascii_digit()) {
        eprintln!("tehas-cycle: sandbox smoke-run takes a numeric uid, not {uid:?}");
        return 64;
    }
    let Some(verdict) = smoked(docker, image, uid) else {
        return 1;
    };
    tehas_core::outln!("{}", verdict.word());
    i32::from(verdict != Smoke::Answered)
}

/// What the two runs that `docker` makes say of `image`. None, and said: one could not be
/// asked for.
fn smoked(
    docker: impl Fn(&[String]) -> io::Result<Vec<u8>> + Copy,
    image: &str,
    uid: &str,
) -> Option<Smoke> {
    let judged = |said: &[u8]| smoke_verdict(&String::from_utf8_lossy(said));
    let answered = |said: &[u8]| judged(said) == Smoke::Answered;
    let mut verdict = match ran(docker, "turn", |name| smoke_run(image, name), answered) {
        Ok(said) => said.map_or(Smoke::Unstarted, |said| judged(&said)),
        Err(e) => {
            eprintln!("tehas-cycle: the smoke run of {image} could not be started: {e}");
            return None;
        }
    };
    if verdict == Smoke::Answered {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let Some(cpu) = highest_cpu(&status) else {
            eprintln!("tehas-cycle: no CPU this process may run on is named in /proc/self/status");
            return None;
        };
        let quiet = |said: &[u8]| vipune_quiet(&String::from_utf8_lossy(said));
        let vipune = |cpu: u32| {
            let words = |name: &str| vipune_run(image, uid, cpu, name);
            match ran(docker, &format!("vipune-{cpu}"), words, quiet) {
                Ok(said) => said.map(|said| String::from_utf8_lossy(&said).into_owned()),
                Err(e) => Some(format!("{e}\n")),
            }
        };
        let mut cpu = cpu;
        let mut out = vipune(cpu);
        // dockerd may refuse a CPU the build runs on: its list is from its
        // start. Any one CPU shows a lost thread count, so try one it takes.
        if let Some(docker) = out.as_deref().and_then(docker_cpus) {
            let ours = allowed_cpus(&status).unwrap_or_default();
            match shared_cpu(&ours, &docker) {
                Some(other) => {
                    eprintln!("tehas-cycle: docker refused CPU {cpu}; the vipune check runs on CPU {other}");
                    cpu = other;
                    out = vipune(cpu);
                }
                None => eprintln!(
                    "tehas-cycle: docker takes none of the CPUs this process may run on; restart docker so it reads its cpuset again"
                ),
            }
        }
        match out {
            None => verdict = Smoke::Unstarted,
            Some(out) if !vipune_quiet(&out) => {
                eprintln!("tehas-cycle: vipune in {image} on CPU {cpu} of a cpuset printed:");
                eprint!("{out}");
                verdict = Smoke::Noisy;
            }
            Some(_) => {}
        }
    }
    Some(verdict)
}

fn print(words: &[String]) -> i32 {
    let mut out = io::stdout().lock();
    for word in words {
        if out.write_all(word.as_bytes()).is_err() || out.write_all(b"\0").is_err() {
            return 1;
        }
    }
    0
}

fn limits(who: &str, what: &str) -> i32 {
    let taken = match sandbox::take(&Host::here(), &Load::from_env(), who, what) {
        Ok(taken) => taken,
        Err(line) => {
            eprintln!("{line}");
            return 78;
        }
    };
    let mut words = taken.limits;
    words.extend(taken.security);
    print(&words)
}

fn verify(words: &[String]) -> i32 {
    match slice::verify(words, &Load::from_env()) {
        Some(n) => {
            tehas_core::outln!("{n}");
            0
        }
        None => 1,
    }
}

/// The containers tehas work starts, each row its command, its image and what
/// it runs, read off the words of the run itself. The runner stands as the
/// libexec scripts name it. The build's smoke run is no row of this table: it is
/// started in the image this build has just made, whose tag no host's name is in,
/// so a row could name no image of it.
pub fn table() -> String {
    let image = "PI_ENSEMBLE_IMAGE";
    let none: [String; 0] = [];
    let runs = [
        sandbox::capabilities(image),
        sandbox::push_check(
            &none,
            "",
            &none,
            &none,
            &sandbox::CheckMounts {
                tree: "",
                host: "",
                credentials: "",
            },
            image,
        ),
        sandbox::install_run(&none, "", &none, "", "", image, ""),
        sandbox::cycle_run(&sandbox::CycleRun {
            name: "",
            limits: &none,
            security: &none,
            user: "",
            cid_file: "",
            tree: "",
            mounts: &none,
            images: &none,
            env: &none,
            hosts: &none,
            image,
            verb: Driver::Lean.verb(),
            issue: 1,
            flags: &none,
        }),
    ];
    let rows = runs.iter().map(|run| {
        let entry = run.iter().position(|w| w == "--entrypoint");
        let at = entry.or_else(|| run.iter().position(|w| w == image));
        let cmd = match at.and_then(|i| run.get(i + 1)).map(String::as_str) {
            Some(sandbox::RUNNER) => "$runner",
            Some(other) => other,
            None => "",
        };
        format!("work\t{image}\t{cmd}")
    });
    rows.collect::<Vec<_>>().join("\n")
}

/// The exit status of one verb, None for words it does not take.
pub fn main(args: &[String]) -> Option<i32> {
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    Some(match a.as_slice() {
        ["limits", who, what] => limits(who, what),
        ["verify", ..] => verify(&args[1..]),
        ["table"] => {
            tehas_core::outln!("{}", table());
            0
        }
        ["retry", host] => {
            tehas_core::outln!("{}", sandbox::retry_line(host));
            0
        }
        ["smoke-run", image, uid] => smoke_run_verb(image, uid),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CUT_1_0: &str = include_str!("../../../test/fixtures/smoke-started-1.0.txt");
    const STREAM_1_0: &str = include_str!("../../../test/fixtures/run-1.0-stream.txt");
    const LEAN_ANSWER: &str = include_str!("../../../test/fixtures/smoke-lean.json");

    fn crash() -> String {
        "{\"schemaVersion\":5,\"issues\":[],\"error\":{\"code\":\"crash\",\"message\":\"the runner process exited 0 without a result\"}}\n".to_string()
    }

    fn event(step: &str) -> String {
        format!("{{\"v\":1,\"kind\":\"dispatch-started\",\"event\":{{\"step\":\"{step}\"}}}}")
    }

    #[test]
    fn a_result_document_is_an_answered_run() {
        assert_eq!(
            smoke_verdict("{\"schemaVersion\":5,\"issues\":[]}\n"),
            Smoke::Answered
        );
        // The whole output of the one offline lean turn: its events, then its
        // result. A lean turn needs no step-started line to answer.
        assert_eq!(smoke_verdict(LEAN_ANSWER), Smoke::Answered);
        // A line of other text is a warning a tool wrote to the same
        // descriptor, and the document among and below the lines counts.
        assert_eq!(
            smoke_verdict(&format!(
                "not json\n{}\n{}\n{}",
                "y".repeat(40),
                event("build"),
                "{\"schemaVersion\":5,\"issues\":[{\"issue\":1,\"status\":\"handoff\"}]}"
            )),
            Smoke::Answered
        );
        // Any ending of the schema read is the turn's own end: the smoke run
        // asks that the runner reaches an end and answers, not which end.
        assert_eq!(
            smoke_verdict("{\"schemaVersion\":5,\"error\":{\"code\":\"refused\"}}\n"),
            Smoke::Answered
        );
        assert_eq!(
            smoke_verdict("{\"schemaVersion\":5,\"error\":{}}\n"),
            Smoke::Answered
        );
        // An error of no shape this reads names no crash.
        assert_eq!(
            smoke_verdict("{\"schemaVersion\":5,\"error\":\"crash\"}\n"),
            Smoke::Answered
        );
        assert_eq!(
            smoke_verdict("{\"schemaVersion\":5,\"error\":{\"code\":7}}\n"),
            Smoke::Answered
        );
    }

    #[test]
    fn a_crash_document_is_named_as_one() {
        assert_eq!(smoke_verdict(&crash()), Smoke::Crashed);
        // The one result document of a turn that died, and the same document
        // printed indented: both are the shape of a runner that died and said
        // so.
        assert_eq!(smoke_verdict(crash().trim_end()), Smoke::Crashed);
        assert_eq!(
            smoke_verdict("{\n  \"schemaVersion\": 5,\n  \"error\": { \"code\": \"crash\" }\n}\n"),
            Smoke::Crashed
        );
        // The same document among the events of the turn: the runner died and
        // said so wherever the document stands.
        assert_eq!(
            smoke_verdict(&format!("{}\n{}", event("build"), crash().trim_end())),
            Smoke::Crashed
        );
    }

    #[test]
    fn a_document_of_another_schema_answers_nothing() {
        for other in [
            // Not the schema tehas reads, so the crash in it is not read either.
            "{\"schemaVersion\":3,\"error\":{\"code\":\"crash\"}}",
            "{\"error\":{\"code\":\"crash\"}}",
            // A number of another shape is no schema either.
            "{\"schemaVersion\":\"5\",\"error\":{\"code\":\"crash\"}}",
            "{\"schemaVersion\":5.5,\"issues\":[]}",
        ] {
            assert_eq!(
                smoke_verdict(&format!("{other}\n")),
                Smoke::Silent,
                "{other}"
            );
        }
    }

    #[test]
    fn an_output_with_nothing_to_say_is_silent() {
        for nothing in ["", "\n", "   \n\n", "docker: command not found\n"] {
            assert_eq!(smoke_verdict(nothing), Smoke::Silent, "{nothing:?}");
        }
        // Events alone say nothing: the stream of a turn that died before its
        // document, and the classic streams, which name steps and answer none.
        for events in [
            &format!("{}\n", event("build")),
            CUT_1_0,
            STREAM_1_0,
            include_str!("../../../test/fixtures/smoke-started.json"),
        ] {
            assert_eq!(smoke_verdict(events), Smoke::Silent);
        }
        // A line that is no JSON, where a result document would have counted.
        assert_eq!(
            smoke_verdict("{\"schemaVersion\":5,\"issues\":[]\n"),
            Smoke::Silent
        );
    }

    #[test]
    fn the_run_is_one_offline_work_turn_with_its_own_bound() {
        let words = smoke_run("tehas/pi-rukas:260101-0000", "n");
        let held: Vec<&str> = words.iter().map(String::as_str).collect();
        assert_eq!(
            held[..15],
            [
                "run",
                "--pull=never",
                "--rm",
                "--init",
                "--network",
                "none",
                "--name",
                "n",
                "--memory",
                "2g",
                "--pids-limit",
                "512",
                "--entrypoint",
                "bash",
                "tehas/pi-rukas:260101-0000",
            ]
        );
        assert_eq!(held[15], "-c");
        assert_eq!(held.len(), 17);
        let turn = held[16];
        assert!(turn.contains("git init"), "{turn}");
        assert!(turn.contains("--allow-empty"), "{turn}");
        assert!(
            turn.contains("timeout 20 /opt/pi-rukas/bin/pi-rukas-headless work-lean 1 --json 2>&1"),
            "{turn}"
        );
        // The lean turn ends by itself: nothing cuts its stream short, and no
        // line of the classic ask is in the turn.
        assert!(!turn.contains("sed"), "{turn}");
        assert!(!turn.contains("step-started"), "{turn}");
        assert!(!turn.contains("work-classic"), "{turn}");
        assert!(!turn.contains("--restart"), "{turn}");
        for secret in ["--model", "api_key", "token", "http"] {
            assert!(
                !turn.contains(secret),
                "{secret} is in the smoke turn: {turn}"
            );
        }
    }

    /// A docker that made `slow` containers and did not start them, says `out` of the others
    /// and `state` of a container it is asked for: what [`ran`] gives, and what it asked.
    fn asked(slow: usize, out: &str, state: &str) -> (Option<String>, Vec<String>) {
        let asked = std::cell::RefCell::new(Vec::<String>::new());
        let docker = |words: &[String]| {
            let mut asked = asked.borrow_mut();
            asked.push(words.join(" "));
            let runs = asked.iter().filter(|w| w.starts_with("run ")).count();
            let said = match (&*words[0], runs <= slow) {
                ("run", true) => "",
                ("run", false) => out,
                ("ps", true) => "created\n",
                ("ps", false) => state,
                _ => "",
            };
            Ok(said.as_bytes().to_vec())
        };
        let words = |name: &str| ["run", name].map(String::from).to_vec();
        let got = ran(docker, "x", words, |said| said == b"good").unwrap();
        let got = got.map(|said| String::from_utf8(said).unwrap());
        (got, asked.into_inner())
    }

    #[test]
    fn a_run_that_docker_did_not_start_is_made_once_more_and_no_other_is() {
        let name = |time: u8| format!("tehas-smoke-{}-x-{time}", std::process::id());
        let run = |time| format!("run {}", name(time));
        let ask = |time| {
            let name = name(time);
            format!("ps --all --filter name=^{name}$ --format {{{{.State}}}}")
        };
        let gone = |time| format!("rm --force {}", name(time));
        let (first, second) = (1, 2);
        assert_eq!(
            asked(0, "good", ""),
            (Some("good".into()), vec![run(first)])
        );
        // It started: running still, or ended and taken away by docker.
        for state in ["running\n", "exited\n", ""] {
            let once = vec![run(first), ask(first)];
            assert_eq!(
                asked(0, "bad", state),
                (Some("bad".into()), once),
                "{state}"
            );
        }
        let again = vec![run(first), ask(first), gone(first), run(second)];
        assert_eq!(asked(1, "good", ""), (Some("good".into()), again.clone()));
        let judged = [again.clone(), vec![ask(second)]].concat();
        assert_eq!(asked(1, "bad", "exited\n"), (Some("bad".into()), judged));
        let twice = [again, vec![ask(second), gone(second)]].concat();
        assert_eq!(asked(2, "good", ""), (None, twice));
    }

    /// What is said of a good image where docker does not start the first `turns` of its
    /// turns and the first `checks` of its vipune checks, and how often it was asked for each.
    #[test]
    fn a_good_image_is_not_blamed_for_a_container_that_never_started() {
        let of = |turns: usize, checks: usize| {
            let asked = std::cell::RefCell::new([0, 0]);
            let slow = std::cell::Cell::new(false);
            let docker = |words: &[String]| {
                let check = words.iter().any(|w| w == "--cpuset-cpus");
                let said = match &*words[0] {
                    "run" => {
                        let mut asked = asked.borrow_mut();
                        asked[usize::from(check)] += 1;
                        slow.set(asked[usize::from(check)] <= [turns, checks][usize::from(check)]);
                        match (slow.get(), check) {
                            (true, _) => "",
                            (false, true) => "quiet\n",
                            (false, false) => LEAN_ANSWER,
                        }
                    }
                    "ps" if slow.get() => "created\n",
                    _ => "",
                };
                Ok(said.as_bytes().to_vec())
            };
            let verdict = smoked(docker, "tehas/x:1", "1000").unwrap();
            (verdict.word(), asked.into_inner())
        };
        let never = "docker did not start its container";
        assert_eq!(of(0, 0), ("answered", [1, 1]));
        assert_eq!(of(1, 0), ("answered", [2, 1]));
        assert_eq!(of(0, 1), ("answered", [1, 2]));
        assert_eq!(of(2, 0), (never, [2, 0]));
        assert_eq!(of(0, 2), (never, [1, 2]));
    }

    #[test]
    fn the_vipune_run_is_on_one_cpu_as_the_cycle_user_and_offline() {
        let words = vipune_run("tehas/pi-rukas:260101-0000", "1000", 7, "n");
        let held: Vec<&str> = words.iter().map(String::as_str).collect();
        assert_eq!(
            held[..22],
            [
                "run",
                "--pull=never",
                "--rm",
                "--init",
                "--network",
                "none",
                "--name",
                "n",
                "--memory",
                "2g",
                "--pids-limit",
                "512",
                "--cpuset-cpus",
                "7",
                "--user",
                "1000",
                "-e",
                "HOME=/home/vscode",
                "--entrypoint",
                "bash",
                "tehas/pi-rukas:260101-0000",
                "-c",
            ]
        );
        assert_eq!(held.len(), 23);
        let turn = held[22];
        assert!(turn.contains("vipune add "), "{turn}");
        assert!(turn.contains("vipune search "), "{turn}");
        assert_eq!(
            turn.matches("--db-path \"$db/smoke.db\" >/dev/null")
                .count(),
            2
        );
        assert!(turn.ends_with("&& echo quiet"), "{turn}");
        // The thread count has to come from the image, or the run proves nothing.
        assert!(!turn.contains("ORT_"), "{turn}");
        assert!(!held.iter().any(|w| w.contains("ORT_")));
    }

    #[test]
    fn only_the_marker_alone_is_quiet() {
        assert!(vipune_quiet("quiet\n"));
        for noisy in [
            "",
            "quiet",
            "pthread_setaffinity_np failed for thread: 12, index: 3, mask: {4, }, error code: 22\nquiet\n",
            "quiet\nwarning\n",
            include_str!("../../../test/fixtures/smoke-started.json"),
        ] {
            assert!(!vipune_quiet(noisy), "{noisy:?}");
        }
    }

    #[test]
    fn the_cpu_is_the_highest_one_this_process_may_run_on() {
        let status = "Name:\tx\nCpus_allowed:\tffff\nCpus_allowed_list:\t0-3,8,10-11\nMems_allowed_list:\t0\n";
        assert_eq!(highest_cpu(status), Some(11));
        assert_eq!(highest_cpu("Cpus_allowed_list:\t0-15\n"), Some(15));
        assert_eq!(highest_cpu("Cpus_allowed_list:\t0,2,4\n"), Some(4));
        assert_eq!(highest_cpu("Cpus_allowed_list:\t3\n"), Some(3));
        for none in [
            "",
            "Cpus_allowed:\tffff\n",
            "Cpus_allowed_list:\t\n",
            "Cpus_allowed_list:\tx\n",
        ] {
            assert_eq!(highest_cpu(none), None, "{none:?}");
        }
    }

    /// An Incus container with `limits.cpu` moves across CPUs; dockerd keeps
    /// the list it read at its start and refuses a CPU outside it. The lists
    /// are the ones a factory saw (#2519).
    #[test]
    fn a_cpu_docker_refuses_is_tried_again_on_one_both_take() {
        let out = "docker: Error response from daemon: Requested CPUs are not available - requested 79, available: 12,19-20,29-30,32,35,39,46,49,55,65,69,74,87,95\n\nRun 'docker run --help' for more information\n";
        let docker = docker_cpus(out).unwrap();
        assert_eq!(docker.len(), 16);
        let status = "Cpus_allowed_list:\t4,13,17,37,40,47-48,50-51,53,63,67-69,72,79\n";
        let ours = allowed_cpus(status).unwrap();
        assert_eq!(ours.len(), 16);
        assert_eq!(highest_cpu(status), Some(79));
        assert_eq!(shared_cpu(&ours, &docker), Some(69));
        assert_eq!(shared_cpu(&[1, 2], &docker), None);
        for other in [
            "quiet\n",
            "pthread_setaffinity_np failed for thread: 12, index: 3, mask: {4, }, error code: 22\n",
            "docker: Error response from daemon: Requested CPUs are not available - requested 79, available: x\n",
        ] {
            assert_eq!(docker_cpus(other), None, "{other:?}");
        }
    }

    #[test]
    fn a_cpu_list_is_ranges_and_single_cpus() {
        assert_eq!(cpu_list("0-3,8,10-11"), Some(vec![0, 1, 2, 3, 8, 10, 11]));
        assert_eq!(cpu_list(" 7\n"), Some(vec![7]));
        for none in ["", "x", "3-1", "1,,2", "1-"] {
            assert_eq!(cpu_list(none), None, "{none:?}");
        }
    }

    #[test]
    fn the_verb_takes_an_image_and_a_numeric_uid() {
        let args = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(main(&args(&["smoke-run", "img"])), None);
        assert_eq!(main(&args(&["smoke-run", "img", "vscode"])), Some(64));
        assert_eq!(main(&args(&["smoke-run", "img", ""])), Some(64));
    }

    #[test]
    fn both_streams_are_read_as_one() {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "echo out; echo err >&2; echo end"]);
        let bytes = merged_head(&mut cmd).unwrap();
        assert_eq!(String::from_utf8_lossy(&bytes), "out\nerr\nend\n");
    }

    #[test]
    fn an_endless_output_is_read_to_the_tail_and_not_waited_on() {
        let mut cmd = Command::new("yes");
        let bytes = merged_head(&mut cmd).unwrap();
        assert_eq!(bytes.len() as u64, runner::LOG_TAIL);
    }

    #[test]
    fn a_smoke_run_does_not_wait_for_what_docker_left_running() {
        let began = std::time::Instant::now();
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "sleep 60 & echo said"]);
        assert_eq!(merged_head(&mut cmd).unwrap(), b"said\n");
        assert!(began.elapsed() < std::time::Duration::from_secs(40));
    }

    #[test]
    fn a_command_that_cannot_start_is_an_error() {
        let mut cmd = Command::new("/nonexistent/tehas-no-such-program");
        assert!(merged_head(&mut cmd).is_err());
    }

    #[test]
    fn the_answer_fixture_is_a_lean_turn_that_reached_its_own_end() {
        // The document stands last: the events run ahead of it, as the stream
        // of a lean turn runs ahead of the result the runner prints on stdout.
        assert!(LEAN_ANSWER
            .trim_end()
            .lines()
            .last()
            .unwrap()
            .contains("\"schemaVersion\":5"));
        assert_eq!(smoke_verdict(LEAN_ANSWER), Smoke::Answered);
    }
}
