//! The runner of gh that the forge's callers share: [`GhRunner`], the trait
//! a call to gh is made through, and [`Bounded`], the runner a host uses,
//! with the reading of a failed call's reason that the runner makes.
//!
//! The forge's terms and their GitHub side stand behind the ports of
//! `tehas-ports`, answered by the operator's adapter host. What stays here
//! is the runner of gh that the host's own programs still make calls with.
//!
//! A failed call's reason is made from a fixed list of error words, so a
//! caller can log why it stopped without holding gh's whole answer, which
//! may name a host or carry a token. Nothing here panics.

/// gh, behind a trait of its own, so the adapter's rules are read without gh,
/// a token or a network: a test hands the adapter a stub that answers from
/// fixtures, and what it decides is the rules alone.
///
/// A runner runs one gh call and owns how: it holds the program, gives the
/// call its bound, and reads its standard output. `args` are the words after
/// the program, which the runner does not repeat, and the reason an adapter
/// holds is the runner's own for the failure, not what gh printed. It is
/// `Send`, so an adapter holding one can be a site's `Send` handle.
pub trait GhRunner: Send {
    /// Run gh with these arguments: its standard output, or the reason it
    /// gave for failing.
    fn run(&mut self, args: &[&str]) -> Result<String, String>;

    /// Run gh with these arguments and `input` on its standard input, the way
    /// a write sends a body: a body may be as long as 1 MiB, past what one
    /// argument may hold (128 KiB), and an argument list is seen by every
    /// process on the host. The reason a call failed never holds the input.
    fn run_input(&mut self, args: &[&str], input: &str) -> Result<String, String> {
        let _ = (args, input);
        Err("this runner takes no input".to_string())
    }

    /// [`GhRunner::run`], and on a failure what gh answered on its standard
    /// output beside the reason. gh exits 1 on any GraphQL `errors` and
    /// prints them there, so an adapter reads the error's type from
    /// `answer`. A runner that keeps no answer gives None.
    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        self.run(args).map_err(|why| Failed { why, answer: None })
    }
}

/// A gh call that failed: the runner's reason, and what gh answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failed {
    /// The runner's own words for the failure, as [`GhRunner::run`] gives
    /// them: never gh's answer, which a host writes and may carry a token.
    pub why: String,
    /// gh's standard output when it exited non-zero of its own and said
    /// something, for the adapter alone to read the error's type from.
    /// None for a call that was killed or signalled. Never logged.
    pub answer: Option<String>,
}

/// Given to every gh call of tehas's own, by `Bounded` and by `call`'s
/// runners: the host's shim then sends a rate-limited write once, so a
/// call's bound is not spent in the shim's minute of waiting. An operator's
/// or a plugin's gh keeps the retry.
pub const GH_NO_RETRY: (&str, &str) = ("TEHAS_GH_RETRY", "0");

/// The host's own gh as a word: the program a host's runner is made from,
/// named once here. A cycle's gh is the sandbox's.
pub const GH: &str = "gh";

/// A program is gh by its file name: `gh` on the PATH, or a shim's path.
pub fn is_gh(program: &str) -> bool {
    std::path::Path::new(program).file_name() == Some(GH.as_ref())
}

/// The runner a host uses: gh of its own, in a bound of its own. One call per
/// [`GhRunner::run`], so nothing one call set is seen by the next. The call
/// has the shim's retry off ([`GH_NO_RETRY`]).
///
/// The child leads a process group and the group is signalled, as `timeout -k`
/// does: TERM first, KILL after the grace, so gh and what it started are
/// gone. A poll holds `state/dispatch.lock` for its whole read, so a gh that
/// never returns would hold the lock for as long as it lives, which is why the
/// bound belongs here and not in the caller's head. The dispatcher's
/// `read::run::run_input_env` is the same bound and the same signals; it is
/// `tehas-dispatch`'s, so the wait is held here where the forge is, and the two
/// go into one with the callers of #800.
/// That wait answers 137 for its own KILL and a child's own exit alike; this
/// one tells them apart (`Ended`), and the merge must keep that.
pub struct Bounded {
    /// The program to run. A host runs its shim, `host/shim/gh`, which takes
    /// the token from `TEHAS_GH_TOKEN` when the caller holds one.
    pub program: String,
    /// How long one call may take before it is stopped.
    pub bound: std::time::Duration,
    /// The grace between TERM and KILL, as `timeout -k` gives.
    pub grace: std::time::Duration,
    /// The token a poll took, handed to the shim as `TEHAS_GH_TOKEN`
    /// (`call::gh_env`), so it asks for none of its own. Never in an
    /// argument, a log or a reason.
    pub token: Option<String>,
}

impl Bounded {
    /// The runner of one program under one bound, with the 5-second grace
    /// `timeout -k` uses by default. A poll gives a call of its own gh the
    /// same bound the dispatcher's reads use: thirty seconds.
    pub fn new(program: impl Into<String>, bound: std::time::Duration) -> Bounded {
        Bounded {
            program: program.into(),
            bound,
            grace: std::time::Duration::from_secs(5),
            token: None,
        }
    }
}

