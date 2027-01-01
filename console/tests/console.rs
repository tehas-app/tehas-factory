//! The console as tehas-cycle work runs it: started beside a cycle, stopped with
//! TERM when the cycle has ended.

use std::fs;
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};
use tehas_core::testdir::TestDir;

const CONSOLE: &str = env!("CARGO_BIN_EXE_console");

// A directory of this test process's own: two runs at once never share one.
fn scratch(name: &str) -> TestDir {
    TestDir::new(&format!("console-{name}"))
}

// A day as the transcript directories are named, from the clock: the console
// does not list a day long before the cycle, so fixed dates would age out.
fn day(when: &str) -> String {
    let out = Command::new("date")
        .args(["-u", "-d", when, "+%F"])
        .output()
        .unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

// What the file holds, without the time each line begins with.
fn said(out: &PathBuf) -> Vec<String> {
    let text = fs::read_to_string(out).unwrap_or_default();
    text.lines()
        .map(|l| l.get(9..).unwrap_or("").to_string())
        .collect()
}

fn wait_for(out: &PathBuf, lines: usize) {
    let started = Instant::now();
    while said(out).len() < lines {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "the console wrote {:?}",
            said(out)
        );
        sleep(Duration::from_millis(50));
    }
}

// One write to the end of a log, as the runner adds its lines. A pass that
// wrote the file again from its start would be read in full, and the follower
// would see bytes the cycle never added.
fn append(path: &PathBuf, bytes: &str) {
    use std::io::Write;
    fs::OpenOptions::new()
        .append(true)
        .open(path)
        .unwrap()
        .write_all(bytes.as_bytes())
        .unwrap();
}

