//! `cargo xtask gh-lines`: every `gh` line that a pi-rukas builds, runs or
//! teaches, held to api/forge/subset.toml and to tehas-forge itself. In a
//! cycle's container `gh` is tehas-forge, which refuses a line outside that
//! table, so a pi-rukas that brings a new one is found here and not in a cycle.
//!
//!   --root     the checkout whose table is read
//!   --source   a clone of pi-rukas
//!   --commit   the commit of it that the sandbox image is built on
//!   --face     the program tehas-forge, which each line is given to as `gh`
//!   --unknown  what a line that is not known does: `stop` ends with 1, `name`
//!              names it and ends with 0
//!
//! Read are the string literals of extension/src without its tests, where the
//! table's places are: a literal with `gh` and its words in it, and the words
//! beside a literal `gh` that is run. What the program fills in is a hole. A
//! line is known when a row of the table has its shape and tehas-forge takes
//! it with a value in each hole; a row of phase 4 is known and refused.
//!
//! What this does not see at all: a call whose program is no literal `gh`, and
//! a line taught in a file that is no program (agents-base, modules, skill). A
//! flag or a field that comes from another place is not seen either: such a line
//! is named as read in part, and what is read as prose, as a bare name or as the
//! word alone is named too. The words of a call are never read as prose.
//!
//! Exit: 0 as `--unknown` says; 1 an unknown line, or anything that cannot be
//! measured, whatever `--unknown` says: a source or a program that is not
//! there, a file that does not read as TypeScript, no line at all; 64 usage.

use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use tehas_core::outln;
use tehas_core::sandbox::{FORGE_DIR, FORGE_SOCKET};

use crate::notes;
use source::HOLE;
use table::Row;

mod lines;
mod source;
mod table;

const USAGE: &str = "xtask: usage: xtask gh-lines --root <dir> --source <clone> --commit <sha> --face <file> --unknown stop|name";

const GH: &str = "gh";
const TABLE: &str = "api/forge/subset.toml";
const SOURCE: &str = "extension/src";

/// Lines that no row is found for and that a person has read, by why none is
/// needed or which it is: each with its file. `{}` is a hole.
const LEFT_OUT: &[(&str, &[(&str, &str)])] = &[
    (
        "told to a person",
        &[
            (
                "work-driver-explain-step-failed.ts",
                "pr merge {} --squash --delete-branch",
            ),
            (
                "work-driver-handoff-recovery-caps.ts",
                "issue close {} --comment Verified complete by /work — see prior PR",
            ),
            (
                "work-driver-handoff-recovery-caps.ts",
                "issue comment {} --body Additional context: {}",
            ),
            ("work-driver-handoff-recovery-caps.ts", "issue edit {}"),
            (
                "work-driver-handoff-recovery-caps.ts",
                "pr close {} --comment Superseded; restarting via /work",
            ),
            (
                "work-driver-handoff-recovery-caps.ts",
                "pr view {} --json state,mergeable,files",
            ),
            ("work-driver-handoff-recovery-caps.ts", "pr view {} --web"),
            (
                "work-driver-handoff-recovery-caps.ts",
                "api repos/{}/{}/issues/{} --jq .body",
            ),
            ("work-driver-handoff-recovery-plan.ts", "issue edit {}"),
            ("work-driver-issue-closed.ts", "issue reopen {}"),
            ("work-driver-lifecycle.ts", "issue reopen {}"),
            ("work-queue-cap.ts", "issue reopen {}"),
        ],
    ),
    (
        "what the merge guard answers, to an agent too: typed so, tehas-forge refuses it",
        &[("merge-refusals.ts", "pr merge {}")],
    ),
    (
        "a name in what a guard or a report says",
        &[
            ("gh-json-unsupported.ts", "{}"),
            ("slow-notice-ci-wait.ts", "pr checks … --watch"),
        ],
    ),
    (
        "nothing calls its builder",
        &[("forge-commands.ts", "run watch {}")],
    ),
    (
        "a line of pr-create, with its body alone",
        &[("work-driver-prompts-late.ts", "pr create --body-file {}")],
    ),
    (
        "the rows api-branch and api-branch-rules: the place builds the whole path elsewhere",
        &[("lean/ci-deps.ts", "api {}")],
    ),
    (
        "taught to a planner without --json: tehas-forge refuses it as typed",
        &[
            (
                "plan-investigate.ts",
                "issue list --state all --search {} --limit 10",
            ),
            (
                "plan-duplicate-risk.ts",
                "issue list --state all --search {} --limit 10",
            ),
        ],
    ),
];

