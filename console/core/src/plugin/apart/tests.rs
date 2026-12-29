use super::*;
use crate::testdir::TestDir;

const ENTRY: &str = "dist/driver/main.js";
const MANIFEST: &str = r#"{"plugin": 2, "spec": "2.0.0-r8", "name": "demo", "label": "Demo",
    "asks": [], "timeout": 60, "driver": "dist/driver/main.js"}"#;

/// `n` of `each`, on lines no longer than vetting takes.
fn times(each: &str, n: usize) -> String {
    let a_line = (450 / each.len().max(1)).max(1);
    let mut out = String::new();
    for i in 1..=n {
        out.push_str(each);
        if i % a_line == 0 {
            out.push('\n');
        }
    }
    out
}

/// A driver that nests its code `n` deep in one way, and is no worse else.
type Shape = fn(usize) -> String;

fn wrapped(open: &str, inner: &str, close: &str, n: usize) -> String {
    format!(
        "export function run(a) {{\nreturn {}{inner}{};\n}}\n",
        times(open, n),
        times(close, n)
    )
}

const SHAPES: [(&str, Shape); 12] = [
    ("brackets", |n| wrapped("[", "", "]", n)),
    ("parentheses", |n| wrapped("(", "1", ")", n)),
    ("objects", |n| wrapped("{a:", "1", "}", n)),
    ("unary", |n| wrapped("!", "1", "", n)),
    ("calls", |n| wrapped("a(", "1", ")", n)),
    ("functions", |n| {
        wrapped("function(){return 0,", "1", "}", n)
    }),
    ("arrows", |n| wrapped("()=>", "1", "", n)),
    ("templates", |n| wrapped("`${", "1", "}`", n)),
    ("members", |n| wrapped("", "a", ".b", n)),
    ("binary", |n| wrapped("", "a", "+a", n)),
    ("conditions", |n| wrapped("a?1:", "1", "", n)),
    ("blocks", |n| {
        format!(
            "export function run(a) {{\n{}{}\nreturn a;\n}}\n",
            times("{", n),
            times("}", n)
        )
    }),
];

fn files(main: &str) -> Vec<(String, Vec<u8>)> {
    vec![(ENTRY.to_string(), main.as_bytes().to_vec())]
}

fn vetted(main: &str) -> Vec<String> {
    vet("demo", MANIFEST, &files(main), WITHIN)
        .unwrap()
        .refusals
}

/// The package of the world a joined source imports.
fn package() -> &'static str {
    dist::world().split_once('@').unwrap().0
}

fn joined(file: &dyn Fn(&str) -> Option<String>) -> Result<String, String> {
    link(ENTRY, package(), "2.0.0", file, WITHIN)
}

/// The whole program would end here if a parse ran in it.
#[test]
fn code_of_any_shape_that_nests_too_deep_is_a_refusal_that_names_its_file() {
    for (shape, of) in SHAPES {
        let deep = of(200_000);
        let got = vetted(&deep);
        assert_eq!(got.len(), 1, "{shape}: {got:?}");
        assert!(
            got[0].starts_with(
                "dist/driver/main.js: could not be read as JavaScript: it ended the reader by signal "
            ),
            "{shape}: {got:?}"
        );
        let file = |_: &str| Some(deep.clone());
        for said in [
            joined(&file).map(|_| ()),
            reaches(ENTRY, &file, WITHIN).map(|_| ()),
        ] {
            let why = said.expect_err(shape);
            assert!(why.starts_with("dist/driver/main.js: "), "{shape}: {why}");
            assert!(why.contains("ended the reader by signal"), "{shape}: {why}");
        }
    }
}

/// The deepest code vetting takes is joined and walked, each on the stack
/// it has in use: vetting is the one that gives up first.
#[test]
fn the_deepest_code_vetting_takes_is_read_by_the_joiner() {
    for (shape, of) in SHAPES {
        assert_eq!(vetted(&of(1)), [""; 0], "{shape}");
        // Twice as deep until one is refused, then to within a tenth.
        let (mut taken, mut refused) = (1, None);
        while refused.is_none_or(|r| r - taken > 1 + taken / 10) {
            let n = refused.map_or(taken * 2, |r| (taken + r) / 2);
            match vetted(&of(n)).as_slice() {
                [] => taken = n,
                [why] if why.contains("ended the reader by signal") => refused = Some(n),
                other => panic!("{shape} {n} deep: {other:?}"),
            }
        }
        eprintln!("{shape}: {taken} deep is vetted");
        let deepest = of(taken);
        let file = |_: &str| Some(deepest.clone());
        let made = joined(&file);
        assert!(made.is_ok(), "{shape} {taken} deep: {made:?}");
        assert_eq!(
            reaches(ENTRY, &file, WITHIN),
            Ok(vec![ENTRY.to_string()]),
            "{shape} {taken} deep"
        );
    }
}

