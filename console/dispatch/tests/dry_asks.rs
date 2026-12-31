//! Where the poll may ask whether it is dry. A rule that asks it for itself, and
//! then writes nothing without a word, makes `tehas dispatch --dry-run` untrue: a
//! dry poll of a real factory once said nothing of a comment that the next poll
//! wrote on an issue. So a rule acts through `Poll::act`, and a step beside the
//! rules through `beside` or the finish's hands, each of which says what a dry
//! poll would do. What asks for itself is listed here with its reason.

use std::fs;
use std::path::{Path, PathBuf};

use tehas_core::testing::product_code;

/// Each function that asks, how often, and for what.
const ASKS: &[(&str, &str, usize, &str)] = &[
    (
        "plan.rs",
        "plan_new",
        1,
        "a hold that a dry poll says each time",
    ),
    ("retry.rs", "questions", 1, "the same"),
    ("retry.rs", "mesh_ok", 1, "the same"),
    (
        "decide.rs",
        "act_or_say",
        1,
        "THE PLACE: a rule's act, or what a dry poll says for it",
    ),
    (
        "decide.rs",
        "log_done",
        1,
        "a line of something done, which a dry poll words itself",
    ),
    (
        "decide.rs",
        "read_only_ran",
        1,
        "a line for whoever runs a dry poll by hand",
    ),
    (
        "decide.rs",
        "run",
        2,
        "the count for the host's own demand file; the line of a pause",
    ),
    (
        "decide.rs",
        "start_work",
        1,
        "a hold that a dry poll says each time",
    ),
    ("decide.rs", "room", 2, "the same; the host's own report"),
    (
        "decide.rs",
        "branch_check",
        2,
        "the host's own note of what it said last, written and taken away",
    ),
    (
        "decide.rs",
        "candidates",
        2,
        "how much room there is; that there is nothing to do",
    ),
    (
        "poll.rs",
        "failed_read",
        1,
        "the host's own record of failed reads",
    ),
    (
        "poll.rs",
        "beside",
        1,
        "THE PLACE for a step beside the rules",
    ),
    (
        "poll.rs",
        "runs_tidy",
        1,
        "tidy is told, and says what it would do",
    ),
    (
        "poll.rs",
        "run",
        1,
        "the poll's end: its cost, the status files and the sample, all of the host",
    ),
    (
        "poll.rs",
        "run_poll",
        6,
        "the lock and its words; what the host keeps of a poll, the count of the trees' ages with it",
    ),
    (
        "poll.rs",
        "body",
        8,
        "the host's own files; a plugin's gate, which is not asked; the image, which is not asked",
    ),
    (
        "poll.rs",
        "acted",
        1,
        "an event for the plugins of the host",
    ),
    (
        "poll.rs",
        "keep",
        1,
        "the host's own record of a failed end",
    ),
    ("poll.rs", "drop", 1, "the same"),
    (
        "poll.rs",
        "goes_on",
        2,
        "THE PLACE for the hands of a finish",
    ),
    (
        "poll.rs",
        "run",
        1,
        "the wall behind the finish's question whether it goes",
    ),
    (
        "poll.rs",
        "post",
        1,
        "the finish's comment, said in the words of its action",
    ),
    ("poll.rs", "sweep_locks", 1, "says what it would remove"),
];

/// The files that decide and apply a poll.
fn sources() -> Vec<PathBuf> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let decide = fs::read_dir(src.join("decide")).unwrap();
    let mut all: Vec<PathBuf> = decide.map(|e| e.unwrap().path()).collect();
    all.extend([src.join("decide.rs"), src.join("poll.rs")]);
    all.sort();
    all
}

/// The questions in `text` outside its tests, by the function they stand in.
fn asks(text: &str) -> Vec<(String, usize)> {
    let text = product_code(text);
    let mut found: Vec<(String, usize)> = Vec::new();
    let mut inside = String::new();
    for line in text.lines().map(str::trim) {
        if line.starts_with("//") {
            continue;
        }
        if let Some((_, rest)) = line.split_once("fn ") {
            let name = rest.split(['(', '<']).next().unwrap_or("");
            if !name.is_empty() && !line.contains("FnOnce") {
                inside = name.to_string();
            }
        }
        let words = [
            "if dry",
            "if !dry",
            "&& dry",
            "&& !dry",
            "(dry",
            "(!dry",
            "| !dry",
            "self.dry",
            "match dry",
        ];
        let own = ["(dry,", "(dry: ", "self.dry =", "dry_run: dry"];
        if words.iter().any(|w| line.contains(w)) && !own.iter().any(|w| line.contains(w)) {
            match found.last_mut().filter(|(name, _)| *name == inside) {
                Some((_, n)) => *n += 1,
                None => found.push((inside.clone(), 1)),
            }
        }
    }
    found
}

#[test]
fn a_poll_asks_whether_it_is_dry_only_where_it_is_listed() {
    let mut found = Vec::new();
    for path in sources() {
        let file = path.file_name().unwrap().to_string_lossy().into_owned();
        for (name, n) in asks(&fs::read_to_string(&path).unwrap()) {
            found.push((file.clone(), name, n));
        }
    }
    let listed: Vec<_> = (ASKS.iter())
        .map(|(file, name, n, _)| (file.to_string(), name.to_string(), *n))
        .collect();
    assert_eq!(
        found, listed,
        "act through Poll::act or beside, which say what a dry poll would do"
    );
}