/// An entry of [`LEFT_OUT`] whose line says nothing of what is asked, and at how
/// many places a person has read it: one more is another call.
const HELD: (&str, usize) = ("extension/src/lean/ci-deps.ts: gh api {}", 2);

/// Each entry of [`LEFT_OUT`] as its place and line, with its why.
fn entries() -> impl Iterator<Item = (String, &'static str)> {
    let said = |(file, line)| format!("{SOURCE}/{file}: gh {line}");
    let all = LEFT_OUT.iter();
    all.flat_map(move |(why, lines)| lines.iter().map(move |l| (said(*l), *why)))
}

/// What the command says and ends with.
struct Told {
    code: u8,
    out: String,
    err: String,
}

pub fn run(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let told = told(&args, &Path::new(FORGE_DIR).join(FORGE_SOCKET));
    if !told.out.is_empty() {
        outln!("{}", told.out);
    }
    if !told.err.is_empty() {
        eprintln!("{}", told.err);
    }
    ExitCode::from(told.code)
}

/// The command with these words, where a tehas-forge would ask `socket`: the
/// container's one place, but for the tests, whose stand-in asks none.
fn told(args: &[&str], socket: &Path) -> Told {
    let failed = |code, err: String| Told {
        code,
        out: String::new(),
        err,
    };
    let ["--root", root, "--source", clone, "--commit", commit, "--face", face, "--unknown", unknown @ ("stop" | "name")] =
        *args
    else {
        return failed(64, USAGE.to_string());
    };
    // A bare name would be looked up in PATH.
    if !face.contains('/') {
        let why = "xtask: gh-lines: --face is a path with a / in it";
        return failed(64, format!("{USAGE}\n{why}"));
    }
    let ask = |words: &[String]| asked(face, words);
    let done = std::fs::read_to_string(Path::new(root).join(TABLE))
        .map_err(|e| format!("{TABLE}: {e}"))
        .and_then(|table| table::rows(&table).map_err(|why| format!("{TABLE}: {why}")))
        .and_then(|rows| {
            sound(&ask, socket)?;
            measure(&rows, &files(clone, commit)?, &ask)
        });
    let found = match done {
        Ok(found) => found,
        Err(why) => {
            return failed(
                1,
                format!("gh-lines: not measured, and that is no pass: {why}"),
            );
        }
    };
    Told {
        code: u8::from(!found.unknown.is_empty() && unknown != "name"),
        out: found.report(commit),
        err: String::new(),
    }
}

/// The files of `extension/src` at `commit` with the word `gh` in them, but
/// for the tests.
fn files(clone: &str, commit: &str) -> Result<Vec<(String, String)>, String> {
    let git = |args: &[&str]| {
        notes::git(Path::new(clone), args)
            .ok_or_else(|| format!("pi-rukas at {commit} cannot be read in {clone}"))
    };
    let tree = format!("{commit}^{{tree}}");
    git(&["rev-parse", "--verify", "--quiet", &tree])
        .map_err(|_| format!("there is no commit {commit} of pi-rukas in {clone}"))?;
    let all = git(&["ls-tree", "-r", "--name-only", "-z", commit, "--", SOURCE])?;
    let code = |f: &&str| {
        [".ts", ".tsx", ".mts", ".cts", ".js", ".mjs", ".cjs"]
            .iter()
            .any(|end| f.ends_with(end))
            && !f.contains(".test.")
    };
    let names: Vec<&str> = all.split('\0').filter(code).collect();
    if names.is_empty() {
        return Err(format!("pi-rukas at {commit} has no program in {SOURCE}"));
    }
    let text = |name: &str| {
        Ok((
            name.to_string(),
            git(&["show", &format!("{commit}:{name}")])?,
        ))
    };
    names.into_iter().map(text).collect()
}