/// The answers are the ones of the pure functions, refusals and their order
/// among them.
#[test]
fn a_reading_apart_answers_what_a_reading_here_answers() {
    let m = manifest::read(MANIFEST.as_bytes(), "demo").unwrap();
    let main = "import { hi } from \"./words.js\";\nexport function run(c) { return hi(c); }\n";
    let words = "export const hi = (c) => `${c}`;\n";
    let page = "<!doctype html><script type=\"module\" src=\"a.js\"></script>\n";
    let sets: [&[(&str, &str)]; 5] = [
        &[(ENTRY, main), ("dist/driver/words.js", words)],
        &[
            (ENTRY, main),
            ("dist/driver/words.js", words),
            ("dist/view/map.html", page),
            ("dist/view/a.js", "export {};\n"),
        ],
        &[
            (ENTRY, "eval(1);\nimport \"node:fs\";\n"),
            ("dist/a.png", "\u{0}"),
            ("dist/driver/words.js", "let = ;"),
            ("dist/view/map.html", "<script>eval(1)</script>"),
        ],
        &[("dist/driver/other.js", words)],
        &[],
    ];
    for set in sets {
        let set: Vec<(String, Vec<u8>)> = set
            .iter()
            .map(|(p, t)| (p.to_string(), t.as_bytes().to_vec()))
            .collect();
        assert_eq!(
            vet("demo", MANIFEST, &set, WITHIN),
            Ok(dist::vet(&m, &set, hosts::shipped()))
        );
        let file = |path: &str| {
            let (_, text) = set.iter().find(|(p, _)| p == path)?;
            String::from_utf8(text.clone()).ok()
        };
        assert_eq!(
            joined(&file),
            joiner::link(ENTRY, package(), "2.0.0", &file)
        );
        assert_eq!(reaches(ENTRY, &file, WITHIN), joiner::reaches(ENTRY, &file));
    }
}

/// A `dist/` larger than any pipe goes over whole.
#[test]
fn many_large_files_are_read() {
    let mut set = files("export function run(c) { return c; }\n");
    for n in 0..200 {
        let text = "export const a = 1;\n".repeat(4 << 10);
        set.push((format!("dist/driver/{n}.js"), text.into_bytes()));
    }
    let got = vet("demo", MANIFEST, &set, WITHIN).unwrap();
    // A name declared again and again is an error of each.
    assert_eq!(got.refusals.len(), 200, "{:?}", got.refusals.first());
    assert_eq!(got.sha256, dist::sha256(&set));
}

/// A stand-in for the reader: a script of the shell.
fn stand_in(script: &str) -> Command {
    let mut c = Command::new("/bin/sh");
    c.args(["-c", script]);
    c
}

/// What asking the stand-in `script` comes to, with a body no pipe holds.
fn asked_of(script: &str, within: Duration) -> Result<(), Unread> {
    let ask = Ask::Reaches {
        entry: ENTRY.to_string(),
    };
    let body = vec![b' '; 4 << 20];
    converse(stand_in(script), &ask, [body.as_slice()], &|_| None, within).map(|_| ())
}

/// The shell's words that write `head` as a frame with no body.
fn frame_of(head: &Said) -> String {
    let bytes = framed(head, 0).unwrap();
    let octal: String = bytes.iter().map(|b| format!("\\{b:03o}")).collect();
    format!("printf '{octal}'")
}

