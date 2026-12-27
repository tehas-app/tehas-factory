//! `tehas plan`: one turn of a planning session, from the settings to the end
//! of the turn. `console run` (src/run.rs) loads the settings first;
//! src/usage/plan.txt says what a person is told.
//!
//! The container is given what a cycle's is given, by the builder of
//! tehas_core::sandbox, and the goldens of test/sandbox_argv_test.sh pin it.

use super::file::{self, Filed};
use super::turn::{self, Turn};
use super::{descriptor, update};
use crate::label::{Over, Rests, Waited};
use crate::store;
use crate::{account, attach, label, review};
use std::env;
use std::fs;
use std::io::Read;
use std::os::unix::fs::DirBuilderExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;
use tehas_core::home::{Home, State};
use tehas_core::models;
use tehas_core::sandbox::{self, Identity, Kind, Misshaped, Paths};
use tehas_core::session_credit::{Record, Root};
use tehas_core::text::disarm;
use tehas_core::verb::{Plans, Verb};
use tehas_core::{approval, settings, slice, time};
use tehas_cycle::{container_gh, lock};

const RUNNER: &str = "/opt/pi-rukas/bin/pi-rukas-headless";
const USAGE: &str = "usage: tehas plan <issue-number> --out <file> --keep <dir> (--brief <file> | --session <id> --answer <file> [--comment <id>]) [--kind refine]";
/// How long a turn asks for a lock that a reader may hold for a moment.
const LOCK_WAIT: Duration = Duration::from_millis(500);
const UNREAD: &str = "the issue's label events could not be read for its images";

/// The words of one turn.
#[derive(Debug, Default, PartialEq)]
pub struct Words {
    pub issue: String,
    pub out: String,
    pub keep: String,
    pub brief: String,
    pub answer: String,
    pub session: String,
    pub comment: String,
    pub refine: bool,
}

fn readable(path: &str) -> bool {
    fs::File::open(path).is_ok()
}

fn digits(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_digit())
}

/// The words, or None when they are no turn. A flag given twice keeps the
/// last, as the shell did.
fn parse(given: &[String]) -> Option<Words> {
    let (issue, mut rest) = given.split_first()?;
    if issue.is_empty() || !digits(issue) {
        return None;
    }
    let mut w = Words {
        issue: issue.clone(),
        ..Words::default()
    };
    while let [flag, value, more @ ..] = rest {
        let slot = match flag.as_str() {
            "--out" => &mut w.out,
            "--keep" => &mut w.keep,
            "--brief" => &mut w.brief,
            "--answer" => &mut w.answer,
            "--session" => &mut w.session,
            "--comment" => &mut w.comment,
            "--kind" if value == "refine" => {
                w.refine = true;
                rest = more;
                continue;
            }
            _ => return None,
        };
        slot.clone_from(value);
        rest = more;
    }
    if !rest.is_empty() || w.out.is_empty() || w.keep.is_empty() {
        return None;
    }
    let shaped = if w.brief.is_empty() {
        !w.session.is_empty() && !w.answer.is_empty() && readable(&w.answer)
    } else {
        w.session.is_empty() && w.answer.is_empty() && w.comment.is_empty() && readable(&w.brief)
    };
    // The id ends up on a command line: letters, digits and dashes only.
    let id = w
        .session
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-');
    (shaped && id && digits(&w.comment)).then_some(w)
}

/// The words of `tehas plan`, as `console check` asks: 64 when they are no turn.
pub fn words(given: &[String]) -> Result<Words, u8> {
    parse(given).ok_or_else(|| {
        eprintln!("{USAGE}");
        64
    })
}

fn var(name: &str) -> String {
    env::var(name).unwrap_or_default()
}

fn refuse(line: impl AsRef<str>) -> u8 {
    eprintln!("{}", line.as_ref());
    78
}

/// What a turn does with a caps wait it cannot read: refuse with 78, naming
/// the setting and the shape. The value itself belongs to the core.
fn caps_wait_or_refuse() -> Result<u64, u8> {
    sandbox::caps_wait().map_err(|shape| {
        refuse(format!(
            "tehas plan: TEHAS_CAPS_WAIT must be {shape}, not starting a turn"
        ))
    })
}

/// The three comments below quote what an issue or a reply links, which a
/// person wrote, so a marker in it is broken (text::disarm).
fn no_session(why: &str) -> String {
    format!("Tehas started no planning session: {}. This instance gives a session the images an issue links, and a plan made without one of them may be the wrong plan. To retry, apply `tehas:plan`.", disarm(why))
}

fn left_out(left: &str) -> String {
    format!("Tehas left out of your reply:\n{}", disarm(left))
}

fn no_turn(why: &str) -> String {
    format!("Tehas ran no planning turn: {}. This instance gives a session the images a reply links, and a plan made without one of them may be the wrong plan. Reply again to run the turn.", disarm(why))
}

/// The line a notice meets with no site standing, in the words the
/// dispatcher's poll says: what failed, and that the cure is to stand up the
/// operator site of the adapter host. The notices of the plan go through it.
const NO_SITE_WRITES: &str = "no site serves the ticket writes: stand up the \
    operator site of the adapter host, the install of the plugin's host for \
    this instance, and the plan's notices go through it";

/// The line of a filing with no site standing, in the poll's frame: the
/// filing of the plan runs through the operator site.
const NO_SITE_FILING: &str = "no site serves the blueprints: stand up the \
    operator site of the adapter host, the install of the plugin's host for \
    this instance, and the filing of the plan runs through it";

/// The line of the issue read with no site standing, in the poll's frame:
/// the plan reads the issue through the operator site.
const NO_SITE_READS: &str = "no site serves the ticket reads: stand up the \
    operator site of the adapter host, the install of the plugin's host for \
    this instance, and the plan reads the issue through it";

/// The writes of a run, with everything the branch settles on given by the
/// caller so a law can drive it, as the start's laws drive their read: the
/// environment `lookup`, the instance's `home` and its `pin` on record as
/// `wiring::home_pin` reads them, and the `settle` that gives the operator's
/// site. The command hands the parts of the host with `Branch::of_the_host`;
/// a law hands its own. The settle runs where a write is about to happen,
/// never before: a turn that posts no notice and files nothing opens no site
/// and pays no realm call. An answer that gives no site refuses in the
/// poll's words: the writes of the plan run through the operator site alone
/// and start no process.
pub(crate) struct Branch<'a> {
    pub(crate) lookup: &'a dyn Fn(&str) -> Option<String>,
    pub(crate) home: Option<std::path::PathBuf>,
    pub(crate) pin: Result<Option<tehas_ports::ProjectId>, String>,
    pub(crate) settle: crate::wiring::Settle,
}

impl<'a> Branch<'a> {
    /// The writes of a run as the command takes them: the settings answered
    /// from the environment, the home and the pin of `wiring::home_pin`, and
    /// the operator's site settled by `tehas_ops::operator::operator_site_in`
    /// (the one rule the start follows too).
    pub(crate) fn of_the_host(lookup: &'a dyn Fn(&str) -> Option<String>) -> Branch<'a> {
        let (home, pin) = crate::wiring::home_pin();
        Branch {
            lookup,
            home,
            pin,
            settle: tehas_ops::operator::operator_site_in,
        }
    }
}

/// A comment on the issue, asked of the operator's site alone: where the
/// settle gave one, the body goes to the issue's key as a note of the ticket
/// writes port, asked as the factory. An answer that gives no site is said
/// once in the poll's words, and a note that cannot be posted, refused or
/// not, is said once on standard error and changes nothing else: no notice
/// stops a turn, and none starts a process.
fn comment_on(branch: &Branch<'_>, issue: &str, body: &str) {
    match crate::wiring::settle(
        branch.lookup,
        branch.home.as_deref(),
        branch.pin.clone(),
        branch.settle,
    ) {
        crate::wiring::Settled::Site(mut site) => {
            let noted = note_on(&mut *site, issue, body);
            if noted.is_err() && !tehas_core::read_only::was_held(&noted) {
                eprintln!("tehas plan: the comment on #{issue} failed");
            }
        }
        crate::wiring::Settled::Refused(why) => eprintln!("tehas plan: {why}"),
        crate::wiring::Settled::Direct => eprintln!("tehas plan: {NO_SITE_WRITES}"),
    }
}

/// The note of the operator's site on the issue's key, the factory's own,
/// its text alone: no markers. Err is a site that gives no write handle or
/// takes no note, or an issue that is no number.
fn note_on(
    site: &mut dyn tehas_ports::Site,
    issue: &str,
    body: &str,
) -> Result<(), tehas_ports::Outcome> {
    use tehas_ports::{Actor, Caller, Outcome, Scope, TicketKey};
    let no: std::num::NonZeroU64 = issue.parse().map_err(|_| Outcome::NotFound)?;
    site.ticket_writes(&Actor::Ours(Scope::Full), Caller::new("plan"))?
        .note(&TicketKey::Number(no), body, &[])
        .map(|_| ())
}

/// `$(cat file)`, as the shell compared it.
fn captured(path: &str) -> String {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.trim_end_matches('\n').to_string()
}

/// After a drafted plan, an answer that ticked "Update this issue" runs no
/// container.
fn chose_update(keep: &str, answer: &str) -> bool {
    let answer = fs::read(answer).unwrap_or_default();
    captured(&format!("{keep}/exit")) == "12"
        && answer
            .split(|b| *b == b'\n')
            .any(|line| line.ends_with(format!(" chose: {}", tehas_core::plan::UPDATE).as_bytes()))
}

/// After a drafted plan, an answer that ticked "File as a new issue", or the
/// answer that files it and closes the issue, runs no container either: the
/// host files the plan the turn showed (file.rs).
fn chose_file(keep: &str, answer: &str) -> bool {
    captured(&format!("{keep}/exit")) == "12"
        && turn::chose_to_file(&fs::read(answer).unwrap_or_default())
}

/// Files the drafted plan as the factory, the branch settled the host's
/// way: the command's own entry.
fn file_plan(w: &Words) -> u8 {
    let host_lookup = tehas_core::features::env_lookup;
    file_plan_on(w, &Branch::of_the_host(&host_lookup))
}

/// The filing driven with its branch given, so a law sees what it asks and
/// nothing runs where the operator's site answers. Files the drafted plan as
/// the factory and writes the document a turn that filed it writes: 0 filed,
/// 2 not, with why. A refusal of the settle stops it with 78, in the settle's
/// own words, as the start refuses; an answer that gives no site stops it the
/// same way in the poll's words; the look and the open ask the settled site
/// together, the site the settle gave, always.
fn file_plan_on(w: &Words, branch: &Branch<'_>) -> u8 {
    let (ports, why) = match crate::wiring::settle(
        branch.lookup,
        branch.home.as_deref(),
        branch.pin.clone(),
        branch.settle,
    ) {
        crate::wiring::Settled::Refused(why) => return refuse(format!("tehas plan: {why}")),
        crate::wiring::Settled::Site(site) => {
            use tehas_ports::{Actor, Caller, Scope};
            let (by, c) = (Actor::Ours(Scope::Full), Caller::new("plan"));
            match (site.blueprints(&by, c), site.blueprint_writes(&by, c)) {
                (Ok(read), Ok(write)) => (
                    Some((
                        read as Box<dyn tehas_ports::Blueprints>,
                        write as Box<dyn tehas_ports::BlueprintWrites>,
                    )),
                    String::new(),
                ),
                (Err(o), _) | (_, Err(o)) => {
                    (None, format!(" ({})", tehas_adapter_api::caller::said(&o)))
                }
            }
        }
        crate::wiring::Settled::Direct => return refuse(format!("tehas plan: {NO_SITE_FILING}")),
    };
    // The answer decides whether the original is to be closed with the
    // filing; it is read once here and named on the outcome, which is what
    // the dispatcher keeps when this try's answer is gone.
    let close = turn::chose_close_and_file(&fs::read(&w.answer).unwrap_or_default());
    let filed = match ports {
        Some((mut read, mut write)) => file::file(
            Path::new(&w.keep),
            &w.session,
            close,
            &mut *read,
            &mut *write,
        ),
        None => Filed::Not(format!(
            "the code host could not be asked, so nothing was filed{why}"
        )),
    };
    let (doc, rc) = match filed {
        Filed::At { link, title } => {
            let ran = serde_json::json!({"url": link.as_str(), "title": title}).to_string();
            match super::outcome(0, &w.session, Path::new(&w.keep), &ran, false, close) {
                Ok(doc) => (doc, 0),
                Err(why) => (failed(&w.session, &why), 2),
            }
        }
        Filed::Not(why) => (failed(&w.session, &why), 2),
    };
    if write_doc(w, &doc).is_err() {
        return 2;
    }
    if rc == 0 {
        tehas_core::outln!(
            "tehas plan: issue={} session={} filed=yes",
            w.issue,
            w.session
        );
    } else {
        eprintln!("tehas plan: issue={} the plan was not filed", w.issue);
    }
    rc
}

/// The next turn of a session whose filing answer was lost, with its branch
/// given: it settles the kept filing before anything else runs and runs
/// nothing itself. The plan is looked for by its title, as a lost answer
/// left it; found, the turn ends as filed, the record's wish on the document
/// so the original closes once. Not found, the plain filing and the one that
/// closes are offered again, and the look says so on the document. A site
/// that cannot tell keeps the record for the next turn. A refusal of the
/// settle stops it with 78, as the filing does.
fn file_settle_on(w: &Words, branch: &Branch<'_>) -> u8 {
    let (read, why) = match crate::wiring::settle(
        branch.lookup,
        branch.home.as_deref(),
        branch.pin.clone(),
        branch.settle,
    ) {
        crate::wiring::Settled::Refused(why) => return refuse(format!("tehas plan: {why}")),
        crate::wiring::Settled::Site(site) => {
            use tehas_ports::{Actor, Caller, Scope};
            match site.blueprints(&Actor::Ours(Scope::Full), Caller::new("plan")) {
                Ok(read) => (
                    Some(read as Box<dyn tehas_ports::Blueprints>),
                    String::new(),
                ),
                Err(o) => (None, format!(" ({})", tehas_adapter_api::caller::said(&o))),
            }
        }
        crate::wiring::Settled::Direct => return refuse(format!("tehas plan: {NO_SITE_FILING}")),
    };
    let settled = match read {
        Some(mut read) => file::settle(Path::new(&w.keep), &mut *read),
        None => file::Settled::Stay(format!("the code host could not be asked{why}")),
    };
    let (doc, rc, filed) = match settled {
        file::Settled::At { link, title, close } => {
            let ran = serde_json::json!({"url": link.as_str(), "title": title}).to_string();
            match super::outcome(0, &w.session, Path::new(&w.keep), &ran, false, close) {
                Ok(doc) => (doc, 0, true),
                Err(why) => (failed(&w.session, &why), 2, false),
            }
        }
        file::Settled::Reoffer => match super::reoffer(&w.session, Path::new(&w.keep)) {
            Ok(doc) => (doc, 0, false),
            Err(why) => (failed(&w.session, &why), 2, false),
        },
        file::Settled::Stay(why) => (failed(&w.session, &why), 2, false),
    };
    if write_doc(w, &doc).is_err() {
        return 2;
    }
    if rc == 0 && filed {
        tehas_core::outln!(
            "tehas plan: issue={} session={} filed=yes",
            w.issue,
            w.session
        );
    } else if rc != 0 {
        eprintln!(
            "tehas plan: issue={} the kept filing was not settled",
            w.issue
        );
    }
    rc
}

/// The turn's document, written the way a turn writes it: beside the out
/// file first, renamed once whole.
fn write_doc(w: &Words, doc: &str) -> Result<(), ()> {
    let new = format!("{}.new", w.out);
    if fs::write(&new, format!("{doc}\n"))
        .and_then(|()| fs::rename(&new, &w.out))
        .is_err()
    {
        let _ = fs::remove_file(&new);
        eprintln!("tehas plan: could not write {}", w.out);
        return Err(());
    }
    Ok(())
}

/// The document of a turn that failed with its session known, as
/// `turn::give_up` writes it.
fn failed(session: &str, why: &str) -> String {
    serde_json::json!({
        "session": session,
        "why": tehas_core::jq::first(why, tehas_core::plan::WHY_MAX),
    })
    .to_string()
}

/// The issue's {title, body}, read through the tickets port of the settled
/// site: the plan asks its own code host the way its writes do, and no
/// command of the host answers this read. An answer that gives no site is
/// refused in the poll's words, as the writes are; the words a refusal gives
/// are the whole of what a person reads, so they stay free of the prefix the
/// caller puts on them.
fn issue_text(issue: &str, branch: &Branch<'_>) -> Result<String, String> {
    use tehas_ports::{Actor, Caller, Depth, Scope, TicketKey};
    let site = match crate::wiring::settle(
        branch.lookup,
        branch.home.as_deref(),
        branch.pin.clone(),
        branch.settle,
    ) {
        crate::wiring::Settled::Site(site) => site,
        crate::wiring::Settled::Refused(why) => return Err(why),
        crate::wiring::Settled::Direct => return Err(NO_SITE_READS.to_string()),
    };
    let Ok(no) = issue.parse::<std::num::NonZeroU64>() else {
        return Err("the issue is no number".to_string());
    };
    let mut read = site
        .tickets(&Actor::Ours(Scope::Full), Caller::new("plan"))
        .map_err(|o| tehas_adapter_api::caller::said(&o).to_string())?;
    let got = read
        .ticket(
            &TicketKey::Number(no),
            Depth::Last {
                notes: std::num::NonZeroU32::MIN,
            },
            None,
        )
        .map_err(|o| tehas_adapter_api::caller::said(&o).to_string())?;
    Ok(serde_json::json!({"title": got.digest.title, "body": got.text}).to_string())
}

fn update_issue(w: &Words, branch: &Branch<'_>) -> u8 {
    let said =
        issue_text(&w.issue, branch).and_then(|was| update(&w.session, Path::new(&w.keep), &was));
    let new = format!("{}.new", w.out);
    let written = said.and_then(|said| {
        fs::write(&new, format!("{said}\n"))
            .and_then(|()| fs::rename(&new, &w.out))
            .map_err(|e| e.to_string())
    });
    match written {
        Ok(()) => {
            tehas_core::outln!(
                "tehas plan: issue={} session={} update=yes",
                w.issue,
                w.session
            );
            0
        }
        Err(why) => {
            let _ = fs::remove_file(&new);
            if !why.is_empty() {
                eprintln!("tehas plan: {why}");
            }
            eprintln!(
                "tehas plan: the drafted plan or the text of #{} could not be read",
                w.issue
            );
            2
        }
    }
}

/// Whether an allowed account asked for a plan or a refine: it approved the
/// text, links and all, as an approval does a cycle's (rule 5). Err when the
/// label events could not be read.
fn approved(issue: &str) -> Result<&'static str, ()> {
    for label in [
        tehas_core::credit::GrantLabel::Plan,
        tehas_core::credit::GrantLabel::Refine,
    ] {
        match label::allowed_issue(issue, Some(label)) {
            0 => return Ok("approved"),
            2 => return Err(()),
            _ => {}
        }
    }
    Ok("")
}