/// The status of tehas-forge run as `gh` with these words, and what it prints.
/// Nothing hears it: outside a container its socket is not there.
fn asked(face: &str, words: &[String]) -> Result<(i32, String), String> {
    let out = Command::new(face)
        .arg0(GH)
        .args(words)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{face}: {e}"))?;
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let status = out.status.code();
    Ok((
        status.ok_or_else(|| format!("{face}: {}", out.status))?,
        said,
    ))
}

type Ask<'a> = &'a dyn Fn(&[String]) -> Result<(i32, String), String>;

/// The status of a line outside the table.
const OUTSIDE: i32 = 64;

/// Whether the program is tehas-forge, with nothing behind it that would do
/// what it is asked, and refuses what is no line.
fn sound(ask: Ask<'_>, socket: &Path) -> Result<(), String> {
    if socket.exists() {
        return Err(format!(
            "{} is here, and a line would be made",
            socket.display()
        ));
    }
    let (status, said) = ask(&["--version".to_string()])?;
    if status != 0 || !said.contains("tehas-forge") {
        return Err(format!(
            "the program of --face is not tehas-forge: {status} {said:?}"
        ));
    }
    match ask(&["no-line".to_string()])?.0 {
        OUTSIDE => Ok(()),
        status => Err(format!("tehas-forge ends with {status} on what is no line")),
    }
}

/// What came of a measuring, a place each as `path:line`.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Found {
    /// The places of a line that is known, with how many of them are read in
    /// part.
    known: usize,
    /// Each with its line and why it is not known.
    unknown: Vec<String>,
    /// A line some of whose words the place does not say.
    in_part: Vec<String>,
    /// The rows that no place has.
    unused: Vec<String>,
    /// A line of [`LEFT_OUT`], with why.
    left_out: Vec<String>,
    /// The entries of [`LEFT_OUT`] that no place has.
    idle: Vec<String>,
    /// What is read as prose or as a command's bare name.
    no_line: Vec<String>,
    /// The word `gh` alone.
    alone: Vec<String>,
}

impl Found {
    fn report(&self, commit: &str) -> String {
        let groups = [
            ("in no row of the table", &self.unknown),
            (
                "known by the words at the place, with others from elsewhere that are not read",
                &self.in_part,
            ),
            ("a row that no place has any more", &self.unused),
            ("left out, as a person has read them", &self.left_out),
            ("an entry of LEFT_OUT that no place has", &self.idle),
            ("not read as a line", &self.no_line),
            ("the word alone, not seen to be run", &self.alone),
        ];
        let mut out = format!(
            "gh-lines: pi-rukas {commit}: {} places of a known line, {} of one that is not known\n",
            self.known,
            self.unknown.len()
        );
        for (what, places) in groups {
            out += &format!("\n{what}: {}\n", places.len());
            for place in places {
                out += &format!("  {place}\n");
            }
        }
        out.trim_end().to_string()
    }
}

/// How a line stands to the table.
enum Judged {
    Known(Vec<usize>),
    InPart(Vec<usize>),
    /// Why.
    Unknown(String),
}

fn judge(rows: &[Row], said: &lines::Said, ask: Ask<'_>) -> Result<Judged, String> {
    // Words that another place adds to: which row it is, is not said here.
    if said.spread {
        let here = said.words.iter().take_while(|w| *w != &HOLE.to_string());
        let here: Vec<String> = here.cloned().collect();
        let of: Vec<usize> = (0..rows.len())
            .filter(|n| rows[*n].begins(&here, &said.words))
            .collect();
        if !here.is_empty() && !of.is_empty() {
            return Ok(Judged::InPart(Vec::new()));
        }
    }
    let fits = |n: usize| Some((n, rows[n].fit(&said.words)?));
    let mut fits: Vec<(usize, table::Fit)> = (0..rows.len()).filter_map(fits).collect();
    // Each word of a call with no spread is there, and is one word: one that no
    // row has a place for is not a part that comes from elsewhere.
    fits.retain(|(_, fit)| !said.run || said.spread || fit.tight());
    fits.sort_by_key(|(_, fit)| fit.rank());
    let Some(best) = fits.first().map(|(_, fit)| fit.rank()) else {
        return Ok(Judged::Unknown("no row has its shape".to_string()));
    };
    fits.retain(|(_, fit)| fit.rank() == best);
    let of = fits.iter().map(|(n, _)| *n).collect();
    let mut whole = fits.iter().all(|(_, fit)| !fit.open);
    for (n, fit) in fits.iter().filter(|(n, _)| rows[*n].served) {
        let Some(words) = &fit.words else {
            whole = false;
            continue;
        };
        if ask(words)?.0 == OUTSIDE {
            let why = format!(
                "tehas-forge refuses it, though it has the shape of {}",
                rows[*n].id
            );
            return Ok(Judged::Unknown(why));
        }
    }
    Ok(match whole {
        true => Judged::Known(of),
        false => Judged::InPart(of),
    })
}

