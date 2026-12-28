//! The one asker of the token command. Every program that needs the host's
//! token asks it of the command through here, in one shape: the command's
//! own words, its standard input closed, sixty seconds of bound, and the
//! answer read as one line. What comes back is a [`Secret`]: it prints as
//! its Debug says, never as itself; the lines the command said on its own
//! standard error are passed on to the asker's, for they carry the warnings
//! of the settings load and never a token. The rows are closed, the programs
//! are closed, and a caller that runs in a cleared world, as the setup road
//! does, hands its own variables in beside the ask.

use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use tehas_ports::{At, Secret, Token};

use crate::call;
use crate::home::{Home, TokenDir};
use crate::settings::load::Vars;

/// How long one ask waits: the same sixty seconds the push road gives the
/// token call.
pub const TOKEN_BOUND: Duration = Duration::from_secs(60);

/// The longest line a token of the host ever is: the answer is read whole
/// or refused, never held past its shape. The installation tokens took the
/// shape of `ghs_`, the id of the App, an underscore and a JWT of dots,
/// dashes and underscores in October 2026 (github.blog, changelog of
/// 2026-04-24 and 2026-10-02), some five hundred twenty characters: the
/// bound stands above that with room, as no law may refuse a real token.
const TOKEN_MAX: usize = 4096;

/// The program that mints, closed to the two shapes of the token command:
/// no caller brings words of its own to the ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Program {
    /// The console beside the command: `console tehasbot adapter-token`.
    Console(PathBuf),
    /// The home's own bin: `home/bin/tehasbot adapter-token`.
    Home(PathBuf),
}

impl Program {
    /// The console this host's token command goes through, found in one
    /// order and no other: the names a test sets, then the `console` that
    /// stands in the folder of the running binary, where install.sh puts
    /// the two together, and else the home's own bin, which a load names
    /// by `TEHAS_HOME`. No other way, no other name.
    pub fn of_this_host(lookup: &dyn Fn(&str) -> Option<String>) -> Program {
        let set = |name: &str| lookup(name).filter(|v| !v.is_empty());
        if let Some(console) = set("TEHAS_CONSOLE_CMD").or_else(|| set("TEHAS_CONSOLE")) {
            return Program::Console(console.into());
        }
        if let Some(beside) = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("console")))
            .filter(|console| console.is_file())
        {
            return Program::Console(beside);
        }
        Program::Home(set("TEHAS_HOME").map_or_else(PathBuf::new, PathBuf::from))
    }

    /// Whether the command of this program is this very process: the
    /// console named is the running binary itself, so the ask of it is an
    /// ask of the function in the process and the own program stands no
    /// child of itself. The one question, asked of `current_exe` here and
    /// nowhere else beside [`Program::of_this_host`].
    pub fn is_this_process(&self) -> bool {
        match self {
            Program::Console(bin) => std::env::current_exe().is_ok_and(|exe| exe == *bin),
            Program::Home(_) => false,
        }
    }
}

/// The row of the ask, closed: each row is a word the command knows, never
/// a free word of the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    /// The bare ask: the host's own token.
    Host,
    /// `--cycle`: the cycle's narrowed token.
    Cycle,
    /// `--session`: the session's token.
    Session,
    /// `--lend`: the token the host's supervisor lends its own calls for a
    /// container, a cycle's one merge among them. Asked through
    /// [`lent_token_ask`] alone.
    Lend,
    /// `--read`: the read row the plugin gate asks.
    Read,
    /// `--release`: the update's read of the instance's release repository,
    /// narrowed to that repository alone and never asked of the built-in
    /// one (tehas-app/tehas-factory#5622).
    Release,
}

impl Row {
    /// The command's own word for this row; the bare ask carries none.
    fn word(self) -> Option<&'static str> {
        match self {
            Row::Host => None,
            Row::Cycle => Some("--cycle"),
            Row::Session => Some("--session"),
            Row::Lend => Some("--lend"),
            Row::Read => Some("--read"),
            Row::Release => Some("--release"),
        }
    }

    /// The one pairing of row and kept folder, owned here beside the asker.
    pub fn kept_dir(self) -> TokenDir {
        match self {
            Row::Host => TokenDir::App,
            Row::Cycle => TokenDir::Cycle,
            Row::Session => TokenDir::Session,
            Row::Lend => TokenDir::Lend,
            Row::Read => TokenDir::Access,
            Row::Release => TokenDir::Release,
        }
    }
}

/// The status the token command ends with when the App is not installed
/// on the repository of the `--release` row: the one refusal after which
/// the release read goes out as nobody (tehas-app/tehas-factory#5622).
/// Every other failure of that row ends the read with its cause.
pub const NOT_INSTALLED: u8 = 3;

/// The status the token command ends with when the code host refused the
/// `--lend` row's mint and the App's installation lacks one of the row's
/// permissions: the one refusal after which the supervisor lends the
/// container's own row. A mint refused for any other cause, a rate limit
/// among them, ends 1.
pub const NOT_GRANTED: u8 = 4;

/// The status the token command ends with when the upstream answered the
/// `--session` row's mint that it is busy: it mints once a minute for a
/// scope, so the same ask may pass a minute later. Every other row ends 1
/// for it.
pub const BUSY: u8 = 5;

/// Why the command gave no token, in its own line: the App is not
/// installed on the repository the row names ([`NOT_INSTALLED`]), its
/// installation lacks a permission of the row ([`NOT_GRANTED`]), the
/// upstream is busy ([`BUSY`]), or any other cause.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The command ended [`NOT_INSTALLED`].
    NotInstalled(String),
    /// The command ended [`NOT_GRANTED`].
    NotGranted(String),
    /// The command ended [`BUSY`].
    Busy(String),
    /// Any other refusal.
    Failed(String),
}