/// A runner that counts each call it makes into `count`, shared with the
/// one who made it: a poll counts the calls of gh its writes made through
/// the adapter as it counts its own.
pub struct Counted {
    pub inner: Box<dyn GhRunner>,
    pub count: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

impl Counted {
    fn one(&self) {
        self.count
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }
}

impl GhRunner for Counted {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.one();
        self.inner.run(args)
    }

    fn run_input(&mut self, args: &[&str], input: &str) -> Result<String, String> {
        self.one();
        self.inner.run_input(args, input)
    }

    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        self.one();
        self.inner.run_answer(args)
    }
}

#[cfg(feature = "mask")]
impl GhRunner for Bounded {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.call(args, None).map_err(|f| f.why)
    }

    /// The input is written on a pipe of its own thread, closed once written,
    /// within the call's bound: a gh that stops reading is stopped with it.
    fn run_input(&mut self, args: &[&str], input: &str) -> Result<String, String> {
        self.call(args, Some(input)).map_err(|f| f.why)
    }

    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        self.call(args, None)
    }
}

/// A runner that tries a read again on a bad minute under the rule of
/// `tehas_core::retry`, for a handle over an adapter that tries nothing
/// twice of its own: `tehas tidy` and `tehasbot status` read the tickets
/// port through it. A write is never tried again: only `run` and
/// `run_answer` of a read go through the rule.
#[cfg(feature = "mask")]
pub struct Retried<R> {
    pub inner: R,
    pub budget: crate::retry::Budget,
    pub sleep: fn(u64),
}

#[cfg(feature = "mask")]
impl<R: GhRunner> GhRunner for Retried<R> {
    fn run(&mut self, args: &[&str]) -> Result<String, String> {
        self.run_answer(args).map_err(|f| f.why)
    }

    fn run_input(&mut self, args: &[&str], input: &str) -> Result<String, String> {
        self.inner.run_input(args, input)
    }

    fn run_answer(&mut self, args: &[&str]) -> Result<String, Failed> {
        use crate::call::Ran;
        use crate::retry::retry_with;
        let Retried {
            inner,
            budget,
            sleep,
        } = self;
        let mut last = None;
        let outcome = retry_with(
            &mut || match inner.run_answer(args) {
                Ok(out) => Ran {
                    status: Some(0),
                    out,
                    err: String::new(),
                    truncated: false,
                    unread: false,
                },
                Err(f) => {
                    let ran = Ran {
                        status: (!f.why.contains("ran out of its")).then_some(1),
                        out: String::new(),
                        err: f.why.clone(),
                        truncated: false,
                        unread: false,
                    };
                    last = Some(f);
                    ran
                }
            },
            budget,
            retried_now,
            &mut |secs| (*sleep)(secs),
        );
        if outcome.ran.ok() {
            return Ok(outcome.ran.out);
        }
        Err(last.unwrap_or(Failed {
            why: outcome.ran.err,
            answer: None,
        }))
    }
}

/// The clock the retry of a read measures its waits against.
#[cfg(feature = "mask")]
fn retried_now() -> Option<u64> {
    u64::try_from(crate::time::now()).ok()
}

#[cfg(feature = "mask")]
impl Bounded {
    fn call(&mut self, args: &[&str], input: Option<&str>) -> Result<String, Failed> {
        let failed = |why: String| Failed { why, answer: None };
        use std::io::{Read, Write};
        use std::os::unix::process::CommandExt;
        use std::process::{Command, Stdio};

        let mut child = Command::new(&self.program)
            .args(args)
            .env(GH_NO_RETRY.0, GH_NO_RETRY.1)
            .envs(crate::call::gh_env(self.token.as_deref()))
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .spawn()
            .map_err(|e| failed(format!("{} could not be run: {e}", self.program)))?;
        // Both pipes are drained on their own thread: a child that fills one
        // while the other is still being read would never get to its end.
        // The answer comes over a channel, not a join: a join waits on the
        // stream's end, which a descendant outside the child's own end can
        // hold open; the deadline below waits on the call.
        let out = child.stdout.take().expect("piped");
        // None when the stream could not be read to its end: an empty answer
        // is then no answer of gh's.
        let drain = |mut s: Box<dyn Read + Send>| {
            let (send, got) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let mut text = Vec::new();
                let answer = s
                    .read_to_end(&mut text)
                    .ok()
                    .map(|_| String::from_utf8_lossy(&text).into_owned());
                let _ = send.send(answer);
            });
            got
        };
        let reading = drain(Box::new(out));
        let reading_err = drain(Box::new(child.stderr.take().expect("piped")));
        // Dropped once written, so gh sees the end of its input. The end of
        // the writing comes over a channel, not a join: a join waits on the
        // thread, whose write a descendant outside the group can hold open
        // by keeping stdin's read end unread; the deadline below waits on
        // the call.
        let writing = child.stdin.take().map(|mut pipe| {
            let text = input.unwrap_or_default().to_string();
            let (send, done) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = pipe.write_all(text.as_bytes());
                let _ = send.send(());
            });
            done
        });

        let ended = wait(&mut child, self.bound, self.grace);
        if let Some(done) = writing {
            let _ = done.recv_timeout(self.grace);
        }
        // The group's end is the child's end: whatever of it still runs
        // holds a pipe open and would hold its drain with it, so it is
        // stopped now. Each drain is then given the grace to see the
        // closing through; one that outlives it means a member ignored the
        // TERM, or left the group before the signals and reaches no KILL,
        // and holds its pipe open for good. The wait after the KILL carries
        // the same deadline as the wait before it: a drain that cannot
        // answer by then is no answer of the call's, None.
        let group = format!("-{}", child.id());
        signal("-TERM", &group);
        let drained = |got: std::sync::mpsc::Receiver<Option<String>>| {
            got.recv_timeout(self.grace).unwrap_or_else(|_| {
                signal("-KILL", &group);
                got.recv_timeout(self.grace).unwrap_or(None)
            })
        };
        let out = drained(reading);
        let err = drained(reading_err).unwrap_or_default();
        match ended {
            Ended::Exit(0) => {
                out.ok_or_else(|| failed(format!("{}'s answer could not be read", self.program)))
            }
            // Outlived its bound: a call that says nothing of itself still
            // says what stopped it.
            Ended::Outlived => Err(failed(format!(
                "{} ran out of its {}s bound",
                self.program,
                self.bound.as_secs()
            ))),
            Ended::Exit(c) => Err(Failed {
                why: why(&err, Some(c)),
                answer: out.filter(|o| !o.is_empty()),
            }),
            // Killed or signalled: a failed read, whatever it printed.
            Ended::Signalled(c) => Err(failed(why(&err, Some(c)))),
        }
    }
}