/// The issue's images, once per session, from the first turn. Err is the
/// status that ends the turn.
fn first_images(w: &Words, images: &str, branch: &Branch<'_>) -> Result<(), u8> {
    let got = approved(&w.issue)
        .map_err(|()| UNREAD.to_string())
        .and_then(|word| attach::issue_images(&w.issue, images, word));
    if let Err(why) = got {
        let _ = fs::remove_dir_all(images);
        eprintln!("tehas plan: {why}, not starting a turn");
        comment_on(branch, &w.issue, &no_session(&why));
        return Err(tehas_core::exit::plan::NOT_FETCHED);
    }
    let reads = attach::reads_images(&var("PI_ENSEMBLE_IMAGE"));
    if let Some(said) = attach::said(images, "planning session", &reads) {
        comment_on(branch, &w.issue, &said);
    }
    Ok(())
}

/// What a reply links, added to the session's images. Ok holds the new files.
/// A session that began without the directory goes on without it.
fn reply_images(w: &Words, images: &str, branch: &Branch<'_>) -> Result<String, u8> {
    if w.comment.is_empty() || !Path::new(images).join("manifest.json").is_file() {
        return Ok(String::new());
    }
    match attach::answer_images(images, &w.answer, &w.comment) {
        Ok((new, left)) => {
            if !left.is_empty() {
                comment_on(branch, &w.issue, &left_out(&left));
            }
            Ok(new)
        }
        Err(why) => {
            eprintln!("tehas plan: {why}, not starting a turn");
            comment_on(branch, &w.issue, &no_turn(&why));
            Err(tehas_core::exit::plan::NOT_FETCHED)
        }
    }
}

fn status(rc: u8) -> Result<(), u8> {
    if rc == 0 {
        Ok(())
    } else {
        Err(rc)
    }
}

/// What `tehas-cycle sandbox limits` handed out, held to its shape: fourteen
/// words of limits under tehas.slice, then the ten security options. A list
/// that drifted starts nothing. Err is the line to say.
fn held(rc: i32, words: &[String]) -> Result<(Vec<String>, Vec<String>), String> {
    let Some((limits, rest)) = slice::split(words).filter(|_| rc == 0) else {
        return Err("tehas plan: the container limits could not be made, not starting".into());
    };
    let (limits, security) = (limits.to_vec(), rest[..rest.len().min(10)].to_vec());
    match sandbox::shape(&limits, &security) {
        Ok(()) => Ok((limits, security)),
        Err(Misshaped::Limits) => {
            Err("tehas plan: the container limits could not be made, not starting".into())
        }
        Err(Misshaped::Security) => Err(format!(
            "tehas plan: tehas_sandbox_security gave {} words, wants 10: not starting a turn",
            security.len()
        )),
    }
}

/// The container's limits and security options, from the tehas-cycle beside
/// this command. Err is the exit status, said.
fn limits(libexec: &str) -> Result<(Vec<String>, Vec<String>), u8> {
    let out = Command::new(format!("{libexec}/tehas-cycle"))
        .args(["sandbox", "limits", "tehas plan", "a turn"])
        .stdin(Stdio::null())
        .stderr(Stdio::inherit())
        .output();
    let (rc, bytes) = out.map_or((127, Vec::new()), |o| {
        (o.status.code().unwrap_or(1), o.stdout)
    });
    if rc == 78 {
        return Err(78);
    }
    let words: Vec<String> = bytes
        .split(|b| *b == 0)
        .filter(|w| !w.is_empty())
        .map(|w| String::from_utf8_lossy(w).into_owned())
        .collect();
    held(rc, &words).map_err(refuse)
}

/// The docker line of a turn, in order. `head` is the container's name, its
/// user, its working directory and the image; `options` the limits, the
/// security options, the mounts, the images' options, the variables and the
/// hosts.
fn docker_line(head: [&str; 4], options: [&Vec<String>; 6], run: &[String]) -> Vec<String> {
    let [name, user, repo, image] = head;
    let [limits, security, rest @ ..] = options;
    let mut line: Vec<String> = [
        "docker",
        "run",
        sandbox::NEVER_PULL,
        "--rm",
        "--init",
        "--name",
        name,
    ]
    .map(String::from)
    .to_vec();
    line.extend_from_slice(limits);
    line.extend_from_slice(security);
    line.extend(["--user", user, "-w", repo].map(String::from));
    for words in rest {
        line.extend_from_slice(words);
    }
    line.extend([image, RUNNER].map(String::from));
    line.extend_from_slice(run);
    line
}

/// This command's rows of the table of runs, read off the docker lines: the
/// image's probe and the turn.
pub fn table() -> String {
    let image = "PI_ENSEMBLE_IMAGE";
    let none = Vec::new();
    let runs = [
        sandbox::capabilities(image),
        docker_line(["", "", "", image], [&none; 6], &[]),
    ];
    let rows = runs.iter().map(|run| {
        let at = run.iter().position(|w| w == image);
        let entry = at.and_then(|i| run.get(i + 1)).map_or("", String::as_str);
        format!("plan\t{image}\t{entry}")
    });
    rows.collect::<Vec<_>>().join("\n")
}

/// `tehas plan`, once the settings are loaded and required.
pub fn start(libexec: &str, given: &[String]) -> u8 {
    let lookup = tehas_core::features::env_lookup;
    let branch = Branch::of_the_host(&lookup);
    let pause = &mut std::thread::sleep;
    match words(given).and_then(|w| turn_of(libexec, &w, &branch, pause)) {
        Ok(rc) | Err(rc) => rc,
    }
}

/// The unit of the dispatcher's turn of `issue`, asked of what this process's
/// cgroup file says: that unit holds the turn's lock before it starts the
/// program, and one started by a dispatcher of 2.2 does not pass it on.
fn in_its_unit(cgroups: &str, issue: u64) -> bool {
    let unit = format!("tehas-plan-{issue}.service");
    cgroups
        .lines()
        .filter_map(|l| l.splitn(3, ':').nth(2))
        .any(|path| path.split('/').any(|part| part == unit))
}

/// The lock of the turn of `issue`, held until this program ends:
/// `state/plan-<n>.json.lock`, whoever starts the turn. The dispatcher's unit
/// holds it already, and then there is nothing to keep here. No program this
/// one starts is given a lock taken here, so nothing that outlives the turn
/// keeps it. Err is the status of a turn refused, its line said.
fn turn_lock(home: &str, issue: &str, cgroups: &str) -> Result<Option<fs::File>, u8> {
    let Ok(n) = issue.parse::<u64>() else {
        eprintln!("tehas plan: {issue} is no issue number, not starting a turn");
        return Err(tehas_core::exit::USAGE);
    };
    let path = Home::of_text(home).plan_file(n, ".lock");
    let own = lock::held_here(&path) || in_its_unit(cgroups, n);
    let mine = if own {
        None
    } else {
        let made = path.parent().map_or(Ok(()), |dir| {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
        });
        // A reader that asks whether the lock is held has it for a moment.
        let taken = made
            .map_err(|e| e.to_string())
            .and_then(|()| lock::take(&path, LOCK_WAIT));
        match taken {
            Ok(Some(f)) => Some(f),
            Ok(None) => {
                let since = tehas_core::lock::since(&path)
                    .map_or_else(String::new, |at| format!(" since {at}"));
                eprintln!(
                    "tehas plan: a planning turn of #{n} is running{since}, not starting another"
                );
                return Err(tehas_core::exit::plan::BUSY);
            }
            Err(why) => {
                return Err(refuse(format!(
                "tehas plan: the lock of the turn could not be taken ({why}), not starting a turn"
            )))
            }
        }
    };
    tehas_core::lock::stamp(&path);
    Ok(mine)
}

/// How long a turn waits that hears the upstream is busy, from the end of
/// its ask. The upstream mints once a minute for a scope, and the token
/// command keeps a refusal for a minute from its answer on, in whole
/// seconds: this is past both.
const BUSY_WAIT: Duration = Duration::from_secs(62);

/// What on this host holds the start of a planning turn, of a session's
/// first one where `first`: the pause flag, or the limit.
fn host_hold(home: &Path, first: bool) -> Option<&'static str> {
    let at = Home::new(home);
    if tehas_core::pause::read(&at.state(State::Pause)).state != "none" {
        return Some("the factory was paused");
    }
    let limit = tehas_core::limit::read(&at.state(State::Limit), time::now());
    let no_plan = || {
        limit
            .fields
            .iter()
            .any(|(k, v)| k == "plan" && v == "false")
    };
    match limit.state {
        "none" => None,
        "ok" if !(first && no_plan()) => None,
        _ => Some("the limit came to hold planning turns"),
    }
}

