//! The platform line of the factory's health: the checkout a host runs from,
//! and the release it installed. tehasbot status reads both and writes them
//! to the health file; tehas status prints the line.

mod common;

use common::*;
use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;
use tehas_core::home::State;
use tehas_core::testing::GIT_BIN;

/// git with a name and a branch of its own, quiet.
fn g(args: &[&str], date: Option<&str>) {
    let mut c = Command::new(GIT_BIN);
    c.args([
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "-c",
        "init.defaultBranch=main",
    ])
    .args(args);
    if let Some(d) = date {
        c.env("GIT_COMMITTER_DATE", d).env("GIT_AUTHOR_DATE", d);
    }
    let out = c.output().unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn p(path: &Path) -> String {
    path.display().to_string()
}

/// The platform checkout: a clone of a local origin, which a case moves ahead.
fn platform_setup(w: &World) {
    let t = w.t();
    for d in ["origin", "origin.git"] {
        let _ = fs::remove_dir_all(t.join(d));
    }
    let _ = fs::remove_dir_all(w.home.join("platform"));
    let _ = fs::remove_file(w.at().state(State::PlatformFetch));
    let origin = p(&t.join("origin"));
    let bare = p(&t.join("origin.git"));
    g(&["init", "-q", &origin], None);
    g(
        &["-C", &origin, "commit", "-q", "--allow-empty", "-m", "one"],
        None,
    );
    g(&["clone", "-q", "--bare", &origin, &bare], None);
    g(&["clone", "-q", &bare, &p(&w.home.join("platform"))], None);
}

fn origin_ahead(w: &World, commits: usize, date: &str) {
    let origin = p(&w.t().join("origin"));
    for i in 0..commits {
        let m = format!("ahead {i}");
        g(
            &["-C", &origin, "commit", "-q", "--allow-empty", "-m", &m],
            Some(date),
        );
    }
    g(
        &[
            "-C",
            &origin,
            "push",
            "-q",
            &p(&w.t().join("origin.git")),
            "main",
        ],
        None,
    );
}

fn head(w: &World) -> String {
    let out = Command::new(GIT_BIN)
        .arg("-C")
        .arg(w.home.join("platform"))
        .args(["rev-parse", "--short=7", "HEAD"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// `date -u -d <when> +<fmt>`.
fn date(when: &str, fmt: &str) -> String {
    let out = Command::new("date")
        .args(["-u", "-d", when, &format!("+{fmt}")])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

/// `$status && $summary`, the two outputs as one.
fn status_then_summary(w: &World) -> Run {
    let s = w.status();
    if s.rc != 0 {
        return s;
    }
    let r = w.summary(&[]);
    let out = [s.out, r.out]
        .into_iter()
        .filter(|o| !o.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    Run { rc: r.rc, out }
}

fn health(w: &World) -> Value {
    w.live_json("health.json")
}

/// `serve_with`, keeping the stub gh of the PATH for the epics read the
/// ports do not yet answer, with `faults` armed on the way to the sockets.
fn serve_faults(
    w: &World,
    site: tehas_ports::fake::World,
    faults: impl FnOnce(
        tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>,
    ) -> tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>,
) -> Stand {
    let st = w.serve_with(site, faults);
    w.gh_stub(
        r#"case "$*" in
  *subIssues*) cat "$T/epics-page.json" ;;
esac"#,
    );
    st
}

fn platform(w: &World) -> Value {
    w.live_json("platform.json")
}

/// The record of the last fetch is an hour and a second older.
fn fetch_an_hour_ago(w: &World) {
    let text = w.read_home(w.at().state(State::PlatformFetch));
    let last: i64 = text.split_whitespace().next().unwrap().parse().unwrap();
    let then = last - 3601;
    w.home_file(
        w.at().state(State::PlatformFetch),
        &format!("{then} {then}\n"),
    );
}

#[test]
fn platform_an_up_to_date_checkout_is_said_and_passes() {
    let w = World::new("platform-up");
    platform_setup(&w);
    // The status run asks the operator's site: arm one, keeping the
    // stub gh of the PATH for the reads the ports do not answer.
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    let r = status_then_summary(&w);
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(health(&w)["status"], "pass");
    has(
        &r.out,
        &format!(
            "platform  {}, up to date with origin/main, fetched ",
            head(&w)
        ),
    );
    assert_eq!(health(&w)["checks"]["platform"]["behind"], 0);
}

#[test]
fn platform_the_first_poll_with_no_record_of_a_fetch_prints_nothing() {
    let w = World::new("platform-first");
    platform_setup(&w);
    // The status run asks the operator's site: arm one, keeping the
    // stub gh of the PATH for the reads the ports do not answer.
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    let r = w.status();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "");
}

#[test]
fn platform_behind_for_more_than_a_day_is_a_warning_that_says_how_far() {
    let w = World::new("platform-behind");
    platform_setup(&w);
    // The status run asks the operator's site: arm one, keeping the
    // stub gh of the PATH for the reads the ports do not answer.
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    origin_ahead(&w, 2, &date("-2 days", "%FT%TZ"));
    let r = status_then_summary(&w);
    assert_eq!(r.rc, 0, "{}", r.out);
    let day = date("-2 days", "%F");
    assert_eq!(health(&w)["status"], "warn");
    assert_eq!(
        health(&w)["output"],
        format!("The platform is 2 commits behind origin/main since {day}: run tehas update.")
    );
    has(
        &r.out,
        &format!(
            "platform  {}, 2 commits behind origin/main since {day}",
            head(&w)
        ),
    );
}

#[test]
fn platform_behind_for_less_than_a_day_is_said_and_passes() {
    let w = World::new("platform-hours");
    platform_setup(&w);
    // The status run asks the operator's site: arm one, keeping the
    // stub gh of the PATH for the reads the ports do not answer.
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    origin_ahead(&w, 1, &date("-2 hours", "%FT%TZ"));
    let r = status_then_summary(&w);
    assert_eq!(health(&w)["status"], "pass");
    has(&r.out, "1 commits behind origin/main");
}

#[test]
fn platform_the_checkout_is_fetched_at_most_once_an_hour() {
    let w = World::new("platform-hourly");
    platform_setup(&w);
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    w.status();
    origin_ahead(&w, 1, &date("-2 days", "%FT%TZ"));
    w.status();
    assert_eq!(platform(&w)["behind"], 0);
    fetch_an_hour_ago(&w);
    w.status();
    assert_eq!(platform(&w)["behind"], 1);
}

#[test]
fn platform_a_fetch_that_fails_is_no_error_and_is_not_tried_again_for_an_hour() {
    let w = World::new("platform-fetch-fails");
    platform_setup(&w);
    // The status run asks the operator's site: arm one, keeping the
    // stub gh of the PATH for the reads the ports do not answer.
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    fs::rename(w.t().join("origin.git"), w.t().join("origin.gone")).unwrap();
    w.home_file(w.at().state(State::PlatformFetch), "1 1\n");
    let r = w.status();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(r.out, "");
    assert_eq!(platform(&w)["fetchedAt"], "1970-01-01T00:00:01Z");
    let text = w.read_home(w.at().state(State::PlatformFetch));
    let last: i64 = text.split_whitespace().next().unwrap().parse().unwrap();
    assert!(epoch("now") - last < 60, "{text}");
}

#[test]
fn platform_with_github_down_the_checkout_is_still_read() {
    let w = World::new("platform-gh-down");
    platform_setup(&w);
    // The site answers nothing: every read of the run fails, and the
    // checkout is read all the same.
    let _st = serve_faults(&w, tehas_ports::fake::World::new(), |f| {
        let down = tehas_ports::fake::Fault::Server { applied: false };
        f.on(
            tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::List),
            down,
        )
        .on(
            tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::ClosedSince),
            down,
        )
        .on(
            tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::Count),
            down,
        )
    });
    let r = w.status();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(platform(&w)["behind"], 0);
}

#[test]
fn platform_no_checkout_no_file_and_no_line() {
    let w = World::new("platform-none");
    let _ = fs::remove_dir_all(w.home.join("platform"));
    fs::create_dir_all(&w.live).unwrap();
    fs::write(w.live_file("platform.json"), "{}\n").unwrap();
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    let r = status_then_summary(&w);
    assert!(!w.live_file("platform.json").exists());
    lacks(&r.out, "platform");
    assert_eq!(health(&w)["checks"]["platform"], Value::Null);
}

#[test]
fn platform_a_checkout_host_with_a_current_that_is_not_a_release_stays_on_the_checkout() {
    let w = World::new("platform-not-release");
    platform_setup(&w);
    // The installed version is read from a link with a VERSION and nothing
    // else, which keeps a host whose current is not such a link on its
    // checkout.
    w.home_file("versions/v0.9.0/VERSION", "v0.9.0\n");
    w.home_file("current", "");
    let _st = w.serve_keeping_gh(tehas_ports::fake::World::new());
    let r = status_then_summary(&w);
    has(
        &r.out,
        &format!(
            "platform  {}, up to date with origin/main, fetched ",
            head(&w)
        ),
    );
    assert_eq!(health(&w)["checks"]["platform"]["release"], Value::Null);
}
