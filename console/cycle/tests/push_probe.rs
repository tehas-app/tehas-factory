//! The push probe, as the poll's unit runs it: `tehasbot push-probe` through
//! the real console. It asks the sandbox what a start's push check asks, for no
//! issue, takes the fault off or writes it fresh, and leaves nothing behind.

mod work;

use serde_json::Value;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};
use tehas_core::home::{Home, State, TokenDir};
use work::{has, lacks, World};

const OLD: &str = r#"{"at":"2026-10-01T00:00:00Z","login":"tehas-bot","line":"denied"}"#;
const NEWER: &str = r#"{"at":"2026-10-02T00:00:00Z","login":"tehas-bot","line":"a start's own"}"#;

fn state(w: &World, s: State) -> PathBuf {
    Home::new(&w.home).state(s)
}

/// A host whose fault is on file.
fn faulted(name: &str) -> World {
    let w = World::new(name);
    w.home_file(state(&w, State::PushFault), format!("{OLD}\n"));
    w
}

fn fault(w: &World) -> String {
    fs::read_to_string(state(w, State::PushFault))
        .unwrap_or_default()
        .trim_end()
        .to_string()
}

/// The fault on file, read.
fn kept(w: &World) -> Value {
    serde_json::from_str(&fault(w)).unwrap()
}

/// Every docker call but `info`, its words joined by spaces.
fn docker(w: &World) -> Vec<String> {
    fs::read_dir(w.path("calls"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("docker.args."))
        .map(|e| {
            fs::read_to_string(e.path())
                .unwrap()
                .trim_end()
                .replace('\n', " ")
        })
        .collect()
}

/// Nothing of the probe is left on disk, and its container was removed last.
#[track_caller]
fn nothing_left(w: &World) {
    assert!(!state(w, State::PushProbe).exists());
    assert!(docker(w).contains(&"rm -f tehas-push-probe".to_string()));
}

/// Wait up to 30 seconds for `file`.
#[track_caller]
fn wait_for(file: PathBuf) {
    let end = Instant::now() + Duration::from_secs(30);
    while !file.exists() {
        assert!(Instant::now() < end, "{} never came", file.display());
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_probe_that_can_push_takes_the_fault_off_and_leaves_nothing() {
    let w = faulted("probe-good");
    let r = w.push_probe();
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "the sandbox can push");
    assert_eq!(fault(&w), "");
    nothing_left(&w);
}

/// What the container of the probe is given, whole: a start's push check, with
/// a tree of its own, no model key and no setting of the runner.
#[test]
fn the_probes_container_gets_what_a_starts_push_check_gets_and_no_issue() {
    let w = faulted("probe-words");
    w.env("CUSTOM_KEY", "k");
    assert_eq!(w.push_probe().rc, 0);
    let probe = w.preflight_args();
    w.clear_calls();
    w.issue_is("Words.", "", "");
    w.approve(
        7,
        "alice",
        "approved",
        work::epoch("2026-10-01T00:00:00Z"),
        &[],
    );
    w.work7();
    let start = w.preflight_args();
    let values = |words: &[String], flag: &str| work::security_of(words, flag);
    for flag in [
        "--cap-drop",
        "--cap-add",
        "--security-opt",
        "--tmpfs",
        "--add-host",
        "--network",
        "--user",
        "-w",
    ] {
        assert_eq!(values(&probe, flag), values(&start, flag), "{flag}");
    }
    let token = Home::new(&w.home).token_dir(TokenDir::Cycle);
    let tree = state(&w, State::PushProbe).join("tree");
    let inside = w.inside.display();
    let mounts = values(&probe, "-v");
    assert_eq!(mounts[0], format!("{}:{inside}", tree.display()));
    assert_eq!(mounts[1..], values(&start, "-v")[1..]);
    assert!(mounts[1].starts_with(&token.display().to_string()) && mounts[1].ends_with(":ro"));
    assert_eq!(mounts.len(), 2);
    // Every variable of the probe's is a start's too, but for git's name and
    // mail, which a push needs none of. The token is none.
    let vars = values(&probe, "-e");
    let of_start = values(&start, "-e");
    for v in &vars {
        let same = |x: &String| x == v || (v.ends_with('=') && x.starts_with(v.as_str()));
        assert!(of_start.iter().any(same), "{v}");
        assert!(!v.contains("ghs_"), "{v}");
    }
    assert_eq!(values(&probe, "--name"), ["tehas-push-probe"]);
    let git = |words: &[String]| {
        words[words.iter().position(|a| a == "--entrypoint").unwrap()..].to_vec()
    };
    assert_eq!(git(&probe), git(&start));
}

#[test]
fn a_probe_that_is_refused_writes_the_fault_fresh() {
    let w = faulted("probe-refused");
    w.env("PUSH_RC", "1");
    let r = w.push_probe();
    assert_eq!(r.rc, 3, "{}", r.out);
    has(&r.out, work::PUSH_TOLD);
    let kept = kept(&w);
    assert_eq!(kept["line"], work::PUSH_TOLD);
    assert_ne!(kept["at"], "2026-10-01T00:00:00Z");
    nothing_left(&w);
}

/// The health page shows the fault to everybody who reaches it, and git can be stopped in
/// the middle of a token: neither the probe nor a start keeps a word of its text.
#[test]
fn a_token_that_git_was_stopped_in_is_in_no_fault() {
    for (rc, told) in [
        ("137", "the push check did not end within 300s"),
        ("143", tehas_core::broken_off::NOT_SHOWN),
    ] {
        let w = faulted(&format!("probe-cut-{rc}"));
        w.env("PUSH_RC", rc);
        w.env("PUSH_SAYS", "fatal: no https://made0up2token3kV7q");
        let r = w.push_probe();
        assert_eq!(r.rc, 3, "{}", r.out);
        assert_eq!(kept(&w)["line"], told);
        lacks(&r.out, "made0up");
        w.home_file(state(&w, State::PushFault), format!("{OLD}\n"));
        w.fresh();
        w.under_cycle();
        w.issue_is("Words.", "", "");
        w.writes_to_site();
        let r = w.work7();
        assert_eq!(r.rc, 3, "{}", r.out);
        assert_eq!(kept(&w)["line"], told);
        // git's words do not say that the time ran out, so the start's own log does.
        let logged = r.out.lines().any(|line| line.trim() == told);
        assert_eq!(logged, rc == "137", "{}", r.out);
    }
}

/// A host that cannot ask learned nothing: the fault stays as it was, to the
/// byte.
#[test]
fn a_host_that_cannot_ask_leaves_the_fault_and_warns() {
    // Docker cannot start the container.
    let w = faulted("probe-no-docker");
    w.env("PUSH_RC", "125");
    let r = w.push_probe();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "WARN: the sandbox could not be asked whether it can push",
    );
    assert_eq!(fault(&w), OLD);
    nothing_left(&w);
    // The cycle token is not to be had.
    let w = faulted("probe-no-token");
    fs::remove_dir_all(Home::new(&w.home).token_dir(TokenDir::Cycle)).unwrap();
    let r = w.push_probe();
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(fault(&w), OLD);
    assert!(
        w.preflight_args().is_empty(),
        "no container without a token"
    );
    nothing_left(&w);
    // The image is older than the host.
    let w = faulted("probe-old-image");
    w.touch("helper.absent");
    let r = w.push_probe();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "is older than this host");
    assert_eq!(fault(&w), OLD);
}