#[test]
fn a_cycle_becomes_a_console_file_and_a_stop_reads_the_last_lines() {
    let dir = scratch("cycle");
    let (progress, runs, out) = (
        dir.join("work-7.ndjson"),
        dir.join("runs"),
        dir.join("console-7.txt"),
    );
    fs::write(&out, "").unwrap();
    // A transcript of an earlier cycle: it must not be replayed.
    let (yesterday, today) = (day("yesterday"), day("today"));
    fs::create_dir_all(runs.join(&yesterday)).unwrap();
    let old = runs.join(&yesterday).join("aa-bb-coder.json");
    fs::write(&old, "{\"type\":\"message\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"old\"}]}}\n").unwrap();
    let hour_ago = std::time::SystemTime::now() - Duration::from_secs(3600);
    fs::File::options()
        .write(true)
        .open(&old)
        .unwrap()
        .set_modified(hour_ago)
        .unwrap();
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - 5;

    let mut console = Command::new(CONSOLE)
        .args([
            "--progress",
            progress.to_str().unwrap(),
            "--runs",
            runs.to_str().unwrap(),
        ])
        .args([
            "--out",
            out.to_str().unwrap(),
            "--since",
            &since.to_string(),
        ])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_for(&out, 1);

    // A resumed cycle writes an event again under the same key: one entry.
    let step =
        "{\"v\":1,\"kind\":\"step-started\",\"key\":\"7:0:1\",\"event\":{\"step\":\"explore\"}}\n";
    let unstable =
        "{\"v\":1,\"kind\":\"dispatch-failed\",\"unstable\":true,\"event\":{\"role\":\"ops\"}}\n";
    fs::write(
        &progress,
        format!("{{\"v\":1,\"kind\":\"log\",\"message\":\"cycle started\"}}\nnot json\n{step}{unstable}{step}"),
    )
    .unwrap();
    fs::create_dir_all(runs.join(&today)).unwrap();
    fs::write(
        runs.join(&today).join("aa-bb-coder.json"),
        "{\"type\":\"message\",\"message\":{\"role\":\"assistant\",\"content\":[{\"type\":\"toolCall\",\"name\":\"bash\",\"arguments\":{\"command\":\"echo GH_TOKEN=abc123\"}}]}}\n",
    )
    .unwrap();
    wait_for(&out, 4);

    // Written just before the stop: the last pass still reads it. Added to
    // the end, never rewritten: a follower whose poll lands in a truncate
    // window rewinds and replays the whole file, and the unkeyed log line
    // prints twice (#3707).
    append(
        &progress,
        "{\"v\":1,\"kind\":\"log\",\"message\":\"handoff\"}\n",
    );
    // A line too long to be one: left out, and said.
    append(&progress, &"x".repeat(tehas_core::file::READ_BOUND_LEN + 1));
    append(&progress, "\n");
    let killed = Command::new("kill")
        .args(["-TERM", &console.id().to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    assert!(console.wait().unwrap().success());

    assert_eq!(
        said(&out),
        [
            "tehas      console attached, waiting for the cycle",
            "driver     cycle started",
            "driver     --- explore started (round 1)",
            "coder      $ echo GH_TOKEN=***",
            "driver     handoff",
            "tehas      log lines over 1 MiB left out: 1",
            "tehas      cycle ended, console detached",
        ]
    );
}

// A console that a failed test leaves running would hold cargo's output open.
struct Stopped(std::process::Child);
impl Drop for Stopped {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The harm: a console that anyone is served has the name of the account, in a path
/// that a tool printed; or it has a secret, for the path was changed before the mask
/// looked.
#[test]
fn no_entry_names_the_home_and_a_secret_in_a_path_stays_hidden() {
    let dir = scratch("home");
    let home = dir.join("home/bo-tester");
    let (live, runs) = (home.join("tehas/live"), dir.join("runs"));
    let today = runs.join(day("today"));
    fs::create_dir_all(&live).unwrap();
    fs::create_dir_all(&today).unwrap();
    let (progress, out) = (dir.join("work-7.ndjson"), live.join("console-7.txt"));
    let at = home.display().to_string();
    let (word, path) = ("Vq7wRt2LmZ9k", format!("{at}/keys/Hn4sPd8XcB3j"));
    let shaped: String = (at.chars())
        .map(|c| match c {
            c if c.is_ascii_digit() => '0',
            c if c.is_ascii_alphabetic() => 'x',
            c => c,
        })
        .collect();
    let log = |text: &str| {
        let line = serde_json::json!({"v": 1, "kind": "log", "message": text});
        format!("{line}\n")
    };
    let late = format!("{at}/keys/Qy8sVb3KdT6m");
    // The cut falls inside the name of the account.
    let long = format!("{}{at}/x", "y ".repeat((1200 - at.len()) / 2 + 2));
    // And before that name, as in a home such as `/srv/<account>/home`: what is left of the
    // home is no name that is known, so the home goes before the cut.
    let front = dir.display().to_string();
    let early = format!("{}{at}/x", "y ".repeat((1200 - front.len() - 2) / 2));
    fs::write(
        &progress,
        [
            log(&format!("in {at}/tehas/work/widget/src/lib.rs:3")),
            log(&format!("{at}/{word}/a {word} {path}")),
            log(&format!("late {at}/keys/Zt6nLp3QwV8y")),
            log(&long),
            log(&early),
            // A program that escapes the slashes of its JSON.
            log(&format!("{}\\/escaped", at.replace('/', "\\/"))),
            log(&format!("too {}", late.replace('/', "\\/"))),
            // A tool that wraps its lines with a return.
            log(&format!("{}/wrapped", at.replace("tester", "tes\rter"))),
        ]
        .concat(),
    )
    .unwrap();
    let result = serde_json::json!({"type": "message", "message": {
        "role": "toolResult", "content": [{"type": "text", "text": format!("{at}\n{at}/b")}]}});
    fs::write(today.join("aa-bb-coder.json"), format!("{result}\n")).unwrap();
    let mut console = Stopped(
        Command::new(CONSOLE)
            .arg("--progress")
            .arg(&progress)
            .arg("--runs")
            .arg(&runs)
            .arg("--out")
            .arg(&out)
            .args(["--since", "0"])
            .env("HOME", &home)
            .env("A_SECRET", word)
            .env("B_SECRET", &path)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    wait_for(&out, 12);
    let killed = Command::new("kill")
        .args(["-TERM", &console.0.id().to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    assert!(console.0.wait().unwrap().success());
    let text = fs::read_to_string(&out).unwrap();
    let named = &at[..at.len() - "tester".len()];
    for shown in [named, &front] {
        assert!(
            !text.contains(shown),
            "{shown} of the home is shown: {text}"
        );
    }
    for hidden in [word, "Hn4sPd8XcB3j"] {
        assert!(!text.contains(hidden), "{text}");
    }
    let factory = format!("in {shaped}/xxxxx/work/widget/src/lib.rs:3");
    for shown in [
        factory,
        format!("{shaped}/***/a ***"),
        format!("{shaped}/b"),
        format!("{shaped}/wrapped"),
        format!("{}\\/escaped", shaped.replace('/', "\\/")),
    ] {
        assert!(text.contains(&shown), "{shown}: {text}");
    }
    // A secret that was set after the cycle began: the verb that reads the file knows
    // it, and the program that wrote the file did not.
    let read = Command::new(CONSOLE)
        .arg("front")
        .arg(dir.join("libexec"))
        .args(["1000", "/bin/bash", "tehas", "console", "7"])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &home)
        .env("TEHAS_HOME", home.join("tehas"))
        .env("LATE_SECRET", format!("{at}/keys/Zt6nLp3QwV8y"))
        // It begins inside the home, and is written as the program wrote it.
        .env(
            "TOO_SECRET",
            late[dir.display().to_string().len() + 1..].replace('/', "\\/"),
        )
        .output()
        .unwrap();
    let answer = String::from_utf8_lossy(&read.stdout);
    assert!(answer.contains("late ***\n"), "{answer}");
    for hidden in ["Zt6nLp3QwV8y", "Qy8sVb3KdT6m"] {
        assert!(!answer.contains(hidden), "{answer}");
    }
    assert!(text.contains("Qy8sVb3KdT6m"), "{text}");
}

#[test]
fn more_transcripts_than_the_process_may_open_are_all_shown() {
    let dir = scratch("many");
    let (progress, runs, out) = (
        dir.join("work-8.jsonl"),
        dir.join("runs"),
        dir.join("console-8.txt"),
    );
    let today = runs.join(day("today"));
    fs::create_dir_all(&today).unwrap();
    // Taken before the first file is written: a busy disk can need more than
    // the five seconds for the hundred, and the console shows no older file.
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - 5;
    let count = 100;
    for n in 0..count {
        fs::write(
            today.join(format!("aa-bb-r{n}.json")),
            format!("{{\"type\":\"message\",\"message\":{{\"role\":\"assistant\",\"content\":[{{\"type\":\"text\",\"text\":\"hello {n}\"}}]}}}}\n"),
        )
        .unwrap();
    }
    let mut console = Stopped(
        Command::new("bash")
            .args(["-c", "ulimit -n 30 && exec \"$0\" \"$@\"", CONSOLE])
            .args(["--progress", progress.to_str().unwrap()])
            .args(["--runs", runs.to_str().unwrap()])
            .args(["--out", out.to_str().unwrap()])
            .args(["--since", &since.to_string()])
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    wait_for(&out, count + 1);
    let killed = Command::new("kill")
        .args(["-TERM", &console.0.id().to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    assert!(console.0.wait().unwrap().success());
    let lines = said(&out);
    for n in 0..count {
        assert!(
            lines.iter().any(|l| l.ends_with(&format!(" hello {n}"))),
            "{n}: {lines:?}"
        );
    }
}

#[test]
fn a_removed_console_file_is_made_again() {
    let dir = scratch("removed");
    let (progress, runs, out) = (
        dir.join("work-9.jsonl"),
        dir.join("runs"),
        dir.join("console-9.txt"),
    );
    let mut console = Stopped(
        Command::new(CONSOLE)
            .args(["--progress", progress.to_str().unwrap()])
            .args(["--runs", runs.to_str().unwrap()])
            .args(["--out", out.to_str().unwrap(), "--since", "0"])
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    wait_for(&out, 1);
    fs::remove_file(&out).unwrap();
    let started = Instant::now();
    while !out.exists() {
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "not made again"
        );
        sleep(Duration::from_millis(50));
    }
    fs::write(
        &progress,
        "{\"v\":1,\"kind\":\"log\",\"message\":\"after\"}\n",
    )
    .unwrap();
    wait_for(&out, 1);
    let killed = Command::new("kill")
        .args(["-TERM", &console.0.id().to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    let started = Instant::now();
    assert!(console.0.wait().unwrap().success());
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(
        said(&out),
        [
            "driver     after",
            "tehas      cycle ended, console detached"
        ]
    );
}

/// A cycle that is killed leaves two programs that hold its lock: the client of
/// its container, which keeps the issue's place for as long as the container
/// works, and this one, which ends. The cycle is a shell here, and so is the client.
#[test]
fn the_console_of_a_killed_cycle_ends_and_the_client_keeps_the_lock() {
    let dir = scratch("killed-cycle");
    let lock = dir.join("5.lock");
    let ended = dir.join("container-ended");
    let script = r#"exec 9>>"$1"; flock 9
"$2" --progress "$3/p" --runs "$3/r" --out "$3/out" --since 1 --parent $$ & echo $!
bash -c 'while [ ! -e "$0" ]; do sleep 0.05; done' "$4" & echo $!
wait"#;
    let mut cycle = Command::new("bash")
        .args(["-c", script, "cycle"])
        .args([&lock, &PathBuf::from(CONSOLE), &dir.to_path_buf(), &ended])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut said = BufReader::new(cycle.stdout.take().unwrap()).lines();
    let mut pid = || said.next().unwrap().unwrap().parse::<u32>().unwrap();
    let (console, client) = (pid(), pid());
    wait_for(&dir.join("out"), 1);
    // The lock is with whoever has its file open, as the cycle handed it down.
    let holds = |pid: u32| {
        let files = fs::read_dir(format!("/proc/{pid}/fd"));
        let mut files = files.into_iter().flatten().flatten();
        files.any(|f| fs::read_link(f.path()).is_ok_and(|to| to == lock))
    };
    assert!(holds(console) && holds(client));
    // It goes on for as long as its cycle does.
    sleep(Duration::from_secs(1));
    assert!(holds(console));

    cycle.kill().unwrap();
    cycle.wait().unwrap();
    let within = |done: &dyn Fn() -> bool| {
        let began = Instant::now();
        while !done() && began.elapsed() < Duration::from_secs(20) {
            sleep(Duration::from_millis(50));
        }
        done()
    };
    let console_gone = within(&|| !holds(console));
    let client_holds = holds(client);
    fs::write(&ended, "").unwrap();
    let free = within(&|| tehas_core::lock::probe(&lock) == tehas_core::lock::Probe::Free);
    if !console_gone {
        let _ = Command::new("kill").arg(console.to_string()).status();
    }
    assert!(console_gone, "the console holds the lock on");
    assert!(client_holds, "the client let go before its container ended");
    assert!(free, "the lock is held when both are gone");
}

#[test]
fn a_missing_argument_is_a_usage_error() {
    let run = |args: &[&str]| Command::new(CONSOLE).args(args).output().unwrap();
    let none = run(&[]);
    assert_eq!(none.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&none.stderr),
        "console: --since is required\n"
    );
    let no_out = run(&["--since", "1", "--progress", "a", "--runs", "b"]);
    assert_eq!(no_out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&no_out.stderr),
        "console: --out is required\n"
    );
    for since in ["soon", "-5", "1.5", "18446744073709551615"] {
        let bad = run(&[
            "--since",
            since,
            "--progress",
            "a",
            "--runs",
            "b",
            "--out",
            "c",
        ]);
        assert_eq!(bad.status.code(), Some(2), "{since}");
    }
    let all = [
        "--since",
        "1",
        "--progress",
        "a",
        "--runs",
        "b",
        "--out",
        "c",
    ];
    for (parent, says) in [
        (&["--parent", "init"][..], "--parent is not a process: init"),
        (&["--parent"], "--parent is required"),
    ] {
        let bad = run(&[&all, parent].concat());
        assert_eq!(bad.status.code(), Some(2), "{parent:?}");
        let said = String::from_utf8_lossy(&bad.stderr).into_owned();
        assert_eq!(said, format!("console: {says}\n"));
    }
}

#[test]
fn a_console_file_that_cannot_be_written_ends_it_with_1() {
    let dir = scratch("unwritable");
    let out = dir.join("no-such-directory/console.txt");
    let run = Command::new(CONSOLE)
        .args([
            "--progress",
            "a",
            "--runs",
            "b",
            "--since",
            "1",
            "--out",
            out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(1));
}

// The disk the console file is on is the one its complaints go to.
#[test]
fn the_exit_status_holds_when_stderr_cannot_be_written() {
    let dir = scratch("full");
    let out = dir.join("no-such-directory/console.txt");
    let run = |args: &[&str]| {
        let full = fs::File::options().write(true).open("/dev/full").unwrap();
        let mut console = Command::new(CONSOLE);
        console.args(args).stderr(full).status().unwrap().code()
    };
    assert_eq!(run(&[]), Some(2));
    let out = out.to_str().unwrap();
    assert_eq!(
        run(&[
            "--progress",
            "a",
            "--runs",
            "b",
            "--since",
            "1",
            "--out",
            out
        ]),
        Some(1)
    );
}

#[test]
fn an_argument_that_is_not_text_is_a_usage_error() {
    use std::os::unix::ffi::OsStrExt;
    let odd = std::ffi::OsStr::from_bytes(b"c\xff.txt");
    let run = Command::new(CONSOLE)
        .args(["--progress", "a", "--runs", "b", "--since", "1", "--out"])
        .arg(odd)
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&run.stderr),
        "console: an argument is not UTF-8\n"
    );
}

#[test]
fn the_mask_alone_is_standard_input_to_standard_output() {
    use std::io::Write;
    let mut console = Command::new(CONSOLE)
        .arg("--mask")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    // Built here, not written out: this file is linted too.
    let address = [10, 20, 30, 40].map(|part| part.to_string()).join(".");
    let line = format!("step 3 models at {address}:8086 and 192.0.2.7, GH_TOKEN=abc\n");
    console
        .stdin
        .take()
        .unwrap()
        .write_all(line.as_bytes())
        .unwrap();
    let run = console.wait_with_output().unwrap();
    assert_eq!(run.status.code(), Some(0));
    assert_eq!(
        String::from_utf8_lossy(&run.stdout),
        "step 3 models at [private address]:8086 and 192.0.2.7, GH_TOKEN=***\n"
    );
}

// The mask alone holds a piece of its input at a time, however long the input is: the second
// 32 MiB take no more than the first. What it holds itself is asked of the kernel behind each
// MiB, the pages that stand in no file: those of the program's own file come and go with the
// host, and are the larger part of all that it has in memory.
#[test]
fn the_mask_alone_holds_a_bounded_memory_however_long_its_input() {
    use std::io::{BufRead, BufReader, Write};
    let token = format!("ghp_{}", "A1b2".repeat(9));
    let lines = format!("12:00:00 agent the cycle reads a file\npush with {token} failed\n");
    let (half, a_mib) = (32, (1 << 20) / lines.len());
    let mut console = Command::new(CONSOLE)
        .arg("--mask")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = console.stdin.take().unwrap();
    let output = console.stdout.take().unwrap();
    let reader = std::thread::spawn(move || {
        let want = [
            "12:00:00 agent the cycle reads a file",
            "push with ghp_*** failed",
        ];
        let read = BufReader::new(output).lines().map(Result::unwrap);
        let (mut n, mut other) = (0, 0);
        for line in read {
            other += usize::from(line != want[n % 2]);
            n += 1;
        }
        (n, other)
    });
    let maps = format!("/proc/{}/smaps_rollup", console.id());
    let held = || -> u64 {
        let maps = fs::read_to_string(&maps).unwrap();
        let own = maps
            .lines()
            .find_map(|line| line.strip_prefix("Anonymous:"));
        let kb = own.and_then(|own| own.trim().strip_suffix(" kB"));
        kb.and_then(|kb| kb.trim().parse().ok()).unwrap()
    };
    let mut most_of_half = || {
        let behind_each = (0..half).map(|_| {
            for _ in 0..a_mib {
                input.write_all(lines.as_bytes()).unwrap();
            }
            held()
        });
        behind_each.max().unwrap()
    };
    let (first, second) = (most_of_half(), most_of_half());
    drop(input);
    assert_eq!(console.wait().unwrap().code(), Some(0));
    assert_eq!(reader.join().unwrap(), (2 * 2 * half * a_mib, 0));
    // One huge page more is the kernel's own choice.
    let said = format!("the mask held {first} kB in the first 32 MiB, {second} kB in the second");
    assert!(first > 0 && first < 16 << 10, "{said}");
    assert!(second <= first + (2 << 10), "{said}");
}

// tehas-cycle work is tested with a stub for the console, and the console with
// arguments written here: this holds the two to each other.
#[test]
fn work_calls_the_console_by_the_arguments_it_takes() {
    let watch =
        fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/cycle/src/watch.rs")).unwrap();
    for flag in [
        "--progress",
        "--runs",
        "--out",
        "--since",
        "--now",
        "--parent",
    ] {
        let call = format!("\"{flag}\".into()");
        assert!(watch.contains(&call), "the watch does not hold: {call}");
    }
    assert!(!watch.contains("--mask"), "the watch still asks for --mask");
}

// The two lines the watch of a cycle reads for the dashboard's
// status, kept by the console and by no one else.
#[test]
fn the_now_file_holds_the_step_and_the_notice_and_is_written_again_when_they_change() {
    let dir = scratch("now");
    let (progress, runs, out, now) = (
        dir.join("work-10.jsonl"),
        dir.join("runs"),
        dir.join("console-10.txt"),
        dir.join("console-10.txt.now"),
    );
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        - 5;
    let mut console = Stopped(
        Command::new(CONSOLE)
            .args(["--progress", progress.to_str().unwrap()])
            .args(["--runs", runs.to_str().unwrap()])
            .args(["--out", out.to_str().unwrap()])
            .args(["--since", &since.to_string()])
            .args(["--private", "models.lan"])
            .args(["--now", now.to_str().unwrap()])
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    // Nothing of the cycle yet: the step is empty and the notice too.
    let held = |what: &str| {
        let started = Instant::now();
        loop {
            let got = fs::read_to_string(&now).unwrap_or_default();
            if got == what {
                return;
            }
            assert!(
                started.elapsed() < Duration::from_secs(20),
                "the now file holds {:?}, not {what:?}",
                got
            );
            sleep(Duration::from_millis(50));
        }
    };
    held("\n\n");

    let step = "{\"v\":1,\"kind\":\"step-started\",\"event\":{\"step\":\"develop\"}}\n";
    let notice = "{\"v\":1,\"kind\":\"log\",\"message\":\"on models.lan now\\nsecond line\"}\n";
    fs::write(&progress, format!("{step}{notice}")).unwrap();
    // The masked notice, of one line, and the step of the last step-started.
    held("develop\non [private name] now\n");
    let written = fs::metadata(&now).unwrap().modified().unwrap();

    // A line that changes neither is not written again. The log is appended to
    // as the runner writes it: a pass that rewrote the file from its start
    // would be read again in full, not left behind.
    append(
        &progress,
        "{\"v\":1,\"kind\":\"log\",\"message\":\"and again\"}\n",
    );
    wait_for(&out, 4);
    assert_eq!(fs::metadata(&now).unwrap().modified().unwrap(), written);

    // The step and the notice of the next step are written again.
    append(
        &progress,
        "{\"v\":1,\"kind\":\"step-started\",\"event\":{\"step\":\"review\"}}\n\
             {\"v\":1,\"kind\":\"log\",\"message\":\"pi-rukas:driver-event hidden\"}\n\
             {\"v\":1,\"kind\":\"log\",\"message\":\"the handoff\"}\n",
    );
    held("review\nthe handoff\n");

    let killed = Command::new("kill")
        .args(["-TERM", &console.0.id().to_string()])
        .status()
        .unwrap();
    assert!(killed.success());
    assert!(console.0.wait().unwrap().success());
    assert_eq!(fs::read_to_string(&now).unwrap(), "review\nthe handoff\n");
}

// Every Rust source of the workspace that is not test code.
fn sources(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap().flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if path.is_dir() {
            if !["target", "tests", "fixtures"].contains(&name.as_str()) {
                sources(&path, out);
            }
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") {
            out.push(path);
        }
    }
}

#[test]
fn every_host_command_uses_token_env() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut all = Vec::new();
    sources(&root, &mut all);
    assert!(all.len() > 50, "the sources were found: {}", all.len());
    let owns = |rel: &str| {
        rel == "ops/src/github.rs"
            || rel == "core/src/settings.rs"
            || rel.starts_with("core/src/settings/")
            || rel.starts_with("ops/src/setup")
            // Asks the person's own gh, never the shim, who is signed in, to
            // refuse the app's login before it files anything.
            || rel == "src/prototype.rs"
            // The carry module of the 2.2 rename holds the map's words as
            // its table, which is its whole rule.
            || rel == "core/src/carry.rs"
    };
    let mut found = Vec::new();
    for path in all {
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .to_string();
        if owns(&rel) {
            continue;
        }
        let text = tehas_core::testing::product_code(&fs::read_to_string(&path).unwrap());
        for needle in ["TEHAS_ADAPTER_APP_ID", "\"api\", \"user\"", "api user"] {
            if text.contains(needle) {
                found.push(format!("{rel} names {needle}"));
            }
        }
    }
    assert!(
        found.is_empty(),
        "the app is github.rs's alone, and no one asks gh who the token is: {found:#?}"
    );
}

/// To the very end, by the real programs: a secret that stands with escapes in what the
/// driver, an agent and a tool said is in no byte of the console file, and in none that
/// `tehas console` shows of it, also where the verb is not given the secret. What stands on
/// the other lines is there.
#[test]
fn a_secret_written_with_escapes_reaches_no_end_of_the_console() {
    let dir = scratch("escaped");
    let home = dir.join("tehas");
    let (progress, runs) = (dir.join("work-7.jsonl"), dir.join("runs"));
    let layout = tehas_core::home::Home::new(&home);
    let out = layout.live_console(7);
    fs::create_dir_all(layout.live_dir()).unwrap();
    let today = runs.join(day("today"));
    fs::create_dir_all(&today).unwrap();
    let secret = "madeUp\"it\"/4417\u{e9}9026";
    // As a program writes it in a JSON text of its own, and that one in another.
    let once = r"madeUp\u0022it\u0022\/4417\u00e99026".to_string();
    let twice = once.replace('\\', r"\\");
    let json = |text: &str| serde_json::to_string(text).unwrap();
    let texts = [&once, &twice].map(|text| format!("before it\nlogin {text} refused\nbehind it"));
    let mut lines = String::new();
    for (n, text) in texts.iter().enumerate() {
        let text = json(text);
        lines += &format!("{{\"v\":1,\"kind\":\"log\",\"key\":\"k{n}\",\"message\":{text}}}\n");
    }
    fs::write(&progress, lines).unwrap();
    let message = |role: &str, text: &str| {
        let text = json(text);
        format!("{{\"type\":\"message\",\"message\":{{\"role\":\"{role}\",\"content\":[{{\"type\":\"text\",\"text\":{text}}}]}}}}\n")
    };
    let said_by = |role: &str| texts.iter().map(|t| message(role, t)).collect::<String>();
    let talk = said_by("assistant") + &said_by("toolResult");
    fs::write(today.join("aa-bb-coder.json"), talk).unwrap();
    let mut console = Stopped(
        Command::new(CONSOLE)
            .args(["--progress", progress.to_str().unwrap()])
            .args(["--runs", runs.to_str().unwrap()])
            .args(["--out", out.to_str().unwrap(), "--since", "0"])
            .env("MADEUP_SECRET", secret)
            .stdout(Stdio::null())
            .spawn()
            .unwrap(),
    );
    // The first line, and three for each of the six texts.
    wait_for(&out, 1 + 3 * 6);
    let pid = console.0.id().to_string();
    let killed = Command::new("kill").args(["-TERM", &pid]).status().unwrap();
    assert!(killed.success() && console.0.wait().unwrap().success());
    let verb = |given: bool| {
        let mut verb = Command::new(CONSOLE);
        verb.arg("front").arg(dir.join("libexec"));
        verb.args(["1000", "/bin/bash", "tehas", "console", "7"]);
        verb.env_clear().env("PATH", "/usr/bin:/bin");
        verb.env("TEHAS_HOME", &home);
        if given {
            verb.env("MADEUP_SECRET", secret);
        }
        let shown = verb.output().unwrap();
        assert!(shown.status.success(), "{shown:?}");
        String::from_utf8(shown.stdout).unwrap()
    };
    let file = fs::read_to_string(&out).unwrap();
    for (end, text) in [
        ("the file", file),
        ("given", verb(true)),
        ("not given", verb(false)),
    ] {
        for piece in ["madeUp", "it\\", "4417", "9026", "00e9"] {
            assert!(
                !text.contains(piece),
                "a secret is shown in {end}: {piece}\n{text}"
            );
        }
        for (words, many) in [("before it", 6), ("behind it", 6)] {
            assert_eq!(text.matches(words).count(), many, "{end}\n{text}");
        }
    }
}