/// How a call ended.
#[cfg(feature = "mask")]
enum Ended {
    /// The child's own exit status.
    Exit(i32),
    /// Ended by a signal, as 128 plus its number: one sent from outside, or
    /// the KILL after the grace.
    Signalled(i32),
    /// Outlived its bound and ended at the TERM.
    Outlived,
}

/// How the child ended. It leads a group of its own, so the signals go to it
/// and to what it started, as `timeout -k` sends them.
#[cfg(feature = "mask")]
fn wait(
    child: &mut std::process::Child,
    bound: std::time::Duration,
    grace: std::time::Duration,
) -> Ended {
    use std::os::unix::process::ExitStatusExt;
    use std::time::{Duration, Instant};

    // Negative: kill signals the group whose id it is, the child and what it
    // started, not the child alone.
    let group = format!("-{}", child.id());
    let began = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) => {
                return match (s.code(), s.signal()) {
                    (Some(c), _) => Ended::Exit(c),
                    (None, g) => Ended::Signalled(128 + g.unwrap_or(0)),
                }
            }
            Ok(None) if began.elapsed() < bound => std::thread::sleep(Duration::from_millis(20)),
            _ => break,
        }
    }
    signal("-TERM", &group);
    let term = Instant::now();
    while term.elapsed() < grace {
        if let Ok(Some(_)) = child.try_wait() {
            // Stopped by TERM: timeout answers 124.
            return Ended::Outlived;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    signal("-KILL", &group);
    let _ = child.kill();
    let _ = child.wait();
    // One that had to be killed: timeout -k answers 137.
    Ended::Signalled(137)
}

/// One signal to the group, in a call that can neither print nor block.
#[cfg(feature = "mask")]
fn signal(which: &str, group: &str) {
    use std::process::Stdio;

    let _ = std::process::Command::new("kill")
        .args([which, "--", group])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

/// Whether a failed removal answers that the label was not there, which is the
/// state wanted. The status is read whole out of the digits `find_http`
/// located, never as "404" anywhere in the text: a gateway error whose body
/// happens to carry those three digits is no removal. gh's own words
/// `Not Found` count only as the whole reason, never inside one that says
/// something else: a gh that could not start, or a proxy whose host was not
/// found, left the label where it was.
pub fn says_not_found(why: &str) -> bool {
    let w = why.to_ascii_lowercase();
    if w.strip_prefix(": ").unwrap_or(&w).trim() == "not found" {
        return true;
    }
    find_http(&w).is_some_and(|i| &w.as_bytes()[i + 5..i + 8] == b"404")
}

/// Where gh's error stream names a rate limit, plain or secondary, in any
/// case: the leftmost such words, as gh wrote them. The one reading of a
/// limit's words: both digests of a failed gh call (`why`, `call::gh_why`)
/// and the retry rule ask it before any status, so a limit is read whichever
/// line or 4xx status carries it. The digests ask [`unsure_said`] first.
pub fn limit_said(err: &str) -> Option<&str> {
    const WORDS: &str = "rate limit";
    const SECONDARY: &[u8] = b"secondary ";
    let low = err.to_ascii_lowercase();
    let i = low.find(WORDS)?;
    // Bytes, not a str slice: what precedes the words may not be ASCII.
    let from = i
        .checked_sub(SECONDARY.len())
        .filter(|&s| &low.as_bytes()[s..i] == SECONDARY)
        .unwrap_or(i);
    Some(&err[from..i + WORDS.len()])
}

/// Where gh's error stream says its call may have reached GitHub: a 5xx
/// status, a time-out, or a connection reset or unexpected EOF, in any case.
/// The first line that says one, its leftmost, as gh wrote it; a status as
/// `HTTP` and its three digits. The one reading of these signals: both
/// digests (`why`, `call::gh_why`) put it before a limit's words, so a write
/// GitHub may have taken is settled by a read, never sent again as spent.
pub fn unsure_said(err: &str) -> Option<&str> {
    const WORDS: [&str; 4] = ["timed out", "timeout", "connection reset", "unexpected eof"];
    let low = err.to_ascii_lowercase();
    let mut at = 0;
    for line in low.split('\n') {
        let b = line.as_bytes();
        let status = (0..b.len())
            .find(|&i| {
                b.get(i..i + 8).is_some_and(|s| {
                    s.starts_with(b"http 5") && s[6..].iter().all(u8::is_ascii_digit)
                })
            })
            .map(|i| (i, 8));
        if let Some((i, n)) = WORDS
            .iter()
            .filter_map(|w| line.find(w).map(|i| (i, w.len())))
            .chain(status)
            .min_by_key(|&(i, n)| (i, std::cmp::Reverse(n)))
        {
            return Some(&err[at + i..at + i + n]);
        }
        at += line.len() + 1;
    }
    None
}

/// What a failed gh call's answer says of its error: ": " and a signal that
/// it may have been sent anywhere in it ([`unsure_said`]) when the stream
/// also names a limit, else the limit's words anywhere in it
/// ([`limit_said`]), else the first of a fixed list of words in what gh
/// printed, else the exit status. The list is the one the dispatcher's
/// `gh_why` holds, so a caller logs the reason the poll logs. Only these
/// words, or a status: the rest of gh's answer is written by a host and may
/// name one, or carry a token.
pub fn why(err: &str, code: Option<i32>) -> String {
    if let Some(w) = limit_said(err) {
        let said = unsure_said(err).unwrap_or(w).to_ascii_lowercase();
        return match said.strip_prefix("http ") {
            Some(digits) => format!(": HTTP {digits}"),
            None => format!(": {said}"),
        };
    }
    const WORDS: [&str; 6] = [
        "unexpected EOF",
        "connection reset",
        "connection refused",
        "timed out",
        "timeout",
        "no such host",
    ];
    for line in err.lines() {
        let low = line.to_ascii_lowercase();
        // The first line that says anything is the one quoted, and within it
        // the LEFTMOST word of the list, as grep -oE and the dispatcher's
        // regex answer. Only
        // these words, so the rest of gh's answer - a host's address, a token
        // - stays out. The text is cut from `low`, the string that was
        // searched, so the byte offsets of `find` are its own.
        if let Some((i, w)) = WORDS
            .iter()
            .filter_map(|w| low.find(w).map(|i| (i, *w)))
            .min_by_key(|(i, w)| (*i, std::cmp::Reverse(w.len())))
        {
            return format!(": {}", &low[i..i + w.len()]);
        }
        // An HTTP status is gh's own word for the state and is kept whole.
        if let Some(i) = find_http(&low) {
            return format!(": HTTP {}", &low[i + 5..i + 8]);
        }
    }
    match code {
        Some(c) => format!(": gh exited {c}"),
        None => ": gh was stopped by a signal".to_string(),
    }
}

/// Where a lower-case line names an HTTP status: "http " and the digits after
/// it. The digits are checked so that a line that only holds the word is not
/// read as a status.
fn find_http(line: &str) -> Option<usize> {
    let b = line.as_bytes();
    let head = b"http ";
    let mut i = 0;
    while i + head.len() + 3 <= b.len() {
        if b[i..i + head.len()] == head[..] && b[i + 5..i + 8].iter().all(u8::is_ascii_digit) {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The canonical API URL of an issue comment of `repo` (`owner/name`). A pull
/// request's conversation comment is an issue comment too.
pub fn issue_comment_url(repo: &str, id: u64) -> String {
    format!("https://api.github.com/repos/{repo}/issues/comments/{id}")
}

#[cfg(test)]
mod tests {
    /// The GitHub adapter (console/github, `ask_issue` in `ticket.rs`)
    /// reads this form: a question that fails with no reason of the list
    /// is settled by one more REST read. Change it there too.
    #[test]
    fn a_failure_with_no_reason_of_the_list_is_the_exit_status() {
        for err in [
            "",
            "GraphQL: Could not resolve to an Issue with the number of 9.",
        ] {
            assert_eq!(super::why(err, Some(1)), ": gh exited 1", "{err}");
        }
        assert_eq!(super::why("", Some(4)), ": gh exited 4");
    }

    /// gh prints an HTTPError status first, and its message may go on a
    /// line of its own: the limit is read wherever it is, before the status.
    #[test]
    fn a_limit_is_read_before_any_status_in_the_whole_stream() {
        for (err, said) in [
            (
                "HTTP 403: API rate limit exceeded for installation ID 1. (url)",
                ": rate limit",
            ),
            (
                "HTTP 403: Forbidden (url)\nAPI Rate Limit exceeded",
                ": rate limit",
            ),
            (
                "connection refused\nYou have exceeded a SECONDARY rate limit",
                ": secondary rate limit",
            ),
            (
                "HTTP 403: Resource not accessible by integration",
                ": HTTP 403",
            ),
        ] {
            assert_eq!(super::why(err, Some(1)), said, "{err}");
        }
    }

    /// A write GitHub may have taken is settled by a read before it is
    /// sent again: a 5xx, a time-out, a reset or an unexpected EOF anywhere
    /// in the stream is said before a limit's words.
    #[test]
    fn a_sign_the_call_may_have_been_sent_is_read_before_a_limit() {
        for (err, said) in [
            (
                "HTTP 502: Bad Gateway (url)\nAPI rate limit exceeded",
                ": HTTP 502",
            ),
            (
                "API rate limit exceeded\nHTTP 502: Bad Gateway (url)",
                ": HTTP 502",
            ),
            (
                "HTTP 403: rate limit\nhttp 503: Service Unavailable",
                ": HTTP 503",
            ),
            ("API rate limit exceeded\nrequest Timed Out", ": timed out"),
            (
                "Secondary rate limit; read: connection reset by peer",
                ": connection reset",
            ),
            ("rate limit\nunexpected EOF", ": unexpected eof"),
            (
                "HTTP 403: Forbidden\nAPI rate limit exceeded",
                ": rate limit",
            ),
        ] {
            assert_eq!(super::why(err, Some(1)), said, "{err}");
        }
        use super::unsure_said;
        assert_eq!(unsure_said("a\nb timeout c Timed Out"), Some("timeout"));
        assert_eq!(unsure_said("x\n\u{212a} HTTP 504"), Some("HTTP 504"));
        assert_eq!(unsure_said("HTTP 403: Forbidden"), None);
        assert_eq!(unsure_said("http 5x2 connection refused"), None);
    }

    #[test]
    fn a_limit_is_said_in_gh_case_plain_or_secondary() {
        use super::limit_said;
        assert_eq!(limit_said("API Rate Limit exceeded"), Some("Rate Limit"));
        assert_eq!(
            limit_said("a Secondary RATE LIMIT"),
            Some("Secondary RATE LIMIT")
        );
        assert_eq!(
            limit_said("HTTP 403\nsecondary rate limit"),
            Some("secondary rate limit")
        );
        assert_eq!(
            limit_said("\u{212a}secondary rate limit"),
            Some("secondary rate limit")
        );
        assert_eq!(limit_said("\u{212a} rate limit"), Some("rate limit"));
        assert_eq!(limit_said("x-ratelimit-remaining: 0"), None);
        assert_eq!(limit_said("HTTP 403: Forbidden"), None);
    }

    #[test]
    fn a_gh_call_of_call_turns_the_shims_retry_off_and_another_program_is_left_alone() {
        use crate::call::{run, run_grace_env, GRACE};
        let d = crate::testdir::TestDir::new("gh-no-retry");
        let says = "#!/bin/sh\necho \"${TEHAS_GH_RETRY-unset}\"\n";
        let (gh, other) = (d.join("gh"), d.join("not-gh"));
        crate::testing::write_exe(&gh, says).unwrap();
        crate::testing::write_exe(&other, says).unwrap();
        let bound = std::time::Duration::from_secs(10);
        assert_eq!(run(gh.to_str().unwrap(), &[], bound).out, "0\n");
        assert_eq!(run(other.to_str().unwrap(), &[], bound).out, "unset\n");
        let kept = d.join("out");
        let f = std::fs::File::create(&kept).unwrap();
        let rc = run_grace_env(gh.to_str().unwrap(), &[], Some(f), bound, GRACE, &[]);
        assert_eq!(rc, Some(0));
        assert_eq!(std::fs::read_to_string(&kept).unwrap(), "0\n");
    }

    use super::{Bounded, Counted, Failed, GhRunner, Retried};
    use crate::retry::Budget;
    use std::time::{Duration, Instant};

    /// A runner whose program writes each argument on a line of `args` and
    /// its standard input to `input`, then runs `then`.
    fn recording(d: &crate::testdir::TestDir, then: &str) -> Bounded {
        let program = d.join("runner");
        crate::testing::write_exe(
            &program,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" >'{a}'\ncat >'{i}'\n{then}\n",
                a = d.join("args").display(),
                i = d.join("input").display(),
            ),
        )
        .unwrap();
        Bounded::new(program.to_str().unwrap(), Duration::from_secs(10))
    }

    /// A poll's token goes to the shim in `TEHAS_GH_TOKEN` and nowhere else;
    /// a runner given none gives none.
    #[test]
    fn a_token_goes_in_the_environment_never_into_an_argument() {
        let d = crate::testdir::TestDir::new("forge-token");
        let mut runner = recording(&d, "printf '%s' \"${TEHAS_GH_TOKEN:-none}\"");
        assert_eq!(runner.run(&["api", "x"]).unwrap(), "none");
        runner.token = Some("t0ken".into());
        assert_eq!(runner.run(&["api", "x"]).unwrap(), "t0ken");
        let args = std::fs::read_to_string(d.join("args")).unwrap();
        assert!(!args.contains("t0ken"), "{args}");
    }

    /// Each call through a counted runner adds one to the shared count.
    #[test]
    fn a_counted_runner_counts_each_call() {
        let d = crate::testdir::TestDir::new("forge-counted");
        let count = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(0));
        let mut runner = Counted {
            inner: Box::new(recording(&d, "true")),
            count: count.clone(),
        };
        runner.run(&["api", "x"]).unwrap();
        runner.run_input(&["api", "y"], "body").unwrap();
        let _ = runner.run_answer(&["api", "z"]);
        assert_eq!(count.load(std::sync::atomic::Ordering::Relaxed), 3);
    }

    #[test]
    fn an_input_goes_on_standard_input_and_never_into_an_argument() {
        let d = crate::testdir::TestDir::new("forge-run-input");
        let body = format!("{}end", "body ".repeat(200 * 1024 / 5));
        let mut runner = recording(&d, "echo answered");
        let got = runner.run_input(&["api", "repos/x/issues", "--input", "-"], &body);
        assert_eq!(got, Ok("answered\n".to_string()));
        assert_eq!(std::fs::read_to_string(d.join("input")).unwrap(), body);
        let args = std::fs::read_to_string(d.join("args")).unwrap();
        assert_eq!(args, "api\nrepos/x/issues\n--input\n-\n");
    }

    /// The GitHub adapter (console/github, `outcome` in `tickets.rs`)
    /// reads exactly this reason as `SignedOut`: a gh with no credential
    /// exits 4 with gh's own words on its error stream, and none of them
    /// reach the reason. Change it there too.
    #[test]
    fn a_gh_with_no_credential_is_the_exit_status_alone() {
        let d = crate::testdir::TestDir::new("forge-no-credential");
        let mut runner = recording(
            &d,
            "echo 'To get started with GitHub CLI, please run:  gh auth login' >&2\n\
             echo 'Alternatively, populate the GH_TOKEN environment variable with a GitHub API authentication token.' >&2\n\
             exit 4",
        );
        assert_eq!(runner.run(&["api", "x"]), Err(": gh exited 4".to_string()));
        assert_eq!(
            runner.run_input(&["api", "x"], "body"),
            Err(": gh exited 4".to_string())
        );
        let failed = runner.run_answer(&["api", "x"]).unwrap_err();
        assert_eq!(failed.why, ": gh exited 4");
    }

    #[test]
    fn a_failed_call_with_an_input_never_answers_the_input() {
        let d = crate::testdir::TestDir::new("forge-run-input-fails");
        let mut runner = recording(
            &d,
            &format!("cat '{}' >&2\nexit 1", d.join("input").display()),
        );
        let got = runner.run_input(&["api", "x"], "a private body\nof two lines\n");
        let why = got.unwrap_err();
        assert!(!why.contains("private"), "{why}");
        assert_eq!(why, ": gh exited 1");
    }

    #[test]
    fn a_gh_that_never_reads_its_input_is_stopped_within_its_bound() {
        let d = crate::testdir::TestDir::new("forge-run-input-unread");
        let program = d.join("runner");
        crate::testing::write_exe(&program, "#!/bin/sh\nsleep 30\n").unwrap();
        let mut runner = Bounded {
            program: program.to_str().unwrap().to_string(),
            bound: Duration::from_secs(1),
            grace: Duration::from_secs(1),
            token: None,
        };
        let began = Instant::now();
        let got = runner.run_input(&["api", "x"], &"x".repeat(1 << 20));
        assert!(
            began.elapsed() < Duration::from_secs(8),
            "{:?}",
            began.elapsed()
        );
        assert!(got.unwrap_err().contains("ran out of its 1s bound"));
    }

    #[test]
    fn what_a_gh_started_is_stopped_with_it_within_its_bound() {
        let d = crate::testdir::TestDir::new("forge-run-group");
        let program = d.join("runner");
        // A shim whose gh outlives it would hold the pipes open.
        crate::testing::write_exe(&program, "#!/bin/sh\nsleep 30 &\nwait\n").unwrap();
        let mut runner = Bounded {
            program: program.to_str().unwrap().to_string(),
            bound: Duration::from_secs(1),
            grace: Duration::from_secs(1),
            token: None,
        };
        let began = Instant::now();
        let got = runner.run(&["api", "x"]);
        assert!(
            began.elapsed() < Duration::from_secs(8),
            "{:?}",
            began.elapsed()
        );
        assert!(got.unwrap_err().contains("ran out of its 1s bound"));
    }

    /// A child that exits on its own while a descendant it started holds the
    /// pipes open is done: the call answers soon after the child's end, the
    /// group stopped with it. Joining the drains alone would wait on the
    /// descendant, not the child.
    #[test]
    fn a_call_that_exits_leaves_no_descendant_holding_the_pipes() {
        let d = crate::testdir::TestDir::new("forge-run-orphan-pipes");
        let program = d.join("runner");
        crate::testing::write_exe(&program, "#!/bin/sh\nsleep 30 &\nexit 0\n").unwrap();
        let mut runner = Bounded {
            program: program.to_str().unwrap().to_string(),
            bound: Duration::from_secs(10),
            grace: Duration::from_secs(1),
            token: None,
        };
        let began = Instant::now();
        let got = runner.run(&["api", "x"]);
        assert_eq!(got, Ok(String::new()));
        assert!(
            began.elapsed() < Duration::from_secs(8),
            "{:?}",
            began.elapsed()
        );
    }

    /// The group's end does not reach a process that left the group before
    /// the signals: it holds its inherited pipe, its drain never sees the
    /// end, and the final wait must not wait on it forever. The call then
    /// answers a failed read in its own time; the holder, outside the group,
    /// is ended by the only hand left, the test's, by pid.
    #[test]
    fn a_pipe_holder_that_left_the_group_is_answered_as_a_failed_read() {
        let d = crate::testdir::TestDir::new("forge-run-escaped-holder");
        let program = d.join("runner");
        crate::testing::write_exe(
            &program,
            format!(
                "#!/bin/sh\nsetsid sh -c 'trap \"\" TERM INT; echo $$ > {}; exec sleep 60' &\nexit 0\n",
                d.join("hold.pid").display()
            ),
        )
        .unwrap();
        let mut runner = Bounded {
            program: program.to_str().unwrap().to_string(),
            bound: Duration::from_secs(10),
            grace: Duration::from_secs(1),
            token: None,
        };
        let began = Instant::now();
        let got = runner.run(&["api", "x"]);
        // The holder is outside the group, so the test ends it by pid, and
        // before the asserts: a failed one leaks nothing.
        let holder = d.join("hold.pid");
        for _ in 0..100 {
            if holder.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Ok(text) = std::fs::read_to_string(&holder) {
            let pid = text.trim();
            if !pid.is_empty() {
                let _ = std::process::Command::new("kill")
                    .args(["-KILL", pid])
                    .stdin(std::process::Stdio::null())
                    .status();
            }
        }
        let why = got.expect_err("a pipe held open from outside the group is no answer");
        assert!(why.ends_with("'s answer could not be read"), "{why}");
        assert!(
            began.elapsed() < Duration::from_secs(8),
            "{:?}",
            began.elapsed()
        );
    }

    /// The writer's wait is the same class of wait: a holder outside the
    /// group that keeps stdin's read end open and unread fills the pipe's
    /// buffer with an input larger than it, the writer never finishes, and
    /// the wait before the signals would wait on it forever. The call then
    /// answers a failed read in its own time; the holder, outside the group,
    /// is ended by the only hand left, the test's, by pid.
    #[test]
    fn a_stdin_holder_that_left_the_group_is_answered_as_a_failed_read() {
        let d = crate::testdir::TestDir::new("forge-run-escaped-stdin-holder");
        let program = d.join("runner");
        // The read end is handed over through a saved duplicate: a plain
        // `&` gets its input from /dev/null, and <&0 is overridden with it.
        crate::testing::write_exe(
            &program,
            format!(
                "#!/bin/sh\nexec 3<&0\nsetsid sh -c 'trap \"\" TERM INT; echo $$ > {}; exec sleep 60' <&3 &\nexit 0\n",
                d.join("hold.pid").display()
            ),
        )
        .unwrap();
        let mut runner = Bounded {
            program: program.to_str().unwrap().to_string(),
            bound: Duration::from_secs(10),
            grace: Duration::from_secs(1),
            token: None,
        };
        // Over the pipe's 64 KiB buffer, so the write cannot finish while
        // the holder keeps the read end unread.
        let input = "x".repeat(128 * 1024);
        let began = Instant::now();
        let got = runner.run_input(&["api", "x"], &input);
        // The holder is outside the group, so the test ends it by pid, and
        // before the asserts: a failed one leaks nothing.
        let holder = d.join("hold.pid");
        for _ in 0..100 {
            if holder.exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Ok(text) = std::fs::read_to_string(&holder) {
            let pid = text.trim();
            if !pid.is_empty() {
                let _ = std::process::Command::new("kill")
                    .args(["-KILL", pid])
                    .stdin(std::process::Stdio::null())
                    .status();
            }
        }
        let why = got.expect_err("a stdin held open from outside the group is no answer");
        assert!(why.ends_with("'s answer could not be read"), "{why}");
        assert!(
            began.elapsed() < Duration::from_secs(8),
            "{:?}",
            began.elapsed()
        );
    }

    #[test]
    fn a_failed_call_hands_back_gh_s_answer_and_keeps_its_reason_to_fixed_words() {
        let d = crate::testdir::TestDir::new("forge-run-answer");
        let body = r#"{"data":null,"errors":[{"type":"NOT_FOUND","message":"ghp_secret"}]}"#;
        let mut runner = recording(&d, &format!("printf '%s' '{body}'\nexit 1"));
        let got = runner.run_answer(&["api", "graphql"]);
        let failed = got.unwrap_err();
        assert_eq!(failed.answer.as_deref(), Some(body));
        assert_eq!(failed.why, ": gh exited 1");
        assert_eq!(
            runner.run(&["api", "graphql"]),
            Err(": gh exited 1".to_string())
        );
    }

    /// A call killed or signalled after it printed a whole answer is a
    /// failed read: its output is never handed on.
    #[test]
    fn a_killed_or_signalled_call_hands_back_no_answer() {
        let d = crate::testdir::TestDir::new("forge-run-killed");
        let body = r#"{"data":{"repository":{"databaseId":7001}},"errors":[{"type":"NOT_FOUND"}]}"#;
        for (signal, code) in [("KILL", 137), ("TERM", 143)] {
            let mut runner = recording(&d, &format!("printf '%s' '{body}'\nkill -{signal} $$"));
            let failed = runner.run_answer(&["api", "graphql"]).unwrap_err();
            assert_eq!(failed.answer, None, "{signal}");
            assert_eq!(failed.why, format!(": gh exited {code}"), "{signal}");
        }
    }

    /// A gh that ignores TERM and is killed after the grace has printed an
    /// answer: tehas's own KILL hands it on no more than another's does.
    #[test]
    fn a_call_killed_after_the_grace_hands_back_no_answer() {
        let d = crate::testdir::TestDir::new("forge-run-grace-kill");
        let body = r#"{"data":{"repository":{"databaseId":7001}},"errors":[{"type":"NOT_FOUND"}]}"#;
        let program = d.join("runner");
        crate::testing::write_exe(
            &program,
            format!("#!/bin/sh\ntrap '' TERM\nprintf '%s' '{body}'\nsleep 30\n"),
        )
        .unwrap();
        let mut runner = Bounded {
            program: program.to_str().unwrap().to_string(),
            bound: Duration::from_secs(1),
            grace: Duration::from_secs(1),
            token: None,
        };
        let began = Instant::now();
        let failed = runner.run_answer(&["api", "graphql"]).unwrap_err();
        assert!(
            began.elapsed() < Duration::from_secs(8),
            "{:?}",
            began.elapsed()
        );
        assert_eq!(failed.answer, None);
        assert_eq!(failed.why, ": gh exited 137");
    }

    /// A child's own exit of 137 is no signal: its answer is kept as any
    /// other failed exit's is.
    #[test]
    fn a_child_s_own_exit_of_137_keeps_its_answer() {
        let d = crate::testdir::TestDir::new("forge-run-exit-137");
        let body = r#"{"data":null,"errors":[{"type":"NOT_FOUND"}]}"#;
        let mut runner = recording(&d, &format!("printf '%s' '{body}'\nexit 137"));
        let failed = runner.run_answer(&["api", "graphql"]).unwrap_err();
        assert_eq!(failed.answer.as_deref(), Some(body));
        assert_eq!(failed.why, ": gh exited 137");
    }

    #[test]
    fn a_failed_call_that_answered_nothing_has_no_answer() {
        let d = crate::testdir::TestDir::new("forge-run-no-answer");
        let mut runner = recording(&d, "echo 'HTTP 403: Forbidden' >&2\nexit 1");
        let failed = runner.run_answer(&["api", "x"]).unwrap_err();
        assert_eq!(failed.answer, None);
        assert_eq!(failed.why, ": HTTP 403");
    }

    #[test]
    fn a_runner_that_keeps_no_answer_gives_none() {
        struct Plain;
        impl GhRunner for Plain {
            fn run(&mut self, _: &[&str]) -> Result<String, String> {
                Err(": gh exited 1".to_string())
            }
        }
        let failed = Plain.run_answer(&["api"]).unwrap_err();
        assert_eq!(
            failed,
            Failed {
                why: ": gh exited 1".to_string(),
                answer: None
            }
        );
    }

    #[test]
    fn an_issue_comment_url_is_the_api_one() {
        assert_eq!(
            super::issue_comment_url("acme/widget", 7),
            "https://api.github.com/repos/acme/widget/issues/comments/7"
        );
    }

    #[test]
    fn a_runner_that_takes_no_input_says_so_and_runs_nothing() {
        struct Plain(u32);
        impl GhRunner for Plain {
            fn run(&mut self, _: &[&str]) -> Result<String, String> {
                self.0 += 1;
                Ok(String::new())
            }
        }
        let mut plain = Plain(0);
        assert_eq!(
            plain.run_input(&["api"], "body"),
            Err("this runner takes no input".to_string())
        );
        assert_eq!(plain.0, 0);
    }

    /// gh for the tickets handle: the answers in order, then the last
    /// again, each call counted.
    struct Answers {
        answers: Vec<Result<String, Failed>>,
        calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    impl GhRunner for Answers {
        fn run(&mut self, args: &[&str]) -> Result<String, String> {
            self.run_answer(args).map_err(|f| f.why)
        }

        fn run_answer(&mut self, _: &[&str]) -> Result<String, Failed> {
            let n = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            self.answers[n.min(self.answers.len() - 1)].clone()
        }
    }

    fn retried(
        answers: Vec<Result<String, Failed>>,
    ) -> (
        Retried<Answers>,
        std::sync::Arc<std::sync::atomic::AtomicUsize>,
    ) {
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let r = Retried {
            inner: Answers {
                answers,
                calls: calls.clone(),
            },
            budget: Budget::new(),
            sleep: |_| {},
        };
        (r, calls)
    }

    fn failed(why: &str, answer: Option<&str>) -> Result<String, Failed> {
        Err(Failed {
            why: why.to_string(),
            answer: answer.map(str::to_string),
        })
    }

    #[test]
    fn the_read_of_the_closers_is_asked_again_on_a_bad_minute() {
        let bound = "gh ran out of its 1s bound";
        let (mut r, calls) = retried(vec![failed(bound, None), Ok("{}".to_string())]);
        assert_eq!(r.run_answer(&[]), Ok("{}".to_string()));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);

        let (mut r, calls) = retried(vec![failed(bound, None)]);
        assert_eq!(r.run(&[]), Err(bound.to_string()));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    #[test]
    fn a_failure_that_is_no_bad_minute_is_asked_once_and_keeps_its_answer() {
        let answer = "{\"data\":{\"repository\":{\"i3\":null}}}";
        let (mut r, calls) = retried(vec![failed(": exit 1", Some(answer))]);
        assert_eq!(r.run_answer(&[]), failed(": exit 1", Some(answer)));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
    }
}
