use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicI64, Ordering::SeqCst};
use tehas_core::read_access::{Line, RouteWord};
use tehas_core::read_folder::{LogFile, ReadFile};
use tehas_core::read_keys::Right;
use tehas_core::testdir::TestDir;

const NOON: i64 = 1_800_014_400;
const DAY: i64 = 86_400;

struct Host {
    dir: TestDir,
    now: Arc<AtomicI64>,
}

fn key(n: u8) -> KeyId {
    KeyId::of(&format!("{n:02x}").repeat(4)).unwrap()
}

fn run(n: u32) -> RunId {
    RunId::of(&format!("work-{}-1792485967", 1000 + n)).unwrap()
}

impl Host {
    /// A home with the keys of these numbers.
    fn new(name: &str, keys: &[u8]) -> Host {
        let host = Host {
            dir: TestDir::new(name),
            now: Arc::new(AtomicI64::new(NOON)),
        };
        host.list(keys);
        host
    }

    fn home(&self) -> Home {
        Home::new(self.dir.path())
    }

    /// The list has the keys of these numbers and no other.
    fn list(&self, keys: &[u8]) {
        let folder = ReadFolder::of(&self.home());
        let locked = folder.lock(Duration::from_secs(5)).unwrap();
        let mut store = read_keys::load(&folder).unwrap().unwrap_or_default();
        store.items = keys
            .iter()
            .map(|n| read_keys::make([*n; 4], [*n; 32], "reader", &Right::ALL, (0, NOON)))
            .map(|made| made.unwrap().0)
            .collect();
        read_keys::save(&locked, &mut store).unwrap();
    }

    fn keeper(&self) -> Keeper {
        let now = Arc::clone(&self.now);
        Keeper::new(self.home(), Box::new(move || now.load(SeqCst)))
    }

    fn at(&self, day: i64) -> std::path::PathBuf {
        let name = AccessFile::Day(day_of(NOON) + day).name();
        self.dir.join("read-log").join(name)
    }