#[test]
fn a_reader_that_dies_says_nothing_or_says_what_does_not_read_is_a_refusal() {
    let done = frame_of(&Said::Reached(Ok(vec![ENTRY.to_string()])));
    let begins = frame_of(&Said::Begins("dist/view/a.js".to_string()));
    let tight = frame_of(&Said::Tight);
    let long = "printf '\\377\\377\\377\\377\\377\\377\\377\\377\\0\\0\\0\\0\\0\\0\\0\\0'";
    // Whose fault it is: only what code does to its parser is the code's.
    let cases = [
        (
            "kill -9 $$".to_string(),
            "dist/",
            "ended by signal 9",
            false,
        ),
        (
            "kill -15 $$".to_string(),
            "dist/",
            "ended by signal 15",
            false,
        ),
        (
            format!("{begins}; kill -6 $$"),
            "dist/view/a.js",
            "by signal 6, as code",
            true,
        ),
        (
            format!("{begins}; kill -11 $$"),
            "dist/view/a.js",
            "by signal 11, as code",
            true,
        ),
        (
            format!("{begins}; kill -24 $$"),
            "dist/view/a.js",
            "took over 60 seconds of a processor",
            true,
        ),
        (
            format!("{begins}; exit 70"),
            "dist/view/a.js",
            "it broke the parser",
            true,
        ),
        (
            format!("{tight}; {begins}; kill -6 $$"),
            "dist/view/a.js",
            "a limit of this host",
            false,
        ),
        (
            format!("{done}; kill -9 $$"),
            "dist/",
            "ended by signal 9",
            false,
        ),
        (
            "head -c 4194304 >/dev/null".to_string(),
            "dist/",
            "ended with no answer",
            false,
        ),
        ("exit 0".to_string(), "dist/", "ended with no answer", false),
        (
            "exit 101".to_string(),
            "dist/",
            "ended with status 101",
            false,
        ),
        ("exit 7".to_string(), "dist/", "ended with status 7", false),
        (
            format!("{done}; exit 7"),
            "dist/",
            "ended with status 7",
            false,
        ),
        (format!("{done}; echo more"), "dist/", UNREADABLE, false),
        (
            "echo this is no answer of a reader".to_string(),
            "dist/",
            UNREADABLE,
            false,
        ),
        ("cat /dev/zero".to_string(), "dist/", UNREADABLE, false),
        (long.to_string(), "dist/", UNREADABLE, false),
        (
            "printf '\\4\\0\\0\\0\\0\\0\\0\\0\\0\\0\\0\\0\\0\\0\\0\\0null'".to_string(),
            "dist/",
            UNREADABLE,
            false,
        ),
    ];
    for (script, at, why, code) in cases {
        let got = asked_of(&script, WITHIN).expect_err(&script);
        assert_eq!(matches!(got, Unread::Code(_)), code, "{script}: {got:?}");
        let got = String::from(got);
        assert!(
            got.starts_with(&format!("{at}: could not be read as JavaScript: "))
                && got.contains(why),
            "{script}: {got}"
        );
    }
    // The same words from a reader that ends well are its answer.
    assert_eq!(
        asked_of(&format!("head -c 4194304 >/dev/null; {done}"), WITHIN),
        Ok(())
    );
}

/// The words of a stand-in that speaks these, each a frame with no body.
fn spoken(words: &[Said]) -> String {
    let words: Vec<String> = words.iter().map(frame_of).collect();
    words.join("; ")
}