/// A planning turn that waits for the upstream, before it has its token.
struct Waiting<'a> {
    issue: &'a str,
    /// The first turn of its session.
    first: bool,
    /// The dispatcher started it, for a session it has on record.
    ours: bool,
    /// And it put `tehas:planning` on the issue.
    marked: bool,
    /// A program manages this host.
    managed: bool,
    home: &'a Path,
    /// When the turn began: what was taken back since ends it.
    since: i64,
    /// Whether the host held planning turns as it began: a turn run by hand
    /// goes on past that, as ever.
    held: bool,
}

/// Why a turn that waited does not start, in the words of its line.
#[derive(Debug, PartialEq)]
enum NoStart {
    /// A person took it back: it is not wanted any more.
    TakenBack(String),
    /// Something holds it, or could not be read: the same turn may run later.
    NotNow(String),
}

impl Waiting<'_> {
    /// The wait, by `pause`, and a second look: a poll starts nothing of an
    /// issue whose turn runs, so what a person took back meanwhile is seen
    /// here or nowhere. No signal is caught yet, so a stop ends the wait
    /// with the program, and the lock with it. Err is the status of a turn
    /// that does not start, its line said.
    fn out(&self, branch: &Branch<'_>, pause: &mut dyn FnMut(Duration)) -> Result<(), u8> {
        eprintln!(
            "tehas plan: the upstream is busy, so the token of #{} is asked for once more in {} seconds",
            self.issue,
            BUSY_WAIT.as_secs()
        );
        pause(BUSY_WAIT);
        self.goes(branch).map_err(|no| {
            let (why, rc) = match no {
                NoStart::TakenBack(why) => (why, tehas_core::exit::plan::WITHDRAWN),
                NoStart::NotNow(why) => (why, tehas_core::exit::plan::BUSY),
            };
            eprintln!(
                "tehas plan: {why} while the turn of #{} waited for its token, not starting a turn",
                self.issue
            );
            rc
        })
    }

    /// Whether the turn may still start: the host holds no more than when it
    /// began, the issue is open and marked, and what the turn rests on still
    /// stands, on the issue or on the epic it came from
    /// (`label::turn_stands`). The room on the host is not asked for again.
    fn goes(&self, branch: &Branch<'_>) -> Result<(), NoStart> {
        use tehas_core::credit::Ended;
        use tehas_ports::{Actor, Caller, Mark, Scope, TicketKey, TicketState};
        if let Some(why) = host_hold(self.home, self.first).filter(|_| !self.held) {
            return Err(NoStart::NotNow(why.to_string()));
        }
        let unread = |why: &str| NoStart::NotNow(format!("the issue could not be read ({why})"));
        let back = |why: &str| NoStart::TakenBack(why.to_string());
        let site = match crate::wiring::settle(
            branch.lookup,
            branch.home.as_deref(),
            branch.pin.clone(),
            branch.settle,
        ) {
            crate::wiring::Settled::Site(site) => site,
            crate::wiring::Settled::Refused(why) => return Err(unread(&why)),
            crate::wiring::Settled::Direct => return Err(unread(NO_SITE_READS)),
        };
        let no: std::num::NonZeroU64 =
            (self.issue.parse()).map_err(|_| unread("the issue is no number"))?;
        let now = site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("plan"))
            .and_then(|mut t| match t.several(&[TicketKey::Number(no)]).pop() {
                Some((_, got)) => got,
                None => Err(tehas_ports::Outcome::NotFound),
            })
            .map_err(|o| unread(tehas_adapter_api::caller::said(&o)))?;
        if let TicketState::Closed(_) = now.state {
            return Err(back("the issue was closed"));
        }
        let planning = Mark::State(tehas_ports::State::Planning);
        if self.marked && !now.marks.contains(&planning) {
            return Err(back("the planning label was taken off"));
        }
        let rests = match self.ours {
            false => Rests::Since(self.since),
            true => {
                let home = self.home;
                let record = record_of(home, no.get()).map_err(|why| unread(&why))?;
                let Some(record) = record.filter(|r| r.running) else {
                    return Err(back("its planning session was ended"));
                };
                let root = match record.opened.auto {
                    true => root_of(home, no.get()),
                    false => Ok(None),
                };
                Rests::Session(record, root)
            }
        };
        let on = Waited {
            number: no.get(),
            now: &now,
            managed: self.managed,
        };
        label::turn_stands(site, self.home, &on, &rests).map_err(|over| {
            let of = |on: u64| match on == no.get() {
                true => (String::new(), "the issue".to_string()),
                false => (format!(" its epic #{on}"), format!("its epic #{on}")),
            };
            match over {
                Over::Ended((on, Ended::TakenOff(label, who))) => back(&format!(
                    "{} was taken off{} by '{who}'",
                    label.name(),
                    of(on).0
                )),
                Over::Ended((on, Ended::Held(who))) => {
                    back(&format!("a comment by '{who}' came to hold {}", of(on).1))
                }
                Over::EpicClosed(e) => back(&format!("its epic #{e} was closed")),
                Over::EpicReopened(e) => {
                    back(&format!("its epic #{e} was closed and opened again"))
                }
                Over::Ended((on, Ended::Unread(_))) => unread(&format!(
                    "whether the approval of {} was taken off, or a comment holds it, is not known",
                    of(on).1
                )),
            }
        })
    }
}

/// The planning session of issue `n` on record, None where there is none.
fn record_of(home: &Path, n: u64) -> Result<Option<Record>, String> {
    let show = Verb::PlanShow(Plans::Issue(n));
    let said = store::call(home, &show).map_err(|no| no.line)?;
    let row = said.get("planning").filter(|p| !p.is_null());
    let record = row.map(Record::of).transpose();
    record.map_err(|e| format!("its planning session on record: {e}"))
}

/// The approval the cycle of issue `n` rests on, for a session the factory
/// opened for its park. An error where the store did not say.
fn root_of(home: &Path, n: u64) -> Result<Option<Root>, ()> {
    let said = store::call(home, &Verb::ApprovalCurrent { issue: n }).map_err(drop)?;
    let row = said.get("current").ok_or(())?;
    let none = serde_json::Value::Null;
    let rests_on = said.get("rests_on").unwrap_or(&none);
    let Some(root) = tehas_cycle::gives::root(row, rests_on) else {
        return Ok(None);
    };
    let text = |k: &str| root.get(k).and_then(serde_json::Value::as_str);
    let proof = text("proof");
    Ok(approval::base_proven(proof, true).then(|| Root {
        at: root.get("at").and_then(serde_json::Value::as_i64),
        event: (text("event_id").map(str::to_string))
            .filter(|_| proof == Some(approval::PROOF_EVENT)),
    }))
}