    /// The lines on the disk of the day so many after the first.
    fn kept(&self, day: i64) -> Vec<Line> {
        let text = fs::read_to_string(self.at(day)).unwrap_or_default();
        text.lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    fn mode(&self, name: &str, mode: u32) {
        let at = self.dir.join(name);
        fs::set_permissions(at, fs::Permissions::from_mode(mode)).unwrap();
    }
}

fn reads(keeper: &mut Keeper, of: u8, n: u32, file: &str) -> bool {
    let told = Told::Read {
        n: 7,
        key: key(of),
        run: run(n),
        file: LogWord::of(file).unwrap(),
    };
    let Kept { n, kept } = keeper.hear(Some(told)).unwrap();
    assert_eq!(n, 7);
    kept
}

fn counts(keeper: &mut Keeper, of: Option<u8>, refused: Option<&str>, count: u64) {
    let told = Told::Count {
        seen: Seen {
            key: of.map(key),
            route: refused
                .is_none()
                .then(|| RouteWord::of("read-status").unwrap()),
            log: None,
            status: 200,
            refused: refused.map(|kind| Kind::of(kind).unwrap()),
        },
        count,
        longest: 5,
    };
    assert_eq!(keeper.hear(Some(told)), None);
}

fn read_line(of: u8, n: u32, file: &str, first: i64, last: i64, count: u64) -> Line {
    Line::Read {
        key: key(of),
        run: run(n),
        file: LogWord::of(file),
        span: Span { first, last, count },
    }
}

/// The harm: a log was read, the machine stopped, and nobody can say who read it.
#[test]
fn the_first_read_is_on_the_disk_before_it_is_answered() {
    let host = Host::new("keeper-first", &[1]);
    let mut keeper = host.keeper();
    assert!(reads(&mut keeper, 1, 1, "err"));
    assert_eq!(host.kept(0), [read_line(1, 1, "err", NOON, NOON, 1)]);
    // The next ones of the day are counted, and written within the minute.
    host.now.store(NOON + 30, SeqCst);
    assert!(reads(&mut keeper, 1, 1, "err"));
    assert_eq!(host.kept(0).len(), 1);
    assert!(reads(&mut keeper, 1, 1, "console"));
    assert_eq!(host.kept(0).len(), 2);
    keeper.each_minute();
    let both = [
        read_line(1, 1, "err", NOON, NOON + 30, 2),
        read_line(1, 1, "console", NOON + 30, NOON + 30, 1),
    ];
    let kept = host.kept(0);
    assert!(kept.len() == 2 && both.iter().all(|line| kept.contains(line)));
    // A new start goes on with the day.
    drop(keeper);
    let mut keeper = host.keeper();
    host.now.store(NOON + 60, SeqCst);
    assert!(reads(&mut keeper, 1, 1, "err"));
    keeper.each_minute();
    assert!(host
        .kept(0)
        .contains(&read_line(1, 1, "err", NOON, NOON + 60, 3)));
    assert_eq!(host.kept(0).len(), 2);
}

#[test]
fn a_new_day_has_a_file_and_first_lines_of_its_own() {
    let host = Host::new("keeper-day", &[1]);
    let mut keeper = host.keeper();
    assert!(reads(&mut keeper, 1, 1, "err"));
    assert!(reads(&mut keeper, 1, 1, "err"));
    host.now.store(NOON + DAY, SeqCst);
    assert!(reads(&mut keeper, 1, 1, "err"));
    assert_eq!(host.kept(0), [read_line(1, 1, "err", NOON, NOON, 2)]);
    let next = NOON + DAY;
    assert_eq!(host.kept(1), [read_line(1, 1, "err", next, next, 1)]);
}

/// The harm: logs are read and nothing of it is written down.
#[test]
fn while_it_cannot_be_written_no_log_is_given_and_the_health_file_says_so() {
    if rustix::process::geteuid().is_root() {
        eprintln!("SKIPPED: root can write everywhere");
        return;
    }
    let host = Host::new("keeper-shut", &[1]);
    let mut keeper = host.keeper();
    keeper.each_minute();
    assert_eq!(said(&host.home(), NOON), None);
    assert!(reads(&mut keeper, 1, 1, "err"));
    host.mode("read-log", 0o500);
    // What is only counted finds out within the minute.
    assert!(reads(&mut keeper, 1, 1, "err"));
    keeper.each_minute();
    let why = said(&host.home(), NOON).unwrap();
    assert!(why.contains("the read server gives no log"), "{why}");
    assert!(!reads(&mut keeper, 1, 1, "err"));
    assert!(!reads(&mut keeper, 1, 2, "err"));
    // The others go on, and nothing of them is lost.
    counts(&mut keeper, Some(1), None, 4);
    assert_eq!(keeper.each_minute().len(), 1);
    assert!(!reads(&mut keeper, 1, 1, "err"));
    host.mode("read-log", 0o700);
    keeper.each_minute();
    assert_eq!(host.kept(0).len(), 2);
    assert_eq!(host.kept(0)[0], read_line(1, 1, "err", NOON, NOON, 2));
    assert!(reads(&mut keeper, 1, 1, "err"));
    assert_eq!(said(&host.home(), NOON), None);
    // A new line finds out at once.
    host.mode("read-log", 0o750);
    assert!(!reads(&mut keeper, 1, 3, "err"));
    assert!(said(&host.home(), NOON).is_some());
    host.mode("read-log", 0o700);
    // And so does a start.
    drop(keeper);
    let file = format!(
        "read-log/{}",
        host.at(0).file_name().unwrap().to_str().unwrap()
    );
    host.mode(&file, 0o644);
    let mut keeper = host.keeper();
    assert!(!reads(&mut keeper, 1, 1, "err"));
    assert!(said(&host.home(), NOON).is_some());
}

/// The harm: another process has the log open, no log is given, and the health file
/// says that all is well.
#[test]
fn a_log_that_another_process_has_open_is_said_before_the_first_read() {
    let host = Host::new("keeper-busy", &[1]);
    let _other = ReadFolder::of(&host.home()).access(LOCK_WAIT).unwrap();
    let (tell, told) = mpsc::sync_channel(9);
    let keeper = host.keeper();
    let keeps = thread::spawn(move || keep(keeper, &told, Vec::new(), EVERY));
    let since = Instant::now();
    let why = "another read server has it open";
    while !said(&host.home(), NOON).is_some_and(|said| said.contains(why)) {
        assert!(since.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(5));
    }
    // It has heard no word of the server so far.
    drop(tell);
    keeps.join().unwrap();
}

/// The harm: the keeper is stuck or gone, and its last good word is believed.
#[test]
fn a_word_of_the_keeper_is_good_for_three_minutes() {
    let host = Host::new("keeper-word", &[]);
    let home = host.home();
    let old = "has not said for minutes";
    assert!(said(&home, NOON).unwrap().contains(old));
    note(&home, NOON, None);
    for (now, is_old) in [(-181, true), (-180, false), (180, false), (181, true)] {
        let why = said(&home, NOON + now);
        assert_eq!(why.is_some_and(|why| why.contains(old)), is_old, "{now}");
    }
    note(&home, NOON, Some("why".to_string()));
    assert_eq!(said(&home, NOON).as_deref(), Some("why"));
    fs::write(home.state(State::ReadKeeper), "{").unwrap();
    assert!(said(&home, NOON).unwrap().contains(old));
}

/// The harm: a server that was taken over fills the log with keys of its own.
#[test]
fn a_key_that_is_not_in_the_list_gets_no_log_and_no_line() {
    let host = Host::new("keeper-list", &[1, 2]);
    let mut keeper = host.keeper();
    assert!(!reads(&mut keeper, 3, 1, "err"));
    counts(&mut keeper, Some(3), None, 1);
    assert_eq!(
        keeper.each_minute(),
        ["2 lines of the server were not taken"]
    );
    assert_eq!(host.kept(0), []);
    // One that was taken out a moment ago is still counted, and reads nothing.
    // The server hands its counts over in a minute of its own, so what the key
    // did last can come behind the next look of the keeper.
    host.list(&[1]);
    assert!(!reads(&mut keeper, 2, 1, "err"));
    counts(&mut keeper, Some(2), None, 5);
    keeper.each_minute();
    counts(&mut keeper, Some(2), None, 4);
    keeper.each_minute();
    let route = RouteWord::of("read-status").unwrap();
    let line = Line::Route {
        key: key(2),
        route,
        count: 9,
    };
    assert_eq!(host.kept(0), [line]);
    counts(&mut keeper, Some(2), None, 5);
    assert_eq!(
        keeper.each_minute(),
        ["1 lines of the server were not taken"]
    );
}

/// The harm: a stranger or a reader fills the disk and pushes older lines out.
#[test]
fn a_minute_has_a_line_for_what_is_alike_and_61_at_most_for_a_key() {
    let host = Host::new("keeper-minute", &[1, 2]);
    let mut keeper = host.keeper();
    for _ in 0..5000 {
        counts(&mut keeper, None, Some("no-key"), 1);
        counts(&mut keeper, None, Some("browser"), 1);
        assert_eq!(keeper.hear(Some(Told::Closed { count: 2 })), None);
    }
    let lines = keeper.each_minute();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines.contains(&"no good key: closed with no answer, 10000 times".to_string()));
    assert_eq!(host.kept(0).len(), 3);
    counts(&mut keeper, Some(2), Some("busy"), 1);
    for n in 0..200 {
        let seen = Seen {
            key: Some(key(1)),
            route: RouteWord::of("read-log"),
            log: Some((run(n), LogWord::of("err").unwrap())),
            status: 200,
            refused: None,
        };
        for longest in [3, 9, 4] {
            let count = 1;
            let seen = seen.clone();
            keeper.hear(Some(Told::Count {
                seen,
                count,
                longest,
            }));
        }
    }
    let lines = keeper.each_minute();
    assert_eq!(lines.len(), 62);
    assert_eq!(
        lines[0],
        "key 01010101: 200 read-log err of work-1000-1792485967, 3 times, 9 ms at most"
    );
    assert_eq!(lines[60], "key 01010101: 420 more requests");
    assert_eq!(lines[61], "key 02020202: 200 busy, 1 times, 5 ms at most");
    assert_eq!(keeper.each_minute(), Vec::<String>::new());
    // The logs have their lines from the reads, and a count is not one.
    assert_eq!(host.kept(0).len(), 4);
}