impl Refused {
    /// The command's own line, or what stands for it.
    pub fn line(&self) -> &str {
        match self {
            Refused::NotInstalled(line)
            | Refused::NotGranted(line)
            | Refused::Busy(line)
            | Refused::Failed(line) => line,
        }
    }
}

impl From<String> for Refused {
    fn from(line: String) -> Refused {
        Refused::Failed(line)
    }
}

/// The host's token, had from the command: the program's words with the
/// row's word beside them, its standard input closed, [`TOKEN_BOUND`] of
/// bound, and the child's environment as it stands or, when `vars` names
/// one, cleared and held to exactly those variables, as the setup road
/// hands them. The answer must be one line of the shape of a token:
/// nothing, more than one line, or any text that is no such line is a
/// refusal that carries the command's own line, never a token; a command
/// that fails, at 78 as at any other status, refuses the same way, the 78
/// of plan and dev staying the command's own answer. What is kept prints
/// as [`Secret`]'s Debug says.
pub fn token_of_the_command(
    program: &Program,
    row: Row,
    vars: Option<&Vars>,
) -> Result<Secret, String> {
    token_or_refused(program, row, vars).map_err(|why| why.line().to_string())
}

/// [`token_of_the_command`], with its refusal told apart: an end at
/// [`NOT_INSTALLED`] says the App is not installed on the row's
/// repository, one at [`NOT_GRANTED`] that its installation lacks a
/// permission of the row, one at [`BUSY`] that the upstream is busy, and
/// every other refusal is [`Refused::Failed`].
pub fn token_or_refused(
    program: &Program,
    row: Row,
    vars: Option<&Vars>,
) -> Result<Secret, Refused> {
    let (path, mut words): (PathBuf, Vec<String>) = match program {
        Program::Console(console) => (
            console.clone(),
            vec!["tehasbot".to_string(), "adapter-token".to_string()],
        ),
        Program::Home(home) => (home.join("bin/tehasbot"), vec!["adapter-token".to_string()]),
    };
    if let Some(word) = row.word() {
        words.push(word.to_string());
    }
    let ran = match vars {
        None => call::run_bound(&path, &words, TOKEN_BOUND, &[]),
        Some(vars) => {
            let extra: Vec<(&OsStr, &OsStr)> = vars
                .iter()
                .map(|(k, v)| (OsStr::from_bytes(k), OsStr::from_bytes(v)))
                .collect();
            call::run_bound_closed(&path, &words, TOKEN_BOUND, &extra)
        }
    };
    // Its words go into logs: none of them is a token.
    let words = without_token(&ran.err, &ran.out);
    let said = words.trim().to_string();
    let refuse = |what: &str| {
        if said.is_empty() {
            format!("the token command gave {what}")
        } else {
            said.clone()
        }
    };
    if ran.unread {
        return Err(Refused::Failed(refuse("an answer that could not be read")));
    }
    if ran.status == Some(i32::from(NOT_INSTALLED)) {
        return Err(Refused::NotInstalled(refuse("no token, and failed")));
    }
    if ran.status == Some(i32::from(NOT_GRANTED)) {
        return Err(Refused::NotGranted(refuse("no token, and failed")));
    }
    if ran.status == Some(i32::from(BUSY)) {
        return Err(Refused::Busy(refuse("no token, and failed")));
    }
    if !ran.ok() {
        return Err(Refused::Failed(refuse("no token, and failed")));
    }
    let mut lines = ran.out.trim_end().lines();
    let line = lines.next().unwrap_or("");
    if line.is_empty()
        || lines.next().is_some()
        || line.len() > TOKEN_MAX
        || !line.bytes().all(|b| (0x21..=0x7e).contains(&b))
    {
        return Err(Refused::Failed(refuse("no line of a token")));
    }
    for line in passed_on(&words) {
        eprintln!("{line}");
    }
    Ok(Secret::new(line.to_string()))
}

/// The whole token from an ask that answers again on a second round: the
/// answer, the kept token of the row read beside it in `dir`, and the kept
/// end. An end that cannot be read (no file, no digits, unparsable) is no
/// token and the one line of its reason, which the caller says. Another
/// mint may turn the token file between the answer and the end, so the kept
/// token must equal the answer; one ask more fits a turned pair, and a pair
/// that never fits is no token and one said line. The asker of the child
/// ends here through [`whole_token_ask`], the asker in the process through the
/// host's own command: the checks and these two lines stand once here and
/// the laws of this file pin them for both shapes.
pub fn whole_token_with(
    ask: &dyn Fn() -> Result<Secret, String>,
    dir: &Path,
) -> Result<Token, String> {
    whole_with(ask, dir)
}

/// [`whole_token_with`], the ask's refusal kept as it came.
fn whole_with<E: From<String>>(
    ask: &dyn Fn() -> Result<Secret, E>,
    dir: &Path,
) -> Result<Token, E> {
    let mut answer = ask()?;
    for round in 0..2 {
        let until = text(&dir.join("token.expires"))
            .and_then(|line| line.trim().parse::<i64>().ok())
            .ok_or_else(|| E::from("the kept token has no end to read".to_string()))?;
        if text(&dir.join("token")).as_deref() == Some(answer.expose()) {
            return Ok(Token::new(answer, At::new(until)));
        }
        if round == 0 {
            answer = ask()?;
        }
    }
    Err(E::from(
        "the kept token is not the one the command answered".to_string(),
    ))
}