/// A list of files is taken from a reader only as the walk gives it: the
/// files it asked for and was given, each once, by name, the entry among
/// them. Whatever it asks beyond the walk's own ways ends it.
#[test]
fn a_reader_that_strays_from_the_walk_is_a_refusal() {
    let wants = |path: &str| Said::Wants(path.to_string());
    let reached = |paths: &[&str]| Said::Reached(Ok(paths.iter().map(|p| p.to_string()).collect()));
    let (a, z) = ("dist/driver/a.js", "dist/driver/z.js");
    let file = |path: &str| (path != "dist/none.js").then(String::new);
    let asked = |words: &[Said]| reaches_by(stand_in(&spoken(words)), ENTRY, &file, WITHIN);
    assert_eq!(
        asked(&[wants(ENTRY), wants(z), wants(a), reached(&[a, ENTRY, z])]),
        Ok([a, ENTRY, z].map(String::from).to_vec())
    );
    let mut many = vec![wants(ENTRY)];
    many.extend((0..joiner::FILES_MAX).map(|n| wants(&format!("dist/{n}.js"))));
    let mut all: Vec<String> = (0..joiner::FILES_MAX)
        .map(|n| format!("dist/{n}.js"))
        .collect();
    all.push(ENTRY.to_string());
    all.sort();
    many.push(Said::Reached(Ok(all)));
    for (what, words) in [
        (
            "one not asked for",
            vec![wants(ENTRY), reached(&[a, ENTRY])],
        ),
        (
            "one left out",
            vec![wants(ENTRY), wants(a), reached(&[ENTRY])],
        ),
        (
            "one said twice",
            vec![wants(ENTRY), wants(a), reached(&[a, a, ENTRY])],
        ),
        (
            "another order",
            vec![wants(ENTRY), wants(a), reached(&[ENTRY, a])],
        ),
        ("no entry", vec![wants(a), reached(&[a])]),
        ("nothing", vec![reached(&[])]),
        (
            "one asked for twice",
            vec![wants(ENTRY), wants(ENTRY), reached(&[ENTRY])],
        ),
        (
            "one that is not there",
            vec![
                wants(ENTRY),
                wants("dist/none.js"),
                reached(&["dist/none.js", ENTRY]),
            ],
        ),
        (
            "one after one that is not there",
            vec![
                wants("dist/none.js"),
                wants(ENTRY),
                reached(&[ENTRY, "dist/none.js"]),
            ],
        ),
        ("too many", many),
    ] {
        let why = asked(&words).expect_err(what);
        assert!(why.ends_with(UNREADABLE), "{what}: {why}");
    }
}

/// The most files the walk takes, some reached by two ways, and one more.
#[test]
fn the_most_files_an_entry_may_reach_are_walked_and_joined() {
    let most = joiner::FILES_MAX;
    for files in [most, most + 1] {
        let file = |path: &str| {
            let imports = |names: std::ops::Range<usize>| -> String {
                names.map(|n| format!("import \"./{n}.js\";\n")).collect()
            };
            if path == ENTRY {
                let all = imports(1..files);
                return Some(format!("{all}export function run(c) {{ return c; }}\n"));
            }
            let n: usize = path
                .strip_prefix("dist/driver/")?
                .strip_suffix(".js")?
                .parse()
                .ok()?;
            Some(imports(n + 1..(n + 3).min(files)))
        };
        let walked = reaches(ENTRY, &file, WITHIN);
        assert_eq!(walked, joiner::reaches(ENTRY, &file));
        assert_eq!(walked.is_ok(), files == most, "{walked:?}");
        let here = joiner::link(ENTRY, package(), "2.0.0", &file);
        assert_eq!(joined(&file), here);
    }
}

/// The densest code a file may hold is read, and three times of it is more
/// than the reader may map: a refusal, not a host without memory.
#[test]
fn code_that_needs_more_memory_than_the_reader_has_is_a_refusal() {
    let dense = |bytes: usize| format!("export const a = [\n{}];\n", times("a=>a,", bytes / 5));
    assert_eq!(vetted(&dense((8 << 20) - (64 << 10))), [""; 0]);
    let got = vetted(&dense(24 << 20));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(
        got[0].starts_with("dist/driver/main.js: could not be read as JavaScript: ")
            && got[0].ends_with("needs too much memory does"),
        "{got:?}"
    );
}

/// Past its time it is stopped and gone, whichever pipe it left full.
#[test]
fn a_reader_past_its_time_is_a_refusal_and_is_gone() {
    let d = TestDir::new("apart-late");
    let done = frame_of(&Said::Reached(Ok(Vec::new())));
    for (n, then) in [
        "exec sleep 600",
        "exec sleep 600 >&-",
        &format!("{done}; exec sleep 600"),
    ]
    .iter()
    .enumerate()
    {
        let pid = d.join(format!("pid{n}"));
        let script = format!("echo $$ >'{}'; {then}", pid.display());
        let began = Instant::now();
        let Err(Unread::Host(got)) = asked_of(&script, Duration::from_secs(2)) else {
            panic!("a late reader says nothing of the code");
        };
        assert!(
            got.ends_with("the reader took over 2 seconds: this host may be busy"),
            "{got}"
        );
        assert!(began.elapsed() < Duration::from_secs(20));
        let pid = std::fs::read_to_string(pid).unwrap();
        let left = std::path::Path::new("/proc").join(pid.trim());
        assert!(!left.exists(), "the reader {then:?} is still there");
    }
}

