//! apply, on the ports' fake provider: reads and writes go to the fake
//! site, the store and docker answer from stubs that write down each call
//! and fail the ones a test names, and the only gh in the world is the
//! denied recorder: a law that runs it fails at its read and at the world's
//! Drop.

use super::*;
use crate::poll::End;
use crate::read::run::Calls;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::{Arc, Mutex, Weak};
use tehas_core::plan::REFUSED;
use tehas_core::testdir::TestDir;

/// A stub answers each call, writes `<name> <args>` to calls.log, and exits
/// 1 when a line of fail-<name> is in its args. want-from-poll-<name> is
/// the file the stub says its word on for `TEHAS_FROM_POLL`, the name the
/// poll gives the status alone. Where `want-marks` stands, it says in
/// `order` its name and the dispatcher's mark it ran with.
const STUB: &str = r#"#!/bin/bash
d=$(dirname "$0")
name=$(basename "$0")
input=""
printf '%s %s%s\n' "$name" "$*" "${input:+ <<< $input}" >>"$d/calls.log"
[ ! -f "$d/want-marks" ] || printf '%s %s\n' "$name" "${TEHAS_DISPATCH_MARK:-absent}" >>"$d/order"
if [ -f "$d/want-from-poll-$name" ]; then
  [ "${TEHAS_FROM_POLL:-absent}" = 1 ] && printf 'from-poll\n' >>"$d/$(cat "$d/want-from-poll-$name")"
  printf '%s\n' "${TEHAS_FROM_POLL:-absent}" >>"$d/$(cat "$d/want-from-poll-$name").seen"
fi
if [ -f "$d/fail-$name" ]; then
  while IFS= read -r line; do
    p=${line%%|*} w=${line#*|}
    [ "$w" != "$line" ] || w=busy
    case "$* $input" in *"$p"*)
      case "$p" in slow*) sleep "$(cat "$d/slow" 2>/dev/null || echo 5)" ;; esac
      echo "store: $w: stub" >&2
      case $w in absent | unreadable) exit 78 ;; esac
      exit 1 ;;
    esac
  done <"$d/fail-$name"
fi
case "$name $1" in
  "store journal-record")
    while IFS='|' read -r w held; do case "$*" in *"$w"*) echo "$held"; exit ;; esac; done 2>/dev/null <"$d/holds"
    n=$(($(cat "$d/n" 2>/dev/null || echo 0) + 1)); echo "$n" >"$d/n"
    echo "{\"api\":1,\"verb\":\"journal-record\",\"ok\":true,\"action\":$n}" ;;
  "store cycle-show") [ ! -f "$d/cycle" ] || exec cat "$d/cycle"; a=0; [ ! -f "$d/started" ] || a=1
    echo "{\"api\":1,\"verb\":\"cycle-show\",\"ok\":true,\"cycle\":{\"attempt\":$a}}" ;;
  "store park-show") echo "{\"api\":1,\"verb\":\"park-show\",\"ok\":true,\"park\":$(cat "$d/park" 2>/dev/null || echo null)}" ;;
  "store approval-record")
    while [ $# -gt 0 ]; do [ "$1" != --input-file ] || cp "$2" "$d/input.json"; shift; done
    cat "$d/approved" 2>/dev/null || echo '{"api":1,"verb":"approval-record","ok":true}' ;;
  "start "*) : >"$d/started" ;;
  "status "*) echo "the status line" ;;
  "tidy "*) echo "the tidy line" ;;
  "health "*) echo "the health line" ;;
  "store journal-open") cat "$d/open" 2>/dev/null || echo '{"api":1,"verb":"journal-open","ok":true,"actions":[]}' ;;
  "store poll-begin") cat "$d/poll-begin" 2>/dev/null || echo '{"api":1,"verb":"poll-begin","ok":true,"at":2000}' ;;
  "store plan-begin")
    for a; do [ "${prev:-}" != --brief-file ] || { cp "$a" "$d/brief"; stat -c %a "$a" >"$d/brief.mode"; }; prev=$a; done
    echo '{"api":1,"verb":"plan-begin","ok":true}' ;;
  "store plan-answer")
    for a; do [ "${prev:-}" != --text-file ] || cp "$a" "$d/answer"; prev=$a; done
    cat "$d/answered" 2>/dev/null || echo '{"api":1,"verb":"plan-answer","ok":true,"planning":{"answer":"Do A.\n"}}' ;;
  "store plan-show") cat "$d/plan" 2>/dev/null || echo '{"api":1,"verb":"plan-show","ok":true,"planning":null}' ;;
  "store park-retry") rm -f "$d/park"; echo '{"api":1,"verb":"park-retry","ok":true}' ;;
  "store plan-wait") n=$(($(cat "$d/waits" 2>/dev/null || echo 0) + 1)); echo "$n" >"$d/waits"
    echo "{\"api\":1,\"verb\":\"plan-wait\",\"ok\":true,\"waits\":$(cat "$d/waits")}" ;;
  "store plan-end") case "$*" in
      *--turn*)
        want="" prev=""
        for a in "$@"; do [ "${prev:-}" = --turn ] && want=$a; prev=$a; done
        held=$(sed -n 's/.*"turns": *\([0-9]\{1,\}\).*/\1/p' "$d/plan" 2>/dev/null)
        # The store ends only the turn the row carries plus one, alone.
        if [ -n "$held" ] && [ "$want" != "$((held + 1))" ]; then
          echo "store: turn: stub" >&2
          exit 1
        fi
        if [ -f "$d/plan" ]; then sed 's/"verb":"plan-show"/"verb":"plan-end"/' "$d/plan"; else echo '{"api":1,"verb":"plan-end","ok":true}'; fi ;;
      *) echo '{"api":1,"verb":"plan-end","ok":true}' ;;
    esac ;;
  "store cycle-end") cat "$d/end" 2>/dev/null || echo '{"api":1,"verb":"cycle-end","ok":true}' ;;
  "store history-show") cat "$d/history" 2>/dev/null || echo '{"api":1,"verb":"history-show","ok":true,"rows":[]}' ;;
  "store question-asked") cat "$d/asked" 2>/dev/null || echo '{"api":1,"verb":"question-asked","ok":true}' ;;
  "store question-known") cat "$d/known" 2>/dev/null || echo '{"api":1,"verb":"question-known","ok":true}' ;;
  "store approval-hosts") cat "$d/hosts" 2>/dev/null || echo '{"api":1,"verb":"approval-hosts","ok":true,"waiting":[]}' ;;
  "store question-adopt") cat "$d/adopted" 2>/dev/null || echo '{"api":1,"verb":"question-adopt","ok":true,"issue":7,"adopted":true,"summed":true}' ;;
  "store question-list") cat "$d/questions" 2>/dev/null || echo '{"api":1,"verb":"question-list","ok":true,"questions":[]}' ;;
  "store cycle-note") cat "$d/note" 2>/dev/null || echo '{"api":1,"verb":"cycle-note","ok":true,"times":0,"stop_asked_at":0}' ;;
  "store plan-note") echo "{\"api\":1,\"verb\":\"plan-note\",\"ok\":true,\"said\":$(cat "$d/said" 2>/dev/null || echo true)}" ;;
  "store "*) echo "{\"api\":1,\"verb\":\"$1\",\"ok\":true}" ;;
  "docker rm") echo "$3" ;;
  "docker inspect") n=${!#}; i=${n#tehas-*-}; cat "$d/id" 2>/dev/null || echo "$n"; cat "$d/folder" 2>/dev/null || echo "$d/works/tehas-work-${i%%-*}" ;;
  "docker ps") cat "$d/containers" 2>/dev/null; true ;;
  "git -C") case " $* " in
      *" --version "*) echo "git version 2.53.0" ;;
      *" status "*) cat "$d/dirty" 2>/dev/null ;;
      *" rev-parse "*) echo "abc1234" ;;
    esac ;;
  "systemctl --user") case "$*" in
      *LoadState*) cat "$d/loadstate" 2>/dev/null || echo loaded ;;
      *ActiveState*) cat "$d/activestate" 2>/dev/null || echo inactive ;;
    esac ;;
  "analytics "*) printf '%s\n' "$*" >>"$d/events"
    while [ $# -gt 0 ]; do
      [ "$1" != --facts ] || { cp "$2" "$d/facts.json"; stat -c %a "$2" >"$d/facts.mode"; }
      shift
    done ;;
esac
"#;

/// The ports' writes of a world: each said in calls.log beside the stubs'
/// calls, as `send <the write in JSON>`, so a case reads their order with
/// the rest, and answered done, a note with the next id from 4001 on. A
/// line of fail-send names a part of that line and what the site answers:
/// `maybe` an answer that may have been sent, `signed-out` a gh with no
/// credential, anything else a refusal. `stops-before` and `stops-after` end
/// the poll there, before the site has the write and after it.
struct Logged {
    dir: PathBuf,
    next: u64,
    /// The world the reads answer from: an edit of an issue that is done is
    /// made there too, so a read after it reads what was written.
    mirror: Mirror,
}

/// The world a case's reads answer from, shared with its writes.
type Mirror = Arc<Mutex<Option<tehas_ports::fake::World>>>;

/// `w` made in `mirror`, as the site would hold it once written.
fn mirrored(mirror: &Mirror, w: &tehas_ports::Write) {
    let Some(world) = mirror.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return;
    };
    let mut h = site_handles(&tehas_ports::fake::FakeSite::new(&world));
    let _ = h.writes.send(w, &tehas_ports::NoBlobs);
}

impl tehas_ports::Writes for Logged {
    fn send(
        &mut self,
        w: &tehas_ports::Write,
        _: &dyn tehas_ports::Blobs,
    ) -> tehas_ports::Got<tehas_ports::Receipt> {
        use tehas_ports::{Outcome, Passing, Posted, Receipt, Refusal, Sent, WebLink, Write};
        let line = sent(w);
        let fails = fs::read_to_string(self.dir.join("fail-send")).unwrap_or_default();
        let fails: Vec<(&str, &str)> = (fails.lines())
            .map(|f| f.split_once('|').unwrap_or((f, "")))
            .filter(|(pattern, _)| line.contains(pattern))
            .collect();
        let stops = |at: &str| {
            assert!(!fails.iter().any(|(_, word)| *word == at), "the poll {at}");
        };
        stops("stops-before");
        let log = self.dir.join("calls.log");
        let mut all = fs::read_to_string(&log).unwrap_or_default();
        all.push_str(&line);
        all.push('\n');
        fs::write(&log, all).unwrap();
        stops("stops-after");
        if let Some((_, word)) = fails.first() {
            return Err(match *word {
                "maybe" => Outcome::Unavailable {
                    why: Passing::Server,
                    sent: Sent::Maybe,
                },
                // What the adapter answers for a gh that exits 4, its
                // "authentication required" (the merge train, 2026-11-25).
                "signed-out" => Outcome::SignedOut,
                _ => Outcome::Refused(Refusal::Invalid),
            });
        }
        if matches!(w, Write::EditTicket { .. }) {
            mirrored(&self.mirror, w);
        }
        if !matches!(w, Write::TicketNote { .. }) {
            return Ok(Receipt::Done);
        }
        self.next += 1;
        let link = WebLink::new(format!("https://example.invalid/c/{}", self.next)).unwrap();
        Ok(Receipt::Comment(Posted::new(
            tehas_ports::CommentId::new(self.next.to_string()),
            link,
        )))
    }

    fn read_only(&self) -> bool {
        false
    }
}

/// A write as `Logged` says it in calls.log.
fn sent(w: &tehas_ports::Write) -> String {
    format!("send {}", serde_json::to_string(w).unwrap())
}

/// The tests' word of a label as a mark: a mark of the project by that
/// name. The program's own table is the adapter's, which no test names;
/// the wiring test through the binary reads it.
fn mark_of_word(label: &str) -> Option<tehas_ports::Mark> {
    tehas_ports::MarkName::new(label)
        .ok()
        .map(tehas_ports::Mark::Project)
}

fn mark(label: &str) -> tehas_ports::Mark {
    mark_of_word(label).unwrap()
}

fn key(n: u64) -> tehas_ports::TicketKey {
    tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(n).unwrap())
}

/// The line of a note on issue `n`.
fn note(n: u64, body: &str) -> String {
    note_marked(n, body, Vec::new())
}

fn note_marked(n: u64, body: &str, markers: Vec<tehas_ports::Marker>) -> String {
    sent(&tehas_ports::Write::TicketNote {
        ticket: key(n),
        body: tehas_ports::Body::Text(body.into()),
        markers,
    })
}

/// The text of a note's line, "" for any other line.
fn note_text(line: &str) -> String {
    line.strip_prefix("send ")
        .and_then(|w| serde_json::from_str::<Value>(w).ok())
        .and_then(|w| w.pointer("/value/body/Text")?.as_str().map(str::to_string))
        .unwrap_or_default()
}

/// Whether a line of calls.log is a question asked on issue `n`: a note
/// with the question's marker typed beside its text.
fn asked(line: &str, n: u64) -> bool {
    noted(line, Some(n)) && line.contains(r#"{"type":"Question""#)
}

/// Whether a line of calls.log is a note on issue `n`, or on any with None.
fn noted(line: &str, n: Option<u64>) -> bool {
    line.starts_with(r#"send {"type":"TicketNote""#)
        && n.is_none_or(|n| line.contains(&format!(r#""ticket":{{"Number":{n}}}"#)))
}

/// The fake site a world reads through: open issues 1 to 30, so a write
/// that reads its issue first (an edit at its revision) finds it.
fn open_issues() -> tehas_ports::fake::World {
    (1..=30).fold(tehas_ports::fake::World::new(), |w, n| {
        w.ticket(n, |t| t.title("an issue"))
    })
}

/// The site the plan's end reads a filed address through, named as the
/// world's repository so its own filings read as its own.
fn filed_site() -> tehas_ports::fake::FakeSite {
    tehas_ports::fake::FakeSite::new(
        &tehas_ports::fake::World::new().named("example-owner/example-product"),
    )
}

/// The world's readings of a whole address, of a site named `project`:
/// for a world whose repository is named otherwise.
fn reads_links_from(t: &mut World, project: &str) {
    let site = tehas_ports::fake::FakeSite::new(&tehas_ports::fake::World::new().named(project));
    let reading = site.clone();
    t.w.named_link =
        std::sync::Arc::new(move |urls: &[String]| crate::apply::read_links(&reading, urls));
}

/// Whether the writes hold the label change gh's words `flags` give on
/// issue `n` (`--add-label a --remove-label b`), as one write of the ports
/// a part.
fn changed(w: &[String], n: u64, flags: &str) -> bool {
    let words: Vec<&str> = flags.split_whitespace().collect();
    words.chunks(2).all(|pair| match pair {
        ["--add-label", l] => w.contains(&marked(n, l, true)),
        ["--remove-label", l] => w.contains(&marked(n, l, false)),
        _ => false,
    })
}

/// The title and text of the edit of issue `n`'s own text among the writes.
fn edit_of(w: &[String], n: u64) -> Option<(Option<String>, String)> {
    w.iter().find_map(|c| {
        let v: Value = serde_json::from_str(c.strip_prefix("send ")?).ok()?;
        (v["type"] == "EditTicket" && v.pointer("/value/ticket/Number") == Some(&json!(n))).then(
            || {
                (
                    v.pointer("/value/title")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                    v.pointer("/value/text/Text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                )
            },
        )
    })
}

/// Whether the writes hold an edit of issue `n`'s own text.
fn edited(w: &[String], n: u64) -> bool {
    w.iter().any(|c| {
        c.starts_with(r#"send {"type":"EditTicket""#)
            && c.contains(&format!(r#""ticket":{{"Number":{n}}}"#))
    })
}

/// The running mark of a claim on issue 7, as fail-send names it.
const MARK7: &str = r#""type":"Mark","value":{"ticket":{"Number":7}"#;

/// The world's reads of the ports, from a fake holding `world`; its writes
/// stay the recording ones.
fn reads_from(t: &mut World, world: &tehas_ports::fake::World) {
    *t.mirror.lock().unwrap_or_else(|e| e.into_inner()) = Some(world.clone());
    let writes = t.w.ports.take().unwrap().writes;
    t.w.ports = Some(Handles {
        writes,
        ..handles(world)
    });
}

/// `world` as a host whose record of user ids has `logins`, each by the number
/// its comments come with.
fn on_record(
    t: &World,
    world: tehas_ports::fake::World,
    logins: &[&str],
) -> tehas_ports::fake::World {
    fn number(login: &str) -> u64 {
        login.bytes().map(u64::from).sum()
    }
    let pairs = logins.iter().map(|l| format!("{l} {}\n", number(l)));
    let ids = Home::new(t.dir.join("home")).state(tehas_core::home::State::AccountIds);
    fs::write(ids, pairs.collect::<String>()).unwrap();
    world.user_ids(number)
}

/// The open world with issue `n` as `f` shapes it, for the reads of the
/// ports: the issue a plan turn reads.
fn reads_issue(
    t: &mut World,
    n: u64,
    f: impl FnOnce(tehas_ports::fake::TicketSpec) -> tehas_ports::fake::TicketSpec,
) {
    reads_from(t, &open_issues().ticket(n, f));
}

/// The reads of the ports, every one answered by the faulty site: a read
/// the site cannot answer.
fn reads_faulty(t: &mut World, op: tehas_ports::fake::TicketsOp) {
    let faulty = tehas_ports::fake::Faulty::new(tehas_ports::fake::FakeSite::new(&open_issues()))
        .on(
            tehas_ports::fake::Op::Tickets(op),
            tehas_ports::fake::Fault::Unreachable,
        );
    let writes = t.w.ports.take().unwrap().writes;
    t.w.ports = Some(Handles {
        writes,
        ..site_handles(&faulty)
    });
}

/// A site time from its stamp, for the worlds the comments retry reads.
fn fake_at(iso: &str) -> tehas_ports::At {
    tehas_ports::At::new(tehas_core::time::from_iso(iso).expect("a time"))
}

/// The reads a comments retry makes: the notes of the issue and, for its
/// pull requests, the change list, the conversation, the reviews, the
/// notes on files, and the answer of who may write.
fn comment_reads() -> Vec<tehas_ports::fake::Op> {
    use tehas_ports::fake::{BlueprintsOp, CodeHostOp, Op, TicketsOp};
    vec![
        Op::Tickets(TicketsOp::Notes),
        Op::Blueprints(BlueprintsOp::Comments),
        Op::CodeHost(CodeHostOp::Changes),
        Op::CodeHost(CodeHostOp::Conversation),
        Op::CodeHost(CodeHostOp::Reviews),
        Op::CodeHost(CodeHostOp::ReviewComments),
        Op::CodeHost(CodeHostOp::MayWrite),
    ]
}

/// The reads of the ports, from a faulty site holding `world`: each named
/// op answers unreachable. A case that expects no read proves it by running:
/// a read the case forbids would fail the site, and the start would say so.
fn reads_faulty_ops(
    t: &mut World,
    world: &tehas_ports::fake::World,
    ops: &[tehas_ports::fake::Op],
) {
    let mut faulty = tehas_ports::fake::Faulty::new(tehas_ports::fake::FakeSite::new(world));
    for op in ops {
        faulty = faulty.on(*op, tehas_ports::fake::Fault::Unreachable);
    }
    let writes = t.w.ports.take().unwrap().writes;
    t.w.ports = Some(Handles {
        writes,
        ..site_handles(&faulty)
    });
}

/// The reads of the ports from a faultless site holding `world`, the wrapper
/// kept: its `asked` log is how a case says a read it forbids was never
/// made of the site.
fn reads_watch(
    t: &mut World,
    world: &tehas_ports::fake::World,
) -> tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite> {
    let faulty = tehas_ports::fake::Faulty::new(tehas_ports::fake::FakeSite::new(world));
    let writes = t.w.ports.take().unwrap().writes;
    t.w.ports = Some(Handles {
        writes,
        ..site_handles(&faulty)
    });
    faulty
}

/// The line of a mark put on (`on`) or taken off issue `n`.
fn marked(n: u64, label: &str, on: bool) -> String {
    let (ticket, mark) = (key(n), mark(label));
    sent(&if on {
        tehas_ports::Write::Mark { ticket, mark }
    } else {
        tehas_ports::Write::Unmark { ticket, mark }
    })
}

pub(super) struct World {
    dir: TestDir,
    _stub: Arc<TestDir>,
    pub(super) w: Writer,
    /// The lines the events' log listener wrote.
    heard: Arc<Mutex<Vec<String>>>,
    /// The world the reads answer from, which the writes edit too.
    mirror: Mirror,
}

pub(super) fn world() -> World {
    let dir = TestDir::new("apply");
    fs::create_dir_all(dir.join("home/state/refresh")).unwrap();
    // One stub file for the worlds alive at once, and a link to it in each
    // world.
    static STUB_DIR: Mutex<Weak<TestDir>> = Mutex::new(Weak::new());
    let held = {
        let mut shared = STUB_DIR.lock().unwrap_or_else(|e| e.into_inner());
        shared.upgrade().unwrap_or_else(|| {
            let d = Arc::new(TestDir::new("apply-stub"));
            let p = d.join("stub");
            tehas_core::testing::write_exe(&p, STUB).unwrap();
            *shared = Arc::downgrade(&d);
            d
        })
    };
    let stub = held.join("stub");
    for name in [
        "store",
        "docker",
        "start",
        "status",
        "tidy",
        "health",
        "analytics",
        "git",
        "systemctl",
    ] {
        std::os::unix::fs::symlink(&stub, dir.join(name)).unwrap();
    }
    // The only gh of the world: the denied recorder, never a stub. A law
    // that runs it fails at its own read and at the world's Drop.
    tehas_core::testing::write_exe(
        dir.join("gh"),
        "#!/bin/bash\nd=$(dirname \"$0\")\nprintf '%s %s\\n' gh \"$*\" >>\"$d/denied\"\nprintf '%s\\n' 'no stub stands in for gh' >&2\nexit 97\n",
    )
    .unwrap();
    let s = |n: &str| dir.join(n).to_string_lossy().into_owned();
    let heard = Arc::new(Mutex::new(Vec::new()));
    let reads = open_issues();
    let mirror: Mirror = Arc::new(Mutex::new(Some(reads.clone())));
    let h = Arc::clone(&heard);
    let w = Writer {
        repo: "example-owner/example-product".into(),
        home: dir.join("home"),
        docker: s("docker"),
        calls: Calls {
            home: None,
            bound: Duration::from_secs(10),
            store_bound: Duration::from_secs(10),
            store: s("store"),
        },
        poll_at: 1000,
        row_not_begun: false,
        before: 990,
        store_retry: Duration::from_secs(1),
        host: start::Host {
            name: "tehas-tehas".into(),
            allowed: vec!["alice".into()],
            millwright: "mill-bot".into(),
            refused_labels: Vec::new(),
            bot: "tehas-bot".into(),
            owner: String::new(),
            systemctl: s("start"),
            start_cmd: Some(s("start")),
            stop_cmd: Some(s("start")),
            start_wait: Duration::from_secs(2),
            status_cmd: s("status"),
            status_args: Vec::new(),
            health_cmd: s("health"),
            health_args: Vec::new(),
            tidy_cmd: s("tidy"),
            tidy_args: vec!["tidy".into(), "run".into()],
            analytics: None,
            analytics_wait: Duration::from_secs(5),
            work_dir: dir.join("works/tehas-work").to_string_lossy().into_owned(),
            user_home: dir.join("user").to_string_lossy().into_owned(),
            done_wait: Duration::from_secs(5),
            image: "tehas-sandbox:test".into(),
            plan_cmd: vec!["/opt/plan".into()],
            plan_start_cmd: Some(s("start")),
            pin_cmd: None,
            plan_timeout: 3600,
            plan_max_turns: 20,
            systemd_run: s("start"),
            checkout: dir.join("checkout").to_string_lossy().into_owned(),
            branch: "main".into(),
            git: s("git"),
            index_cmd: "/opt/index".into(),
            index_args: Vec::new(),
            index_start_cmd: Some(s("start")),
            fetch_wait: Duration::from_secs(10),
            lock_poll: Duration::from_millis(500),
            launch_poll: Duration::from_millis(500),
            read_only: false,
            container_mb: 8 * 1024,
        },
        ended: None,
        status_due: false,
        changed: false,
        port_calls: Default::default(),
        wrote: Default::default(),
        unposted: 0,
        starts: 0,
        fetched: false,
        looked: Default::default(),
        unclosed: Default::default(),
        turned_down: false,
        settle_seconds: 60,
        open_unread: false,
        waited: String::new(),
        waits: String::new(),
        was_held: false,
        say_now: None,
        plans_ended: Vec::new(),
        asked_again: false,
        events: tehas_core::raise::logged(move |l| h.lock().unwrap().push(l.to_string())).build(),
        ports: Some(Handles {
            writes: Box::new(Logged {
                dir: dir.path().to_path_buf(),
                next: 4000,
                mirror: mirror.clone(),
            }),
            ..handles(&reads)
        }),
        mark_of: std::sync::Arc::new(mark_of_word),
        named_link: {
            let site = filed_site();
            std::sync::Arc::new(move |urls: &[String]| crate::apply::read_links(&site, urls))
        },
        assignee: None,
        credits: Some(credits()),
        ready_off: Vec::new(),
        lifted: Vec::new(),
        let_go: std::sync::Arc::new(|| {}),
    };
    World {
        dir,
        _stub: held,
        w,
        heard,
        mirror,
    }
}

impl Drop for World {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        self.denied_nothing();
    }
}

impl World {
    /// The denied recorder holds no line: no law of this file asks GitHub.
    /// The law that means to prove it says so itself; the rest rest on the
    /// world's Drop, as the harness of `tests/common` does.
    fn denied_nothing(&self) {
        let said = fs::read_to_string(self.dir.join("denied")).unwrap_or_default();
        assert!(
            !said.lines().any(|l| !l.is_empty()),
            "the denied recorder spoke: {said}"
        );
    }

    fn fail(&self, name: &str, pattern: &str) {
        let p = self.dir.join(format!("fail-{name}"));
        let mut s = fs::read_to_string(&p).unwrap_or_default();
        s.push_str(pattern);
        s.push('\n');
        fs::write(p, s).unwrap();
    }

    /// The lines of a file the stub wrote, one per call that wrote it.
    fn lines_of(&self, file: &str) -> Vec<String> {
        fs::read_to_string(self.dir.join(file))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    /// Make <program>'s stub record a line in <file> of the world when it ran
    /// with `TEHAS_FROM_POLL` set to exactly `1`, and in `<file>.seen` the
    /// value it ran with (`absent` for none), so a case can say both that the
    /// status was told and that nothing else was.
    fn asks_for_from_poll(&self, program: &str, file: &str) {
        fs::write(
            self.dir.join(format!("want-from-poll-{program}")),
            format!("{file}\n"),
        )
        .unwrap();
    }

    /// The tidy, status and health stubs each recording their word in <file>
    /// when they were given `TEHAS_FROM_POLL`.
    fn expects_from_poll_on_its_host_commands(&self, file: &str) {
        for program in ["tidy", "status", "health"] {
            self.asks_for_from_poll(program, file);
        }
    }

    /// The words the stubs said for the name they were asked about, one line
    /// per process that said one.
    fn token_said(&self, file: &str) -> Vec<String> {
        self.lines_of(file)
    }

    fn calls(&self) -> Vec<String> {
        self.lines_of("calls.log")
    }

    /// The docker calls and the ports' writes, without the journal's and the
    /// question which containers there are.
    fn writes(&self) -> Vec<String> {
        let list = format!("{} ps", tehas_core::testing::DOCKER_BIN);
        self.calls()
            .into_iter()
            .filter(|c| !c.starts_with("store journal-") && !c.starts_with("git "))
            .filter(|c| !c.starts_with(&list))
            .collect()
    }

    pub(super) fn apply(&mut self, actions: Value) -> Applied {
        self.w.apply(actions.as_array().unwrap())
    }
}

/// The three host commands of a poll: tidy as the end of a poll of `dry`
/// sends it, the status, and health as the poll's start sends it. Each prints
/// its own word, so `printed` says which of them answered, and the arguments
/// come from `End`, the code that really starts them.
fn runs_host_commands(w: &mut Writer, dry: bool, printed: &mut Vec<String>) {
    End::host_of(dry).runs_host_commands(w, printed);
}

/// The units are asked of the stub that reads `activestate`.
fn real_units(t: &mut World) {
    t.w.host.systemctl = t.dir.join("systemctl").to_string_lossy().into_owned();
}

/// One push probe at a time: neither while one holds its lock nor while its
/// unit starts does the poll start another. A unit systemd refuses is said.
#[test]
fn a_push_probe_is_started_unless_one_runs() {
    let mut t = world();
    real_units(&mut t);
    fs::create_dir_all(Home::new(&t.w.home).state_dir()).unwrap();
    let started = |t: &World| {
        let calls = fs::read_to_string(t.dir.join("calls.log")).unwrap_or_default();
        calls.matches("--unit tehas-push-probe").count()
    };
    assert_eq!(
        t.w.push_probe(),
        "push probe: asking the sandbox whether it can push, as tehas-push-probe.service"
    );
    assert_eq!(started(&t), 1);
    let lock = fs::File::create(Home::new(&t.w.home).state(State::PushProbeLock)).unwrap();
    lock.lock().unwrap();
    assert_eq!(t.w.push_probe(), "push probe: one runs");
    drop(lock);
    fs::write(t.dir.join("activestate"), "activating\n").unwrap();
    assert_eq!(t.w.push_probe(), "push probe: one runs");
    assert_eq!(started(&t), 1);
    fs::write(t.dir.join("activestate"), "inactive\n").unwrap();
    t.w.host.systemd_run = "/nonexistent/systemd-run".into();
    assert_eq!(
        t.w.push_probe(),
        "WARN: the sandbox could not be asked whether it can push: tehas-push-probe.service did not start"
    );
}

// The words of the tests' label change, named once each; the running
// mark's word is the reader's own.
const READY: &str = "tehas:ready";
const NHA: &str = "needs-human-attention";
const RUNNING: &str = crate::read::queue_shapes::RUNNING;
const PLAN: &str = crate::read::queue_shapes::PLAN;
const PLANNING: &str = crate::read::queue_shapes::PLANNING;
const QUESTION: &str = crate::read::queue_shapes::QUESTION;

/// The words of the change that fails to go, as its line names them.
fn failed_flags() -> String {
    format!("--remove-label {READY} --add-label {NHA}")
}

fn label() -> Value {
    json!({"issue": 7, "remove": [READY], "add": [NHA],
        "fail": format!("WARN: label change on #7 failed: {}", failed_flags()),
        "log": "clear #7: done", "say": "Tehas took it off."})
}

#[test]
fn a_label_change_that_worked_is_followed_by_its_line_and_comment() {
    let mut t = world();
    let a = t.apply(json!([label()]));
    assert_eq!(a.log, vec!["clear #7: done"]);
    assert!(a.left.is_empty());
    // What goes on, then what comes off, one write each, then the note.
    assert_eq!(
        t.writes(),
        vec![
            marked(7, "needs-human-attention", true),
            marked(7, "tehas:ready", false),
            note(7, "Tehas took it off."),
        ]
    );
}

#[test]
fn a_refused_label_change_logs_the_sites_reason() {
    let mut t = world();
    t.fail("send", r#""Unmark""#);
    let a = t.apply(json!([label()]));
    assert_eq!(
        a.log,
        vec!["WARN: label change on #7 failed: --remove-label tehas:ready --add-label needs-human-attention: refused: an input is not valid"]
    );
}

/// A part that fails stops the change there: what would follow it is not
/// sent, and nothing is said. The mark that goes on is the first part, so
/// an issue whose change stopped is never left with neither mark.
#[test]
fn a_failed_label_change_logs_its_line_and_says_nothing() {
    let mut t = world();
    t.fail("send", r#""Mark""#);
    let a = t.apply(json!([label()]));
    assert_eq!(a.log.len(), 1);
    assert!(
        a.log[0].starts_with("WARN: label change on #7 failed: "),
        "{:?}",
        a.log
    );
    assert_eq!(t.writes(), vec![marked(7, NHA, true)]);
}

/// A change that rests on a mark read again: the mark is gone from the
/// ticket since the queue list was read, so the change is not made.
#[test]
fn a_label_change_that_rests_on_a_gone_mark_is_skipped() {
    let mut t = world();
    let mut a = label();
    a["reread"] = json!(RUNNING);
    a["first"] = json!("park #7: it carries the mark and no cycle holds it");
    // The world holds issue 7 open and unmarked: the mark is gone.
    reads_from(&mut t, &open_issues());
    let a = t.apply(json!([a]));
    assert_eq!(
        a.log,
        vec![format!(
            "skip #7: {RUNNING} is gone from it since the list was read"
        )]
    );
    assert!(t.writes().is_empty());
}

/// The same change with the mark still on the ticket: the read says it is
/// there, and what follows the read is what always followed it.
#[test]
fn a_label_change_whose_reread_mark_is_still_on_goes_on() {
    let mut t = world();
    let mut a = label();
    a["reread"] = json!(RUNNING);
    a["first"] = json!("park #7: it carries the mark and no cycle holds it");
    reads_from(&mut t, &open_issues().ticket(7, |i| i.mark(mark(RUNNING))));
    let a = t.apply(json!([a]));
    assert_eq!(
        a.log,
        vec![
            "park #7: it carries the mark and no cycle holds it",
            "clear #7: done"
        ]
    );
    assert_eq!(
        t.writes(),
        vec![
            marked(7, NHA, true),
            marked(7, READY, false),
            note(7, "Tehas took it off."),
        ]
    );
}

/// A reread the site cannot answer ends the poll: the change is not made on
/// a ticket the poll could not read.
#[test]
fn a_label_change_whose_reread_cannot_be_read_ends_the_poll() {
    let mut t = world();
    let mut a = label();
    a["reread"] = json!(RUNNING);
    reads_faulty(&mut t, tehas_ports::fake::TicketsOp::Several);
    let a = t.apply(json!([a]));
    assert_eq!(
        a.log,
        vec!["ERROR: the adapter's answer for #7 could not be read"]
    );
    assert_eq!(a.exit, Some(1));
    assert!(t.writes().is_empty());
}

/// A label that is to come off as it was read stays where it went on or off
/// since, or where its history cannot be read again.
#[test]
fn a_label_that_went_since_it_was_read_does_not_come_off() {
    let ready = mark(READY);
    let turn = |on: bool| {
        let what = match on {
            true => tehas_ports::Happened::Marked(ready.clone()),
            false => tehas_ports::Happened::Unmarked(ready.clone()),
        };
        tehas_ports::TicketEvent::new(what)
    };
    let mut a = json!({"issue": 7, "remove": [READY], "fail": "WARN: failed",
        "as_read": {"label": READY, "turns": 1}});
    for (turns, off) in [(1, true), (3, false)] {
        let mut t = world();
        let site = open_issues().ticket(7, |i| {
            (0..turns).fold(i.mark(ready.clone()), |i, k| i.seeded(turn(k % 2 == 0)))
        });
        reads_from(&mut t, &site);
        let done = t.apply(json!([a]));
        assert_eq!(
            t.writes().len(),
            usize::from(off),
            "{turns}: {:?}",
            done.log
        );
        let left = done.log.iter().any(|l| l.contains("so it stays"));
        assert_eq!(left, !off, "{turns}: {:?}", done.log);
    }
    let mut t = world();
    reads_faulty(&mut t, tehas_ports::fake::TicketsOp::History);
    a["say"] = json!("Tehas took it off.");
    let done = t.apply(json!([a]));
    assert!(t.writes().is_empty(), "{:?}", done.log);
    assert!(
        done.log[0].contains("could not be read again"),
        "{:?}",
        done.log
    );
}

/// A label word no mark has is refused at the send, never sent as a raw
/// label.
#[test]
fn a_label_no_mark_has_is_not_sent() {
    let mut t = world();
    t.w.mark_of = std::sync::Arc::new(|_| None);
    let a = t.apply(json!([label()]));
    assert_eq!(
        a.log,
        vec!["WARN: label change on #7 failed: --remove-label tehas:ready --add-label needs-human-attention: needs-human-attention is no mark this poll knows"]
    );
    assert!(t.writes().is_empty());
}

/// The map the host builds at the poll's site open: the site's
/// `mark-name` inverted over the closed mark list (#3325), read here
/// through the ports' fake. Building it asks the site nothing:
/// `mark-name` makes no handle and no request, and no pool is drawn.
fn marks_of_the_site() -> crate::apply::MarkOf {
    let site = tehas_ports::fake::FakeSite::new(&open_issues());
    let marks = tehas_ports::Marks::open(&site);
    std::sync::Arc::new(move |word: &str| marks.word(word))
}

/// A word of the site's, asked of the map the site open made, answers the
/// mark the site names it with: the write carries the mark, not the
/// word (#3325). The wiring through the binary reads the adapter's own
/// words the same way; no unit test names the adapter.
#[test]
fn the_ask_word_is_answered_by_the_map_the_site_open_made() {
    let mut t = world();
    t.w.mark_of = marks_of_the_site();
    let mut a = label();
    // `act:approve` is the fake's word for the approve act, and
    // `state:needsperson` its word for the needs-person state.
    a["remove"] = json!(["act:approve"]);
    a["add"] = json!(["state:needsperson"]);
    let got = t.apply(json!([a]));
    assert_eq!(got.log, vec!["clear #7: done"]);
    assert_eq!(
        t.writes(),
        vec![
            sent(&tehas_ports::Write::Mark {
                ticket: key(7),
                mark: tehas_ports::Mark::State(tehas_ports::State::NeedsPerson),
            }),
            sent(&tehas_ports::Write::Unmark {
                ticket: key(7),
                mark: tehas_ports::Mark::Act(tehas_ports::Act::Approve),
            }),
            note(7, "Tehas took it off."),
        ]
    );
}

/// A word the site names nothing with, and that cannot be a project's own
/// name, keeps the refusal at the send: the same line, the same silence,
/// as before the map (#3325). No new refusal class.
#[test]
fn a_word_the_site_names_no_more_keeps_the_refusal_at_the_send() {
    let mut t = world();
    t.w.mark_of = marks_of_the_site();
    let mut a = label();
    // One part only: the word nothing names, so the change stops before
    // any write goes.
    a["remove"] = json!([]);
    a["add"] = json!(["no good word!"]);
    a["fail"] = json!("WARN: label change on #7 failed: --add-label no good word!");
    let got = t.apply(json!([a]));
    assert_eq!(
        got.log,
        vec!["WARN: label change on #7 failed: --add-label no good word!: no good word! is no mark this poll knows"]
    );
    assert!(t.writes().is_empty());
}

/// A word that is no word of tehas's but can be a project's own name is
/// carried through as that project's mark, as the site carries its own
/// marks by name (#3325).
#[test]
fn a_projects_own_word_of_an_ask_reaches_the_ticket_as_its_mark() {
    let mut t = world();
    t.w.mark_of = marks_of_the_site();
    let mut a = label();
    // The approve act by the site's own word, and a word of the
    // project's own.
    a["remove"] = json!(["act:approve"]);
    a["add"] = json!(["my-project"]);
    a["fail"] = json!("WARN: label change on #7 failed: --add-label my-project");
    let got = t.apply(json!([a]));
    assert_eq!(got.log, vec!["clear #7: done"]);
    assert_eq!(
        t.writes(),
        vec![
            sent(&tehas_ports::Write::Mark {
                ticket: key(7),
                mark: tehas_ports::Mark::Project(tehas_ports::MarkName::new("my-project").unwrap()),
            }),
            sent(&tehas_ports::Write::Unmark {
                ticket: key(7),
                mark: tehas_ports::Mark::Act(tehas_ports::Act::Approve),
            }),
            note(7, "Tehas took it off."),
        ]
    );
}

/// The file the from-poll stubs say their word on.
const GIVEN: &str = "given";

#[test]
fn the_status_is_told_the_poll_ran_it_and_the_others_are_not() {
    // The bug of #1169: the status took the one name the poll gives it for a
    // sign that any host command of the poll had run it, so it ran health and
    // the poll ran it again. The name is the status's alone: the status still
    // learns it, and tidy and health do not - health especially, since it is
    // the command the poll runs next and the one that must refresh the file
    // itself.
    let mut t = world();
    t.expects_from_poll_on_its_host_commands(GIVEN);
    let mut printed = Vec::new();
    runs_host_commands(&mut t.w, true, &mut printed);
    assert_eq!(t.token_said(GIVEN), vec!["from-poll"]);
    // The value is the one the status reads, and the two commands that share
    // the run hold nothing of it: `absent` is the name's own absence.
    assert_eq!(
        t.token_said(&format!("{GIVEN}.seen")),
        vec!["absent", "1", "absent"]
    );
    assert_eq!(
        printed,
        vec!["the tidy line", "the status line", "the health line"]
    );
    // The end's own arguments: a dry poll's tidy is asked for a dry run, the
    // way End sends it and no other way. The name is a path, so the call is
    // named by the word after its last slash.
    let tidy = t.w.host.tidy_cmd.rsplit('/').next().unwrap().to_string();
    assert!(t
        .calls()
        .iter()
        .any(|c| c.starts_with(&format!("{tidy} tidy run --dry-run"))));
}

/// Each run of the poll it starts is the dispatcher's own work: it carries
/// the dispatcher's mark, so its site rides the dispatcher's socket, and
/// the poll lets go of its own site's link before the run starts, so the
/// dispatcher holds no link while the run goes.
#[test]
fn the_polls_runs_carry_the_dispatchers_mark_and_start_after_the_poll_let_go() {
    let mut t = world();
    fs::write(t.dir.join("want-marks"), "").unwrap();
    let order = t.dir.join("order");
    t.w.let_go = Arc::new(move || {
        use std::io::Write as _;
        let mut f = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&order)
            .unwrap();
        writeln!(f, "let-go").unwrap();
    });
    let mut printed = Vec::new();
    runs_host_commands(&mut t.w, false, &mut printed);
    assert_eq!(
        t.lines_of("order"),
        vec![
            "let-go",
            "tidy dispatch.sock",
            "let-go",
            "status dispatch.sock",
            "let-go",
            "health dispatch.sock",
        ]
    );
}

#[test]
fn a_status_that_did_not_end_0_says_so() {
    // The status files keep what the last good run wrote, so a run that failed
    // is named in the log, as a health run that failed is.
    let mut t = world();
    let mut printed = Vec::new();
    let mut log = Vec::new();
    t.w.status(&mut printed, &mut log);
    assert_eq!(printed, vec!["the status line"]);
    assert!(log.is_empty());

    t.fail("status", "");
    let mut printed = Vec::new();
    t.w.status(&mut printed, &mut log);
    assert!(printed.is_empty());
    let cmd = t.w.host.status_cmd.clone();
    assert_eq!(
        log,
        vec![format!(
            "WARN: the status command {cmd} exited 1: the status files may be stale"
        )]
    );

    // No exit status at all: the command never began, as one killed at its
    // bound has none either.
    t.w.host.status_cmd = t.dir.join("no-such-status").to_string_lossy().into_owned();
    t.w.host.status_args = vec!["status".into()];
    let mut log = Vec::new();
    t.w.status(&mut Vec::new(), &mut log);
    assert_eq!(
        log,
        vec![format!(
            "WARN: the status command {} status was killed at its bound or did not start: the status files may be stale",
            t.w.host.status_cmd
        )]
    );
}

#[test]
fn a_start_whose_status_failed_logs_it() {
    let mut t = world();
    t.fail("status", "");
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(
        a.log.last().map(String::as_str),
        Some(
            format!(
                "WARN: the status command {} exited 1: the status files may be stale",
                t.w.host.status_cmd
            )
            .as_str()
        )
    );
}

#[test]
fn every_write_is_journaled_before_and_settled_after() {
    let mut t = world();
    t.fail("send", "TicketNote");
    let a = t.apply(json!([label()]));
    assert_eq!(a.log, vec!["clear #7: done", "WARN: comment on #7 failed"]);
    let c = t.calls();
    let steps: Vec<&str> = c
        .iter()
        .map(|l| l.split(' ').take(2).collect::<Vec<_>>().join(" "))
        .map(|s| match s.as_str() {
            "store journal-record" => "record",
            "store journal-attempt" => "attempt",
            "store journal-settle" => "settle",
            s if s.starts_with("send ") => "send",
            _ => "other",
        })
        .collect();
    // Each part of the change, then the note: one row each.
    let row = ["record", "attempt", "send", "settle"];
    assert_eq!(steps, row.repeat(3));
    assert!(
        c[0].contains(r#"--poll 1000 --write {"type":"Mark""#),
        "{}",
        c[0]
    );
    assert!(c[0].contains("--before 990"));
    assert!(c[3].ends_with("--action 1 --result ok"));
    assert!(c[4].contains(r#"--write {"type":"Unmark""#));
    assert!(c[8].contains(r#"--write {"type":"TicketNote""#));
    assert!(c[11].ends_with("--action 3 --result read-failed"));
}

#[test]
fn a_write_the_journal_cannot_record_is_not_made() {
    let mut t = world();
    t.fail("store", "journal-record");
    let a = t.apply(json!([label()]));
    assert_eq!(
        a.log,
        vec!["WARN: the journal could not record a write on #7, so it was not made"]
    );
    assert!(t.writes().is_empty());
}

#[test]
fn an_answered_question_is_recorded_after_its_label_and_retried_when_busy() {
    let mut t = world();
    // The wait between the tries is the thing under test, not its length.
    t.w.store_retry = Duration::from_millis(200);
    let act = json!([{"issue": 8, "remove": ["tehas:question"], "fail": "x",
        "answered": {"id": 41, "by": "alice"}}]);
    assert!(t.apply(act.clone()).log.is_empty());
    assert!(t
        .calls()
        .contains(&"store question-answered 8 --id 41 --by alice".to_string()));
    let mut t = world();
    t.fail("store", "question-answered");
    let a = t.apply(act);
    assert_eq!(
        a.log,
        vec!["WARN: could not record the answer to the question of #8 (busy)"]
    );
    assert_eq!(
        t.calls()
            .iter()
            .filter(|c| c.starts_with("store question-answered"))
            .count(),
        3
    );
}

/// The refreshing mark off a pull request, as a write of the code host: a
/// change already without it is the adapter's done.
#[test]
fn a_pull_request_is_unmarked_through_the_code_host() {
    let act = json!([{"pr": 12, "remove": ["tehas:refreshing"], "log": "unmark #12"}]);
    let mut t = world();
    reads_from(
        &mut t,
        &marked_change(act[0]["remove"][0].as_str().unwrap(), true),
    );
    assert_eq!(t.apply(act.clone()).log, vec!["unmark #12"]);
    let unmark = tehas_ports::Write::UnmarkChange {
        no: tehas_ports::ChangeNo::new(12).unwrap(),
        mark: mark("tehas:refreshing"),
    };
    assert_eq!(t.writes(), vec![sent(&unmark)]);
    let mut t = world();
    reads_from(
        &mut t,
        &marked_change(act[0]["remove"][0].as_str().unwrap(), true),
    );
    t.fail("send", "UnmarkChange");
    assert_eq!(
        t.apply(act).log,
        vec!["WARN: label change on pull request #12 failed: --remove-label tehas:refreshing"]
    );
}

/// Pull request #12, carrying the mark of `word`, or no mark.
fn marked_change(word: &str, on: bool) -> tehas_ports::fake::World {
    tehas_ports::fake::World::new().change(
        12,
        "work-7",
        |c| if on { c.mark(mark(word)) } else { c },
    )
}

/// The refreshing mark comes off #12 only while #12 carries it, as the
/// code host answers now: one without it, or a read that fails, writes
/// nothing.
#[test]
fn an_unmark_whose_change_no_longer_carries_the_mark_writes_nothing() {
    let word = crate::read::board::fake::label_of_word("State::Refreshing")
        .expect("the table names the refreshing mark");
    let act = json!([{"pr": 12, "remove": [&word], "log": "unmark #12"}]);
    let mut t = world();
    reads_from(
        &mut t,
        &marked_change(act[0]["remove"][0].as_str().unwrap(), false),
    );
    assert_eq!(
        t.apply(act.clone()).log,
        vec![format!(
            "skip pull request #12: {word} is gone from it since the list was read"
        )]
    );
    assert!(t.writes().is_empty(), "{:?}", t.writes());
    let mut t = world();
    reads_faulty_ops(
        &mut t,
        &marked_change(act[0]["remove"][0].as_str().unwrap(), true),
        &[tehas_ports::fake::Op::CodeHost(
            tehas_ports::fake::CodeHostOp::Changes,
        )],
    );
    assert_eq!(
        t.apply(act).log,
        vec![format!("WARN: pull request #12 could not be read before {word} came off it, so nothing was written; the next poll tries again")]
    );
    assert!(t.writes().is_empty(), "{:?}", t.writes());
}

/// A comment's markers go beside its text, typed, never inside it: the
/// hold cleared, and a declined reply's question (T4.7).
#[test]
fn a_comment_carries_its_markers_beside_its_text() {
    use tehas_ports::{CommentId, Marker};
    let mut t = world();
    let declined = Marker::Declined {
        question: CommentId::new("4001"),
    };
    t.apply(json!([
        {"issue": 7, "say": "Cleared.", "markers": [Marker::HoldCleared]},
        {"issue": 8, "say": "Declined.", "markers": [declined.clone()]},
    ]));
    assert_eq!(
        t.writes(),
        vec![
            note_marked(7, "Cleared.", vec![Marker::HoldCleared]),
            note_marked(8, "Declined.", vec![declined]),
        ]
    );
}

/// With no handles no comment is posted, and the poll says so once, not
/// once a comment.
#[test]
fn with_no_handles_the_comments_not_posted_are_said_once() {
    let mut t = world();
    t.w.ports = None;
    let a = t.apply(json!([{"issue": 7, "say": "One."}, {"issue": 8, "say": "Two."}]));
    assert_eq!(
        a.log,
        vec!["WARN: the poll has no handles of the code host: 2 comments not posted"]
    );
    assert!(t.writes().is_empty(), "{:?}", t.writes());
}

/// Markers that cannot be read are not dropped: the comment is not posted,
/// and the next poll decides it again. Only no key at all is none.
#[test]
fn a_comment_whose_markers_cannot_be_read_is_not_posted() {
    let mut t = world();
    let a = t.apply(json!([{"issue": 7, "say": "Declined.", "markers": [{"type": 5}]}]));
    assert_eq!(
        a.log,
        vec!["WARN: the markers of a comment on #7 could not be read, so it was not posted"]
    );
    assert!(t.writes().is_empty(), "{:?}", t.writes());
}

/// A text that holds our marker inside it, with none typed beside it, is
/// not posted: a marker that cannot be read is never written (T4.7).
#[test]
fn a_comment_whose_text_holds_an_untyped_marker_is_not_posted() {
    let mut t = world();
    let body = format!("Finished.\n\n{}", crate::finish::marker(7));
    let a = t.apply(json!([{"issue": 7, "say": body}]));
    assert_eq!(
        a.log,
        vec!["WARN: the comment on #7 holds a marker of ours with none typed beside it, so it was not posted"]
    );
    let w = t.writes();
    assert!(!w.iter().any(|c| c.starts_with("send ")), "{w:?}");
}

/// The finish's reply: its marker typed beside its text, through the port
/// (Decided 74).
#[test]
fn a_finish_reply_goes_as_a_note_with_its_marker_beside_it() {
    let mut t = world();
    let reply = crate::finish::opened(7, "alice", "https://example.test/pull/9");
    let a = t.apply(json!([{"issue": 7, "say": reply.text, "markers": reply.markers}]));
    assert!(a.log.is_empty(), "{:?}", a.log);
    assert_eq!(
        t.writes(),
        vec![note_marked(7, &reply.text, reply.markers.clone())]
    );
}

/// A text given its markers typed never reaches gh, even one that holds a
/// marker inside it: it goes to the port, which refuses it there.
#[test]
fn a_marked_text_given_its_markers_never_reaches_gh() {
    let mut t = world();
    let reply = crate::finish::refused(7, "no workspace");
    let body = format!("{}\n\n{}", reply.text, crate::finish::marker(7));
    t.fail("send", "TicketNote|refused");
    let a = t.apply(json!([{"issue": 7, "say": body, "markers": reply.markers}]));
    assert_eq!(a.log, vec!["WARN: comment on #7 failed"]);
    let w = t.writes();
    assert_eq!(w, vec![note_marked(7, &body, reply.markers.clone())]);
    t.denied_nothing();
}

#[test]
fn a_write_the_site_may_have_taken_is_unknown() {
    let mut t = world();
    t.fail("send", "slow words|maybe");
    let a = t.apply(json!([{"issue": 7, "say": "slow words"}]));
    // #1754: GitHub may have taken it, so it is read before it is sent again.
    assert_eq!(
        a.log,
        vec!["WARN: the comment on #7 may have been made: the site failed; it may have been sent; the next poll reads it before it is sent again"]
    );
    assert!(t
        .calls()
        .last()
        .unwrap()
        .contains(r#"--result unknown --evidence {"ended":"#));
}

#[test]
fn a_write_gh_could_not_sign_in_for_is_said_once_and_never_read_again() {
    // Before the merge train's ruling of 2026-11-25 a gh with no credential (exit 4)
    // was answered as one that may have been sent, so every poll read the
    // row again (the case above). Signed out, nothing was taken: one line,
    // the row settled, and the next poll has nothing of it to read.
    let mut t = world();
    t.fail("send", "no sign-in|signed-out");
    let a = t.apply(json!([{"issue": 7, "say": "no sign-in"}]));
    assert_eq!(a.log, vec!["WARN: comment on #7 failed"]);
    let last = t.calls().last().unwrap().clone();
    assert!(last.ends_with("--result read-failed"), "{last}");
    assert!(!t.calls().iter().any(|c| c.ends_with("--result unknown")));
}

#[test]
fn a_write_whose_attempt_is_not_recorded_is_not_made() {
    let mut t = world();
    t.fail("store", "journal-attempt");
    let a = t.apply(json!([{"issue": 7, "say": "words"}]));
    assert_eq!(
        a.log,
        vec!["WARN: the journal could not record a write on #7, so it was not made"]
    );
    assert!(t.writes().is_empty());
}

#[test]
fn the_journal_holds_a_body_by_its_sum_and_length_only() {
    let mut t = world();
    t.apply(json!([{"issue": 7, "say": "a secret-free but long body"}]));
    let record = &t.calls()[0];
    assert!(record.starts_with("store journal-record"), "{record}");
    assert!(!record.contains("long body"));
    assert!(record.contains(r#""len":27"#), "{record}");
    assert!(record.contains(r#""sha256":""#));
}

#[test]
fn the_said_and_told_records_follow_a_comment_that_worked() {
    let mut t = world();
    let a = t.apply(said_and_told());
    assert!(a.log.is_empty());
    assert_eq!(fs::read_to_string(said_file(&t)).unwrap(), "conflict:abc");
    assert!(t.calls().contains(&"store park-told 4".to_string()));
}

#[test]
fn a_failed_comment_leaves_the_said_and_told_records_unwritten() {
    let mut t = world();
    t.fail("send", "TicketNote");
    let a = t.apply(said_and_told());
    assert_eq!(
        a.log,
        vec!["WARN: comment on #3 failed", "WARN: comment on #4 failed"]
    );
    no_record_was_made(&t);
}

#[test]
fn a_comment_the_journal_could_not_record_leaves_the_records_unwritten() {
    let mut t = world();
    t.fail("store", "journal-record");
    let a = t.apply(said_and_told());
    assert_eq!(
        a.log,
        vec![
            "WARN: the journal could not record a write on #3, so it was not made",
            "WARN: the journal could not record a write on #4, so it was not made",
        ]
    );
    no_record_was_made(&t);
}

#[test]
fn a_record_that_failed_after_a_good_comment_is_said_in_the_log() {
    // The comment is public and the record is not: each of the two records
    // says so its own way, and neither ends the poll.
    let mut t = world();
    // Order matters: the stub fails a store call on the first pattern of
    // fail-store that matches, so the tell's own refusal comes first and the
    // journal's verbs below it stay ok. The write's parent is gone, so the
    // record of #3 cannot be made; the tell's call answers 1 with no word of
    // its own, as a store that cannot parse its issue number does.
    t.fail("store", "park-told|");
    fs::remove_dir_all(Home::new(&t.w.home).state(State::Refreshes)).unwrap();
    let a = t.apply(said_and_told());
    assert_eq!(a.log.len(), 2, "{:?}", a.log);
    assert_eq!(
        a.log[0],
        format!("WARN: could not write {}", said_file(&t).display())
    );
    // The tell's call was made and refused, so its record is not there.
    assert!(t.calls().iter().any(|c| c.starts_with("store park-told 4")));
    let told = a.log[1].trim_start_matches("WARN: ");
    let head = "could not record the hold on the park of #4 (";
    assert!(told.starts_with(head), "{told}");
    let reason = &told[head.len()..];
    assert!(
        !reason.starts_with(")"),
        "the WARN of the tell named no word: {told}"
    );
}

/// The queue of the two records of having said something: #3 the refresh
/// hold, #4 the park's tell.
fn said_and_told() -> Value {
    json!([
        {"issue": 3, "refresh_said": "conflict:abc", "say": "Not refreshed."},
        {"issue": 4, "park_told": true, "say": "Not started."},
    ])
}

fn said_file(t: &World) -> PathBuf {
    crate::apply::said_file(&t.w.home, 3)
}

/// Neither record was made: no file, no store verb.
fn no_record_was_made(t: &World) {
    assert!(!said_file(t).exists());
    assert!(!t.calls().iter().any(|c| c.starts_with("store park-told")));
}

#[test]
fn a_plan_note_says_its_words_only_the_first_time() {
    let act = json!([{"plan_note": 5, "kind": "held", "id": 77, "say": "A person ticks it."}]);
    let mut t = world();
    t.apply(act.clone());
    assert!(t
        .calls()
        .contains(&"store plan-note 5 --kind held --id 77".to_string()));
    assert!(t.calls().iter().any(|c| noted(c, Some(5))));
    let mut t = world();
    fs::write(t.dir.join("said"), "false").unwrap();
    t.apply(act);
    assert!(!t.calls().iter().any(|c| noted(c, None)));
}

#[test]
fn the_said_file_of_an_issue_is_beside_its_request() {
    assert_eq!(
        crate::apply::said_file(Path::new("/h"), 3),
        Path::new("/h/state/refresh/3.said")
    );
}

#[test]
fn the_files_of_the_hold_and_the_branch_check() {
    let mut t = world();
    let h = t.w.home.clone();
    fs::write(Home::new(&h).refresh_request(6), "{}").unwrap();
    t.apply(json!([
        {"refresh_drop": 6},
        {"refresh_held": "hold refreshes: busy"},
        {"branch_note": "main is red"},
    ]));
    assert!(!Home::new(&h).refresh_request(6).exists());
    assert_eq!(
        fs::read_to_string(Home::new(&h).state(State::RefreshHeld)).unwrap(),
        "hold refreshes: busy"
    );
    assert_eq!(
        fs::read_to_string(Home::new(&h).state(State::BranchCheck)).unwrap(),
        "main is red\n"
    );
    let a = t.apply(json!([{"refresh_held": ""}]));
    assert!(a.log.is_empty());
    assert!(!Home::new(&h).state(State::RefreshHeld).exists());
    assert!(t.calls().is_empty());
}

#[test]
fn a_container_removed_is_said_and_one_not_there_is_not() {
    let mut t = world();
    let a = t.apply(
        json!([{"reap": "tehas-work-5", "why": "no cycle holds the lock of #5", "lock": 5}]),
    );
    assert_eq!(
        a.log,
        vec!["removed the container tehas-work-5: no cycle holds the lock of #5"]
    );
    let mut t = world();
    t.fail("docker", "rm");
    assert!(t
        .apply(json!([{"reap": "tehas-work-5", "why": "x", "lock": 5}]))
        .log
        .is_empty());
}

/// Both factories of one docker can have #5 marked as running, and one container has its
/// name: that of the other works on.
#[test]
fn a_container_of_another_factory_is_not_reaped() {
    let mut t = world();
    fs::write(t.dir.join("folder"), "/other/work/tehas-work-5\n").unwrap();
    let a = t.apply(json!([{"reap": "tehas-work-5", "why": "x", "lock": 5}]));
    assert!(a.log.is_empty(), "{:?}", a.log);
    let removes = t.calls().into_iter().filter(|c| c.contains(" rm "));
    assert_eq!(removes.count(), 0);
}

/// The container of #5 is removed only while no cycle holds the lock of
/// #5: a cycle that took it since the poll read keeps its container, and a
/// removal that names no lock is refused and ends the poll.
#[test]
fn a_reap_whose_lock_is_held_removes_no_container() {
    let reap = json!({"reap": "tehas-work-5", "why": "no cycle holds the lock of #5", "lock": 5});
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    let note = tehas_core::cycle_notes::Note::Lock;
    let lock = fs::File::create(Home::new(&t.w.home).cycle_note(5, note)).unwrap();
    let lock = tehas_core::lock::Held::take(lock).unwrap();
    let a = t.apply(json!([reap.clone()]));
    assert_eq!(
        a.log,
        vec!["skip #5: a cycle holds its lock now, so the container tehas-work-5 was kept"]
    );
    assert!(
        !t.calls()
            .iter()
            .any(|c| c.contains(&format!("{} rm", tehas_core::testing::DOCKER_BIN))),
        "{:?}",
        t.calls()
    );
    drop(lock);
    let a = t.apply(json!([reap]));
    assert_eq!(
        a.log,
        vec!["removed the container tehas-work-5: no cycle holds the lock of #5"]
    );
    let mut t = world();
    let a = t.apply(json!([{"reap": "tehas-work-5", "why": "x"}]));
    assert_eq!(
        a.log,
        vec!["ERROR: the removal of the container tehas-work-5 names no lock to find free, so it was kept"]
    );
    assert_eq!(a.exit, Some(1));
    assert!(!t
        .calls()
        .iter()
        .any(|c| c.contains(&format!("{} rm", tehas_core::testing::DOCKER_BIN))));
}

/// A lost cycle is ended through the store's `cycle-end --lost` (T11.3). A
/// cycle that took the lock since is running, and nothing is said; another
/// failure is said.
#[test]
fn a_lost_cycle_is_ended_through_the_store_and_a_running_one_is_left_alone() {
    let mut t = world();
    let a = t.apply(json!([{"lost_cycle": 7, "attempt": 3}]));
    assert!(t
        .calls()
        .contains(&"store cycle-end 7 --attempt 3 --lost".to_string()));
    assert_eq!(
        a.log,
        vec!["lost #7: attempt 3 died without a word and no cycle holds its lock; ended as lost"]
    );
    let mut t = world();
    t.fail("store", "cycle-end 7|running");
    assert!(t
        .apply(json!([{"lost_cycle": 7, "attempt": 3}]))
        .log
        .is_empty());
    let mut t = world();
    t.fail("store", "cycle-end 7|heard");
    assert!(t
        .apply(json!([{"lost_cycle": 7, "attempt": 3}]))
        .log
        .is_empty());
    let mut t = world();
    t.fail("store", "cycle-end 7");
    assert_eq!(
        t.apply(json!([{"lost_cycle": 7, "attempt": 3}])).log,
        vec!["WARN: the lost cycle of #7 could not be ended (busy)"]
    );
}

/// The poll raises `cycle.ended` of a lost record only when the store
/// answered that its own call wrote the line (T11.9). A record another
/// writer ended first raises nothing here, so no end is raised twice.
#[test]
fn a_lost_end_is_raised_by_the_poll_that_wrote_it_and_only_then() {
    let lost = r#"{"api":1,"verb":"history-show","ok":true,"rows":[{"kind":"cycle","issue":7,"attempt":3,"at":1000,"status":"lost","started_at":900,"recorded_at":1200,"seq":4,"reported":false}]}"#;
    let end = |already: bool| {
        format!(r#"{{"api":1,"verb":"cycle-end","ok":true,"cycle":{{}},"already":{already}}}"#)
    };
    let mut t = world();
    fs::write(t.dir.join("history"), lost).unwrap();
    fs::write(t.dir.join("end"), end(false)).unwrap();
    t.apply(json!([{"lost_cycle": 7, "attempt": 3}]));
    let heard = t.heard.lock().unwrap().clone();
    assert_eq!(heard.len(), 1, "{heard:?}");
    let e: tehas_ports::events::Envelope =
        serde_json::from_str(heard[0].strip_prefix("event ").unwrap()).unwrap();
    assert_eq!(e.key.as_str(), "7-3");
    let tehas_ports::events::Event::CycleEnded(p) = &e.event else {
        panic!("{e:?}")
    };
    assert_eq!(
        (p.end, p.outcome.as_str()),
        (tehas_ports::events::End::Failed, "lost")
    );
    let mut t = world();
    fs::write(t.dir.join("history"), lost).unwrap();
    fs::write(t.dir.join("end"), end(true)).unwrap();
    t.apply(json!([{"lost_cycle": 7, "attempt": 3}]));
    assert!(t.heard.lock().unwrap().is_empty());
    assert!(!t
        .calls()
        .iter()
        .any(|c| c.starts_with("store history-show")));
}

/// A question the poll records raises `question.asked`, read back from the
/// store; a replay of one on record raises nothing.
#[test]
fn a_question_the_poll_records_is_raised_once() {
    let mut t = world();
    fs::write(
        t.dir.join("questions"),
        r#"{"api":1,"verb":"question-list","ok":true,"questions":[{"id":5,"issue":12,"kind":"plan","attempt":1,"posted_at":1000,"offers":null,"options":["Adopt all"]}]}"#,
    )
    .unwrap();
    let asked =
        r#"{"api":1,"verb":"question-asked","ok":true,"question":{"id":5},"already":false}"#;
    let mut log = Vec::new();
    t.w.raise_asked(12, asked, &mut log);
    assert!(log.is_empty(), "{log:?}");
    assert!(t
        .calls()
        .contains(&"store question-list --after 4".to_string()));
    let heard = t.heard.lock().unwrap().clone();
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert!(heard[0].contains(r#""kind":"Plan""#), "{}", heard[0]);
    t.w.raise_asked(12, &asked.replace("false", "true"), &mut log);
    assert_eq!(t.heard.lock().unwrap().len(), 1);
}

#[test]
fn an_action_of_no_kind_apply_knows_is_left() {
    let mut t = world();
    let odd = json!({"mystery": 8});
    let a = t.apply(json!([odd, {"branch_note": "x"}]));
    assert_eq!(a.left, vec![odd]);
}

fn start_of(n: u64, given: &str) -> Value {
    json!({"start": n, "by": "alice", "how": "`tehas:ready` label", "at": "2026-10-26T10:00:00Z",
        "given": given, "remove": [READY], "verb": "labelled", "text": true,
        "body_sha256": "a".repeat(64), "title_sha256": "b".repeat(64),
        "links": ["https://github.com/user-attachments/assets/1"],
        "credit": {"kind": "start", "issue": n, "event_id": format!("LE_{n}")}})
}

/// When `start_of`'s approval was given.
const READY_AT: i64 = 1_793_008_800;

/// The credits of a world's poll: on each of issues 1 to 20, which carry
/// the ready label, alice's plan label (`LP_<n>`) ten seconds before her
/// ready label (`LE_<n>`) at `READY_AT`, and the blocked label by bob on
/// issue 21, which carries it alone.
/// How the world's credits show issue 7's plan application: the one shape
/// a test means to be the case, the rest as [`credits`]'s own.
enum PlanProof {
    /// alice's, as every world's credits have it.
    Alice,
    /// Another account applied it: not the one a session may name.
    By(&'static str),
    /// An application the site gave no account for.
    NoAccount,
    /// An application with no event id: the read cannot name its event.
    NoEventId,
    /// No application at all.
    None,
    /// The events could not be read.
    Unread,
    /// The issue's labels were not read whole: the list may be missing one.
    NoLabels,
}

fn credits() -> tehas_core::credit::Credits {
    credits_with(PlanProof::Alice)
}

fn credits_with(f: PlanProof) -> tehas_core::credit::Credits {
    use tehas_core::credit::{
        judge, Account, Approvers, Consumed, CreditRead, GrantLabel, IssueRead, PinState,
    };
    use tehas_core::label_pins::Record;
    use tehas_ports::{
        Account as PortAccount, AccountId, AccountKind, Act, At, EventId, Got, Happened, Login,
        Mark, MarkHeld, MarkId, Realm, TicketEvent, Took, Whole,
    };
    let name = |m: &Mark| match m {
        Mark::Act(Act::Approve) => GrantLabel::Ready.name().to_string(),
        Mark::Act(Act::Plan) => GrantLabel::Plan.name().to_string(),
        Mark::Act(Act::Block) => GrantLabel::Blocked.name().to_string(),
        _ => String::new(),
    };
    let marks = [
        (Mark::Act(Act::Approve), "LA_ready"),
        (Mark::Act(Act::Plan), "LA_plan"),
        (Mark::Act(Act::Block), "LA_blocked"),
    ];
    let event = |mark: &Mark, by: &str, ev: String, at: i64| {
        let mut a = PortAccount::new(Realm::CodeHost, Login::new(by), AccountKind::Person);
        a.id = Some(AccountId::new(format!("U_{by}")));
        let mut e = TicketEvent::new(Happened::Marked(mark.clone()));
        e.by = Some(a);
        e.at = Some(At::new(at));
        e.mark_id = marks
            .iter()
            .find(|(m, _)| m == mark)
            .map(|(_, id)| MarkId::new(*id));
        e.event_id = Some(EventId::new(ev));
        e
    };
    let took = |items: Vec<TicketEvent>| -> Got<Took<TicketEvent>> {
        let mut t = Took::default();
        t.items = items;
        Ok(t)
    };
    let (ready, plan, blocked) = (&marks[0].0, &marks[1].0, &marks[2].0);
    let mut histories: Vec<(u64, Got<Took<TicketEvent>>)> = (1..=20)
        .map(|n| {
            let got = if n == 7 {
                match &f {
                    PlanProof::Alice | PlanProof::NoLabels => took(vec![
                        event(plan, "alice", format!("LP_{n}"), READY_AT - 10),
                        event(ready, "alice", format!("LE_{n}"), READY_AT),
                    ]),
                    PlanProof::By(who) => took(vec![
                        event(plan, who, format!("LP_{n}"), READY_AT - 10),
                        event(ready, "alice", format!("LE_{n}"), READY_AT),
                    ]),
                    PlanProof::NoAccount => {
                        let mut v = vec![
                            event(plan, "alice", format!("LP_{n}"), READY_AT - 10),
                            event(ready, "alice", format!("LE_{n}"), READY_AT),
                        ];
                        v[0].by = None;
                        took(v)
                    }
                    PlanProof::NoEventId => {
                        let mut v = vec![
                            event(plan, "alice", format!("LP_{n}"), READY_AT - 10),
                            event(ready, "alice", format!("LE_{n}"), READY_AT),
                        ];
                        v[0].event_id = None;
                        took(v)
                    }
                    PlanProof::None => {
                        took(vec![event(ready, "alice", format!("LE_{n}"), READY_AT)])
                    }
                    PlanProof::Unread => Err(tehas_ports::Outcome::Unread(
                        tehas_ports::Unread::Inconsistent,
                    )),
                }
            } else {
                took(vec![
                    event(plan, "alice", format!("LP_{n}"), READY_AT - 10),
                    event(ready, "alice", format!("LE_{n}"), READY_AT),
                ])
            };
            (n, got)
        })
        .collect();
    histories.push((
        21,
        took(vec![event(blocked, "bob", "LB_21".to_string(), READY_AT)]),
    ));
    let carried_ready = [ready.clone()];
    let carried_blocked = [blocked.clone()];
    let reads: Vec<IssueRead> = histories
        .iter()
        .map(|(n, history)| IssueRead {
            number: *n,
            carried: match (*n, &f) {
                (21, _) => Some(&carried_blocked[..]),
                (7, PlanProof::NoLabels) => None,
                _ => Some(&carried_ready[..]),
            },
            history,
            consumed: Consumed::Never,
            board: None,
        })
        .collect();
    let held: Got<Whole<MarkHeld>> = Ok(Whole::new(
        marks
            .iter()
            .map(|(m, id)| MarkHeld::new(m.clone(), MarkId::new(*id)))
            .collect(),
    ));
    let pins = PinState::of(&Ok(Record::Kept(
        marks
            .iter()
            .map(|(m, id)| (name(m), id.to_string()))
            .collect(),
    )));
    judge(CreditRead {
        pins: &pins,
        marks_before: &held,
        marks_after: &held,
        approvers: &Approvers {
            allowed: ["U_alice".to_string(), "U_bob".to_string()].into(),
            unrecorded: Default::default(),
            bot: Account {
                login: "tehas-bot".to_string(),
                id: Some("U_bot".to_string()),
                person: false,
            },
            millwright: None,
        },
        mark_name: &name,
        issues: &reads,
    })
}

/// The calls a test reads, each as its program and first word.
fn steps(t: &World) -> Vec<String> {
    t.writes()
        .iter()
        .map(|c| match c.strip_prefix("send ") {
            Some(w) => format!("send {}", serde_json::from_str::<Value>(w).unwrap()["type"]),
            None => c.split(' ').take(2).collect::<Vec<_>>().join(" "),
        })
        .collect()
}

#[test]
fn a_start_on_an_epics_approval_is_recorded_as_the_persons_label() {
    let mut t = world();
    let mut st = start_of(7, "approved");
    st["credit"] = json!({"kind": "parent", "issue": 5, "event_id": "LE_5"});
    st["verb"] = json!("approved on epic #5, labelled by the millwright,");
    st["how"] = json!("`tehas:ready` label on epic #5 at 2026-10-25T09:00:00Z, which the millwright carried to this sub-issue");
    let a = t.apply(json!([st]));
    assert_eq!(a.exit, None);
    assert_eq!(
        a.log,
        vec!["start #7 (approved on epic #5, labelled by the millwright, by alice)"]
    );
    let c = t.writes();
    assert!(c[0].contains("approval-record 7 --at 1793008800 --by alice --how approved"));
    assert!(c[0].contains("--label tehas:ready"));
    assert!(c.iter().any(|l| note_text(l).contains(
        "(authorized by @alice's `tehas:ready` label on epic #5 at 2026-10-25T09:00:00Z, which the millwright carried to this sub-issue)."
    )));
}

/// A start's approval records that its sum is of the text as the site holds
/// it, the last of what it gives.
#[test]
fn a_start_records_the_form_of_its_sum() {
    let mut t = world();
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, None);
    let c = t.writes();
    assert!(c[0].contains("approval-record 7 --at 1793008800 --by alice --how approved"));
    assert!(c[0].ends_with(" --body-form raw"), "{}", c[0]);
}

/// The start that records a person's approval raises `ticket.acted` once,
/// of the record the store answered, keyed on the label event's moment the
/// record carries (T11.9). The factory's own givens are no acts of a
/// person, and a record that is not an approval raises nothing.
#[test]
fn the_start_that_records_a_persons_approval_raises_its_act() {
    let mut t = world();
    fs::write(
        t.dir.join("approved"),
        r#"{"api":1,"verb":"approval-record","ok":true,"approval":{"issue":7,"at":1793008800,"by":"alice","how":"approved"}}"#,
    )
    .unwrap();
    t.apply(json!([start_of(7, "approved")]));
    let heard = t.heard.lock().unwrap().clone();
    assert_eq!(heard.len(), 1, "{heard:?}");
    let e: tehas_ports::events::Envelope =
        serde_json::from_str(heard[0].strip_prefix("event ").unwrap()).unwrap();
    assert_eq!(e.key.as_str(), "7@Approve@2026-10-26T10:00:00Z");
    let tehas_ports::events::Event::TicketActed(p) = &e.event else {
        panic!("{e:?}")
    };
    assert_eq!(p.act, tehas_ports::Act::Approve);
    assert_eq!(p.by.login.as_str(), "alice");
    assert_eq!(p.at, tehas_ports::At::new(1793008800));
    // The answer holds no approval: nothing was recorded as an act.
    let mut t = world();
    t.apply(json!([start_of(7, "approved")]));
    assert!(t.heard.lock().unwrap().is_empty());
}

/// The act is raised by the start whose claim took the issue, not by the
/// one that recorded the approval (T11.9): a claim that fails raises
/// nothing, and the next poll's claim raises the act once.
#[test]
fn a_start_whose_claim_fails_raises_nothing_and_the_next_raises_once() {
    let mut t = world();
    fs::write(
        t.dir.join("approved"),
        r#"{"api":1,"verb":"approval-record","ok":true,"approval":{"issue":7,"at":1793008800,"by":"alice","how":"approved"}}"#,
    )
    .unwrap();
    t.fail("send", MARK7);
    t.apply(json!([start_of(7, "approved")]));
    assert!(t.heard.lock().unwrap().is_empty());
    fs::remove_file(t.dir.join("fail-send")).unwrap();
    t.apply(json!([start_of(7, "approved")]));
    let heard = t.heard.lock().unwrap().clone();
    assert_eq!(heard.len(), 1, "{heard:?}");
    let e: tehas_ports::events::Envelope =
        serde_json::from_str(heard[0].strip_prefix("event ").unwrap()).unwrap();
    assert_eq!(e.key.as_str(), "7@Approve@2026-10-26T10:00:00Z");
}

#[test]
fn a_read_only_start_that_worked_is_kept_on_record_and_one_that_failed_is_not() {
    let mut t = world();
    t.w.host.read_only = true;
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, None);
    let home = t.w.home.clone();
    assert_eq!(
        tehas_core::read_only::recorded_checked(&home).unwrap(),
        vec![7]
    );
    let r = tehas_core::read_only::read_records(&home).unwrap();
    assert_eq!(r[0]["how"], "cycle");
    t.fail("send", r#""type":"Mark","value":{"ticket":{"Number":8}"#);
    t.apply(json!([start_of(8, "approved")]));
    assert_eq!(
        tehas_core::read_only::recorded_checked(&home).unwrap(),
        vec![7]
    );
}

#[test]
fn a_start_off_read_only_leaves_no_record() {
    let mut t = world();
    t.apply(json!([start_of(7, "approved")]));
    assert!(tehas_core::read_only::recorded_checked(&t.w.home)
        .unwrap()
        .is_empty());
}

thread_local! {
    /// What `say_now` wrote, each line with whether the unit had started then.
    static SAID_NOW: std::cell::RefCell<Vec<(String, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
    static CALLS_LOG: std::cell::RefCell<PathBuf> = const { std::cell::RefCell::new(PathBuf::new()) };
}

fn say_now(line: &str) {
    let started = CALLS_LOG.with(|p| {
        fs::read_to_string(&*p.borrow())
            .unwrap_or_default()
            .lines()
            .any(|l| l == "start 7")
    });
    SAID_NOW.with(|s| s.borrow_mut().push((line.to_string(), started)));
}

/// The cycle writes its own end to the poll's log, and a start that is
/// refused at once ends before the start returns: the start's line is written
/// before its unit runs, not after it.
#[test]
fn a_start_writes_its_line_before_its_unit_runs() {
    let mut t = world();
    CALLS_LOG.with(|p| *p.borrow_mut() = t.dir.join("calls.log"));
    t.w.say_now = Some(say_now);
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, None);
    let said = SAID_NOW.with(|s| s.borrow().clone());
    assert_eq!(
        said,
        vec![("start #7 (labelled by alice)".to_string(), false)]
    );
    assert!(steps(&t).contains(&"start 7".to_string()));
    assert!(
        !a.log.iter().any(|l| l.starts_with("start #7")),
        "{:?}",
        a.log
    );
}

#[test]
fn a_start_records_marks_says_and_starts_in_that_order() {
    let mut t = world();
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, None);
    assert_eq!(a.log, vec!["start #7 (labelled by alice)"]);
    assert_eq!(a.printed, vec!["the status line"]);
    assert_eq!(
        steps(&t),
        vec![
            "store approval-record",
            "store cycle-show",
            "store park-show",
            "send \"Mark\"",
            "send \"Unmark\"",
            "send \"TicketNote\"",
            "start 7",
            "store cycle-show",
            "status ",
        ]
    );
    let c = t.writes();
    assert!(c[0].contains("approval-record 7 --at 1793008800 --by alice --how approved"));
    assert!(c[0].contains(&format!("--body-sha {} ", "a".repeat(64))));
    assert!(c[0].contains("--label tehas:ready"));
    assert!(c[0].contains(&format!("--title-sha {}", "b".repeat(64))));
    // The claim in parts: the running mark, then the word it takes the
    // place of off, then the comment.
    assert_eq!(c[3], marked(7, "tehas:running", true));
    assert_eq!(c[4], marked(7, "tehas:ready", false));
    assert!(note_text(&c[5]).contains("Tehas cycle started on `tehas-tehas` at "));
    assert!(note_text(&c[5]).contains("(authorized by @alice's `tehas:ready` label)"));
    let input: Value =
        serde_json::from_str(&fs::read_to_string(t.dir.join("input.json")).unwrap()).unwrap();
    assert_eq!(
        input,
        json!({"links": ["https://github.com/user-attachments/assets/1"]})
    );
    // The input file goes once the store has it.
    assert_eq!(fs::read_dir(t.w.home.join("tmp")).unwrap().count(), 0);
}

#[test]
fn a_start_binds_its_driver_in_the_record_and_a_classic_one_names_it_too() {
    let mut t = world();
    let mut a = start_of(7, "approved");
    a["driver"] = json!("lean");
    t.apply(json!([a]));
    let input: Value =
        serde_json::from_str(&fs::read_to_string(t.dir.join("input.json")).unwrap()).unwrap();
    assert_eq!(input["driver"], "lean");
    let mut b = start_of(8, "approved");
    b["driver"] = json!("classic");
    t.apply(json!([b]));
    let input: Value =
        serde_json::from_str(&fs::read_to_string(t.dir.join("input.json")).unwrap()).unwrap();
    assert_eq!(input["driver"], "classic");
}

#[test]
fn an_approval_the_store_refuses_starts_nothing() {
    let mut t = world();
    t.fail("store", "approval-record 7|busy");
    let a = t.apply(json!([start_of(7, "approved"), start_of(8, "approved")]));
    assert_eq!(a.exit, Some(1));
    assert_eq!(
        &a.log[..2],
        &[
            "start #7 (labelled by alice)",
            "ERROR: could not write the approval record of #7 (busy), not starting a cycle"
        ]
    );
    assert!(!t.writes().contains(&marked(7, "tehas:running", true)));
    // The issue after it still starts: the bash goes on to the next one.
    assert!(t.writes().contains(&marked(8, "tehas:running", true)));
}

#[test]
fn an_approval_that_started_a_cycle_already_is_skipped() {
    let mut t = world();
    t.fail("store", "approval-record|used");
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, None);
    assert_eq!(
        a.log,
        vec![
            "start #7 (labelled by alice)",
            "skip #7: its approval of 2026-10-26T10:00:00Z started a cycle already"
        ]
    );
}

/// The approval-record calls of a world, as the stub wrote them.
fn records(t: &World) -> Vec<String> {
    t.writes()
        .into_iter()
        .filter(|c| c.starts_with("store approval-record"))
        .collect()
}

/// The claim takes the event, the label and its id from the poll's credits,
/// with how far the start uses the issue up: a start on bob's blocked label
/// is recorded as that label, never as a ready label nobody applied (N6).
#[test]
fn a_claim_records_the_label_event_the_credits_name() {
    let mut t = world();
    let mut st = start_of(21, "approved");
    st["by"] = json!("bob");
    let blocked = tehas_core::credit::GrantLabel::Blocked.name();
    st["remove"] = json!([blocked]);
    st["credit"] = json!({"kind": "start", "issue": 21, "event_id": "LB_21"});
    st["approved_label"] = json!(READY);
    t.apply(json!([st]));
    let rec = records(&t);
    assert_eq!(rec.len(), 1, "{rec:?}");
    assert!(rec[0].contains(&format!("--label {blocked}")), "{}", rec[0]);
    assert!(
        rec[0].contains("--event-id LB_21 --label-id LA_blocked --consumed-through 1793008800"),
        "{}",
        rec[0]
    );
    // A planned start rests on the person's plan label, and is used up
    // through the newest granting event of the issue.
    let mut t = world();
    let mut st = start_of(7, "approved");
    st["credit"] = json!({"kind": "plan", "issue": 7, "event_id": "LP_7"});
    t.apply(json!([st]));
    let rec = records(&t);
    assert!(
        rec[0].contains(&format!(
            "--label {} --title-sha",
            tehas_core::credit::GrantLabel::Plan.name()
        )) && rec[0].contains("--event-id LP_7 --label-id LA_plan --consumed-through 1793008800"),
        "{}",
        rec[0]
    );
}

/// A planned start asks the record beside the issue at the edge too: the
/// file must still name the application its start was kept on. A record
/// that names none, or another, drops with the start: nothing is written
/// and the issue says why. The same event that stands starts.
#[test]
fn a_planned_start_that_names_no_standing_application_starts_nothing() {
    let keep = "skip #7: the plan's start names no application that stands: nothing starts and its record comes off";
    for event in [Value::Null, json!("LP_other")] {
        let mut t = world();
        let h = t.w.home.clone();
        let f = Home::new(&h).plan_start(7);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        let mut rec = json!({"by": "alice", "sum": "s"});
        if !event.is_null() {
            rec["event"] = event.clone();
        }
        fs::write(&f, format!("{rec}\n")).unwrap();
        let mut st = start_of(7, "approved");
        st["verb"] = json!("planned");
        st["credit"] = json!({"kind": "plan", "issue": 7, "event_id": "LP_7"});
        let a = t.apply(json!([st]));
        assert!(a.log.iter().any(|l| l == keep), "{event}: {:?}", a.log);
        assert!(
            !a.log.iter().any(|l| l.starts_with("start #7")),
            "{event}: {:?}",
            a.log
        );
        assert!(records(&t).is_empty(), "{event}");
        assert!(!f.exists(), "{event}: the record must be gone");
    }
    let mut t = world();
    let h = t.w.home.clone();
    let f = Home::new(&h).plan_start(7);
    fs::create_dir_all(f.parent().unwrap()).unwrap();
    fs::write(
        &f,
        format!("{}\n", json!({"by": "alice", "sum": "s", "event": "LP_7"})),
    )
    .unwrap();
    let mut st = start_of(7, "approved");
    st["verb"] = json!("planned");
    st["credit"] = json!({"kind": "plan", "issue": 7, "event_id": "LP_7"});
    let a = t.apply(json!([st]));
    assert!(
        a.log.iter().any(|l| l.starts_with("start #7")),
        "{:?}",
        a.log
    );
    assert!(!a.log.iter().any(|l| l == keep));
}

/// The claim refuses when the credits name another event than the one the
/// decision read, or none, or when the action names no credit, and the
/// start writes nothing.
#[test]
fn a_claim_refuses_an_event_its_start_was_not_decided_on() {
    let cases: Vec<(Value, &str)> = vec![
        (
            json!({"kind": "start", "issue": 7, "event_id": "LE_8"}),
            "skip #7: the label event credited now is not the one its start was decided on, so nothing starts",
        ),
        (
            json!({"kind": "start", "issue": 30, "event_id": "LE_30"}),
            "skip #7: its start names no credit of an approval, so nothing starts",
        ),
        (
            json!({"kind": "parent", "issue": 30, "event_id": "LE_30"}),
            "skip #7: its approval is not credited now: its label events were not judged this poll, so nothing starts",
        ),
        (
            Value::Null,
            "skip #7: its start names no credit of an approval, so nothing starts",
        ),
    ];
    for (credit, line) in cases {
        let mut t = world();
        let mut st = start_of(7, "approved");
        st["credit"] = credit.clone();
        let a = t.apply(json!([st]));
        assert_eq!(a.exit, None, "{credit}");
        assert_eq!(
            a.log,
            vec!["start #7 (labelled by alice)", line],
            "{credit}"
        );
        assert!(records(&t).is_empty(), "{credit}");
        assert!(steps(&t).iter().all(|c| !c.starts_with("send")), "{credit}");
    }
    let mut t = world();
    t.w.credits = None;
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(
        a.log[1],
        "skip #7: this poll read no credit of an approval, so nothing starts"
    );
    assert!(records(&t).is_empty());
}

/// A label start whose time cannot be read records nothing: now() is no
/// time a person approved at.
#[test]
fn a_label_start_whose_time_cannot_be_read_starts_nothing() {
    for at in [json!("yesterday"), json!(""), Value::Null] {
        let mut t = world();
        let mut a = start_of(7, "approved");
        a["at"] = at.clone();
        let done = t.apply(json!([a]));
        assert!(records(&t).is_empty(), "{at}");
        assert!(
            done.log[1].starts_with("skip #7: the time of its approval cannot be read"),
            "{:?}",
            done.log
        );
    }
}

#[test]
fn a_store_that_cannot_be_used_ends_the_poll_with_78_before_any_mark() {
    let mut t = world();
    t.fail("store", "approval-record|absent");
    let a = t.apply(json!([start_of(7, "approved"), {"branch_note": "x"}]));
    assert_eq!(a.exit, Some(78));
    assert!(a.log[1].starts_with(
        "ERROR: the state store cannot be used, not starting a cycle for #7: store: absent"
    ));
    assert!(a.printed.is_empty());
    assert!(!Home::new(&t.w.home).state(State::BranchCheck).exists());
}

/// A world whose gate book has #7 and #8, both lifted, and whose poll let #7 go by its lift.
fn by_a_lift() -> World {
    let mut t = world();
    let entry = |issue| tehas_core::plugin::gate::HeldEntry {
        issue,
        plugin: "guard".into(),
        text: "held".into(),
        lifted: true,
    };
    tehas_core::plugin::gate::write_book(&t.w.home, &[entry(7), entry(8)]).unwrap();
    t.w.lifted = vec![7];
    t
}

/// The issues whose lift stands in the gate's book.
fn lifts(t: &World) -> Vec<u64> {
    let (_, book) = tehas_core::plugin::gate::read_book_file(&t.w.home);
    book.iter().filter(|e| e.lifted).map(|e| e.issue).collect()
}

/// A start spends the lift it went by behind its claim, and no other one: not that of
/// another issue, nor its own where the gate let it go without. A claim that fails
/// spends none.
#[test]
fn a_start_spends_the_lift_it_went_by_once_it_has_the_issue() {
    let mut t = by_a_lift();
    let a = t.apply(json!([start_of(7, "approved")]));
    assert!(!a.log.iter().any(|l| l.contains("lift")), "{:?}", a.log);
    assert_eq!(lifts(&t), [8]);

    let mut t = by_a_lift();
    t.w.lifted.clear();
    t.apply(json!([start_of(7, "approved")]));
    assert!(t.calls().iter().any(|c| c == "start 7"));
    assert_eq!(lifts(&t), [7, 8]);

    let mut t = by_a_lift();
    t.fail("send", r#""type":"Mark""#);
    t.apply(json!([start_of(7, "approved")]));
    assert!(!t.calls().iter().any(|c| c == "start 7"));
    assert_eq!(lifts(&t), [7, 8]);
}

/// A lift that cannot be spent behind the claim is said, and the start goes on: the issue
/// is marked running by then.
#[test]
fn a_lift_that_cannot_be_spent_behind_the_claim_is_said() {
    use std::os::unix::fs::PermissionsExt;
    let mut t = by_a_lift();
    let state = tehas_core::home::Home::new(&t.w.home).state_dir();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o500)).unwrap();
    let a = t.apply(json!([start_of(7, "approved")]));
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    let said = "WARN: #7: the lift of its gate hold could not be spent";
    assert_eq!(
        a.log.iter().filter(|l| l.starts_with(said)).count(),
        1,
        "{:?}",
        a.log
    );
    assert!(t.calls().iter().any(|c| c == "start 7"));
    assert_eq!(lifts(&t), [7, 8]);
}

/// B5: the claim's parts in order, the owner assigned last; an assign the
/// site refuses is said, and the claim stands.
#[test]
fn a_claim_assigns_its_owner_last_and_stands_when_the_site_refuses() {
    let who = tehas_ports::AccountId::new("904");
    let assign = sent(&tehas_ports::Write::Assign {
        ticket: key(7),
        who: who.clone(),
    });
    let mut t = world();
    t.w.host.owner = "carol".into();
    t.w.assignee = Some(who.clone());
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, None);
    let w = t.writes();
    let at = |line: &str| w.iter().position(|c| c == line);
    assert!(at(&marked(7, "tehas:running", true)) < at(&marked(7, "tehas:ready", false)));
    assert!(at(&marked(7, "tehas:ready", false)) < at(&assign), "{w:?}");
    let mut t = world();
    t.w.host.owner = "carol".into();
    let again = who.clone();
    t.w.assignee = Some(who);
    t.fail("send", r#""type":"Assign""#);
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, None);
    assert!(a.log.contains(
        &"WARN: could not assign #7 to carol, marking it running without an assignee".to_string()
    ));
    assert!(t.calls().iter().any(|c| c == "start 7"));
    // A long one can be no account but a secret.
    let mut t = world();
    t.w.host.owner = "hunter2hunter".into();
    t.w.assignee = Some(again);
    t.fail("send", r#""type":"Assign""#);
    let log = t.apply(json!([start_of(7, "approved")])).log.join(" ");
    assert!(!log.contains("hunter2"), "{log}");
    assert!(
        log.contains("could not assign #7 to the account of TEHAS_ASSIGNEE"),
        "{log}"
    );
}

/// The site answered the claim's mark and the settle did not reach the
/// store: the claim goes on as answered. The approval stays on record, the
/// rest of the claim follows and the cycle starts, as it did before an
/// unrecorded answer was a case of its own. Only a close takes the unknown
/// path, whose fact the poll's settle raises once
/// (a_close_answered_but_not_recorded_raises_once_from_the_settle).
#[test]
fn a_claim_answered_but_not_recorded_starts_the_cycle_it_was_approved_for() {
    let who = tehas_ports::AccountId::new("904");
    let mut t = world();
    t.w.host.owner = "carol".into();
    t.w.assignee = Some(who.clone());
    // The running mark is the first journalled write of this start: the
    // site made it and answered; only its settle is refused.
    t.fail("store", "journal-settle --action 1");
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, None, "{:?}", a.log);
    assert!(
        !a.log
            .iter()
            .any(|l| l.contains("could not mark #7 as running")),
        "{:?}",
        a.log
    );
    // The answer itself settles it: no unknown read-back of the mark.
    assert!(
        !a.log.iter().any(|l| l.contains("did not answer")),
        "{:?}",
        a.log
    );
    let w = t.calls();
    assert!(
        !w.iter().any(|c| c.contains("--undo")),
        "the approval was withdrawn: {w:?}"
    );
    // The claim went on as answered: the owner was assigned and the unit
    // started.
    assert!(t.writes().contains(&sent(&tehas_ports::Write::Assign {
        ticket: key(7),
        who,
    })));
    assert!(w.iter().any(|c| c.starts_with("start 7")), "{w:?}");
}

#[test]
fn a_mark_that_fails_takes_the_approval_back_and_starts_nothing() {
    let mut t = world();
    t.fail("send", MARK7);
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, Some(1));
    assert_eq!(
        a.log.last().unwrap(),
        "ERROR: could not mark #7 as running, not starting a cycle: refused: an input is not valid"
    );
    assert!(t
        .writes()
        .iter()
        .any(|c| c.starts_with("store approval-record 7 --undo --at 1793008800")));
    assert!(!t.calls().iter().any(|c| c.starts_with("start ")));
}

#[test]
fn a_unit_that_never_says_it_started_is_put_back_and_said() {
    let mut t = world();
    t.fail("start", "7");
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, Some(1));
    assert_eq!(
        a.log.last().unwrap(),
        "ERROR: the cycle for #7 did not start: its start exited 1"
    );
    let w = t.writes();
    assert!(w
        .iter()
        .any(|c| c.starts_with("store approval-record 7 --undo")));
    // The person's mark goes on before the running one comes off.
    let on = w
        .iter()
        .position(|c| *c == marked(7, "needs-human-attention", true));
    let off = w
        .iter()
        .position(|c| *c == marked(7, "tehas:running", false));
    assert!(on.is_some() && on < off, "{w:?}");
    assert!(w.last().unwrap().starts_with("status"));
    assert!(w
        .iter()
        .any(|c| c.contains("`tehas-cycle@7.service` did not come up: its start exited 1.")));
}

/// Ruling 4: after a unit that did not come up, the undo keeps the mark of
/// what the start used up out of reach, so a failed unmark of the label
/// cannot start twice on one approval. The withdraw path keeps it as before:
/// the label stays and the next poll records the approval again.
#[test]
fn a_unit_that_never_came_up_undoes_the_approval_keeping_its_mark() {
    let mut t = world();
    t.fail("start", "7");
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, Some(1), "{:?}", a.log);
    assert!(
        t.writes()
            .iter()
            .any(|c| c == "store approval-record 7 --undo --at 1793008800 --keep-mark"),
        "{:?}",
        t.writes()
    );
    let mut t = world();
    t.fail("send", MARK7);
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, Some(1), "{:?}", a.log);
    assert!(
        t.writes()
            .iter()
            .any(|c| c == "store approval-record 7 --undo --at 1793008800"),
        "{:?}",
        t.writes()
    );
}

/// A start of the host's: the approval of `tehas start`, which no label backs.
fn host_start_of(n: u64) -> Value {
    let mut a = start_of(n, "host");
    a["by"] = json!("host");
    a["remove"] = json!([]);
    a
}

#[test]
fn a_host_start_that_gives_up_before_its_cycle_keeps_the_hosts_approval() {
    // The host's approval is the only record that asks for the start: a
    // failure that may pass leaves it for the next poll.
    for (program, pattern) in [("send", MARK7), ("store", "cycle-show|busy")] {
        let mut t = world();
        t.fail(program, pattern);
        let a = t.apply(json!([host_start_of(7)]));
        assert_eq!(a.exit, Some(1), "{pattern}");
        let w = t.writes();
        assert!(
            !w.iter().any(|c| c.contains("approval-record 7 --undo")),
            "{pattern}: {w:?}"
        );
        assert!(
            a.log.contains(
                &"the host's approval of #7 stays on record: the next poll tries it again"
                    .to_string()
            ),
            "{pattern}: {:?}",
            a.log
        );
        assert!(!t.calls().iter().any(|c| c.starts_with("start ")));
    }
}

#[test]
fn a_host_start_whose_unit_does_not_come_up_says_to_run_tehas_start_again() {
    let mut t = world();
    t.fail("start", "7");
    let a = t.apply(json!([host_start_of(7)]));
    assert_eq!(a.exit, Some(1));
    let w = t.writes();
    assert!(w
        .iter()
        .any(|c| c.starts_with("store approval-record 7 --undo --at 1793008800")));
    let said = w
        .iter()
        .find(|c| c.contains("did not come up"))
        .expect("the comment");
    assert!(
        said.contains("To retry, run `tehas start 7` on `tehas-tehas`."),
        "{said}"
    );
    assert!(!said.contains("apply `tehas:ready`"), "{said}");
}

#[test]
fn a_mark_answered_unknown_that_landed_starts_the_cycle() {
    let mut t = world();
    t.fail("send", &format!("{MARK7}|maybe"));
    // The read of the ports finds the mark on: it landed.
    let landed = tehas_ports::fake::World::new().ticket(7, |i| i.mark(mark("tehas:running")));
    reads_from(&mut t, &landed);
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!(a.exit, None, "{:?}", a.log);
    assert!(
        a.log.contains(
            &"#7 is marked tehas:running: the adapter did not answer, and the mark is there"
                .to_string()
        ),
        "{:?}",
        a.log
    );
    let w = t.writes();
    assert!(
        !w.iter().any(|c| c.contains("approval-record 7 --undo")),
        "{w:?}"
    );
    assert!(t.calls().iter().any(|c| c == "start 7"));
    // Its row stays open: a person may have put the mark on, and the lost
    // one still land.
    let settles = settled(&t);
    assert!(settles[0].contains("--action 1 --result unknown"));
    assert!(
        !settles.iter().any(|s| s.contains("--action 1 --result ok")),
        "{settles:?}"
    );
}

/// The mark the read finds may be an earlier poll's: with that row open too,
/// the claim settles neither.
#[test]
fn a_claim_beside_an_older_open_mark_settles_no_row() {
    let mut t = world();
    t.fail("send", &format!("{MARK7}|maybe"));
    let landed = tehas_ports::fake::World::new().ticket(7, |i| i.mark(mark(RUNNING)));
    reads_from(&mut t, &landed);
    let on = Write::Mark {
        ticket: key(7),
        mark: mark(RUNNING),
    };
    let on = looked_key(7, &json!(tehas_core::journal::kept(&on).unwrap()));
    t.w.looked.insert(on, Looked::Again);
    t.apply(json!([start_of(7, "approved")]));
    assert!(t.calls().iter().any(|c| c == "start 7"));
    let settles = settled(&t);
    assert!(settles[0].contains("--action 1 --result unknown"));
    assert!(!settles.iter().any(|s| s.contains("--action 1 --result ok")));
}

#[test]
fn a_mark_answered_unknown_that_did_not_land_starts_nothing() {
    // The claim is its running mark alone (B5): a read that finds it off,
    // or no read that can tell, has the claim not made.
    for reads in [
        Some(tehas_ports::fake::World::new().ticket(7, |i| i.mark(mark("tehas:ready")))),
        None,
    ] {
        let mut t = world();
        t.fail("send", &format!("{MARK7}|maybe"));
        if let Some(world) = &reads {
            reads_from(&mut t, world);
        }
        let a = t.apply(json!([start_of(7, "approved")]));
        assert_eq!(a.exit, Some(1), "{:?}", a.log);
        assert_eq!(
            a.log.last().unwrap(),
            "ERROR: could not mark #7 as running, not starting a cycle: the site failed; it may have been sent"
        );
        assert!(t
            .writes()
            .iter()
            .any(|c| c.starts_with("store approval-record 7 --undo --at 1793008800")));
        assert!(!t.calls().iter().any(|c| c.starts_with("start ")));
    }
}

/// A start command that comes up and puts nothing on record, after which the
/// store answers `cycle-show` with `word`, or with no failure when empty.
fn start_then_store(t: &mut World, word: &str) {
    let p = t.dir.join("start-then");
    let line = if word.is_empty() {
        String::new()
    } else {
        format!("printf 'cycle-show|{word}\\n' >>\"$(dirname \"$0\")/fail-store\"\n")
    };
    tehas_core::testing::write_exe(&p, format!("#!/bin/bash\n{line}")).unwrap();
    t.w.host.start_cmd = Some(p.to_string_lossy().into_owned());
    t.w.host.start_wait = Duration::from_millis(600);
}

#[test]
fn a_start_not_taken_says_what_the_store_said_while_it_waited() {
    for (word, why) in [
        ("", "it put no new attempt on record within 0s"),
        ("busy", "the store was still busy at the end of the 0s wait"),
        (
            "unreadable",
            "the store could not say whether it started (unreadable)",
        ),
    ] {
        let mut t = world();
        start_then_store(&mut t, word);
        let a = t.apply(json!([start_of(7, "approved")]));
        assert_eq!(a.exit, Some(1), "{word}");
        assert!(
            a.log
                .contains(&format!("ERROR: the cycle for #7 did not start: {why}")),
            "{word}: {:?}",
            a.log
        );
        assert!(
            t.writes()
                .iter()
                .any(|c| c.contains(&format!("did not come up: {why}."))),
            "{word}"
        );
    }
}

#[test]
fn a_retry_records_the_question_it_answered() {
    let mut retry = start_of(7, "answer");
    retry["comment"] = json!(55);
    let mut t = world();
    let a = t.apply(json!([retry]));
    assert_eq!(a.exit, None);
    // Nothing edits the question: there is no box to take off.
    assert!(!t.writes().iter().any(|c| c.contains("PATCH")));
    let record = t
        .writes()
        .into_iter()
        .find(|c| c.starts_with("store approval-record"))
        .unwrap();
    assert!(record.contains("--how answer"));
    assert!(record.contains("--comment-id 55"));
    assert!(!record.contains("--label"));
}

#[test]
fn a_start_takes_its_park_question_off_and_spends_the_retry_behind_the_mark() {
    let mut t = world();
    fs::write(t.dir.join("park"), r#"{"question": 41}"#).unwrap();
    t.apply(json!([start_of(7, "approved")]));
    let s = steps(&t);
    let w = t.writes();
    let withdraw = w
        .iter()
        .position(|c| c == "store question-answered 7 --id 41 --withdraw")
        .unwrap();
    let mark = w
        .iter()
        .position(|c| *c == marked(7, "tehas:running", true))
        .unwrap();
    let spend = s.iter().position(|c| c == "store park-retry").unwrap();
    assert!(mark < withdraw);
    let withdraw = s.iter().position(|c| c == "store question-answered");
    assert!(withdraw.unwrap() < spend, "{s:?}");
    // A mark that fails leaves the question, and with it its answer.
    let mut t = world();
    fs::write(t.dir.join("park"), r#"{"question": 41}"#).unwrap();
    t.fail("send", MARK7);
    t.apply(json!([start_of(7, "approved")]));
    assert!(!t.writes().iter().any(|c| c.contains(" question-")));
}

#[test]
fn the_approval_names_no_link_of_a_comment_and_reads_no_comment() {
    let mut t = world();
    // The comment holds a file link and is there to be read: were the
    // approval to read comments, the read would fail the site and the
    // start would say so.
    let w = open_issues().ticket(7, |i| {
        i.note(
            1,
            "alice",
            fake_at("2026-10-26T09:00:00Z"),
            "see https://github.com/user-attachments/assets/2",
        )
    });
    reads_faulty_ops(&mut t, &w, &comment_reads());
    let r = t.apply(json!([start_of(7, "approved")]));
    assert!(
        !r.log.iter().any(|l| l.contains("could not be read")),
        "an approval read a comment: {:?}",
        r.log
    );
    let input: Value =
        serde_json::from_str(&fs::read_to_string(t.dir.join("input.json")).unwrap()).unwrap();
    assert!(input.get("comment_links").is_none(), "{input}");
}

#[test]
fn a_start_with_no_text_read_records_nothing() {
    let mut t = world();
    let mut a = start_of(7, "approved");
    a["text"] = json!(false);
    let r = t.apply(json!([a]));
    assert_eq!(
        r.log[1],
        "ERROR: could not write the approval record of #7, not starting a cycle"
    );
    assert!(!t
        .calls()
        .iter()
        .any(|c| c.starts_with("store approval-record")));
}

#[test]
fn a_refresh_marks_its_pull_request_first_and_its_approval_names_what_it_refreshes() {
    let mut t = world();
    let h = t.w.home.clone();
    fs::write(Home::new(&h).refresh_request(7), "{}").unwrap();
    let mut a = start_of(7, "refresh");
    a["how"] = json!("approval");
    a["refresh_pr"] = json!(12);
    a["refresh_url"] = json!("https://github.com/example-owner/example-product/pull/12");
    a["refresh_of"] =
        json!({"pr": 12, "head_sha": "c".repeat(40), "base_sha": "d".repeat(40), "branch": "main"});
    t.apply(json!([a.clone()]));
    let w = t.writes();
    let refreshing = tehas_ports::Write::MarkChange {
        no: tehas_ports::ChangeNo::new(12).unwrap(),
        mark: mark("tehas:refreshing"),
    };
    assert_eq!(w[0], sent(&refreshing));
    // A refresh is on record at the time the poll decided it.
    assert!(!w[1].contains("--at 1793008800"));
    assert!(!w[1].contains("--label"));
    assert!(w[1].contains(&format!(
        "--refresh-pr 12 --refresh-head {}",
        "c".repeat(40)
    )));
    assert!(!Home::new(&h).refresh_request(7).exists());
    assert!(w
        .iter()
        .map(|c| note_text(c))
        .any(|c| c.contains("Tehas refresh started on `tehas-tehas`")
            && c.contains("pull/12 conflicts with `main`")
            && c.contains("rests on @alice's approval")));
    let input: Value =
        serde_json::from_str(&fs::read_to_string(t.dir.join("input.json")).unwrap()).unwrap();
    assert_eq!(input["refresh_of"]["pr"], 12);
    assert_eq!(input["retry_context"][0]["source"], "refresh");
    assert!(input["retry_context"][0]["text"]
        .as_str()
        .unwrap()
        .starts_with("This pull request conflicts with `main`."));
    // A mark that fails records nothing and starts nothing.
    let mut t = world();
    t.fail("send", "MarkChange");
    let r = t.apply(json!([a]));
    assert_eq!(
        r.log[1],
        "ERROR: could not mark pull request #12 as refreshing, not starting a cycle: refused: an input is not valid"
    );
    assert!(!t
        .calls()
        .iter()
        .any(|c| c.starts_with("store approval-record")));
}

#[test]
fn a_refused_refresh_mark_logs_the_sites_reason() {
    let mut t = world();
    t.fail("send", "MarkChange");
    let mut a = start_of(7, "refresh");
    a["how"] = json!("approval");
    a["refresh_pr"] = json!(12);
    let r = t.apply(json!([a]));
    assert_eq!(
        r.log[1],
        "ERROR: could not mark pull request #12 as refreshing, not starting a cycle: refused: an input is not valid"
    );
}

#[test]
fn a_refresh_start_is_the_full_refresh_even_marked_easy() {
    // The easy merge is gone: a start that still says `easy`, as one queued by
    // an older poll would, is the full refresh and marks nothing.
    let mut t = world();
    let h = t.w.home.clone();
    fs::write(Home::new(&h).refresh_request(7), "{}").unwrap();
    let mut a = start_of(7, "refresh");
    a["easy"] = json!(true);
    a["refresh_pr"] = json!(12);
    a["refresh_url"] = json!("https://github.com/example-owner/example-product/pull/12");
    a["refresh_of"] =
        json!({"pr": 12, "head_sha": "c".repeat(40), "base_sha": "d".repeat(40), "branch": "main"});
    let got = t.apply(json!([a]));
    let w = t.writes();
    let record = w
        .iter()
        .find(|c| c.starts_with("store approval-record"))
        .expect("the start wrote its approval");
    assert!(!record.contains("--easy"), "{record}");
    assert!(
        !got.log.iter().any(|l| l.contains("easy merge")),
        "{:?}",
        got.log
    );
    assert!(w
        .iter()
        .any(|c| c.contains("Tehas refresh started on `tehas-tehas`")));
    assert!(!Home::new(&h).refresh_request(7).exists());
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

#[test]
fn only_a_comment_id_of_its_grammar_is_named() {
    for (id, named) in [
        (json!(55), true),
        (json!("055"), false),
        (json!("12345678901234567"), false),
        (json!("5x"), false),
    ] {
        let mut t = world();
        let mut a = start_of(7, "reply");
        a["comment"] = id.clone();
        t.apply(json!([a]));
        let record = t
            .writes()
            .into_iter()
            .find(|c| c.starts_with("store approval-record"))
            .unwrap();
        assert_eq!(record.contains("--comment-id"), named, "{id}");
    }
}

fn input_of(t: &World) -> Value {
    serde_json::from_str(&fs::read_to_string(t.dir.join("input.json")).unwrap()).unwrap()
}

/// The tick of the comments retry, at 10:00, with the park asked at 09:00.
fn comments_retry() -> Value {
    let mut a = start_of(7, "reply");
    a["since"] = json!("2026-10-26T09:00:00Z");
    a
}

#[test]
fn a_comments_retry_records_the_text_of_the_issue_and_its_pull_requests() {
    let mut t = world();
    // The bot's own changes: one whose head names the issue, one that
    // closes another issue, and one whose body closes this one. A change
    // by another author, and #31 with its comment of its own, are read but
    // must reach no record.
    let w = open_issues()
        .ticket(7, |i| {
            i.note(
                1,
                "alice",
                fake_at("2026-10-25T08:00:00Z"),
                "on the issue\r\nplease",
            )
        })
        .change(30, "feature/issue-7-x", |c| {
            c.talk(
                2,
                "alice",
                fake_at("2026-10-26T08:00:00Z"),
                "before the park",
            )
            .talk(
                3,
                "alice",
                fake_at("2026-10-26T09:30:00Z"),
                "see https://github.com/user-attachments/assets/9",
            )
            .review(6, "alice", fake_at("2026-10-26T08:30:00Z"), "the review")
            .review(7, "alice", fake_at("2026-10-26T08:31:00Z"), "")
            .note(
                9,
                "alice",
                fake_at("2026-10-26T08:40:00Z"),
                "this line",
                "src/x.rs",
                88,
            )
        })
        .change(31, "feature/issue-71", |c| {
            c.body("Closes #71").talk(
                5,
                "alice",
                fake_at("2026-10-26T09:40:00Z"),
                "not this issue's",
            )
        })
        .change(32, "other", |c| {
            c.body("Fixes #7.").talk(
                4,
                "alice",
                fake_at("2026-10-26T09:40:00Z"),
                &"x".repeat(5000),
            )
        })
        .with_account(
            "alice",
            tehas_ports::AccountKind::Person,
            tehas_ports::Standing::Write,
        );
    let w = on_record(&t, w, &["alice"]);
    reads_from(&mut t, &w);
    // The tick is the opt-in.
    t.apply(json!([comments_retry()]));
    let input = input_of(&t);
    let ctx = input["retry_context"].as_array().unwrap();
    let ids: Vec<u64> = ctx.iter().map(|c| c["id"].as_u64().unwrap()).collect();
    // The comment of #31, which closes no issue of this one, reaches no
    // record: id 5 is not among these.
    assert_eq!(ids, [1, 2, 6, 9, 3, 4]);
    assert_eq!(
        ctx[0],
        json!({"source": "issue-comment", "id": 1, "by": "alice", "at": "2026-10-25T08:00:00Z",
            "url": "https://fake.test/fake/project/n/1", "text": "on the issue\nplease"})
    );
    assert_eq!(ctx[1]["source"], "pr-comment");
    assert_eq!(ctx[1]["pr"], 30);
    assert_eq!(
        ctx[2],
        json!({"source": "review", "id": 6, "pr": 30, "by": "alice", "at": "2026-10-26T08:30:00Z",
            "url": "https://fake.test/fake/project/c/30/reviews/6", "text": "the review"})
    );
    assert_eq!(
        ctx[3],
        json!({"source": "review-comment", "id": 9, "pr": 30, "path": "src/x.rs", "line": 88, "by": "alice",
            "at": "2026-10-26T08:40:00Z", "url": "https://fake.test/fake/project/c/30/notes/9", "text": "this line"})
    );
    assert_eq!(ctx[5]["text"].as_str().unwrap().len(), 4000);
    assert_eq!(ctx[5]["pr"], 32);
    // No record names the links of comments.
    assert!(input.get("comment_links").is_none());
    // A list that cannot be read starts nothing, and the line names it.
    let comments = "ERROR: the comments on the pull request of #7 could not be read";
    let list = "ERROR: the list of the bot's pull requests for #7 could not be read: \
                the site could not be reached";
    for (op, line) in [
        (tehas_ports::fake::CodeHostOp::Changes, list),
        (tehas_ports::fake::CodeHostOp::Reviews, comments),
        (tehas_ports::fake::CodeHostOp::ReviewComments, comments),
    ] {
        let mut t = world();
        let w = open_issues().change(30, "feature/issue-7-x", |c| c.body(""));
        reads_faulty_ops(&mut t, &w, &[tehas_ports::fake::Op::CodeHost(op)]);
        let r = t.apply(json!([comments_retry()]));
        assert_eq!(r.log[1], line, "{op:?}");
    }
}

/// The bot's pull requests are asked from the creation of the issue on: one
/// nobody touched since is left out of the question, and one made before the
/// issue and touched after it is not lost.
#[test]
fn a_comments_retry_asks_the_pull_requests_touched_since_the_issue_was_made() {
    let mut t = world();
    let at = fake_at("2026-10-26T08:00:00Z");
    let start = tehas_ports::fake::World::new()
        .change(40, "old", |c| {
            c.body("Fixes #7").review(1, "alice", at, "long ago")
        })
        .change(41, "older-but-used", |c| c.body("Fixes #7"));
    start.advance(60);
    let w = start.ticket(7, |i| i.title("an issue")).with_account(
        "alice",
        tehas_ports::AccountKind::Person,
        tehas_ports::Standing::Write,
    );
    w.advance(60);
    let w = w.change(42, "feature/issue-7-x", |c| c.review(3, "alice", at, "new"));
    let touched = tehas_ports::fake::FakeSite::new(&w);
    tehas_ports::Site::code_host_writes(
        &touched,
        &tehas_ports::Actor::Ours(tehas_ports::Scope::Full),
        tehas_ports::Caller::new("test"),
    )
    .unwrap()
    .mark_change(
        tehas_ports::ChangeNo::new(41).unwrap(),
        &tehas_ports::Mark::Epic,
    )
    .unwrap();
    let site = reads_watch(&mut t, &w);
    t.apply(json!([comments_retry()]));
    let asked: Vec<u64> = site
        .asked()
        .iter()
        .filter(|c| c.op == tehas_ports::fake::Op::CodeHost(tehas_ports::fake::CodeHostOp::Reviews))
        .filter_map(|c| match c.item {
            Some(tehas_ports::Item::Change(no)) => Some(no.get()),
            _ => None,
        })
        .collect();
    assert_eq!(asked, [41, 42]);
}

/// The same of a lean cycle's pull requests, whose branch is `lean/issue-<n>`:
/// another issue's is not read for this one, and this one's is, whatever its
/// body says.
#[test]
fn a_comments_retry_reads_no_lean_pull_request_of_another_issue() {
    let mut t = world();
    let at = fake_at("2026-10-26T09:30:00Z");
    let w = open_issues()
        .change(30, "lean/issue-9", |c| {
            c.body("Fixes #9 and closes #7")
                .talk(3, "alice", at, "of nine")
        })
        .change(31, "lean/issue-7", |c| {
            c.body("No word of closing")
                .talk(4, "alice", at, "of seven")
        })
        .with_account(
            "alice",
            tehas_ports::AccountKind::Person,
            tehas_ports::Standing::Write,
        );
    let w = on_record(&t, w, &["alice"]);
    reads_from(&mut t, &w);
    t.apply(json!([comments_retry()]));
    let ctx = input_of(&t)["retry_context"].clone();
    let pulls: Vec<u64> = (ctx.as_array().unwrap().iter())
        .filter_map(|c| c["pr"].as_u64())
        .collect();
    assert_eq!(pulls, [31], "{ctx}");
}

/// What a listed person says on the pull request of another issue is of that
/// one, though its body closes this one too.
#[test]
fn a_comments_retry_reads_no_pull_request_of_another_issue() {
    let mut t = world();
    let at = fake_at("2026-10-26T09:30:00Z");
    let w = open_issues()
        .change(30, "feature/issue-9-x", |c| {
            c.body("Fixes #9 and closes #7")
                .talk(3, "alice", at, "of nine")
        })
        .change(31, "feature/issue-7-x", |c| {
            c.talk(4, "alice", at, "of seven")
        })
        .change(32, "by-hand", |c| {
            c.body("Fixes #7").talk(5, "alice", at, "of seven too")
        })
        .with_account(
            "alice",
            tehas_ports::AccountKind::Person,
            tehas_ports::Standing::Write,
        );
    let w = on_record(&t, w, &["alice"]);
    reads_from(&mut t, &w);
    t.apply(json!([comments_retry()]));
    let ctx = input_of(&t)["retry_context"].clone();
    let pulls: Vec<u64> = (ctx.as_array().unwrap().iter())
        .filter_map(|c| c["pr"].as_u64())
        .collect();
    assert_eq!(pulls, [31, 32], "{ctx}");
}

#[test]
fn a_comments_retry_names_no_link_of_its_pull_request() {
    let mut t = world();
    let w = open_issues()
        .change(30, "feature/issue-7-x", |c| {
            c.talk(
                3,
                "alice",
                fake_at("2026-10-26T09:30:00Z"),
                "see https://github.com/user-attachments/assets/9",
            )
        })
        .with_account(
            "alice",
            tehas_ports::AccountKind::Person,
            tehas_ports::Standing::Write,
        );
    let w = on_record(&t, w, &["alice"]);
    reads_from(&mut t, &w);
    t.apply(json!([comments_retry()]));
    let input = input_of(&t);
    assert!(input.get("comment_links").is_none(), "{input}");
    assert!(input["retry_context"]
        .as_array()
        .unwrap()
        .iter()
        .any(|c| c["id"] == 3 && c["source"] == "pr-comment"));
}

#[test]
fn a_comments_retry_leaves_out_what_does_not_count() {
    let mut t = world();
    t.w.host.allowed = vec!["alice".into(), "carol".into(), "tehas-bot".into()];
    let w = open_issues()
        .ticket(7, |i| {
            i.note(1, "alice", fake_at("2026-10-26T09:05:00Z"), "counts")
                .note_edited(
                    2,
                    "alice",
                    fake_at("2026-10-26T09:10:00Z"),
                    fake_at("2026-10-26T10:05:00Z"),
                    "edited after the tick",
                )
                .note(
                    3,
                    "tehas-bot",
                    fake_at("2026-10-26T09:00:00Z"),
                    "Tehas cycle stopped.",
                )
                .note(4, "mallory", fake_at("2026-10-26T09:20:00Z"), "not listed")
                .note(
                    5,
                    "carol",
                    fake_at("2026-10-26T09:30:00Z"),
                    "listed, may not write",
                )
                .note(
                    6,
                    "alice",
                    fake_at("2026-10-26T10:01:00Z"),
                    "after the tick",
                )
        })
        .change(30, "feature/issue-7-x", |c| {
            c.talk(
                7,
                "tehas-bot[bot]",
                fake_at("2026-10-26T09:00:00Z"),
                "The review found these. None of them holds the change.",
            )
            .review(
                8,
                "tehas-bot[bot]",
                fake_at("2026-10-26T09:00:00Z"),
                "the bot's",
            )
        })
        .with_account(
            "alice",
            tehas_ports::AccountKind::Person,
            tehas_ports::Standing::Write,
        )
        .with_account(
            "carol",
            tehas_ports::AccountKind::Person,
            tehas_ports::Standing::Read,
        );
    let w = on_record(&t, w, &["alice", "carol"]);
    reads_from(&mut t, &w);
    let r = t.apply(json!([comments_retry()]));
    let ctx = input_of(&t)["retry_context"].clone();
    assert_eq!(ctx.as_array().unwrap().len(), 1, "{ctx}");
    assert_eq!(ctx[0]["text"], "counts");
    // Never asked for one who does not count anyway: the site knows no
    // tehas-bot or mallory, and being asked of them would leave a word in
    // the log. Alice counts and may write, and is kept; carol is listed
    // but may not write, and is left out without a word.
    assert!(
        !r.log
            .iter()
            .any(|l| l.contains("tehas-bot") || l.contains("mallory")),
        "{:?}",
        r.log
    );
}

/// The bot's own words are left out of a retry where nothing else would keep
/// them out: it is listed, its user id is on record and it may write.
#[test]
fn a_comments_retry_leaves_out_the_words_of_a_bot_that_would_count() {
    use tehas_ports::{AccountKind, Standing};
    let mut t = world();
    t.w.host.allowed = vec!["alice".into(), "tehas-bot".into()];
    let at = fake_at("2026-10-26T09:05:00Z");
    let w = open_issues()
        .ticket(7, |i| {
            i.note(1, "alice", at, "counts")
                .note(2, "tehas-bot", at, "Tehas cycle stopped.")
        })
        .change(30, "feature/issue-7-x", |c| {
            c.talk(3, "tehas-bot", at, "The review found these.")
                .review(4, "tehas-bot", at, "a finding")
                .note(5, "tehas-bot", at, "a note", "src/x.rs", 88)
        })
        .with_account("alice", AccountKind::Person, Standing::Write)
        .with_account("tehas-bot", AccountKind::Bot, Standing::Write);
    let w = on_record(&t, w, &["alice", "tehas-bot"]);
    reads_from(&mut t, &w);
    let r = t.apply(json!([comments_retry()]));
    let ctx = input_of(&t)["retry_context"].clone();
    let texts: Vec<&str> = ctx
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["counts"], "{:?}", r.log);
}

/// A review, a note on a file and a comment of a pull request count for a
/// retry by the user id of their writer too, and the log names who is left out.
#[test]
fn a_comments_retry_takes_a_pull_request_s_words_by_their_accounts_user_ids() {
    use tehas_ports::{AccountKind, Standing};
    for (on_file, want) in [(510, vec!["talk", "review", "note"]), (990001, vec![])] {
        let mut t = world();
        let at = fake_at("2026-10-26T09:05:00Z");
        let w = open_issues()
            .change(30, "feature/issue-7-x", |c| {
                c.talk(2, "alice", at, "talk")
                    .review(6, "alice", at, "review")
                    .note(9, "alice", at, "note", "src/x.rs", 88)
            })
            .with_account("alice", AccountKind::Person, Standing::Write);
        let w = on_record(&t, w, &["alice"]);
        let ids = Home::new(t.dir.join("home")).state(tehas_core::home::State::AccountIds);
        fs::write(ids, format!("alice {on_file}\n")).unwrap();
        reads_from(&mut t, &w);
        let r = t.apply(json!([comments_retry()]));
        let ctx = input_of(&t)["retry_context"].clone();
        // With nothing to take along the input names none.
        let texts = ctx.as_array().into_iter().flatten();
        let texts: Vec<&str> = texts.map(|c| c["text"].as_str().unwrap()).collect();
        assert_eq!(texts, want, "{:?}", r.log);
        let left = "a comment of alice is left out of the retry";
        let said = r.log.iter().any(|l| l.contains(left));
        assert_eq!(said, want.is_empty(), "{:?}", r.log);
    }
}

/// Words that were edited, where the read does not name who did it, are not
/// their writer's: they are left out of a retry, and the log says so.
#[test]
fn a_comments_retry_leaves_out_words_edited_by_nobody_named() {
    let mut t = world();
    t.w.host.allowed = vec!["alice".into(), "carol".into()];
    let at = fake_at("2026-10-26T09:05:00Z");
    let w = open_issues()
        .ticket(7, |i| {
            i.note(1, "alice", at, "as written")
                .note(2, "alice", at, "changed")
                .note(4, "carol", at, "changed")
        })
        .change(30, "feature/issue-7-x", |c| c.talk(3, "alice", at, "talk"));
    let w = on_record(&t, w, &["alice", "carol"]);
    w.clock().set(fake_at("2026-10-26T09:30:00Z"));
    // By no editor, and by the plugin's word for an account that is gone.
    let gone = tehas_ports::Account::new(
        tehas_ports::Realm::CodeHost,
        tehas_ports::Login::new("ghost"),
        tehas_ports::AccountKind::Unknown,
    );
    for (id, by) in [("2", None), ("3", None), ("4", Some(gone))] {
        w.edit_comment_as(&tehas_ports::CommentId::new(id), "changed", by);
    }
    let person = tehas_ports::AccountKind::Person;
    let w = w.with_account("alice", person, tehas_ports::Standing::Write);
    reads_from(&mut t, &w);
    let r = t.apply(json!([comments_retry()]));
    let ctx = input_of(&t)["retry_context"].clone();
    assert_eq!(ctx.as_array().unwrap().len(), 1, "{ctx}");
    assert_eq!(ctx[0]["text"], "as written");
    for who in ["alice", "carol"] {
        let line = format!("a comment of {who} is left out of the retry, since it does not count: who edited it could not be read; write a new comment");
        let said = r.log.iter().filter(|l| l.contains(&line)).count();
        assert_eq!(said, 1, "{who}: {:?}", r.log);
    }
}

/// A note that a retry takes and that was edited has one line in the log, with
/// its kind, its writer and its link, and nothing of its text. One nobody
/// edited, or that the retry does not take, has none.
#[test]
fn a_comments_retry_names_each_edited_note_it_takes() {
    use tehas_ports::{AccountKind, Standing};
    let mut t = world();
    t.w.host.allowed = vec!["alice".into(), "carol".into()];
    let at = fake_at("2026-10-26T09:05:00Z");
    let later = fake_at("2026-10-26T09:30:00Z");
    let w = open_issues()
        .change(30, "feature/issue-7-x", |c| {
            c.note(8, "alice", at, "as written", "src/x.rs", 88)
                .note(9, "alice", at, "changed words", "src/x.rs", 89)
                .note_edited(later)
                .note(10, "carol", at, "hers, who may not write", "src/x.rs", 90)
                .note_edited(later)
        })
        .with_account("alice", AccountKind::Person, Standing::Write)
        .with_account("carol", AccountKind::Person, Standing::Read);
    let w = on_record(&t, w, &["alice", "carol"]);
    reads_from(&mut t, &w);
    let r = t.apply(json!([comments_retry()]));
    let ctx = input_of(&t)["retry_context"].clone();
    assert_eq!(ctx.as_array().unwrap().len(), 2, "{ctx}");
    let link = ctx[1]["url"].as_str().unwrap();
    assert!(link.starts_with("https://"), "{ctx}");
    let line = format!("WARN: #7: the retry takes a review-comment of alice whose time of edit is not that of its writing: {link}");
    let said: Vec<_> = (r.log.iter())
        .filter(|l| l.contains("time of edit"))
        .collect();
    assert_eq!(said, [&line], "{:?}", r.log);
    assert!(!r.log.iter().any(|l| l.contains("changed words")));
}

/// An app whose words a retry leaves out is healed under the name the record
/// has for it.
#[test]
fn an_app_left_out_of_a_retry_is_healed_under_its_own_name() {
    let mut t = world();
    t.w.host.allowed = vec!["alice".into(), "mill[bot]".into()];
    let mut by = tehas_ports::Account::new(
        tehas_ports::Realm::CodeHost,
        tehas_ports::Login::new("mill"),
        tehas_ports::AccountKind::Bot,
    );
    by.id = Some(tehas_ports::AccountId::new("990001"));
    let w = open_issues().blueprint(7, |b| b.comment_as(by, "its words"));
    let w = on_record(&t, w, &["alice", "mill[bot]"]);
    reads_from(&mut t, &w);
    let r = t.apply(json!([comments_retry()]));
    let command = "`tehas update --accept-id mill[bot]`";
    assert!(r.log.iter().any(|l| l.contains(command)), "{:?}", r.log);
}

/// A retry's comments count by the user id of the writer, and an edit by that
/// of the editor; the log names each login left out for its id.
#[test]
fn a_comments_retry_takes_comments_by_their_accounts_user_ids() {
    use tehas_ports::{Account, AccountId, AccountKind, Login, Realm};
    let as_id = |id: Option<&str>| {
        let mut a = Account::new(Realm::CodeHost, Login::new("alice"), AccountKind::Person);
        a.id = id.map(AccountId::new);
        a
    };
    let mut t = world();
    let at = fake_at("2026-10-26T09:05:00Z");
    let w = open_issues().ticket(7, |i| {
        (1..=6).fold(i, |i, k| i.note(k, "alice", at, &format!("text {k}")))
    });
    let w = on_record(&t, w, &["alice"]);
    w.clock().set(fake_at("2026-10-26T09:30:00Z"));
    for (k, id) in [(2, Some("990001")), (3, None), (4, Some("510"))] {
        let of = tehas_ports::CommentId::new(k.to_string());
        w.edit_comment_as(&of, &format!("text {k}"), as_id(id));
    }
    for (body, id) in [("another writer", Some("990001")), ("no id", None)] {
        let by = as_id(id);
        let _ = w.clone().blueprint(7, |b| b.comment_as(by, body));
    }
    let w = w.with_account("alice", AccountKind::Person, tehas_ports::Standing::Write);
    reads_from(&mut t, &w);
    let r = t.apply(json!([comments_retry()]));
    let ctx = input_of(&t)["retry_context"].clone();
    let texts: Vec<&str> = (ctx.as_array().unwrap().iter())
        .map(|c| c["text"].as_str().unwrap())
        .collect();
    assert_eq!(
        texts,
        ["text 1", "text 4", "text 5", "text 6"],
        "{:?}",
        r.log
    );
    let said = |w: &str| {
        let line = "a comment of alice is left out of the retry, since it does not count: ";
        let line = format!("WARN: #7: {line}{w}");
        r.log.iter().filter(|l| l.starts_with(&line)).count()
    };
    assert_eq!(said("it has another user id"), 1, "{:?}", r.log);
    assert_eq!(said("it came without a user id"), 1, "{:?}", r.log);
}

#[test]
fn a_permission_that_cannot_be_read_leaves_that_author_out_and_says_so() {
    let mut t = world();
    t.w.host.allowed = vec!["alice".into(), "carol".into()];
    // The site has no answer for carol: her permission cannot be read, as
    // it could not when the call of gh failed.
    let w = open_issues()
        .ticket(7, |i| {
            i.note(1, "alice", fake_at("2026-10-26T09:05:00Z"), "counts")
                .note(
                    2,
                    "carol",
                    fake_at("2026-10-26T09:06:00Z"),
                    "unread permission",
                )
        })
        .with_account(
            "alice",
            tehas_ports::AccountKind::Person,
            tehas_ports::Standing::Write,
        );
    let w = on_record(&t, w, &["alice", "carol"]);
    reads_from(&mut t, &w);
    let r = t.apply(json!([comments_retry()]));
    assert_eq!(r.exit, None);
    let ctx = input_of(&t)["retry_context"].clone();
    assert_eq!(ctx.as_array().unwrap().len(), 1);
    assert_eq!(ctx[0]["by"], "alice");
    assert!(
        r.log.iter().any(|l| l
            == "WARN: #7: the permission of carol on example-owner/example-product could not be read, so its comments are left out of the retry"),
        "{:?}",
        r.log
    );
    assert!(
        t.calls().iter().any(|c| noted(c, Some(7))
            && note_text(c).ends_with("The comments of `carol` are left out: their permission on the repository could not be read.")),
        "{:?}",
        t.calls()
    );
}

#[test]
fn a_comments_retry_over_the_record_bound_keeps_the_newest() {
    let mut t = world();
    let many = (1..=200).fold(tehas_ports::fake::TicketSpec::default(), |s, i| {
        s.note(
            i,
            "alice",
            fake_at(&format!("2026-10-26T09:{:02}:{:02}Z", i / 60, i % 60)),
            &"y".repeat(4000),
        )
    });
    let w = open_issues().ticket(7, |_| many).with_account(
        "alice",
        tehas_ports::AccountKind::Person,
        tehas_ports::Standing::Write,
    );
    let w = on_record(&t, w, &["alice"]);
    reads_from(&mut t, &w);
    let r = t.apply(json!([comments_retry()]));
    let ctx = input_of(&t)["retry_context"].as_array().unwrap().clone();
    assert_eq!(ctx.len(), 131);
    assert_eq!(ctx[0]["id"], 70);
    assert_eq!(ctx[130]["id"], 200);
    assert!(
        r.log
            .iter()
            .any(|l| l.starts_with("WARN: #7: 69 older comments are left out")),
        "{:?}",
        r.log
    );
}

/// The tick of `Retry with the issue text only`: the start names no comment
/// of the issue or of its pull request, so it asks for neither and its record holds neither. Were the guard dropped, this start
/// would read both, and these are the two calls that say it did.
fn alone_world() -> tehas_ports::fake::World {
    open_issues()
        .ticket(7, |i| {
            i.note(
                1,
                "alice",
                fake_at("2026-10-26T09:00:00Z"),
                "see https://github.com/user-attachments/assets/2",
            )
        })
        .change(30, "feature/issue-7-x", |c| {
            c.talk(
                2,
                "alice",
                fake_at("2026-10-26T09:10:00Z"),
                "on the pull request",
            )
        })
        .with_account(
            "alice",
            tehas_ports::AccountKind::Person,
            tehas_ports::Standing::Write,
        )
}

#[test]
fn a_start_of_the_issue_alone_reads_no_comment_of_the_issue_or_its_pull_request() {
    let mut t = world();
    // Both reads would answer if they were asked for: the issue's comment
    // links one file, the pull request's would go into retry_context.
    // Here they fail the site, so a read the guard forbids says so.
    reads_faulty_ops(&mut t, &alone_world(), &comment_reads());
    let mut a = start_of(7, "reply");
    a["issue_alone"] = json!(true);
    a["since"] = json!("2026-10-26T09:00:00Z");
    let r = t.apply(json!([a]));
    assert_eq!(r.exit, None);
    assert!(
        !r.log.iter().any(|l| l.contains("could not be read")),
        "an alone start read a comment: {:?}",
        r.log
    );
    let input: Value =
        serde_json::from_str(&fs::read_to_string(t.dir.join("input.json")).unwrap()).unwrap();
    assert_eq!(
        input,
        json!({"links": ["https://github.com/user-attachments/assets/1"]})
    );
    // A tick of the comments retry under the same host reads both, so the
    // case above really is the guard and not a world that reads nothing.
    let mut t = world();
    let w = on_record(&t, alone_world(), &["alice"]);
    reads_from(&mut t, &w);
    let mut a = start_of(7, "reply");
    a["since"] = json!("2026-10-26T09:00:00Z");
    t.apply(json!([a]));
    let input: Value =
        serde_json::from_str(&fs::read_to_string(t.dir.join("input.json")).unwrap()).unwrap();
    let ctx = input["retry_context"].as_array().unwrap();
    let ids: Vec<u64> = ctx.iter().map(|c| c["id"].as_u64().unwrap()).collect();
    // Both reads came through: the issue's own comment and the comment of
    // the pull request, read through the change list of the code host.
    assert_eq!(ids, [1, 2]);
    assert_eq!(ctx[0]["source"], "issue-comment");
    assert_eq!(ctx[1]["source"], "pr-comment");
    assert_eq!(ctx[1]["pr"], 30);
}

/// The flag is a bool or nothing: a value that is neither is said in the log
/// and read as the comments retry it is not silently made to look like.
#[test]
fn a_start_whose_issue_alone_is_not_a_bool_is_said_and_reads_its_comments() {
    for v in [json!("true"), json!(1), json!("yes")] {
        let mut t = world();
        let w = on_record(&t, alone_world(), &["alice"]);
        reads_from(&mut t, &w);
        let mut a = start_of(7, "reply");
        a["issue_alone"] = v.clone();
        a["since"] = json!("2026-10-26T09:00:00Z");
        let r = t.apply(json!([a]));
        assert_eq!(r.exit, None);
        assert!(
            r.log
                .iter()
                .any(|l| l.starts_with("WARN: #7: its start names issue_alone ")),
            "nothing was said of {v}: {:?}",
            r.log
        );
        // The read it is not made to look like was really made: the
        // issue's comment stands in the record.
        let ctx = input_of(&t)["retry_context"].clone();
        assert!(
            ctx.as_array().unwrap().iter().any(|c| c["id"] == 1),
            "of {v}: {ctx}"
        );
    }
}

#[test]
fn a_unit_that_did_not_start_is_stopped_when_its_approval_stays() {
    let mut t = world();
    // The wait for the start's record is the thing under test, not its length.
    t.w.host.start_wait = Duration::from_millis(200);
    t.fail("start", "7");
    t.fail("store", "--undo|conflict");
    let a = t.apply(json!([start_of(7, "approved")]));
    assert!(a.log.contains(
        &"WARN: could not take the approval of #7 off the record (conflict)".to_string()
    ));
    assert!(a.log.contains(
        &"WARN: could not stop tehas-cycle@7.service: a late start may still use its approval"
            .to_string()
    ));
    let mut t = world();
    t.w.host.start_wait = Duration::from_millis(200);
    t.fail("store", "--undo|conflict");
    let start_ok = t.dir.join("start-ok");
    tehas_core::testing::write_exe(&start_ok, "#!/bin/sh\nexit 0\n").unwrap();
    t.w.host.start_cmd = Some(start_ok.to_string_lossy().into_owned());
    t.w.host.stop_cmd = Some(t.dir.join("status").to_string_lossy().into_owned());
    let a = t.apply(json!([start_of(8, "approved")]));
    assert!(!a.log.iter().any(|l| l.starts_with("WARN: could not stop")));
}

#[test]
fn a_store_unusable_after_a_mark_ends_the_starts_with_1() {
    let mut t = world();
    t.fail("store", "approval-record 8|absent");
    let a = t.apply(json!([
        start_of(7, "approved"),
        start_of(8, "approved"),
        start_of(9, "approved")
    ]));
    assert_eq!(a.exit, Some(1));
    assert!(a
        .log
        .last()
        .unwrap()
        .starts_with("ERROR: the state store cannot be used, not starting a cycle for #8"));
    assert!(!t.calls().iter().any(|c| c.contains("approval-record 9")));
    assert_eq!(a.printed, vec!["the status line"]);
}

#[test]
fn a_start_tells_the_analytics_when_it_was_ready_and_that_it_started() {
    let mut t = world();
    t.w.host.analytics = Some(t.dir.join("analytics").to_string_lossy().into_owned());
    t.apply(json!([start_of(7, "approved")]));
    assert_eq!(
        fs::read_to_string(t.dir.join("events")).unwrap(),
        "event 7 ready --at 1793008800\nevent 7 started\n"
    );
    let mut t = world();
    t.w.host.analytics = Some(t.dir.join("analytics").to_string_lossy().into_owned());
    t.fail("analytics", "ready");
    let a = t.apply(json!([start_of(7, "approved")]));
    assert!(a.log.contains(&"WARN analytics event: exit 1".to_string()));
}

#[test]
fn a_lock_held_without_a_start_on_record_is_taken_as_started() {
    let mut t = world();
    t.w.host.start_wait = Duration::from_millis(600);
    // The start stub makes no record: a unit that holds its lock and has not
    // said so.
    t.w.host.start_cmd = Some(t.dir.join("status").to_string_lossy().into_owned());
    let cycles = Home::new(&t.w.home).cycles_dir();
    fs::create_dir_all(&cycles).unwrap();
    let lock = fs::File::create(cycles.join("7.lock")).unwrap();
    // The unit takes its lock once it is asked for, not before.
    let log = t.dir.join("calls.log");
    let unit = std::thread::spawn(move || {
        while !fs::read_to_string(&log).is_ok_and(|c| c.contains("\nstatus ")) {
            std::thread::sleep(Duration::from_millis(5));
        }
        lock.lock().unwrap();
        lock
    });
    let a = t.apply(json!([start_of(7, "approved")]));
    let _held = unit.join().unwrap();
    assert_eq!(a.exit, None);
    assert!(a.log.contains(
        &"WARN: the cycle for #7 holds its lock but did not say so in 0s; taking it as started"
            .to_string()
    ));
}

fn quiet_of(n: u64) -> Value {
    json!({"quiet": n, "said_for": 1793000000, "stop": true,
        "log": format!("WARN: predicted line for #{n}")})
}

#[test]
fn a_quiet_cycle_is_noted_then_stopped_as_the_answer_says() {
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    let a = t.apply(json!([quiet_of(7)]));
    let line = "WARN: the cycle for #7 holds its lock but has not been heard from since 2026-10-26T07:33:20Z, more than 1200s: stopping tehas-cycle@7.service";
    assert_eq!(a.log, vec![line]);
    assert_eq!(
        t.writes(),
        vec![
            "store cycle-note 7 --kind quiet --said-for 1793000000",
            "store cycle-stop-asked 7",
            "start 7",
        ]
    );
    assert_eq!(
        fs::read_to_string(Home::new(&t.w.home).cycle_note(7, "done")).unwrap(),
        "quiet\n"
    );
}

#[test]
fn a_quiet_stop_that_cannot_write_its_reason_still_stops_the_unit() {
    let mut t = world();
    // The directory of the cycle's files, but no write for it: a new file
    // there cannot be made. The stop is asked all the same, and said.
    let cycles = Home::new(&t.w.home).cycles_dir();
    fs::create_dir_all(&cycles).unwrap();
    fs::set_permissions(&cycles, fs::Permissions::from_mode(0o500)).unwrap();
    let a = t.apply(json!([quiet_of(7)]));
    fs::set_permissions(&cycles, fs::Permissions::from_mode(0o700)).unwrap(); // a directory
    let said: Vec<&str> = a.log.iter().map(String::as_str).collect();
    assert!(
        said.contains(&"WARN: could not write the reason for #7"),
        "{said:?}"
    );
    assert!(t.calls().contains(&"start 7".to_string()));
}

#[test]
fn a_quiet_cycle_whose_record_says_wait_is_left_and_one_asked_six_times_is_a_persons() {
    let mut t = world();
    let at = now_secs();
    fs::write(
        t.dir.join("note"),
        format!(r#"{{"api":1,"verb":"cycle-note","ok":true,"times":2,"stop_asked_at":{at}}}"#),
    )
    .unwrap();
    let a = t.apply(json!([quiet_of(7)]));
    assert!(a.log.is_empty());
    assert_eq!(t.writes().len(), 1);
    let mut t = world();
    fs::write(
        t.dir.join("note"),
        r#"{"api":1,"verb":"cycle-note","ok":true,"times":6,"stop_asked_at":1}"#,
    )
    .unwrap();
    let a = t.apply(json!([quiet_of(7)]));
    assert!(a.log[0].ends_with("the poll asked 6 times to stop tehas-cycle@7.service and asks no more: it needs a person, who can stop it with systemctl --user stop tehas-cycle@7.service"));
    assert_eq!(t.writes()[1], "store cycle-stop-asked 7");
    assert!(!t.calls().iter().any(|c| c.starts_with("start ")));
}

#[test]
fn a_quiet_cycle_is_judged_on_the_polls_clock_not_a_later_read() {
    // Asked twice, last at the poll's own instant: by the poll's clock the
    // wait has not passed, though by the wall clock it long has.
    let mut t = world();
    fs::write(
        t.dir.join("note"),
        r#"{"api":1,"verb":"cycle-note","ok":true,"times":2,"stop_asked_at":1793404795}"#,
    )
    .unwrap();
    let mut a = quiet_of(7);
    a["now"] = json!(1793404795);
    let out = t.apply(json!([a]));
    assert!(out.log.is_empty(), "{:?}", out.log);
    assert_eq!(t.writes().len(), 1);
    assert!(!t.calls().iter().any(|c| c.starts_with("start ")));
}

#[test]
fn a_quiet_cycle_the_store_cannot_note() {
    let mut t = world();
    t.fail("store", "cycle-note|nocycle");
    let a = t.apply(json!([quiet_of(7)]));
    assert!(a.log[0].ends_with("and the state store has no open record of it, so the poll does not stop it: if it stays, a person can, with tehas stop 7 or systemctl --user stop tehas-cycle@7.service"));
    // A store that cannot be used ends the poll there.
    let mut t = world();
    t.fail("store", "cycle-note|absent");
    let a = t.apply(json!([quiet_of(7), {"branch_note": "x"}]));
    assert_eq!(a.exit, Some(78));
    assert!(a.log[0].starts_with("ERROR: the state store cannot be used: store: absent"));
    assert!(!Home::new(&t.w.home).state(State::BranchCheck).exists());
}

#[test]
fn a_finished_cycle_is_told_why_and_stopped() {
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    let a = t.apply(json!([{"stop_done": 7, "why": "merged",
        "reason": {"kind": "merged", "url": "https://github.com/acme/widget/pull/70"}}]));
    assert!(a.log.is_empty());
    assert_eq!(
        fs::read_to_string(Home::new(&t.w.home).cycle_note(7, "done")).unwrap(),
        "merged\n"
    );
    assert!(t.calls().contains(&"start 7".to_string()));
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    t.fail("start", "7");
    let a = t.apply(json!([{"stop_done": 7, "why": "closed",
        "reason": {"kind": "closed", "issue": 7}}]));
    assert_eq!(a.log, vec!["WARN: could not stop tehas-cycle@7.service"]);
}

/// What #5 left, swept as its issue is closed: the issue is read again
/// first, and one that reads open now keeps all of it. One that reads
/// closed loses it; a sweep with no reason is refused.
#[test]
fn a_sweep_whose_issue_reads_open_at_apply_removes_nothing() {
    let leave = |t: &World| {
        fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
        fs::create_dir_all(Home::new(&t.w.home).live_dir()).unwrap();
        fs::write(Home::new(&t.w.home).live_console(5), "x").unwrap();
    };
    let sweep = json!({"sweep": 5, "log": "removed what #5 left on this host: its issue is closed",
        "reason": {"kind": "closed", "issue": 5}});
    let mut t = world();
    leave(&t);
    reads_from(&mut t, &open_issues());
    let a = t.apply(json!([sweep.clone()]));
    assert_eq!(
        a.log,
        vec!["skip #5: its issue reads open now, so nothing of it was removed"]
    );
    assert!(Home::new(&t.w.home).live_console(5).exists());
    let mut t = world();
    leave(&t);
    reads_faulty(&mut t, tehas_ports::fake::TicketsOp::Several);
    let a = t.apply(json!([sweep.clone()]));
    assert_eq!(a.log, vec!["WARN: the state of #5 could not be read before its sweep, so nothing of it was removed; the next poll tries again"]);
    assert!(Home::new(&t.w.home).live_console(5).exists());
    let mut t = world();
    leave(&t);
    reads_issue(&mut t, 5, |i| i.closed(tehas_ports::CloseReason::Done));
    let a = t.apply(json!([sweep]));
    assert_eq!(
        a.log,
        vec!["removed what #5 left on this host: its issue is closed"]
    );
    assert!(!Home::new(&t.w.home).live_console(5).exists());
    let mut t = world();
    leave(&t);
    let a = t.apply(json!([{"sweep": 5, "log": "removed"}]));
    assert_eq!(
        a.log,
        vec![
            "ERROR: the sweep of #5 carries no reason this poll read, so nothing of it is removed"
        ]
    );
    assert_eq!(a.exit, Some(1));
    assert!(Home::new(&t.w.home).live_console(5).exists());
}

/// The session of #7, closed as its issue reads closed: the issue is read
/// again first. No answer keeps the session and its keep folder, and so
/// does an issue that reads open now. One that reads closed is closed; a
/// close with no reason is refused and ends the poll.
#[test]
fn a_plan_close_whose_issue_cannot_be_read_keeps_the_keep_folder() {
    let close = json!({"plan_close": 7, "reason": {"kind": "closed", "issue": 7}});
    let keep = |t: &World| {
        let k = t.dir.join("works/tehas-work-plan-7.keep");
        fs::create_dir_all(&k).unwrap();
        k
    };
    let mut t = world();
    let k = keep(&t);
    reads_faulty(&mut t, tehas_ports::fake::TicketsOp::Several);
    let a = t.apply(json!([close.clone()]));
    assert_eq!(a.log, vec!["WARN: the state of #7 could not be read, so its planning session stays open; the next poll tries again"]);
    assert!(k.exists());
    assert!(!t.writes().iter().any(|c| c.contains("plan-end 7")));
    let mut t = world();
    let k = keep(&t);
    reads_from(&mut t, &open_issues());
    let a = t.apply(json!([close.clone()]));
    assert_eq!(
        a.log,
        vec!["skip #7: its issue reads open now, so its planning session stays open"]
    );
    assert!(k.exists());
    let mut t = world();
    let k = keep(&t);
    reads_issue(&mut t, 7, |i| i.closed(tehas_ports::CloseReason::Done));
    t.apply(json!([close]));
    assert!(t.writes().contains(&"store plan-end 7 --close".to_string()));
    assert!(!k.exists());
    let mut t = world();
    let k = keep(&t);
    let a = t.apply(json!([{"plan_close": 7}]));
    assert_eq!(
        a.log,
        vec!["ERROR: the close of the planning session of #7 carries no reason this poll read, so it stays open"]
    );
    assert_eq!(a.exit, Some(1));
    assert!(k.exists());
}

/// A stop with no reason this poll read for it, or one whose read was of
/// another issue, is refused: nothing is stopped, and the poll ends.
#[test]
fn a_stop_with_no_reason_is_refused_and_ends_the_poll() {
    for a in [
        json!({"stop_done": 7, "why": "closed"}),
        json!({"stop_done": 7, "why": "closed", "reason": {"kind": "closed", "issue": 8}}),
        json!({"stop_done": 7, "why": "closed", "reason": {"kind": "missing"}}),
    ] {
        let mut t = world();
        fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
        let got = t.apply(json!([a, {"branch_note": "x"}]));
        assert_eq!(
            got.log,
            vec!["ERROR: the stop of #7 carries no reason this poll read, so nothing is stopped"],
            "{a}"
        );
        assert_eq!(got.exit, Some(1));
        assert!(!Home::new(&t.w.home).cycle_note(7, "done").exists());
        assert!(
            !t.calls().contains(&"start 7".to_string()),
            "nothing stopped"
        );
        assert!(!Home::new(&t.w.home).state(State::BranchCheck).exists());
    }
}

/// Every tree has stood for eight days, by the count and by its time.
fn stood(t: &World) {
    let works = t.dir.join("works");
    let then = std::time::SystemTime::now() - Duration::from_secs(8 * 86_400);
    for e in fs::read_dir(&works).unwrap().flatten() {
        let folder = fs::File::open(e.path()).unwrap();
        folder.set_modified(then).unwrap();
    }
    tehas_core::tree_ages::stood_for(&t.w.home, &works, 8 * 86_400);
}

/// The workspace that the poll read as old is not that one any more: a cycle by hand
/// ran on the issue since. It stays, and what is older goes.
#[test]
fn a_sweep_leaves_a_workspace_that_was_made_since_the_poll_looked() {
    let mut t = world();
    let works = t.dir.join("works");
    let aside = works.join("tehas-work-5.before-retry.5");
    for dir in ["tehas-work-5", "tehas-work-5.before-retry.5"] {
        fs::create_dir_all(works.join(dir)).unwrap();
    }
    fs::write(works.join(".tehas-workspaces"), "").unwrap();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    stood(&t);
    fs::write(works.join("tehas-work-5/new"), "work").unwrap();
    t.apply(
        json!([{"sweep": 5, "log": "removed", "reason": {"kind": "aged", "issue": 5, "days": 7}}]),
    );
    assert!(works.join("tehas-work-5/new").exists());
    assert!(!aside.exists());
}

#[test]
fn a_sweep_removes_an_issues_names_under_its_lock_and_no_other_issues() {
    let mut t = world();
    let works = t.dir.join("works");
    fs::create_dir_all(works.join("tehas-work-5/src")).unwrap();
    fs::create_dir_all(works.join("tehas-work-51")).unwrap();
    fs::write(works.join(".tehas-workspaces"), "").unwrap();
    fs::write(works.join("tehas-work-5.state"), "x").unwrap();
    let runs = t.dir.join("user/.pi/agent/ensemble-runs");
    fs::create_dir_all(runs.join("issue-5")).unwrap();
    fs::create_dir_all(Home::new(&t.w.home).live_dir()).unwrap();
    fs::write(Home::new(&t.w.home).live_console(5), "x").unwrap();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    stood(&t);
    let a = t.apply(json!([{"sweep": 5, "log": "removed what #5 left on this host: no cycle has run on it for 7 days", "reason": {"kind": "aged", "issue": 5, "days": 7}}]));
    assert_eq!(
        a.log,
        vec!["removed what #5 left on this host: no cycle has run on it for 7 days"]
    );
    assert!(!works.join("tehas-work-5").exists());
    assert!(!works.join("tehas-work-5.state").exists());
    assert!(!runs.join("issue-5").exists());
    assert!(!Home::new(&t.w.home).live_console(5).exists());
    assert!(works.join("tehas-work-51").exists());
}

/// What a killed finish left goes with its issue's workspace; one in use stays.
#[test]
fn a_sweep_takes_the_folder_of_a_killed_finish_of_its_issue() {
    use tehas_core::finish_folder::{name, LOCK};
    let mut t = world();
    let works = t.dir.join("works");
    fs::create_dir_all(works.join("tehas-work-5")).unwrap();
    fs::write(works.join(".tehas-workspaces"), "").unwrap();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    let ended = || {
        let mut gone = std::process::Command::new("true").spawn().unwrap();
        gone.wait().unwrap();
        gone.id()
    };
    let folder = |issue: u64, pid: u32| {
        let dir = works.join(name(&format!("tehas-work-{issue}"), pid));
        fs::create_dir_all(dir.join("repo")).unwrap();
        tehas_core::testing::deeper_than_open_files(&dir);
        fs::write(dir.join(LOCK), "").unwrap();
        dir
    };
    let first = ended();
    let (killed, used, other) = (folder(5, first), folder(5, 4_194_999), folder(51, first));
    let lock = fs::File::open(used.join(LOCK)).unwrap();
    lock.lock().unwrap();
    stood(&t);
    let a = t.apply(json!([{"sweep": 5, "log": "removed what #5 left", "reason": {"kind": "aged", "issue": 5, "days": 7}}]));
    assert_eq!(a.log, vec!["removed what #5 left"]);
    assert!(!works.join("tehas-work-5").exists() && !killed.exists());
    let container = tehas_core::finish_folder::container(5, first);
    let asked: Vec<String> = t.calls();
    let asked = asked.iter().filter(|c| c.contains(" rm "));
    let want = format!("{} rm -f {container}", tehas_core::testing::DOCKER_BIN);
    assert_eq!(asked.collect::<Vec<_>>(), [&want]);
    assert!(used.exists() && other.exists());
    // What stays is as deep, and goes with the case's own folder.
    tehas_core::finish_folder::flatten(&works);
}

/// A free lock says that the cycle is gone, not that its container is: it may be at
/// work in the workspace, so all of it waits for a poll to which docker says so.
#[test]
fn a_sweep_removes_nothing_until_docker_says_that_the_containers_are_gone() {
    use tehas_core::finish_folder::{container, name, LOCK};
    let pid = 4_194_999;
    let sweep = json!([{"sweep": 5, "log": "removed what #5 left", "reason": {"kind": "aged", "issue": 5, "days": 7}}]);
    let finish = container(5, pid);
    for (listed, why) in [
        (None, "docker did not say whether its container is gone"),
        (
            Some("tehas-work-5"),
            "its container tehas-work-5 is still there",
        ),
        (
            Some(&finish),
            &format!("its container {finish} is still there"),
        ),
    ] {
        let mut t = world();
        let works = t.dir.join("works");
        fs::create_dir_all(works.join("tehas-work-5/src")).unwrap();
        fs::write(works.join(".tehas-workspaces"), "").unwrap();
        fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
        // The folder of a killed finish names its container.
        let killed = works.join(name("tehas-work-5", pid));
        fs::create_dir_all(killed.join("repo")).unwrap();
        fs::write(killed.join(LOCK), "").unwrap();
        stood(&t);
        match listed {
            Some(name) => fs::write(t.dir.join("containers"), format!("{name}\n")).unwrap(),
            None => t.fail(tehas_core::testing::DOCKER_BIN, "ps"),
        }
        let said = format!("WARN: {why}, so nothing of #5 was removed; the next poll tries again");
        assert_eq!(t.apply(sweep.clone()).log, [said]);
        assert!(works.join("tehas-work-5/src").exists() && killed.join("repo").exists());
        // Those of other issues keep nothing.
        let _ = fs::remove_file(t.dir.join("fail-docker"));
        fs::write(
            t.dir.join("containers"),
            "tehas-work-51\ntehas-finish-51-7\n",
        )
        .unwrap();
        assert_eq!(t.apply(sweep.clone()).log, ["removed what #5 left"]);
        assert!(!works.join("tehas-work-5").exists() && !killed.exists());
    }
}

#[test]
fn a_sweep_that_cannot_remove_a_name_says_so_and_not_that_the_issue_is_gone() {
    let mut t = world();
    let works = t.dir.join("works");
    fs::create_dir_all(works.join("tehas-work-5")).unwrap();
    fs::write(works.join(".tehas-workspaces"), "").unwrap();
    let live = Home::new(&t.w.home).live_dir();
    fs::create_dir_all(&live).unwrap();
    fs::write(live.join("console-5.txt"), "x").unwrap();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    fs::set_permissions(&live, fs::Permissions::from_mode(0o555)).unwrap();
    // Root is not kept out of a directory by its mode.
    if fs::write(live.join("probe"), "").is_ok() {
        fs::remove_file(live.join("probe")).unwrap();
        fs::set_permissions(&live, fs::Permissions::from_mode(0o755)).unwrap(); // a directory
        return;
    }
    stood(&t);
    let a = t.apply(json!([{"sweep": 5, "log": "removed what #5 left on this host", "reason": {"kind": "aged", "issue": 5, "days": 7}}]));
    fs::set_permissions(&live, fs::Permissions::from_mode(0o755)).unwrap(); // a directory
    assert_eq!(
        a.log,
        vec!["WARN: could not remove live/console-5.txt of #5"]
    );
    assert!(!works.join("tehas-work-5").exists());
    assert!(live.join("console-5.txt").exists());
}

#[test]
fn a_sweep_that_cannot_look_at_a_name_says_so_and_not_that_the_issue_is_gone() {
    let mut t = world();
    let works = t.dir.join("works");
    fs::create_dir_all(works.join("tehas-work-5")).unwrap();
    fs::write(works.join(".tehas-workspaces"), "").unwrap();
    let live = Home::new(&t.w.home).live_dir();
    fs::create_dir_all(&live).unwrap();
    fs::write(live.join("console-5.txt"), "x").unwrap();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    fs::set_permissions(&live, fs::Permissions::from_mode(0o000)).unwrap();
    // Root is not kept out of a directory by its mode.
    if fs::symlink_metadata(live.join("console-5.txt")).is_ok() {
        fs::set_permissions(&live, fs::Permissions::from_mode(0o755)).unwrap(); // a directory
        return;
    }
    stood(&t);
    let a = t.apply(json!([{"sweep": 5, "log": "removed what #5 left on this host", "reason": {"kind": "aged", "issue": 5, "days": 7}}]));
    fs::set_permissions(&live, fs::Permissions::from_mode(0o755)).unwrap(); // a directory
    assert_eq!(a.log.len(), 1, "{:?}", a.log);
    assert!(
        a.log[0].starts_with("WARN: could not look at live/console-5.txt of #5 ("),
        "{:?}",
        a.log
    );
    assert!(!works.join("tehas-work-5").exists());
    assert!(live.join("console-5.txt").exists());
}

#[test]
fn a_sweep_whose_lock_a_cycle_holds_touches_nothing() {
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    fs::create_dir_all(Home::new(&t.w.home).live_dir()).unwrap();
    fs::write(Home::new(&t.w.home).live_console(5), "x").unwrap();
    let lock = fs::File::create(Home::new(&t.w.home).cycle_note(5, "lock")).unwrap();
    lock.lock().unwrap();
    let a = t.apply(
        json!([{"sweep": 5, "log": "removed", "reason": {"kind": "aged", "issue": 5, "days": 7}}]),
    );
    assert_eq!(
        a.log,
        vec!["WARN: could not take the lock of #5, so nothing of it was removed"]
    );
    assert!(Home::new(&t.w.home).live_console(5).exists());
}

#[test]
fn a_quiet_cycle_asked_again_and_one_that_was_said_for_only() {
    let mut t = world();
    fs::write(
        t.dir.join("note"),
        r#"{"api":1,"verb":"cycle-note","ok":true,"times":2,"stop_asked_at":1}"#,
    )
    .unwrap();
    let a = t.apply(json!([quiet_of(7)]));
    assert!(a.log[0].ends_with(": the poll asks tehas-cycle@7.service to stop again"));
    assert!(t.calls().contains(&"start 7".to_string()));
    // Past the six asks, by more: the line is said only, not counted again.
    let mut t = world();
    fs::write(
        t.dir.join("note"),
        r#"{"api":1,"verb":"cycle-note","ok":true,"times":7,"stop_asked_at":1}"#,
    )
    .unwrap();
    t.apply(json!([quiet_of(7)]));
    assert!(t
        .writes()
        .contains(&"store cycle-stop-asked 7 --said-only".to_string()));
}

#[test]
fn a_quiet_stop_that_fails_is_said_with_its_exit() {
    let mut t = world();
    t.fail("start", "7");
    let a = t.apply(json!([quiet_of(7)]));
    assert_eq!(
        a.log.last().unwrap(),
        "WARN: could not stop tehas-cycle@7.service (exit 1): it holds its slot, and the poll asks again"
    );
}

#[test]
fn a_finished_cycle_that_keeps_its_lock_is_said() {
    let mut t = world();
    // The wait for the lock is the thing under test, not its length.
    t.w.host.lock_poll = Duration::from_millis(200);
    let cycles = Home::new(&t.w.home).cycles_dir();
    fs::create_dir_all(&cycles).unwrap();
    let lock = fs::File::create(cycles.join("7.lock")).unwrap();
    lock.lock().unwrap();
    let a = t.apply(json!([{"stop_done": 7, "why": "merged",
        "reason": {"kind": "merged", "url": "https://github.com/acme/widget/pull/70"}}]));
    assert_eq!(
        a.log,
        vec!["WARN: the cycle for #7 still holds its lock after its stop"]
    );
}

#[test]
fn a_sweep_removes_a_link_and_never_what_it_points_at() {
    let mut t = world();
    let keep = t.dir.join("keep");
    fs::create_dir_all(keep.join("inside")).unwrap();
    let runs = t.dir.join("user/.pi/agent/ensemble-runs");
    fs::create_dir_all(&runs).unwrap();
    std::os::unix::fs::symlink(&keep, runs.join("issue-5")).unwrap();
    std::os::unix::fs::symlink(t.dir.join("nowhere"), runs.join("plan-5")).unwrap();
    fs::create_dir_all(Home::new(&t.w.home).cycles_dir()).unwrap();
    let a = t.apply(json!([{"sweep": 5, "log": "removed what #5 left", "reason": {"kind": "aged", "issue": 5, "days": 7}}]));
    assert_eq!(a.log, vec!["removed what #5 left"]);
    assert!(fs::symlink_metadata(runs.join("issue-5")).is_err());
    assert!(fs::symlink_metadata(runs.join("plan-5")).is_err());
    assert!(keep.join("inside").is_dir());
}

use super::plan::{plan_view, q_render};
use tehas_core::question::{q_clean, ASK_PLAN, ONLY_ALLOWED};

#[test]
fn an_agents_words_are_masked_before_they_are_posted() {
    // The addresses are built here, not written out: this file is linted.
    let (v4, v6, name) = (
        format!("10.{}.0.12", 0),
        format!("{}12:3456:789a::1", "fd"),
        format!("box.tail1.ts.{}", "net"),
    );
    let t = format!("token ghp_abcdefghijklmnop1234 and API_KEY=hunter2\r\nat {v4} or {v6} on {name}\n<!-- x -->\n- [x] done\nthanks @alice\n\n");
    assert_eq!(
        q_clean(&t, 60000),
        "token ghp_*** and API_KEY=***\nat [private address] or [private address] on [private name]\n<\\!-- x -->\n- ☑ done\nthanks @\u{200b}alice"
    );
    assert_eq!(q_clean("abcdef", 3), "abc");
    assert_eq!(q_clean("", 10), "");
}

#[test]
fn a_planning_question_is_rendered_as_the_bash_renders_it() {
    let out = json!({"text": "Two ways.", "question": {"question": "Which?", "options": [
        {"label": "A\nfirst", "description": "the first"}, {"label": "B"}]},
        "marker": "<!-- pi-rukas:handoff issue=7 cap=plan -->"});
    assert_eq!(
        q_render(7, 2, &out, "Filed in this turn: #9"),
        format!("Which?\n\nFiled in this turn: #9\n\n{ASK_PLAN}\n\n1. A first: the first\n2. B\n3. End this planning session: the session ends, and nothing more is planned.\n\n{ONLY_ALLOWED}\n\n<!-- tehas:question kind=plan issue=7 turn=2 -->")
    );
    let many: Vec<Value> = (0..22).map(|i| json!({"label": format!("o{i}")})).collect();
    let r = q_render(
        7,
        1,
        &json!({"text": "", "question": {"question": "", "options": many}}),
        "",
    );
    assert!(r.contains("Options left out: 2. A reply can name another choice."));
    assert_eq!(tehas_core::question::listed(&r).unwrap().len(), 21);
    assert!(!r.contains("- [ ]"));
}

fn plan_row(t: &World, planning: Value) {
    fs::write(
        t.dir.join("plan"),
        json!({"api": 1, "verb": "plan-show", "ok": true, "planning": planning}).to_string(),
    )
    .unwrap();
}

/// A turn that ended, its plan made from the text `open_issues` holds.
fn turn_ended(t: &World, n: u64, rc: &str, out: Value) {
    assert!(t.w.plan_over_keep(n, "an issue", ""));
    fs::write(Home::new(&t.w.home).plan_file(n, ".rc"), format!("{rc}\n")).unwrap();
    fs::write(Home::new(&t.w.home).plan_file(n, ".out"), out.to_string()).unwrap();
}

#[test]
fn a_turn_that_ended_is_recorded_and_its_question_posted() {
    let mut t = world();
    plan_row(&t, json!({"turns": 1, "session": "s-1", "label": PLAN}));
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-2", "text": "Which?", "question": {"question": "Q", "options": [{"label": "A"}]},
        "filed": ["https://fake.test/example-owner/example-product/t/9", "no address"]}),
    );
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(a.log, vec!["done planning #7 turn=2 rc=0"]);
    let w = t.writes();
    let end = w
        .iter()
        .find(|c| c.starts_with("store plan-end 7 --turn"))
        .unwrap();
    assert!(end.contains("--turn 2 --outcome finished --rc 0 --session s-2 --option A --filed 9=https://fake.test/example-owner/example-product/t/9 --out "));
    assert!(w.iter().any(|c| asked(c, 7)
        && c.contains("Filed in this turn: https://fake.test/example-owner/example-product/t/9")));
    assert!(w.contains(&"store question-asked 7 --id 4002 --kind plan".to_string()));
    assert!(changed(
        &w,
        7,
        "--remove-label tehas:planning --add-label tehas:question"
    ));
    assert!(w.contains(&"store plan-end 7 --posted".to_string()));
    assert!(!Home::new(&t.w.home).plan_file(7, ".rc").exists());
    assert!(!Home::new(&t.w.home).plan_file(7, ".out").exists());
}

/// (F-C5b a) The filed list is read by the site, not by its letters. An
/// address of another case is the ticket the site names in it, an address
/// of another project keeps that item's own number, and a closing slash is
/// no word of the address: the real reading trims it and names the item,
/// and the row stores the address as the site named it, without the
/// slash, so a whole-name reading lands on what stands in the store. An
/// address that is no whole address at all answers none, as a text that
/// holds no address was before.
#[test]
fn the_filed_list_is_read_by_the_site_and_not_by_its_letters() {
    let mut t = world();
    plan_row(&t, json!({"turns": 1, "session": "s-1", "label": PLAN}));
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-2", "text": "Words.", "filed": [
            "https://fake.test/Example-Owner/Example-Product/t/9",
            "https://fake.test/other/place/t/3",
            "https://fake.test/example-owner/example-product/t/11/"
        ]}),
    );
    t.apply(json!([{"plan_collect": 7}]));
    let end = t
        .writes()
        .iter()
        .find(|c| c.starts_with("store plan-end 7 --turn"))
        .cloned()
        .expect("the plan-end call");
    assert!(
        end.contains("--filed 9=https://fake.test/Example-Owner/Example-Product/t/9"),
        "{end}"
    );
    assert!(
        end.contains("--filed 3=https://fake.test/other/place/t/3"),
        "{end}"
    );
    assert!(
        end.contains("--filed 11=https://fake.test/example-owner/example-product/t/11"),
        "{end}"
    );
    assert!(
        !end.contains("example-product/t/11/"),
        "the row stores the address without the closing slash: {end}"
    );
}

/// A reading of the site that failed is no answer of the site: the end
/// waits for the next poll and says why, and records no end.
#[test]
fn a_plan_end_whose_reading_failed_waits_with_a_line() {
    let mut t = world();
    plan_row(&t, json!({"turns": 1, "session": "s-1", "label": PLAN}));
    let site =
        tehas_ports::fake::Faulty::new(filed_site()).on_reads(tehas_ports::fake::Fault::Timeout);
    t.w.named_link =
        std::sync::Arc::new(move |urls: &[String]| crate::apply::read_links(&site, urls));
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "filed": ["https://fake.test/example-owner/example-product/t/9"]}),
    );
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(
        a.log.iter().any(|l| l
            == "WARN: the site could not read the addresses the turn of #7 filed; the next poll tries again"),
        "{:?}",
        a.log
    );
    assert!(!t
        .writes()
        .iter()
        .any(|c| c.starts_with("store plan-end 7 --turn")));
}

/// An address the site reads whole and names nothing of is no filing of
/// ours: the turn ends on this poll, with no filed entry for it. Waiting
/// for such an address to be named is waiting for an answer the site has
/// already given.
#[test]
fn a_filed_address_of_another_host_ends_the_turn_at_once() {
    let mut t = world();
    plan_row(&t, json!({"turns": 1, "session": "s-1", "label": PLAN}));
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "filed": ["https://other.test/x"]}),
    );
    t.apply(json!([{"plan_collect": 7}]));
    let end = t
        .writes()
        .iter()
        .find(|c| c.starts_with("store plan-end 7 --turn"))
        .cloned()
        .unwrap_or_default();
    assert!(end.contains("--outcome finished"), "{end}");
    assert!(!end.contains("other.test"), "{end}");
}

/// A turn that waits on a reading of the site waits a named number of
/// polls: the tenth ends it, with the count in its line, and its files
/// are kept.
#[test]
fn a_waiting_plan_turn_ends_after_ten_polls_and_keeps_its_files() {
    let mut t = world();
    plan_row(&t, json!({"turns": 1, "session": "s-1", "label": PLAN}));
    let site =
        tehas_ports::fake::Faulty::new(filed_site()).on_reads(tehas_ports::fake::Fault::Timeout);
    t.w.named_link =
        std::sync::Arc::new(move |urls: &[String]| crate::apply::read_links(&site, urls));
    fs::create_dir_all(t.w.home.join("tmp")).unwrap();
    fs::write(t.w.home.join("tmp/plan-7.brief.md"), "the brief").unwrap();
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "text": "Words.",
               "question": {"question": "Q", "options": [{"label": "A"}]},
               "filed": ["https://fake.test/example-owner/example-product/t/9"]}),
    );
    for _ in 0..9 {
        t.apply(json!([{"plan_collect": 7}]));
        assert!(!t
            .writes()
            .iter()
            .any(|c| c.starts_with("store plan-end 7 --turn")));
    }
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(a.log.iter().any(|l| l.contains("10 polls")), "{:?}", a.log);
    let end = t
        .writes()
        .iter()
        .find(|c| c.starts_with("store plan-end 7 --turn 2 --outcome finished"))
        .cloned()
        .unwrap_or_default();
    assert!(!end.is_empty(), "the bound ends the turn: {:?}", a.log);
    // The boxes the person was shown stand on the record with the end:
    // a tick reads the options on record, and none kept is a tick with
    // nothing to answer. The filed addresses stand too, as the session
    // gave them and without a number no reading gave one: this is where
    // the next turn reads that this one filed.
    assert!(end.contains("--option A"), "the boxes are kept: {end}");
    assert!(
        end.contains("--filed https://fake.test/example-owner/example-product/t/9")
            && !end.contains("--filed 9="),
        "the addresses stand without a number: {end}"
    );
    assert!(
        t.w.home.join("tmp/plan-7.brief.md").exists(),
        "the turn ends with its files kept"
    );
}

/// A filed address may hold an equals sign, for a query names a page:
/// the bound end passes it whole and keeps it without a number, and the
/// turn ends. Split at the first sign such an address would be no
/// marker, the store would refuse the whole end, and the turn would
/// stand for ever, the very fault the ended wait cured.
#[test]
fn a_filed_address_holding_an_equals_sign_ends_the_bound_turn_whole() {
    let mut t = world();
    plan_row(&t, json!({"turns": 1, "session": "s-1", "label": PLAN}));
    let site =
        tehas_ports::fake::Faulty::new(filed_site()).on_reads(tehas_ports::fake::Fault::Timeout);
    t.w.named_link =
        std::sync::Arc::new(move |urls: &[String]| crate::apply::read_links(&site, urls));
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "text": "Words.",
               "filed": ["https://fake.test/example-owner/example-product/t/9?ref=1"]}),
    );
    for _ in 0..9 {
        t.apply(json!([{"plan_collect": 7}]));
    }
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(a.log.iter().any(|l| l.contains("10 polls")), "{:?}", a.log);
    let end = t
        .writes()
        .iter()
        .find(|c| c.starts_with("store plan-end 7 --turn 2 --outcome finished"))
        .cloned()
        .unwrap_or_default();
    assert!(
        end.contains("--filed https://fake.test/example-owner/example-product/t/9?ref=1")
            && !end.contains("--filed 9="),
        "the address with a query stands whole: {end}"
    );
}

/// A filed text that is no address holds no end either: the bound end
/// leaves it out of the kept list and names it in the log, so the turn
/// ends instead of standing for ever on a store that must refuse the
/// whole end for one such text.
#[test]
fn a_filed_text_that_is_no_address_is_left_out_named_and_the_turn_ends() {
    let mut t = world();
    plan_row(&t, json!({"turns": 1, "session": "s-1", "label": PLAN}));
    let site =
        tehas_ports::fake::Faulty::new(filed_site()).on_reads(tehas_ports::fake::Fault::Timeout);
    t.w.named_link =
        std::sync::Arc::new(move |urls: &[String]| crate::apply::read_links(&site, urls));
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "text": "Words.",
               "filed": ["https://fake.test/example-owner/example-product/t/9", "no address at all"]}),
    );
    for _ in 0..9 {
        t.apply(json!([{"plan_collect": 7}]));
    }
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(a.log.iter().any(|l| l.contains("10 polls")), "{:?}", a.log);
    assert!(
        a.log
            .iter()
            .any(|l| l.contains("no address at all") && l.contains("no filed entry")),
        "the bad text is named in the log: {:?}",
        a.log
    );
    let end = t
        .writes()
        .iter()
        .find(|c| c.starts_with("store plan-end 7 --turn 2 --outcome finished"))
        .cloned()
        .unwrap_or_default();
    assert!(
        end.contains("--filed https://fake.test/example-owner/example-product/t/9")
            && !end.contains("no address at all"),
        "the good address stands and the bad text is out: {end}"
    );
}

/// The post of a turn whose reading of the filed addresses failed counts
/// its wait as the collect counts it: the poll bumps the count and posts
/// nothing, and the wait has an end.
#[test]
fn a_plan_post_whose_reading_failed_counts_the_wait() {
    let mut t = world();
    plan_row(&t, json!({"turns": 1, "session": "s-1", "label": PLAN}));
    let site =
        tehas_ports::fake::Faulty::new(filed_site()).on_reads(tehas_ports::fake::Fault::Timeout);
    t.w.named_link =
        std::sync::Arc::new(move |urls: &[String]| crate::apply::read_links(&site, urls));
    fs::write(
        Home::new(&t.w.home).plan_file(7, ".out"),
        json!({"session": "s-1", "text": "Words.",
               "question": {"question": "Q", "options": [{"label": "A"}]},
               "filed": ["https://fake.test/example-owner/example-product/t/9"]})
        .to_string(),
    )
    .unwrap();
    t.apply(json!([{"plan_post": 7}]));
    let w = t.writes();
    assert!(
        w.iter().any(|c| c.starts_with("store plan-wait 7")),
        "the poll takes the count as the collect does: {w:?}"
    );
    assert!(
        !w.iter().any(|c| c.starts_with("store question-asked")),
        "the wait posts nothing: {w:?}"
    );
}

/// The bound of that wait posts the question: one line says the
/// addresses could not be read, the session's files stay, and the
/// labels are passed on as any other ask passes them.
#[test]
fn a_plan_post_at_the_bound_posts_the_question_and_keeps_its_files() {
    let mut t = world();
    plan_row(&t, json!({"turns": 1, "session": "s-1", "label": PLAN}));
    let site =
        tehas_ports::fake::Faulty::new(filed_site()).on_reads(tehas_ports::fake::Fault::Timeout);
    t.w.named_link =
        std::sync::Arc::new(move |urls: &[String]| crate::apply::read_links(&site, urls));
    let keep = t.dir.join("works/tehas-work-plan-7.keep");
    fs::create_dir_all(&keep).unwrap();
    fs::write(keep.join("draft.json"), "{}").unwrap();
    fs::write(
        Home::new(&t.w.home).plan_file(7, ".out"),
        json!({"session": "s-1", "text": "Words.",
               "question": {"question": "Q", "options": [{"label": "A"}]},
               "filed": ["https://fake.test/example-owner/example-product/t/9/",
                         "https://other.test/x"]})
        .to_string(),
    )
    .unwrap();
    for _ in 0..9 {
        t.apply(json!([{"plan_post": 7}]));
        assert!(
            !t.writes()
                .iter()
                .any(|c| c.starts_with("store question-asked")),
            "the wait posts nothing before the bound"
        );
    }
    t.apply(json!([{"plan_post": 7}]));
    let w = t.writes();
    assert!(
        w.iter()
            .any(|c| c.starts_with("store question-asked 7 --id") && c.contains("--kind plan")),
        "the bound posts the question: {w:?}"
    );
    assert!(
        w.iter()
            .any(|c| asked(c, 7)
                && c.contains("The addresses of what was filed could not be read")),
        "one line says the reading failed: {w:?}"
    );
    // The line names each address the turn filed, cleaned: the record
    // alone will hold them after this ask, and the person reads the
    // question before the ask removes the file that named them.
    assert!(
        w.iter().any(|c| asked(c, 7)
            && c.contains("https://fake.test/example-owner/example-product/t/9,")
            && c.contains("https://other.test/x")),
        "the posted line names each address: {w:?}"
    );
    assert!(
        !w.iter().any(|c| asked(c, 7) && c.contains("t/9/")),
        "the line cleans the closing slash: {w:?}"
    );
    assert!(
        changed(
            &w,
            7,
            &format!("--remove-label {PLANNING} --add-label {QUESTION}")
        ),
        "the labels are passed on: {w:?}"
    );
    assert!(w.contains(&"store plan-end 7 --posted".to_string()));
    assert!(
        keep.join("draft.json").exists(),
        "the session's files stay through the bound"
    );
}

#[test]
fn a_turn_that_left_no_session_goes_to_a_person() {
    let mut t = world();
    plan_row(&t, json!({"turns": 0, "label": "tehas:plan"}));
    turn_ended(&t, 7, "3", json!({}));
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(a.log, vec!["done planning #7 turn=1 rc=3, no session"]);
    let w = t.writes();
    assert!(changed(
        &w,
        7,
        "--remove-label tehas:plan --remove-label tehas:planning --add-label needs-human-attention"
    ));
    assert!(w.contains(&"store plan-end 7 --turn 1 --outcome failed --rc 3".to_string()));
    assert!(w
        .iter()
        .any(|c| c
            .contains("The planning session could not start (the runner exited with status 3).")));
}

#[test]
fn a_failed_turn_of_a_session_can_be_run_again() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 2, "session": "s-1", "label": "tehas:plan", "failed": true}),
    );
    turn_ended(
        &t,
        7,
        "1",
        json!({"session": "s-1", "why": "the runner exited 40 (draft-invalid)"}),
    );
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(a.log, vec!["done planning #7 turn=3 rc=1"]);
    let w = t.writes();
    assert!(w
        .iter()
        .any(|c| c
            .starts_with("store plan-end 7 --turn 3 --outcome failed --rc 1 --session s-1 --out")));
    assert!(w
        .iter()
        .any(|c| c.contains("This planning turn did not finish: it exited with status 1: the runner exited 40 (draft-invalid).")));
    assert!(changed(&w, 7, "--remove-label tehas:planning --add-label tehas:question --add-label needs-human-attention"));
}

#[test]
fn a_failed_turn_whose_output_says_nothing_reads_as_before() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 2, "session": "s-1", "label": "tehas:plan", "failed": true}),
    );
    turn_ended(&t, 7, "1", json!({"session": "s-1"}));
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(a.log, vec!["done planning #7 turn=3 rc=1"]);
    assert!(t
        .writes()
        .iter()
        .any(|c| c.contains("This planning turn did not finish: it exited with status 1.")));
    // A reason that is there but says nothing, in either shape the reader
    // takes, is the same comment: no trailing colon.
    for why in [json!(""), json!(7)] {
        let mut t = world();
        plan_row(
            &t,
            json!({"turns": 2, "session": "s-1", "label": "tehas:plan", "failed": true}),
        );
        turn_ended(&t, 7, "1", json!({"session": "s-1", "why": why}));
        let a = t.apply(json!([{"plan_collect": 7}]));
        assert_eq!(a.log, vec!["done planning #7 turn=3 rc=1"]);
        assert!(t
            .writes()
            .iter()
            .any(|c| c.contains("This planning turn did not finish: it exited with status 1.")));
    }
}

#[test]
fn the_reason_of_a_failed_turn_is_scrubbed_before_the_comment() {
    let mut t = world();
    let addr = format!("10.{}.0.5", 0);
    plan_row(
        &t,
        json!({"turns": 2, "session": "s-1", "label": "tehas:plan", "failed": true}),
    );
    // The reason is the runner's own words: they come out of the container,
    // so a token, a private address, a mention or a comment opener in them
    // must not reach the issue as they stand. The address is built here, not
    // written out: this file is linted.
    turn_ended(
        &t,
        7,
        "1",
        json!({"session": "s-1", "why": format!("the provider refused ghp_ABCDEFGHIJKLMNOPQRSTUVWX and {addr}, pinged @admin <!-- x -->")}),
    );
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(a.log, vec!["done planning #7 turn=3 rc=1"]);
    let said = t
        .writes()
        .into_iter()
        .map(|c| note_text(&c))
        .find(|c| c.contains("This planning turn did not finish"))
        .expect("the comment of the failed turn");
    assert!(said.contains("the provider refused"));
    assert!(!said.contains("ABCDEFGHIJKLMNOPQRSTUVWX"));
    assert!(!said.contains(&addr));
    assert!(!said.contains("@admin"));
    assert!(said.contains("<\\!--"));
}

const TWO_LINES: &str = "first-half-4q17\nsecond-half-9z26";

/// Whether this process has the made-up secret. One that has not runs the case
/// again in a process of its own that does: the mask reads the environment once
/// for a process.
fn has_two_lines(name: &str) -> bool {
    if std::env::var("MADEUP_SECRET").is_ok_and(|v| v == TWO_LINES) {
        return true;
    }
    let out = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("apply::tests::{name}")])
        .env("MADEUP_SECRET", TWO_LINES)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}");
    false
}

fn holds_no_secret(said: &str) {
    for piece in ["first-h", "4q17", "second-h", "9z26"] {
        assert!(!said.contains(piece), "{piece} is in {said}");
    }
}

/// What a plan puts onto its issue: its title and body, and the words beside
/// them; the words of a plan that replaced its issue; and those that end a
/// session, whether or not the store took its end.
#[test]
fn a_secret_of_two_lines_is_in_nothing_a_plan_writes() {
    if !has_two_lines("a_secret_of_two_lines_is_in_nothing_a_plan_writes") {
        return;
    }
    for end in ["\n", "\r\n"] {
        let words = format!("login {} refused", TWO_LINES.replace('\n', end));
        let mut t = world();
        plan_row(&t, json!({"turns": 2, "session": "s-1", "label": PLAN}));
        let title = format!("feat: {words}");
        let body = format!("{PLAN_BODY}\n\n{words}\n- [ ] one");
        let update = json!({"title": title, "body": body});
        turn_ended(
            &t,
            7,
            "0",
            json!({"session": "s-1", "text": words, "question": null, "update": update}),
        );
        let keep = t.dir.join("works/tehas-work-plan-7.keep");
        fs::create_dir_all(&keep).unwrap();
        let draft = json!({"title": title, "spec": body}).to_string();
        fs::write(keep.join("draft.json"), draft).unwrap();
        t.apply(json!([{"plan_collect": 7}]));
        let w = t.writes();
        let (title, body) = edit_of(&w, 7).unwrap_or_else(|| panic!("{w:?}"));
        // A title is one line: the line end of the secret goes with it.
        assert_eq!(title.as_deref(), Some("feat: login *** refused"));
        assert!(body.ends_with("\n\nlogin *** refused\n- [ ] one"), "{body}");
        let said = fs::read_to_string(t.dir.join("calls.log")).unwrap();
        holds_no_secret(&said);

        // Across the cut of a title too.
        for before in 215..256 {
            let long = format!("{}{words}", "x".repeat(before));
            let (title, _) = super::plan::update_text(&long, "");
            holds_no_secret(&title);
            assert!(title.chars().count() <= 256, "{title}");
        }

        for fails in [false, true] {
            let mut t = world();
            plan_row(&t, json!({"turns": 2, "session": "s-1", "label": PLAN}));
            if fails {
                t.fail("store", "plan-end 7");
            }
            let a = t.apply(json!([{"plan_end": 7, "say": words}]));
            let ended = a.log.iter().any(|l| l == "planning #7 ended");
            assert_eq!(ended, !fails, "{:?}", a.log);
            let said: Vec<String> = t.writes().into_iter().map(|c| note_text(&c)).collect();
            let said = said.join("\n");
            assert_eq!(said.matches("login *** refused").count(), 1, "{said}");
            holds_no_secret(&said);
        }
    }
}

/// Every comment of a planning turn: the reason of a failed one, its text, and
/// its question with the options.
#[test]
fn a_secret_of_two_lines_is_in_no_comment_of_a_planning_turn() {
    if !has_two_lines("a_secret_of_two_lines_is_in_no_comment_of_a_planning_turn") {
        return;
    }
    for end in ["\n", "\r\n"] {
        let words = format!("login {} refused", TWO_LINES.replace('\n', end));
        let asked = json!({"session": "s-1", "text": words, "question": {"question": words,
            "options": [{"label": words, "description": words}]}});
        for (rc, out, times) in [
            ("1", json!({"session": "s-1", "why": words}), 1),
            ("0", asked, 4),
        ] {
            let mut t = world();
            plan_row(
                &t,
                json!({"turns": 2, "session": "s-1", "label": PLAN, "failed": true}),
            );
            turn_ended(&t, 7, rc, out);
            t.apply(json!([{"plan_collect": 7}]));
            let said: Vec<String> = t.writes().into_iter().map(|c| note_text(&c)).collect();
            let said = said.join("\n");
            assert_eq!(said.matches("login *** refused").count(), times, "{said}");
            holds_no_secret(&said);
        }
    }
}

#[test]
fn a_secret_across_the_bound_of_the_reason_is_scrubbed_not_cut() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 2, "session": "s-1", "label": "tehas:plan", "failed": true}),
    );
    // Padding puts the token across the bound: cut first, its head would be
    // too short for the scrubber to know it and would reach the issue.
    let pad = "x".repeat(tehas_core::plan::WHY_MAX - 10);
    turn_ended(
        &t,
        7,
        "1",
        json!({"session": "s-1", "why": format!("{pad} ghp_ABCDEFGHIJKLMNOPQRSTUVWX")}),
    );
    t.apply(json!([{"plan_collect": 7}]));
    let said = t
        .writes()
        .into_iter()
        .map(|c| note_text(&c))
        .find(|c| c.contains("This planning turn did not finish"))
        .expect("the comment of the failed turn");
    assert!(said.contains(&pad));
    assert!(!said.contains("ghp_A"));
}

#[test]
fn a_failed_turn_whose_comment_did_not_land_is_posted_by_the_next_poll() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 2, "session": "s-1", "label": "tehas:plan", "failed": true}),
    );
    turn_ended(
        &t,
        7,
        "1",
        json!({"session": "s-1", "why": "the runner exited 40"}),
    );
    t.fail("send", r#""ticket":{"Number":7},"body""#);
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(a.log.contains(
        &"WARN: the planning turn of #7 could not be posted; the next poll tries again".to_string()
    ));
    // The comment the turn left is kept for the poll that posts it, and it
    // is a comment, not an outcome a later turn could be read as.
    let out = Home::new(&t.w.home).plan_file(7, ".out");
    let kept: Value = serde_json::from_str(&fs::read_to_string(&out).unwrap()).unwrap();
    assert!(kept["text"]
        .as_str()
        .unwrap()
        .contains("it exited with status 1: the runner exited 40."));
    assert!(kept.get("session").is_none());
    fs::remove_file(t.dir.join("fail-send")).unwrap();
    t.apply(json!([{"plan_post": 7}]));
    assert!(t
        .writes()
        .contains(&"store plan-end 7 --posted".to_string()));
    assert!(!out.exists());
}

#[test]
fn a_next_turn_starts_with_no_outcome_of_an_earlier_one() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 2, "session": "s-1", "label": "tehas:plan"}),
    );
    fs::write(
        t.dir.join("answered"),
        json!({"api": 1, "verb": "plan-answer", "ok": true, "planning": {"answer": "Do A.\n"}})
            .to_string(),
    )
    .unwrap();
    fs::create_dir_all(t.dir.join("works")).unwrap();
    fs::write(t.dir.join("works/.tehas-workspaces"), "").unwrap();
    // A failed turn's comment that a poll could not post: the next turn's
    // runner may write nothing, and what it left must not be read as its own.
    let out = Home::new(&t.w.home).plan_file(7, ".out");
    fs::write(
        &out,
        json!({"text": "This planning turn did not finish", "question": null}).to_string(),
    )
    .unwrap();
    t.apply(
        json!([{"plan_turn": 7, "kind": "next", "answer": "Do A.", "by": "alice",
        "log": "planning #7 continues (answer from alice)"}]),
    );
    assert!(!out.exists());
}

#[test]
fn a_stale_reason_of_an_earlier_turn_is_read_for_a_status_that_cannot_be_read() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 6, "session": "s-1", "label": "tehas:plan", "failed": true}),
    );
    // plan_ended takes the status off and leaves the outcome, so this is the
    // window where a reason of an earlier turn is read for a turn that wrote
    // nothing of its own.
    turn_ended(
        &t,
        7,
        "",
        json!({"session": "s-1", "why": "the runner exited 40"}),
    );
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(a.log, vec!["done planning #7 turn=7 rc=not readable"]);
    assert!(t
        .writes()
        .iter()
        .any(|c| c.starts_with("store plan-end 7 --turn 7 --outcome not-readable")));
    assert!(t.writes().iter().any(|c| c.contains(
        "This planning turn did not finish: it left an exit status that cannot be read: the runner exited 40."
    )));
}

#[test]
fn a_turn_cut_off_has_no_reason_to_overlay_its_own() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan", "failed": true}),
    );
    // No status file at all: the poll reaps the container and recovers the
    // turn. A reason of an earlier turn stands beside it, and the reaper
    // removes it before the turn is finished, so the comment says only that
    // the turn was cut off.
    fs::write(
        Home::new(&t.w.home).plan_file(7, ".out"),
        json!({"session": "s-1", "why": "the runner exited 40"}).to_string(),
    )
    .unwrap();
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(
        a.log,
        vec![
            "removed the container tehas-plan-7: the planning turn of #7 was cut off",
            "planning #7: a turn was cut off",
            "done planning #7 turn=2 rc=interrupted"
        ]
    );
    let said = t
        .writes()
        .into_iter()
        .find(|c| c.contains("This planning turn did not finish"))
        .expect("the comment of the turn that was cut off");
    assert!(said.contains("it was cut off, for example by a restart of the host."));
    assert!(!said.contains("the runner exited 40"));
}

#[test]
fn a_turn_cut_off_is_reaped_and_finished_as_interrupted() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan"}),
    );
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(
        a.log,
        vec![
            "removed the container tehas-plan-7: the planning turn of #7 was cut off",
            "planning #7: a turn was cut off",
            "done planning #7 turn=2 rc=interrupted"
        ]
    );
    assert!(t
        .writes()
        .iter()
        .any(|c| c.starts_with("store plan-end 7 --turn 2 --outcome interrupted --session s-1")));
}

/// The container of a turn that was cut off goes by its id, and one of another factory
/// under the same name is left alone.
#[test]
fn a_turn_cut_off_has_its_own_container_reaped_and_no_other() {
    for (folder, reaped) in [
        ("widget-plan-7", true),
        ("/other/work/widget-plan-7", false),
    ] {
        let mut t = world();
        plan_row(
            &t,
            json!({"turns": 1, "session": "s-1", "label": crate::read::queue_shapes::PLAN}),
        );
        let folder = t.dir.join("works").join(folder);
        fs::write(t.dir.join("folder"), format!("{}\n", folder.display())).unwrap();
        fs::write(t.dir.join("id"), "0a1b\n").unwrap();
        let a = t.apply(json!([{"plan_collect": 7}]));
        let calls = t.calls();
        assert_eq!(calls.iter().any(|c| c.ends_with(" rm -f 0a1b")), reaped);
        assert!(!calls.iter().any(|c| c.ends_with(" rm -f tehas-plan-7")));
        assert_eq!(a.log[0].starts_with("removed the container"), reaped);
        let done = "done planning #7 turn=2 rc=interrupted";
        assert_eq!(a.log.last().unwrap(), done);
    }
}

/// A turn by hand has its container under the name of the one that was cut
/// off: while it holds the lock nothing is removed and nothing is finished,
/// and the poll after it finishes the turn that was cut off.
#[test]
fn a_turn_cut_off_is_not_reaped_while_a_turn_by_hand_holds_the_lock() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": crate::read::queue_shapes::PLAN}),
    );
    let by_hand = turn_holds_its_lock(&t, 7);
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(
        a.log,
        vec!["skip #7: a planning turn holds its lock now, so the container tehas-plan-7 was kept; the turn that was cut off is finished after it"]
    );
    assert!(!t.calls().iter().any(|c| c.contains(" rm -f ")));
    assert_eq!(t.writes(), Vec::<String>::new());
    drop(by_hand);
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(
        a.log.last().unwrap(),
        "done planning #7 turn=2 rc=interrupted"
    );
}

#[test]
fn a_session_pi_lost_is_ended_and_said_once() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan"}),
    );
    turn_ended(&t, 7, "1", json!({"lost": true}));
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(
        a.log,
        vec![
            "planning #7: Pi no longer has session s-1",
            "planning #7 ended"
        ]
    );
    let w = t.writes();
    assert!(w.contains(&"store plan-end 7 --turn 2 --outcome lost --rc 1".to_string()));
    assert!(changed(&w, 7, "--remove-label tehas:question --remove-label tehas:planning --remove-label tehas:plan --remove-label needs-human-attention"));
    assert!(w.contains(&"store plan-end 7 --close".to_string()));
    // A close the store refuses says nothing yet: the next poll ends it.
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan"}),
    );
    turn_ended(&t, 7, "1", json!({"lost": true}));
    t.fail("store", "--close|busy");
    t.apply(json!([{"plan_collect": 7}]));
    assert!(!t
        .writes()
        .iter()
        .any(|c| c.contains("pi-rukas has no record of it")));
}

/// A close this poll sent and never saw answered, found closed by a later
/// poll's settle: the settle raises `ticket.closed`, once, of the site's
/// time from that read (T11.9).
#[test]
fn the_settle_raises_the_close_its_read_found_after_a_lost_answer() {
    let mut t = world();
    let close = tehas_ports::Write::Close {
        ticket: key(7),
        reason: tehas_ports::CloseReason::NotPlanned,
    };
    let kept = tehas_core::journal::kept(&close).unwrap();
    left_open(
        &t,
        json!([{"id": 3, "kind": "close", "issue": 7, "state": "attempted",
            "intended_at": 990, "attempted_at": 991,
            "args": {"write": kept}}]),
    );
    let landed = tehas_ports::fake::World::new()
        .ticket(7, |i| i.closed(tehas_ports::CloseReason::NotPlanned));
    let closed_at = landed.now();
    reads_from(&mut t, &landed);
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    assert_eq!(
        log,
        vec!["journal: action 3 (close on #7, 10s old): the code host is as it asks"]
    );
    assert!(
        t.calls()
            .iter()
            .any(|c| c.starts_with("store journal-settle --action 3 --result ok")),
        "{:?}",
        t.calls()
    );
    let heard = t.heard.lock().unwrap().clone();
    assert_eq!(heard.len(), 1, "{heard:?}");
    let e: tehas_ports::events::Envelope =
        serde_json::from_str(heard[0].strip_prefix("event ").unwrap()).unwrap();
    let tehas_ports::events::Event::TicketClosed(p) = &e.event else {
        panic!("{e:?}")
    };
    assert_eq!(p.reason, tehas_ports::CloseReason::NotPlanned);
    assert_eq!(p.at, closed_at);
    // The row settled: once it is out of the journal, the next settle reads
    // none and raises nothing again.
    fs::write(
        t.dir.join("open"),
        r#"{"api":1,"verb":"journal-open","ok":true,"actions":[]}"#,
    )
    .unwrap();
    let mut log = Vec::new();
    t.w.settle(1100, &mut log);
    assert!(log.is_empty(), "{log:?}");
    assert_eq!(t.heard.lock().unwrap().len(), 1);
}

#[test]
fn a_plan_chosen_for_its_issue_is_written_onto_it_and_ends_the_session() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 2, "session": "s-1", "label": "tehas:plan"}),
    );
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "text": "This issue now holds the plan.", "question": null,
               "update": {"title": PLAN_TITLE, "body": PLAN_BODY}}),
    );
    // The draft the console made that `update` from: the poll's pre-check of
    // #1210 refuses an `update` no kept draft holds, so the write is only
    // reached with the draft beside it, as `tehas plan` leaves it.
    let keep = t.dir.join("works/tehas-work-plan-7.keep");
    fs::create_dir_all(&keep).unwrap();
    fs::write(keep.join("draft.json"), plan_draft()).unwrap();
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(
        a.log,
        vec!["planning #7 ended", "done planning #7 turn=3 rc=0"]
    );
    let w = t.writes();
    assert!(
        edit_of(&w, 7)
            .is_some_and(|(t, b)| t.as_deref() == Some("feat: search is fast")
                && b.starts_with("## Outcome")),
        "{w:?}"
    );
    assert!(
        edit_of(&w, 7).is_some_and(|(_, b)| b.contains(PLAN_LINE)),
        "{w:?}"
    );
    assert!(
        edit_of(&w, 7).is_some_and(|(_, b)| b.contains(PLAN_LINE_2)),
        "{w:?}"
    );
    assert!(changed(&w, 7, "--remove-label tehas:question --remove-label tehas:planning --remove-label tehas:plan --remove-label needs-human-attention"));
    assert!(w
        .iter()
        .any(|c| noted(c, Some(7)) && c.contains("This issue now holds the plan.")));
    assert!(!w.iter().any(|c| asked(c, 7)));
    assert!(!Home::new(&t.w.home).plan_file(7, ".out").exists());
}

/// The draft kept for the poll's outcome: a plan of the shape the planner is
/// asked for, which none of the checks of #1210 refuses. `plan_clear` writes
/// the draft's own text, not the document's, so this is the text a case that
/// reaches the write must hold.
/// A line of a plan that says something of the issue, which no check of
/// #1210 refuses. The stub of the world records a body given on standard
/// input as one line of its log per line of the text, so a case that names
/// the write names the line it holds.
const PLAN_LINE: &str = "The p95 is under 100 ms.";
const PLAN_LINE_2: &str = "The gate is green.";
const PLAN_BODY: &str = "## Outcome\n\nThe p95 is under 100 ms.\n\nThe gate is green.";
/// A drafted plan of the shape the planner is asked for, which none of the
/// checks of #1210 refuses: `plan_clear` writes the draft's own text, so a
/// case that reaches the write names this one. Built from the two lines above
/// so the fixture of a plan and the fixture of its draft cannot drift.
const PLAN_TITLE: &str = "feat: search is fast";
/// A title the check of #1210 refuses: one that is nothing but prefixes. Used
/// with [`PLAN_BODY`] as the draft no poll may write.
const REFUSED_TITLE: &str = "EPIC: EPIC";
/// The box that writes the drafted plan, which the refusal of a draft takes
/// off the question of the turn.
const TICK: &str = "Update this issue";
fn plan_draft() -> String {
    json!({"title": PLAN_TITLE, "spec": PLAN_BODY}).to_string()
}
const LABEL_OFF: &str = "--remove-label tehas:question --remove-label tehas:planning --remove-label tehas:plan --remove-label needs-human-attention --add-label tehas:ready";

/// The poll a drafted plan with no open points ends in, up to the store's
/// `clear`: a session of `by`, the issue open and the draft kept.
fn clear_plan(t: &mut World, session: Value) {
    clear_draft(t, session, &json!({"title": PLAN_TITLE, "spec": PLAN_BODY}));
}

/// The same poll with some other draft kept beside the session.
fn clear_draft(t: &mut World, session: Value, draft: &Value) {
    plan_row(t, session);
    turn_ended(
        t,
        7,
        "0",
        json!({"session": "s-2", "text": "Drafted.", "clear": true,
            "question": {"question": "Tick.", "options": [{"label": TICK}]}}),
    );
    let keep = t.dir.join("works/tehas-work-plan-7.keep");
    fs::create_dir_all(&keep).unwrap();
    fs::write(keep.join("draft.json"), draft.to_string()).unwrap();
    // The issue as the tickets port reads it for the plan: open, its title
    // and its text what `made` and the sum read. The event that says who put
    // the planning mark on is the judged read's, of `credits_with`.
    reads_issue(t, 7, |i| i.title("search").text("make it fast"));
    assert!(t.w.plan_over_keep(7, "search", "make it fast"));
}

fn alices_session() -> Value {
    json!({"turns": 1, "session": "s-1", "label": "tehas:plan", "by": "alice", "answers": []})
}

/// Issue 7 as the tickets port answers its state, as `plan_post` asks it
/// before it posts anything of a turn: closed for a turn that is dropped,
/// open, as every issue of the world is, for one that is posted.
fn issue_state(t: &mut World, open: bool) {
    reads_issue(t, 7, |i| {
        if open {
            i
        } else {
            i.closed(tehas_ports::CloseReason::NotPlanned)
        }
    });
}

fn the_record(t: &World) -> PathBuf {
    Home::new(&t.w.home).plan_start(7)
}

/// Today's question, and nothing else of the plan.
fn asks(t: &World) {
    let w = t.writes();
    assert!(w.iter().any(|c| asked(c, 7)), "{w:?}");
    // The question's mark on first, then the planning one off.
    let on = w
        .iter()
        .position(|c| *c == marked(7, "tehas:question", true));
    let off = w
        .iter()
        .position(|c| *c == marked(7, "tehas:planning", false));
    assert!(on.is_some() && on < off, "{w:?}");
    assert!(!w.iter().any(|c| c.contains("--title")), "{w:?}");
    assert!(
        !w.iter().any(|c| c.contains("--add-label tehas:ready")),
        "{w:?}"
    );
    assert!(!the_record(t).exists());
}

#[test]
fn a_plan_with_no_open_points_from_an_allowed_account_updates_and_starts() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    let a = t.apply(json!([{"plan_collect": 7}]));
    let w = t.writes();
    assert!(
        edit_of(&w, 7)
            .is_some_and(|(t, b)| t.as_deref() == Some("feat: search is fast")
                && b.starts_with("## Outcome"))
            && edit_of(&w, 7).is_some_and(|(_, b)| b.contains(PLAN_LINE)),
        "{w:?}"
    );
    assert!(changed(&w, 7, LABEL_OFF), "{w:?}");
    assert!(w.contains(&"store plan-end 7 --close".to_string()), "{w:?}");
    assert!(
        w.iter().any(|c| noted(c, Some(7))
            && c.contains("no open points")
            && c.contains("@alice's `tehas:plan`")),
        "{w:?}"
    );
    // No question: nothing to tick.
    assert!(!w.iter().any(|c| asked(c, 7)), "{w:?}");
    assert!(!w.iter().any(|c| c.contains("--add-label tehas:question")));
    assert!(a.log.iter().any(|l| l.contains("alice")), "{:?}", a.log);
    let record: Value = serde_json::from_str(&fs::read_to_string(the_record(&t)).unwrap()).unwrap();
    assert_eq!(record["by"], "alice");
    assert_eq!(
        record["sum"],
        crate::text::plan_sum(&json!({"title": PLAN_TITLE, "body": PLAN_BODY}))
    );
    use std::os::unix::fs::PermissionsExt as _;
    assert_eq!(
        fs::metadata(the_record(&t)).unwrap().permissions().mode() & 0o777,
        0o600
    );
    // The poll that starts it comes at once, not at the next timer.
    assert!(Home::new(&t.w.home).state(State::DispatchAgain).exists());
    assert!(!Home::new(&t.w.home).plan_file(7, ".out").exists());
}

/// A secret and a private address the planner wrote, in the shapes the mask
/// knows. None of them is a word the check of #1210 reads. The address is
/// built, not written out: this file is linted.
const PLAN_SECRET: &str = "ghp_abcdefghijklmnop1234";
fn plan_address() -> String {
    format!("10.{}.2.3", 1)
}

#[test]
fn a_plan_with_no_open_points_goes_on_masked_and_its_sum_binds_the_masked_text() {
    let mut t = world();
    let title = format!("feat: search is fast at {}", plan_address());
    let body = format!("{PLAN_BODY}\n\nUse {PLAN_SECRET} and postgres://u:hunter2word@db/x.");
    clear_draft(
        &mut t,
        alices_session(),
        &json!({"title": title, "spec": body}),
    );
    t.apply(json!([{"plan_collect": 7}]));
    let all = fs::read_to_string(t.dir.join("calls.log")).unwrap();
    for secret in [PLAN_SECRET, &plan_address(), "hunter2word"] {
        assert!(!all.contains(secret), "{secret} in {all}");
    }
    let w = t.writes();
    assert!(
        edit_of(&w, 7).is_some_and(|(t, b)| t.as_deref()
            == Some("feat: search is fast at [private address]")
            && b.starts_with("")),
        "{w:?}"
    );
    // The record binds the text GitHub holds, so the bot's tehas:ready
    // matches it.
    let record: Value = serde_json::from_str(&fs::read_to_string(the_record(&t)).unwrap()).unwrap();
    let was = json!({"title": "search", "body": "make it fast"});
    let (title, body) = tehas_core::plan::text_over(&json!({"title": title, "spec": body}), &was);
    let (title, body) = super::plan::update_text(&title, &body);
    assert!(!body.contains(PLAN_SECRET), "{body}");
    assert_eq!(
        record["sum"],
        crate::text::plan_sum(&json!({"title": title, "body": body}))
    );
}

#[test]
fn a_ticked_plan_is_written_masked_and_its_title_held_to_what_github_holds_masked() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 2, "session": "s-1", "label": "tehas:plan"}),
    );
    // Longer than GitHub holds as drafted, and short enough once masked.
    let words = "w".repeat(240);
    let title = format!("feat: {PLAN_SECRET} {words}");
    let body = format!("{PLAN_BODY}\n\nReach it at {}.", plan_address());
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "text": "This issue now holds the plan. API_KEY=hunter2word",
               "question": null, "update": {"title": title, "body": body}}),
    );
    let keep = t.dir.join("works/tehas-work-plan-7.keep");
    fs::create_dir_all(&keep).unwrap();
    fs::write(
        keep.join("draft.json"),
        json!({"title": title, "spec": body}).to_string(),
    )
    .unwrap();
    t.apply(json!([{"plan_collect": 7}]));
    let all = fs::read_to_string(t.dir.join("calls.log")).unwrap();
    for secret in [PLAN_SECRET, &plan_address(), "hunter2word"] {
        assert!(!all.contains(secret), "{secret} in {all}");
    }
    let w = t.writes();
    let (title, _) = edit_of(&w, 7).unwrap_or_else(|| panic!("{w:?}"));
    assert_eq!(title.unwrap(), format!("feat: ghp_*** {words}"));
    assert!(w
        .iter()
        .any(|c| noted(c, Some(7)) && c.contains("API_KEY=***")));
}

#[test]
fn the_plan_goes_on_with_the_issues_words_folded_as_the_tick_does() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    t.apply(json!([{"plan_collect": 7}]));
    let all = fs::read_to_string(t.dir.join("calls.log")).unwrap();
    assert!(
        all.contains("<summary>The text it replaced</summary>"),
        "{all}"
    );
    assert!(all.contains("> # search"), "{all}");
    assert!(all.contains("> make it fast"), "{all}");
}

/// The `pi-spec v1` block of a person's issue survives the write of a plan, at
/// the top: the lean driver reads nothing else, and the draft of a plan holds
/// none of its own. The block is put back by the writer, not by `made`, so the
/// links and the sum below are asked of the text the issue will actually hold.
const SPEC_BLOCK: &str = "```pi-spec v1\n{\"intent\":\"faster search\"}\n```";

#[test]
fn an_issue_s_spec_block_survives_the_plan_and_is_in_the_sum_the_ready_must_match() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    // The issue on the tickets port, with the block at the top of its text.
    let there = format!("{SPEC_BLOCK}\n\nmake it fast");
    reads_issue(&mut t, 7, |i| i.title("search").text(&there));
    assert!(t.w.plan_over_keep(7, "search", &there));
    t.apply(json!([{"plan_collect": 7}]));
    let w = t.writes();
    // The write holds the block above the plan's own text.
    assert!(
        edit_of(&w, 7)
            .is_some_and(|(t, b)| t.as_deref() == Some("feat: search is fast")
                && b.starts_with("```pi-spec v1")),
        "{w:?}"
    );
    assert!(
        edit_of(&w, 7).is_some_and(|(_, b)| b.contains(PLAN_LINE)),
        "{w:?}"
    );
    // The sum the bot's `tehas:ready` is matched against is the sum of that
    // body: the record binds what GitHub holds, block included.
    let record: Value = serde_json::from_str(&fs::read_to_string(the_record(&t)).unwrap()).unwrap();
    assert_eq!(
        record["sum"],
        crate::text::plan_sum(&json!({"title": PLAN_TITLE,
                    "body": format!("{SPEC_BLOCK}\n\n{PLAN_BODY}")}))
    );
    assert_ne!(
        record["sum"],
        crate::text::plan_sum(&json!({"title": PLAN_TITLE, "body": PLAN_BODY}))
    );
}

/// A plan whose own text names a link the issue's brief did not is refused,
/// and the check asks the body with the person's block on top of it: a link
/// that came from the block is the issue's own, so it is no new link for the
/// planner to have added. This is the same refusal of #1210's sibling, asked of
/// the text the write would put on the issue rather than the draft's alone.
#[test]
fn a_plan_that_links_a_new_attachment_is_refused_whether_or_not_the_block_links_it() {
    let added = "https://github.com/user-attachments/assets/added-by-the-planner";
    let held = "https://github.com/user-attachments/assets/held-by-the-person";
    let mut t = world();
    clear_draft(
        &mut t,
        alices_session(),
        &json!({"title": PLAN_TITLE,
                "spec": format!("{PLAN_BODY}\n\nSee {added}")}),
    );
    reads_issue(&mut t, 7, |i| {
        i.title("search")
            .text(format!("```pi-spec v1\n{{\"link\":\"{held}\"}}\n```\n\nmake it fast").as_str())
    });
    t.apply(json!([{"plan_collect": 7}]));
    let w = t.writes();
    // Nothing was written over the issue: the plan named a link of its own.
    assert!(!edited(&w, 7), "{w:?}");
    assert!(!the_record(&t).exists());
}

#[test]
fn a_plan_that_could_not_be_written_is_written_by_the_next_poll_on_the_same_terms() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    t.fail("send", "EditTicket");
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(a.log.iter().any(|l| l.contains("could not be written")));
    assert!(!changed(&t.writes(), 7, LABEL_OFF));
    assert!(!t.writes().iter().any(|c| c.contains("plan-end 7 --close")));
    // The record goes first, so no label is ever on with none behind it.
    assert!(the_record(&t).exists());
    fs::remove_file(t.dir.join("fail-send")).unwrap();
    // The issue moved on: what was decided is what is written, from the
    // outcome kept for this poll.
    t.apply(json!([{"plan_post": 7}]));
    assert!(changed(&t.writes(), 7, LABEL_OFF));
    assert!(the_record(&t).exists());
}

/// The retry reads the kept outcome against the kept draft, so the mask of the
/// write must not make the two differ.
#[test]
fn a_masked_plan_that_could_not_be_written_is_written_by_the_next_poll() {
    let mut t = world();
    let spec = format!("{PLAN_BODY}\n\nUse {PLAN_SECRET}.");
    clear_draft(
        &mut t,
        alices_session(),
        &json!({"title": PLAN_TITLE, "spec": spec}),
    );
    t.fail("send", "EditTicket");
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(a.log.iter().any(|l| l.contains("could not be written")));
    fs::remove_file(t.dir.join("fail-send")).unwrap();
    let a = t.apply(json!([{"plan_post": 7}]));
    assert!(changed(&t.writes(), 7, LABEL_OFF), "{:?}", a.log);
    let all = fs::read_to_string(t.dir.join("calls.log")).unwrap();
    assert!(!all.contains(PLAN_SECRET), "{all}");
    assert!(the_record(&t).exists());
}

/// A title longer than the site holds would be cut: the plan asks.
#[test]
fn a_plan_whose_title_would_be_cut_asks() {
    let mut t = world();
    let title = format!("feat: {}", "x".repeat(300));
    clear_draft(
        &mut t,
        alices_session(),
        &json!({"title": title, "spec": PLAN_BODY}),
    );
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    assert!(!edited(&t.writes(), 7));
}

#[test]
fn a_plan_with_open_points_asks() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-2", "text": "Drafted.",
            "question": {"question": "Open points.", "options": [{"label": TICK}]}}),
    );
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    // Not even asked of GitHub.
    assert!(!t.calls().iter().any(|c| c.contains("/events")));
}

/// A record that does not say what the session was opened on starts nothing.
#[test]
fn a_session_whose_record_names_no_label_asks() {
    for label in [Value::Null, json!("")] {
        let mut t = world();
        let mut row = alices_session();
        row["label"] = label;
        clear_plan(&mut t, row);
        t.apply(json!([{"plan_collect": 7}]));
        asks(&t);
    }
}

#[test]
fn the_millwrights_tehas_plan_asks_even_on_the_list() {
    let mut t = world();
    t.w.host.allowed.push("mill-bot".into());
    let mut row = alices_session();
    row["by"] = json!("mill-bot");
    clear_plan(&mut t, row);
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    let mut t = world();
    t.w.host.allowed.push("mill-bot".into());
    let mut row = alices_session();
    row["by"] = json!("mill-bot[bot]");
    clear_plan(&mut t, row);
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
}

#[test]
fn a_plan_the_millwright_answered_for_asks() {
    let mut t = world();
    let mut row = alices_session();
    row["answers"] = json!([{"turn": 1, "by": "alice", "millwright": false},
        {"turn": 2, "by": "mill-bot", "millwright": true}]);
    clear_plan(&mut t, row);
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
}

#[test]
fn an_account_outside_the_list_asks() {
    let mut t = world();
    let mut row = alices_session();
    row["by"] = json!("mallory");
    clear_plan(&mut t, row);
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
}

#[test]
fn a_session_the_label_events_do_not_bear_out_asks() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    // The judged read of the label events credits another account's plan.
    t.w.credits = Some(credits_with(PlanProof::By("mallory")));
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
}

#[test]
fn an_unknown_labeller_asks() {
    // No account on record.
    let mut t = world();
    let mut row = alices_session();
    row["by"] = Value::Null;
    clear_plan(&mut t, row);
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    // No event on the issue at all.
    let mut t = world();
    clear_plan(&mut t, alices_session());
    t.w.credits = Some(credits_with(PlanProof::None));
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    // An event that names nobody.
    let mut t = world();
    clear_plan(&mut t, alices_session());
    t.w.credits = Some(credits_with(PlanProof::NoAccount));
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    // An answer that is no list of events.
    let mut t = world();
    clear_plan(&mut t, alices_session());
    t.w.credits = Some(credits_with(PlanProof::Unread));
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    // Events that could not be read.
    let mut t = world();
    clear_plan(&mut t, alices_session());
    t.w.credits = Some(credits_with(PlanProof::Unread));
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
}

/// The record of a plan's start names the label event the poll's judged
/// read credits: a read of the events that gives no ids credits
/// nothing, so only the judged one can keep a start, and its event is the
/// one written down beside the issue.
#[test]
fn the_kept_plan_record_names_the_event_the_credits_credit() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    t.apply(json!([{"plan_collect": 7}]));
    let record: Value = serde_json::from_str(&fs::read_to_string(the_record(&t)).unwrap()).unwrap();
    assert_eq!(record["by"], "alice");
    assert_eq!(record["event"], "LP_7");
}

/// A plan whose credited application the read cannot name no start of:
/// before the first write of the turn, the session asks and nothing is
/// kept beside the issue.
#[test]
fn a_credit_that_names_no_event_asks() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    t.w.credits = Some(credits_with(PlanProof::NoEventId));
    let a = t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    assert!(
        a.log.iter().any(|l| l.contains("planning #7 asks:")),
        "{:?}",
        a.log
    );
}

/// N1's check on this rule: the veto of the ready label rests on the
/// poll's judged read of the labels, so a list that was not read whole
/// cannot clear it. The session asks, and nothing is kept beside the
/// issue: the ready label the cut read did not see may still approve the
/// text the plan would replace.
#[test]
fn a_label_list_not_read_whole_asks() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    t.w.credits = Some(credits_with(PlanProof::NoLabels));
    let a = t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    assert!(
        a.log
            .iter()
            .any(|l| l.contains("the issue's labels could not be read whole")),
        "{:?}",
        a.log
    );
    assert!(!the_record(&t).exists());
}

/// A lost write keeps an outcome for the next poll, its start and all. The
/// retry asks the credit again before `plan_update` keeps the record or
/// edits: an application that no longer stands starts nothing.
#[test]
fn a_plan_retry_asks_the_credit_again() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    t.fail("send", "EditTicket");
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(
        a.log
            .iter()
            .any(|l| l.contains("the plan could not be written onto #7")),
        "{:?}",
        a.log
    );
    assert!(the_record(&t).exists());
    fs::remove_file(t.dir.join("fail-send")).unwrap();
    // The application that stood when the plan was kept no longer does.
    t.w.credits = Some(credits_with(PlanProof::By("mallory")));
    let a = t.apply(json!([{"plan_post": 7}]));
    assert!(
        a.log.iter().any(|l| l.contains("planning #7 asks:")),
        "{:?}",
        a.log
    );
    asks(&t);
    // Nothing of the refused start was written: no edit of the issue, no
    // ready label. The session ends as any asked one, and the outcome that
    // waited to write goes with it.
    let w = t.writes();
    // The one edit is the lost write of the first poll; the refusal added
    // none, and no ready label went on beside it.
    assert_eq!(
        w.iter().filter(|c| c.contains("EditTicket")).count(),
        1,
        "{w:?}"
    );
    assert!(
        !w.iter().any(|c| c.contains(&format!("--add-label {READY}"))
            || c.contains(r#""mark":{"type":"Act","value":"Approve"}"#)),
        "{w:?}"
    );
    assert!(!Home::new(&t.w.home).plan_file(7, ".out").exists());
}

#[test]
fn an_issue_that_cannot_be_read_or_is_not_waiting_asks() {
    use tehas_ports::fake::{Fault, TicketSpec, TicketsOp};
    fn approved(i: TicketSpec) -> TicketSpec {
        i.title("search").text("make it fast").mark(mark(READY))
    }
    // The port read answers: the issue approved with its ready mark,
    // which approves the text the plan would replace. A closed issue is no
    // variant here: the state `plan_post` reads before any write of the turn
    // is now the same read, so a closed issue is dropped at that gate, which
    // `a_turn_that_ends_after_its_issue_was_closed_is_dropped_and_its_session_closed`
    // says, as `plan_clear`'s own guard stays for the race between the two.
    {
        let mut t = world();
        clear_plan(&mut t, alices_session());
        reads_issue(&mut t, 7, approved);
        t.apply(json!([{"plan_collect": 7}]));
        asks(&t);
    }
    // A read the site could not answer, and one the site failed with an
    // error of its own: the plan asks, as it did when the gh read failed or
    // answered an issue with nothing on it. The faulty site is the last word
    // on the reads, set after the clear's own `reads_issue`.
    for fault in [Fault::Unreachable, Fault::Server { applied: false }] {
        let mut t = world();
        clear_plan(&mut t, alices_session());
        let faulty =
            tehas_ports::fake::Faulty::new(tehas_ports::fake::FakeSite::new(&open_issues()))
                .on(tehas_ports::fake::Op::Tickets(TicketsOp::Ticket), fault);
        let writes = t.w.ports.take().unwrap().writes;
        t.w.ports = Some(Handles {
            writes,
            ..site_handles(&faulty)
        });
        t.apply(json!([{"plan_collect": 7}]));
        asks(&t);
    }
}

#[test]
fn a_draft_that_is_gone_asks() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    fs::remove_file(t.dir.join("works/tehas-work-plan-7.keep/draft.json")).unwrap();
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
}

/// What a turn whose issue was closed must not do: post the plan, its open
/// points or its boxes, change a label, or leave the session open for the next
/// poll to post them.
fn posts_nothing_of_itself(t: &World) {
    let w = t.writes();
    assert!(!w.iter().any(|c| noted(c, Some(7))), "{w:?}");
    assert!(!w.iter().any(|c| asked(c, 7)), "{w:?}");
    assert!(
        !edited(&w, 7)
            && !w
                .iter()
                .any(|c| c.contains(r#""ticket":{"Number":7}"#) && !noted(c, Some(7))),
        "{w:?}"
    );
    assert!(
        !w.iter().any(|c| c.contains("--add-label tehas:question")),
        "{w:?}"
    );
    assert!(!w.iter().any(|c| c.contains("question-asked")), "{w:?}");
}

#[test]
fn a_turn_that_ends_after_its_issue_was_closed_is_dropped_and_its_session_closed() {
    // The turn of #2214: it started while the issue was open and ended after a
    // person closed it, and posted its plan, its open points and its boxes, and
    // put tehas:question back for the tidy to take off again.
    let mut t = world();
    clear_plan(&mut t, alices_session());
    issue_state(&mut t, false);
    let a = t.apply(json!([{"plan_collect": 7}]));
    posts_nothing_of_itself(&t);
    // The session is closed as `plan_close` closes one whose record is gone.
    assert!(
        t.writes().contains(&"store plan-end 7 --close".to_string()),
        "{:?}",
        t.writes()
    );
    assert!(!Home::new(&t.w.home).plan_file(7, ".out").exists());
    assert!(!Home::new(&t.w.home).plan_file(7, ".rc").exists());
    // The rc file is taken off by the collect that recorded the turn, before
    // the post read the issue; the keep directory is the post's own to remove.
    assert!(!t.dir.join("works/tehas-work-plan-7.keep").exists());
    assert!(!the_record(&t).exists());
    // One line, naming the closed issue, and no other line of the post. It
    // comes before the collect's own line, which is said after the post.
    assert_eq!(
        a.log,
        vec![
            "planning #7 dropped: the issue is closed, so nothing of its turn was posted"
                .to_string(),
            "done planning #7 turn=2 rc=0".to_string(),
        ]
    );
}

#[test]
fn a_waiting_turn_of_a_closed_issue_is_dropped_with_no_line_of_its_own() {
    // The same turn read by the poll that finds it waiting to be posted, with
    // no collect before it: the drop is the one line the poll says.
    let mut t = world();
    plan_row(&t, alices_session());
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-2", "text": "Drafted.",
               "question": {"question": "Tick.", "options": [{"label": TICK}]}}),
    );
    issue_state(&mut t, false);
    let a = t.apply(json!([{"plan_post": 7}]));
    assert_eq!(
        a.log,
        vec!["planning #7 dropped: the issue is closed, so nothing of its turn was posted"]
    );
    posts_nothing_of_itself(&t);
    assert!(!Home::new(&t.w.home).plan_file(7, ".out").exists());
}

#[test]
fn a_turn_that_ends_while_its_issue_is_open_posts_as_before() {
    // The other side of the same read: an open issue answers OPEN and the turn
    // of the case above is posted whole.
    let mut t = world();
    clear_plan(&mut t, alices_session());
    issue_state(&mut t, true);
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-2", "text": "Drafted.",
               "question": {"question": "Open points.", "options": [{"label": TICK}]}}),
    );
    let a = t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    assert!(
        t.writes()
            .contains(&"store plan-end 7 --posted".to_string()),
        "{:?}",
        t.writes()
    );
    assert!(
        !a.log.iter().any(|l| l.contains("the issue is closed")),
        "{:?}",
        a.log
    );
}

#[test]
fn a_turn_waits_when_the_state_of_its_issue_cannot_be_read() {
    // Neither posted nor dropped: a GitHub that answers nothing is no answer,
    // so the session stays open and the next poll asks again.
    let mut t = world();
    plan_row(&t, alices_session());
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-2", "text": "Drafted.",
               "question": {"question": "Tick.", "options": [{"label": TICK}]}}),
    );
    reads_faulty(&mut t, tehas_ports::fake::TicketsOp::Several);
    let a = t.apply(json!([{"plan_post": 7}]));
    assert!(
        a.log
            .iter()
            .any(|l| l
                .contains("the state of #7 could not be read before its planning turn was posted")),
        "{:?}",
        a.log
    );
    posts_nothing_of_itself(&t);
    assert!(
        !t.writes().contains(&"store plan-end 7 --close".to_string()),
        "{:?}",
        t.writes()
    );
    assert!(Home::new(&t.w.home).plan_file(7, ".out").exists());
}

/// The poll a person's tick on Update this issue ends in: the outcome the
/// console wrote for it, with the draft kept beside the session. No `clear`,
/// no label events to read, and no start to keep: the tick is the answer.
fn chosen_draft(t: &World, title: &str, spec: &str) {
    chosen_draft_asked(t, title, spec, &Value::Null);
}

/// The same poll with a question of its own on the outcome the console wrote,
/// which is what a refusal of the draft takes the boxes off.
fn chosen_draft_asked(t: &World, title: &str, spec: &str, question: &Value) {
    plan_row(t, alices_session());
    turn_ended(
        t,
        7,
        "0",
        json!({"session": "s-1", "text": "This issue now holds the plan.", "question": question,
               "update": {"title": title, "body": spec}}),
    );
    let keep = t.dir.join("works/tehas-work-plan-7.keep");
    fs::create_dir_all(&keep).unwrap();
    fs::write(
        keep.join("draft.json"),
        json!({"title": title, "spec": spec}).to_string(),
    )
    .unwrap();
}

/// The boxes of a refused draft's question: they ask, and hold no tick:
/// writing the drafted plan is the answer this refusal stopped, so the answer
/// that moves the session on is a reply.
fn asks_without_the_tick(t: &World) {
    let w = t.writes();
    assert!(
        w.iter().any(|c| { asked(c, 7) && !c.contains(TICK) }),
        "{w:?}"
    );
}

/// A poll that posted nothing of its plan: no comment of its own, no question,
/// no title written, the planning label still on, and no record of an asked
/// question.
fn asks_nothing(t: &World) {
    let w = t.writes();
    assert!(!w.iter().any(|c| noted(c, Some(7))), "{w:?}");
    assert!(!w.iter().any(|c| asked(c, 7)), "{w:?}");
    assert!(!edited(&w, 7), "{w:?}");
    assert!(
        !w.iter()
            .any(|c| c.contains("--remove-label tehas:planning")),
        "{w:?}"
    );
    assert!(!w.iter().any(|c| c.contains("question-asked")), "{w:?}");
}

#[test]
fn a_clear_plan_that_fails_the_check_asks_and_starts_nothing() {
    // The four texts #1210 refuses. The outcome beside each is what
    // `console plan outcome` writes for a draft that passed the check, written
    // by hand here: the check that refuses the draft is what is under test, so
    // it cannot be the fixture of the document too.
    for (what, title, spec) in [
        ("prefixes", REFUSED_TITLE, PLAN_BODY),
        ("one word twice", "work work", PLAN_BODY),
        (
            "the planner's brief",
            PLAN_TITLE,
            "Descriptor: what the issue is\n\n## Prior context inventory\n\n- the file",
        ),
        (
            "nothing but the brief's markers",
            PLAN_TITLE,
            "[context param]\n\n[context param]",
        ),
    ] {
        let mut t = world();
        clear_draft(
            &mut t,
            alices_session(),
            &json!({"title": title, "spec": spec}),
        );
        // What a refused plan must not do, made to fail if it is ever tried:
        // write the issue, take the planning labels off as an ended session
        // does, or close the session. The poll asks instead, so no case
        // reaches any of them, and a line that says they were tried is a
        // WARN the poll would log.
        t.fail("send", "EditTicket");
        t.fail("send", &marked(7, "tehas:plan", false));
        t.fail("store", "plan-end 7 --close");
        let a = t.apply(json!([{"plan_collect": 7}]));
        eprintln!("{what}");
        assert!(
            !a.log.iter().any(|l| l.starts_with("WARN")),
            "{what}: {:?}",
            a.log
        );
        asks(&t);
        // Asked, not written. `asks` has the boxes posted, the issue back to
        // `tehas:question`, no title written, no `tehas:ready` and no record
        // of a start; nothing else of the plan was kept. The case below this
        // one, with a draft the check lets through and the same session,
        // writes the issue and starts the cycle.
        // The person reads which rule the text failed: the poll says it in a
        // comment of its own, before the question of the turn it was asked
        // to post and the labels that follow it.
        let w = t.writes();
        let refusal = w
            .iter()
            .position(|c| noted(c, Some(7)) && c.contains(REFUSED));
        assert!(refusal.is_some(), "{what}: {w:?}");
        assert!(
            refusal.unwrap() < w.iter().position(|c| asked(c, 7)).unwrap(),
            "{what}: {w:?}"
        );
        assert!(
            a.log
                .iter()
                .any(|l| { l.starts_with(&format!("planning #7 asks: {REFUSED}")) }),
            "{what}: {:?}",
            a.log
        );
    }
}

#[test]
fn a_chosen_draft_that_fails_the_check_writes_nothing_and_ends_nothing() {
    // The tick of a person, not a start: the same refusal, and here the
    // session stays open for a reply rather than ending without a plan.
    let mut t = world();
    chosen_draft(&t, REFUSED_TITLE, PLAN_BODY);
    let a = t.apply(json!([{"plan_collect": 7}]));
    let w = t.writes();
    assert!(!edited(&w, 7), "{w:?}");
    assert!(!edited(&w, 7), "{w:?}");
    // Asked, not ended: no planning label comes off and no session closes.
    // The question's mark on first, then the planning one off.
    let on = w
        .iter()
        .position(|c| *c == marked(7, "tehas:question", true));
    let off = w
        .iter()
        .position(|c| *c == marked(7, "tehas:planning", false));
    assert!(on.is_some() && on < off, "{w:?}");
    assert!(
        !w.iter().any(|c| c.contains("--remove-label tehas:plan ")),
        "{w:?}"
    );
    assert!(
        !w.contains(&"store plan-end 7 --close".to_string()),
        "{w:?}"
    );
    assert!(
        w.iter()
            .any(|c| noted(c, Some(7)) && c.contains("nothing but prefixes")),
        "{w:?}"
    );
    // The question of the turn holds none of it again: the person has just
    // read the rule in the comment above, and the tick this refusal stopped is
    // gone from the boxes, so the answer that moves the session on is a reply.
    asks_without_the_tick(&t);
    assert!(
        a.log
            .iter()
            .any(|l| l.starts_with(&format!("planning #7 asks: {REFUSED}"))),
        "{:?}",
        a.log
    );
    assert!(!the_record(&t).exists());
}

#[test]
fn a_refused_draft_is_refused_once_however_often_the_poll_comes_back() {
    // A refusal is the outcome the file holds, not just the comment this poll
    // posted: a session that comes back to plan_post, or to the collect of a
    // turn that left its exit status, answers the document it finds and does
    // not say the rule again.
    let mut t = world();
    chosen_draft(&t, REFUSED_TITLE, PLAN_BODY);
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(
        a.log.iter().any(|l| l.starts_with("planning #7 asks:")),
        "{:?}",
        a.log
    );
    // The refusal of a draft leaves the question asked and the record of it
    // kept, which is what tells a later poll there is nothing left to post.
    let said = t.writes();
    let once = said
        .iter()
        .filter(|c| noted(c, Some(7)) && c.contains(REFUSED))
        .count();
    assert_eq!(once, 1, "{said:?}");
    // The question is on record, so the next poll posts nothing of the plan
    // again: no comment of its own, no question, and no rule in its log. What
    // it does is take the planning labels off and end the session, which is
    // what a poll of a question already asked does.
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan",
                        "by": "alice", "answers": [], "comment_id": "99"}),
    );
    let a = t.apply(json!([{"plan_post": 7}]));
    let w = t.writes();
    // Only the second poll's own writes, counted from its label change on.
    let second = w
        .iter()
        .rposition(|c| *c == marked(7, "tehas:planning", false))
        .unwrap();
    let second = &w[second..];
    assert!(!second.iter().any(|c| noted(c, Some(7))), "{w:?}");
    assert!(!a.log.iter().any(|l| l.contains(REFUSED)), "{:?}", a.log);
    assert!(!edited(&w, 7), "{w:?}");
}

#[test]
fn a_clear_refusal_whose_outcome_cannot_be_kept_posts_it_once() {
    // The clear route: `plan_clear` refuses the draft and the poll says so in
    // a comment of its own. The keep comes before that comment, so a keep that
    // fails posts nothing, and the poll that can keep it posts the refusal
    // once: a comment journaled ahead of a failed keep would be posted again
    // on every poll for as long as the keep failed.
    let mut t = world();
    clear_draft(
        &mut t,
        alices_session(),
        &json!({"title": REFUSED_TITLE, "spec": PLAN_BODY}),
    );
    let file = Home::new(&t.w.home).plan_file(7, ".out");
    // A directory of the sibling's name stops the write for any user.
    let new = Home::new(&t.w.home).plan_file(7, ".out.new");
    fs::create_dir_all(&new).unwrap();
    for a in [
        t.apply(json!([{"plan_collect": 7}])),
        t.apply(json!([{"plan_post": 7}])),
    ] {
        assert!(
            a.log.iter().any(|l| l.starts_with(
                "WARN: the refusal of the drafted plan of #7 could not be kept (plan-7.json.out.new:"
            )),
            "{:?}",
            a.log
        );
    }
    asks_nothing(&t);
    // The console's document is still the file, `clear` and all, so the poll
    // that can keep it reaches the same refusal.
    let before: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(before.get("clear"), Some(&json!(true)), "{before}");
    fs::remove_dir(&new).unwrap();
    let a = t.apply(json!([{"plan_post": 7}]));
    assert!(!a.log.iter().any(|l| l.starts_with("WARN")), "{:?}", a.log);
    asks(&t);
    let said = |t: &World| {
        t.writes()
            .iter()
            .filter(|c| noted(c, Some(7)) && c.contains(REFUSED))
            .count()
    };
    let once = said(&t);
    assert!(once > 0, "{:?}", t.writes());
    // And the poll after it posts nothing more of the turn.
    t.apply(json!([{"plan_post": 7}]));
    assert_eq!(said(&t), once, "{:?}", t.writes());
    let w = t.writes();
    assert_eq!(w.iter().filter(|c| asked(c, 7)).count(), 1, "{w:?}");
    assert!(
        w.contains(&"store plan-end 7 --posted".to_string()),
        "{w:?}"
    );
}

#[test]
fn a_refusal_whose_outcome_cannot_be_kept_ends_the_poll_and_says_it() {
    // The poll refused the drafted plan and cannot keep the document that tells
    // a later poll so. It ends on the warning naming the issue and posts
    // nothing of the turn: the question, the labels and the record of an asked
    // question all wait for the next poll, which finds the same document in the
    // file and refuses the same draft again.
    let mut t = world();
    chosen_draft_asked(
        &t,
        REFUSED_TITLE,
        PLAN_BODY,
        &json!({"question": "Tick.", "options": [{"label": TICK}]}),
    );
    // The document the failed keep would have replaced: the console's own,
    // with the `update` of the plan the check refused.
    let file = Home::new(&t.w.home).plan_file(7, ".out");
    let before: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert!(before.get("update").is_some(), "{before}");
    // The sibling `outcome_said` writes and renames: a directory of its name
    // stops the write for any user, which a mode of the directory alone does
    // not when the tests run as root.
    let new = Home::new(&t.w.home).plan_file(7, ".out.new");
    fs::create_dir_all(&new).unwrap();
    let a = t.apply(json!([{"plan_post": 7}]));
    assert!(
        a.log
            .iter()
            .any(|l| l.starts_with("WARN: the refusal of the drafted plan of #7 could not be kept")),
        "{:?}",
        a.log
    );
    assert!(
        a.log
            .iter()
            .any(|l| l.starts_with(&format!("planning #7 asks: {REFUSED}"))),
        "{:?}",
        a.log
    );
    // Nothing of the turn went out: the keep is the first write this branch
    // attempts, and the poll ends on it.
    // The warning names what failed, since the poll's log is the only record
    // of it and the two writes of a keep are diagnosed differently.
    assert!(
        a.log.iter().any(|l| {
            l.starts_with("WARN: the refusal of the drafted plan of #7 could not be kept (plan-7.json.out.new:")
                && l.contains("the next poll tries again")
        }),
        "{:?}",
        a.log
    );
    asks_nothing(&t);
    // The keep made no `.out`: the file still holds what the console wrote, so
    // a later poll reads an outcome and not the draft, and the sibling it could
    // not move into place is gone with the failed write.
    let kept: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(kept, before);
    assert!(kept.get("update").is_some() && kept.get("question").is_some());
    fs::remove_dir(&new).unwrap();
    // The same poll with the two files it can write: the refusal is kept, the
    // question of the turn is asked of the document the refusal left, and the
    // person is left a reply to make rather than the tick that was stopped.
    // `plan_collect` reaches this guard the same way, through `plan_finish`,
    // and ends its turn on it whatever it is asked to post: the case above,
    // where the keep does land, is that route.
    let a = t.apply(json!([{"plan_post": 7}]));
    assert!(!a.log.iter().any(|l| l.starts_with("WARN")), "{:?}", a.log);
    let w = t.writes();
    assert_eq!(
        w.iter()
            .filter(|c| noted(c, Some(7)) && c.contains(REFUSED))
            .count(),
        1,
        "{w:?}"
    );
    asks_without_the_tick(&t);
    assert!(!edited(&w, 7), "{w:?}");
    // The turn's own writes followed the keep: the question, the labels and
    // the record of an asked question.
    assert!(
        changed(
            &w,
            7,
            "--remove-label tehas:planning --add-label tehas:question"
        ),
        "{w:?}"
    );
    assert!(
        w.contains(&"store plan-end 7 --posted".to_string()),
        "{w:?}"
    );
}

#[test]
fn a_chosen_draft_that_passes_the_check_is_written_as_it_was() {
    let mut t = world();
    chosen_draft(&t, PLAN_TITLE, PLAN_BODY);
    let a = t.apply(json!([{"plan_collect": 7}]));
    let w = t.writes();
    // One edit of the issue's own text carries the plan, as it was drafted:
    // the shape of a plan the check lets through, which a refused draft
    // never reaches.
    let edits = w
        .iter()
        .filter(|c| c.starts_with(r#"send {"type":"EditTicket""#))
        .count();
    assert_eq!(edits, 1, "{w:?}");
    assert_eq!(
        edit_of(&w, 7),
        Some((Some(PLAN_TITLE.to_string()), PLAN_BODY.to_string())),
        "{w:?}"
    );
    // A tick writes the plan; it does not approve a cycle, so the labels of
    // planning come off and no `tehas:ready` is added.
    assert!(
        changed(&w, 7, "--remove-label tehas:question --remove-label tehas:planning --remove-label tehas:plan --remove-label needs-human-attention"),
        "{w:?}"
    );
    assert!(
        !w.iter().any(|c| c.contains("--add-label tehas:ready")),
        "{w:?}"
    );
    assert_eq!(
        a.log,
        vec!["planning #7 ended", "done planning #7 turn=2 rc=0"]
    );
}

#[test]
fn a_plan_that_links_an_attachment_the_issue_did_not_asks() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    let link = "https://github.com/user-attachments/assets/abc";
    fs::write(
        t.dir.join("works/tehas-work-plan-7.keep/draft.json"),
        json!({"title": "t", "spec": format!("See {link} there")}).to_string(),
    )
    .unwrap();
    // On the issue now is not approved: an outsider may have put it there.
    reads_issue(&mut t, 7, |i| {
        i.title("s").text(format!("Look: {link}").as_str())
    });
    t.apply(json!([{"plan_collect": 7}]));
    asks(&t);
    // One in the brief was approved with it.
    let mut t = world();
    let mut row = alices_session();
    row["brief"] = json!(format!("# search\n\nLook: {link}\n"));
    clear_plan(&mut t, row);
    fs::write(
        t.dir.join("works/tehas-work-plan-7.keep/draft.json"),
        json!({"title": "t", "spec": format!("See {link} there")}).to_string(),
    )
    .unwrap();
    t.apply(json!([{"plan_collect": 7}]));
    assert!(the_record(&t).exists());
}

#[test]
fn a_tick_on_update_this_issue_starts_nothing() {
    let mut t = world();
    plan_row(&t, alices_session());
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "text": "This issue now holds the plan.", "question": null,
               "update": {"title": "feat: faster search", "body": "## Outcome\n\nFast."}}),
    );
    t.apply(json!([{"plan_collect": 7}]));
    assert!(!t
        .writes()
        .iter()
        .any(|c| c.contains("--add-label tehas:ready")));
    assert!(!the_record(&t).exists());
}

#[test]
fn a_start_spends_the_record_and_one_refused_drops_it() {
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).plan_starts()).unwrap();
    fs::write(the_record(&t), "{}").unwrap();
    let mut s = start_of(7, "approved");
    s["approved_label"] = json!("tehas:plan");
    s["credit"] = json!({"kind": "plan", "issue": 7, "event_id": "LP_7"});
    t.apply(json!([s]));
    assert!(!the_record(&t).exists());
    let w = t.writes();
    let rec = w
        .iter()
        .find(|c| c.starts_with("store approval-record"))
        .unwrap();
    assert!(rec.contains("--how approved --"), "{rec}");
    assert!(rec.contains("--label tehas:plan"), "{rec}");

    fs::write(the_record(&t), "{}").unwrap();
    let off = json!({"issue": 7, "remove": [READY], "fail": "WARN: label change on #7 failed"});
    t.apply(json!([off, {"plan_start_drop": 7}]));
    assert!(!the_record(&t).exists());
}

/// ruling-38: a refused plan's record follows its label shown off. A label
/// change that does not go keeps the record and says so; once a change
/// takes the ready label off, the drop goes.
#[test]
fn a_refused_plans_record_is_kept_until_its_label_is_shown_off() {
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).plan_starts()).unwrap();
    fs::write(the_record(&t), "{}").unwrap();
    t.fail("send", r#""Unmark""#);
    let off = json!({"issue": 7, "remove": [READY], "fail": "WARN: label change on #7 failed"});
    let a = t.apply(json!([off.clone(), {"plan_start_drop": 7}]));
    assert!(the_record(&t).exists());
    assert_eq!(
        a.log.last().map(String::as_str),
        Some(
            format!("WARN: #7: the record of its plan's start is kept until {READY} is shown off")
                .as_str()
        )
    );
    let a = t.apply(json!([{"plan_start_drop": 7}]));
    assert!(the_record(&t).exists(), "{:?}", a.log);
    fs::remove_file(t.dir.join("fail-send")).unwrap();
    t.apply(json!([off, {"plan_start_drop": 7}]));
    assert!(!the_record(&t).exists());
}

#[test]
fn a_new_session_spends_the_record_of_the_old() {
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).plan_starts()).unwrap();
    fs::write(the_record(&t), "{}").unwrap();
    t.apply(json!([first_turn(7)]));
    assert!(!the_record(&t).exists());
}

#[test]
fn a_label_part_that_may_have_been_posted_leaves_its_line() {
    let mut t = world();
    // The first part that comes off.
    t.fail("send", r#"{"type":"Unmark"|maybe"#);
    let a = t.apply(json!([{"plan_end": 7, "say": "Planning session ended by alice."}]));
    assert!(
        a.log
            .iter()
            .any(|l| l.starts_with("WARN: the label change on #7 may have been made")),
        "{:?}",
        a.log
    );
    // The change stopped at that part: nothing more came off.
    let offs = t
        .writes()
        .iter()
        .filter(|c| c.starts_with(r#"send {"type":"Unmark""#))
        .count();
    assert_eq!(offs, 1);
}

#[test]
fn a_label_part_that_failed_leaves_its_line() {
    let mut t = world();
    t.fail("send", r#"{"type":"Unmark""#);
    let a = t.apply(json!([{"plan_end": 7, "say": "Planning session ended by alice."}]));
    assert!(
        a.log
            .iter()
            .any(|l| l.starts_with("WARN: a label change of #7 failed: ")),
        "{:?}",
        a.log
    );
}

#[test]
fn a_session_ended_by_a_person_is_closed_and_said() {
    let mut t = world();
    let a = t.apply(json!([{"plan_end": 7, "say": "Planning session ended by alice."}]));
    assert_eq!(a.log, vec!["planning #7 ended"]);
    let w = t.writes();
    assert!(changed(&w, 7, "--remove-label tehas:question --remove-label tehas:planning --remove-label tehas:plan --remove-label needs-human-attention"), "{:?}", w);
    let end = w.iter().position(|c| c == "store plan-end 7 --close");
    let said = w
        .iter()
        .position(|c| *c == note(7, "Planning session ended by alice."));
    assert!(end.is_some() && end < said, "{w:?}");
    // What the session held is free now: the poll after this one comes at
    // once, and the demand counts the issue (#2708).
    assert!(Home::new(&t.w.home).state(State::DispatchAgain).exists());
    assert!(t.w.asked_again);
    assert_eq!(t.w.plans_ended, vec![7]);
}

#[test]
fn a_session_the_poll_finds_over_is_closed_and_asks_for_the_next_poll() {
    let mut t = world();
    let a = t.apply(json!([{"plan_close": 7, "reason": {"kind": "question-off", "issue": 7}}]));
    assert_eq!(
        a.log,
        vec!["planning #7 ended: its question label was taken off by hand"]
    );
    assert!(t.writes().contains(&"store plan-end 7 --close".to_string()));
    assert!(Home::new(&t.w.home).state(State::DispatchAgain).exists());
    assert_eq!(t.w.plans_ended, vec![7]);
}

#[test]
fn a_session_the_store_would_not_end_is_not_said_to_have_ended() {
    let mut t = world();
    t.fail("store", "plan-end 7 --close");
    let a = t.apply(json!([{"plan_close": 7, "reason": {"kind": "question-off", "issue": 7}}]));
    assert_eq!(a.log.len(), 1, "{:?}", a.log);
    assert!(a.log[0].contains("could not be ended on the state store"));
    assert!(t.w.plans_ended.is_empty());
}

#[test]
fn a_session_the_store_would_not_end_asks_for_no_poll_and_frees_nothing() {
    let mut t = world();
    t.fail("store", "plan-end 7 --close");
    let a = t.apply(json!([{"plan_end": 7, "say": "Planning session ended by alice."}]));
    assert!(
        a.log
            .iter()
            .any(|l| l.contains("could not be ended on the state store")),
        "{:?}",
        a.log
    );
    assert!(!Home::new(&t.w.home).state(State::DispatchAgain).exists());
    assert!(t.w.plans_ended.is_empty());
}

#[test]
fn the_plan_view_is_the_whole_shape_the_analytics_reads() {
    let v = plan_view(
        &json!({"session": "s-1", "turns": 2, "options": ["A"], "pending": false, "failed": false,
        "running": true, "started_at": 1793000000, "comment_id": 55, "lost": false, "by": "alice",
        "label": "tehas:plan", "answers": [{"turn": 2, "by": "mill-bot", "millwright": true}], "filed": [],
        "notes": {"held": [1]}}),
    );
    assert_eq!(
        v,
        json!({"session": "s-1", "turns": 2, "options": ["A"], "pending": false, "failed": false,
        "running": true, "startedAt": "2026-10-26T07:33:20Z", "comment": 55, "by": "alice", "label": "tehas:plan",
        "answers": [{"turn": 2, "by": "mill-bot", "millwright": true}], "held": [1]})
    );
    assert_eq!(plan_view(&json!(null)), json!(null));
}

#[test]
fn a_turns_end_tells_the_analytics_with_the_whole_view_in_a_private_file() {
    let mut t = world();
    t.w.host.analytics = Some(t.dir.join("analytics").to_string_lossy().into_owned());
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan", "running": true, "started_at": 1793000000}),
    );
    turn_ended(&t, 7, "0", json!({"session": "s-1", "text": "Q"}));
    t.apply(json!([{"plan_collect": 7}]));
    let events = fs::read_to_string(t.dir.join("events")).unwrap();
    assert!(events.starts_with("plan 7 --facts "));
    assert!(events.trim_end().ends_with("--rc 0"));
    let facts: Value =
        serde_json::from_str(&fs::read_to_string(t.dir.join("facts.json")).unwrap()).unwrap();
    assert_eq!(facts["running"], true);
    assert_eq!(facts["startedAt"], "2026-10-26T07:33:20Z");
    assert_eq!(facts["turns"], 1);
    assert_eq!(
        fs::read_to_string(t.dir.join("facts.mode")).unwrap().trim(),
        "600"
    );
    assert_eq!(fs::read_dir(t.w.home.join("tmp")).unwrap().count(), 0);
}

#[test]
fn a_turns_end_gives_the_analytics_the_session_in_the_shape_its_record_had() {
    let mut t = world();
    t.w.host.analytics = Some(t.dir.join("analytics").to_string_lossy().into_owned());
    plan_row(
        &t,
        json!({"turns": 1, "session": "s", "pending": false, "failed": false, "running": true,
        "started_at": 1793000000, "by": "alice", "label": "tehas:refine",
        "answers": [{"turn": 2, "by": "alice", "millwright": false}]}),
    );
    turn_ended(&t, 7, "0", json!({"session": "s", "text": "Q"}));
    t.apply(json!([{"plan_collect": 7}]));
    let facts: Value =
        serde_json::from_str(&fs::read_to_string(t.dir.join("facts.json")).unwrap()).unwrap();
    assert_eq!(
        facts,
        json!({"session": "s", "turns": 1, "options": [], "pending": false, "failed": false,
        "running": true, "startedAt": "2026-10-26T07:33:20Z", "by": "alice", "label": "tehas:refine",
        "answers": [{"turn": 2, "by": "alice", "millwright": false}]})
    );
    let events = fs::read_to_string(t.dir.join("events")).unwrap();
    let path = events.split(' ').nth(3).unwrap();
    let name = Path::new(path).file_name().unwrap().to_string_lossy();
    assert!(name.starts_with("analytics-facts."), "{name}");
    assert!(!Path::new(path).exists());
}

#[test]
fn facts_that_cannot_be_written_are_one_warn_line_and_the_program_is_not_called() {
    let mut t = world();
    t.w.host.analytics = Some(t.dir.join("analytics").to_string_lossy().into_owned());
    plan_row(
        &t,
        json!({"turns": 1, "session": "s", "running": true, "started_at": 1793000000}),
    );
    turn_ended(&t, 7, "0", json!({"session": "s", "text": "Q"}));
    fs::write(t.w.home.join("tmp"), "").unwrap();
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert!(a
        .log
        .contains(&"WARN analytics plan: no facts written".to_string()));
    assert!(!t.dir.join("events").exists());
}

#[test]
fn with_no_analytics_program_no_facts_are_made() {
    let mut t = world();
    t.w.host.analytics = None;
    plan_row(
        &t,
        json!({"turns": 1, "session": "s", "running": true, "started_at": 1793000000}),
    );
    turn_ended(&t, 7, "0", json!({"session": "s", "text": "Q"}));
    t.apply(json!([{"plan_collect": 7}]));
    assert!(!t.dir.join("events").exists());
    assert!(!t.dir.join("facts.json").exists());
}

#[test]
fn an_option_labelled_false_is_recorded_as_none() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 0, "session": "", "label": "tehas:plan"}),
    );
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "question": {"options": [{"label": false}, {"label": 3}, "x"]}}),
    );
    t.apply(json!([{"plan_collect": 7}]));
    assert!(t
        .writes()
        .iter()
        .any(|c| c.contains("--option - --option 3 --option - --out")));
}

#[test]
fn a_question_already_posted_is_not_posted_again() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 2, "label": "tehas:plan", "comment_id": 41}),
    );
    fs::write(
        Home::new(&t.w.home).plan_file(7, ".out"),
        json!({"text": "Q"}).to_string(),
    )
    .unwrap();
    assert!(t.apply(json!([{"plan_post": 7}])).log.is_empty());
    let w = t.writes();
    assert!(!w.iter().any(|c| noted(c, None)), "{w:?}");
    assert!(w.contains(&"store plan-end 7 --posted".to_string()));
    // A record the store will not update after the post is said, and the
    // labels wait for the next poll.
    let mut t = world();
    plan_row(&t, json!({"turns": 2, "label": "tehas:plan"}));
    fs::write(
        Home::new(&t.w.home).plan_file(7, ".out"),
        json!({"text": "Q"}).to_string(),
    )
    .unwrap();
    t.fail("store", "question-asked|conflict");
    let a = t.apply(json!([{"plan_post": 7}]));
    assert_eq!(
        a.log,
        vec![
            "WARN: the record of #7 could not be updated after its question was posted (conflict)"
        ]
    );
    assert!(!t
        .writes()
        .iter()
        .any(|c| c.contains("--add-label tehas:question")));
}

#[test]
fn a_plan_is_said_before_its_boxes_and_once() {
    let mut t = world();
    plan_row(&t, json!({"turns": 2, "label": "tehas:plan"}));
    let path = Home::new(&t.w.home).plan_file(7, ".out");
    fs::write(
        &path,
        json!({"text": "The plan.", "question": {"question": "Which?", "options": []}}).to_string(),
    )
    .unwrap();
    // The boxes do not go up: the plan stays said, the next poll adds them.
    t.fail("send", r#"{"type":"Question""#);
    let a = t.apply(json!([{"plan_post": 7}]));
    assert_eq!(
        a.log,
        vec!["WARN: the planning turn of #7 could not be posted; the next poll tries again"]
    );
    let said = |t: &World| {
        t.writes()
            .iter()
            .filter(|c| noted(c, Some(7)) && !asked(c, 7))
            .count()
    };
    assert_eq!(said(&t), 1);
    let kept: Value = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(kept["text"], "");
    assert_eq!(kept["question"]["question"], "Which?");

    fs::remove_file(t.dir.join("fail-send")).unwrap();
    assert!(t.apply(json!([{"plan_post": 7}])).log.is_empty());
    let w = t.writes();
    assert_eq!(said(&t), 1);
    let plan = w.iter().position(|c| noted(c, Some(7)));
    let boxes = w.iter().rposition(|c| asked(c, 7));
    assert!(plan < boxes);
}

#[test]
fn a_plan_not_said_stops_its_boxes_too() {
    let mut t = world();
    plan_row(&t, json!({"turns": 2, "label": "tehas:plan"}));
    fs::write(
        Home::new(&t.w.home).plan_file(7, ".out"),
        json!({"text": "The plan."}).to_string(),
    )
    .unwrap();
    t.fail("send", r#""ticket":{"Number":7},"body""#);
    let a = t.apply(json!([{"plan_post": 7}]));
    assert_eq!(
        a.log,
        vec![
            "WARN: comment on #7 failed",
            "WARN: the planning turn of #7 could not be posted; the next poll tries again"
        ]
    );
    assert!(!t.writes().iter().any(|c| asked(c, 7)));
}

#[test]
fn a_repository_named_issues_is_its_own() {
    let mut t = world();
    t.w.repo = "owner/issues".into();
    reads_links_from(&mut t, "owner/issues");
    plan_row(&t, alices_session());
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "filed": ["https://fake.test/owner/issues/t/5"]}),
    );
    t.apply(json!([{"plan_collect": 7}]));
    let filed = " --filed 5=https://fake.test/owner/issues/t/5";
    assert!(t.writes().iter().any(|c| c.contains(filed)));
}

#[test]
fn more_of_what_q_clean_masks() {
    assert_eq!(
        q_clean("postgres://u:pw@db/x github_pat_abcdefghijklmnopqrst", 100),
        "postgres://u:***@\u{200b}db/x github_pat_***"
    );
    assert_eq!(
        q_clean(
            &format!("{0}.16.0.1 {1}.64.1.2 {2}.254.0.9 8.8.8.8", 172, 100, 169),
            100
        ),
        "[private address] [private address] [private address] 8.8.8.8"
    );
    assert_eq!(
        q_clean("* [ ] a\n  + [x] b\na@b", 100),
        "* ☐ a\n  + ☑ b\na@\u{200b}b"
    );
    assert_eq!(q_clean("äöå", 2), "äö");
}

fn first_turn(n: u64) -> Value {
    json!({"plan_turn": n, "kind": "first", "by": "alice",
        "title": "Make it", "body": "The body.", "log": format!("start planning #{n} (labelled by alice)")})
}

#[test]
fn a_first_turn_writes_its_brief_begins_marks_says_and_starts_its_unit() {
    let mut t = world();
    let a = t.apply(json!([first_turn(7)]));
    assert_eq!(a.exit, None);
    assert_eq!(
        a.log,
        vec![
            "start planning #7 (labelled by alice)",
            "planning #7: turn 1 runs as tehas-plan-7.service"
        ]
    );
    assert_eq!(a.printed, vec!["the status line"]);
    assert_eq!(
        fs::read_to_string(t.dir.join("brief")).unwrap(),
        "# Make it\n\nThe body.\n"
    );
    let w = t.writes();
    assert!(w[0].starts_with("store plan-begin 7 --by alice --label tehas:plan --brief-file "));
    assert!(changed(&w, 7, "--add-label tehas:planning --remove-label tehas:plan --remove-label tehas:question --remove-label needs-human-attention"), "{:?}", w);
    assert!(w.iter().any(|c| note_text(c).contains(
        "(authorized by @alice's `tehas:plan` label). Each turn ends in a comment here."
    )));
    // The unit's script has line ends of its own: the whole log is read.
    let unit = fs::read_to_string(t.dir.join("calls.log")).unwrap();
    assert!(unit.contains("start 7 /bin/bash -c "));
    assert!(unit.contains(" plan-turn "));
    assert!(unit.contains("/logs/dispatch-plan-7.log "));
    assert!(unit.contains("/state/plan-7.json.rc "));
    assert!(unit.contains("/state/plan-7.json.lock /opt/plan 7 --out "));
    assert!(unit.contains("-plan-7.keep --brief "));
    assert!(!unit.contains("--kind"));
}

/// The request as it was approved goes to the turn as a file of its own,
/// beside the brief, where the turn looks for it: the body byte for byte,
/// readable by tehas alone.
#[test]
fn a_first_turn_writes_the_approved_request_beside_its_brief() {
    let mut t = world();
    let body = "The body.  \r\n\r\n```pi-spec v1\n{}\n```\n\n";
    let mut turn = first_turn(7);
    turn["body"] = json!(body);
    t.apply(json!([turn]));
    let unit = fs::read_to_string(t.dir.join("calls.log")).unwrap();
    let at = unit.find(" --brief ").unwrap_or_else(|| panic!("{unit}"));
    let brief: String = unit[at + " --brief ".len()..]
        .split_whitespace()
        .next()
        .unwrap()
        .trim_matches('\'')
        .to_string();
    assert!(brief.contains("/tmp/plan-7.brief."), "{brief}");
    let path = format!("{brief}.original");
    assert_eq!(fs::read_to_string(&path).unwrap(), body);
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    assert!(!unit.contains("--original"), "{unit}");
}

/// The first turn begun on a person's label raises `ticket.acted` once,
/// keyed on the moment the label event says (T11.9). A turn with no label
/// event behind it is the factory asking and raises nothing.
#[test]
fn the_first_turn_begun_on_a_persons_label_raises_its_act() {
    let mut t = world();
    let mut turn = first_turn(7);
    turn["at"] = json!("2026-10-25T09:00:00Z");
    t.apply(json!([turn]));
    let heard = t.heard.lock().unwrap().clone();
    assert_eq!(heard.len(), 1, "{heard:?}");
    let e: tehas_ports::events::Envelope =
        serde_json::from_str(heard[0].strip_prefix("event ").unwrap()).unwrap();
    assert_eq!(e.key.as_str(), "7@Plan@2026-10-25T09:00:00Z");
    let tehas_ports::events::Event::TicketActed(p) = &e.event else {
        panic!("{e:?}")
    };
    assert_eq!(p.act, tehas_ports::Act::Plan);
    assert_eq!(p.by.login.as_str(), "alice");
    // No label event's moment: no act to record.
    let mut t = world();
    t.apply(json!([first_turn(7)]));
    assert!(t.heard.lock().unwrap().is_empty());
}

/// The act is raised by the turn whose mark took the issue (T11.9): a mark
/// that fails raises nothing, and the next poll's turn raises the act once.
#[test]
fn a_turn_whose_mark_fails_raises_nothing_and_the_next_raises_once() {
    let mut t = world();
    let mut turn = first_turn(7);
    turn["at"] = json!("2026-10-25T09:00:00Z");
    t.fail("send", MARK7);
    t.apply(json!([turn.clone()]));
    assert!(t.heard.lock().unwrap().is_empty());
    fs::remove_file(t.dir.join("fail-send")).unwrap();
    t.apply(json!([turn]));
    let heard = t.heard.lock().unwrap().clone();
    assert_eq!(heard.len(), 1, "{heard:?}");
    let e: tehas_ports::events::Envelope =
        serde_json::from_str(heard[0].strip_prefix("event ").unwrap()).unwrap();
    assert_eq!(e.key.as_str(), "7@Plan@2026-10-25T09:00:00Z");
}

#[test]
fn a_first_turn_on_an_epics_approval_says_whose_epic_authorized_it() {
    let mut t = world();
    let mut turn = first_turn(7);
    turn["epic"] = json!(5);
    let a = t.apply(json!([turn]));
    assert_eq!(a.exit, None);
    let w = t.writes();
    assert!(w[0].starts_with("store plan-begin 7 --by alice --label tehas:plan --brief-file "));
    assert!(w.iter().any(|c| note_text(c).contains(
        "(authorized by @alice's `tehas:ready` label on epic #5, which the millwright carried to this sub-issue with `tehas:plan`)."
    )));
}

#[test]
fn a_retry_that_could_not_be_spent_warns_and_the_poll_goes_on() {
    let mut t = world();
    t.fail("store", "park-retry|busy");
    let a = t.apply(json!([{"park_retry": 7}]));
    assert_eq!(
        a.log,
        vec!["WARN: the retry of #7 after a provider outage could not be spent on record (busy)"]
    );
    let tries = t.calls();
    let tries = tries.iter().filter(|c| *c == "store park-retry 7");
    assert_eq!(tries.count(), 1);
    let mut t = world();
    t.fail("store", "park-retry|unparked");
    assert!(t.apply(json!([{"park_retry": 7}])).log.is_empty());
}

#[test]
fn a_turn_the_store_will_not_begin_waits_or_ends_the_poll() {
    let mut t = world();
    t.fail("store", "plan-begin|running");
    let a = t.apply(json!([first_turn(7)]));
    assert_eq!(a.exit, None);
    assert_eq!(
        a.log[1],
        "skip #7: its planning session could not begin: store: running: stub"
    );
    assert_eq!(a.printed, vec!["the status line"]);
    let mut t = world();
    t.fail("store", "plan-begin|busy");
    let a = t.apply(json!([first_turn(7)]));
    assert_eq!(a.exit, Some(1));
    assert_eq!(
        a.log[1],
        "ERROR: could not write the record of #7, not starting a turn (busy)"
    );
    let mut t = world();
    t.fail("store", "plan-begin|absent");
    assert_eq!(t.apply(json!([first_turn(7)])).exit, Some(78));
}

#[test]
fn a_turn_whose_mark_fails_puts_its_record_back() {
    let mut t = world();
    t.fail("send", &marked(7, "tehas:planning", true));
    let a = t.apply(json!([first_turn(7)]));
    assert_eq!(a.exit, Some(1));
    assert_eq!(
        a.log.last().unwrap(),
        "ERROR: could not mark #7 as planning, not starting a turn"
    );
    assert!(t
        .writes()
        .contains(&"store plan-begin 7 --undo".to_string()));
    assert!(!t.calls().iter().any(|c| c.starts_with("start ")));
    assert_eq!(fs::read_dir(t.w.home.join("tmp")).unwrap().count(), 0);
}

#[test]
fn a_turn_that_cannot_be_started_is_finished_as_not_started() {
    let mut t = world();
    t.fail("start", "plan-turn");
    plan_row(&t, json!({"turns": 0, "label": "tehas:plan"}));
    let a = t.apply(json!([first_turn(7)]));
    assert!(a
        .log
        .contains(&"ERROR: could not start the planning turn of #7".to_string()));
    assert!(t
        .writes()
        .iter()
        .any(|c| c.starts_with("store plan-end 7 --turn 1 --outcome not-started")));
}

#[test]
fn a_next_turn_is_given_the_answer_on_record_with_what_was_filed() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 2, "session": "s-1", "label": "tehas:plan"}),
    );
    fs::write(t.dir.join("answered"), json!({"api": 1, "verb": "plan-answer", "ok": true, "planning": {"answer": "Do A.\n",
        "filed": ["https://fake.test/example-owner/example-product/t/9", "https://fake.test/example-owner/example-product/t/9"]}}).to_string()).unwrap();
    fs::create_dir_all(t.dir.join("works")).unwrap();
    fs::write(t.dir.join("works/.tehas-workspaces"), "").unwrap();
    let a = t.apply(
        json!([{"plan_turn": 7, "kind": "next", "answer": "Do A.", "by": "mill-bot", "reply": 55,
        "log": "planning #7 continues (answer from mill-bot, the millwright)"}]),
    );
    assert_eq!(
        a.log,
        vec![
            "planning #7 continues (answer from mill-bot, the millwright)",
            "planning #7: turn 3 runs as tehas-plan-7.service"
        ]
    );
    assert_eq!(fs::read_to_string(t.dir.join("answer")).unwrap(), "Do A.\n");
    let w = t.writes();
    assert!(w.iter().any(|c| c
        .starts_with("store plan-answer 7 --turn 3 --by mill-bot --text-file ")
        && c.ends_with(" --millwright")));
    assert!(changed(&w, 7, "--add-label tehas:planning --remove-label tehas:plan --remove-label tehas:question --remove-label needs-human-attention"));
    let keep = t.dir.join("works/tehas-work-plan-7.keep");
    assert_eq!(fs::read_to_string(keep.join("answer.md")).unwrap(),
        "Already filed in this session: https://fake.test/example-owner/example-product/t/9\n\nDo A.\n");
    let unit = fs::read_to_string(t.dir.join("calls.log")).unwrap();
    assert!(unit.contains(&format!(
        "--session s-1 --answer {}/answer.md --comment 55",
        keep.display()
    )));
    // No comment on a next turn.
    assert!(!w.iter().any(|c| noted(c, None)));
    assert!(!unit.contains("--kind"));
}

#[test]
fn a_session_at_its_limit_of_turns_is_ended() {
    let mut t = world();
    t.w.host.plan_max_turns = 2;
    plan_row(
        &t,
        json!({"turns": 2, "session": "s-1", "label": "tehas:plan"}),
    );
    let a = t.apply(json!([{"plan_turn": 7, "kind": "next", "answer": "x", "by": "alice", "log": "planning #7 continues (answer from alice)"}]));
    assert_eq!(a.log.last().unwrap(), "planning #7 ended");
    assert!(t
        .writes()
        .iter()
        .any(|c| c.contains("This planning session reached its limit of 2 turns and was ended.")));
    assert!(!t.calls().iter().any(|c| c.starts_with("store plan-answer")));
}

/// The world's systemd-run, whose unit takes the turn's lock of issue `n` as
/// `TURN` does, once the poll gives it up, and holds it while the world stands.
fn unit_takes_its_lock(t: &mut World, n: u64) {
    let unit = t.dir.join("unit");
    let lock = Home::new(&t.w.home).plan_file(n, ".lock");
    tehas_core::testing::write_exe(
        &unit,
        format!(
            "#!/bin/bash\nd=$(dirname \"$0\")\n\"$d/start\" \"$@\" || exit\n\
             (flock -w 9 8 || exit; while [ -e \"$d/unit\" ]; do sleep 0.05; done) \\\n\
             8>>'{}' </dev/null >/dev/null 2>&1 &\n",
            lock.display()
        ),
    )
    .unwrap();
    t.w.host.plan_start_cmd = None;
    t.w.host.systemd_run = unit.to_string_lossy().into_owned();
}

/// The turn's lock of issue `n`, held as a turn holds it while it runs.
fn turn_holds_its_lock(t: &World, n: u64) -> fs::File {
    let f = fs::File::create(Home::new(&t.w.home).plan_file(n, ".lock")).unwrap();
    f.lock().unwrap();
    f
}

/// A turn by hand holds the lock: a first turn and a next one each
/// wait with nothing written, no label moved and nothing counted, and the
/// first one starts at the poll after it.
#[test]
fn a_turn_waits_untouched_while_one_by_hand_holds_the_lock() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": crate::read::queue_shapes::PLAN}),
    );
    let by_hand = turn_holds_its_lock(&t, 7);
    for asked in [
        json!([first_turn(7)]),
        json!([{"plan_turn": 7, "kind": "next", "answer": "Do A.", "by": "alice"}]),
    ] {
        let a = t.apply(asked);
        assert_eq!(a.exit, None);
        assert_eq!(
            a.log,
            vec!["planning #7 waits: a turn run by hand holds its lock"]
        );
        assert!(t.writes().iter().all(|c| c.starts_with("status")));
        assert!(!t.dir.join("brief").exists());
    }
    drop(by_hand);
    let a = t.apply(json!([first_turn(7)]));
    assert_eq!(
        a.log.last().unwrap(),
        "planning #7: turn 1 runs as tehas-plan-7.service"
    );
}

/// A turn by hand takes the lock as the poll gives it up, before the unit
/// has it. The unit is refused and that alone counts nothing, parks nothing
/// and takes no label off; once the lock is free a later poll starts the
/// same turn, of a first turn and of a next one.
#[test]
fn a_unit_refused_beside_a_turn_by_hand_runs_its_turn_at_a_later_poll() {
    for first in [true, false] {
        let mut t = world();
        t.w.host.launch_poll = Duration::from_millis(200);
        let row = if first {
            json!({"turns": 0, "running": true, "label": crate::read::queue_shapes::PLAN})
        } else {
            json!({"turns": 1, "running": true, "session": "s-1", "label": crate::read::queue_shapes::PLAN})
        };
        plan_row(&t, row);
        is_planning(&mut t);
        fs::create_dir_all(t.w.home.join("logs")).unwrap();
        fs::create_dir_all(t.dir.join("works")).unwrap();
        fs::write(t.dir.join("works/.tehas-workspaces"), "").unwrap();
        // systemd-run of this world: a turn by hand is there first, then the
        // unit's own script runs as it is given.
        unit_takes_its_lock(&mut t, 7);
        let (by_hand, unit) = (t.w.host.systemd_run.clone(), t.dir.join("unit-refused"));
        tehas_core::testing::write_exe(
            &unit,
            format!(
                "#!/bin/bash\n'{by_hand}' \"$@\"\nwhile flock -n '{}' true; do sleep 0.01; done\n\
                 while [ \"$1\" != env-sh ]; do shift; done\nshift\n\"$@\" </dev/null >/dev/null 2>&1\nexit 0\n",
                Home::new(&t.w.home).plan_file(7, ".lock").display()
            ),
        )
        .unwrap();
        t.w.host.systemd_run = unit.to_string_lossy().into_owned();
        let turn = if first {
            first_turn(7)
        } else {
            json!({"plan_turn": 7, "kind": "next", "answer": "Do A.", "by": "alice"})
        };
        t.apply(json!([turn]));
        let refused = Home::new(&t.w.home).plan_file(7, ".refused");
        assert!(refused.exists(), "the unit was not refused");
        let begun = t.calls();
        assert!(!begun.iter().any(|c| c.starts_with("store plan-end")));

        // The turn by hand ends: its holder goes with the file it waits on.
        fs::rename(t.dir.join("unit"), t.dir.join("unit-later")).unwrap();
        let lock = Home::new(&t.w.home).plan_file(7, ".lock");
        while crate::read::host::held(&lock) {
            std::thread::sleep(Duration::from_millis(10));
        }
        fs::rename(t.dir.join("unit-later"), t.dir.join("unit")).unwrap();
        t.w.host.systemd_run = by_hand;
        let a = t.apply(json!([{"plan_collect": 7}]));
        assert_eq!(a.exit, Some(0));
        assert_eq!(
            a.log,
            vec!["planning #7: its own turn waited and runs now as tehas-plan-7.service"]
        );
        assert!(!refused.exists());
        // The record read, the same command whole in a unit of its own, and
        // nothing else:
        // no end on record, no label moved, no comment.
        let (was, now) = (begun.join("\n"), t.calls()[begun.len()..].join("\n"));
        let unit = &was[was.find("start --user").unwrap()..];
        let unit = &unit[..unit.find("\nstatus").unwrap_or(unit.len())];
        assert!(unit.contains("/opt/plan 7 --out "), "{unit}");
        let rest = now
            .strip_prefix("store plan-show 7\n")
            .and_then(|now| now.strip_prefix(unit))
            .unwrap_or_else(|| panic!("{now}\n--- is not ---\n{unit}"));
        assert!(
            rest.lines()
                .all(|l| l.is_empty() || l.starts_with("status")),
            "{rest}"
        );
    }
}

/// Issue 7 as the site has it while a turn of it is on record.
fn is_planning(t: &mut World) {
    reads_issue(t, 7, |i| i.mark(mark(crate::read::queue_shapes::PLANNING)));
}

/// A world whose first turn of issue 7 was refused the lock, under a release
/// whose program and places are gone, with the file it left.
fn a_turn_waits() -> (World, PathBuf) {
    let mut t = world();
    t.w.host.launch_poll = Duration::from_millis(200);
    plan_row(
        &t,
        json!({"turns": 0, "running": true, "label": crate::read::queue_shapes::PLAN}),
    );
    is_planning(&mut t);
    unit_takes_its_lock(&mut t, 7);
    let left = Home::new(&t.w.home).plan_file(7, ".refused");
    let cmd = "/gone/tehas-cycle pin plan 7 plan 7 --out /gone/out --keep /gone/keep --brief /b/7";
    fs::write(&left, cmd.replace(' ', "\0") + "\0").unwrap();
    (t, left)
}

#[test]
fn a_turn_that_waited_runs_the_program_and_places_of_this_release() {
    let (mut t, left) = a_turn_waits();
    t.w.host.pin_cmd = Some("/new/tehas-cycle".into());
    t.apply(json!([{"plan_collect": 7}]));
    let calls = t.calls().join("\n");
    let out = Home::new(&t.w.home).plan_file(7, ".out");
    let begins = format!(
        "/new/tehas-cycle pin plan 7 plan 7 --out {} --keep ",
        out.display()
    );
    assert!(calls.contains(&begins), "{calls}");
    assert!(calls.contains(" --brief /b/7"), "{calls}");
    assert!(!calls.contains("/gone/"), "{calls}");
    assert!(!left.exists());
}

/// A read-only host puts no mark on, so a missing one is no word of a person;
/// a closed issue still is.
#[test]
fn a_turn_that_waited_on_a_read_only_host_still_runs() {
    for closed in [false, true] {
        let (mut t, left) = a_turn_waits();
        t.w.host.read_only = true;
        reads_issue(&mut t, 7, |i| {
            if closed {
                i.closed(tehas_ports::CloseReason::NotPlanned)
            } else {
                i
            }
        });
        t.apply(json!([{"plan_collect": 7}]));
        let runs = t.calls().iter().any(|c| c.starts_with("start "));
        assert_eq!(runs, !closed);
        assert!(!left.exists());
    }
}

#[test]
fn a_turn_that_waited_and_is_not_wanted_any_more_ends_its_session_and_does_not_run() {
    for (closed, why) in [
        (true, "its issue was closed".to_string()),
        (
            false,
            format!(
                "{} was taken off by hand",
                crate::read::queue_shapes::PLANNING
            ),
        ),
    ] {
        let (mut t, left) = a_turn_waits();
        reads_issue(&mut t, 7, |i| {
            if closed {
                i.closed(tehas_ports::CloseReason::NotPlanned)
            } else {
                i
            }
        });
        let a = t.apply(json!([{"plan_collect": 7}]));
        assert_eq!(
            a.log,
            vec![format!(
                "planning #7 ended: {why} while its turn waited, so the turn does not run"
            )]
        );
        assert_eq!(
            t.writes(),
            ["store plan-show 7", "store plan-end 7 --close"]
        );
        assert!(!t.calls().iter().any(|c| c.starts_with("start ")));
        assert!(!left.exists());
    }
    // A session a person ended after the poll read it: nothing is owed.
    let (mut t, left) = a_turn_waits();
    plan_row(&t, json!({"turns": 0, "running": false, "ended_at": 5}));
    t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(t.writes(), ["store plan-show 7"]);
    assert!(!t.calls().iter().any(|c| c.starts_with("start ")));
    assert!(!left.exists());
}

/// A turn that ends as taken back while it waited for its token failed at
/// nothing: its session ends and its mark comes off, no person is asked for
/// and the issue is told nothing. While the mark cannot be written the status
/// stays for the next poll.
#[test]
fn a_turn_taken_back_while_it_waited_for_its_token_ends_its_session_quietly() {
    let word = crate::read::queue_shapes::PLANNING;
    let mut t = world();
    plan_row(&t, json!({"turns": 0, "running": true, "label": PLAN}));
    is_planning(&mut t);
    let rc = tehas_core::exit::plan::WITHDRAWN.to_string();
    turn_ended(&t, 7, &rc, json!({}));
    let ports = t.w.ports.take();
    let a = t.apply(json!([{"plan_collect": 7}]));
    let kept = format!("could not take {word} off #7, so its session is not ended yet");
    assert!(a.log.last().unwrap().contains(&kept), "{:?}", a.log);
    assert_eq!(t.writes(), ["store plan-show 7"]);
    assert!(Home::new(&t.w.home).plan_file(7, ".rc").exists());

    t.w.ports = ports;
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(
        a.log,
        ["planning #7 ended: it was taken back while its turn waited for a token, so the turn does not run"]
    );
    let w = t.writes();
    assert_eq!(
        w[1..],
        [
            "store plan-show 7".to_string(),
            marked(7, word, false),
            "store plan-end 7 --close".to_string()
        ]
    );
    assert!(!Home::new(&t.w.home).plan_file(7, ".rc").exists());
}

/// A turn that ends as one that may run later ran nothing: its unit leaves the
/// command and no status, and a later poll runs the same turn, with nothing
/// counted, no label moved and nothing said.
#[test]
fn a_turn_held_after_its_wait_for_a_token_runs_at_a_later_poll() {
    let mut t = world();
    plan_row(&t, json!({"turns": 0, "running": true, "label": PLAN}));
    is_planning(&mut t);
    fs::create_dir_all(t.w.home.join("logs")).unwrap();
    fs::create_dir_all(t.dir.join("works")).unwrap();
    fs::write(t.dir.join("works/.tehas-workspaces"), "").unwrap();
    let ran = t.dir.join("ran");
    let turn = t.dir.join("turn");
    let later = tehas_core::exit::plan::BUSY;
    tehas_core::testing::write_exe(
        &turn,
        format!(
            "#!/bin/bash\necho \"$*\" >>'{0}'\n[ $(wc -l <'{0}') -gt 1 ] || exit {later}\nexit 2\n",
            ran.display()
        ),
    )
    .unwrap();
    // systemd-run of this world: the unit's own script, run to its end.
    let unit = t.dir.join("unit-whole");
    tehas_core::testing::write_exe(
        &unit,
        "#!/bin/bash\nwhile [ \"$1\" != env-sh ]; do shift; done; shift\n\"$@\" </dev/null >/dev/null 2>&1\nexit 0\n",
    )
    .unwrap();
    t.w.host.plan_cmd = vec![turn.to_string_lossy().into_owned()];
    t.w.host.plan_start_cmd = None;
    t.w.host.systemd_run = unit.to_string_lossy().into_owned();
    let (left, rc) = (
        Home::new(&t.w.home).plan_file(7, ".refused"),
        Home::new(&t.w.home).plan_file(7, ".rc"),
    );
    let a = t.apply(json!([first_turn(7)]));
    assert!(
        left.exists(),
        "not kept for later: {:?} {:?}",
        a.log,
        t.calls()
    );
    assert!(!rc.exists(), "a turn that ran nothing left a status");
    let begun = t.writes().len();
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(
        a.log,
        ["planning #7: its own turn waited and runs now as tehas-plan-7.service"]
    );
    let since = t.writes()[begun..].to_vec();
    assert!(
        since
            .iter()
            .all(|c| c == "store plan-show 7" || c.starts_with("status")),
        "{since:?}"
    );
    let ran = fs::read_to_string(ran).unwrap();
    let ran: Vec<&str> = ran.lines().collect();
    assert_eq!(ran.len(), 2, "{ran:?}");
    assert_eq!(ran[0], ran[1]);
    // The end it has now is one of a turn that ran.
    assert!(!left.exists());
    assert_eq!(fs::read_to_string(rc).unwrap(), "2\n");
}

#[test]
fn a_turn_that_waited_and_cannot_start_now_waits_for_the_next_poll() {
    // Its issue cannot be read, then its unit cannot be started.
    for unread in [true, false] {
        let (mut t, left) = a_turn_waits();
        let kept = fs::read(&left).unwrap();
        let line = if unread {
            reads_faulty(&mut t, tehas_ports::fake::TicketsOp::Several);
            "WARN: #7 could not be read, so its planning turn still waits; the next poll tries again"
        } else {
            t.w.host.systemd_run = "/gone/systemd-run".into();
            "ERROR: could not start the planning turn of #7 that waits; the next poll tries again"
        };
        let a = t.apply(json!([{"plan_collect": 7}]));
        assert_eq!(a.log, vec![line]);
        assert_eq!(t.writes(), ["store plan-show 7"]);
        assert_eq!(fs::read(&left).unwrap(), kept);
    }
}

/// While the poll prepares a turn it holds the lock itself: no turn by hand
/// begins between its look and its unit. The command an older turn left is
/// gone before the new one is on record.
#[test]
fn the_poll_holds_the_turns_lock_until_its_unit_starts() {
    let mut t = world();
    let lock = Home::new(&t.w.home).plan_file(7, ".lock");
    let real = t.w.calls.store.clone();
    let probe = t.dir.join("store-probe");
    let old = Home::new(&t.w.home).plan_file(7, ".refused");
    fs::write(&old, "/old\0--brief\0/old/brief\0").unwrap();
    tehas_core::testing::write_exe(
        &probe,
        format!(
            "#!/bin/bash\nflock -n '{0}' true && echo free >>'{1}'\n[ \"$1\" = journal-open ] || [ ! -e '{2}' ] || echo old >>'{1}'\nexec '{real}' \"$@\"\n",
            lock.display(),
            t.dir.join("free").display(),
            old.display()
        ),
    )
    .unwrap();
    t.w.calls.store = probe.to_string_lossy().into_owned();
    t.apply(json!([first_turn(7)]));
    assert!(t.writes().iter().any(|c| c.starts_with("store plan-begin")));
    let free = fs::read_to_string(t.dir.join("free")).unwrap_or_default();
    assert_eq!(free, "");
    // Started, the unit finds it free.
    assert!(matches!(
        tehas_core::lock::probe(&lock),
        tehas_core::lock::Probe::Free
    ));
}

#[test]
fn a_first_turns_brief_is_private_and_its_unit_goes_to_systemd_run() {
    let mut t = world();
    // The wait for the unit's lock is the thing under test, not its length.
    t.w.host.launch_poll = Duration::from_millis(200);
    unit_takes_its_lock(&mut t, 7);
    let a = t.apply(json!([first_turn(7)]));
    assert_eq!(
        a.log.last().unwrap(),
        "planning #7: turn 1 runs as tehas-plan-7.service"
    );
    assert_eq!(
        fs::read_to_string(t.dir.join("brief.mode")).unwrap().trim(),
        "600"
    );
    let log = fs::read_to_string(t.dir.join("calls.log")).unwrap();
    assert!(log.contains("start --user --quiet --collect --unit tehas-plan-7 -p RuntimeMaxSec=4500 /bin/bash -c [ ! -r \"$HOME/tehas/env.sh\" ] || . \"$HOME/tehas/env.sh\"; exec \"$@\" env-sh /bin/bash -c log=$1"));
}

#[test]
fn a_unit_whose_turn_never_begins_is_finished_as_not_started() {
    let mut t = world();
    t.w.host.launch_poll = Duration::from_millis(1);
    t.w.host.plan_start_cmd = None;
    plan_row(&t, json!({"turns": 0, "label": "tehas:plan"}));
    // systemd-run takes the unit, but its turn neither locks nor ends.
    let a = t.apply(json!([first_turn(7)]));
    assert!(a
        .log
        .contains(&"ERROR: could not start the planning turn of #7".to_string()));
    assert!(!a.log.iter().any(|l| l.contains("runs as tehas-plan-7")));
    assert!(t
        .writes()
        .iter()
        .any(|c| c.starts_with("store plan-end 7 --turn 1 --outcome not-started")));
}

#[test]
fn a_turn_runs_from_its_own_copy_of_the_code_when_the_host_has_one() {
    let mut t = world();
    t.w.host.launch_poll = Duration::from_millis(200);
    t.w.host.pin_cmd = Some("/opt/tehas-cycle".into());
    unit_takes_its_lock(&mut t, 7);
    t.apply(json!([first_turn(7)]));
    let log = fs::read_to_string(t.dir.join("calls.log")).unwrap();
    assert!(
        log.contains(".lock /opt/tehas-cycle pin plan 7 plan 7 --out "),
        "{log}"
    );
}

#[test]
fn a_next_turn_from_a_person_and_one_the_store_refuses() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan"}),
    );
    fs::create_dir_all(t.dir.join("works")).unwrap();
    fs::write(t.dir.join("works/.tehas-workspaces"), "").unwrap();
    t.apply(json!([{"plan_turn": 7, "kind": "next", "answer": "Do A.", "by": "alice", "log": "planning #7 continues (answer from alice)"}]));
    assert!(t.writes().iter().any(|c| c
        .starts_with("store plan-answer 7 --turn 2 --by alice --text-file ")
        && !c.contains("--millwright")));
    assert_eq!(
        fs::read_to_string(t.dir.join("works/tehas-work-plan-7.keep/answer.md")).unwrap(),
        "Do A.\n"
    );
    // An answer the store will not take waits, and the status still runs.
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan"}),
    );
    t.fail("store", "plan-answer|turn");
    let a = t
        .apply(json!([{"plan_turn": 7, "kind": "next", "answer": "x", "by": "alice", "log": "l"}]));
    assert_eq!(a.exit, None);
    assert_eq!(
        a.log[1],
        "skip #7: the answer could not begin a turn: store: turn: stub"
    );
    assert_eq!(a.printed, vec!["the status line"]);
    assert_eq!(fs::read_dir(t.w.home.join("tmp")).unwrap().count(), 0);
}

#[test]
fn a_next_turn_names_the_path_it_could_not_make_or_write() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan"}),
    );
    let works = t.dir.join("works");
    fs::create_dir_all(&works).unwrap();
    fs::write(works.join(".tehas-workspaces"), "").unwrap();
    let keep = works.join("tehas-work-plan-7.keep");
    fs::write(&keep, "a file").unwrap();
    let a = t
        .apply(json!([{"plan_turn": 7, "kind": "next", "answer": "x", "by": "alice", "log": "l"}]));
    assert_eq!(a.exit, Some(1));
    let made = format!("ERROR: could not make {} (", keep.display());
    assert!(a.log.iter().any(|l| l.starts_with(&made)), "{:?}", a.log);
    assert_eq!(
        a.log.last().unwrap(),
        "ERROR: could not make the keep directory of #7, not starting a turn"
    );
    // The keep directory made, but the answer cannot be written in it.
    let mut t2 = world();
    plan_row(
        &t2,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan"}),
    );
    let works2 = t2.dir.join("works");
    fs::create_dir_all(works2.join("tehas-work-plan-7.keep/answer.md")).unwrap();
    fs::write(works2.join(".tehas-workspaces"), "").unwrap();
    let a = t2
        .apply(json!([{"plan_turn": 7, "kind": "next", "answer": "x", "by": "alice", "log": "l"}]));
    assert_eq!(a.exit, Some(1));
    let wrote = format!(
        "ERROR: could not write the answer for #7 to {} (",
        works2.join("tehas-work-plan-7.keep/answer.md").display()
    );
    let last = a.log.last().unwrap();
    assert!(
        last.starts_with(&wrote) && last.ends_with("), not starting a turn"),
        "{last}"
    );
    assert!(!a.log.iter().any(|l| l.starts_with("ERROR: could not make")));
    assert!(!t2
        .calls()
        .iter()
        .any(|c| c.contains("--add-label tehas:planning")));
}

#[test]
fn a_next_turn_in_a_directory_tehas_did_not_make_starts_nothing() {
    let mut t = world();
    plan_row(
        &t,
        json!({"turns": 1, "session": "s-1", "label": "tehas:plan"}),
    );
    fs::create_dir_all(t.dir.join("works")).unwrap();
    let a = t
        .apply(json!([{"plan_turn": 7, "kind": "next", "answer": "x", "by": "alice", "log": "l"}]));
    assert_eq!(a.exit, Some(1));
    assert!(a
        .log
        .iter()
        .any(|l| l.ends_with("works exists and was not made by tehas, not touching it")));
    assert_eq!(
        a.log.last().unwrap(),
        "ERROR: could not make the keep directory of #7, not starting a turn"
    );
    assert!(t
        .writes()
        .contains(&"store plan-answer 7 --turn 2 --undo".to_string()));
    assert!(!t
        .calls()
        .iter()
        .any(|c| c.contains("--add-label tehas:planning")));
}

fn gates(n: u64, running: Value) -> Value {
    json!([{"units": n}, {"index_gate": running}, start_of(n, "label")])
}

#[test]
fn a_unit_systemd_cannot_load_ends_the_poll_before_any_mark() {
    let mut t = world();
    t.w.host.start_cmd = None;
    t.w.host.systemctl = t.dir.join("systemctl").to_string_lossy().into_owned();
    fs::write(t.dir.join("loadstate"), "not-found\n").unwrap();
    let a = t.apply(gates(7, json!([3])));
    assert_eq!(a.exit, Some(1));
    assert_eq!(a.log, vec!["ERROR: systemd cannot load tehas-cycle@.service (LoadState: not-found): run install.sh and its units step, and run tehas dispatch as the tehas user's own session"]);
    assert!(!t
        .calls()
        .iter()
        .any(|c| *c == marked(7, "tehas:running", true)));
    // With a start command of its own, systemd is not asked.
    let mut t = world();
    fs::write(t.dir.join("loadstate"), "not-found\n").unwrap();
    let a = t.apply(gates(7, json!([])));
    assert!(!a.log.iter().any(|l| l.contains("systemd cannot load")));
    assert!(!t.calls().iter().any(|c| c.contains("LoadState")));
}

#[test]
fn a_running_cycle_leaves_the_index_alone_and_the_start_refreshes_the_checkout() {
    let mut t = world();
    // The cycles counted are the locks held when the gate runs.
    let cycles = Home::new(&t.w.home).cycles_dir();
    fs::create_dir_all(&cycles).unwrap();
    let held: Vec<fs::File> = [3, 5]
        .iter()
        .map(|n| {
            let f = fs::File::create(cycles.join(format!("{n}.lock"))).unwrap();
            f.lock().unwrap();
            f
        })
        .collect();
    let a = t.apply(gates(7, json!([])));
    drop(held);
    assert_eq!(a.exit, None);
    assert_eq!(
        a.log[0],
        "the code index stays as it is: a cycle is running on #3, #5"
    );
    let git: Vec<String> = t
        .calls()
        .into_iter()
        .filter(|c| c.starts_with("git ") && !c.ends_with(" --version"))
        .collect();
    let co = t.w.host.checkout.clone();
    let pins = tehas_core::git_pins::PINS.join(" ");
    assert_eq!(
        git,
        vec![
            format!("git -C {co} {pins} status --porcelain --untracked-files=no"),
            format!("git -C {co} {pins} checkout -q main"),
            format!("git -C {co} {pins} fetch -q origin"),
            format!("git -C {co} {pins} merge -q --ff-only origin/main"),
        ]
    );
}

#[test]
fn cycles_that_cannot_be_listed_leave_the_index_alone() {
    let mut t = world();
    // A file where the directory should be: the listing fails, and a cycle
    // may be running.
    fs::create_dir_all(Home::new(&t.w.home).state_dir()).unwrap();
    fs::write(Home::new(&t.w.home).cycles_dir(), "").unwrap();
    let a = t.apply(gates(7, json!([])));
    assert_eq!(a.exit, None);
    assert_eq!(
        a.log[0],
        "the code index stays as it is: state/cycles cannot be listed, so a cycle may be running"
    );
    assert!(!t.calls().iter().any(|c| c.contains("tehas-index")));
}

#[test]
fn a_dirty_checkout_keeps_its_branch_and_a_failed_fetch_is_said() {
    let mut t = world();
    fs::write(t.dir.join("dirty"), " M src/x\n").unwrap();
    t.fail("git", " fetch ");
    let a = t.apply(gates(7, json!([3])));
    let co = t.w.host.checkout.clone();
    assert!(a.log.contains(&format!(
        "WARN: {co} has uncommitted changes, leaving its branch alone"
    )));
    assert!(a
        .log
        .contains(&format!("WARN: could not fast-forward {co}")));
    assert!(!t.calls().iter().any(|c| c.contains("checkout -q main")));
}

/// A helper of the fetch may stay behind it with the streams it was given.
#[test]
fn a_program_that_a_fetch_leaves_running_does_not_hold_the_poll() {
    let mut t = world();
    let git = t.dir.join("git-that-leaves-one");
    let text = "#!/bin/sh\ncase \" $* \" in\n\
        *' --version '*) echo 'git version 2.53.0' ;;\n\
        *' fetch '*) setsid sleep 60 &\n echo $! >\"${0%/*}/left\" ;;\nesac\n";
    tehas_core::testing::write_exe(&git, text).unwrap();
    t.w.host.git = git.display().to_string();
    let began = std::time::Instant::now();
    let a = t.apply(gates(7, json!([])));
    let took = began.elapsed();
    let left = fs::read_to_string(t.dir.join("left")).unwrap();
    let there = std::process::Command::new("kill")
        .arg(left.trim())
        .status()
        .unwrap();
    assert!(there.success(), "nothing was left running");
    assert!(took < Duration::from_secs(50), "{took:?}");
    assert!(
        !a.log.iter().any(|l| l.contains("fast-forward")),
        "{:?}",
        a.log
    );
}

#[test]
fn a_busy_index_holds_the_starts_with_0() {
    let mut t = world();
    real_units(&mut t);
    fs::write(t.dir.join("activestate"), "activating\n").unwrap();
    let a = t.apply(gates(7, json!([])));
    assert_eq!(a.exit, Some(0));
    assert_eq!(
        a.log.last().unwrap(),
        "holding: the cycles wait for the code index, which tehas-index.service is refreshing"
    );
    assert!(!t
        .calls()
        .iter()
        .any(|c| *c == marked(7, "tehas:running", true)));
}

#[test]
fn a_due_index_is_launched_and_holds_and_one_that_ran_lets_the_starts_go() {
    let mut t = world();
    t.w.host.systemctl = t.dir.join("systemctl").to_string_lossy().into_owned();
    let a = t.apply(gates(7, json!([])));
    assert_eq!(a.exit, Some(0));
    assert_eq!(a.log.last().unwrap(), "holding: the code index is refreshed first, as tehas-index.service; the cycles start on the poll after it");
    let log = fs::read_to_string(t.dir.join("calls.log")).unwrap();
    assert!(log.contains("start /bin/bash -c log=$1 rc=$2 again=$3; shift 3;"));
    assert!(log.contains("/opt/index --before-cycle"));
    // A launcher that ran the index to its end: its report, and the starts.
    let mut t = world();
    t.w.host.systemctl = t.dir.join("systemctl").to_string_lossy().into_owned();
    let script = t.dir.join("index-start");
    tehas_core::testing::write_exe(
        &script,
        format!(
            "#!/bin/sh\necho 1 >{}\n",
            Home::new(&t.w.home).state(State::CodeIndexRc).display()
        ),
    )
    .unwrap();
    t.w.host.index_start_cmd = Some(script.to_string_lossy().into_owned());
    fs::write(Home::new(&t.w.home).state(State::DispatchAgain), "").unwrap();
    let a = t.apply(gates(7, json!([])));
    assert_eq!(a.exit, None);
    assert!(a
        .log
        .iter()
        .any(|l| l.starts_with("WARN: the code index was not refreshed, see ")));
    assert!(!Home::new(&t.w.home).state(State::DispatchAgain).exists());
    assert!(t
        .calls()
        .iter()
        .any(|c| *c == marked(7, "tehas:running", true)));
    // A session this poll ended asked for the next poll too, and keeps it.
    let mut t = world();
    t.w.host.systemctl = t.dir.join("systemctl").to_string_lossy().into_owned();
    let script = t.dir.join("index-start");
    tehas_core::testing::write_exe(
        &script,
        format!(
            "#!/bin/sh\necho 1 >{}\n",
            Home::new(&t.w.home).state(State::CodeIndexRc).display()
        ),
    )
    .unwrap();
    t.w.host.index_start_cmd = Some(script.to_string_lossy().into_owned());
    let mut actions =
        vec![json!({"plan_close": 9, "reason": {"kind": "question-off", "issue": 9}})];
    actions.extend(gates(7, json!([])).as_array().unwrap().iter().cloned());
    let a = t.apply(Value::Array(actions));
    assert_eq!(a.exit, None);
    assert!(Home::new(&t.w.home).state(State::DispatchAgain).exists());
}

#[test]
fn a_current_index_lets_the_starts_go() {
    let mut t = world();
    t.w.host.systemctl = t.dir.join("systemctl").to_string_lossy().into_owned();
    let state = Home::new(&t.w.home).state_dir();
    fs::create_dir_all(state.join("index")).unwrap();
    fs::write(state.join("index.json"), r#"{"commit":"abc1234"}"#).unwrap();
    fs::write(state.join("index/code.db"), "x").unwrap();
    let a = t.apply(gates(7, json!([])));
    assert_eq!(a.exit, None);
    assert!(t
        .calls()
        .iter()
        .any(|c| *c == marked(7, "tehas:running", true)));
    // The start does not fetch a second time.
    assert_eq!(
        t.calls()
            .iter()
            .filter(|c| c.contains(" fetch -q origin"))
            .count(),
        1
    );
}

#[test]
fn a_planning_turn_refreshes_the_checkout_before_its_unit() {
    let mut t = world();
    t.apply(json!([first_turn(7)]));
    let c = t.calls();
    let fetch = c
        .iter()
        .position(|l| l.contains(" fetch -q origin"))
        .unwrap();
    let unit = c
        .iter()
        .position(|l| l.starts_with("start 7 /bin/bash"))
        .unwrap();
    assert!(fetch < unit);
}

#[test]
fn an_index_that_failed_at_the_tip_is_not_launched_again() {
    let mut t = world();
    t.w.host.systemctl = t.dir.join("systemctl").to_string_lossy().into_owned();
    // tehas index writes the commit with its line end.
    fs::write(
        Home::new(&t.w.home).state(State::CodeIndexFailed),
        "abc1234\n",
    )
    .unwrap();
    let a = t.apply(gates(7, json!([])));
    assert_eq!(a.exit, None);
    assert!(!fs::read_to_string(t.dir.join("calls.log"))
        .unwrap()
        .contains("--before-cycle"));
    assert!(t
        .calls()
        .iter()
        .any(|c| *c == marked(7, "tehas:running", true)));
}

#[test]
fn an_index_that_holds_its_lock_holds_the_starts() {
    let mut t = world();
    let lock = fs::File::create(Home::new(&t.w.home).state(State::CodeIndexLock)).unwrap();
    lock.lock().unwrap();
    let a = t.apply(gates(7, json!([])));
    assert_eq!(a.exit, Some(0));
    assert_eq!(
        a.log.last().unwrap(),
        "holding: the cycles wait for the code index, which tehas-index.service is refreshing"
    );
}

#[test]
fn a_planning_turns_refresh_does_not_stand_in_for_a_starts() {
    let mut t = world();
    // The waits for the start's record, the stopped lock and the launched
    // unit are the thing under test, not their length.
    t.w.host.start_wait = Duration::from_millis(200);
    t.w.host.lock_poll = Duration::from_millis(200);
    t.w.host.launch_poll = Duration::from_millis(200);
    t.apply(json!([first_turn(7)]));
    t.apply(json!([start_of(8, "approved")]));
    assert_eq!(
        t.calls()
            .iter()
            .filter(|c| c.contains(" fetch -q origin"))
            .count(),
        2
    );
}

/// The open rows of the store, `actions`: what `journal-open` answers, and
/// what `journal-record` does beside them. For each row that a mark or an edit
/// waits for, `holds` has the front of that write as the call has it, and the
/// answer that names the row.
fn left_open(t: &World, actions: Value) {
    let of = |a: &Value| {
        let mut write = a.pointer("/args/write")?.clone();
        if a.pointer("/args/repo")?.as_str() != Some(t.w.repo.as_str()) {
            return None;
        }
        let other = match write["type"].as_str()? {
            "Mark" => "Unmark",
            "Unmark" => "Mark",
            "EditTicket" => "EditTicket",
            _ => return None,
        };
        write["type"] = json!(other);
        // As the call spells it, its members in the type's own order.
        let mut front = match serde_json::from_value::<Write>(write.clone()) {
            Ok(write) => serde_json::to_string(&write).unwrap(),
            Err(_) => return None,
        };
        if other == "EditTicket" {
            front =
                json!({"type": other, "value": {"ticket": write["value"]["ticket"]}}).to_string();
            front.truncate(front.len() - 2);
        }
        let said = a.pointer("/evidence/ended").and_then(Value::as_i64);
        let ended = tehas_core::journal::settle::ended_of(a["attempted_at"].as_i64()?, said);
        let held = json!({"held": {"action": a["id"], "ended": ended}, "api": 1,
            "verb": "journal-record", "ok": true});
        Some(format!("{front}|{held}\n"))
    };
    let holds: String = actions.as_array().unwrap().iter().filter_map(of).collect();
    fs::write(t.dir.join("holds"), holds).unwrap();
    fs::write(
        t.dir.join("open"),
        json!({"api": 1, "verb": "journal-open", "ok": true, "actions": actions}).to_string(),
    )
    .unwrap();
}

fn settled(t: &World) -> Vec<String> {
    t.calls()
        .into_iter()
        .filter(|c| c.starts_with("store journal-settle"))
        .collect()
}

/// An open label-add row of the journal, aimed at its issue and asking its
/// label: `state` 'intended' carries no attempted time, as the store leaves
/// it. A row that wants a read of its write carries `args.write`, as the
/// send of the ports keeps it; these rows name none, and ask for no read.
fn open_label_add(id: u64, issue: u64, state: &str) -> Value {
    let mut row = json!({"id": id, "kind": "label-add", "issue": issue, "state": state,
        "intended_at": 990});
    if state != "intended" {
        row["attempted_at"] = json!(991);
    }
    row
}

#[test]
fn a_poll_the_store_would_not_begin_still_settles_the_journal_it_holds() {
    // The row names the writes a poll makes. Reading the journal, and
    // settling what it holds, need no row: an answer with no time must not
    // stop them, only the writes.
    let mut t = world();
    t.w.poll_at = 0;
    fs::write(
        t.dir.join("poll-begin"),
        r#"{"api":1,"verb":"poll-begin","ok":true}"#,
    )
    .unwrap();
    left_open(&t, json!([open_label_add(3, 7, "intended")]));
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    assert_eq!(
        log,
        vec!["journal: action 3 (label-add on #7, 10s old) is closed, for nothing records an attempt: look at https://fake.test/fake/project/t/7 to see whether it is there; this poll decides it again"]
    );
    assert_eq!(
        settled(&t),
        vec!["store journal-settle --action 3 --never-sent"]
    );
}

#[test]
fn a_poll_begin_answer_without_a_time_makes_no_write() {
    // The row's time is what every record names. An answer without one is a
    // store that cannot begin the row: the write is not made under 0.
    let mut t = world();
    t.w.poll_at = 0;
    fs::write(
        t.dir.join("poll-begin"),
        r#"{"api":1,"verb":"poll-begin","ok":true}"#,
    )
    .unwrap();
    let a = t.apply(json!([label()]));
    assert_eq!(
        a.log,
        vec!["WARN: the state store began no poll row, so no write was made"]
    );
    // Neither the label nor the comment of the action: a gh call would be a
    // write made under no row. The begin of the row is all it asked for.
    assert_eq!(t.writes(), vec!["store poll-begin"], "{:#?}", t.writes());
    // Once for the first write, and no more: poll_at stays 0, so a second
    // begin would mean the poll went on writing.
    let c = t.calls();
    assert_eq!(
        c.iter()
            .filter(|l| l.starts_with("store poll-begin"))
            .count(),
        1
    );
    assert!(!c.iter().any(|l| l.contains("--poll 0")));
}

#[test]
fn a_poll_begin_answer_with_a_time_that_is_not_a_number_makes_no_write() {
    let mut t = world();
    t.w.poll_at = 0;
    fs::write(
        t.dir.join("poll-begin"),
        r#"{"api":1,"verb":"poll-begin","ok":true,"at":"x"}"#,
    )
    .unwrap();
    let a = t.apply(json!([label()]));
    assert_eq!(
        a.log,
        vec!["WARN: the state store began no poll row, so no write was made"]
    );
    // writes(): the gh and docker calls plus the row's begin, so this holds
    // the write back and asks for the row once.
    assert_eq!(t.writes(), vec!["store poll-begin"]);
    assert!(!t.calls().iter().any(|l| l.contains("--poll 0")));
}

#[test]
fn a_poll_begin_answer_with_a_time_of_zero_or_below_makes_no_write() {
    for at in ["0", "-5"] {
        let mut t = world();
        t.w.poll_at = 0;
        fs::write(
            t.dir.join("poll-begin"),
            format!(r#"{{"api":1,"verb":"poll-begin","ok":true,"at":{at}}}"#),
        )
        .unwrap();
        let a = t.apply(json!([label()]));
        assert_eq!(
            a.log,
            vec!["WARN: the state store began no poll row, so no write was made"],
            "at {at}"
        );
        // The write refused before the row was begun: no gh call, and the
        // begin of the row is the only store write of the poll.
        assert_eq!(t.writes(), vec!["store poll-begin"], "at {at}");
        assert!(!t.calls().iter().any(|l| l.contains("--poll 0")), "at {at}");
    }
}

#[test]
fn a_poll_whose_row_the_store_would_not_begin_says_it_once() {
    // Two actions, each with a label and a comment: no write is made, and the
    // poll logs the refusal once and not once per write or per action. The
    // store is asked for the row once per action, since a refused answer
    // leaves no row for the next write of the same action to name.
    let mut t = world();
    t.w.poll_at = 0;
    fs::write(
        t.dir.join("poll-begin"),
        r#"{"api":1,"verb":"poll-begin","ok":true}"#,
    )
    .unwrap();
    let one = |n: u64| {
        json!({"issue": n, "remove": ["tehas:ready"], "add": ["needs-human-attention"],
            "fail": "WARN: label change failed",
            "log": format!("clear #{n}: done"), "say": "Tehas took it off."})
    };
    let a = t.apply(json!([one(7), one(8)]));
    assert_eq!(
        a.log,
        vec!["WARN: the state store began no poll row, so no write was made"]
    );
    // Two asks, one per action: the label of each is refused and its comment
    // never asked for. No record, and the denied recorder stayed silent.
    assert_eq!(t.writes(), vec!["store poll-begin", "store poll-begin"]);
    assert!(!t.calls().iter().any(|l| l.starts_with("store journal-")));
    t.denied_nothing();
    assert_eq!(t.w.poll_at, 0);
}

#[test]
fn the_first_write_begins_the_poll_row_once_and_records_under_it() {
    let mut t = world();
    t.w.poll_at = 0;
    let a = t.apply(json!([label()]));
    assert_eq!(a.log, vec!["clear #7: done"]);
    let c = t.calls();
    assert_eq!(
        c.iter()
            .filter(|l| l.starts_with("store poll-begin"))
            .count(),
        1
    );
    assert_eq!(t.w.poll_at, 2000);
    // The two parts of the label change and the note: one row, named each
    // time, never 0.
    let polls: Vec<&String> = c
        .iter()
        .filter(|l| l.starts_with("store journal-record"))
        .collect();
    assert_eq!(polls.len(), 3);
    assert!(polls.iter().all(|l| l.contains("--poll 2000")));
}

#[test]
fn a_journal_the_store_would_not_answer_is_not_read_as_an_empty_one() {
    // journal_open says None, not an empty list: a poll that skips the work of
    // a journal holding nothing must still do it when the read failed.
    let mut t = world();
    // The stub's way of refusing a verb: a line naming its word, then exit 1.
    fs::write(t.dir.join("fail-store"), "journal-open|busy\n").unwrap();
    let mut log = Vec::new();
    assert!(t.w.journal_open(&mut log).is_none());
    assert_eq!(
        log,
        ["WARN: the journal's open actions could not be read (busy), so this poll writes nothing to the code host: one of them may be a write that got no answer; the next poll tries again"]
    );
    assert!(settled(&t).is_empty());
}

/// A question of before 2.0 asked again: its text a note of the tickets
/// port with the question's marker typed beside it, recorded by the note's
/// id; a stop with nothing to ask takes its label off as a mark, and posts
/// nothing.
#[test]
fn a_reask_posts_a_typed_question_and_takes_its_label_off_as_a_mark() {
    use tehas_core::question::{q_render, q_typed, Kind};
    let mut t = world();
    let out = json!({"question": {"question": "Adopt?", "options": [{"label": "Adopt all"}]}});
    let body = q_render(Kind::Plan, 7, 1, &out, "");
    let a = t.apply(
        json!([{"reask": 7, "kind": "plan", "old": "2101", "old_body": "Adopt?",
        "body": body, "offers": ""}]),
    );
    let (text, markers) = q_typed(&body, 7).unwrap();
    let w = t.writes();
    assert!(w.contains(&note_marked(7, &text, markers)), "{w:?}");
    assert!(
        w.contains(&"store question-asked 7 --id 4001 --kind plan".to_string()),
        "{w:?}"
    );
    assert!(
        a.log
            .iter()
            .any(|l| l.starts_with("asked #7's question again")),
        "{:?}",
        a.log
    );

    let mut t = world();
    let closed = json!({"reask": 7, "kind": "park", "old": "2101", "old_body": "Stopped.",
        "body": null, "offers": "", "unlabel": crate::decide::retry::ASKS[0]});
    let a = t.apply(json!([closed]));
    let w = t.writes();
    let label = closed["unlabel"].as_str().unwrap();
    assert!(w.contains(&marked(7, label, false)), "{w:?}");
    assert!(!w.iter().any(|c| noted(c, None)), "{w:?}");
    assert!(
        !a.log
            .iter()
            .any(|l| l.contains("label could not be taken off")),
        "{:?}",
        a.log
    );
    // A mark the site refuses is said, and the re-ask still ends.
    let mut t = world();
    t.fail("send", r#""type":"Unmark""#);
    let a = t.apply(json!([closed]));
    assert!(
        a.log
            .iter()
            .any(|l| l.starts_with("WARN: the question's label could not be taken off #7")),
        "{:?}",
        a.log
    );
}

/// A question's sum of before T4.7 adopted (the lead's ruling): one store
/// call with the sum of its comment as read now and of its visible text,
/// one INFO line, and nothing written to the code host. A comment changed
/// since it was posted keeps no sum, with its own INFO line; one with no
/// visible text is asked without one. A row the store left as it was says
/// nothing; a store that cannot say is a WARN, and the next poll tries
/// again.
#[test]
fn an_old_sum_is_adopted_in_the_store_alone() {
    let (posted, sum) = ("e".repeat(64), "d".repeat(64));
    let adopt = json!([{"adopt": 7, "id": "2101", "posted": posted, "sum": sum}]);
    let mut t = world();
    let a = t.apply(adopt.clone());
    let w = t.writes();
    assert_eq!(
        w,
        [format!(
            "store question-adopt 7 --id 2101 --posted-sha {posted} --body-sha {sum}"
        )],
        "{w:?}"
    );
    assert!(
        a.log
            .iter()
            .any(|l| l
                .starts_with("INFO: the question of #7 (comment 2101) had its sum of before 2.0")),
        "{:?}",
        a.log
    );
    let mut t = world();
    fs::write(
        t.dir.join("adopted"),
        r#"{"api":1,"verb":"question-adopt","ok":true,"issue":7,"adopted":true,"summed":false}"#,
    )
    .unwrap();
    let a = t.apply(json!([{"adopt": 7, "id": "2101", "posted": posted, "sum": null}]));
    let w = t.writes();
    assert_eq!(
        w,
        [format!(
            "store question-adopt 7 --id 2101 --posted-sha {posted}"
        )],
        "{w:?}"
    );
    assert_eq!(
        a.log,
        ["INFO: the question of #7 (comment 2101) had its sum of before 2.0, and its comment changed since it was posted; it is kept with no sum, not asked again, and its answer read as it is"],
    );
    let mut t = world();
    fs::write(
        t.dir.join("adopted"),
        r#"{"api":1,"verb":"question-adopt","ok":true,"issue":7,"adopted":false,"summed":false}"#,
    )
    .unwrap();
    let a = t.apply(adopt.clone());
    assert!(a.log.is_empty(), "{:?}", a.log);
    let mut t = world();
    t.fail("store", "question-adopt");
    let a = t.apply(adopt);
    assert!(
        a.log
            .iter()
            .any(|l| l
                .starts_with("WARN: the sum of the question of #7 could not be adopted (busy)")),
        "{:?}",
        a.log
    );
}

#[test]
fn a_malformed_open_action_is_left_open_and_reads_nothing() {
    // None of the three fields may be stood in for by 0: it would settle an
    // unknown row, read issue 0 for ever, or open the comment window at the
    // epoch and call an old comment of the same text the evidence.
    let mut t = world();
    let mut no_issue = open_label_add(4, 7, "attempted");
    no_issue.as_object_mut().unwrap().remove("issue");
    let mut no_time = open_label_add(5, 7, "attempted");
    no_time
        .as_object_mut()
        .unwrap()
        .insert("attempted_at".into(), Value::Null);
    let mut string_id = open_label_add(6, 7, "attempted");
    string_id
        .as_object_mut()
        .unwrap()
        .insert("id".into(), json!("6"));
    // A row whose kind is not text names no kind at all: the line says so
    // with an empty one, and the row is held to have no time until it says
    // it was attempted. 'intended' stands in for the state it should have.
    let mut numeric_kind = open_label_add(8, 7, "intended");
    numeric_kind
        .as_object_mut()
        .unwrap()
        .insert("kind".into(), json!(12));
    // A row whose state is not text is not 'intended', so a time is asked of
    // it: the WARN says so, and the row is left open with no read made of it
    // at all. The site answers a read of its issue with the mark these rows
    // want, so were the guard to let one through it would be settled from
    // that read.
    let mut numeric_state = open_label_add(10, 7, "intended");
    numeric_state
        .as_object_mut()
        .unwrap()
        .insert("state".into(), json!(7));
    // A state that is a number is held to the same rule, and the line names
    // neither its state nor anything else of it.
    let mut numeric_state_and_time = open_label_add(11, 7, "intended");
    numeric_state_and_time
        .as_object_mut()
        .unwrap()
        .insert("state".into(), json!(10));
    left_open(
        &t,
        json!([
            no_issue,
            no_time,
            string_id,
            numeric_kind,
            numeric_state,
            numeric_state_and_time
        ]),
    );
    // The site answers a read of issue 7 with the mark the rows want, so a
    // row that fell through the guard would be settled from it.
    let site = reads_watch(&mut t, &ports_world());
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    let want = [
        "WARN: the journal's attempted action label-add is malformed (issue is not a positive integer; id 4). Look at ",
        "WARN: the journal's attempted action label-add is malformed (attempted_at is not a positive integer; id 5, #7). Look at ",
        "WARN: the journal's attempted action label-add is malformed (id is not a positive integer; #7); it is left open",
        // A kind that is not text names nothing in the line, and a state of
        // 'intended' is still asked for no time, so the row is well formed
        // and abandoned by the read it does not make.
        "journal: action 8 ( on #7, 10s old) is closed, for nothing records an attempt: look at https://fake.test/fake/project/t/7 to see whether it is there; this poll decides it again",
        // A state that is not text is not 'intended', so the row is malformed
        // without a time: a text 'intended' beside it would have been settled
        // with none.
        "WARN: the journal's  action label-add is malformed (attempted_at is not a positive integer; id 10, #7). Look at ",
        // A state that is a number is held to the same rule, and is named by
        // nothing at all in the line.
        "WARN: the journal's  action label-add is malformed (attempted_at is not a positive integer; id 11, #7). Look at ",
    ];
    assert_eq!(log.len(), want.len(), "{log:?}");
    for (line, want) in log.iter().zip(want) {
        assert!(line.starts_with(want), "{line}");
    }
    // Nothing of a malformed row was read or settled: an arm of the guard
    // that let one through would have read its issue, and the site answers a
    // read with the mark these rows want, so a read of either would settle
    // it. The only row settled is the intended one whose kind is not text:
    // it is well formed. Those with a number are marked for a person.
    let mark = |id: u64| format!("store journal-settle --action {id} --for-person");
    let done = "store journal-settle --action 8 --never-sent".to_string();
    assert_eq!(settled(&t), [mark(4), mark(5), done, mark(10), mark(11)]);
    assert!(
        site.asked().is_empty(),
        "a malformed action was read: {:?}",
        site.asked()
    );
}

#[test]
fn an_intended_action_is_asked_for_no_time() {
    // What only this says: the guard must let an intended row with no time
    // through, and not ask it for one. The rows of the two states, and the
    // reads each one makes, are the ones the older test settles.
    let mut t = world();
    left_open(&t, json!([open_label_add(3, 7, "intended")]));
    // The site is watched: a row the guard let through as well formed makes
    // no read of it, so its `asked` log must stay empty.
    let site = reads_watch(&mut t, &ports_world());
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    assert_eq!(log, vec![
        "journal: action 3 (label-add on #7, 10s old) is closed, for nothing records an attempt: look at https://fake.test/fake/project/t/7 to see whether it is there; this poll decides it again",
    ]);
    assert_eq!(
        settled(&t),
        ["store journal-settle --action 3 --never-sent"]
    );
    assert!(
        site.asked().is_empty(),
        "an intended action was read: {:?}",
        site.asked()
    );
}

/// A row intended by a clock that was ahead is closed at once: it does not
/// wait until that time comes. One of this minute waits.
#[test]
fn an_intended_row_of_a_clock_that_was_ahead_is_closed() {
    let now = tehas_core::time::now();
    for (at, closed) in [(now + 3600, 1), (now, 0)] {
        let mut t = world();
        let mut row = open_label_add(3, 7, "intended");
        row["intended_at"] = json!(at);
        left_open(&t, json!([row]));
        t.w.settle(now, &mut Vec::new());
        let never = "store journal-settle --action 3 --never-sent";
        assert_eq!(settled(&t), vec![never; closed], "{at}");
    }
}

/// T4.4: a row `Journal::send` recorded keeps its write, not argv. Under a
/// 1.x word it would read as done with nothing checked, so it is read by its
/// write and never by gh: one whose write cannot be read stays open, neither
/// settled nor read; one never attempted made no call and is abandoned as
/// any other.
#[test]
fn a_write_row_of_the_ports_is_never_settled_by_a_1x_read() {
    let words = [
        "label-add",
        "label-remove",
        "comment-post",
        "comment-edit",
        "issue-edit",
        "sub-issue-add",
        "issue-close",
    ];
    for (i, kind) in words.iter().enumerate() {
        let mut t = world();
        // Issue 7 of the ports' fake, running: a read of it would tell the
        // rows of these kinds a story none of their writes asks. A row of
        // the ports is read by its write alone, and a write no rule knows is
        // never read at all.
        let site = reads_watch(&mut t, &ports_world());
        let id = i as u64 + 3;
        left_open(
            &t,
            json!([
                {"id": id, "kind": kind, "issue": 7, "state": "unknown", "intended_at": 990,
                 "attempted_at": 991, "args": {"repo": "r", "write": {"type": "Mark", "value": {}}}},
                {"id": 99, "kind": kind, "issue": 7, "state": "intended", "intended_at": 990,
                 "args": {"repo": "r", "write": {"type": "Mark", "value": {}}}}
            ]),
        );
        let mut log = Vec::new();
        t.w.settle(1000, &mut log);
        assert!(log[0].starts_with(&format!("WARN: the journal's action {id} ({kind} on #7, 10s old) waits for a person: no read of this release tells of a write of its kind. Look at ")), "{log:?}");
        assert_eq!(
            settled(&t),
            [
                format!("store journal-settle --action {id} --for-person"),
                "store journal-settle --action 99 --never-sent".to_string()
            ],
            "{kind}"
        );
        assert!(site.asked().is_empty(), "{kind}: the site was read");
    }
}

/// Issue 7 of the ports' fake, running.
fn ports_world() -> tehas_ports::fake::World {
    tehas_ports::fake::World::new().ticket(7, |t| t.mark(running()))
}

fn running() -> tehas_ports::Mark {
    tehas_ports::Mark::State(tehas_ports::State::Running)
}

/// The factory's handles of a fake site holding `world`, as the wiring makes
/// them of GitHub's.
fn handles(world: &tehas_ports::fake::World) -> Handles {
    site_handles(&tehas_ports::fake::FakeSite::new(world))
}

/// The factory's handles of any site, as the wiring makes them.
fn site_handles(site: &impl tehas_ports::Site) -> Handles {
    use tehas_ports::{Actor, Caller, Scope};
    let (by, c) = (Actor::Ours(Scope::Full), Caller::new("poll"));
    Handles {
        writes: Box::new(tehas_ports::Writer {
            tickets: site.ticket_writes(&by, c).unwrap(),
            blueprints: site.blueprint_writes(&by, c).unwrap(),
            code_host: site.code_host_writes(&by, c).unwrap(),
        }),
        tickets: site.tickets(&by, c).unwrap(),
        blueprints: site.blueprints(&by, c).unwrap(),
        code_host: site.code_host(&by, c).unwrap(),
        board: site.board(&by, c).unwrap(),
    }
}

/// An open row of the ports on issue 7, left `unknown` by a send, keeping
/// its write as the journal keeps it.
macro_rules! open_write {
    ($id:expr, $kind:expr, $write:expr) => {
        json!({"id": $id, "kind": $kind, "issue": 7, "state": "unknown", "intended_at": 990,
               "attempted_at": 991, "args": {"repo": "r", "write": $write}})
    };
}

/// What `journal-open` says of a lost call: how many seconds ago it was
/// attempted, how many ago it ended, where the row says so, and whether the
/// same write went again.
struct LostCall {
    attempted: i64,
    ended: Option<i64>,
    again: bool,
}

fn ended(ago: i64) -> LostCall {
    LostCall {
        attempted: ago + 5,
        ended: Some(ago),
        again: false,
    }
}

/// What one poll's settle logs of the lost `write`, and the settles it asks.
fn one_settle(t: &mut World, write: &Write, call: LostCall) -> (Vec<String>, Vec<String>) {
    settle_at(t, write, call, tehas_core::time::now())
}

/// `one_settle` of a call counted from `now`: two polls of one row give the
/// same.
fn settle_at(t: &mut World, write: &Write, call: LostCall, now: i64) -> (Vec<String>, Vec<String>) {
    let had = settled(t).len();
    let mut row = open_write!(3, "comment-post", tehas_core::journal::kept(write).unwrap());
    row["attempted_at"] = json!(now - call.attempted);
    if let Some(ago) = call.ended {
        row["evidence"] = json!({ "ended": now - ago });
    }
    if call.again {
        row["again"] = json!(true);
    }
    left_open(t, json!([row]));
    t.w.looked.clear();
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    (log, settled(t).split_off(had))
}

/// The text of issue 7 as `site` has it now.
fn text_of_7(site: &tehas_ports::fake::World) -> String {
    let one = std::num::NonZeroU32::new(1).unwrap();
    let mut h = handles(site);
    let t = h
        .tickets
        .ticket(&ticket_7(), tehas_ports::Depth::Last { notes: one }, None);
    t.unwrap().text
}

/// Issue 7 with the text a plan is made from, and alice, who may edit it.
fn planned_site() -> tehas_ports::fake::World {
    tehas_ports::fake::World::new()
        .with_account(
            "alice",
            tehas_ports::AccountKind::Person,
            tehas_ports::Standing::Write,
        )
        .ticket(7, |t| t.title("Old").text("Old."))
}

/// A claim whose send made no write, for its own row could not be read,
/// settles no row of another write, though the mark is there.
#[test]
fn a_claim_settles_no_other_writes_row() {
    let site = tehas_ports::fake::World::new()
        .ticket(7, |t| t.mark(mark(RUNNING)))
        .ticket(8, |t| t);
    let faulty = tehas_ports::fake::Faulty::new(tehas_ports::fake::FakeSite::new(&site)).on(
        tehas_ports::fake::Op::Tickets(tehas_ports::fake::TicketsOp::Note),
        tehas_ports::fake::Fault::TimeoutMaybe { applied: false },
    );
    let mut t = world();
    t.w.ports = Some(site_handles(&faulty));
    let on = Write::Mark {
        ticket: ticket_7(),
        mark: mark(RUNNING),
    };
    let key = looked_key(7, &json!(tehas_core::journal::kept(&on).unwrap()));
    t.w.looked.insert(key, Looked::Unread("no read".into()));
    let a = t.apply(json!([{"issue": 8, "say": "One."}, start_of(7, "approved")]));
    let settles = settled(&t);
    assert!(
        settles
            .iter()
            .any(|s| s.contains("--action 1 --result unknown")),
        "{settles:?} {:?}",
        a.log
    );
    // The claim sent nothing: row 2 is its take-off of the ready mark.
    assert!(!settles.iter().any(|s| s.contains("--action 1 --result ok")));
}

/// A poll that cannot read the open rows sends nothing, and says so: one of
/// them may be the very write.
#[test]
fn a_poll_that_cannot_read_the_open_rows_writes_nothing() {
    let mut t = world();
    let site = tehas_ports::fake::World::new().ticket(7, |t| t);
    t.w.ports = Some(handles(&site));
    t.fail("store", "journal-open");
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    assert!(
        log[0].contains("so this poll writes nothing to the code host"),
        "{log:?}"
    );
    let on = Write::Mark {
        ticket: ticket_7(),
        mark: running(),
    };
    assert_eq!(t.w.send(7, &on), Wrote::Unrecorded);
    t.apply(json!([{"issue": 7, "say": "One."}]));
    assert!(site.wrote().is_empty());
}

/// A row on record and not yet attempted may be of a writer that is slow
/// between the two: a poll leaves it for the length of a call.
#[test]
fn a_row_just_intended_is_not_closed_under_its_writer() {
    let mut t = world();
    let now = tehas_core::time::now();
    let mut row = open_label_add(3, 7, "intended");
    row["intended_at"] = json!(now - 5);
    left_open(&t, json!([row]));
    let mut log = Vec::new();
    t.w.settle(now, &mut log);
    assert_eq!(settled(&t), Vec::<String>::new(), "{log:?}");
}

/// A lost write is not found by its mark alone: a person may have put the
/// same mark on. Its row stays open for the settle time all the same, or a
/// later write of ours takes the mark off, and the lost one, still under way,
/// puts it back for good.
#[test]
fn a_persons_own_mark_does_not_settle_a_lost_mark_that_may_still_land() {
    use tehas_ports::fake::{Fault, Faulty, Op, TicketsOp};
    let site = tehas_ports::fake::World::new().ticket(7, |t| t);
    let lost = Faulty::new(tehas_ports::fake::FakeSite::new(&site))
        .on(
            Op::Tickets(TicketsOp::Mark),
            Fault::TimeoutMaybe { applied: false },
        )
        .times(1);
    let mut t = world();
    t.w.ports = Some(site_handles(&lost));
    let (ticket, mark) = (ticket_7(), mark(NHA));
    let on = Write::Mark {
        ticket: ticket.clone(),
        mark: mark.clone(),
    };
    let off = Write::Unmark { ticket, mark };
    // The poll's mark gets no answer: the site has not made it yet.
    assert!(matches!(t.w.send(7, &on), Wrote::Unknown(..)));
    // A person puts the same mark on by hand.
    let mut hand = handles(&site).writes;
    hand.send(&on, &tehas_ports::NoBlobs).unwrap();
    // The next poll, well inside the settle time of 60 seconds.
    let now = tehas_core::time::now();
    let mut row = open_write!(1, "label-add", tehas_core::journal::kept(&on).unwrap());
    row["args"]["repo"] = json!(t.w.repo.clone());
    row["attempted_at"] = json!(now - 10);
    row["evidence"] = json!({ "ended": now - 5 });
    left_open(&t, json!([row]));
    let had = settled(&t).len();
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    let settles = settled(&t).split_off(had);
    // As the store has it: a row settled is open no more.
    if settles.iter().any(|s| s.contains("--action 1 --result ok")) {
        left_open(&t, json!([]));
    }
    t.w.looked.clear();
    let undo = t.w.send(7, &off);
    // The lost mark lands now, late.
    hand.send(&on, &tehas_ports::NoBlobs).unwrap();
    let one = handles(&site).tickets.several(&[ticket_7()]).pop().unwrap();
    let back = one.1.unwrap().marks.contains(&self::mark(NHA));
    assert!(
        !(matches!(undo, Wrote::Done(_)) && back),
        "the mark was taken off and the lost write put it back: {settles:?} {log:?}"
    );
}

/// A plan goes over the text it was made from and no other: a lost edit is
/// not sent again beside its open row, and once a person changed the text the
/// session ends with a word to them, their text as they left it.
#[test]
fn a_plan_never_goes_over_a_persons_edit() {
    let site = planned_site();
    let mut t = world();
    t.w.ports = Some(handles(&site));
    assert!(t.w.plan_over_keep(7, "Old", "Old."));
    let sent = |site: &tehas_ports::fake::World| {
        let all = site.wrote();
        all.iter()
            .filter(|w| matches!(w.what, Write::EditTicket { .. }))
            .count()
    };
    let since = {
        let mut h = handles(&site);
        let one = h.tickets.several(&[ticket_7()]).pop().unwrap().1;
        one.unwrap().revision
    };
    let edit = Write::EditTicket {
        ticket: ticket_7(),
        title: Some("New".into()),
        text: Some(Body::Text("The plan.".into())),
        markers: tehas_ports::MarkerEdit::default(),
        since,
    };
    let mut row = open_write!(3, "issue-edit", tehas_core::journal::kept(&edit).unwrap());
    row["args"]["repo"] = json!(t.w.repo.clone());
    left_open(&t, json!([row]));
    site.add_comment(7, "alice", "A word.").unwrap();
    let mut log = Vec::new();
    assert!(!t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log
    ));
    assert_eq!(sent(&site), 0, "{log:?}");
    assert!(log[0].contains("may still land until"), "{log:?}");

    left_open(&t, json!([]));
    site.edit_elsewhere(&ticket_7(), "Old, and my own line.", "alice");
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    assert_eq!(sent(&site), 0, "{log:?}");
    assert_eq!(text_of_7(&site), "Old, and my own line.");
    assert!(
        log.iter().any(|l| l.contains("is not written over it")),
        "{log:?}"
    );
}

/// The text as the plan's session met it: the plan is written, though a
/// comment moved the issue's revision.
#[test]
fn a_plan_is_written_over_the_text_it_was_made_from() {
    let site = planned_site();
    let mut t = world();
    t.w.ports = Some(handles(&site));
    assert!(t.w.plan_over_keep(7, "Old", "Old."));
    site.add_comment(7, "alice", "A word.").unwrap();
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    assert_eq!(text_of_7(&site), "The plan.", "{log:?}");
}

/// The edits of issue 7 the site was sent.
fn edits_of(site: &tehas_ports::fake::World) -> usize {
    let all = site.wrote();
    all.iter()
        .filter(|w| matches!(w.what, Write::EditTicket { .. }))
        .count()
}

/// The notes on issue 7, joined.
fn notes_of(site: &tehas_ports::fake::World) -> String {
    let all = site.wrote();
    all.iter()
        .filter_map(|w| match &w.what {
            Write::TicketNote {
                body: Body::Text(b),
                ..
            } => Some(b.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n---\n")
}

/// A plan written, and the issue read back after it through `faulty`, with a
/// start kept for it: what the poll logged and whether issue 7 is ready.
fn read_back_case(
    faulty: tehas_ports::fake::Faulty<tehas_ports::fake::FakeSite>,
    body: &str,
) -> (World, Vec<String>) {
    let mut t = world();
    t.w.ports = Some(site_handles(&faulty));
    assert!(t.w.plan_over_keep(7, "Old", "Old."));
    let said = plan::Said {
        text: "Done.",
        replaced: "<details><summary>The text it replaced</summary>\n\n> Old.\n\n</details>",
    };
    let start = json!({"by": "alice", "sum": "s", "event": "e1"});
    let mut log = Vec::new();
    t.w.plan_update(7, "New", body, &said, Some(&start), &mut log);
    (t, log)
}

fn is_ready(site: &tehas_ports::fake::World) -> bool {
    let one = handles(site).tickets.several(&[ticket_7()]).pop().unwrap();
    one.1.unwrap().marks.contains(&mark(READY))
}

/// A plan that reads back as it was written goes on to its start.
#[test]
fn a_plan_that_reads_back_whole_starts() {
    use tehas_ports::fake::{FakeSite, Faulty};
    let site = planned_site();
    let (_t, log) = read_back_case(Faulty::new(FakeSite::new(&site)), "The plan.");
    assert_eq!(text_of_7(&site), "The plan.", "{log:?}");
    assert!(is_ready(&site), "{log:?}");
    assert!(notes_of(&site).contains("Done."), "{log:?}");
}

/// A write the issue holds only part of is no plan: nothing starts, it is not
/// written again, and the person is given the text it replaced.
#[test]
fn a_cut_write_is_no_plan_and_is_not_written_again() {
    use tehas_ports::fake::{FakeSite, Faulty, Op, TicketsOp};
    let site = planned_site();
    let faulty = Faulty::new(FakeSite::new(&site)).when(
        Op::Tickets(TicketsOp::Ticket),
        2,
        |w: &tehas_ports::fake::World| w.edit_elsewhere(&ticket_7(), "The pl", "alice"),
    );
    let (mut t, log) = read_back_case(faulty, "The plan.");
    assert!(
        log.iter().any(|l| l.contains("less than was written")),
        "{log:?}"
    );
    assert!(!is_ready(&site), "{log:?}");
    let notes = notes_of(&site);
    assert!(notes.contains("the write was cut"), "{notes}");
    assert!(notes.contains("> Old."), "{notes}");
    assert_eq!(edits_of(&site), 1);
    // A later poll of the same outcome writes nothing again.
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    assert_eq!(edits_of(&site), 1, "{log:?}");
    assert_eq!(text_of_7(&site), "The pl");
}

/// A person who edits the issue between the write and its read-back is told
/// apart from a cut write, and their text is never written over.
#[test]
fn an_edit_between_the_write_and_its_read_back_is_left_alone() {
    use tehas_ports::fake::{FakeSite, Faulty, Op, TicketsOp};
    let site = planned_site();
    let faulty = Faulty::new(FakeSite::new(&site)).when(
        Op::Tickets(TicketsOp::Ticket),
        2,
        |w: &tehas_ports::fake::World| {
            w.edit_elsewhere(&ticket_7(), "The plan, and my own line.", "alice")
        },
    );
    let (mut t, log) = read_back_case(faulty, "The plan.");
    assert!(log.iter().any(|l| l.contains("edited between")), "{log:?}");
    assert!(!log.iter().any(|l| l.contains("less than")), "{log:?}");
    assert!(!is_ready(&site), "{log:?}");
    let notes = notes_of(&site);
    assert!(notes.contains("That edit is left as it is"), "{notes}");
    assert!(!notes.contains("the write was cut"), "{notes}");
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    assert_eq!(edits_of(&site), 1, "{log:?}");
    assert_eq!(text_of_7(&site), "The plan, and my own line.");
}

/// An issue that cannot be read after the write holds no plan anyone knows
/// of: nothing starts, and the replaced text is given.
#[test]
fn an_issue_that_cannot_be_read_back_is_no_plan() {
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
    let site = planned_site();
    let faulty = Faulty::new(FakeSite::new(&site))
        .on(Op::Tickets(TicketsOp::Ticket), Fault::Timeout)
        .after(1);
    let (_t, log) = read_back_case(faulty, "The plan.");
    assert!(
        log.iter().any(|l| l.contains("could not be read back")),
        "{log:?}"
    );
    assert!(!is_ready(&site), "{log:?}");
    let notes = notes_of(&site);
    assert!(notes.contains("could not read the issue back"), "{notes}");
    assert!(notes.contains("> Old."), "{notes}");
    assert_eq!(edits_of(&site), 1);
}

/// A plan whose request block does not match its hash on the issue is no
/// plan, though the issue holds it as written.
#[test]
fn a_request_block_that_does_not_hold_its_hash_is_no_plan() {
    use tehas_ports::fake::{FakeSite, Faulty};
    let site = planned_site();
    let zeros = "0".repeat(64);
    let body = format!("````pi-original v1 id=req-7-1 sha256={zeros}\nOld.\n````\n\nThe plan.");
    let (_t, log) = read_back_case(Faulty::new(FakeSite::new(&site)), &body);
    assert!(
        log.iter().any(|l| l.contains("does not name it")),
        "{log:?}"
    );
    assert!(!is_ready(&site), "{log:?}");
    assert_eq!(edits_of(&site), 1);
}

/// A poll that stopped after the write, before its read-back was on record,
/// never starts a cut plan: `.over` holds the plan's sum, the issue a cut of it.
#[test]
fn a_stop_before_the_read_back_never_starts_a_cut_plan() {
    use tehas_ports::fake::{FakeSite, Faulty};
    let site = planned_site();
    let mut t = world();
    t.w.ports = Some(site_handles(&Faulty::new(FakeSite::new(&site))));
    site.edit_elsewhere(&ticket_7(), "The pl", "alice");
    let sum = tehas_core::sum::sha256_hex("New\nThe plan.".as_bytes());
    fs::write(t.w.st(7, ".over"), sum).unwrap();
    let said = plan::Said {
        text: "This issue now holds the plan.",
        replaced: "> Old.",
    };
    let start = json!({"by": "alice", "sum": "s", "event": "e1"});
    let mut log = Vec::new();
    t.w.plan_update(7, "New", "The plan.", &said, Some(&start), &mut log);
    assert!(!is_ready(&site), "READY: {log:?} {}", notes_of(&site));
}

/// A write that got no answer and landed whole, whose request block does not
/// hold its hash, is read back like any other and never starts.
#[test]
fn a_landed_write_of_no_answer_with_a_broken_block_never_starts() {
    use tehas_ports::fake::{FakeSite, Faulty};
    let site = planned_site();
    let mut t = world();
    t.w.ports = Some(site_handles(&Faulty::new(FakeSite::new(&site))));
    let zeros = "0".repeat(64);
    let body = format!("````pi-original v1 id=req-7-1 sha256={zeros}\nOld.\n````\n\nThe plan.");
    assert!(t.w.plan_over_keep(7, "Old", "Old."));
    let kept = fs::read_to_string(t.w.st(7, ".over")).unwrap();
    fs::write(t.w.st(7, ".over"), format!("{kept}\nsent")).unwrap();
    // It landed, title and text, though nobody was told.
    let mut h = site_handles(&FakeSite::new(&site));
    let now = h
        .tickets
        .ticket(
            &ticket_7(),
            tehas_ports::Depth::Last {
                notes: std::num::NonZeroU32::new(1).unwrap(),
            },
            None,
        )
        .unwrap();
    h.writes
        .send(
            &Write::EditTicket {
                ticket: ticket_7(),
                title: Some("New".into()),
                text: Some(Body::Text(body.clone())),
                markers: tehas_ports::MarkerEdit::default(),
                since: now.digest.revision.clone(),
            },
            &tehas_ports::NoBlobs,
        )
        .unwrap();
    let start = json!({"by": "alice", "sum": "s", "event": "e1"});
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        &body,
        &plan::Said::of("Done."),
        Some(&start),
        &mut log,
    );
    assert!(!is_ready(&site), "READY: {log:?} {}", notes_of(&site));
}

/// A plan with no open points does not lose the sentence that the mask
/// changed the request it was given.
#[test]
fn a_plan_with_no_open_points_keeps_the_sentence_that_the_mask_changed_the_request() {
    let mut t = world();
    clear_plan(&mut t, alices_session());
    fs::write(Home::new(&t.w.home).plan_file(7, ".out"), json!({"session": "s-2", "text": "Drafted.\n\nTehas masked a part of the request.", "clear": true,
        "question": {"question": "Tick.", "options": [{"label": TICK}]}}).to_string()).unwrap();
    t.apply(json!([{"plan_collect": 7}]));
    let w = t.writes();
    assert!(w.iter().any(|c| c.contains("no open points")), "{w:?}");
    assert!(
        w.iter().any(|c| c.contains("Tehas masked a part")),
        "LOST: {w:?}"
    );
}

/// The edit was done, and the read after it still gives the text from before
/// the write: no person is named, the write is said not to be seen, nothing
/// starts and nothing is written again; the person is told to plan anew from
/// the issue as it is.
#[test]
fn a_read_back_that_still_gives_the_old_text_says_the_write_is_not_seen() {
    let mut t = world();
    reads_issue(&mut t, 7, |i| i.title("Old").text("Old."));
    // The site's answer to the edit is done, and its reads do not see it.
    *t.mirror.lock().unwrap_or_else(|e| e.into_inner()) = None;
    assert!(t.w.plan_over_keep(7, "Old", "Old."));
    let said = plan::Said {
        text: "Done.",
        replaced: "> Old.",
    };
    let start = json!({"by": "alice", "sum": "s", "event": "e1"});
    let mut log = Vec::new();
    t.w.plan_update(7, "New", "The plan.", &said, Some(&start), &mut log);
    assert!(
        log.iter().any(|l| l.contains("from before the write")),
        "{log:?}"
    );
    let w = t.writes();
    let notes = w.join("\n");
    assert!(notes.contains("the write is not seen"), "{w:?}");
    assert!(!notes.contains("was changed before"), "{w:?}");
    assert!(!notes.contains("put back"), "{w:?}");
    assert!(
        !log.iter().any(|l| l.contains("the plan starts")),
        "{log:?}"
    );
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    let edits = |w: &[String]| {
        w.iter()
            .filter(|c| edit_of(std::slice::from_ref(c), 7).is_some())
            .count()
    };
    assert_eq!(edits(&t.writes()), 1, "{log:?}");
}

/// A plan that is none after a write that was cut tells the person to put
/// their text back before they plan anew: the issue holds the plan's part.
#[test]
fn a_cut_plan_says_to_put_the_text_back_first() {
    use tehas_ports::fake::{FakeSite, Faulty, Op, TicketsOp};
    let site = planned_site();
    let faulty = Faulty::new(FakeSite::new(&site)).when(
        Op::Tickets(TicketsOp::Ticket),
        2,
        |w: &tehas_ports::fake::World| w.edit_elsewhere(&ticket_7(), "The pl", "alice"),
    );
    let (_t, log) = read_back_case(faulty, "The plan.");
    let notes = notes_of(&site);
    assert!(
        notes.contains("put back the title and the text it replaced, quoted below"),
        "{notes} {log:?}"
    );
    assert!(!notes.contains("are as they were left"), "{notes}");
}

/// An outcome kept by the release before this one has no `replaced`: a plan
/// that is none still gives the person the text it replaced, from the
/// outcome's own words.
#[test]
fn an_outcome_of_the_release_before_still_quotes_the_text_of_a_plan_that_is_none() {
    let mut t = world();
    plan_row(&t, json!({"turns": 2, "session": "s-1", "label": PLAN}));
    let words = "This issue now holds the plan.\n\n<details><summary>The text it replaced</summary>\n\n> # an issue\n> \n> Mine, before.\n\n</details>";
    turn_ended(
        &t,
        7,
        "0",
        json!({"session": "s-1", "text": words, "question": null,
               "update": {"title": PLAN_TITLE, "body": PLAN_BODY}}),
    );
    let keep = t.dir.join("works/tehas-work-plan-7.keep");
    fs::create_dir_all(&keep).unwrap();
    fs::write(keep.join("draft.json"), plan_draft()).unwrap();
    *t.mirror.lock().unwrap_or_else(|e| e.into_inner()) = None;
    t.apply(json!([{"plan_collect": 7}]));
    let w = t.writes();
    assert!(
        w.iter()
            .any(|c| c.contains("not seen") && c.contains("Mine, before.")),
        "{w:?}"
    );
}

/// A begun write of a plan that is the text it was made from, word for word:
/// the issue holds it, so it is read back and starts, and is not stuck as a
/// write still to send.
#[test]
fn a_plan_that_is_its_own_text_is_read_back_after_a_begun_write() {
    use tehas_ports::fake::{FakeSite, Faulty};
    let site = planned_site();
    let mut t = world();
    t.w.ports = Some(site_handles(&Faulty::new(FakeSite::new(&site))));
    assert!(t.w.plan_over_keep(7, "Old", "Old."));
    let kept = fs::read_to_string(t.w.st(7, ".over")).unwrap();
    fs::write(t.w.st(7, ".over"), format!("{kept}\nsent")).unwrap();
    let start = json!({"by": "alice", "sum": "s", "event": "e1"});
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "Old",
        "Old.",
        &plan::Said::of("Done."),
        Some(&start),
        &mut log,
    );
    assert!(is_ready(&site), "{log:?}");
    assert_eq!(edits_of(&site), 0, "{log:?}");
}

/// A plan that is its own text word for word, whose write got no answer, and
/// a person's edit before the next poll: nobody knows whether the plan was
/// there, so the session ends saying so, and the edit is left as it is. It
/// is not held at "could not be written" poll after poll.
#[test]
fn a_plan_of_its_own_text_whose_write_got_no_answer_ends_under_an_edit() {
    use tehas_ports::fake::{FakeSite, Faulty};
    let site = planned_site();
    let mut t = world();
    t.w.ports = Some(site_handles(&Faulty::new(FakeSite::new(&site))));
    assert!(t.w.plan_over_keep(7, "Old", "Old."));
    let kept = fs::read_to_string(t.w.st(7, ".over")).unwrap();
    fs::write(t.w.st(7, ".over"), format!("{kept}\nsent")).unwrap();
    site.edit_elsewhere(&ticket_7(), "Mine.", "alice");
    let start = json!({"by": "alice", "sum": "s", "event": "e1"});
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "Old",
        "Old.",
        &plan::Said::of("Done."),
        Some(&start),
        &mut log,
    );
    assert!(
        !log.iter().any(|l| l.contains("could not be written")),
        "{log:?}"
    );
    let notes = notes_of(&site);
    assert!(
        notes.contains("It is not known whether Tehas wrote"),
        "{notes} {log:?}"
    );
    assert_eq!(text_of_7(&site), "Mine.");
    assert_eq!(edits_of(&site), 0);
    assert!(!is_ready(&site), "{log:?}");
}

/// A plan that is its own text word for word, no write of it begun, and a
/// person's edit before the first write: the person is told that Tehas did
/// not write its plan, never that it did.
#[test]
fn a_plan_of_its_own_text_never_written_is_not_said_to_be_written() {
    use tehas_ports::fake::{FakeSite, Faulty};
    let site = planned_site();
    let mut t = world();
    t.w.ports = Some(site_handles(&Faulty::new(FakeSite::new(&site))));
    assert!(t.w.plan_over_keep(7, "Old", "Old."));
    site.edit_elsewhere(&ticket_7(), "Mine.", "alice");
    let start = json!({"by": "alice", "sum": "s", "event": "e1"});
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "Old",
        "Old.",
        &plan::Said::of("Done."),
        Some(&start),
        &mut log,
    );
    let notes = notes_of(&site);
    assert!(!notes.contains("Tehas wrote its plan"), "{notes} {log:?}");
    assert!(
        notes.contains("Tehas did not write its plan"),
        "{notes} {log:?}"
    );
    assert_eq!(text_of_7(&site), "Mine.");
    assert_eq!(edits_of(&site), 0);
}

/// A write whose read-back matched is noted so, and a later poll takes the
/// note: a person's edit after it is their word on a written plan.
#[test]
fn a_matched_read_back_is_noted_behind_the_match() {
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
    let site = planned_site();
    // The end of the session fails, so its records stay to be looked at.
    let faulty = Faulty::new(FakeSite::new(&site))
        .on(Op::Tickets(TicketsOp::Unmark), Fault::Forbidden)
        .times(1);
    let (t, log) = read_back_case(faulty, "The plan.");
    assert_eq!(text_of_7(&site), "The plan.", "{log:?}");
    assert_eq!(
        fs::read_to_string(t.w.st(7, ".readback")).unwrap(),
        "holds",
        "{log:?}"
    );
    let sum = tehas_core::sum::sha256_hex("New\nThe plan.".as_bytes());
    assert_eq!(fs::read_to_string(t.w.st(7, ".over")).unwrap(), sum);
}

/// The words that bring the plan after one that was not written, in the log
/// and in the note to the person.
fn says_what_brings_the_plan(site: &tehas_ports::fake::World, log: &[String]) {
    let line = log.iter().find(|l| l.contains("is not written over it"));
    let line = line.unwrap_or_else(|| panic!("{log:?}"));
    assert!(line.contains(&format!("`{PLAN}` on the issue")), "{line}");
    let all = site.wrote();
    let how = format!("apply the label `{PLAN}` to this issue");
    let told = all.iter().any(
        |w| matches!(&w.what, Write::TicketNote { body: Body::Text(b), .. } if b.contains(&how)),
    );
    assert!(told, "{all:?} {log:?}");
}

/// The person edited after the poll read the issue and before its turn began:
/// the plan was made from the older text, and does not go over theirs.
#[test]
fn an_edit_between_the_polls_read_and_the_turn_is_kept() {
    let site = tehas_ports::fake::World::new()
        .ticket(7, |t| t.title("Make it").text("The body. And my own line."));
    let mut t = world();
    t.w.ports = Some(handles(&site));
    t.apply(json!([first_turn(7)]));
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    assert_eq!(text_of_7(&site), "The body. And my own line.", "{log:?}");
    says_what_brings_the_plan(&site, &log);
}

/// A read that fails as the turn begins gives no leave to go over an edit
/// made while the plan was written.
#[test]
fn a_failed_read_as_the_turn_begins_gives_no_leave_to_overwrite() {
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
    let site = tehas_ports::fake::World::new().ticket(7, |t| t.title("Make it").text("The body."));
    let faulty = Faulty::new(FakeSite::new(&site))
        .on(
            Op::Tickets(TicketsOp::Ticket),
            Fault::TimeoutMaybe { applied: false },
        )
        .times(1);
    let mut t = world();
    t.w.ports = Some(site_handles(&faulty));
    t.apply(json!([first_turn(7)]));
    site.edit_elsewhere(&ticket_7(), "The body. And my own line.", "alice");
    let mut log = Vec::new();
    for _ in 0..2 {
        t.w.plan_update(
            7,
            "New",
            "The plan.",
            &plan::Said::of("Done."),
            None,
            &mut log,
        );
    }
    assert_eq!(text_of_7(&site), "The body. And my own line.", "{log:?}");
}

/// A session of a release that kept no sum of its text ends with a word of
/// what to do, and never takes the text it finds for the one it read.
#[test]
fn a_plan_of_an_unknown_text_is_not_written_and_says_so() {
    let site = planned_site();
    let mut t = world();
    t.w.ports = Some(handles(&site));
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    assert_eq!(text_of_7(&site), "Old.", "{log:?}");
    assert!(log[0].contains("no record says which text"), "{log:?}");
    says_what_brings_the_plan(&site, &log);
}

/// A plan that landed, its session not closed yet, and a person's edit of it
/// since: their text stays, and nobody is told that the plan was not written.
#[test]
fn a_written_plan_a_person_edits_is_not_said_to_be_unwritten() {
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
    let site = planned_site();
    let faulty = Faulty::new(FakeSite::new(&site))
        .on(Op::Tickets(TicketsOp::Unmark), Fault::Forbidden)
        .times(1);
    let mut t = world();
    t.w.ports = Some(site_handles(&faulty));
    assert!(t.w.plan_over_keep(7, "Old", "Old."));
    let mut log = Vec::new();
    assert!(!t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log
    ));
    assert_eq!(text_of_7(&site), "The plan.", "{log:?}");
    site.edit_elsewhere(&ticket_7(), "The plan. And mine.", "alice");
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    assert_eq!(text_of_7(&site), "The plan. And mine.");
    assert!(!log.iter().any(|l| l.contains("not written")), "{log:?}");
    let all = format!("{:?}", site.wrote());
    assert!(!all.contains("did not write its plan"), "{all}");
}

/// The write of a plan got no answer, and a person changed the text before a
/// poll looked. Whether the plan landed or not, the note says that nobody
/// knows, and what brings a plan; their text stays.
#[test]
fn a_plan_of_an_unknown_end_under_a_persons_edit_is_said_to_be_unknown() {
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
    for applied in [true, false] {
        let site = planned_site();
        let faulty = Faulty::new(FakeSite::new(&site))
            .on(
                Op::Tickets(TicketsOp::Edit),
                Fault::TimeoutMaybe { applied },
            )
            .times(1);
        let mut t = world();
        t.w.ports = Some(site_handles(&faulty));
        assert!(t.w.plan_over_keep(7, "Old", "Old."));
        let mut log = Vec::new();
        assert!(!t.w.plan_update(
            7,
            "New",
            "The plan.",
            &plan::Said::of("Done."),
            None,
            &mut log
        ));
        site.edit_elsewhere(&ticket_7(), "Mine.", "alice");
        let mut log = Vec::new();
        t.w.plan_update(
            7,
            "New",
            "The plan.",
            &plan::Said::of("Done."),
            None,
            &mut log,
        );
        assert_eq!(text_of_7(&site), "Mine.", "{log:?}");
        says_what_brings_the_plan(&site, &log);
        let all = format!("{:?}", site.wrote());
        assert!(all.contains("It is not known whether Tehas wrote"), "{all}");
        assert!(!all.contains("did not write its plan"), "{all}");
    }
}

/// A write the site refused leaves no doubt: the note says that the plan was
/// not written.
#[test]
fn a_plan_the_site_refused_is_said_to_be_unwritten() {
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
    let site = planned_site();
    let faulty = Faulty::new(FakeSite::new(&site))
        .on(Op::Tickets(TicketsOp::Edit), Fault::Forbidden)
        .times(1);
    let mut t = world();
    t.w.ports = Some(site_handles(&faulty));
    assert!(t.w.plan_over_keep(7, "Old", "Old."));
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    site.edit_elsewhere(&ticket_7(), "Mine.", "alice");
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    let all = format!("{:?}", site.wrote());
    assert!(all.contains("did not write its plan"), "{all} {log:?}");
}

/// The brief holds the text with our markers in it, and the plan still goes
/// over it.
#[test]
fn a_text_with_markers_gets_its_plan() {
    let raw = "The body.\r\n\r\n<!-- a marker -->";
    let site = tehas_ports::fake::World::new()
        .ticket(7, |t| t.title("Make it").text("The body.").raw(raw));
    let mut t = world();
    t.w.ports = Some(handles(&site));
    let mut turn = first_turn(7);
    turn["body"] = json!(raw);
    t.apply(json!([turn]));
    let mut log = Vec::new();
    t.w.plan_update(
        7,
        "New",
        "The plan.",
        &plan::Said::of("Done."),
        None,
        &mut log,
    );
    assert_eq!(text_of_7(&site), "The plan.", "{log:?}");
}

/// No turn begins whose text could not be kept.
#[test]
fn a_turn_whose_text_cannot_be_kept_does_not_begin() {
    let mut t = world();
    fs::create_dir_all(Home::new(&t.w.home).plan_file(7, ".over")).unwrap();
    let a = t.apply(json!([first_turn(7)]));
    assert_eq!(a.exit, Some(1));
    assert!(
        a.log
            .last()
            .unwrap()
            .contains("could not keep which text the plan of #7 is made from, not starting a turn"),
        "{:?}",
        a.log
    );
    let w = t.writes();
    assert!(
        !w.iter()
            .any(|c| c.contains(crate::read::queue_shapes::PLANNING)),
        "{w:?}"
    );
}

/// The row of action 13 says nothing for the one of action 3.
#[test]
fn a_held_mark_of_a_longer_number_hides_no_other() {
    let mut t = world();
    let hold = |row| tehas_core::journal::Hold {
        row,
        ended: tehas_core::time::now(),
    };
    let mut log = Vec::new();
    for row in [13, 3, 3] {
        t.w.held(7, "the claim", &hold(row), &mut log);
    }
    assert_eq!(log.len(), 2, "{log:?}");
}

/// A call that may still run for half a minute settles nothing, however short
/// the settle time the adapter states.
#[test]
fn a_short_settle_time_counts_from_the_calls_end() {
    let note = Write::TicketNote {
        ticket: ticket_7(),
        body: Body::Text("One.".into()),
        markers: vec![],
    };
    let mut t = world();
    t.w.settle_seconds = 1;
    t.w.ports = Some(handles(&ports_world()));
    let end = tehas_core::time::now() + 29;
    for _ in 0..2 {
        let ago = tehas_core::time::now() - end;
        let (log, settles) = one_settle(&mut t, &note, ended(ago));
        assert_eq!(settles, [""; 0], "{log:?}");
        std::thread::sleep(std::time::Duration::from_secs(3));
    }
}

/// A claim an open take-off holds says why and until when, once, and the poll
/// has not failed.
#[test]
fn a_held_claim_says_why_once_and_is_no_failure() {
    let mut t = world();
    let off = Write::Unmark {
        ticket: ticket_7(),
        mark: mark(RUNNING),
    };
    let now = tehas_core::time::now();
    let mut row = open_write!(3, "label-remove", tehas_core::journal::kept(&off).unwrap());
    row["args"]["repo"] = json!(t.w.repo.clone());
    row["evidence"] = json!({"ended": now - 5});
    left_open(&t, json!([row]));
    let a = t.apply(json!([start_of(7, "approved")]));
    let until = tehas_core::time::iso(now - 5 + 61);
    let said = |log: &[String]| log.iter().filter(|l| l.contains(&until)).count();
    assert_eq!((a.exit, said(&a.log)), (None, 1), "{:?}", a.log);
    assert!(!a.log.iter().any(|l| l.contains("ERROR")), "{:?}", a.log);
    let a = t.apply(json!([start_of(7, "approved")]));
    assert_eq!((a.exit, said(&a.log)), (None, 0), "{:?}", a.log);
}

/// A start or a refresh of an issue whose cycle holds its lock writes no mark
/// and starts nothing: its approval is there for the next poll, which has not
/// failed.
#[test]
fn a_start_beside_a_held_lock_marks_nothing_and_waits() {
    let mut refresh = start_of(7, "refresh");
    refresh["refresh_pr"] = json!(12);
    for start in [start_of(7, "approved"), refresh] {
        let mut t = world();
        let _held = cycle_lock(&t, 7);
        let a = t.apply(json!([start]));
        assert_eq!(a.exit, None, "{:?}", a.log);
        let said = "skip #7: a cycle still holds its lock";
        assert!(a.log.iter().any(|l| l.starts_with(said)), "{:?}", a.log);
        let w = t.calls();
        for sent in ["journal-record", "start 7"] {
            assert!(!w.iter().any(|c| c.contains(sent)), "{sent}: {w:?}");
        }
        let count = |what: &str| w.iter().filter(|c| c.contains(what)).count();
        let undone = count("approval-record 7 --undo");
        assert_eq!(count("store approval-record 7"), 2 * undone, "{w:?}");
    }
}

/// Docker may answer at the next poll. Until it says that no container of the issue
/// is left a start and a refresh write nothing, and a poll to which it says so starts.
#[test]
fn a_start_waits_for_a_poll_to_which_docker_says_that_no_container_is_left() {
    let mut refresh = start_of(7, "refresh");
    refresh["refresh_pr"] = json!(12);
    for start in [start_of(7, "approved"), refresh] {
        for (listed, why) in [
            (None, "docker did not say whether a container of it is left"),
            (
                Some("tehas-work-7"),
                "its container tehas-work-7 is still there",
            ),
            (
                Some("tehas-finish-7-41"),
                "its container tehas-finish-7-41 is still there",
            ),
        ] {
            let mut t = world();
            match listed {
                Some(name) => fs::write(t.dir.join("containers"), format!("{name}\n")).unwrap(),
                None => t.fail(tehas_core::testing::DOCKER_BIN, "ps"),
            }
            let a = t.apply(json!([start.clone()]));
            assert_eq!(a.exit, None, "{:?}", a.log);
            let said = format!("skip #7: {why}, so nothing starts; the next poll looks again");
            assert!(a.log.contains(&said), "{:?}", a.log);
            for sent in ["approval-record", "send ", "start 7"] {
                assert!(
                    !steps(&t)
                        .iter()
                        .any(|s| s.starts_with(sent) || s.contains(sent)),
                    "{sent}: {:?}",
                    steps(&t)
                );
            }
            let _ = fs::remove_file(t.dir.join("fail-docker"));
            fs::write(t.dir.join("containers"), "tehas-work-71\n").unwrap();
            t.apply(json!([start.clone()]));
            assert!(steps(&t).iter().any(|s| s == "start 7"), "{:?}", steps(&t));
        }
    }
}

/// A start held by an open row, stopped by a cycle's lock, or whose mark failed, leaves
/// the question of its park on record as it is, and nobody is told that it is asked again.
#[test]
fn a_start_that_does_not_go_leaves_its_question_alone() {
    let off = Write::Unmark {
        ticket: ticket_7(),
        mark: mark(RUNNING),
    };
    for held in ["row", "lock", ""] {
        let mut t = world();
        let _lock = (held == "lock").then(|| cycle_lock(&t, 7));
        fs::write(t.dir.join("park"), r#"{"question": 41}"#).unwrap();
        if held == "row" {
            let mut row = open_write!(3, "label-remove", tehas_core::journal::kept(&off).unwrap());
            row["args"]["repo"] = json!(t.w.repo.clone());
            row["evidence"] = json!({"ended": tehas_core::time::now() - 5});
            left_open(&t, json!([row]));
        } else if held.is_empty() {
            t.fail("send", MARK7);
        }
        for _ in 0..2 {
            t.apply(json!([start_of(7, "approved")]));
        }
        let writes = t.writes();
        assert!(
            !writes.iter().any(|c| c.contains(" question-")),
            "{held}: {writes:?}"
        );
        assert!(!writes.iter().any(|c| c == "start 7"), "{held}: {writes:?}");
        let heard = t.heard.lock().unwrap().clone();
        assert!(
            !heard.iter().any(|h| h.contains(r#""kind":"Park""#)),
            "{heard:?}"
        );
    }
}

/// A planning turn whose mark waits behind an open row is no failure either:
/// it starts nothing, says why, and the poll goes on with the next issue.
#[test]
fn a_planning_turn_with_a_held_mark_does_not_end_the_poll() {
    let mut t = world();
    let planning = crate::read::queue_shapes::PLANNING;
    let off = Write::Unmark {
        ticket: ticket_7(),
        mark: mark(planning),
    };
    let mut row = open_write!(3, "label-remove", tehas_core::journal::kept(&off).unwrap());
    row["args"]["repo"] = json!(t.w.repo.clone());
    row["evidence"] = json!({"ended": tehas_core::time::now() - 5});
    left_open(&t, json!([row]));
    let a = t.apply(json!([first_turn(7), {"issue": 8, "say": "One."}]));
    assert_eq!(a.exit, None, "{:?}", a.log);
    assert!(
        a.log.iter().any(|l| l.contains("may still land until")),
        "{:?}",
        a.log
    );
    assert!(!a.log.iter().any(|l| l.contains("ERROR")), "{:?}", a.log);
    let w = t.writes();
    assert!(w.iter().any(|c| noted(c, Some(8))), "{w:?}");
    assert!(!w.iter().any(|c| noted(c, Some(7))), "{w:?}");
}

/// The label writes of a planning turn that an open row can hold, each by the
/// write that sets it otherwise.
fn undoes_a_turn(undone: usize) -> Write {
    let (ticket, mark) = (ticket_7(), mark([PLANNING, PLAN, QUESTION, NHA][undone]));
    match undone {
        0 => Write::Unmark { ticket, mark },
        _ => Write::Mark { ticket, mark },
    }
}

/// The open row 3 of that write.
macro_rules! holds_a_turn {
    ($t:expr, $undone:expr) => {{
        let write = tehas_core::journal::kept(&undoes_a_turn($undone)).unwrap();
        let mut row = open_write!(3, "label-add", write);
        row["args"]["repo"] = json!($t.w.repo.clone());
        row["evidence"] = json!({"ended": tehas_core::time::now() - 5});
        row
    }};
}

/// A turn that would wait at any of its label writes uses nothing up: not the
/// asking label, not the answer, and what a refused turn left stays. It is said once, and the poll that finds the row settled
/// begins the turn, as the line says.
#[test]
fn a_planning_turn_with_a_held_label_write_uses_nothing_up() {
    let first = json!([first_turn(7)]);
    let next = json!([{"plan_turn": 7, "kind": "next", "answer": "Do A.", "by": "alice"}]);
    for undone in 0..4 {
        for (asked, begins) in [
            (&first, "store plan-begin 7"),
            (&next, "store plan-answer 7"),
        ] {
            let mut t = world();
            let session =
                json!({"turns": 1, "session": "s-1", "label": crate::read::queue_shapes::PLAN});
            plan_row(&t, session);
            let refused = Home::new(&t.w.home).plan_file(7, ".refused");
            fs::write(&refused, "x").unwrap();
            let row = holds_a_turn!(t, undone);
            left_open(&t, json!([row]));
            let a = t.apply(asked.clone());
            assert_eq!(a.exit, None, "{undone}: {:?}", a.log);
            assert_eq!(a.log.len(), 1, "{undone}: {:?}", a.log);
            assert!(a.log[0].contains("(action 3)"), "{undone}: {:?}", a.log);
            assert!(t.writes().is_empty(), "{undone}: {:?}", t.writes());
            assert!(refused.exists() && !t.dir.join("brief").exists());
            assert_eq!(t.apply(asked.clone()).log, [""; 0], "said once");

            left_open(&t, json!([]));
            let a = t.apply(asked.clone());
            let w = t.writes();
            assert!(w.iter().any(|c| c.starts_with(begins)), "{w:?}");
            assert!(a.log.iter().any(|l| l.contains("runs as")), "{:?}", a.log);
        }
    }
}

/// Of two rows that hold a turn the line names the one whose call ends last,
/// and one of another project holds nothing.
#[test]
fn a_planning_turn_waits_for_the_row_that_ends_last() {
    let mut t = world();
    let now = tehas_core::time::now();
    let mut rows: Vec<Value> = (0..3).map(|i| holds_a_turn!(t, i)).collect();
    for (row, (id, ended)) in rows.iter_mut().zip([(3, now - 9), (4, now - 2), (5, now)]) {
        row["id"] = json!(id);
        row["evidence"] = json!({ "ended": ended });
    }
    rows[2]["args"]["repo"] = json!("another/project");
    left_open(&t, json!(rows));
    let a = t.apply(json!([first_turn(7)]));
    assert!(a.log[0].contains("(action 4)"), "{:?}", a.log);
    left_open(&t, json!([rows[2]]));
    let a = t.apply(json!([first_turn(7)]));
    assert!(a.log.iter().any(|l| l.contains("runs as")), "{:?}", a.log);
}

/// The open rows cannot be read: any of them may hold the turn, so it waits
/// with nothing used up.
#[test]
fn a_planning_turn_waits_while_the_open_rows_cannot_be_read() {
    for earlier in [false, true] {
        let mut t = world();
        t.w.open_unread = earlier;
        t.fail("store", "journal-open|corrupt");
        let a = t.apply(json!([first_turn(7)]));
        assert_eq!(a.exit, None, "{:?}", a.log);
        // The settle that could not read them said it.
        assert_eq!(a.log.len(), usize::from(!earlier), "{:?}", a.log);
        assert!(t.writes().is_empty(), "{:?}", t.writes());
    }
}

/// A row made after the turn looked, by a program beside the poll: the turn is
/// put back, and its line does not say that a later poll makes the change.
#[test]
fn a_label_write_held_after_the_look_promises_no_later_one() {
    let mut t = world();
    let row = holds_a_turn!(t, 3);
    left_open(&t, json!([row]));
    fs::remove_file(t.dir.join("open")).unwrap();
    let a = t.apply(json!([first_turn(7)]));
    let w = t.writes();
    assert!(w.iter().any(|c| c == "store plan-begin 7 --undo"), "{w:?}");
    let said: Vec<_> = a.log.iter().filter(|l| l.contains("(action 3)")).collect();
    assert_eq!(said.len(), 1, "{:?}", a.log);
    assert!(
        said[0].ends_with("a later poll decides it again"),
        "{said:?}"
    );
}

/// A row made while the host's clock was ahead waits a call's length and the
/// settle time from the first poll that sees it, no shorter and no longer.
#[test]
fn a_row_of_a_clock_that_was_ahead_waits_the_settle_time() {
    let note = Write::TicketNote {
        ticket: ticket_7(),
        body: Body::Text("One.".into()),
        markers: vec![],
    };
    let mut t = world();
    t.w.ports = Some(handles(&ports_world()));
    let at = tehas_core::time::now();
    let (log, settles) = settle_at(&mut t, &note, ended(-86_400), at);
    assert_eq!(settles, [""; 0]);
    assert!(log[0].contains("reads it 121s from now"), "{log:?}");
    ahead_seen(&t, 110);
    let (_, settles) = settle_at(&mut t, &note, ended(-86_400), at);
    assert_eq!(settles, [""; 0]);
    ahead_seen(&t, 130);
    let (_, settles) = settle_at(&mut t, &note, ended(-86_400), at);
    assert_eq!(settles, ["store journal-settle --action 3 --abandoned"]);
}

/// The clock that was ahead was first seen `ago` seconds before now, as the
/// file of the waits has it.
fn ahead_seen(t: &World, ago: i64) {
    let waits = Home::new(&t.w.home).state(State::JournalWaits);
    let kept = fs::read_to_string(&waits).unwrap();
    let now = tehas_core::time::now();
    let lines = kept.lines().map(|l| match l.split_once(" ahead ") {
        Some((row, _)) => format!("{row} ahead {}\n", now - ago),
        None => format!("{l}\n"),
    });
    fs::write(&waits, lines.collect::<String>()).unwrap();
}

/// The numbers of the rows come again after an older store is put back: what
/// was kept of the row that had the number before is not of this one. Its
/// settle time is not cut short, and its line is said.
#[test]
fn what_was_kept_of_a_row_is_not_of_another_of_its_number() {
    let note = |text: &str| Write::TicketNote {
        ticket: ticket_7(),
        body: Body::Text(text.into()),
        markers: vec![],
    };
    let mut t = world();
    t.w.ports = Some(handles(&ports_world()));
    one_settle(&mut t, &note("One."), ended(-86_400));
    ahead_seen(&t, 7200);
    let (log, settles) = one_settle(&mut t, &note("Two."), ended(5));
    assert_eq!(settles, [""; 0], "{log:?}");
    assert!(log[0].contains("may still land"), "{log:?}");
}

/// Nor does the line of a write one row held stand for one that another row of
/// its number holds.
#[test]
fn a_write_held_by_another_row_of_the_same_number_is_said() {
    let mut t = world();
    t.w.repo = "r".into();
    t.w.ports = Some(handles(&ports_world()));
    let off = Write::Unmark {
        ticket: ticket_7(),
        mark: mark(RUNNING),
    };
    let on = json!([{"issue": 7, "add": [RUNNING], "remove": [], "fail": "WARN"}]);
    let mut said = |ago: i64, at: i64| {
        settle_at(&mut t, &off, ended(ago), at);
        t.w.looked.clear();
        let a = t.apply(on.clone());
        a.log.iter().filter(|l| l.contains("(action 3)")).count()
    };
    let at = tehas_core::time::now();
    assert_eq!((said(20, at), said(20, at)), (1, 0), "once for one row");
    assert_eq!(said(5, at), 1, "another row of its number");
}

/// A read that began before the settle time and ended after it tells nothing
/// of a write that is not there.
#[test]
fn a_polls_read_counts_from_its_begin() {
    let note = Write::TicketNote {
        ticket: ticket_7(),
        body: Body::Text("One.".into()),
        markers: vec![],
    };
    let mut t = world();
    let site = tehas_ports::fake::Faulty::new(tehas_ports::fake::FakeSite::new(&ports_world()))
        .when(
            tehas_ports::fake::Op::Blueprints(tehas_ports::fake::BlueprintsOp::Comments),
            1,
            |_| std::thread::sleep(std::time::Duration::from_secs(3)),
        );
    t.w.ports = Some(site_handles(&site));
    let (log, settles) = one_settle(&mut t, &note, ended(59));
    assert_eq!(settles, [""; 0], "{log:?}");
}

/// Two polls around the settle time of a lost note: the first leaves its row
/// open, says so once, and sends the note no second time; the one after the
/// time closes it as not made and the note is sent again.
#[test]
fn a_poll_closes_a_lost_note_only_after_the_settle_time() {
    let note = Write::TicketNote {
        ticket: ticket_7(),
        body: Body::Text("One.".into()),
        markers: vec![],
    };
    let mut t = world();
    let site = tehas_ports::fake::FakeSite::new(&ports_world());
    t.w.ports = Some(site_handles(&site));
    let at = tehas_core::time::now();
    let (log, settles) = settle_at(&mut t, &note, ended(30), at);
    assert_eq!(settles, [""; 0]);
    assert_eq!(log.len(), 1, "{log:?}");
    assert!(log[0].contains("may still land"), "{log:?}");
    assert!(!log[0].contains("did not happen"), "{log:?}");
    let say = json!([{"issue": 7, "say": "One."}]);
    let a = t.apply(say.clone());
    assert_eq!(a.log, [""; 0], "the settle said it");
    assert!(!t.calls().iter().any(|c| c.contains("store journal-record")));

    let (log, settles) = settle_at(&mut t, &note, ended(30), at);
    assert_eq!((log, settles), (vec![], vec![]), "said once");

    let (log, settles) = one_settle(&mut t, &note, ended(70));
    assert_eq!(settles, ["store journal-settle --action 3 --abandoned"]);
    assert!(log[0].contains("did not happen"), "{log:?}");
    t.apply(say);
    assert!(t.calls().iter().any(|c| c.contains("store journal-record")));
    let waits = Home::new(&t.w.home).state(State::JournalWaits);
    assert!(!waits.exists());
}

/// A row of before the end of a call was kept counts from its attempt and
/// the most a call takes.
#[test]
fn a_row_with_no_end_of_its_call_counts_from_its_attempt() {
    let note = Write::TicketNote {
        ticket: ticket_7(),
        body: Body::Text("One.".into()),
        markers: vec![],
    };
    let mut t = world();
    t.w.ports = Some(handles(&ports_world()));
    for (ago, closed) in [(100, 0), (130, 1)] {
        let call = LostCall {
            attempted: ago,
            ended: None,
            again: false,
        };
        let (_, settles) = one_settle(&mut t, &note, call);
        assert_eq!(settles.len(), closed, "{ago}");
    }
}

/// A lost mark that is not there may go again at once, its row open. Found,
/// it settles at once, unless the same mark went twice.
#[test]
fn a_poll_leaves_a_lost_mark_open_and_holds_no_second_one() {
    let on = Write::Mark {
        ticket: ticket_7(),
        mark: running(),
    };
    let bare = tehas_ports::fake::World::new().ticket(7, |t| t);
    let mut t = world();
    t.w.ports = Some(handles(&bare));
    let (log, settles) = one_settle(&mut t, &on, ended(30));
    assert_eq!((log.len(), settles.len()), (1, 0), "{log:?}");
    assert!(t.w.looked.values().all(|l| matches!(l, Looked::Again)));

    let mut t = world();
    t.w.ports = Some(handles(&ports_world()));
    let twice = LostCall {
        again: true,
        ..ended(30)
    };
    let (_, settles) = one_settle(&mut t, &on, twice);
    assert_eq!(settles, [""; 0]);
    assert_eq!(t.w.looked.len(), 1, "there already: not sent");
    // Nor does the one that is there: a person may have put it on.
    let (_, settles) = one_settle(&mut t, &on, ended(30));
    assert_eq!(settles, [""; 0]);
    let (_, settles) = one_settle(&mut t, &on, ended(70));
    assert_eq!(settles.len(), 1, "{settles:?}");
}

/// A merge the site makes between two polls: the first poll, inside the
/// settle time, says nothing of a failure, and the second finds it done.
#[test]
fn a_merge_that_lands_after_the_first_poll_is_done_at_the_next() {
    let site = tehas_ports::fake::World::new().change(9, "work", |c| c.title("work"));
    let merge = Write::MergeAs {
        no: tehas_ports::ChangeNo::new(9).unwrap(),
        head: site.head("work").unwrap(),
        base: tehas_ports::Branch::new("main").unwrap(),
        how: tehas_ports::MergeHow::Squash,
        subject: None,
        drop_head: true,
    };
    let mut t = world();
    t.w.ports = Some(handles(&site));
    let (log, settles) = one_settle(&mut t, &merge, ended(30));
    assert_eq!(settles, [""; 0]);
    assert!(!log[0].contains("did not happen"), "{log:?}");
    site.merge_change(9, tehas_ports::fake::FACTORY);
    let (_, settles) = one_settle(&mut t, &merge, ended(40));
    assert!(settles[0].contains("--action 3 --result ok"), "{settles:?}");
}

/// A merge that a person's session asked for: its row names the person and no
/// cycle, so no lock holds it. The poll says who asked, leaves it while its
/// call may be under way, and settles it by a read alone: it sends nothing,
/// also where the merge is not there.
#[test]
fn a_merge_of_a_persons_session_is_settled_by_a_read_and_never_sent() {
    let site = tehas_ports::fake::World::new().change(9, "work", |c| c.title("work"));
    let merge = Write::Merge {
        no: tehas_ports::ChangeNo::new(9).unwrap(),
        head: site.head("work").unwrap(),
        how: tehas_ports::MergeHow::Squash,
    };
    let mut t = world();
    t.w.ports = Some(handles(&site));
    let mut poll = |ago: i64| {
        let now = tehas_core::time::now();
        let mut row = open_write!(3, "change-merge", &merge);
        row["issue"] = json!(9);
        row["state"] = json!("attempted");
        row["attempted_at"] = json!(now - ago);
        row["args"]["person"] = json!("alice");
        left_open(&t, json!([row]));
        let (had, mut log) = (settled(&t).len(), Vec::new());
        t.w.settle(now, &mut log);
        (log.join("\n"), settled(&t).split_off(had))
    };
    // The call may run for 60 seconds from its attempt, and the site may
    // show it 60 later.
    for ago in [1, 59, 110] {
        assert_eq!(poll(ago).1, [""; 0], "{ago}");
    }
    let (log, settles) = poll(130);
    assert_eq!(settles, ["store journal-settle --action 3 --abandoned"]);
    assert!(
        log.contains("(change-merge on #9, asked in a session of alice, "),
        "{log}"
    );
    site.merge_change(9, "alice");
    // One that is there needs no wait.
    let (log, settles) = poll(1);
    assert!(settles[0].contains("--action 3 --result ok"), "{settles:?}");
    assert!(log.contains("is as it asks"), "{log}");
    let sent = |c: &String| c.contains("journal-record") || c.starts_with("write");
    assert!(!t.calls().iter().any(sent), "{:?}", t.calls());
    let wrote = site.wrote();
    assert!(
        !wrote.iter().any(|w| matches!(w.what, Write::Merge { .. })),
        "{wrote:?}"
    );
}

/// The row of a merge of change 9, attempted long ago, that `$who` asked for:
/// the member of its arguments that says so, and what that holds.
macro_rules! merge_row {
    ($write:expr, $kind:expr, $who:expr $(,)?) => {{
        let (member, asked) = $who;
        let mut row = open_write!(3, $kind, $write);
        row["issue"] = json!(9);
        row["state"] = json!("attempted");
        row["attempted_at"] = json!(tehas_core::time::now() - 700);
        row["args"][member] = asked;
        row
    }};
}

/// No poll sends a merge, so no line of one says that a poll decides it
/// again or may send it: that it was not made, and who has to ask, of a
/// cycle's as of a person's. The line of any other write is as it was.
#[test]
fn a_merge_that_was_not_made_must_be_asked_again_and_the_line_says_so() {
    let site = tehas_ports::fake::World::new().change(9, "work", |c| c.title("work"));
    site.push("next", "the next minor", "tehas-bot");
    let no = tehas_ports::ChangeNo::new(9).unwrap();
    let (head, how) = (site.head("work").unwrap(), tehas_ports::MergeHow::Squash);
    let plain = Write::Merge {
        no,
        head: head.clone(),
        how,
    };
    let onto = Write::MergeAs {
        no,
        head,
        base: tehas_ports::Branch::new("main").unwrap(),
        how,
        subject: None,
        drop_head: false,
    };
    let who = [
        ("person", json!("alice")),
        ("cycle", json!({"issue": 7, "attempt": 1})),
    ];
    let mut t = world();
    t.w.ports = Some(handles(&site));
    let mut said = |row: Value| {
        left_open(&t, json!([row]));
        let mut log = Vec::new();
        t.w.settle(tehas_core::time::now(), &mut log);
        assert_eq!(log.len(), 1, "{log:?}");
        log.remove(0)
    };
    let never = |line: &str| !line.contains("decides it again") && !line.contains("may send it");
    for who in who.clone() {
        for (write, kind) in [(&plain, "change-merge"), (&onto, "change-merge-as")] {
            let mut row = merge_row!(write, kind, who.clone());
            let line = said(row.clone());
            let ends = "did not happen (it is not there); it was not made and no poll sends it: the session that wants it must ask again";
            assert!(line.ends_with(ends) && never(&line), "{line}");
            row["state"] = json!("intended");
            let line = said(row);
            let ends = "is closed, for nothing records an attempt: look at https://fake.test/fake/project/c/9 to see whether it is there; it was not made and no poll sends it: the session that wants it must ask again";
            assert!(line.ends_with(ends) && never(&line), "{line}");
        }
    }
    // Merged into another branch, it waits for a person.
    site.move_base(9, "next");
    site.merge_change(9, "alice");
    for who in who {
        let line = said(merge_row!(&onto, "change-merge-as", who));
        let then =
            "--not-made`, and no poll sends a merge, so the session that wants it must ask again. ";
        assert!(line.contains(then) && never(&line), "{line}");
    }
}

/// The merge row of a cycle that still runs is the cycle's: the poll reads
/// nothing for it and says nothing, though its call ended long ago. Once the
/// cycle's lock is free it is settled as any other's. The lock is that of
/// the cycle's issue, not of the pull request the row is on.
#[test]
fn a_merge_of_a_cycle_that_still_runs_is_left_alone() {
    let site = tehas_ports::fake::World::new().change(9, "work", |c| c.title("work"));
    let merge = Write::Merge {
        no: tehas_ports::ChangeNo::new(9).unwrap(),
        head: site.head("work").unwrap(),
        how: tehas_ports::MergeHow::Squash,
    };
    site.merge_change(9, "tehas-bot");
    let mut t = world();
    t.w.ports = Some(handles(&site));
    let held = cycle_lock(&t, 7);
    let row = merge_row!(
        &merge,
        "change-merge",
        ("cycle", json!({"issue": 7, "attempt": 1})),
    );
    left_open(&t, json!([row]));
    let mut log = Vec::new();
    for _ in 0..2 {
        t.w.settle(tehas_core::time::now(), &mut log);
    }
    assert_eq!((&log[..], settled(&t)), (&[][..], vec![]));
    drop(held);
    t.w.settle(tehas_core::time::now(), &mut log);
    let settles = settled(&t);
    assert_eq!(settles.len(), 1, "{settles:?}");
    assert!(settles[0].contains("--action 3 --result ok"), "{settles:?}");
}

/// The lost note "One." on issue 7, whose copy by an account the site does
/// not vouch for stands there.
fn copied() -> (World, tehas_ports::fake::World, Write) {
    let site = tehas_ports::fake::World::new()
        .with_account(
            "outsider",
            tehas_ports::AccountKind::Bot,
            tehas_ports::Standing::None,
        )
        .ticket(7, |t| t);
    site.set_now(tehas_ports::At::new(tehas_core::time::now()));
    let mut t = world();
    reads_from(&mut t, &site);
    site.add_comment(7, "outsider", "One.").unwrap();
    let note = Write::TicketNote {
        ticket: ticket_7(),
        body: Body::Text("One.".into()),
        markers: vec![],
    };
    (t, site, note)
}

/// An outsider's copy of a lost note keeps no row open for good: after the
/// settle time a whole read that cannot tell marks the row for a person, and
/// says why, where to look and what to type. Before it, and by a read that
/// failed, nothing is marked.
#[test]
fn a_row_an_outsiders_copy_holds_waits_for_a_person() {
    let (mut t, _, note) = copied();
    let (log, settles) = one_settle(&mut t, &note, ended(30));
    assert_eq!(settles, [""; 0], "{log:?}");
    assert!(log[0].contains("may still land"), "{log:?}");
    let (log, settles) = one_settle(&mut t, &note, ended(70));
    assert_eq!(
        settles,
        ["store journal-settle --action 3 --for-person"],
        "{log:?}"
    );
    for part in [
        "waits for a person: a comment with the same text is there, by an account the site does not vouch for",
        "Look at http",
        "libexec/store journal-settle --action 3 --made`",
        "libexec/store journal-settle --action 3 --not-made`",
    ] {
        assert!(log[0].contains(part), "{part}: {log:?}");
    }
    // The same note is not sent meanwhile.
    t.apply(json!([{"issue": 7, "say": "One."}]));
    assert!(!t.calls().iter().any(|c| c.contains("store journal-record")));

    // A read that failed marks nothing; more comments than a read takes do.
    use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op};
    for (fault, marks) in [(Fault::Malformed, 0), (Fault::Cut, 1)] {
        reads_from(&mut t, &tehas_ports::fake::World::new());
        let broken = Faulty::new(FakeSite::new(&ports_world()))
            .on(Op::Blueprints(BlueprintsOp::Comments), fault);
        t.w.ports = Some(site_handles(&broken));
        let (log, settles) = one_settle(&mut t, &note, ended(70));
        assert_eq!(settles.len(), marks, "{log:?}");
        assert_eq!(
            log[0].contains("more comments than a read takes"),
            marks == 1
        );
    }
}

/// The factory's own comment found by a later poll settles a marked row, and
/// the mark goes with it.
#[test]
fn the_factorys_own_comment_found_later_settles_a_marked_row() {
    let (mut t, site, note) = copied();
    one_settle(&mut t, &note, ended(70));
    site.add_comment(7, tehas_ports::fake::FACTORY, "One.")
        .unwrap();
    let had = settled(&t).len();
    let now = tehas_core::time::now();
    let mut row = open_write!(3, "comment-post", tehas_core::journal::kept(&note).unwrap());
    row["attempted_at"] = json!(now - 85);
    row["evidence"] = json!({"ended": now - 80, "person": true});
    left_open(&t, json!([row]));
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    let settles = settled(&t).split_off(had);
    assert!(settles[0].contains("--action 3 --result ok"), "{settles:?}");
    assert!(log[0].ends_with("is as it asks"), "{log:?}");
}

/// What the person says settles the row both ways, with no line: made, the
/// note is not sent again; not made, it is.
#[test]
fn a_poll_settles_a_row_by_what_a_person_said() {
    for (said, settle, sent) in [
        ("made", "store journal-settle --action 3 --result ok", 0),
        ("not-made", "store journal-settle --action 3 --abandoned", 1),
    ] {
        let (mut t, _, note) = copied();
        let mut row = open_write!(3, "comment-post", tehas_core::journal::kept(&note).unwrap());
        row["evidence"] = json!({"ended": 991, "person": said});
        left_open(&t, json!([row]));
        let mut log = Vec::new();
        t.w.settle(1000, &mut log);
        assert_eq!(settled(&t), [settle], "{log:?}");
        assert_eq!(log, [""; 0]);
        t.apply(json!([{"issue": 7, "say": "One."}]));
        let calls = t.calls();
        let rows = calls.iter().filter(|c| c.contains("store journal-record"));
        assert_eq!(rows.count(), sent, "{said}: {calls:?}");
    }
}

/// An owed note an outsider's copy holds waits with its row, and goes on as
/// the person says.
#[test]
fn an_owed_note_a_copy_holds_goes_on_by_what_a_person_said() {
    for (said, sent) in [("made", 0), ("not-made", 1)] {
        let (mut t, site, _) = copied();
        site.add_comment(7, "outsider", "The cycle stopped.")
            .unwrap();
        let file = owe(&t, 70, 0, None);
        let mut log = Vec::new();
        t.w.owed_notes(&mut log);
        assert_eq!((sent_notes(&t), file.exists()), (0, true), "{log:?}");
        let note = Write::TicketNote {
            ticket: ticket_7(),
            body: Body::Text("The cycle stopped.".into()),
            markers: vec![],
        };
        let mut row = open_write!(3, "comment-post", tehas_core::journal::kept(&note).unwrap());
        let at = tehas_core::time::now() - 70;
        row["attempted_at"] = json!(at);
        row["evidence"] = json!({"ended": at, "person": said});
        left_open(&t, json!([row]));
        t.w.settle(1000, &mut log);
        t.w.owed_notes(&mut log);
        assert_eq!((sent_notes(&t), file.exists()), (sent, false), "{log:?}");
    }
}

/// A note the cycle of attempt 0 left owed on issue 7, its call ended `ago`
/// seconds before now.
fn owe(t: &World, ago: i64, attempt: u64, offers: Option<&str>) -> std::path::PathBuf {
    let now = tehas_core::time::now();
    let home = t.w.home.clone();
    fs::create_dir_all(Home::new(&home).cycles_dir()).unwrap();
    let note = tehas_core::owed::Owed {
        attempt,
        started: None,
        note: Write::TicketNote {
            ticket: ticket_7(),
            body: Body::Text("The cycle stopped.".into()),
            markers: vec![],
        },
        since: now - ago - 5,
        ended: now - ago,
        offers: offers.map(str::to_string),
        known: None,
        tried_since: None,
    };
    tehas_core::owed::keep(std::path::Path::new(&home), 7, &[note]).unwrap();
    tehas_core::owed::path(std::path::Path::new(&home), 7)
}

fn sent_notes(t: &World) -> usize {
    let all = t.writes();
    all.iter()
        .filter(|c| c.contains("The cycle stopped."))
        .count()
}

/// A stopped cycle's note that never landed is sent once, only after the
/// settle time; one that landed late is found and never sent.
#[test]
fn an_owed_note_is_there_once() {
    let mut t = world();
    let bare = tehas_ports::fake::World::new().ticket(7, |t| t);
    reads_from(&mut t, &bare);
    let mut log = Vec::new();
    let file = owe(&t, 30, 0, None);
    t.w.owed_notes(&mut log);
    assert_eq!((sent_notes(&t), file.exists()), (0, true), "{log:?}");
    owe(&t, 70, 0, None);
    t.w.owed_notes(&mut log);
    assert_eq!((sent_notes(&t), file.exists()), (1, false), "{log:?}");

    let mut t = world();
    let now = tehas_ports::At::new(tehas_core::time::now());
    let late = tehas_ports::fake::World::new().ticket(7, |t| {
        t.note(4001, tehas_ports::fake::FACTORY, now, "The cycle stopped.")
    });
    reads_from(&mut t, &late);
    let file = owe(&t, 70, 0, None);
    t.w.owed_notes(&mut log);
    assert_eq!((sent_notes(&t), file.exists()), (0, false), "{log:?}");
}

/// A park's question that landed late goes on record with its choices and
/// its mark, so a reply to it counts.
#[test]
fn an_owed_question_that_landed_late_is_on_record() {
    let mut t = world();
    let now = tehas_ports::At::new(tehas_core::time::now());
    let late = tehas_ports::fake::World::new().ticket(7, |t| {
        t.mark(tehas_ports::Mark::State(tehas_ports::State::NeedsPerson))
            .note(4001, tehas_ports::fake::FACTORY, now, "The cycle stopped.")
    });
    reads_from(&mut t, &late);
    let file = owe(&t, 30, 0, Some("retry,leave"));
    let mut log = Vec::new();
    t.w.owed_notes(&mut log);
    let calls = t.calls();
    let asked = calls.iter().find(|c| c.starts_with("store question-asked"));
    let asked = asked.expect("on record");
    assert!(
        asked.contains("4001") && asked.contains("retry,leave"),
        "{asked}"
    );
    assert_eq!((sent_notes(&t), file.exists()), (0, false), "{log:?}");
}

/// A note of a cycle that a newer one followed, of a closed issue, and a
/// question of an issue no longer parked, are dropped with a line; a read
/// that fails drops nothing.
#[test]
fn an_owed_note_whose_time_is_over_is_dropped() {
    let open = || tehas_ports::fake::World::new().ticket(7, |t| t);
    let closed =
        tehas_ports::fake::World::new().ticket(7, |t| t.closed(tehas_ports::CloseReason::Done));
    for (site, attempt, offers, why) in [
        (open(), 5, None, "a newer cycle has started"),
        (closed, 0, None, "the issue is closed"),
        (open(), 0, Some("retry"), "the issue is no longer parked"),
    ] {
        let mut t = world();
        reads_from(&mut t, &site);
        let file = owe(&t, 70, attempt, offers);
        let mut log = Vec::new();
        t.w.owed_notes(&mut log);
        assert_eq!((sent_notes(&t), file.exists()), (0, false), "{log:?}");
        assert!(log[0].ends_with(why), "{log:?}");
    }
    let mut t = world();
    reads_from(&mut t, &tehas_ports::fake::World::new());
    let file = owe(&t, 70, 0, None);
    t.w.owed_notes(&mut Vec::new());
    assert_eq!((sent_notes(&t), file.exists()), (0, true));
}

fn ticket_7() -> tehas_ports::TicketKey {
    tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap())
}

/// A row of the ports is read by its write through the ports, by the rule
/// of its kind: a mark that is on was put on, and the row is done; one that
/// is not is not sent, and the poll decides it again. Neither reads gh.
#[test]
fn a_write_row_of_the_ports_is_settled_by_the_read_its_kind_names() {
    use tehas_ports::Write;
    let on = Write::Mark {
        ticket: ticket_7(),
        mark: running(),
    };
    let off = Write::Unmark {
        ticket: ticket_7(),
        mark: running(),
    };
    let mut t = world();
    t.w.ports = Some(handles(&ports_world()));
    left_open(
        &t,
        json!([
            open_write!(3, "label-add", on),
            open_write!(4, "label-remove", off)
        ]),
    );
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    assert_eq!(log, vec![
        "journal: action 3 (label-add on #7, 10s old): the code host is as it asks",
        "journal: action 4 (label-remove on #7, 10s old) did not happen (it is not there); this poll decides it again",
    ]);
    assert_eq!(
        settled(&t),
        [
            r#"store journal-settle --action 3 --result ok --evidence {"landed":true}"#,
            "store journal-settle --action 4 --abandoned",
        ]
    );
    // The settle read the site through the ports and asked no gh.
    t.denied_nothing();
    // The write found there is not sent again this poll.
    let key = looked_key(7, &json!(on));
    assert!(matches!(t.w.looked.get(&key), Some(Looked::Done(_))));
}

/// A row no read can tell of stays open, and is not sent this poll: a kind
/// no rule reads yet, and any row while the poll has no handles.
#[test]
fn a_write_row_no_read_can_tell_of_stays_open() {
    use tehas_ports::Write;
    let set_kind = Write::SetKind {
        ticket: ticket_7(),
        kind: None,
    };
    let mut t = world();
    t.w.ports = Some(handles(&ports_world()));
    left_open(&t, json!([open_write!(3, "ticket-kind", set_kind)]));
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    let marked = ["store journal-settle --action 3 --for-person"];
    assert!(log[0].starts_with("WARN: the journal's action 3 (ticket-kind on #7, 10s old) waits for a person: no read of this release tells of a write of its kind. Look at "));
    assert_eq!(
        (log.len(), settled(&t)),
        (1, marked.map(String::from).to_vec())
    );
    let key = looked_key(7, &json!(set_kind));
    assert!(matches!(t.w.looked.get(&key), Some(Looked::Unread(_))));

    let mark = Write::Mark {
        ticket: ticket_7(),
        mark: running(),
    };
    let mut t = world();
    t.w.ports = None;
    left_open(&t, json!([open_write!(3, "label-add", mark)]));
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    assert_eq!(log, vec![
        "WARN: the journal's action 3 (label-add on #7, 10s old) could not be settled: the poll has no handles of the code host; the next poll tries again",
    ]);
    assert!(settled(&t).is_empty());

    // A write that is no write at all.
    let mut t = world();
    t.w.ports = Some(handles(&ports_world()));
    let mut row = open_write!(3, "label-add", mark);
    row["args"]["write"] = json!(5);
    left_open(&t, json!([row]));
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    assert!(log[0].starts_with("WARN: the journal's action 3 (label-add on #7, 10s old) waits for a person: its write could not be read. Look at "));
    assert_eq!(settled(&t), marked);
}

#[test]
fn an_action_without_its_intended_time_is_not_said_to_be_new() {
    let mut t = world();
    let mut row = open_label_add(3, 7, "intended");
    row.as_object_mut().unwrap().remove("intended_at");
    left_open(&t, json!([row]));
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    assert_eq!(log, vec![
        "journal: action 3 (label-add on #7, of unknown age) is closed, for nothing records an attempt: look at https://fake.test/fake/project/t/7 to see whether it is there; this poll decides it again",
    ]);
}

/// A lock of `t`'s home for the issue: held for as long as the value lives.
/// A `Held`, not the bare file: a close alone can leave the flock held by a
/// child another thread forked until that child execs, and the settle of the
/// case after the drop then reads the cycle as live and settles nothing.
fn cycle_lock(t: &World, n: u64) -> tehas_core::lock::Held {
    let dir = Home::new(&t.w.home).cycles_dir();
    fs::create_dir_all(&dir).unwrap();
    let f = fs::File::create(dir.join(format!("{n}.lock"))).unwrap();
    tehas_core::lock::Held::try_take(f).unwrap()
}

/// What a live cycle attempted is its own to settle. A row it left intended
/// for longer than a call is closed all the same: it would hold other writes
/// until the cycle ends.
#[test]
fn an_attempted_action_of_a_cycle_whose_lock_is_held_is_left_alone() {
    let mut t = world();
    let held = cycle_lock(&t, 7);
    let cycle = json!({"issue": 7, "attempt": 1});
    let mut intended = open_label_add(3, 7, "intended");
    intended["args"]["cycle"] = cycle.clone();
    let mut attempted = open_label_add(4, 7, "attempted");
    attempted["args"]["cycle"] = cycle;
    left_open(&t, json!([attempted.clone()]));
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    assert!(log.is_empty(), "{log:?}");
    assert!(settled(&t).is_empty());
    left_open(&t, json!([intended, attempted]));
    t.w.settle(1000, &mut log);
    assert_eq!(
        settled(&t),
        ["store journal-settle --action 3 --never-sent"]
    );
    assert_eq!(log.len(), 1, "{log:?}");
    t.denied_nothing();
    // The cycle is gone: its rows are read as any other's.
    drop(held);
    t.w.settle(1000, &mut log);
    assert!(log.last().unwrap().contains("action 4 "), "{log:?}");
}

#[test]
fn an_open_action_of_a_cycle_that_has_no_lock_is_settled() {
    let mut t = world();
    let mut row = open_label_add(3, 7, "intended");
    row["args"]["cycle"] = json!({"issue": 7, "attempt": 1});
    left_open(&t, json!([row]));
    let mut log = Vec::new();
    t.w.settle(1000, &mut log);
    assert_eq!(
        settled(&t),
        vec!["store journal-settle --action 3 --never-sent"]
    );
}

/// The outcome file of issue 7 and its sibling, as `outcome_kept` names them.
fn outcome_files(t: &World) -> (std::path::PathBuf, std::path::PathBuf) {
    (
        Home::new(&t.w.home).plan_file(7, ".out"),
        Home::new(&t.w.home).plan_file(7, ".out.new"),
    )
}

/// The turn of issue 7 whose outcome the poll cannot read: the exit status of
/// a turn that ended, a session on record so that the turn is a real one, and
/// nothing the poll may take at `state/plan-7.json.out` - a link, or a file
/// that grew past the read bound. With no outcome the turn has no words of its
/// own, so the poll says the one line of a turn that left none and asks the
/// one box of a session that ended.
fn turn_of_no_outcome(t: &World) {
    plan_row(t, alices_session());
    fs::write(Home::new(&t.w.home).plan_file(7, ".rc"), "0\n").unwrap();
}

#[test]
fn a_leftover_sibling_is_replaced_and_the_new_document_is_read() {
    // A turn killed between the write of the sibling and its rename leaves the
    // name held by a whole file of its own. The keep makes the name new again
    // rather than writing into what is there, so the document a later poll
    // reads is the one this keep wrote and not the leftover's bytes.
    // The keep of a refused draft, on a turn whose question was asked already:
    // the poll keeps the console's own document and asks nothing again, so the
    // file is still there for a later poll to read. `--add-label` is stopped so
    // the wind-up of an ended session cannot take the file off: the refusal's
    // own keep lands before any of that.
    let mut t = world();
    chosen_draft_asked(
        &t,
        REFUSED_TITLE,
        PLAN_BODY,
        &json!({"question": "Tick.", "options": [{"label": TICK}]}),
    );
    let (file, new) = outcome_files(&t);
    let before: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert!(before.get("update").is_some(), "{before}");
    let leftover = json!({"text": "half a document of a turn that died"});
    fs::write(&new, format!("{leftover}\n")).unwrap();
    t.fail("send", r#"{"type":"Mark""#);
    let a = t.apply(json!([{"plan_post": 7}]));
    // The document the keep wrote, read back: no `update` of the refused plan
    // is left in it, and none of the leftover's text is either.
    let kept: Value = serde_json::from_str(
        &fs::read_to_string(&file)
            .unwrap_or_else(|e| panic!("{}: {e}\nlog {:?}", file.display(), a.log)),
    )
    .unwrap();
    assert_eq!(kept.get("update"), None, "{kept}");
    assert!(!kept.to_string().contains("half a document"), "{kept}");
    // The name is gone with the rename, so a poll that reads the sibling finds
    // nothing, and the keep of the next turn makes it new again.
    assert!(!new.exists());
    // The document the keep left is what the same poll read: it posted the
    // refusal once and asked the question of the document it kept, without the
    // tick the refusal stopped - the answer that writes the plan is the one a
    // refusal stops.
    let w = t.writes();
    assert_eq!(
        w.iter()
            .filter(|c| noted(c, Some(7)) && c.contains(REFUSED))
            .count(),
        1,
        "{w:?}"
    );
    let boxes = w.iter().find(|c| asked(c, 7)).unwrap();
    assert!(!boxes.contains(TICK), "{boxes}");
    // The sibling's name is not this write's to open, either. A world of the
    // same facts, with a link under the name instead of a file: the keep is
    // refused it, the link stands where it was put, its target keeps its own
    // bytes, and the warning names the file that stopped the keep. A directory
    // of the name is refused the same way, which is the case above this one.
    let mut t = world();
    chosen_draft_asked(
        &t,
        REFUSED_TITLE,
        PLAN_BODY,
        &json!({"question": "Tick.", "options": [{"label": TICK}]}),
    );
    let (file, new) = outcome_files(&t);
    let target = Home::new(&t.w.home).state_dir().join("victim.json");
    fs::write(&target, "not the outcome\n").unwrap();
    std::os::unix::fs::symlink(&target, &new).unwrap();
    t.fail("send", r#"{"type":"Mark""#);
    let a = t.apply(json!([{"plan_post": 7}]));
    assert!(
        a.log.iter().any(|l| {
            l.starts_with(
                "WARN: the refusal of the drafted plan of #7 could not be kept (plan-7.json.out.new:"
            ) && l.contains("the next poll tries again")
        }),
        "{:?}",
        a.log
    );
    assert_eq!(fs::read_to_string(&target).unwrap(), "not the outcome\n");
    assert!(new.is_symlink());
    // The document of the console still stands at the outcome's name, and the
    // keep made no move of the sibling into its place. The write then works
    // with the name free: the name is made new again, the document of the keep
    // stands in its place whole, and the target of the link that stood there
    // still holds its own bytes. `plan_text_said` is the keep asked of the
    // writer directly - the write of the sibling and its rename - so no poll of
    // a turn ends the session and takes the files with it, and its text is the
    // empty the keep gives a document of no text.
    fs::remove_file(&new).unwrap();
    assert!(t
        .w
        .plan_text_said(7, &json!({"session": "s-1", "text": "Kept."})));
    assert!(!new.exists(), "the keep renamed its sibling by itself");
    // The document the keep wrote is the one the file holds now, and the target
    // of the link that stood under the sibling's name was never opened for
    // writing: its bytes are the ones the case wrote there.
    let kept: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
    assert_eq!(kept["text"], "", "{kept}");
    assert_eq!(kept["session"], "s-1", "{kept}");
    assert_eq!(fs::read_to_string(&target).unwrap(), "not the outcome\n");
}

#[test]
fn a_link_at_the_outcome_reads_as_no_outcome() {
    // The poll reads the outcome as a regular file: a link of the name is no
    // document, whatever it points at. A world whose outcome the poll may read
    // says the plan of the file and asks its tick; the same world with a link
    // at the name has nothing to say and asks only the box of a session that
    // ended. The two worlds differ by the one fact under test.
    let plan = json!({"session": "s-1", "text": "The plan of another issue.",
                      "question": {"question": "Which of the two?",
                                   "options": [{"label": TICK}]}});

    // The same world, read: the document of the file is the turn's own, so its
    // text is said and its tick is asked for.
    let mut t = world();
    turn_of_no_outcome(&t);
    let (file, _) = outcome_files(&t);
    fs::write(&file, format!("{plan}\n")).unwrap();
    let a = t.apply(json!([{"plan_post": 7}]));
    assert!(!a.log.iter().any(|l| l.starts_with("WARN")), "{:?}", a.log);
    let w = t.writes();
    assert!(
        w.iter()
            .any(|c| noted(c, Some(7)) && c.contains("The plan of another issue")),
        "{w:?}"
    );
    let boxes = w.iter().find(|c| asked(c, 7)).unwrap();
    assert!(
        boxes.contains(TICK) && boxes.contains("Which of the two?"),
        "{boxes}"
    );

    // The link: no document to read. The name handed to the store's record is
    // the same one either way - what the guard decides is what the poll reads
    // of it, not what it names - and nothing of the file behind the link is
    // said, whatever shape of the question that file would have asked.
    let mut t = world();
    turn_of_no_outcome(&t);
    let (file, new) = outcome_files(&t);
    let elsewhere = Home::new(&t.w.home).state_dir().join("elsewhere.json");
    fs::write(&elsewhere, format!("{plan}\n")).unwrap();
    assert!(!file.exists(), "the case asks for a link and nothing else");
    std::os::unix::fs::symlink(&elsewhere, &file).unwrap();
    let a = t.apply(json!([{"plan_collect": 7}]));
    // A session on record and no outcome the poll may read is the turn of a
    // runner that came back with nothing: the poll has no words of it to post,
    // ends on that warning, and says nothing of the document behind the link.
    assert_eq!(
        a.log,
        vec![
            "WARN: the planning turn of #7 could not be posted; the next poll tries again",
            "done planning #7 turn=2 rc=0"
        ],
        "{:?}",
        a.log
    );
    let w = t.writes();
    // The words and the tick of the file behind the link are nowhere in a
    // write: no comment of the plan, and no boxes of its tick.
    assert!(!w.iter().any(|c| noted(c, Some(7))), "{:?}", t.calls());
    assert!(!w.iter().any(|c| asked(c, 7)), "{:?}", t.calls());
    // No plan of the linked document was written onto the issue.
    assert!(!edited(&w, 7), "{w:?}");
    // The link stands and its target is untouched: reading is not writing.
    assert!(file
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink()));
    assert!(elsewhere.is_file());
    assert!(!new.exists());
}

#[test]
fn an_outcome_over_the_read_bound_reads_as_no_outcome() {
    // The other half of the guard: a file that grew past the shared bound is no
    // outcome either, and it is refused before its bytes are read. The poll
    // answers it as the case above answers a link, and a document that ends at
    // the bound - the padding to the last byte of it - is still read. The
    // document is a refusal's own: no `update` for a poll to write, and a
    // question of a reply rather than of a tick, which is the shape the link
    // above must not be read as either.
    let whole = format!(
        "{}\n",
        json!({"session": "s-1", "text": REFUSED,
        "question": {"question": "Which?", "options": [{"label": TICK}]}})
    );
    let mut fits = whole.clone();
    fits.extend(std::iter::repeat_n(
        ' ',
        tehas_core::file::READ_BOUND_LEN - whole.chars().count(),
    ));
    assert_eq!(fits.len() as u64, tehas_core::file::READ_BOUND);

    // Over it by the last byte of that padding, and the poll reads no outcome.
    let mut t = world();
    turn_of_no_outcome(&t);
    let (file, _new) = outcome_files(&t);
    fs::write(&file, format!("{whole}{}x", &fits[whole.len()..])).unwrap();
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(a.log, vec!["done planning #7 turn=2 rc=0"], "{:?}", a.log);
    let w = t.writes();
    // The turn is answered as one that left no words of its own, which is what
    // a file the poll may not read leaves it with, and nothing of the oversize
    // document reached a write: the document it holds asks the tick the poll
    // of the case below is left with, and no comment of a plan was posted.
    assert!(
        w.iter()
            .any(|c| noted(c, Some(7)) && c.contains("This planning turn did not finish")),
        "{w:?}"
    );
    assert!(!w.iter().any(|c| c.contains("Which?")), "{w:?}");
    assert!(!edited(&w, 7), "{w:?}");
    let boxes = w.iter().find(|c| asked(c, 7)).unwrap();
    assert!(boxes.contains("End this planning session"), "{boxes}");
    assert!(!boxes.contains(TICK), "{boxes}");

    // At the bound itself the same document is the turn's own outcome: the
    // poll says its text in a comment of its own and asks the tick of the plan
    // it holds.
    let mut t = world();
    turn_of_no_outcome(&t);
    let (file, _) = outcome_files(&t);
    fs::write(&file, &fits).unwrap();
    let a = t.apply(json!([{"plan_collect": 7}]));
    assert_eq!(a.log, vec!["done planning #7 turn=2 rc=0"], "{:?}", a.log);
    let w = t.writes();
    assert!(
        w.iter().any(|c| noted(c, Some(7)) && c.contains(REFUSED)),
        "{w:?}"
    );
    assert!(
        !w.iter()
            .any(|c| noted(c, Some(7)) && c.contains("This planning turn did not finish")),
        "{w:?}"
    );
    let boxes = w.iter().find(|c| asked(c, 7)).unwrap();
    assert!(boxes.contains(TICK), "{boxes}");
    assert!(boxes.contains("Which?"), "{boxes}");
}

/// The resilience test's cases of the poll's writes (the ports spec, "The
/// resilience test", 3, 4, 7, 10 and 11), over `Faulty<FakeSite>`.
#[path = "apply_tests/refine_end.rs"]
mod refine_end;

#[path = "apply_tests/would.rs"]
mod would;

#[path = "apply_tests/notice.rs"]
mod notice;

#[path = "apply_tests/owed.rs"]
mod owed_polls;

mod resilience {
    use super::*;
    use tehas_ports::fake::{FakeSite, Fault, Faulty, Op, TicketsOp};
    use tehas_ports::{Actor, Refusal, Scope};

    fn faulty(fault: Fault) -> Faulty<FakeSite> {
        Faulty::new(FakeSite::new(&open_issues()))
            .on(Op::Tickets(TicketsOp::Note), fault)
            .times(1)
    }

    /// The notes the site holds on `n`, as it applied them.
    fn notes_on(site: &Faulty<FakeSite>, n: u64) -> usize {
        let key = format!(r#""ticket":{{"Number":{n}}}"#);
        site.inner()
            .world()
            .wrote()
            .iter()
            .filter(|w| matches!(w.what, Write::TicketNote { .. }))
            .filter(|w| serde_json::to_string(&w.what).unwrap().contains(&key))
            .count()
    }

    fn two_notes(t: &mut World) -> Vec<String> {
        t.apply(json!([{"issue": 7, "say": "One."}, {"issue": 8, "say": "Two."}]))
            .log
    }

    /// Refused and forbidden: one line, the write not made again this poll
    /// and its row settled failed, the next write made, and no call by any
    /// other account.
    #[test]
    fn a_refused_or_forbidden_note_is_one_line_and_the_poll_goes_on() {
        for fault in [Fault::Refused(Refusal::Invalid), Fault::Forbidden] {
            let site = faulty(fault);
            let mut t = world();
            t.w.ports = Some(site_handles(&site));
            assert_eq!(
                two_notes(&mut t),
                vec!["WARN: comment on #7 failed"],
                "{fault:?}"
            );
            assert_eq!((notes_on(&site, 7), notes_on(&site, 8)), (0, 1));
            assert_eq!(site.requests(), 2, "{fault:?}");
            let ours = Actor::Ours(Scope::Full);
            assert_eq!(site.requests_by(&ours), site.requests(), "{fault:?}");
            assert_eq!(
                settled(&t),
                [
                    "store journal-settle --action 1 --result read-failed",
                    "store journal-settle --action 2 --result ok",
                ],
                "{fault:?}"
            );
        }
    }

    /// A note that may have landed, applied or not: it is not sent again on
    /// the answer, its row is left unknown, and the next poll's settle reads
    /// it. Applied, it is done and not sent again; not applied, the row is
    /// abandoned and the poll sends it afresh, once.
    #[test]
    fn a_note_that_may_have_landed_is_never_sent_twice() {
        for applied in [true, false] {
            let site = faulty(Fault::TimeoutMaybe { applied });
            let mut t = world();
            t.w.ports = Some(site_handles(&site));
            let a = t.apply(json!([{"issue": 7, "say": "One."}]));
            assert_eq!(a.log.len(), 1, "{:?}", a.log);
            assert!(
                a.log[0].starts_with("WARN: the comment on #7 may have been made"),
                "{:?}",
                a.log
            );
            let row = settled(&t);
            assert_eq!(row.len(), 1, "{row:?}");
            assert!(row[0].starts_with("store journal-settle --action 1 --result unknown"));
            assert_eq!(notes_on(&site, 7), usize::from(applied));

            // The next poll: its settle reads the row the journal kept.
            let note = Write::TicketNote {
                ticket: ticket_7(),
                body: Body::Text("One.".into()),
                markers: vec![],
            };
            let kept = tehas_core::journal::kept(&note).unwrap();
            let mut t = world();
            t.w.ports = Some(site_handles(&site));
            left_open(&t, json!([open_write!(1, "comment-post", kept)]));
            let mut log = Vec::new();
            t.w.settle(1000, &mut log);
            let end = if applied {
                "store journal-settle --action 1 --result ok"
            } else {
                "store journal-settle --action 1 --abandoned"
            };
            assert!(
                settled(&t)[0].starts_with(end),
                "{applied}: {:?}",
                settled(&t)
            );
            let a = t.apply(json!([{"issue": 7, "say": "One."}]));
            assert!(a.log.is_empty(), "{applied}: {:?}", a.log);
            assert_eq!(notes_on(&site, 7), 1, "{applied}");
        }
    }

    /// The world's writes as they are, its reads from `open_issues` over a
    /// site that answers `op` with `fault`.
    fn reads_faulted(t: &mut World, op: Op, fault: Fault) -> Faulty<FakeSite> {
        let site = Faulty::new(FakeSite::new(&open_issues())).on(op, fault);
        let writes = t.w.ports.take().unwrap().writes;
        t.w.ports = Some(Handles {
            writes,
            ..site_handles(&site)
        });
        site
    }

    /// Every failure and odd answer of a read.
    fn read_faults() -> Vec<Fault> {
        vec![
            Fault::Timeout,
            Fault::Unreachable,
            Fault::SignedOut,
            Fault::Forbidden,
            Fault::Spent {
                pool: tehas_ports::Pool::Calls,
                until: tehas_ports::At::new(2_000_000_000),
            },
            Fault::Cut,
            Fault::Inconsistent,
            Fault::Repeated,
            Fault::Malformed,
            Fault::TooLarge,
        ]
    }

    /// The plan's post reads the issue on the tickets port before anything
    /// of the turn is written (`Tickets::several`), and its edit reads the
    /// revision to write over. A read that fails or answers oddly writes
    /// nothing over the issue and takes no label off. The post holds at the
    /// read rather than keeping a start it could not verify: the record is
    /// not made, and the next poll reads again.
    #[test]
    fn a_plan_whose_issue_cannot_be_read_is_not_written() {
        for fault in read_faults() {
            let mut t = world();
            clear_plan(&mut t, alices_session());
            // After the clear's own reads, which shape the ports: the fault
            // has to be the last word on the reads of this poll.
            reads_faulted(&mut t, Op::Tickets(TicketsOp::Several), fault);
            let a = t.apply(json!([{"plan_collect": 7}]));
            assert!(
                a.log.iter().any(|l| l.contains("could not be read")),
                "{fault:?}: {:?}",
                a.log
            );
            let w = t.writes();
            assert!(!edited(&w, 7), "{fault:?}: {w:?}");
            assert!(!changed(&w, 7, LABEL_OFF), "{fault:?}");
            assert!(!the_record(&t).exists(), "{fault:?}: {w:?}");
            assert!(
                !w.iter().any(|c| c.contains("plan-end 7 --close")),
                "{fault:?}: {w:?}"
            );
        }
    }

    /// A row left unknown whose read fails or answers oddly stays open: it
    /// is not settled, and its write is not sent this poll.
    #[test]
    fn a_row_whose_read_fails_or_answers_oddly_stays_open_and_is_not_sent() {
        let mark = Write::Mark {
            ticket: ticket_7(),
            mark: running(),
        };
        let note = Write::TicketNote {
            ticket: ticket_7(),
            body: Body::Text("One.".into()),
            markers: vec![],
        };
        let reads = [
            (mark, "label-add", Op::Tickets(TicketsOp::Several)),
            (
                note,
                "comment-post",
                Op::Blueprints(tehas_ports::fake::BlueprintsOp::Comments),
            ),
        ];
        for (write, kind, op) in reads {
            for fault in read_faults() {
                let mut t = world();
                reads_faulted(&mut t, op, fault);
                let kept = tehas_core::journal::kept(&write).unwrap();
                left_open(&t, json!([open_write!(3, kind, kept)]));
                let mut log = Vec::new();
                t.w.settle(1000, &mut log);
                // Its comments past the bound: no later read tells either.
                let many = kind == "comment-post" && matches!(fault, Fault::Cut);
                let ends = match many {
                    true => "waits for a person",
                    false => "could not be settled",
                };
                let want = format!("WARN: the journal's action 3 ({kind} on #7, 10s old) {ends}");
                assert_eq!(log.len(), 1, "{kind} {fault:?}: {log:?}");
                assert!(log[0].starts_with(&want), "{kind} {fault:?}: {log:?}");
                assert_eq!(settled(&t).len(), usize::from(many), "{kind} {fault:?}");
                let wrote = t.w.send(7, &write);
                assert!(
                    matches!(wrote, Wrote::Unknown(_, _)),
                    "{kind} {fault:?}: {wrote:?}"
                );
                assert!(
                    !t.calls().iter().any(|c| c.starts_with("send ")),
                    "{kind} {fault:?}"
                );
            }
        }
    }

    /// A read-only host: its writer sends nothing, the journal records no
    /// row, and the poll goes on as after a write that answered nothing, as
    /// the gh shim answers one.
    #[test]
    fn a_read_only_host_sends_nothing_and_records_no_row() {
        let site = Faulty::new(FakeSite::new(&open_issues()));
        let mut t = world();
        t.w.ports = Some(Handles {
            writes: Box::new(tehas_ports::ReadOnly),
            ..site_handles(&site)
        });
        assert!(two_notes(&mut t).is_empty());
        assert_eq!(site.requests(), 0);
        assert!(!t.calls().iter().any(|c| c.starts_with("store journal-")));
        assert_eq!((notes_on(&site, 7), notes_on(&site, 8)), (0, 0));
    }
}