/// The ask of the row's whole token: the command's answer and its true end,
/// read from `token.expires` in the [`kept_folder`] of the row, through the
/// one asker of [`whole_token_with`]. The folder is found once, here, from
/// the same `vars` the command is given. Ops above core cannot share the
/// road with the gate's `read_ask_lender`: the two shapes are kept equal by
/// hand.
pub fn whole_token_ask(
    program: Program,
    row: Row,
    vars: Option<Vars>,
    look: &dyn Fn(&str) -> Option<String>,
) -> impl Fn() -> Result<Token, String> + Send + Sync + 'static {
    let dir = kept_folder(&program, row, vars.as_ref(), look);
    move || {
        let dir = dir
            .as_deref()
            .ok_or("the ask names no home to read its end from")?;
        whole_token_with(&|| token_of_the_command(&program, row, vars.as_ref()), dir)
    }
}

/// The ask of the token a supervisor lends its own calls for a container:
/// the whole token of [`Row::Lend`], and the container's row `own` where
/// the command ended [`NOT_GRANTED`], and there alone. `say` is given one
/// line the first time this ask falls back. Any other failure of the
/// lend's row is the ask's own: no row is asked after it and nothing is
/// lent. The row asked in its place is the one the container already
/// holds, so a fall back never asks for more.
pub fn lent_token_ask(
    program: Program,
    own: Row,
    look: &dyn Fn(&str) -> Option<String>,
    say: Box<dyn Fn(&str) + Send + Sync>,
) -> impl Fn() -> Result<Token, String> + Send + Sync + 'static {
    let dir = kept_folder(&program, Row::Lend, None, look);
    let own = whole_token_ask(program.clone(), own, None, look);
    let said = AtomicBool::new(false);
    move || {
        let dir = dir
            .as_deref()
            .ok_or("the ask names no home to read its end from")?;
        match whole_with(&|| token_or_refused(&program, Row::Lend, None), dir) {
            Ok(token) => Ok(token),
            Err(Refused::NotGranted(why)) => {
                if !said.swap(true, Ordering::Relaxed) {
                    let why = why.lines().last().unwrap_or_default();
                    say(&format!(
                        "{why}; the container's own token is lent in its place"
                    ));
                }
                own()
            }
            Err(why) => Err(why.line().to_string()),
        }
    }
}

/// The folder the command keeps the row's answer in. The command keeps it
/// under the `TEHAS_HOME` of its own environment: that is the one in `vars`
/// when the command is given those alone, and else the asker's, which it
/// inherits and `look` reads. Only where that names no home does the program
/// say it: the bin's home, or the folder above the console's libexec. The
/// console's place comes last because a cycle runs from a copy of the
/// install, and no token is kept beside a copy.
pub fn kept_folder(
    program: &Program,
    row: Row,
    vars: Option<&Vars>,
    look: &dyn Fn(&str) -> Option<String>,
) -> Option<PathBuf> {
    let named = match vars {
        Some(vars) => Some(vars.text("TEHAS_HOME")),
        None => look("TEHAS_HOME"),
    };
    let home = match (named.filter(|home| !home.is_empty()), program) {
        (Some(home), _) => PathBuf::from(home),
        (None, Program::Home(home)) => home.clone(),
        (None, Program::Console(console)) => console.parent()?.parent()?.to_path_buf(),
    };
    Some(Home::new(home).token_dir(row.kept_dir()))
}

fn text(file: &Path) -> Option<String> {
    let read = std::fs::read_to_string(file).ok()?;
    Some(read.trim_end_matches('\n').to_string())
}

/// The words of a command without a token: what has the shape of one, and each
/// line of `out`, what the command answered, whatever its shape. A line too
/// short for a token stays, so no plain word is taken out. The longest goes
/// first, so a line that begins another leaves nothing of it.
fn without_token(words: &str, out: &str) -> String {
    let mut words = words.to_string();
    let mut said: Vec<&str> = out
        .lines()
        .map(str::trim)
        .filter(|l| l.len() >= 16)
        .collect();
    said.sort_unstable_by_key(|l| std::cmp::Reverse(l.len()));
    for line in said {
        words = words.replace(line, "***");
    }
    crate::secret::hide(&words)
}