#[test]
fn a_file_with_lines_that_do_not_read_is_kept_aside_and_the_rest_goes_on() {
    let host = Host::new("keeper-damaged", &[1]);
    let mut keeper = host.keeper();
    assert!(reads(&mut keeper, 1, 1, "err"));
    drop(keeper);
    let text = "x\n".to_string() + &fs::read_to_string(host.at(0)).unwrap();
    fs::write(host.at(0), &text).unwrap();
    let mut keeper = host.keeper();
    assert!(reads(&mut keeper, 1, 2, "err"));
    assert_eq!(host.kept(0).len(), 2);
    let aside = fs::read_dir(host.dir.join("read-log"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().contains(".aside-"));
    assert_eq!(fs::read_to_string(aside.unwrap()).unwrap(), text);
}

/// The harm: one line of the server is taken for two, or one without an end
/// fills the memory.
#[test]
fn what_is_no_line_of_the_server_is_none_and_the_next_one_is_read() {
    let good = line_of(&Told::Closed { count: 1 });
    let mut says = Vec::new();
    for part in [
        good.as_slice(),
        b"\n",
        b"key 01010101 read it\n",
        &[b'x'; 3 * LINE_MOST],
        &good,
        &good,
        &[0xff, b'\n'],
        &good[..9],
    ] {
        says.extend_from_slice(part);
    }
    let (tell, told) = mpsc::sync_channel(99);
    listen(&says[..], &tell);
    drop(tell);
    let good = Some(Told::Closed { count: 1 });
    let want = [good.clone(), None, None, None, good, None];
    // The end of the long line has gone with it, and a cut line is none.
    assert_eq!(told.iter().collect::<Vec<_>>(), want);
}

#[test]
fn the_keeper_answers_each_read_and_writes_all_down_at_the_end() {
    let host = Host::new("keeper-ends", &[1]);
    let (tell, told) = mpsc::sync_channel(99);
    for (n, of) in [(1, 1), (2, 9), (3, 1)] {
        let file = LogWord::of("err").unwrap();
        let (key, run) = (key(of), run(5));
        tell.send(Some(Told::Read { n, key, run, file })).unwrap();
    }
    tell.send(Some(Told::Closed { count: 3 })).unwrap();
    drop(tell);
    let mut heard = Vec::new();
    keep(host.keeper(), &told, &mut heard, EVERY);
    let heard: Vec<Kept> = heard
        .split_inclusive(|b| *b == b'\n')
        .map(|line| serde_json::from_slice(line).unwrap())
        .collect();
    let answer = |n, kept| Kept { n, kept };
    assert_eq!(heard, [answer(1, true), answer(2, false), answer(3, true)]);
    let want = [
        read_line(1, 5, "err", NOON, NOON, 2),
        Line::Closed { count: 3 },
    ];
    assert_eq!(host.kept(0), want);
}

/// The harm: a write failed, the next minute has nothing to write and calls the
/// log good, and a log is given that nobody could write down.
#[test]
fn what_could_not_be_written_is_tried_again_before_a_log_is_given() {
    if rustix::process::geteuid().is_root() {
        eprintln!("SKIPPED: root can write everywhere");
        return;
    }
    let host = Host::new("keeper-again", &[1]);
    let mut keeper = host.keeper();
    assert!(reads(&mut keeper, 1, 1, "err"));
    keeper.each_minute();
    host.mode("read-log", 0o750);
    assert!(!reads(&mut keeper, 1, 2, "err"));
    keeper.each_minute();
    assert!(!reads(&mut keeper, 1, 1, "err"));
    host.mode("read-log", 0o700);
    keeper.each_minute();
    assert!(reads(&mut keeper, 1, 1, "err"));
}

/// The harm: the log grows until the disk is full, for nothing shortens it.
#[test]
fn a_keeper_shortens_the_log_from_its_start_on() {
    let host = Host::new("keeper-tidies", &[1]);
    let access = ReadFolder::of(&host.home()).access(LOCK_WAIT).unwrap();
    let access = Arc::new(access);
    let old = AccessFile::Day(day_of(time::now()) - 10);
    access.replace(&old, &[Line::Closed { count: 3 }]).unwrap();
    let _tidies = keep_tidy(host.home(), Arc::clone(&access), 0, || true);
    until_gone(&access, &old);
}

fn until_gone(access: &Access, gone: &AccessFile) {
    let since = Instant::now();
    while access.files().unwrap().iter().any(|(file, _)| file == gone) {
        assert!(since.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(5));
    }
}

/// The harm: the command has ended, and its question for the clock goes on without it.
#[test]
fn the_shortening_ends_before_the_command() {
    static ASKED: AtomicI64 = AtomicI64::new(0);
    let host = Host::new("keeper-stops", &[1]);
    let access = ReadFolder::of(&host.home()).access(LOCK_WAIT).unwrap();
    let tidies = keep_tidy(host.home(), Arc::new(access), tidy::IN_ALL, || {
        ASKED.store(1, SeqCst);
        thread::sleep(Duration::from_millis(300));
        ASKED.store(2, SeqCst);
        true
    });
    let since = Instant::now();
    while ASKED.load(SeqCst) == 0 {
        assert!(since.elapsed() < Duration::from_secs(20));
        thread::sleep(Duration::from_millis(1));
    }
    drop(tidies);
    assert_eq!(ASKED.load(SeqCst), 2);
}

/// The harm: a clock that is far ahead deletes who read what, or the lines of a key
/// that left stay for good.
#[test]
fn the_lines_of_a_key_that_left_go_by_age_and_only_by_a_good_clock() {
    let now = time::now();
    let day = |ago: i64| AccessFile::Day(day_of(now - ago * DAY));
    let good: fn() -> bool = || true;
    let written = |at: i64| Some(tehas_core::read_folder::alive_text(at));
    for (name, alive, is_synchronised, goes) in [
        ("good", written(now), good, true),
        ("not-synchronised", written(now), || false, false),
        ("far-ahead", written(now - 700 * DAY), good, false),
        ("set-back", written(now + 700 * DAY), good, false),
        ("no-time", None, good, false),
    ] {
        let host = Host::new(&format!("keeper-age-{name}"), &[2]);
        let folder = ReadFolder::of(&host.home());
        let access = Arc::new(folder.access(LOCK_WAIT).unwrap());
        let put = |at: std::path::PathBuf, text: String| {
            fs::write(&at, text).unwrap();
            fs::set_permissions(at, fs::Permissions::from_mode(0o600)).unwrap();
        };
        if let Some(text) = alive {
            put(folder.path(ReadFile::Alive), text);
        }
        let left = serde_json::json!({"id": key(1).text(), "removed": time::iso(now - 100 * DAY)});
        put(
            folder.log_dir().join(LogFile::Keys.name()),
            format!("{left}\n"),
        );
        let then = now - 200 * DAY;
        let reads = [1, 2].map(|of| read_line(of, 1, "err", then, then, 1));
        access.replace(&day(200), &reads).unwrap();
        // Counts go first at the bound, and that is after what goes by age.
        let counts = vec![Line::Closed { count: 3 }; 500];
        let much = access.replace(&day(10), &counts).unwrap();
        let bound = access.size().unwrap() - much / 2;
        let _tidies = keep_tidy(host.home(), Arc::clone(&access), bound, is_synchronised);
        until_gone(&access, &day(10));
        let kept = access.read(&day(200)).unwrap().unwrap().lines;
        assert_eq!(kept, reads[usize::from(goes)..], "{name}");
    }
}

/// The harm: the log grows past the bound that the manual names.
#[test]
fn the_keeper_shortens_the_log_at_512_mib() {
    let host = Host::new("keeper-bound", &[1]);
    let access = ReadFolder::of(&host.home()).access(LOCK_WAIT).unwrap();
    let old = |ago: i64| AccessFile::Day(day_of(time::now()) - ago);
    access
        .replace(&old(10), &[Line::Closed { count: 3 }])
        .unwrap();
    drop(access);
    // It takes no room on the disk.
    let large = fs::File::create(host.dir.join("read-log/large")).unwrap();
    large.set_len(512 << 20).unwrap();
    let mut keeper = host.keeper();
    assert!(reads(&mut keeper, 1, 1, "err"));
    let access = Arc::clone(&keeper.open.as_ref().unwrap().access);
    until_gone(&access, &old(10));
}

/// The harm: a container that never reads what it is told stops the writing.
#[test]
fn a_server_that_does_not_listen_does_not_stop_the_keeper() {
    const READS: usize = 5000;
    let host = Host::new("keeper-deaf", &[1]);
    let line = |told: &Told| String::from_utf8(line_of(told)).unwrap();
    let (n, file) = (7, LogWord::of("err").unwrap());
    let read = line(&Told::Read {
        n,
        key: key(1),
        run: run(1),
        file,
    });
    let says = read.repeat(READS) + &line(&Told::Closed { count: 3 });
    fs::write(host.dir.join("says"), says).unwrap();
    let mut deaf = std::process::Command::new("bash")
        .args(["-c", r#"cat "$1"; exec >&-; exec sleep 300"#, "bash"])
        .arg(host.dir.join("says"))
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let (says, hears) = (deaf.stdout.take().unwrap(), deaf.stdin.take().unwrap());
    let keeping = Keeping::start(host.home(), says, hears).unwrap();
    let ended = keeping.ended.recv_timeout(Duration::from_secs(60));
    deaf.kill().unwrap();
    deaf.wait().unwrap();
    assert_eq!(ended, Err(RecvTimeoutError::Disconnected));
    let today = AccessFile::Day(day_of(time::now())).name();
    let kept = fs::read_to_string(host.dir.join("read-log").join(today)).unwrap();
    assert!(kept.contains(&format!("\"count\":{READS}")), "{kept}");
}