/// Whether the words are a sentence that names a command, or the command's
/// bare name, and not a line to run.
fn no_line(words: &[String]) -> bool {
    let plain = |w: &String| w.chars().all(|c| c.is_ascii_lowercase() || c == '-');
    let flag = |w: &String| w.starts_with('-');
    let prose = |w: &String| {
        let w = w.trim_end_matches(|c: char| ",:;.!?)'".contains(c));
        !w.is_empty() && w.chars().all(|c| c.is_alphabetic() || c == '\'')
    };
    let Some(first) = words.first() else {
        return true;
    };
    let named = |w: &String| (plain(w) && !w.is_empty()) || w == &HOLE.to_string();
    if !named(first) && !flag(first) {
        return true;
    }
    if words.len() <= 2 && words.iter().all(|w| plain(w) && !flag(w)) {
        return true;
    }
    // Words in a row are prose, but not where a flag stands beside them.
    let flags = words.iter().any(flag);
    let mut value = false;
    words.iter().enumerate().any(|(n, word)| {
        let of_flag = std::mem::replace(&mut value, flag(word));
        let sentence = word.ends_with([':', ',']) || (n < 2 && word.ends_with(['.', ')', '`']));
        !of_flag && (sentence || (n >= 2 && !flags && prose(word)))
    })
}

pub(crate) fn measure(
    rows: &[Row],
    files: &[(String, String)],
    ask: Ask<'_>,
) -> Result<Found, String> {
    let mut found = Found::default();
    let (mut used, mut left) = (BTreeSet::new(), BTreeMap::new());
    for (path, text) in files.iter().filter(|(_, text)| text.contains(GH)) {
        let toks = source::read(text).map_err(|why| format!("{path}:{why}"))?;
        let says = lines::of(&toks);
        found
            .alone
            .extend(says.alone.iter().map(|n| format!("{path}:{n}")));
        for said in says.lines {
            let line = said.words.join(" ").replace(HOLE, "{}");
            let place = format!("{path}:{}: gh {line}", said.line);
            let entry = format!("{path}: gh {line}");
            match judge(rows, &said, ask)? {
                Judged::Known(of) => {
                    found.known += 1;
                    used.extend(of);
                }
                _ if !said.run && no_line(&said.words) => found.no_line.push(place),
                Judged::InPart(of) => {
                    found.known += 1;
                    used.extend(of);
                    found.in_part.push(place);
                }
                Judged::Unknown(why) => match entries().find(|(e, _)| *e == entry) {
                    Some((_, why)) => {
                        let held = (entry == HELD.0).then_some(HELD.1);
                        let places: &mut usize = left.entry(entry).or_default();
                        *places += 1;
                        match held.filter(|most| *places > *most) {
                            Some(most) => found.unknown.push(format!(
                                "{place} (a person has read {most} places of it, and this is one more)"
                            )),
                            None => found.left_out.push(format!("{place} ({why})")),
                        }
                    }
                    None => found.unknown.push(format!("{place} ({why})")),
                },
            }
        }
    }
    if found.known == 0 {
        return Err(format!(
            "no gh line of the table is found in the {} files of {SOURCE}, so its layout is not one that this reads; {} not known{}",
            files.len(),
            found.unknown.len(),
            found.unknown.iter().map(|l| format!("\n  {l}")).collect::<String>()
        ));
    }
    let unused = rows.iter().enumerate().filter(|(n, _)| !used.contains(n));
    found.unused = unused.map(|(_, row)| row.id.clone()).collect();
    let idle = entries().map(|(entry, _)| entry);
    found.idle = idle.filter(|e| !left.contains_key(e)).collect();
    Ok(found)
}

#[cfg(test)]
mod command_tests;
#[cfg(test)]
mod tests;