/// The turn, with what its wait for a token takes: the `host` its second
/// look reads by, and the `pause` it waits with.
fn turn_of(
    libexec: &str,
    w: &Words,
    host: &Branch<'_>,
    pause: &mut dyn FnMut(Duration),
) -> Result<u8, u8> {
    // The probe below waits by the setting, so one it cannot read is
    // refused before any call.
    let caps_wait = caps_wait_or_refuse()?;
    sandbox::settings_ok().map_err(refuse)?;
    // Docker would create a missing mount source as a root-owned directory.
    settings::checkout().map_err(refuse)?;
    let branch = settings::branch().map_err(refuse)?;
    let depth = tehas_core::depth::from_env().map_err(refuse)?;
    // No container starts outside the slice, and none with half its limits.
    let (limits, security) = limits(libexec)?;

    let home = var("TEHAS_HOME");
    let src = var("TEHAS_WORK_REPO");
    // The workspace inside the container, and the directory on the host behind it.
    let repo = var("TEHAS_WORK_DIR");
    let issue = w.issue.as_str();
    let tree = format!("{repo}-plan-{issue}");
    let image = var("PI_ENSEMBLE_IMAGE");
    let limit: u64 = var("TEHAS_PLAN_TIMEOUT")
        .parse()
        .map_err(|_| refuse("tehas plan: TEHAS_PLAN_TIMEOUT is no number of seconds"))?;
    let log = format!(
        "{home}/logs/plan-{issue}-{}.jsonl",
        time::stamp(time::now())
    );
    let name = format!("tehas-plan-{issue}");
    let runs = format!("{}/.pi/agent/ensemble-runs/plan-{issue}", var("HOME"));
    // The turn's own state on the host, beside the workspace and not in it.
    let container = format!("{tree}.state");
    let images = format!("{}/images", w.keep);
    // What a turn's container is given of them: a copy beside the workspace, so
    // no container sees the keep directory.
    let images_given = format!("{tree}.images");
    let images_inside = format!("{repo}.images");

    // Before the token, the keep directory and the workspace: a turn beside
    // another one of the issue touches nothing.
    let cgroups = fs::read_to_string("/proc/self/cgroup").unwrap_or_default();
    let lock = turn_lock(&home, issue, &cgroups)?;

    // The session's token for the turn's container, had from the token
    // command: it stays in the kept folder on the host, which the
    // container's git asks through its credential helper; no token goes
    // to the container by name, by argument or by environment, and no
    // token of the App's own and none of the load stands in the
    // environment any child inherits.
    let waiting = Waiting {
        issue,
        first: !w.brief.is_empty(),
        // The lock was held already: the dispatcher's own turn.
        ours: lock.is_none(),
        marked: lock.is_none() && !tehas_core::read_only::on(),
        managed: settings::managed(var),
        home: Path::new(&home),
        since: time::now(),
        held: host_hold(Path::new(&home), !w.brief.is_empty()).is_some(),
    };
    crate::session::tokens_after("tehas plan", &mut || waiting.out(host, pause))?;
    let _ = fs::create_dir_all(format!("{home}/logs"));

    if w.brief.is_empty() && chose_file(&w.keep, &w.answer) {
        return Ok(file_plan(w));
    }
    // A filing whose answer was lost is settled before anything else runs:
    // the plan is looked for by its title, and no container starts for a
    // session whose plan may stand filed already (file.rs).
    if w.brief.is_empty() && file::kept(Path::new(&w.keep)) {
        let host_lookup = tehas_core::features::env_lookup;
        return Ok(file_settle_on(w, &Branch::of_the_host(&host_lookup)));
    }
    if w.brief.is_empty() && chose_update(&w.keep, &w.answer) {
        let host_lookup = tehas_core::features::env_lookup;
        return Ok(update_issue(w, &Branch::of_the_host(&host_lookup)));
    }

    // The bot's identity is the tehas user's own.
    let (bot_name, bot_email) = (
        review::git_global("user.name"),
        review::git_global("user.email"),
    );
    if bot_name.is_empty() || bot_email.is_empty() {
        eprintln!(
            "tehas plan: git user.name and user.email are not set for {}",
            account::name()
        );
        return Err(64);
    }
    let give = var("TEHAS_WORK_IMAGES") == "1";
    // Their paths are this command's to give, not the instance's: dropped
    // whether or not this turn is given attachments, so no container names a
    // directory tehas did not mount. So is the issue, and so is where the
    // session lives: in the clone, carried between turns.
    for name in [
        "PI_ENSEMBLE_EXTRA_IMAGE_DIRS",
        "PI_ENSEMBLE_PLAN_ISSUE",
        "PI_ENSEMBLE_PLAN_SESSION_DIR",
        "PI_ENSEMBLE_PLAN_CACHE_TTL_MS",
    ] {
        env::remove_var(name);
    }
    let who = Identity {
        tree: &repo,
        name: &bot_name,
        email: &bot_email,
    };
    let envs = sandbox::env_options(
        Kind::Turn,
        &who,
        &sandbox::ensemble(Kind::Turn),
        &sandbox::tokens(),
    )
    .map_err(|why| refuse(format!("tehas plan: {why}, not starting a turn")))?;
    let hosts = sandbox::network(&var("PI_ENSEMBLE_HOST_ALIASES"))
        .map_err(|why| refuse(format!("tehas plan: {why}, not starting a turn")))?;

    // An image whose runner does not take planning turns runs none, before
    // anything is fetched or cloned.
    let caps = review::capabilities(&image, caps_wait);
    let lib = Path::new(libexec).join("../lib");
    if tehas_cycle::caps::mode(&caps, "planTurns", Some(&lib)).0 != "native" {
        return Err(refuse(format!("tehas plan: {image} runs no planning turns (its --capabilities has no features.planTurns), not starting a turn")));
    }
    // And the turn's git signs from the helper the image must carry: an
    // image of an older release lacks the file, and the agent would
    // begin only to find git mute (tehas-app/tehas-factory#5087). Ask
    // before the agent begins, as the cycle's start does; a docker that
    // cannot ask is the turn's own question to answer.
    if sandbox::image_holds_helper(&image) == Ok(false) {
        return Err(refuse(format!(
            "tehas plan: the sandbox image {image} is older than this host: it carries no {}; build it with {home}/sandbox/build.sh or, for an image of your own, put the helper into it, not starting a turn",
            sandbox::CREDENTIAL_HELPER
        )));
    }

    // A fresh workspace for this turn, as a cycle gets one. Only a directory
    // tehas made is ever removed.
    let works = Path::new(&tree)
        .parent()
        .map_or("/".to_string(), |p| p.display().to_string());
    let rules = format!("{libexec}/../lib/issue-brief.md");
    let brief = (!w.brief.is_empty()).then_some((w.brief.as_str(), rules.as_str()));
    status(turn::workspace(&works, &w.keep, brief))?;

    let mut new = String::new();
    if give {
        // The run's writes, with the parts of the branch given once: the
        // settle of the operator's site itself runs only where a write is
        // about to happen, on each notice. The turn's read of the label
        // events stays on the host's gh: it needs only issue read, so a
        // turn reads one way and writes the other, by design. The issue
        // text of an update reads through the settled site, asked by
        // `update_issue` on the same branch.
        let host_lookup = tehas_core::features::env_lookup;
        let writes = Branch::of_the_host(&host_lookup);
        if w.brief.is_empty() {
            new = reply_images(w, &images, &writes)?;
        } else {
            first_images(w, &images, &writes)?;
        }
    }
    status(turn::give(&works, &images, &images_given, give))?;
    let mut image_opts: Vec<String> = Vec::new();
    if Path::new(&images_given).is_dir() {
        image_opts = vec![
            "-v".into(),
            format!("{images_given}:{images_inside}:ro"),
            "-e".into(),
            format!("PI_ENSEMBLE_EXTRA_IMAGE_DIRS={images_inside}"),
            "-e".into(),
            format!("PI_ENSEMBLE_PLAN_ISSUE={issue}"),
        ];
    }

    let gone = |dir: &str| fs::remove_dir_all(dir).is_ok() || !Path::new(dir).exists();
    let made = fs::create_dir_all(&works).is_ok()
        && fs::write(Path::new(&works).join(".tehas-workspaces"), "").is_ok()
        && gone(&tree)
        && gone(&container)
        && sandbox::clone(&src, &tree, &branch, depth);
    if !made {
        return Err(refuse(format!(
            "tehas plan: could not make the workspace {tree}, not starting a turn"
        )));
    }
    if brief.is_none() {
        turn::reach_pin(&src, &tree, &w.keep, &branch, depth);
    }
    status(turn::place(&tree, &w.keep, &branch, brief.is_some()))?;

    let run = if brief.is_some() {
        let mut text = String::new();
        let read = fs::File::open(format!("{}/brief.md", w.keep))
            .and_then(|mut f| f.read_to_string(&mut text));
        if read.is_err() {
            return Err(refuse(format!(
                "tehas plan: the brief of #{issue} could not be read, not starting a turn"
            )));
        }
        let typed = tehas_cycle::caps::verb(&caps, "plan", "--type");
        let (what, kind) = descriptor(&text, issue, typed);
        let named = if tehas_cycle::caps::verb(&caps, "plan", "--issue") {
            issue
        } else {
            ""
        };
        turn::first(&w.keep, &what, kind, named)
    } else {
        turn::later(&w.session, &w.answer, &tree, &repo, &new)?
    };

    // The turn's own copy of the host's code index, asked for only once this
    // turn will start: a turn that never began leaves no copy behind.
    if !sandbox::seed(
        &container,
        &Home::of_text(&home)
            .state(State::CodeIndex)
            .display()
            .to_string(),
    ) {
        tehas_core::outln!("tehas plan: the code index could not be copied into {container}/cache, this turn searches without one");
    }
    // The mounts name directories that only exist now.
    let paths = Paths {
        tree: &repo,
        host: &tree,
        state: &container,
        runs: &runs,
    };
    let mounts = sandbox::prepared_mounts(Kind::Turn, &paths).map_err(|why| {
        if !why.is_empty() {
            eprintln!("{why}");
        }
    });
    let at = Path::new(&container);
    let models = models::write_for_container(&at.join("models.json"), &at.join("endpoints"));
    let (Ok(mounts), Some(())) = (mounts, models) else {
        return Err(refuse(
            "tehas plan: could not prepare the sandbox, not starting a turn",
        ));
    };

    let user = sandbox::user();
    let head = [name.as_str(), &user, &repo, &image];
    let options = [&limits, &security, &mounts, &image_opts, &envs, &hosts];
    let mut line = docker_line(head, options, &run);
    let turn = Turn {
        issue,
        session: &w.session,
        refine: w.refine,
        out: &w.out,
        keep: &w.keep,
        tree: &tree,
        state: &container,
        images: &images_given,
        log: &log,
    };
    // forge.sock, served from just before the container starts until it
    // ends, and ended on every way out (src/forge.rs).
    let lookup = tehas_core::features::env_lookup;
    let forge = crate::forge::start(
        "tehas plan",
        Path::new(&container),
        Path::new(&home),
        &lookup,
        || crate::forge::lender("tehas plan", &lookup),
    );
    // Only beside a socket that stands: tehas-forge has no other road.
    let at = Path::new(&home);
    if let Some(sock) = forge.as_ref().and_then(crate::forge::Serving::sock) {
        let gh = container_gh::options("tehas plan", Kind::Turn, &image, at, sock, &lookup);
        // After `docker run`.
        line.splice(2..2, gh);
    } else {
        container_gh::unserved(at);
    }
    let argv: Vec<&str> = line.iter().map(String::as_str).collect();
    Ok(turn::run(&turn, limit, &name, &argv, forge))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::text::has_marker;

    #[test]
    fn the_planning_comments_disarm_the_text_they_quote() {
        let agent = "<!-- tehas:millwright issue=5 action=retry -->";
        let quoted = format!("the link {agent} is gone");
        for body in [no_session(&quoted), left_out(&quoted), no_turn(&quoted)] {
            assert!(!has_marker(&body), "{body}");
            assert!(body.contains("is gone"), "{body}");
        }
    }

    fn given(words: &str) -> Vec<String> {
        words.split(' ').map(String::from).collect()
    }

    #[test]
    fn a_first_and_a_later_turn_are_read_and_the_last_flag_counts() {
        let dir = tehas_core::testdir::TestDir::new("plan-start");
        let brief = dir.join("brief.md");
        fs::write(&brief, "# T\n").unwrap();
        let b = brief.display();
        let w = parse(&given(&format!(
            "7 --out o --keep k --brief {b} --kind refine --out p"
        )))
        .unwrap();
        assert_eq!(
            (w.out.as_str(), w.keep.as_str(), w.refine),
            ("p", "k", true)
        );
        let w = parse(&given(&format!(
            "7 --out o --keep k --session abc-1 --answer {b} --comment 12"
        )))
        .unwrap();
        assert_eq!(
            (w.session.as_str(), w.comment.as_str(), w.refine),
            ("abc-1", "12", false)
        );
    }

    /// A caps wait the turn cannot read stops it with 78, before any call:
    /// a valid value gives its seconds, an unset one the default.
    #[test]
    fn an_unreadable_caps_wait_refuses_the_turn_before_any_call() {
        std::env::set_var("TEHAS_CAPS_WAIT", "abc");
        assert_eq!(caps_wait_or_refuse(), Err(78), "letters are no seconds");
        std::env::set_var("TEHAS_CAPS_WAIT", "30");
        assert_eq!(caps_wait_or_refuse(), Ok(30));
        std::env::remove_var("TEHAS_CAPS_WAIT");
        assert_eq!(caps_wait_or_refuse(), Ok(120), "unset waits the default");
    }

    #[test]
    fn words_that_are_no_turn_are_refused() {
        let dir = tehas_core::testdir::TestDir::new("plan-start-bad");
        let brief = dir.join("brief.md");
        fs::write(&brief, "# T\n").unwrap();
        let b = brief.display();
        for bad in [
            String::new(),
            "7".into(),
            format!("x --out o --keep k --brief {b}"),
            format!("07a --out o --keep k --brief {b}"),
            "7 --out o --keep k".into(),
            format!("7 --keep k --brief {b}"),
            format!("7 --out o --brief {b}"),
            format!("7 --out o --keep k --brief {b} --session abc"),
            format!("7 --out o --keep k --brief {b} --comment 3"),
            "7 --out o --keep k --session abc".into(),
            "7 --out o --keep k --brief /no/such/brief".into(),
            format!("7 --out o --keep k --session a;b --answer {b}"),
            format!("7 --out o --keep k --session abc --answer {b} --comment 1x"),
            format!("7 --out o --keep k --brief {b} --verbose"),
            format!("7 --out o --keep k --brief {b} --kind plan"),
            format!("7 --out o --keep k --brief {b} --out"),
        ] {
            assert_eq!(parse(&given(&bad)), None, "{bad}");
        }
    }

    #[test]
    fn only_fourteen_limits_under_the_slice_and_the_ten_security_words_pass() {
        let w = |line: &str| -> Vec<String> { line.split_whitespace().map(String::from).collect() };
        let fourteen = "--cgroup-parent tehas.slice --memory 2048m --memory-swap 2048m --memory-reservation 2g --cpus 3.75 --pids-limit 4096 --cpu-shares 1024";
        let ten = "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw,exec,nosuid,nodev,size=1024m,mode=1777";
        let good = w(&format!("{fourteen} {ten}"));
        assert_eq!(
            held(0, &good).map(|(l, s)| (l.len(), s.len())),
            Ok((14, 10))
        );
        assert!(held(1, &good).is_err());
        let limits = "tehas plan: the container limits could not be made, not starting";
        for bad in [
            String::new(),
            format!("--cgroup-parent tehas.slice --memory 2048m {ten}"),
            fourteen.replace("tehas.slice", "other.slice") + " " + ten,
        ] {
            assert_eq!(held(0, &w(&bad)), Err(limits.to_string()), "{bad}");
        }
        for (n, bad) in [
            (8, "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true"),
            (10, "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw --tmpfs /var/tmp:rw"),
            (10, "--cap-drop NET_RAW --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw,exec,nosuid,nodev,size=1024m,mode=1777"),
            (10, "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw,exec,nosuid,nodev,size=0m,mode=1777"),
            (10, "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw,exec,nosuid,nodev,size=12xm,mode=1777"),
        ] {
            assert_eq!(
                held(0, &w(&format!("{fourteen} {bad}"))),
                Err(format!("tehas plan: tehas_sandbox_security gave {n} words, wants 10: not starting a turn")),
                "{bad}"
            );
        }
    }

    #[test]
    fn a_turn_knows_its_own_unit_and_no_other() {
        let unit =
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/tehas-plan-7.service\n";
        assert!(in_its_unit(unit, 7));
        assert!(!in_its_unit(unit, 70));
        assert!(!in_its_unit("0::/user.slice/session-3.scope\n", 7));
        assert!(!in_its_unit("0::/a/xtehas-plan-7.service\n", 7));
        assert!(!in_its_unit("", 7));
    }

    /// A unit of a dispatcher before this release holds the lock and does not
    /// pass it on: its turn is no second one.
    #[test]
    fn a_turn_in_its_own_unit_is_not_refused_by_the_units_lock() {
        let d = tehas_core::testdir::TestDir::new("plan-own-unit");
        let home = d.path().to_string_lossy().into_owned();
        let first = turn_lock(&home, "7", "").unwrap();
        // This process holds it: as handed down.
        assert!(first.is_some());
        assert!(turn_lock(&home, "7", "").unwrap().is_none());
        assert!(turn_lock(&home, "8", "0::/x/tehas-plan-8.service")
            .unwrap()
            .is_none());
        assert_eq!(
            turn_lock(&home, "99999999999999999999", "").unwrap_err(),
            64
        );
    }

    #[test]
    fn only_a_tick_of_update_after_a_drafted_plan_updates_the_issue() {
        let dir = tehas_core::testdir::TestDir::new("plan-start-update");
        let keep = dir.display().to_string();
        let answer = dir.join("answer.md").display().to_string();
        fs::write(&answer, "note\nalice chose: Update this issue\n").unwrap();
        fs::write(dir.join("exit"), "12\n").unwrap();
        assert!(chose_update(&keep, &answer));
        fs::write(dir.join("exit"), "11\n").unwrap();
        assert!(!chose_update(&keep, &answer));
        fs::write(dir.join("exit"), "12\n").unwrap();
        fs::write(&answer, "alice chose: Update this issue, but\n").unwrap();
        assert!(!chose_update(&keep, &answer));
    }

    /// A tick to file after a drafted plan is the host's to file: no turn
    /// runs for it. Before a plan was shown, it is an answer like any other.
    #[test]
    fn only_a_tick_to_file_after_a_drafted_plan_files_it_on_the_host() {
        let dir = tehas_core::testdir::TestDir::new("plan-start-file");
        let keep = dir.display().to_string();
        let answer = dir.join("answer.md").display().to_string();
        fs::write(&answer, "note\nalice chose: File as a new issue\n").unwrap();
        fs::write(dir.join("exit"), "12\n").unwrap();
        assert!(chose_file(&keep, &answer));
        assert!(!chose_update(&keep, &answer));
        // The tick that also closes the issue files it the same way.
        fs::write(
            &answer,
            "alice chose: File as a new issue and close this one\n",
        )
        .unwrap();
        assert!(chose_file(&keep, &answer));
        assert!(turn::chose_close_and_file(
            &fs::read(&answer).unwrap_or_default()
        ));
        fs::write(dir.join("exit"), "11\n").unwrap();
        assert!(!chose_file(&keep, &answer));
    }

    /// The tick that files and closes is a filing whose document says the
    /// original is to be closed; an ordinary filing says nothing of it. The
    /// plan is opened once either way.
    #[test]
    fn the_filing_of_a_tick_that_closes_says_the_original_closes() {
        for (words, closes) in [
            ("alice chose: File as a new issue", false),
            ("alice chose: File as a new issue and close this one", true),
        ] {
            let world = tehas_ports::fake::World::new().ticket(7, |t| t.title("Widgets"));
            reset_law_counters();
            LAW_WORLD.with(|w| *w.borrow_mut() = Some(world.clone()));
            let dir = keep_with_draft("plan-writes-close");
            let out = dir.join("out.json");
            let answer = dir.join("answer.md");
            fs::write(&answer, format!("{words}\n")).unwrap();
            let mut w = law_words(dir.path(), &out);
            w.answer = answer.display().to_string();
            let branch = branch_over(&|_| None, None);
            assert_eq!(file_plan_on(&w, &branch), 0, "{words}");
            let said: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&out).expect("the document is written"))
                    .expect("the document is JSON");
            assert!(
                said["filed"].is_array(),
                "{words}: the plan was not filed: {said}"
            );
            assert_eq!(
                said.get("close") == Some(&serde_json::json!(true)),
                closes,
                "{words}: {said}"
            );
            let site = tehas_ports::fake::FakeSite::new(&world);
            use tehas_ports::{Actor, Caller, Scope, Site, Within};
            let mut b = site
                .blueprints(&Actor::Ours(Scope::Full), Caller::new("law"))
                .expect("the world answers the blueprints reads");
            let first = std::num::NonZeroU32::new(20).unwrap();
            let hits = b
                .search(LAW_TITLE, Within::Titles, None, first)
                .expect("the search answers");
            assert_eq!(hits.items.len(), 1, "{words}: the plan is filed once");
        }
    }

    /// What a host's filing writes for the dispatcher: the turn's document of
    /// a filed plan, or the session with why, as a failed turn's.
    #[test]
    fn a_failed_filing_writes_the_session_and_why() {
        let doc: serde_json::Value =
            serde_json::from_str(&failed("abc", "the plan was not filed: refused")).unwrap();
        assert_eq!(doc["session"], "abc");
        assert_eq!(doc["why"], "the plan was not filed: refused");
    }

    /// A home where no site stands is a stop before any turn of filing runs
    /// (#3694, hard rule 2). The home goes into the environment of a child of
    /// this test binary: a process-wide set_var in the parallel run would race
    /// any other test that reads TEHAS_HOME.
    #[test]
    fn a_home_where_no_site_stands_stops_the_filing_exit_78() {
        let ran = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "plan::start::tests::the_child_filing_stops_78_with_no_site",
            ])
            .env("TEHAS_PLAN_SITE_CHILD", "1")
            .env_remove("TEHAS_HOME")
            .output()
            .unwrap();
        // stdout pins that the filter matched a test at all: 0 passed is a
        // green run of nothing.
        let out = String::from_utf8_lossy(&ran.stdout);
        assert!(
            ran.status.success() && out.contains("1 passed"),
            "the child did not pass: {out}{}",
            String::from_utf8_lossy(&ran.stderr)
        );
    }

    #[test]
    fn the_child_filing_stops_78_with_no_site() {
        // Only the parent above runs it with the marker; alone it is nothing.
        if std::env::var("TEHAS_PLAN_SITE_CHILD").is_err() {
            return;
        }
        let dir = tehas_core::testdir::TestDir::new("plan-start-site");
        env::set_var("TEHAS_HOME", dir.path());
        let rc = file_plan(&Words::default());
        assert_eq!(rc, 78);
    }

    const LAW_SESSION: &str = "ghs_law_session_token";
    /// The load's own App token, which the road must take out of the
    /// environment: no load token stands in any child of a session.
    const LAW_LOAD: &str = "ghs_law_load_token";

    /// The token command of the law's home: the stub the law wrote beside
    /// the console's place, recording each ask in `asked`.
    fn law_console(home: &Path, body: &str) {
        tehas_core::testing::write_exe(home.join("console"), body).unwrap();
    }

    /// The child of this test binary runs the session road with the law's
    /// home and token command: the home goes into the child's environment,
    /// as a process-wide set_var in the parallel run would race any other
    /// test that reads it. The child says one `rc=` line the law reads.
    fn tokens_cmd(home: &Path) -> std::process::Command {
        tokens_cmd_from(&std::env::current_exe().unwrap(), home)
    }

    /// The same child run from a program of the law's own choosing, so a
    /// law can stand a copy of the test binary in the place of the console
    /// beside itself, as an installed host has it.
    fn tokens_cmd_from(exe: &Path, home: &Path) -> std::process::Command {
        let mut cmd = child_cmd(exe, "the_child_walks_the_plan_session_road", home);
        cmd.env("TEHAS_PLAN_TOKEN_CHILD", "1");
        cmd
    }

    /// The test `child` of this file, run alone by the program `exe` with the
    /// law's home and token command.
    fn child_cmd(exe: &Path, child: &str, home: &Path) -> std::process::Command {
        let mut cmd = std::process::Command::new(exe);
        cmd.args([
            "--exact",
            &format!("plan::start::tests::{child}"),
            "--nocapture",
        ])
        .env("TEHAS_PLAN_TOKEN_SAY", home.join("said"))
        .env("TEHAS_HOME", home)
        .env("TEHAS_REPO", "acme/widget")
        .env("TEHAS_ADAPTER_APP_ID", "77")
        .env("TEHAS_ADAPTER_RENEW_EVERY", "3600")
        .env("TEHAS_CONSOLE", home.join("console"))
        .env("GH_TOKEN", LAW_LOAD)
        .env_remove("TEHAS_CONSOLE_CMD")
        .env_remove("TEHAS_ADAPTER_UPSTREAM")
        .env_remove("TEHAS_ADAPTER_SOCK_DIR")
        .env_remove(sandbox::CYCLE_TOKEN)
        .stdin(std::process::Stdio::null());
        cmd
    }

    fn ran(cmd: &mut std::process::Command) -> (i32, String, String) {
        let ran = cmd.output().expect("the child runs");
        (
            ran.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&ran.stdout).to_string(),
            String::from_utf8_lossy(&ran.stderr).to_string(),
        )
    }

    #[test]
    fn the_child_walks_the_plan_session_road() {
        // Only the laws above run it with the marker; alone it is nothing.
        if std::env::var("TEHAS_PLAN_TOKEN_CHILD").is_err() {
            return;
        }
        let home = env::var("TEHAS_HOME").unwrap_or_default();
        let lookup = fixed(&[]);
        let mut waits = Vec::new();
        let got = match env::var("TEHAS_PLAN_TOKEN_WAITS")
            .unwrap_or_default()
            .as_str()
        {
            "none" => crate::session::tokens("tehas dev"),
            how => {
                LAW_WORLD.with(|w| *w.borrow_mut() = Some(planning_world(|t| t)));
                let waiting = waiting_at(Path::new(&home));
                crate::session::tokens_after("tehas plan", &mut || {
                    waiting.out(&branch_over(&lookup, None), &mut |long| {
                        waits.push(long.as_secs());
                        match how {
                            "real" => std::thread::sleep(long),
                            "unmarked" => LAW_WORLD.with(|w| *w.borrow_mut() = Some(bare())),
                            _ => {}
                        }
                    })
                })
            }
        };
        if !waits.is_empty() {
            fs::write(Path::new(&home).join("waits"), format!("{waits:?}")).unwrap();
        }
        let line = match got {
            Ok(()) => {
                let gh = env::var("GH_TOKEN").unwrap_or_else(|_| "(none)".to_string());
                let cycle = env::var(sandbox::CYCLE_TOKEN).unwrap_or_else(|_| "(none)".to_string());
                format!("rc=ok gh={gh} cycle={cycle}")
            }
            Err(rc) => format!("rc={rc}"),
        };
        // The file the law reads: stdout belongs to the harness.
        let _ = fs::write(
            std::env::var("TEHAS_PLAN_TOKEN_SAY").unwrap_or_default(),
            format!("{line}\n"),
        );
    }

    fn said(home: &Path) -> String {
        fs::read_to_string(home.join("said"))
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    fn asked(home: &Path) -> String {
        fs::read_to_string(home.join("asked")).unwrap_or_default()
    }

    /// The plan session's token arrives through the token command alone:
    /// one ask of the session's row, the answer under the container's
    /// name, and no load token left in the environment for any child.
    #[test]
    fn the_plan_session_token_arrives_through_the_token_command() {
        let d = tehas_core::testdir::TestDir::new("plan-token-road");
        law_console(
            d.path(),
            "#!/bin/sh\necho \"$*\" >>\"$TEHAS_HOME/asked\"\ncase \"$*\" in *--session*) echo ghs_law_session_token ;; *) echo ghs_other ;; esac\n",
        );
        let (rc, out, err) = ran(&mut tokens_cmd(d.path()));
        assert_eq!(rc, 0, "{out}{err}");
        assert_eq!(
            said(d.path()),
            format!("rc=ok gh=(none) cycle={LAW_SESSION}"),
            "the plan session kept a token of its own or lost the command's answer: {out}{err}"
        );
        assert_eq!(
            asked(d.path()),
            "tehasbot adapter-token --session\n",
            "the road asked the token command once, for the session's row"
        );
    }

    /// A session whose token the command will not give starts nothing:
    /// 1, and the line names the path the token was asked along and never
    /// the token.
    #[test]
    fn the_plan_refuses_when_the_token_command_gives_no_session_token() {
        let d = tehas_core::testdir::TestDir::new("plan-token-none");
        law_console(d.path(), "#!/bin/sh\nexit 1\n");
        let (rc, out, err) = ran(&mut tokens_cmd(d.path()));
        assert_eq!(rc, 0, "{out}{err}");
        assert_eq!(said(d.path()), "rc=1", "the road refused without a token");
        assert!(err.contains("no session token from the app"), "{err}");
        assert!(
            !err.contains(LAW_SESSION) && !err.contains(LAW_LOAD),
            "{err}"
        );
    }

    /// A command that answers each ask by its number, `$n`, and a home whose
    /// ready label is pinned.
    fn law_busy(name: &str, answer: &str) -> tehas_core::testdir::TestDir {
        let d = pinned_home(name);
        let head =
            "#!/bin/sh\necho \"$*\" >>\"$TEHAS_HOME/asked\"\nn=$(wc -l <\"$TEHAS_HOME/asked\")\n";
        law_console(d.path(), &format!("{head}{answer}\n"));
        d
    }

    fn waited(home: &Path) -> String {
        fs::read_to_string(home.join("waits")).unwrap_or_default()
    }

    const BUSY_LINE: &str = "echo 'tehas: the ask was not answered: upstream busy' >&2";
    const TOLD: &str = "asked for once more in 62 seconds";

    #[test]
    fn a_turn_that_hears_busy_waits_the_minute_out_and_starts_with_its_second_ask() {
        let d = busy_once("plan-busy-given");
        let (rc, out, err) = ran(&mut tokens_cmd(d.path()));
        assert_eq!(rc, 0, "{out}{err}");
        let want = format!("rc=ok gh=(none) cycle={LAW_SESSION}");
        assert_eq!(said(d.path()), want, "{out}{err}");
        assert_eq!(waited(d.path()), "[62]");
        assert_eq!(asked(d.path()).lines().count(), 2);
        assert_eq!(err.matches(TOLD).count(), 1, "one line of the wait: {err}");
        assert!(!err.contains("upstream busy"), "{err}");
    }

    #[test]
    fn a_turn_that_hears_busy_twice_ends_with_the_words_of_every_refusal() {
        let d = law_busy("plan-busy-twice", &format!("{BUSY_LINE}; exit 5"));
        let (rc, out, err) = ran(&mut tokens_cmd(d.path()));
        assert_eq!(rc, 0, "{out}{err}");
        assert_eq!(said(d.path()), "rc=1", "{out}{err}");
        assert_eq!(waited(d.path()), "[62]", "one wait");
        assert_eq!(asked(d.path()).lines().count(), 2, "one second ask");
        let words = "tehas plan: no session token from the app, not starting\ntehas: the ask was not answered: upstream busy\n";
        assert!(err.contains(words), "{err}");
        assert!(!err.contains("again in a minute"), "{err}");
    }

    /// The status decides, not the text: a command of another release that
    /// says busy and ends 1, or with a status nobody knows, waits for nothing.
    #[test]
    fn a_refusal_of_another_kind_is_not_waited_for() {
        for rc in [1, 2, 3, 4, 6, 75, 78] {
            let d = law_busy("plan-busy-other", &format!("{BUSY_LINE}; exit {rc}"));
            let (_, out, err) = ran(&mut tokens_cmd(d.path()));
            assert_eq!(said(d.path()), "rc=1", "{rc}: {out}{err}");
            assert_eq!(waited(d.path()), "", "{rc}");
            assert_eq!(asked(d.path()).lines().count(), 1, "{rc}");
            assert!(!err.contains(TOLD), "{rc}: {err}");
        }
    }

    #[test]
    fn a_dev_session_does_not_wait_and_is_told_to_ask_again() {
        let d = law_busy("dev-busy", &format!("{BUSY_LINE}; exit 5"));
        let (_, out, err) = ran(tokens_cmd(d.path()).env("TEHAS_PLAN_TOKEN_WAITS", "none"));
        assert_eq!(said(d.path()), "rc=1", "{out}{err}");
        assert_eq!(asked(d.path()).lines().count(), 1);
        assert!(err.contains("tehas dev: run it again in a minute"), "{err}");
    }

    /// The real wait, stopped as systemd stops a unit: the program ends at
    /// the signal, and what it holds with it.
    #[test]
    fn a_stop_ends_the_wait_at_once() {
        use std::io::BufRead;
        use std::os::unix::process::ExitStatusExt;
        let d = law_busy("plan-busy-stop", &format!("{BUSY_LINE}; exit 5"));
        let mut child = tokens_cmd(d.path())
            .env("TEHAS_PLAN_TOKEN_WAITS", "real")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut lines = std::io::BufReader::new(child.stderr.take().unwrap()).lines();
        assert!(
            lines.any(|l| l.is_ok_and(|l| l.contains(TOLD))),
            "it never waited"
        );
        let began = std::time::Instant::now();
        // SAFETY: a signal to the child this test started and still holds.
        assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGTERM) }, 0);
        assert_eq!(child.wait().unwrap().signal(), Some(libc::SIGTERM));
        assert!(began.elapsed() < Duration::from_secs(20));
        assert_eq!(asked(d.path()).lines().count(), 1, "no second ask");
    }

    /// When the turn of the laws below began.
    const BEGAN: i64 = 1_760_000_000;

    /// A home with the ready label pinned, as the fake site names it.
    fn pinned_home(name: &str) -> tehas_core::testdir::TestDir {
        let d = tehas_core::testdir::TestDir::new(name);
        let pins = d.join(tehas_core::label_pins::FILE);
        fs::create_dir_all(pins.parent().unwrap()).unwrap();
        let ready = tehas_core::credit::GrantLabel::Ready.name();
        let plan = tehas_core::credit::GrantLabel::Plan.name();
        let both = format!("{ready}\tLA_act:approve\n{plan}\tLA_act:plan\n");
        fs::write(pins, both).unwrap();
        fs::write(d.join(tehas_core::accounts::FILE), "alice 510\n").unwrap();
        d
    }

    /// Issue 7, taken for planning, and what `with` puts on it.
    fn planning_world(
        with: impl Fn(tehas_ports::fake::TicketSpec) -> tehas_ports::fake::TicketSpec,
    ) -> tehas_ports::fake::World {
        let planning = tehas_ports::Mark::State(tehas_ports::State::Planning);
        tehas_ports::fake::World::new()
            .with_account(
                "alice",
                tehas_ports::AccountKind::Person,
                tehas_ports::Standing::Write,
            )
            // The repository has the ready label, on another issue.
            .ticket(8, |t| t.mark(ready()))
            .ticket(7, |t| with(t.mark(planning.clone())))
    }

    /// Issue 7 with no mark on it.
    fn bare() -> tehas_ports::fake::World {
        let world = tehas_ports::fake::World::new().ticket(8, |t| t.mark(ready()));
        world.ticket(7, |t| t)
    }

    fn ready() -> tehas_ports::Mark {
        tehas_ports::Mark::Act(tehas_ports::Act::Approve)
    }

    fn waiting_at(home: &Path) -> Waiting<'_> {
        Waiting {
            issue: LAW_ISSUE,
            first: true,
            ours: false,
            marked: true,
            managed: false,
            home,
            since: BEGAN,
            held: false,
        }
    }

    /// Whether the waited turn goes in `world`, or how it ends: `back` for
    /// one taken back, `later` for one that may run later, and the words.
    fn goes(waiting: &Waiting<'_>, world: tehas_ports::fake::World) -> String {
        LAW_WORLD.with(|w| *w.borrow_mut() = Some(world));
        let lookup = fixed(&[]);
        match waiting.goes(&branch_over(&lookup, None)) {
            Ok(()) => "goes".to_string(),
            Err(NoStart::TakenBack(why)) => format!("back: {why}"),
            Err(NoStart::NotNow(why)) => format!("later: {why}"),
        }
    }

    #[test]
    fn a_waited_turn_looks_at_its_issue_again() {
        use tehas_ports::{At, CloseReason, Happened};
        let d = pinned_home("plan-waited-issue");
        let turn = waiting_at(d.path());
        let off = |at| {
            planning_world(move |t| {
                t.event(
                    Happened::Unmarked(ready()),
                    Some("alice"),
                    Some(At::new(at)),
                )
            })
        };
        let hold =
            |at| planning_world(move |t| t.note(1, "alice", At::new(at), "<!-- industry:hold -->"));
        assert_eq!(goes(&turn, planning_world(|t| t)), "goes");
        assert_eq!(goes(&turn, off(BEGAN - 9)), "goes");
        assert_eq!(goes(&turn, hold(BEGAN - 9)), "goes");
        assert_eq!(
            goes(&turn, off(BEGAN + 9)),
            format!(
                "back: {} was taken off by 'alice'",
                tehas_core::credit::GrantLabel::Ready.name()
            )
        );
        assert_eq!(
            goes(&turn, hold(BEGAN + 9)),
            "back: a comment by 'alice' came to hold the issue"
        );
        let closed = planning_world(|t| t.closed(CloseReason::Done));
        assert_eq!(goes(&turn, closed), "back: the issue was closed");
        assert_eq!(
            goes(&turn, bare()),
            "back: the planning label was taken off"
        );
        // By hand, or on a read-only host, nobody put that mark on.
        let by_hand = Waiting {
            marked: false,
            ..waiting_at(d.path())
        };
        assert_eq!(goes(&by_hand, bare()), "goes");
        // An issue that cannot be read starts nothing.
        let unread = "later: the issue could not be read";
        let gone = goes(&turn, tehas_ports::fake::World::new());
        assert!(gone.starts_with(unread), "{gone}");
        LAW_WORLD.with(|w| *w.borrow_mut() = None);
        let lookup = fixed(&[]);
        let no_site = turn.goes(&branch_over(&lookup, None));
        assert!(matches!(no_site, Err(NoStart::NotNow(_))), "{no_site:?}");
        // Nor does one whose history, or whose comments, cannot be read.
        use tehas_ports::fake::{BlueprintsOp, Op, TicketsOp};
        for op in [
            Op::Tickets(TicketsOp::Several),
            Op::Tickets(TicketsOp::History),
            Op::Blueprints(BlueprintsOp::Comments),
        ] {
            LAW_FAULT.with(|f| f.set(Some(op)));
            let got = goes(&turn, planning_world(|t| t));
            LAW_FAULT.with(|f| f.set(None));
            assert!(got.starts_with(unread), "{op:?}: {got}");
        }
    }

    #[test]
    fn a_waited_turn_looks_at_the_holds_of_the_host_again() {
        let limit = |plan| format!(r#"{{"v":1,"cycles":2,"plan":{plan},"until":null}}"#);
        let paused = r#"{"at":"2026-01-01T00:00:00Z","reason":"x"}"#.to_string();
        let kept = "later: the limit came to hold planning turns";
        let stopped = "later: the factory was paused";
        for (file, text, first, want) in [
            (State::Pause, paused.clone(), true, stopped),
            (State::Pause, paused, false, stopped),
            (State::Limit, limit(false), true, kept),
            // The limit's word on planning holds new sessions alone.
            (State::Limit, limit(false), false, "goes"),
            (State::Limit, limit(true), true, "goes"),
            (State::Limit, "?".into(), false, kept),
        ] {
            let d = pinned_home("plan-waited-host");
            let at = Home::new(d.path()).state(file);
            fs::create_dir_all(at.parent().unwrap()).unwrap();
            fs::write(&at, &text).unwrap();
            let turn = Waiting {
                first,
                ..waiting_at(d.path())
            };
            assert_eq!(goes(&turn, planning_world(|t| t)), want, "{text} {first}");
            // Held before the turn began: begun by hand past it.
            let turn = Waiting { held: true, ..turn };
            assert_eq!(goes(&turn, planning_world(|t| t)), "goes", "{text}");
        }
    }

    /// The token command gives one from its second ask on.
    fn busy_once(name: &str) -> tehas_core::testdir::TestDir {
        law_busy(
            name,
            &format!("[ $n -gt 1 ] && echo {LAW_SESSION} && exit 0\n{BUSY_LINE}; exit 5"),
        )
    }

    /// The second look comes after the wait and before the second ask, which
    /// would have been given a token.
    #[test]
    fn an_issue_taken_back_during_the_wait_is_not_asked_for_again() {
        let d = busy_once("plan-waited-order");
        let (rc, out, err) = ran(tokens_cmd(d.path()).env("TEHAS_PLAN_TOKEN_WAITS", "unmarked"));
        assert_eq!(rc, 0, "{out}{err}");
        assert_eq!(said(d.path()), "rc=6", "{out}{err}");
        assert_eq!(waited(d.path()), "[62]");
        assert_eq!(asked(d.path()).lines().count(), 1, "{err}");
        assert!(err.contains("the planning label was taken off"), "{err}");
    }

    /// What `turn_of` needs before it asks for its token: a checkout, Pi's
    /// settings and the limits of a container. Past the token it ends 64, as
    /// this host has no git identity.
    fn turn_cmd(home: &Path, case: &str) -> std::process::Command {
        let user = home.join("user");
        let agent = user.join(".pi/agent");
        fs::create_dir_all(&agent).unwrap();
        for f in ["settings.json", "models.json"] {
            fs::write(agent.join(f), "{}").unwrap();
        }
        let work = home.join("work");
        fs::create_dir_all(work.join(".git")).unwrap();
        fs::write(
            work.join(".git/config"),
            "[remote \"origin\"]\n\turl = https://github.com/acme/widget\n",
        )
        .unwrap();
        fs::create_dir_all(work.join(".git/objects")).unwrap();
        fs::create_dir_all(work.join(".git/refs")).unwrap();
        fs::write(work.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let limits = "--cgroup-parent tehas.slice a b c d e f g h i j --cpu-shares 2";
        let security = "--cap-drop ALL --cap-add CHOWN --cap-add FOWNER --security-opt no-new-privileges:true --tmpfs /tmp:rw,exec,nosuid,nodev,size=9m,mode=1777";
        tehas_core::testing::write_exe(
            home.join("tehas-cycle"),
            format!("#!/bin/sh\nprintf '%s\\0' {limits} {security}\n"),
        )
        .unwrap();
        let mut cmd = child_cmd(
            &std::env::current_exe().unwrap(),
            "the_child_runs_a_turn_through_its_wait",
            home,
        );
        cmd.env("TEHAS_PLAN_TURN_CHILD", case)
            .env("HOME", user)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("TEHAS_WORK_REPO", work)
            .env("TEHAS_WORK_DIR", home.join("in"))
            .env("TEHAS_BRANCH", "main")
            .env(tehas_core::depth::SETTING, "50")
            .env("TEHAS_ALLOWED_LABELERS", "alice")
            .env("TEHAS_BOT_LOGIN", "tehas-bot")
            // A program manages this host, so an epic's hold counts.
            .env("TEHAS_MANAGER_NAME", "acme-manager")
            .env("TEHAS_PLAN_TIMEOUT", "60");
        for name in [
            "GIT_CONFIG_GLOBAL",
            "XDG_CONFIG_HOME",
            "TEHAS_CAPS_WAIT",
            "TEHAS_COMMENT_APPROVAL",
            "TEHAS_MILLWRIGHT_LOGIN",
            "TEHAS_READ_ONLY",
        ] {
            cmd.env_remove(name);
        }
        if case.ends_with(READ_ONLY) {
            cmd.env("TEHAS_READ_ONLY", "1");
        }
        cmd
    }

    /// How the name of a case ends that is of a host that only reads.
    const READ_ONLY: &str = ", read-only";

    /// Issue 7 of a session that alice's `tehas:plan` opened ten minutes back,
    /// that label on still, and what came of `case` in the wait.
    fn plan_label_world(case: &str) -> tehas_ports::fake::World {
        use tehas_ports::{Act, At, CloseReason, Happened, Mark, MarkId, State};
        let plan = Mark::Act(Act::Plan);
        let given = |id, ago| {
            let mut e = ready_event(id, ago);
            e.what = Happened::Marked(plan.clone());
            e.mark_id = Some(MarkId::new("LA_act:plan"));
            e
        };
        let now = || Some(At::new(time::now()));
        // The repository has the label, on another issue.
        let world = planning_world(|t| t).ticket(8, |t| t.mark(ready()).mark(plan.clone()));
        world.ticket(7, |t| {
            let t = t.mark(Mark::State(State::Planning));
            let t = t.seeded(given("P7", 600));
            let off = Happened::Unmarked(plan.clone());
            match case {
                "plan label gone" => t,
                "plan label taken off" => t.event(off, Some("alice"), now()),
                "plan label off and on again" => {
                    let t = t.event(off, Some("alice"), now());
                    t.seeded(given("P7b", -2)).mark(plan.clone())
                }
                "plan label, closed" => t.mark(plan.clone()).closed(CloseReason::Done),
                "plan label, held" => {
                    let at = At::new(time::now());
                    t.mark(plan.clone())
                        .note(1, "alice", at, "<!-- industry:hold -->")
                }
                "plan label, ready taken off" => {
                    let off = Happened::Unmarked(ready());
                    t.mark(plan.clone()).event(off, Some("alice"), now())
                }
                _ => t.mark(plan.clone()),
            }
        })
    }

    /// The label event `id` of alice's ready, `ago` seconds back.
    fn ready_event(id: &str, ago: i64) -> tehas_ports::TicketEvent {
        use tehas_ports::{Account, AccountId, AccountKind, At, EventId, Login, MarkId, Realm};
        let mut by = Account::new(Realm::CodeHost, Login::new("alice"), AccountKind::Person);
        by.id = Some(AccountId::new("510"));
        let mut e = tehas_ports::TicketEvent::new(tehas_ports::Happened::Marked(ready()));
        e.by = Some(by);
        e.at = Some(At::new(time::now() - ago));
        e.event_id = Some(EventId::new(id));
        e.mark_id = Some(MarkId::new("LA_act:approve"));
        e
    }

    /// Whether the session of `case` came from the epic, by its label or for a
    /// park.
    fn of_epic(case: &str) -> bool {
        case.starts_with("epic ") || case.starts_with("for a park,")
    }

    /// Issue 7 as [`planning_world`] has it, a part of epic 5, and what came of
    /// `case` in the wait. alice's ready of ten minutes back is on the epic, and
    /// on the issue where the session did not come from the epic.
    fn epic_world(case: &str) -> tehas_ports::fake::World {
        use tehas_ports::{fake::TicketSpec, At, CloseReason, Happened, State};
        let now = || Some(At::new(time::now()));
        let off = |t: TicketSpec| t.event(Happened::Unmarked(ready()), Some("alice"), now());
        let own = planning_world(|t| t.seeded(ready_event("E7", 600)));
        let world = match case {
            // Approved with the epic alone.
            _ if of_epic(case) => planning_world(|t| t),
            "taken off" => own.ticket(7, |t| {
                off(t).mark(tehas_ports::Mark::State(State::Planning))
            }),
            _ => own.ticket(7, |t| t.mark(ready())),
        };
        let part = world.key(7);
        let before = At::new(time::now() - 300);
        world.set_now(match case {
            "epic closed before" => before,
            _ => At::new(time::now()),
        });
        world.ticket(5, |t| {
            let t = t.part(part).seeded(ready_event("E5", 600));
            match case {
                "epic taken off"
                | "own label, epic taken off"
                | "for a park, epic taken off"
                | "for a park of its own label, epic taken off" => off(t),
                "epic taken off and on again" => {
                    off(t).seeded(ready_event("E5b", -2)).mark(ready())
                }
                "epic held" => {
                    let at = At::new(time::now());
                    t.mark(ready())
                        .note(1, "alice", at, "<!-- industry:hold -->")
                }
                "epic closed" | "epic closed before" => t.mark(ready()).closed(CloseReason::Done),
                "epic closed and opened again" => {
                    t.mark(ready())
                        .event(Happened::Reopened, Some("alice"), now())
                }
                "epic opened again before" => {
                    t.mark(ready())
                        .event(Happened::Reopened, Some("alice"), Some(before))
                }
                _ => t.mark(ready()),
            }
        })
    }

    /// The records of the session that the dispatcher's turn of `case` runs.
    fn on_record(home: &Path, case: &str) {
        let park = case.starts_with("for a park");
        let (event, epic) = match (park, of_epic(case)) {
            _ if case.starts_with("plan label") => (Some("P7"), None),
            (true, _) => (None, None),
            (_, true) => (Some("E5"), Some(5)),
            _ => (Some("E7"), None),
        };
        let now = time::now();
        let session = serde_json::json!({"api": 1, "verb": "plan-show", "ok": true, "planning": {
            "issue": 7, "turns": 0, "running": case != "session ended", "started_at": now,
            "opened_at": now, "label": "", "auto": park, "event_id": event, "epic_issue": epic,
            "answers": []}});
        let approval = serde_json::json!({"api": 1, "verb": "approval-current", "ok": true,
            "current": {"how": "refresh"}, "rests_on": {"how": "approved", "by": "alice",
            "at": now - 600, "proof": approval::PROOF_EVENT,
            "event_id": if of_epic(case) { "E5" } else { "E7" }}});
        let rc = if case == "record unread" { 78 } else { 0 };
        let file = home.join("answers");
        fs::write(
            &file,
            format!("plan-show 7|{rc}|{session}\napproval-current 7|0|{approval}\n"),
        )
        .unwrap();
        fs::create_dir_all(home.join("libexec")).unwrap();
        tehas_core::testing::write_exe(store::program(home), "#!/bin/sh\nexit 1\n").unwrap();
        store::testing::plant(home, &file);
    }

    #[test]
    fn the_child_runs_a_turn_through_its_wait() {
        // Only the law below runs it with a case; alone it is nothing.
        let Ok(case) = std::env::var("TEHAS_PLAN_TURN_CHILD") else {
            return;
        };
        let case = case.trim_end_matches(READ_ONLY).to_string();
        let home = std::path::PathBuf::from(env::var("TEHAS_HOME").unwrap());
        let flag = Home::new(&home).state(State::Pause);
        fs::create_dir_all(flag.parent().unwrap()).unwrap();
        let paused = || fs::write(&flag, r#"{"at":"2026-01-01T00:00:00Z","reason":"x"}"#).unwrap();
        let world = |w| LAW_WORLD.with(|at| *at.borrow_mut() = Some(w));
        world(epic_world(if of_epic(&case) {
            "epic as it was"
        } else {
            ""
        }));
        on_record(&home, &case);
        if case == "paused before" {
            paused();
        }
        // The dispatcher's unit hands its turn the lock.
        let lock = Home::new(&home).plan_file(7, ".lock");
        let _unit = (!case.starts_with("by hand"))
            .then(|| tehas_core::lock::try_lock(&lock).unwrap().unwrap());
        let words = Words {
            issue: LAW_ISSUE.to_string(),
            brief: "brief.md".to_string(),
            ..Words::default()
        };
        let lookup = fixed(&[]);
        let mut waits = Vec::new();
        let got = turn_of(
            home.to_str().unwrap(),
            &words,
            &branch_over(&lookup, None),
            &mut |long| {
                waits.push(long.as_secs());
                match case.as_str() {
                    "unmarked" | "by hand, unmarked" => world(bare()),
                    "paused" => paused(),
                    "unread" => world(tehas_ports::fake::World::new()),
                    // Its number still stands on the session's record.
                    "epic unread" => world(planning_world(|t| t)),
                    case if case.starts_with("plan label") => world(plan_label_world(case)),
                    case => world(epic_world(case)),
                }
            },
        );
        let token = env::var(sandbox::CYCLE_TOKEN).is_ok();
        fs::write(
            env::var("TEHAS_PLAN_TOKEN_SAY").unwrap(),
            format!("{got:?} token={token} waits={waits:?}\n"),
        )
        .unwrap();
    }

    /// The turn itself, from its settings to its token: it waits, and what
    /// came during the wait ends it before it asks again.
    #[test]
    fn a_turn_waits_for_its_token_and_looks_again_before_it_asks_again() {
        let goes = "Err(64) token=true waits=[62]";
        let back = "Err(6) token=false waits=[62]";
        let later = "Err(75) token=false waits=[62]";
        for (case, want, asks) in [
            ("nothing", goes, 2),
            ("unmarked", back, 1),
            ("taken off", back, 1),
            ("paused", later, 1),
            ("unread", later, 1),
            // Held before the turn began, or marked by nobody.
            ("paused before", goes, 2),
            ("by hand, unmarked", goes, 2),
            ("session ended", back, 1),
            ("record unread", later, 1),
            // The approval came from the epic.
            ("epic as it was", goes, 2),
            ("epic taken off", back, 1),
            ("epic taken off and on again", goes, 2),
            ("epic held", back, 1),
            ("epic closed", back, 1),
            ("epic closed and opened again", back, 1),
            // Neither is news to the dispatcher that began the turn.
            ("epic closed before", goes, 2),
            ("epic opened again before", goes, 2),
            ("epic unread", later, 1),
            ("for a park, epic taken off", back, 1),
            // A person's own label on the issue is past its epic.
            ("own label, epic taken off", goes, 2),
            ("for a park of its own label, epic taken off", goes, 2),
        ] {
            waits_and(case, want, asks);
        }
    }

    /// The turn of `case` ends as `want` after `asks` asks for a token.
    #[track_caller]
    fn waits_and(case: &str, want: &str, asks: usize) {
        let d = busy_once("plan-turn-wait");
        let (rc, out, err) = ran(&mut turn_cmd(d.path(), case));
        assert_eq!(rc, 0, "{case}: {out}{err}");
        assert_eq!(said(d.path()), want, "{case}: {out}{err}");
        assert_eq!(asked(d.path()).lines().count(), asks, "{case}: {err}");
    }

    /// A host that only reads never takes the label off that opened a session,
    /// so its turn counts from that label while it is on. What a person took
    /// back ends or holds the turn there too, and on any other host a label
    /// that nobody took up is a doubt.
    #[test]
    fn a_turn_on_a_host_that_only_reads_counts_from_the_label_it_leaves_on() {
        let goes = "Err(64) token=true waits=[62]";
        let back = "Err(6) token=false waits=[62]";
        let later = "Err(75) token=false waits=[62]";
        for (case, want, asks) in [
            ("plan label, read-only", goes, 2),
            ("plan label", later, 1),
            ("plan label gone, read-only", later, 1),
            ("plan label taken off, read-only", later, 1),
            ("plan label off and on again, read-only", later, 1),
            ("plan label, closed, read-only", back, 1),
            ("plan label, held, read-only", back, 1),
            ("plan label, ready taken off, read-only", back, 1),
            ("epic taken off, read-only", back, 1),
        ] {
            waits_and(case, want, asks);
        }
    }

    /// On an installed host `bin/tehas` sets the console without exporting
    /// it, so neither name reaches the program: the road finds the console
    /// beside itself, as dev finds itself, and never stops at 78 for a
    /// name unset. The ask then runs this test binary as the console,
    /// which refuses: the stop is the ask's 1, not the 78.
    #[test]
    fn the_plan_finds_the_console_beside_itself_with_neither_name_set() {
        let d = tehas_core::testdir::TestDir::new("plan-console-self");
        let beside = d.join("bin/console");
        fs::create_dir_all(beside.parent().unwrap()).expect("the bin folder stands");
        tehas_core::testing::copy_exe(std::env::current_exe().unwrap(), &beside)
            .expect("a console stands beside the program");
        let (rc, out, err) = ran(tokens_cmd_from(&beside, d.path())
            .env_remove("TEHAS_CONSOLE")
            .env_remove("TEHAS_CONSOLE_CMD"));
        assert_eq!(rc, 0, "{out}{err}");
        assert_eq!(
            said(d.path()),
            "rc=1",
            "the console was found beside the program, only the ask refused: {out}{err}"
        );
    }
    // The laws of the writes: the notices and the filing follow the branch
    // the settle gives, over the ports' fakes, as the start's laws hold its
    // read. A law hands its branch its own lookups, planted home and settle,
    // and the counters below: nothing of the outside world is reached.

    thread_local! {
        /// How often the settle was asked.
        static SETTLES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
        /// The world the law's fake site answers from.
        static LAW_WORLD: std::cell::RefCell<Option<tehas_ports::fake::World>> =
            const { std::cell::RefCell::new(None) };
        /// The read the law's fake site does not answer.
        static LAW_FAULT: std::cell::Cell<Option<tehas_ports::fake::Op>> =
            const { std::cell::Cell::new(None) };
    }

    fn reset_law_counters() {
        SETTLES.with(|n| n.set(0));
        LAW_WORLD.with(|w| *w.borrow_mut() = None);
    }

    /// A settle that counts the ask and answers with the law's fake site
    /// over its world, or with the direct answer where the law planted none.
    fn law_settle(
        _lookup: &dyn Fn(&str) -> Option<String>,
        _home: Option<&std::path::Path>,
        _pin: Result<Option<tehas_ports::ProjectId>, String>,
    ) -> Result<Option<Box<dyn tehas_ports::Site>>, String> {
        SETTLES.with(|n| n.set(n.get() + 1));
        let world = LAW_WORLD.with(|w| w.borrow().clone());
        Ok(world.map(|world| {
            let site = tehas_ports::fake::FakeSite::new(&world);
            match LAW_FAULT.with(std::cell::Cell::get) {
                None => Box::new(site) as Box<dyn tehas_ports::Site>,
                Some(op) => Box::new(
                    tehas_ports::fake::Faulty::new(site)
                        .on(op, tehas_ports::fake::Fault::Unreachable),
                ),
            }
        }))
    }

    /// A lookup over fixed pairs, as the host's units leave them.
    fn fixed(pairs: &[(String, String)]) -> impl Fn(&str) -> Option<String> {
        let owned = pairs.to_vec();
        move |name| {
            owned
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        }
    }

    fn pair(name: &str, value: &str) -> (String, String) {
        (name.to_string(), value.to_string())
    }

    /// A home as a release install leaves it, with the adapter host's
    /// program put beside the console, as the start's laws plant it.
    fn adapter_home(name: &str) -> std::path::PathBuf {
        let home = temp_home(name);
        std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
        std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
        home
    }

    /// A temporary home of its own for one law.
    fn temp_home(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("plan-writes-{}-{name}", std::process::id()))
    }

    /// The drop in `bootstrap.sh plugins` leaves for the dispatcher's
    /// unit, planted under a person's home.
    fn plant_drop_in(person: &std::path::Path, text: &str) {
        let path = person
            .join(".config/systemd/user/tehas-dispatch.service.d")
            .join("tehas-adapter.conf");
        std::fs::create_dir_all(path.parent().expect("the directory has a parent"))
            .expect("the directory is made");
        std::fs::write(&path, text).expect("the drop in is written");
    }

    fn branch_over<'a>(
        lookup: &'a dyn Fn(&str) -> Option<String>,
        home: Option<std::path::PathBuf>,
    ) -> Branch<'a> {
        Branch {
            lookup,
            home,
            pin: Ok(None),
            settle: law_settle,
        }
    }

    /// The issue the notices and the filing are made on.
    const LAW_ISSUE: &str = "7";
    const LAW_PLAN_SESSION: &str = "3f2a9c1e-0000-4000-8000-000000000001";
    const LAW_TITLE: &str = "Count the parts of a widget";

    /// A <keep> with a drafted plan kept as its question showed it.
    fn keep_with_draft(name: &str) -> tehas_core::testdir::TestDir {
        let dir = tehas_core::testdir::TestDir::new(name);
        let spec = format!(
            "## Spec\n\nCount them.\n\n<!-- pi-rukas:provenance v1 plan-session={LAW_PLAN_SESSION} -->\n"
        );
        let draft = serde_json::json!({"title": LAW_TITLE, "spec": "Count them.",
                                       "shown": {"title": LAW_TITLE, "body": spec}});
        fs::write(dir.join("draft.json"), draft.to_string()).unwrap();
        dir
    }

    fn law_words(keep: &Path, out: &Path) -> Words {
        Words {
            issue: LAW_ISSUE.to_string(),
            out: out.display().to_string(),
            keep: keep.display().to_string(),
            session: LAW_PLAN_SESSION.to_string(),
            ..Words::default()
        }
    }

    /// Law 1: on the operator's road each of the four notice bodies lands
    /// on the issue's key as a note, its text alone.
    #[test]
    fn the_image_notices_are_notes_of_the_operators_site() {
        use tehas_ports::{Actor, Caller, Scope, Site, TicketKey};
        // The GitHub site wires both faces of one issue, so its same-item
        // tickets answer their notes: the world stands as that site does.
        let world = tehas_ports::fake::World::new()
            .same_item_notes()
            .ticket(7, |t| t.title("Widgets"));
        reset_law_counters();
        LAW_WORLD.with(|w| *w.borrow_mut() = Some(world.clone()));
        let branch = branch_over(&|_| None, None);
        let bodies = [
            no_session("the images could not be fetched"),
            "Tehas gave the planning session 2 images, and the sandbox image reads them."
                .to_string(),
            left_out("a reply linked a file that is gone"),
            no_turn("the reply's image could not be fetched"),
        ];
        for body in &bodies {
            comment_on(&branch, LAW_ISSUE, body);
        }
        let site = tehas_ports::fake::FakeSite::new(&world);
        let mut read = site
            .tickets(&Actor::Ours(Scope::Full), Caller::new("law"))
            .expect("the world answers the ticket reads");
        let took = read
            .notes(
                &TicketKey::Number(std::num::NonZeroU64::new(7).unwrap()),
                tehas_ports::Window::Last(std::num::NonZeroU32::new(5).unwrap()),
            )
            .expect("the notes are read back");
        for body in &bodies {
            assert!(
                took.items.iter().any(|c| &c.body == body),
                "the notice landed as a note: {body}"
            );
        }
        assert_eq!(took.items.len(), bodies.len(), "four notes, nothing else");
        assert!(
            took.items.iter().all(|c| c.markers.is_empty()),
            "the notes carry no markers"
        );
        assert_eq!(SETTLES.with(std::cell::Cell::get), bodies.len());
    }

    /// Law 2: the filing opens the plan on the operator's site, the
    /// factory's own, and the look of a retry asks that same site: the
    /// filed plan is found there and opened once, through the site alone.
    #[test]
    fn the_filing_opens_on_the_operators_site() {
        use tehas_ports::{AccountKind, Actor, Caller, Depth, Scope, Site, Within};
        let world = tehas_ports::fake::World::new().ticket(7, |t| t.title("Widgets"));
        reset_law_counters();
        LAW_WORLD.with(|w| *w.borrow_mut() = Some(world.clone()));
        let dir = keep_with_draft("plan-writes-file");
        let out = dir.join("out.json");
        let w = law_words(dir.path(), &out);
        let branch = branch_over(&|_| None, None);
        assert_eq!(file_plan_on(&w, &branch), 0, "the operator's site files");
        let site = tehas_ports::fake::FakeSite::new(&world);
        let mut b = site
            .blueprints(&Actor::Ours(Scope::Full), Caller::new("law"))
            .expect("the world answers the blueprints reads");
        let first = std::num::NonZeroU32::new(20).unwrap();
        let hits = b
            .search(LAW_TITLE, Within::Titles, None, first)
            .expect("the search answers");
        assert_eq!(hits.items.len(), 1, "the plan is filed once");
        let nos: Vec<_> = hits.items.iter().map(|h| h.no).collect();
        let filed: Vec<_> = b
            .several(&nos, Depth::Cut { notes: 0 })
            .into_iter()
            .map(|(_, g)| g.expect("the hit reads"))
            .collect();
        assert_eq!(filed[0].title, LAW_TITLE);
        assert_eq!(
            filed[0].author.as_ref().map(|a| a.kind),
            Some(AccountKind::Ours),
            "the filed issue is the factory's"
        );
        // The retry of a try that may have filed looks on the same site:
        // it finds the plan there and opens nothing more.
        fs::write(dir.join("filing"), format!("{LAW_PLAN_SESSION}\n")).unwrap();
        assert_eq!(file_plan_on(&w, &branch), 0, "the look finds the filing");
        assert!(
            !dir.join("filing").exists(),
            "the record goes with the find"
        );
        let hits = b
            .search(LAW_TITLE, Within::Titles, None, first)
            .expect("the search answers again");
        assert_eq!(hits.items.len(), 1, "the look and the open asked one site");
    }

    /// Law 2b: a filing whose answer the site lost. The record kept the wish
    /// beside the session, and the next turn settles it before anything else
    /// runs and opens nothing itself: the filed plan is found by its title,
    /// the document names the filing and says the original closes with the
    /// kept wish, and the record goes with the find. A record of the session
    /// alone, as the older hosts wrote it, is no wish: the same settle says
    /// no close.
    #[test]
    fn a_kept_filing_settles_as_filed_with_the_kept_wish() {
        use tehas_ports::{Actor, Caller, Scope, Site, Within};
        for (record, closes) in [
            (format!("{LAW_PLAN_SESSION}\nclose\n"), true),
            (format!("{LAW_PLAN_SESSION}\n"), false),
        ] {
            let spec = format!(
                "## Spec\n\nCount them.\n\n<!-- pi-rukas:provenance v1 plan-session={LAW_PLAN_SESSION} -->\n"
            );
            let world = tehas_ports::fake::World::new()
                .ticket(7, |t| t.title("Widgets"))
                .blueprint(9, |b| b.title(LAW_TITLE).body(&spec));
            reset_law_counters();
            LAW_WORLD.with(|w| *w.borrow_mut() = Some(world.clone()));
            let dir = keep_with_draft("plan-writes-settle");
            let out = dir.join("out.json");
            let w = law_words(dir.path(), &out);
            fs::write(dir.join("filing"), &record).unwrap();
            let branch = branch_over(&|_| None, None);
            assert_eq!(
                file_settle_on(&w, &branch),
                0,
                "the settle ends filed: {record}"
            );
            let said: serde_json::Value =
                serde_json::from_str(&fs::read_to_string(&out).expect("the document is written"))
                    .expect("the document is JSON");
            assert!(
                said["filed"].is_array(),
                "{record}: the found plan is named: {said}"
            );
            assert_eq!(
                said.get("close") == Some(&serde_json::json!(true)),
                closes,
                "{record}: {said}"
            );
            assert!(
                !dir.join("filing").exists(),
                "the record goes with the find"
            );
            let site = tehas_ports::fake::FakeSite::new(&world);
            let mut b = site
                .blueprints(&Actor::Ours(Scope::Full), Caller::new("law"))
                .expect("the world answers the blueprints reads");
            let first = std::num::NonZeroU32::new(20).unwrap();
            let hits = b
                .search(LAW_TITLE, Within::Titles, None, first)
                .expect("the search answers");
            assert_eq!(hits.items.len(), 1, "the settle opens nothing new");
        }
    }

    /// Law 2c: the same settle over a site that holds no filed plan says so
    /// on the document and offers the answers again, the plain filing and
    /// the one that closes, with no close of its own: nothing was filed.
    /// The record goes with the look.
    #[test]
    fn a_filing_found_nowhere_offers_the_answers_again() {
        let world = tehas_ports::fake::World::new().ticket(7, |t| t.title("Widgets"));
        reset_law_counters();
        LAW_WORLD.with(|w| *w.borrow_mut() = Some(world.clone()));
        let dir = keep_with_draft("plan-writes-reoffer");
        let out = dir.join("out.json");
        let w = law_words(dir.path(), &out);
        fs::write(dir.join("filing"), format!("{LAW_PLAN_SESSION}\nclose\n")).unwrap();
        let branch = branch_over(&|_| None, None);
        assert_eq!(
            file_settle_on(&w, &branch),
            0,
            "the answers are offered again"
        );
        assert!(
            !dir.join("filing").exists(),
            "the record goes with the look"
        );
        let said: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&out).expect("the document is written"))
                .expect("the document is JSON");
        assert!(said.get("close").is_none(), "nothing was filed: {said}");
        assert!(said.get("filed").is_none(), "nothing stands filed: {said}");
        let text = said["text"].as_str().unwrap_or_default();
        assert!(
            text.contains("stands unfiled"),
            "the settle says so: {text}"
        );
        let labels: Vec<&str> = said["question"]["options"]
            .as_array()
            .expect("the offer carries its answers")
            .iter()
            .map(|o| o["label"].as_str().unwrap_or_default())
            .collect();
        assert_eq!(
            labels,
            [
                "Update this issue",
                "File as a new issue",
                tehas_core::plan::FILE_AND_CLOSE,
            ],
            "the plain filing and the one that closes stand offered"
        );
        use tehas_ports::{Actor, Caller, Scope, Site, Within};
        let site = tehas_ports::fake::FakeSite::new(&world);
        let mut b = site
            .blueprints(&Actor::Ours(Scope::Full), Caller::new("law"))
            .expect("the world answers the blueprints reads");
        let first = std::num::NonZeroU32::new(20).unwrap();
        let hits = b
            .search(LAW_TITLE, Within::Titles, None, first)
            .expect("the search answers");
        assert!(hits.items.is_empty(), "the settle files nothing itself");
    }

    /// Law 3, told over the refusal: an answer that gives no site files
    /// nothing. The filing stops with 78 in the poll's frame, writes no
    /// document, and asks for no process; the settle was asked once.
    #[test]
    fn with_no_site_the_filing_refuses_and_files_nothing() {
        reset_law_counters();
        env::set_var("TEHAS_REPO", "acme/widget");
        let branch = branch_over(&|_| None, None);
        let dir = keep_with_draft("plan-writes-nosite");
        let out = dir.join("out.json");
        let w = law_words(dir.path(), &out);
        assert_eq!(
            file_plan_on(&w, &branch),
            78,
            "a filing with no site did not stop at 78"
        );
        assert!(!out.exists(), "a refused filing writes no document");
        assert_eq!(
            SETTLES.with(std::cell::Cell::get),
            1,
            "the settle was asked once"
        );
    }

    /// Law 4: the plan refuses where the start refuses, by the start's own
    /// rule and in its words, and stops the same way where the start gives
    /// no site: a filing that no site answers stops at 78 and files nothing.
    #[test]
    fn a_refused_settle_stops_the_filing_at_78_and_says_its_notice() {
        let home = adapter_home("planrefuse");
        let person = temp_home("person-planrefuse");
        plant_drop_in(&person, "[Service]\nEnvironment=TEHAS_ADAPTER_SOCK_DIR=\n");
        let pairs = vec![
            pair(tehas_core::features::TEST_VAR, "adapter"),
            pair("HOME", person.to_str().expect("the path is plain text")),
        ];
        let lookup = fixed(&pairs);
        reset_law_counters();
        env::set_var("TEHAS_REPO", "acme/widget");
        let branch = Branch {
            lookup: &lookup,
            home: Some(home.clone()),
            pin: Ok(None),
            settle: tehas_ops::operator::operator_site_in,
        };
        let dir = keep_with_draft("plan-writes-refused");
        let out = dir.join("out.json");
        let w = law_words(dir.path(), &out);
        assert_eq!(
            file_plan_on(&w, &branch),
            78,
            "a drop in that names a blank directory stops the filing with 78"
        );
        // The same words the start's law sees: both take them from the
        // settle the plan shares with the start.
        let Err(said) = tehas_ops::operator::operator_site_in(&lookup, Some(&home), Ok(None))
        else {
            panic!("a blank drop in is refused by name");
        };
        assert!(
            said.contains("names a blank TEHAS_ADAPTER_SOCK_DIR"),
            "the refusal is the drop in's own line: {said}"
        );
        assert!(
            !dir.join("out.json").exists(),
            "a refusal files nothing and writes no document"
        );
        // A notice that meets the refusal says its line and the turn goes
        // on: the call returns and stops nothing.
        comment_on(&branch, LAW_ISSUE, &no_turn("gone"));
        // Neither the environment nor a drop in names a directory: no site
        // stands, and the filing answers as law 3 tells, at 78 and with no
        // document. A notice that meets the same answer says its line and
        // the turn goes on.
        let bare = temp_home("person-planbare");
        let pairs = vec![
            pair(tehas_core::features::TEST_VAR, "adapter"),
            pair("HOME", bare.to_str().expect("the path is plain text")),
        ];
        let lookup = fixed(&pairs);
        reset_law_counters();
        let branch = Branch {
            lookup: &lookup,
            home: Some(home.clone()),
            pin: Ok(None),
            settle: tehas_ops::operator::operator_site_in,
        };
        comment_on(&branch, LAW_ISSUE, "Tehas left out of your reply: gone");
        let dir = keep_with_draft("plan-writes-nodir");
        let out = dir.join("out.json");
        let w = law_words(dir.path(), &out);
        assert_eq!(
            file_plan_on(&w, &branch),
            78,
            "with no directory named the filing stops with 78, as the refusal does"
        );
        assert!(!out.exists(), "no site files nothing");
        let _ = std::fs::remove_dir_all(&home);
        let _ = std::fs::remove_dir_all(&person);
        let _ = std::fs::remove_dir_all(&bare);
    }

    /// Law 5: a run that posts no notice and files nothing asks for no
    /// write handle: the settle never runs.
    #[test]
    fn an_ordinary_turn_asks_for_no_write_handle() {
        reset_law_counters();
        let branch = branch_over(&|_| None, None);
        let w = Words {
            issue: LAW_ISSUE.to_string(),
            session: LAW_PLAN_SESSION.to_string(),
            ..Words::default()
        };
        // A reply turn with no reply: nothing is fetched, nothing is
        // posted, and the filing is not asked of it.
        assert_eq!(
            reply_images(&w, "/no/such/images", &branch),
            Ok(String::new())
        );
        // A reply whose turn carries an id but no fetched images: the same.
        let w = Words {
            comment: "12".to_string(),
            ..w
        };
        assert_eq!(
            reply_images(&w, "/no/such/images", &branch),
            Ok(String::new())
        );
        assert_eq!(
            SETTLES.with(std::cell::Cell::get),
            0,
            "a run that writes nothing settles no site"
        );
    }

    /// Law 6: the update a person chose reads the issue whole. A body of
    /// some five thousand characters whose `pi-spec v1` block sits past the
    /// first two hundred is kept whole: the block's JSON line and the
    /// person's last line both stand in the document written out, where a
    /// cut read of two hundred characters loses both.
    #[test]
    fn an_update_keeps_the_whole_person_body_and_its_spec_block() {
        let filler = "The widget has many parts, and each is counted once.\n".repeat(45);
        let tail = "The person's last line asks to count every part of the widget twice.";
        let body = format!(
            "{filler}\n```pi-spec v1\n---\n{{\"intent\":\"count the parts\"}}\n```\n\n{filler}\n{tail}"
        );
        let world = tehas_ports::fake::World::new().ticket(7, |t| t.title(LAW_TITLE).text(&body));
        reset_law_counters();
        LAW_WORLD.with(|w| *w.borrow_mut() = Some(world));
        let dir = tehas_core::testdir::TestDir::new("plan-writes-whole");
        let spec = "## Outcome\n\nThe p95 is under 100 ms.";
        let draft = serde_json::json!({"title": "feat: faster search", "spec": spec,
            "shown": {"title": "feat: faster search",
                      "body": format!("{spec}\n\n<!-- pi-rukas:provenance v1 plan-session={LAW_PLAN_SESSION} -->")}});
        fs::write(dir.join("draft.json"), draft.to_string()).unwrap();
        let out = dir.join("out.json");
        let words = law_words(dir.path(), &out);
        let branch = branch_over(&|_| None, None);
        assert_eq!(
            update_issue(&words, &branch),
            0,
            "the update writes its document"
        );
        let said: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&out).expect("the document is written"))
                .expect("the document is JSON");
        let kept = said["update"]["body"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert!(
            kept.contains("```pi-spec v1"),
            "the person's block is kept: {kept}"
        );
        assert!(
            kept.contains(r#"{"intent":"count the parts"}"#),
            "the block's JSON line is kept: {kept}"
        );
        let text = said["text"].as_str().unwrap_or_default().to_string();
        assert!(
            text.contains("count every part of the widget twice"),
            "the person's text past the first two hundred characters is kept: {text}"
        );
    }
}