/// A start that was refused while the probe ran wrote what stands now, and the
/// probe's own answer is older than it.
#[test]
fn a_probe_that_passes_leaves_a_fault_written_after_it_began() {
    for (name, before) in [("probe-newer", true), ("probe-newer-first", false)] {
        let w = faulted(name);
        if !before {
            fs::remove_file(state(&w, State::PushFault)).unwrap();
        }
        w.touch("push-slow");
        let probe = w.push_probe_cmd(&[]).spawn().unwrap();
        wait_for(w.path("slow-began"));
        let aside = w.path("fault.new");
        fs::write(&aside, NEWER).unwrap();
        fs::rename(&aside, state(&w, State::PushFault)).unwrap();
        w.touch("slow-goes-on");
        let r = probe.wait_with_output().unwrap();
        assert_eq!(r.status.code(), Some(0));
        assert_eq!(fault(&w), NEWER, "{name}");
    }
}

#[test]
fn a_stopped_probe_removes_its_container_and_its_tree_and_keeps_the_fault() {
    let w = faulted("probe-stopped");
    w.touch("push-slow");
    let probe = w.push_probe_cmd(&[]).spawn().unwrap();
    wait_for(w.path("slow-began"));
    let tree = state(&w, State::PushProbe);
    assert!(tree.exists());
    let before = docker(&w).iter().filter(|c| c.starts_with("rm -f")).count();
    let sent = Command::new("kill")
        .args(["-TERM", &probe.id().to_string()])
        .status();
    assert!(sent.unwrap().success());
    // The container goes while its client still waits for it.
    let end = Instant::now() + Duration::from_secs(30);
    while docker(&w).iter().filter(|c| c.starts_with("rm -f")).count() == before {
        assert!(Instant::now() < end, "no container was removed");
        std::thread::sleep(Duration::from_millis(20));
    }
    w.touch("slow-goes-on");
    let r = probe.wait_with_output().unwrap();
    assert_eq!(r.status.code(), Some(143));
    assert!(!tree.exists());
    assert_eq!(fault(&w), OLD, "a check cut short is no answer");
}

/// A probe that was killed outright left its tree, which holds no credential,
/// and its container. The next one takes both away.
#[test]
fn a_probe_removes_what_a_killed_one_left() {
    let w = faulted("probe-killed");
    w.touch("push-slow");
    let mut probe = w.push_probe_cmd(&[]).spawn().unwrap();
    wait_for(w.path("slow-began"));
    probe.kill().unwrap();
    probe.wait().unwrap();
    let left = state(&w, State::PushProbe);
    let grep = Command::new("grep")
        .args(["-r", "ghs_"])
        .arg(&left)
        .output()
        .unwrap();
    assert_eq!(
        grep.status.code(),
        Some(1),
        "no token in what is left: {grep:?}"
    );
    w.touch("slow-goes-on");
    w.rm("push-slow");
    // The killed one's client may still end; it holds the lock it was handed.
    let end = Instant::now() + Duration::from_secs(30);
    let r = loop {
        let r = w.push_probe();
        if r.rc != 1 || Instant::now() > end {
            break r;
        }
        lacks(&r.out, "cannot push");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(fault(&w), "");
    nothing_left(&w);
}

/// What the unit runs after a probe that was killed: nothing is left, without
/// waiting for the next probe, and the fault stays.
#[test]
fn a_clean_after_a_kill_removes_the_container_and_the_tree() {
    let w = faulted("probe-clean");
    w.home_file(state(&w, State::PushProbe).join("tree/x"), "x");
    let r = w.push_probe_cmd(&["--clean"]).output().unwrap();
    assert_eq!(r.status.code(), Some(0));
    nothing_left(&w);
    assert!(w.preflight_args().is_empty(), "no push was tried");
    assert_eq!(fault(&w), OLD);
}