/// A caller that is killed takes its reader along in the middle of a parse,
/// though this test still holds both ends of the reader's pipes.
#[test]
fn a_reader_does_not_outlive_the_caller_that_started_it() {
    let d = TestDir::new("apart-orphan");
    let pid_file = d.join("pid");
    let script = "exec 3<&0; \"$0\" \"$1\" <&3 & echo $! >\"$2.new\"; mv \"$2.new\" \"$2\"; wait";
    let mut caller = Command::new("/bin/sh")
        .args(["-c", script])
        .arg(std::env::current_exe().unwrap())
        .arg(WORD)
        .arg(&pid_file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = caller.stdin.take().unwrap();
    let mut from = caller.stdout.take().unwrap();
    // Work for many times as long as the end may take.
    let text = "export const a = 1;\n".repeat(4 << 10);
    let count = 1000;
    let ask = Ask::Vet {
        name: "demo".to_string(),
        manifest: MANIFEST.to_string(),
        files: (0..count)
            .map(|n| (format!("dist/driver/{n}.js"), text.len()))
            .collect(),
    };
    to.write_all(&framed(&ask, count * text.len()).unwrap())
        .unwrap();
    for _ in 0..count {
        to.write_all(text.as_bytes()).unwrap();
    }
    // It has begun the first file.
    from.read_exact(&mut [0; 16]).unwrap();
    let pid = std::fs::read_to_string(&pid_file).unwrap();
    let reader = std::path::Path::new("/proc").join(pid.trim());
    assert!(reader.exists());
    caller.kill().unwrap();
    caller.wait().unwrap();
    // Its answer closes with it: the end of the stream is its end.
    let began = Instant::now();
    let mut rest = Vec::new();
    from.read_to_end(&mut rest).unwrap();
    let took = began.elapsed();
    let said = String::from_utf8_lossy(&rest);
    assert!(
        !said.contains("Vetted"),
        "it read on to its answer: {took:?}"
    );
    drop(to);
}

/// A connection of the operator's door is a thread that asks and ends. Each
/// asks here while others end around it, and no healthy reader is lost.
#[test]
fn threads_that_end_take_no_reader_of_another_along() {
    std::thread::scope(|s| {
        for asker in 0..8 {
            s.spawn(move || {
                for turn in 0..5 {
                    // One asker of two is slow, so readers are at work
                    // while the threads of quick ones end.
                    let lines = if asker % 2 == 0 { 1 } else { 20_000 };
                    let code = format!("export {{}};\n{}", "f();\n".repeat(lines));
                    let ended = std::thread::spawn(move || vetted(&code)).join().unwrap();
                    assert_eq!(ended, [""; 0], "asker {asker}, turn {turn}");
                }
            });
        }
    });
}

#[test]
fn a_reader_is_given_nothing_of_the_environment() {
    let ask = Ask::Reaches {
        entry: ENTRY.to_string(),
    };
    let mut c = stand_in("[ -z \"$TEHAS_LAW\" ] && exit 3; exit 4");
    c.env("TEHAS_LAW", "seen");
    let got = converse(c, &ask, [], &|_| None, WITHIN).map(|_| ());
    assert!(String::from(got.unwrap_err()).ends_with("ended with status 3"));
}

#[test]
fn a_program_that_cannot_be_started_is_a_refusal() {
    let ask = Ask::Reaches {
        entry: ENTRY.to_string(),
    };
    let none = Command::new("/nonexistent/reader");
    let got = converse(none, &ask, [], &|_| None, WITHIN).map(|_| ());
    let Err(Unread::Host(why)) = got else {
        panic!("it says nothing of the code");
    };
    assert!(why.contains("could not be started"), "{why}");
}

/// The reader of [`own`] behind the shell's words `first`.
fn own_after(first: &str) -> Command {
    let mut c = stand_in(&format!("{first}; exec \"$0\" \"$1\""));
    c.arg(std::env::current_exe().unwrap()).arg(WORD);
    c
}

/// Vetting passes on the answer to vetting alone, whatever else a reader
/// that ends well says.
#[test]
fn an_answer_of_another_kind_passes_no_plugin() {
    let by = |said: Said| {
        let all = files("export {};\n");
        vet_by(stand_in(&frame_of(&said)), "demo", MANIFEST, &all, WITHIN)
    };
    assert_eq!(by(Said::Vetted(Vec::new())).unwrap().refusals, [""; 0]);
    for said in [
        Said::Reached(Ok(Vec::new())),
        Said::Reached(Err("no".to_string())),
        Said::Linked(Ok(())),
        Said::Linked(Err("no".to_string())),
    ] {
        let why = by(said).unwrap_err();
        assert!(why.ends_with(UNREADABLE), "{why}");
    }
}

/// What a reader says goes to a person's terminal: no character of it
/// stands there unseen.
#[test]
fn no_word_of_a_reader_stands_raw_in_a_refusal() {
    let raw = "dist/\u{1b}[2Ka\n\u{202e}.js";
    let clean = |why: &str| coded(why) == why;
    let begins = frame_of(&Said::Begins(raw.to_string()));
    let why = String::from(asked_of(&format!("{begins}; kill -6 $$"), WITHIN).unwrap_err());
    assert!(clean(&why) && why.contains("dist/"), "{why:?}");
    let vetted = stand_in(&frame_of(&Said::Vetted(vec![raw.to_string()])));
    let got = vet_by(vetted, "demo", MANIFEST, &files(""), WITHIN).unwrap();
    assert!(clean(&got.refusals[0]), "{got:?}");
    let reached = stand_in(&frame_of(&Said::Reached(Err(raw.to_string()))));
    let why = reaches_by(reached, ENTRY, &|_| None, WITHIN).unwrap_err();
    assert!(clean(&why), "{why:?}");
}

/// A list of refusals is cut where one answer is full, however its
/// characters are written, and never to nothing.
#[test]
fn refusals_are_cut_to_what_one_answer_holds() {
    let fits = |list: &[String]| {
        let head = framed(&Said::Vetted(list.to_vec()), 0).unwrap();
        lengths(head.first_chunk().unwrap()).is_ok()
    };
    let few = vec!["a".to_string(); 1000];
    assert_eq!(cut(few.clone()).unwrap(), few);
    for each in ["a".repeat(60), "\u{1}".repeat(60)] {
        let many = vec![each; 400_000];
        assert!(!fits(&many));
        let got = cut(many.clone()).unwrap();
        let (last, kept) = got.split_last().unwrap();
        assert!(fits(&got) && last == MORE && kept == &many[..kept.len()]);
        assert!(!fits(&many[..kept.len() + 20]), "{} are kept", kept.len());
    }
    let one = vec!["a".repeat(HEAD_MAX as usize)];
    assert_eq!(cut(one).unwrap(), [MORE]);
}

/// Every way out ends all that the reader started, a good answer too.
#[test]
fn nothing_a_reader_started_is_left_alive() {
    let d = TestDir::new("apart-group");
    let done = frame_of(&Said::Reached(Ok(Vec::new())));
    for (n, (forks, then)) in [
        // It holds neither pipe, so the answer is taken at once.
        ("sleep 600 <&- >&- &", done.clone()),
        // It holds both, so the answer never closes.
        ("sleep 600 &", done),
        ("sleep 600 &", "kill -9 $$".to_string()),
        (
            "sleep 600 &",
            "echo this is no answer of a reader".to_string(),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let pid = d.join(format!("pid{n}"));
        let script = format!("{forks} echo $! >'{}'; {then}", pid.display());
        let got = asked_of(&script, Duration::from_secs(2));
        assert_eq!(got.is_ok(), n == 0, "{script}: {got:?}");
        let pid = std::fs::read_to_string(pid).unwrap();
        let status = std::path::Path::new("/proc")
            .join(pid.trim())
            .join("status");
        // Killed is enough: who waits for it then is the host's to say. It is
        // Z until then, and X for a moment while the kernel takes it away.
        // One look decides, so no second one meets it in another state.
        let began = Instant::now();
        while let Ok(now) = std::fs::read_to_string(&status) {
            let state = now.lines().find(|l| l.starts_with("State:"));
            let state = state.unwrap_or("no state");
            if state.starts_with("State:\tZ") || state.starts_with("State:\tX") {
                break;
            }
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "{script}: its child is still there, {state}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

/// A host's own lower limit stays, and a good plugin is read under it. Code
/// that then runs out of memory says nothing of the plugin.
#[test]
fn a_lower_limit_of_the_host_stays_and_refuses_no_good_plugin() {
    let by =
        |limit: &str, main: &str| vet_by(own_after(limit), "demo", MANIFEST, &files(main), WITHIN);
    for limit in ["ulimit -v 1500000", "ulimit -t 30", "ulimit -c 0"] {
        let got = by(limit, "export {};\n").expect(limit);
        assert_eq!(got.refusals, [""; 0], "{limit}");
    }
    let dense = format!("export const a = [\n{}];\n", times("a=>a,", 1 << 20));
    let deep = "[\n".repeat(100_000);
    for code in [dense, deep] {
        let why = by("ulimit -v 400000", &code).unwrap_err();
        assert!(why.ends_with("a limit of this host"), "{why}");
    }
}

/// A reader at work: what it may use, what it was handed, and that it says
/// when the host holds it lower. The shell in front of it opens a file it
/// never closes, as one that holds a lock does.
#[test]
fn a_reader_at_work_has_its_limits_and_nothing_of_the_caller() {
    let d = TestDir::new("apart-at-work");
    let lock = d.join("lock");
    let mut child = own_after(&format!("exec 7>'{}'", lock.display()))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let ask = Ask::Reaches {
        entry: ENTRY.to_string(),
    };
    let mut to = child.stdin.take().unwrap();
    to.write_all(&framed(&ask, 0).unwrap()).unwrap();
    // It waits for the file it asked for.
    let mut from = child.stdout.take().unwrap();
    from.read_exact(&mut [0; 16]).unwrap();
    let at = std::path::Path::new("/proc").join(child.id().to_string());
    let limits = std::fs::read_to_string(at.join("limits")).unwrap();
    let of = |name: &str| -> Vec<String> {
        let line = limits.lines().find(|l| l.starts_with(name)).unwrap();
        let words = line[name.len()..].split_whitespace();
        words.take(2).map(String::from).collect()
    };
    assert_eq!(of("Max cpu time"), ["60", "65"]);
    assert_eq!(of("Max core file size"), ["0", "0"]);
    assert_eq!(of("Max address space"), ["2147483648", "2147483648"]);
    let mut open: Vec<String> = std::fs::read_dir(at.join("fd"))
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .collect();
    open.sort();
    assert_eq!(open, ["0", "1", "2"]);
    child.kill().unwrap();
    child.wait().unwrap();
}

/// A caller that went before the reader was ready to go with it: nobody
/// hears it, and it does not wait for an ask that will not come.
#[test]
fn a_reader_whose_caller_is_already_gone_ends() {
    let (from, to) = std::io::pipe().unwrap();
    drop(from);
    let mut command = own();
    let mut child = command.stdin(Stdio::piped()).stdout(to).spawn().unwrap();
    // The ask's pipe stays open.
    let _to = child.stdin.take().unwrap();
    let began = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if began.elapsed() > Duration::from_secs(20) {
            child.kill().unwrap();
            child.wait().unwrap();
            break None;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let status = status.expect("it waits for an ask");
    assert_eq!(status.code(), Some(exit::FAILED.into()));
}

/// The name of a test program, which the hook of the tests asks for.
const COPY: &str = "copy-0123456789abcdef";

/// Run in the copy by the law below: it puts another program in its own
/// place, as an update does, and then vets.
#[test]
fn a_replaced_program_reads_on() {
    let me = std::env::current_exe().unwrap();
    if !me.ends_with(COPY) {
        return;
    }
    std::fs::remove_file(&me).unwrap();
    crate::testing::write_exe(&me, "#!/bin/sh\nexit 9\n").unwrap();
    assert_eq!(vetted("export {};\n"), [""; 0]);
    eprintln!("read by the program that ran");
}

#[test]
fn a_program_replaced_while_it_runs_is_still_its_own_reader() {
    let d = TestDir::new("apart-replaced");
    let copy = d.join(COPY);
    crate::testing::copy_exe(std::env::current_exe().unwrap(), &copy).unwrap();
    let out = Command::new(&copy)
        .args([
            "--exact",
            "plugin::apart::tests::a_replaced_program_reads_on",
            "--nocapture",
        ])
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{said}");
    assert!(said.contains("read by the program that ran"), "{said}");
}