/// What an ask hands on to the asker's own standard error when it answers:
/// the lines the command said there, which carry the warnings of the
/// settings load and never a token. The answer of the standard output is
/// kept, never passed on, and a blank line says nothing.
fn passed_on(err: &str) -> impl Iterator<Item = &str> {
    err.trim_end().lines().filter(|line| !line.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a command says beside its answer, or in place of it, is printed
    /// by its askers: a token in it is hidden, one of the shape of a code
    /// host's and one of no shape that the command also answered.
    #[test]
    fn the_words_of_the_command_hold_no_token() {
        let house = house("words");
        let shaped = format!("ghs_{}", "Ab3dE6gH9jK2".repeat(3));
        let odd = "x9-opaque.answer.of.an.upstream";
        let say = |n: &str, body: String| {
            let path = script(
                &house,
                &format!("libexec/{n}"),
                &format!("#!/bin/sh\n{body}\n"),
            );
            token_or_refused(&Program::Console(path), Row::Host, None)
        };
        let asked = |t: &str| format!("the ask of {t} was refused by gw.example.test");
        let refused = |t: &str| format!("echo '{}' >&2; exit 1", asked(t));
        let why = say("a", refused(&shaped)).unwrap_err();
        assert_eq!(why.line(), asked("ghs_***"));
        let why = say("b", format!("echo {odd}; {}", refused(odd))).unwrap_err();
        assert_eq!(why.line(), asked("***"));
        assert_eq!(without_token("WARN: old\n", "ok\nold\n"), "WARN: old\n");
        assert_eq!(without_token(&format!("{odd} is old"), odd), "*** is old");
        // One line of the answer begins another.
        let longer = format!("{odd}.and-more");
        let both = format!("{odd}\n{longer}\n");
        assert_eq!(
            without_token(&format!("{longer} is old"), &both),
            "*** is old"
        );
    }

    /// The folder of one law, named for this process and this moment alone
    /// and taken away when the law ends, fallure included: two runs on one
    /// host never meet in the shared temp folder and leave nothing behind.
    struct House(PathBuf);

    impl Drop for House {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).ok();
        }
    }

    fn house(law: &str) -> House {
        let dir = std::env::temp_dir().join(format!(
            "tokenask-{law}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.subsec_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("the law's folder stands");
        House(dir)
    }

    /// A script of the ask, made in the law's own folder: it answers as the
    /// law commands and may write what it was asked to `record`, an
    /// absolute path so the script's world cannot move it. It is carried
    /// into place by a rename: an answer execed at the name never meets a
    /// writer at it.
    fn script(house: &House, name: &str, body: &str) -> PathBuf {
        let path = house.0.join(name);
        std::fs::create_dir_all(path.parent().expect("the script has a folder"))
            .expect("the folder of the script stands");
        place(&path, body);
        path
    }

    /// Writes a script at the given path through a part file and a rename,
    /// executable: the law's answer stands at its name whole or not yet.
    /// A fresh executable on this host can refuse its first exec with the
    /// text busy fault while the write of its bytes settles, so the script
    /// is run once here at the part name, where the name gate keeps it a
    /// silent nothing, until the exec stands: the law's own ask never meets
    /// that settling moment.
    fn place(path: &std::path::Path, body: &str) {
        let part = path.with_extension("part");
        let name = path
            .file_name()
            .expect("the script has a name")
            .to_string_lossy()
            .to_string();
        let gate = format!("[ \"${{0##*/}}\" = \"{name}\" ] || exit 0");
        std::fs::write(&part, format!("#!/bin/sh\n{gate}\n{body}\n"))
            .expect("the script is written");
        std::fs::set_permissions(&part, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .expect("the script runs");
        let mut tries = 0;
        loop {
            match std::process::Command::new(&part)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .and_then(|mut child| child.wait())
            {
                Ok(_) => break,
                Err(why) if why.raw_os_error() == Some(26) && tries < 400 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Err(why) => panic!("the script would not stand its own exec: {why:?}"),
            }
        }
        std::fs::rename(&part, path).expect("the script stands at its name");
    }

    /// What the script of the shapes law records: where it writes, and the
    /// reading of it.
    fn recorder(house: &House) -> (PathBuf, impl Fn() -> String) {
        let record = house.0.join("asked.txt");
        let read = {
            let record = record.clone();
            move || {
                std::fs::read_to_string(&record)
                    .expect("the script said what it was asked")
                    .trim()
                    .to_string()
            }
        };
        (record, read)
    }

    #[test]
    fn the_programs_are_the_two_shapes_and_the_rows_are_the_commands_words() {
        let house = house("shapes");
        let (record, read) = recorder(&house);
        let dir = house.0.clone();
        std::fs::create_dir_all(dir.join("home/bin")).expect("the home's bin folder stands");
        let said = format!(
            "echo \"$0 $*\" > '{}'; echo ghs_shape_line; exit 0",
            record.display()
        );
        place(&dir.join("console"), &said);
        place(&dir.join("home/bin/tehasbot"), &said);
        let bin = dir.join("console");
        let home = dir.join("home");
        let ask = |program: &Program, row: Row| -> String {
            std::fs::remove_file(&record).ok();
            token_of_the_command(program, row, None).expect("the script answers");
            read()
        };
        assert_eq!(
            ask(&Program::Console(bin.clone()), Row::Host),
            format!("{} tehasbot adapter-token", bin.display())
        );
        assert_eq!(
            ask(&Program::Console(bin.clone()), Row::Cycle),
            format!("{} tehasbot adapter-token --cycle", bin.display())
        );
        assert_eq!(
            ask(&Program::Console(bin.clone()), Row::Session),
            format!("{} tehasbot adapter-token --session", bin.display())
        );
        assert_eq!(
            ask(&Program::Console(bin.clone()), Row::Lend),
            format!("{} tehasbot adapter-token --lend", bin.display())
        );
        assert_eq!(
            ask(&Program::Home(home.clone()), Row::Read),
            format!(
                "{} adapter-token --read",
                home.join("bin/tehasbot").display()
            )
        );
    }

    #[test]
    fn the_kept_token_is_a_secret_that_prints_nothing() {
        let house = house("secret");
        let bin = script(&house, "console", "printf 'ghs_testtoken_1\\n'; exit 0");
        let got = token_of_the_command(&Program::Console(bin), Row::Host, None)
            .expect("one line of a token is the answer");
        assert_eq!(got.expose(), "ghs_testtoken_1");
        assert_eq!(
            format!("{got:?}"),
            "Secret(..)",
            "the token never prints as itself"
        );
    }

    /// The status alone says that the upstream is busy, never the text: a
    /// command that says it and ends otherwise is a failure like another.
    #[test]
    fn only_its_own_status_says_that_the_upstream_is_busy() {
        let house = house("busy");
        let line = "the session token was not minted through the upstream: upstream busy";
        for rc in [1, 2, 3, 4, 5, 6, 75, 78] {
            let at = script(
                &house,
                &format!("rc{rc}"),
                &format!("echo '{line}' >&2; exit {rc}"),
            );
            let why = token_or_refused(&Program::Console(at), Row::Session, None)
                .expect_err("no token came");
            assert_eq!(why == Refused::Busy(line.into()), rc == 5, "{rc}: {why:?}");
            assert_eq!(why.line(), line, "{rc}");
        }
    }

    #[test]
    fn more_lines_or_any_text_at_exit_zero_is_a_refusal_with_the_commands_line() {
        let house = house("lines");
        let two = script(
            &house,
            "two",
            "echo 'said this' >&2; printf 'a\\nb\\n'; exit 0",
        );
        let why = token_of_the_command(&Program::Console(two), Row::Host, None)
            .expect_err("two lines are no answer");
        assert_eq!(why, "said this");
        let empty = script(&house, "empty", "echo 'said blank' >&2; exit 0");
        let why = token_of_the_command(&Program::Console(empty), Row::Host, None)
            .expect_err("nothing is no answer");
        assert_eq!(why, "said blank");
        let spaces = script(&house, "spaces", "printf 'not a token\\n'; exit 0");
        token_of_the_command(&Program::Console(spaces), Row::Host, None)
            .expect_err("a sentence is no line of a token");
        let odd = script(&house, "odd", "printf 'a\\303\\251b\\n'; exit 0");
        token_of_the_command(&Program::Console(odd), Row::Host, None)
            .expect_err("a byte outside visible ASCII is no line of a token");
    }

    #[test]
    fn a_failing_command_refuses_with_its_own_line_the_78_included() {
        let house = house("fail");
        let failed = script(&house, "console", "echo 'the key is gone' >&2; exit 78");
        let why = token_of_the_command(&Program::Console(failed), Row::Read, None)
            .expect_err("78 is a refusal like any other failure");
        assert_eq!(why, "the key is gone");
        let quiet = script(&house, "quiet", "exit 1");
        let why = token_of_the_command(&Program::Console(quiet), Row::Host, None)
            .expect_err("an exit without a line is still a refusal");
        assert!(why.starts_with("the token command gave"), "{why}");
    }

    /// The App not installed on the row's repository is its own answer,
    /// told apart from every other failure, each with the command's line
    /// (tehas-app/tehas-factory#5622).
    #[test]
    fn an_app_not_installed_is_told_apart_from_other_failures() {
        let house = house("absent");
        let absent = script(
            &house,
            "absent",
            "echo 'the app is not installed on acme/releases' >&2; exit 3",
        );
        assert_eq!(
            token_or_refused(&Program::Console(absent), Row::Release, None).map(|_| ()),
            Err(Refused::NotInstalled(
                "the app is not installed on acme/releases".to_string()
            ))
        );
        let down = script(
            &house,
            "down",
            "echo 'GitHub could not be reached' >&2; exit 1",
        );
        assert_eq!(
            token_or_refused(&Program::Console(down), Row::Release, None).map(|_| ()),
            Err(Refused::Failed("GitHub could not be reached".to_string()))
        );
    }

    /// The lend's row is kept in a folder no other row is answered from,
    /// so a merge that is ever served can take nothing from its cache, and
    /// its word and its folder are named for the lend.
    #[test]
    fn the_lends_folder_is_no_other_rows() {
        assert_eq!(Row::Lend.word(), Some("--lend"));
        assert_eq!(Row::Lend.kept_dir(), TokenDir::Lend);
        for row in [Row::Host, Row::Cycle, Row::Session, Row::Read, Row::Release] {
            assert_ne!(row.kept_dir(), Row::Lend.kept_dir(), "{row:?}");
            assert_ne!(row.word(), Row::Lend.word(), "{row:?}");
        }
    }

    /// A home whose command answers the lend's row with `lend`, a piece of
    /// shell, and the cycle's row with its own kept token; the asks it got
    /// are read by the second value.
    fn lending(house: &House, lend: &str) -> (Program, impl Fn() -> Vec<String>) {
        let home = house.0.join("home");
        for (dir, token) in [(TokenDir::Lend, "ghs_lend"), (TokenDir::Cycle, "ghs_cycle")] {
            let dir = Home::new(&home).token_dir(dir);
            std::fs::create_dir_all(&dir).expect("the folder stands");
            std::fs::write(dir.join("token"), format!("{token}\n")).expect("kept");
            std::fs::write(dir.join("token.expires"), "4102444800\n").expect("kept");
        }
        let record = house.0.join("asked.txt");
        script(
            house,
            "home/bin/tehasbot",
            &format!(
                "echo \"$*\" >>'{}'\ncase \"$*\" in\n*--lend) {lend} ;;\n*) echo ghs_cycle ;;\nesac",
                record.display()
            ),
        );
        let asked = move || {
            std::fs::read_to_string(&record)
                .unwrap_or_default()
                .lines()
                .map(str::to_string)
                .collect()
        };
        (Program::Home(home), asked)
    }

    type Said = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

    /// The lent ask over `program` with the cycle's row as its own, and
    /// the lines it said.
    fn lent(program: Program) -> (impl Fn() -> Result<Token, String>, Said) {
        let said = Said::default();
        let kept = said.clone();
        let say = move |line: &str| kept.lock().expect("one lock").push(line.to_string());
        let ask = lent_token_ask(program, Row::Cycle, &|_| None, Box::new(say));
        (ask, said)
    }

    #[test]
    fn a_lent_ask_takes_the_lends_row_and_no_other() {
        let house = house("lent");
        let (program, asked) = lending(&house, "echo ghs_lend");
        let (ask, said) = lent(program);
        let token = ask().expect("the lend's own token");
        assert_eq!(token.secret.expose(), "ghs_lend");
        assert_eq!(asked(), ["adapter-token --lend"]);
        assert!(said.lock().unwrap().is_empty());
    }

    /// The one status that says the installation lacks a permission of the
    /// row falls back to the container's row, said in one line once.
    #[test]
    fn a_lend_the_installation_does_not_grant_falls_back_and_says_so_once() {
        let house = house("lent-back");
        let (program, asked) = lending(
            &house,
            "{ echo 'a warning'; echo 'tehas: it lacks checks read'; } >&2; exit 4",
        );
        let (ask, said) = lent(program);
        for _ in 0..2 {
            let token = ask().expect("the container's own token");
            assert_eq!(token.secret.expose(), "ghs_cycle");
        }
        let both = ["adapter-token --lend", "adapter-token --cycle"];
        assert_eq!(asked(), [both, both].concat());
        assert_eq!(
            *said.lock().unwrap(),
            ["tehas: it lacks checks read; the container's own token is lent in its place"]
        );
    }

    /// Every other failure of the lend's row lends nothing: no row is
    /// asked after it, and the ask's own line is the command's.
    #[test]
    fn any_other_failure_of_the_lend_lends_nothing() {
        for rc in [1, 3, 64, 78] {
            let house = house(&format!("lent-fails-{rc}"));
            let (program, asked) = lending(
                &house,
                &format!("echo 'tehas: the budget is spent' >&2; exit {rc}"),
            );
            let (ask, said) = lent(program);
            assert_eq!(
                ask().map(|_| ()),
                Err("tehas: the budget is spent".to_string()),
                "{rc}"
            );
            assert_eq!(asked(), ["adapter-token --lend"], "{rc}");
            assert!(said.lock().unwrap().is_empty(), "{rc}");
        }
        // An answer that is not the token kept in the lend's folder is a
        // failure too, and no refusal.
        let house = house("lent-other");
        let (program, asked) = lending(&house, "echo ghs_other");
        let (ask, _) = lent(program);
        assert!(ask().is_err());
        assert!(asked().iter().all(|a| a == "adapter-token --lend"));
    }

    #[test]
    fn the_cleared_environment_carries_the_callers_vars_and_nothing_of_the_parents() {
        let house = house("env");
        // The parent's world is taken as it stands, never by set_var, which
        // would move the world of the whole process
        // (tehas-app/tehas-factory#5602): cargo names its own manifest
        // folder in the environment of every law, and that name rides no
        // cleared ask.
        let parent = format!(
            "CARGO_MANIFEST_DIR={}",
            std::env::var("CARGO_MANIFEST_DIR")
                .expect("cargo names the manifest folder to its laws")
        );
        let dump = house.0.join("asked.env");
        std::fs::remove_file(&dump).ok();
        let bin = script(
            &house,
            "console",
            &format!(
                "env > '{}'; printf 'ghs_envtoken\\n'; exit 0",
                dump.display()
            ),
        );
        let vars = Vars::new(
            [
                ("TEHAS_HOME", b"/law/home".to_vec()),
                ("TEHAS_ODD", b"odd-9".to_vec()),
            ]
            .into_iter()
            .map(|(k, v)| (k.as_bytes().to_vec(), v)),
        );
        token_of_the_command(&Program::Console(bin), Row::Host, Some(&vars))
            .expect("the cleared world answers with a token");
        let asked = std::fs::read_to_string(&dump).expect("the dump");
        assert!(
            asked.contains("TEHAS_HOME=/law/home"),
            "the caller's vars pass"
        );
        assert!(asked.contains("TEHAS_ODD=odd-9"), "every name of the hand");
        assert!(
            !asked.contains(&parent),
            "the parent's world never rides a cleared ask"
        );
    }

    /// One finding run by a copy of this binary in the law's own folder.
    fn find_in_child(dir: &std::path::Path, home: &str) -> String {
        let child = dir.join("law-child");
        crate::testing::copy_exe(std::env::current_exe().unwrap(), &child).expect("a copy");
        let out = dir.join("found");
        let ran = std::process::Command::new(&child)
            .args(["--exact", "token_ask::tests::the_child_names_the_program"])
            .env("TEHAS_TOKENASK_CHILD", &out)
            .env("TEHAS_TOKENASK_HOME", home)
            .stdin(std::process::Stdio::null())
            .output()
            .expect("the child runs");
        assert!(ran.status.success(), "the child law ran to its end");
        std::fs::read_to_string(&out).expect("the child named the program")
    }

    #[test]
    fn the_child_names_the_program() {
        let out = match std::env::var("TEHAS_TOKENASK_CHILD") {
            Ok(o) if !o.is_empty() => o,
            _ => return,
        };
        let home = std::env::var("TEHAS_TOKENASK_HOME").unwrap_or_default();
        let found = Program::of_this_host(&|name| (name == "TEHAS_HOME").then(|| home.clone()));
        std::fs::write(&out, format!("{found:?}")).expect("the answer is written");
    }

    #[test]
    fn the_finding_names_the_console_beside_the_running_program() {
        let house = house("beside");
        std::fs::write(house.0.join("console"), "the law never runs it\n")
            .expect("the console stands beside the copy");
        let found = find_in_child(&house.0, "/law/home");
        let want = format!("Console(\"{}\")", house.0.join("console").display());
        assert_eq!(found, want, "the console beside the binary wins");
    }

    #[test]
    fn a_console_that_is_not_there_falls_to_the_homes_own_bin() {
        let house = house("home");
        std::fs::create_dir_all(house.0.join("home")).expect("the home stands");
        let home = house.0.join("home");
        let found = find_in_child(&house.0, home.to_str().expect("the home is a path"));
        let want = format!("Home(\"{}\")", home.display());
        assert_eq!(
            found, want,
            "no console beside the binary falls to the home"
        );
    }

    #[test]
    fn the_finding_takes_the_test_names_first() {
        let find = |cmd: Option<&str>, cons: Option<&str>| {
            let cmd = cmd.map(str::to_string);
            let cons = cons.map(str::to_string);
            Program::of_this_host(&move |name| match name {
                "TEHAS_CONSOLE_CMD" => cmd.clone(),
                "TEHAS_CONSOLE" => cons.clone(),
                _ => None,
            })
        };
        assert_eq!(
            find(Some("/law/cmd"), Some("/law/env")),
            Program::Console("/law/cmd".into()),
            "the command's name wins the finding"
        );
        assert_eq!(
            find(None, Some("/law/env")),
            Program::Console("/law/env".into()),
            "with it unset the console's name answers"
        );
        assert_eq!(
            find(Some(""), Some("/law/env")),
            Program::Console("/law/env".into()),
            "an empty name is no name"
        );
    }

    #[test]
    fn a_real_installation_token_of_five_hundred_twenty_characters_passes_whole() {
        let house = house("long");
        // The shape GitHub's installation tokens took in October 2026
        // (github.blog, changelog of 2026-04-24 and 2026-10-02): ghs_, the
        // id of the App, an underscore and a JWT of dots, dashes and
        // underscores, some five hundred twenty characters. An asker that
        // refused it would stop every token on a real host.
        let segment = "eyJhbGciOiJSUzI1NiIsInR5cCI6IkpXVCJ9";
        let head = "ghs_12345678901234567890_";
        let body = "a".repeat(520 - head.len() - segment.len() * 2 - 2);
        let token = format!("{head}{segment}.{body}.{segment}");
        assert_eq!(token.len(), 520, "the shape of the changelog, at length");
        let bin = script(&house, "console", &format!("printf '{token}\\n'; exit 0"));
        let got = token_of_the_command(&Program::Console(bin), Row::Host, None)
            .expect("a token of the real length is the answer, whole");
        assert_eq!(got.expose(), token, "nothing is cut at an old bound");
    }

    #[test]
    fn the_command_s_said_lines_pass_on_and_the_answer_never_does() {
        let house = house("passon");
        let said = "warning: the setting of the load is old\n\nwarning: the late unit answered\n";
        let kept: Vec<&str> = passed_on(said).collect();
        assert_eq!(
            kept,
            [
                "warning: the setting of the load is old",
                "warning: the late unit answered"
            ],
            "the warnings ride on, the blank between them does not"
        );
        assert!(
            passed_on("").next().is_none(),
            "a quiet command hands on nothing"
        );
        let noisy = script(
            &house,
            "console",
            "echo 'warning: the load is old' >&2; printf 'ghs_noisytoken\\n'; exit 0",
        );
        let got = token_of_the_command(&Program::Console(noisy), Row::Host, None)
            .expect("a warning on the error is no refusal");
        assert_eq!(
            got.expose(),
            "ghs_noisytoken",
            "the answer is kept, the warning is not the answer"
        );
    }

    #[test]
    fn the_ask_holds_sixty_seconds_and_a_command_that_never_answers_is_cut() {
        let house = house("bound");
        assert_eq!(
            TOKEN_BOUND,
            Duration::from_secs(60),
            "as the push road gives"
        );
        let slow = script(&house, "slow", "sleep 30; printf 'ghs_late\\n'; exit 0");
        let ran = call::run_bound(&slow, &[], Duration::from_secs(2), &[]);
        assert_eq!(ran.status, None, "the bound cuts the ask");
        assert!(!ran.ok(), "a cut ask is no answer");
    }

    /// Keep the pair the row's folder holds: no `token.expires` when None.
    fn keep_pair(home: &Path, token: &str, until: Option<&str>) {
        let dir = Home::new(home.to_path_buf()).token_dir(TokenDir::App);
        std::fs::create_dir_all(&dir).expect("the kept folder stands");
        std::fs::write(dir.join("token"), format!("{token}\n")).expect("the token is kept");
        let expires = dir.join("token.expires");
        if let Some(line) = until {
            std::fs::write(&expires, format!("{line}\n")).expect("the end is kept");
        } else {
            std::fs::remove_file(&expires).ok();
        }
    }

    /// The whole token of the host row, asked where no home is named.
    fn whole_token(program: Program) -> Result<Token, String> {
        whole_token_ask(program, Row::Host, None, &|_| None)()
    }

    /// A house with the true home, and a copy of its program tree whose
    /// console keeps nothing beside itself.
    fn copied(law: &str) -> (House, String, Program) {
        let house = house(law);
        let home = house.0.join("home");
        keep_pair(&home, "ghs_copy_1", Some("4000000000"));
        let console = script(
            &house,
            "copy/libexec/console",
            "printf 'ghs_copy_1\\n'; exit 0",
        );
        let home = home.to_str().expect("the home is a path").to_string();
        (house, home, Program::Console(console))
    }

    #[test]
    fn a_console_of_a_copied_tree_has_its_end_read_in_the_home_the_environment_names() {
        let (_house, home, console) = copied("copied");
        let look = |name: &str| (name == "TEHAS_HOME").then(|| home.clone());
        let got = whole_token_ask(console, Row::Host, None, &look)().expect("the home's pair");
        assert_eq!(got.secret.expose(), "ghs_copy_1");
        assert_eq!(got.until.secs(), 4_000_000_000, "the end the home keeps");
    }

    #[test]
    fn a_command_given_its_own_vars_has_its_end_read_in_their_home_and_not_the_askers() {
        let (house, home, console) = copied("copied-vars");
        let asker = house.0.join("asker");
        keep_pair(&asker, "ghs_copy_1", Some("5"));
        let asker = asker.to_str().expect("the home is a path").to_string();
        let look = |name: &str| (name == "TEHAS_HOME").then(|| asker.clone());
        let vars = Vars::new([(b"TEHAS_HOME".to_vec(), home.into_bytes())]);
        let got =
            whole_token_ask(console, Row::Host, Some(vars), &look)().expect("the home of the vars");
        assert_eq!(got.until.secs(), 4_000_000_000, "the end of the vars' home");
    }

    fn rides(program: Program, kept_home: &Path, token: &str) {
        keep_pair(kept_home, token, Some("4000000000"));
        let got = whole_token(program).expect("the pair answers whole");
        assert_eq!(got.secret.expose(), token, "the answered token rides");
        assert_eq!(got.until.secs(), 4_000_000_000, "the command's end");
    }

    #[test]
    fn the_whole_token_rides_with_the_end_the_command_kept() {
        let house = house("whole");
        let home = house.0.join("home");
        script(&house, "home/bin/tehasbot", "echo ghs_home_1; exit 0");
        let console = script(&house, "libexec/console", "echo ghs_host_1; exit 0");
        rides(Program::Home(home.clone()), &home, "ghs_home_1");
        rides(Program::Console(console), &house.0, "ghs_host_1");
    }

    #[test]
    fn a_kept_token_without_its_end_lends_nothing_and_says_its_one_line() {
        let house = house("noend");
        let home = house.0.join("home");
        script(&house, "home/bin/tehasbot", "echo ghs_noend_1; exit 0");
        keep_pair(&home, "ghs_noend_1", None);
        let why = whole_token(Program::Home(home)).expect_err("no end");
        assert_eq!(why, "the kept token has no end to read", "the one line");
    }

    /// The pair laws' world: a house, the home's bin and a counting script.
    fn pair_law(tag: &str, first: &str, second: &str) -> (House, PathBuf, PathBuf) {
        let house = house(tag);
        let (home, counter) = (house.0.join("home"), house.0.join("count"));
        let c = counter.display();
        let body = format!("n=$(cat '{c}' 2>/dev/null || echo 0); echo $((n+1)) > '{c}'\nif [ \"$n\" = 0 ]; then echo {first}; else echo {second}; fi\nexit 0");
        script(&house, "home/bin/tehasbot", &body);
        (house, home, counter)
    }

    fn asks(counter: &Path) -> usize {
        let counted = std::fs::read_to_string(counter).unwrap_or_default();
        counted.trim().parse().unwrap_or_default()
    }

    #[test]
    fn a_pair_turned_under_the_asks_rides_when_it_fits_and_lends_nothing_when_it_never_does() {
        let (_house, home, counter) = pair_law("turned", "ghs_first", "ghs_second");
        keep_pair(&home, "ghs_second", Some("4000000000"));
        let got = whole_token(Program::Home(home)).expect("it fits at last");
        assert_eq!(got.secret.expose(), "ghs_second", "the fitting pair rides");
        assert_eq!(asks(&counter), 2, "asked once more, and no further");
        let (_house, home, counter) = pair_law("neverfits", "ghs_never", "ghs_never");
        keep_pair(&home, "ghs_other", Some("4000000000"));
        let why = whole_token(Program::Home(home)).expect_err("never a pair");
        assert_eq!(why, "the kept token is not the one the command answered");
        assert_eq!(asks(&counter), 2, "one ask more, then stop");
    }

    /// The ask of the in-process shape: the law's answers in a row,
    /// counted by the counter it hands back, the shape the host's own
    /// command hands the one asker beside its `token_env`.
    fn process_ask(
        answers: &[&'static str],
    ) -> (
        std::sync::Arc<std::sync::atomic::AtomicUsize>,
        impl Fn() -> Result<Secret, String>,
    ) {
        let asks = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = std::sync::Arc::clone(&asks);
        let answers = answers.to_vec();
        (asks, move || {
            let n = counted.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(Secret::new(answers[n.min(answers.len() - 1)].to_string()))
        })
    }

    fn asked(asks: &std::sync::atomic::AtomicUsize) -> usize {
        asks.load(std::sync::atomic::Ordering::Relaxed)
    }

    #[test]
    fn the_pair_turned_before_the_process_ask_lands_on_the_second_answer_and_its_end() {
        let house = house("proc-turned");
        keep_pair(&house.0, "ghs_second", Some("4000000000"));
        let dir = Home::new(house.0.clone()).token_dir(TokenDir::App);
        let (asks, ask) = process_ask(&["ghs_first", "ghs_second"]);
        let got = whole_token_with(&ask, &dir).expect("the turned pair fits at last");
        assert_eq!(got.secret.expose(), "ghs_second", "the second answer rides");
        assert_eq!(
            got.until.secs(),
            4_000_000_000,
            "the token comes with its true end"
        );
        assert_eq!(asked(&asks), 2, "asked once more, and no further");
    }

    #[test]
    fn the_pair_that_never_fits_says_its_line_to_the_process_ask_too() {
        let house = house("proc-never");
        keep_pair(&house.0, "ghs_other", Some("4000000000"));
        let dir = Home::new(house.0.clone()).token_dir(TokenDir::App);
        let (asks, ask) = process_ask(&["ghs_never"]);
        let why = whole_token_with(&ask, &dir).expect_err("never a pair");
        assert_eq!(why, "the kept token is not the one the command answered");
        assert_eq!(asked(&asks), 2, "one ask more, then stop");
    }

    #[test]
    fn the_kept_token_without_its_end_says_its_line_to_the_process_ask_too() {
        let house = house("proc-noend");
        keep_pair(&house.0, "ghs_noend_2", None);
        let dir = Home::new(house.0.clone()).token_dir(TokenDir::App);
        let (asks, ask) = process_ask(&["ghs_noend_2"]);
        let why = whole_token_with(&ask, &dir).expect_err("no end");
        assert_eq!(why, "the kept token has no end to read");
        assert_eq!(asked(&asks), 1, "the end answers before a second ask");
    }
}
