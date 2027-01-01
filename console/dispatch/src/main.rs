//! tehas-dispatch: the dispatcher in Rust.
//!
//! Usage:
//!   tehas-dispatch poll [--dry-run|--once]
//!                                       one poll, as tehasbot dispatch runs it:
//!                                       it acts. 78 before it when models.json
//!                                       names a bad or unset key. --once is
//!                                       that same single pass under the name
//!                                       a release's control run asks it by:
//!                                       the pass runs once and the command
//!                                       exits on its answer
//!   tehas-dispatch refresh              one run of tehas refresh: it reads
//!                                       the pull request and its issue
//!                                       through the site this wiring holds
//!                                       and writes the refresh requests
//!   tehas-dispatch -h|--help            print this text
//!
//! Reads the instance's settings from the environment, as lib/config.sh
//! leaves them (tehasbot loads them), $TEHAS_HOME, and gh, systemctl, curl,
//! docker and $TEHAS_HOME/libexec/store from the PATH and the home.
//!
//! The poll's ports come from the operator's adapter only where the adapter
//! host is installed and the host's own units give the poll its socket
//! directory: the adapter is on and $TEHAS_HOME's libexec directory holds
//! `tehas-adapter`, where install.sh puts it. The units give it where the
//! plugin part is installed (`bootstrap.sh plugins <user>` writes the drop
//! in). The ports come over the dispatcher's own caller socket
//! (console/adapter-api, 10.5): the realm question is
//! asked on the bare connection before the poll runs, and a host that is
//! down, silent or unreadable stops the command there. A poll whose
//! preflight kept no site opens no handle, and its steps stop with the
//! words they already have for it. The mark word map stays
//! host side on both paths: the host builds it at the site open and the
//! poll's answers flow over the seam unchanged (#3325).
//!
//! Exit: poll ends as tehasbot dispatch does, and so does poll --once: the
//! named pass shares the plain pass's statuses and its stop words, one for
//! one; 64 an argument it does not know, a second word with --once included;
//! 78 a setting tehas_load always leaves set is not set, state/account-ids
//! keeps a bot only under its bare name (run console ids record), or the
//! adapter host is installed, its socket directory is given, and it is
//! empty, not readable as text, or cannot be reached.
//! refresh has its own text and statuses: tehas refresh --help.

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};
use tehas_dispatch::Settings;

fn usage() -> String {
    include_str!("main.rs")
        .lines()
        .skip(2)
        .take_while(|l| l.starts_with("//!"))
        .map(|l| l.trim_start_matches("//!").strip_prefix(' ').unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

fn set_in(env: &Value, k: &str) -> bool {
    env.get(k)
        .and_then(Value::as_str)
        .is_some_and(|v| !v.is_empty())
}

/// What an invocation asks for: a form the command knows, or the misuse it
/// exits on. A pure function of the arguments, so the laws below hold the
/// table without a poll ever running. Every poll form runs the pass once and
/// exits on its answer: the command holds no loop, and `--once` is that one
/// pass under the name a release's control run asks it by.
#[derive(Debug, PartialEq)]
enum Ask {
    Help,
    Poll { dry: bool },
    Refresh,
    Misuse,
}

fn ask(a: &[&str]) -> Ask {
    match a {
        ["-h" | "--help"] => Ask::Help,
        ["poll"] => Ask::Poll { dry: false },
        ["poll", "--dry-run"] => Ask::Poll { dry: true },
        ["poll", "--once"] => Ask::Poll { dry: false },
        ["refresh", ..] => Ask::Refresh,
        _ => Ask::Misuse,
    }
}

fn main() {
    if let Some(rc) = tehas_core::plugin::apart::asked() {
        std::process::exit(rc.into());
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let asked = ask(&a);
    // A test build's clock is read before any settings, lock or write: a
    // value that is no Unix time stops a poll or a refresh with 78 (rule 2).
    // Help and misuse read no clock and keep their own exits.
    let settle = || {
        if let Err(why) = tehas_dispatch::clock::settle() {
            eprintln!("tehas-dispatch: {why}");
            std::process::exit(78);
        }
    };
    if let Ask::Poll { .. } = asked {
        settle();
    }
    let dry = match asked {
        Ask::Help => {
            tehas_core::outln!("{}", usage());
            return;
        }
        Ask::Poll { dry } => dry,
        Ask::Refresh => {
            // The command reads its own words first: `--help` and a refusal
            // need no settings and no site. A pull request named by --pr is
            // read through the site this wiring holds, so the preflight the
            // poll runs runs here too, and the kept site goes to the command
            // beside its arguments. A host that keeps none stops it with 78
            // and its own line.
            let rest: Vec<&str> = a[1..].to_vec();
            let site = if tehas_dispatch::refresh::asked_pr(&rest).is_some() {
                settle();
                let home = std::env::var("TEHAS_HOME").unwrap_or_default();
                if let Err(why) = preflight(&tehas_core::features::env_lookup, Path::new(&home)) {
                    eprintln!("tehas-dispatch: refresh could not reach the adapter: {why}");
                    std::process::exit(78);
                }
                poll_site().ok()
            } else {
                None
            };
            std::process::exit(tehas_dispatch::refresh::main(&rest, site));
        }
        Ask::Misuse => {
            eprintln!(
                "tehas-dispatch: unknown invocation: {}\n\n{}",
                args.join(" "),
                usage()
            );
            std::process::exit(64);
        }
    };
    // Read with `vars_os` and skip what is no text: the map is json, and a
    // setting the poll needs that is set to bytes that are no text then
    // reads as unset, so the stop above names it (rule 2). No read of the
    // environment panics on a byte that is no text.
    let env: Map<String, Value> = std::env::vars_os()
        .filter_map(|(k, v)| {
            let (Ok(k), Ok(v)) = (k.into_string(), v.into_string()) else {
                return None;
            };
            Some((k, json!(v)))
        })
        .collect();
    let home = env
        .get("TEHAS_HOME")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    // The settings an instance has to set itself, and the three a load always
    // leaves set that a poll cannot act by without: a run with neither has no
    // settings to decide by, and stops before any call (rule 2). tehas_core
    // names both lists, so the poll holds no copy of either.
    let set = |k: &str| {
        env.get(k)
            .and_then(Value::as_str)
            .is_some_and(|v| !v.is_empty())
    };
    let missing: Vec<&str> = tehas_core::settings::INSTANCE_SETTINGS
        .into_iter()
        .chain(tehas_core::settings::DISPATCHER_ALSO)
        .filter(|k| !set(k))
        .collect();
    if !missing.is_empty() {
        eprintln!(
            "tehas-dispatch: {} not set: load the instance's settings first (lib/config.sh, tehas_load)",
            missing.join(", ")
        );
        std::process::exit(78);
    }
    if let Err(why) = tehas_core::models::host_keys_ok() {
        eprintln!("tehas: {why}");
        std::process::exit(78);
    }
    let mut env = Value::Object(env);
    if let Some(why) = Settings::refused(&env) {
        eprintln!("tehas-dispatch: {why}");
        std::process::exit(78);
    }
    // A bot kept only under its bare name may be another account of that
    // name: no id is guessed, and the poll does not run until it is settled.
    if let Some(line) = tehas_core::accounts::unsettled(Path::new(&home)) {
        eprintln!("{line}");
        std::process::exit(78);
    }
    // tehas_branch: the setting, or the checkout's origin/HEAD. tehas_core
    // holds the rule, with the bound on the git read and the line lib/config.sh
    // and tehas work give.
    if !set_in(&env, "TEHAS_BRANCH") {
        match tehas_core::settings::branch() {
            Ok(b) => env["TEHAS_BRANCH"] = json!(b),
            Err(line) => {
                eprintln!("{line}");
                std::process::exit(78);
            }
        }
    }
    let settings = Settings::parse(&env);
    // The operator's site is settled here, before the poll runs and before
    // its wiring resolves the assignee: with the adapter host installed, the
    // operator's realm question is asked on the bare
    // connection now, so a host that is down, silent or unreadable stops the poll
    // before its lock and before any write, with no
    // request of its own sent and no write handle asked anywhere.
    if let Err(why) = preflight(&tehas_core::features::env_lookup, Path::new(&home)) {
        eprintln!("tehas-dispatch: the adapter is not reachable: {why}");
        std::process::exit(78);
    }
    // The poll has no gh side: with no site kept no port answers the
    // ticket reads, so the poll stops here, as the console stops where no
    // site serves the port, naming the cure. It takes no lock and runs
    // nothing on this road.
    if let Some(line) = poll_refusal(OPERATOR.lock().unwrap().is_some()) {
        // An install without this release's store or records speaks first:
        // those refusals belong to every road, not only the served one.
        if let Some(why) = tehas_dispatch::poll::guard_words(Path::new(&home)) {
            eprintln!("tehas-dispatch: {why}");
            std::process::exit(78);
        }
        eprintln!("tehas-dispatch: {line}");
        std::process::exit(78);
    }
    std::process::exit(tehas_dispatch::poll::run_poll(
        &PathBuf::from(&home),
        &settings,
        dry,
        tehas_dispatch::events::wiring(),
        tehas_dispatch::apply::Wiring {
            handles,
            board,
            identity,
            mark_of,
            mark_name,
            marker_text,
            named_link: named_link(),
            assignee: assignee(),
            let_go: std::sync::Arc::new(let_go),
        },
    ));
}

/// Why the poll stops when the preflight kept no site: with no site standing
/// no port answers the ticket reads and the poll could decide from no queue.
/// The line says what failed and what a person does next, in the words the
/// console says it where no site serves a port.
fn poll_refusal(site_kept: bool) -> Option<String> {
    (!site_kept).then(|| tehas_core::features::no_site("the ticket reads"))
}

/// The site the operator's adapter gave at start-up, kept on the adapter
/// branch. The poll's wiring is a set of plain functions, so this is where
/// the answer of the one preflight is kept for the process: every handle of
/// the poll opens on it, and the refresh command's two reads open on it, and
/// the poll asks the operator no second realm
/// question. It is set in `main`'s preflight, as the taken lock and the
/// token are; a run that kept none opens no handle, and `refresh` stops on
/// that with 78.
static OPERATOR: std::sync::Mutex<Option<std::sync::Arc<dyn tehas_ports::Site>>> =
    std::sync::Mutex::new(None);

/// The same site as [`OPERATOR`], kept as the adapter's own so its one
/// host link can be let go of ([`let_go`]); set by the preflight with it.
static LINK: std::sync::Mutex<Option<std::sync::Arc<tehas_adapter_api::site::AdapterSite>>> =
    std::sync::Mutex::new(None);

/// Let go of the host link of the kept site, where one is kept: the poll
/// does so before each run of its own it starts (`tehasbot status`,
/// `console tidy run`, health), which rides the dispatcher's socket on a
/// link of its own, so the dispatcher holds none while the run goes. The
/// site's next call connects anew, and its handles open again on that
/// link.
fn let_go() {
    if let Some(site) = LINK.lock().unwrap().as_ref() {
        site.let_go_of_link();
    }
}

/// Whether the poll can take the operator's adapter host: only where it is
/// installed and the host's own units give the poll its socket directory;
/// otherwise no site stands and `poll_refusal` stops the poll naming the
/// cure (`tehas_core::features::adapter_host_in`).
fn adapter_on(lookup: &dyn Fn(&str) -> Option<String>, home: &Path) -> bool {
    tehas_core::features::adapter_host_in(lookup, Some(home))
}

/// The poll's preflight of the adapter branch: the operator's site over the
/// dispatcher's own caller socket (10.5, 10.6), kept in [`OPERATOR`] for the
/// wiring below. The realm question is the preflight, asked on the bare
/// connection before any handle opens: `Err` names a host that is down,
/// silent or unreadable, and the command stops on it before the poll runs,
/// with no request of its own sent and no write handle asked anywhere. On
/// the direct path, nothing is asked and nothing is kept. Its writes are
/// pinned by the id on record under `home` (#3437).
fn preflight(lookup: &dyn Fn(&str) -> Option<String>, home: &Path) -> Result<(), String> {
    if !adapter_on(lookup, home) {
        return Ok(());
    }
    let site = tehas_adapter_api::operator::connect_with(
        lookup,
        tehas_adapter_api::sockets::Socket::Dispatch,
        tehas_core::call::project_pin(home),
        // The bot id on record, as the in tree site reads it: the host
        // reads the factory's own account by it.
        tehas_core::accounts::bot(home).1,
        dispatch_lender(lookup),
    )
    .map(std::sync::Arc::new)
    .map_err(|down| down.why)?;
    *LINK.lock().unwrap() = Some(site.clone());
    *OPERATOR.lock().unwrap() = Some(site);
    Ok(())
}

/// The dispatcher's lender (10.4): on the upstream path the stamping
/// lender, which stamps the Dispatch socket's scope word and the
/// addresses the factory resolved for the upstream's host, and lends no
/// token; on the direct path the entry's lender: the dispatcher cannot
/// reach the app's mint, which is ops'. The law in the tests below
/// reads the scope this one function gives, so a wrong socket at the
/// connect site goes red.
fn dispatch_lender(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    tehas_adapter_api::stamp::lender(tehas_adapter_api::sockets::Socket::Dispatch, lookup).or_else(
        || {
            tehas_adapter_api::direct::lender(
                tehas_core::features::release_entry_hosts(),
                dispatch_token(lookup),
                &|why| eprintln!("tehas-dispatch: {why}, so the poll dials no host"),
            )
        },
    )
}

/// The poll's token half of the direct arm: the host's own row asked of
/// the console of this host, through the one lender of the holder.
fn dispatch_token(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    let program = tehas_core::token_ask::Program::of_this_host(lookup);
    let row = tehas_core::token_ask::Row::Host;
    let ask = tehas_core::token_ask::whole_token_ask(program, row, None, lookup);
    Some(tehas_adapter_api::holder::lender(
        Box::new(ask),
        Box::new(|why| eprintln!("tehas-dispatch: {why}, so this call carries no token")),
        Box::new(std::time::Instant::now),
    ))
}

/// The operator's site the preflight kept, or the one refused outcome when
/// none was kept: the program builds no site of its own and hands no
/// runner, and its steps stop with the words they already have for a
/// handle that cannot be made.
fn poll_site() -> tehas_ports::Got<std::sync::Arc<dyn tehas_ports::Site>> {
    match OPERATOR.lock().unwrap().clone() {
        Some(site) => Ok(site),
        None => Err(tehas_ports::Outcome::Refused(
            tehas_ports::Refusal::Unsupported,
        )),
    }
}

/// The word to mark map of the poll, made at the site open: the host
/// inverts the site's `mark-name` over the closed mark list (#3325),
/// so a word the site names answers its mark, a word that is a project's
/// own name carries that name, and a word no mark names answers None and
/// keeps the refusal at the send. The program keeps no word table of its
/// own: the adapter's table answers the inversion through the site.
/// Temporary as `mark_name` is: the T4.6 pull request that types decide's
/// actions onto `Mark` removes both.
fn mark_of(
    _home: &Path,
    _repo: &str,
    _calls: std::sync::Arc<std::sync::atomic::AtomicU64>,
) -> tehas_dispatch::apply::MarkOf {
    marks_of()
}

/// The map of `mark_of` on the kept site. With none kept every word answers
/// None, as a word no mark names already does, and the refusal at the send
/// stands (#3325).
fn marks_of() -> tehas_dispatch::apply::MarkOf {
    let marks = poll_site()
        .ok()
        .map(|site| tehas_ports::Marks::open(&*site));
    std::sync::Arc::new(move |word: &str| marks.as_ref().and_then(|m| m.word(word)))
}

/// A mark as the label word it is spelled by, for the queue's mapping of
/// marks back to the words the snapshot names them by. The kept site's
/// word, as `marks_of` asks its inverse; with none kept the empty word,
/// as a mark no label is answers already. The site is asked once for a mark:
/// this program runs one poll, and every issue that carries the mark asks
/// again ([`name_once`]).
fn mark_name(mark: &tehas_ports::Mark) -> String {
    static NAMES: std::sync::Mutex<Option<Names>> = std::sync::Mutex::new(None);
    let mut names = NAMES.lock().unwrap_or_else(|p| p.into_inner());
    name_once(names.get_or_insert_default(), mark, || {
        poll_site()
            .ok()
            .map(|site| site.mark_name(mark))
            .unwrap_or_default()
    })
}

/// The words the site has named, by mark.
type Names = std::collections::HashMap<tehas_ports::Mark, String>;

/// The word of `mark`, from `names` or else from `ask`, which `names` then
/// keeps. An empty word is not kept: it can be a question that failed.
fn name_once(names: &mut Names, mark: &tehas_ports::Mark, ask: impl FnOnce() -> String) -> String {
    if let Some(name) = names.get(mark) {
        return name.clone();
    }
    let name = ask();
    if !name.is_empty() {
        names.insert(mark.clone(), name.clone());
    }
    name
}

/// A marker as the site writes it, for the comment mapping: no text for a
/// marker the site does not write, and none with no site kept.
fn marker_text(marker: &tehas_ports::Marker) -> String {
    poll_site()
        .ok()
        .map(|site| site.marker_text(marker))
        .unwrap_or_default()
}

/// What a whole address names, for the plan's end: the kept site's own
/// reading of it, and nothing with no site kept, as an address no site
/// names already names nothing. A reading that named nothing of a text
/// holding whole addresses may have failed, and answers `Unread`: it is
/// never cached as no item, so the next ask in the poll asks again.
fn named_link() -> tehas_dispatch::apply::NamedLink {
    use tehas_dispatch::apply::LinkRead;
    let site = poll_site().ok();
    // What the site has already named this poll, by address: a list asked
    // again answers from here, so the site is asked once for a link and
    // once for a list, never once per ask. An `Unread` address stands
    // outside the cache, so a reading that may have failed never holds the
    // poll.
    let read = std::sync::Mutex::new(std::collections::HashMap::<String, LinkRead>::new());
    std::sync::Arc::new(move |urls: &[String]| {
        let Some(site) = site.as_deref() else {
            return urls.iter().map(|_| LinkRead::NoItem).collect();
        };
        let mut read = read.lock().unwrap_or_else(|p| p.into_inner());
        let todo: Vec<String> = urls
            .iter()
            .filter(|u| !read.contains_key(*u))
            .map(|u| (*u).clone())
            .collect();
        if !todo.is_empty() {
            // One reading of the site for the whole list, judged as the
            // library's reader judges it. An `Unread` address is left
            // uncached, so the next ask in the poll asks again.
            let parts = tehas_dispatch::apply::read_links(site, &todo);
            for (u, r) in todo.iter().zip(parts) {
                if r != LinkRead::Unread {
                    read.insert(u.clone(), r);
                }
            }
        }
        urls.iter()
            .map(|u| read.get(u).cloned().unwrap_or(LinkRead::Unread))
            .collect()
    })
}

/// `TEHAS_ASSIGNEE`'s account through the site's identity, once a poll:
/// None with no such setting, Err with why when it cannot be resolved.
/// The operator's site answers the identity of the realm when the preflight
/// kept one; a run that kept none answers the refusal's line, which the
/// poll says and goes on without an assignee.
fn assignee() -> Option<Result<tehas_ports::AccountId, String>> {
    let login = std::env::var("TEHAS_ASSIGNEE").unwrap_or_default();
    let login = login.trim();
    if login.is_empty() {
        return None;
    }
    assignee_of(login)
}

/// The account of `login` on the kept site.
fn assignee_of(login: &str) -> Option<Result<tehas_ports::AccountId, String>> {
    use tehas_ports::{Actor, Caller, Login, Scope, Site};
    let found = poll_site()
        .and_then(|site| site.identity(&Actor::Ours(Scope::Full), Caller::new("poll")))
        .and_then(|mut i| i.account_by_login(&Login::new(login)));
    Some(match found {
        Ok(account) => account
            .id
            .ok_or_else(|| "the site gives the account no id".to_string()),
        Err(o) => Err(tehas_adapter_api::caller::said_briefly(&o).to_string()),
    })
}

/// The site's identity, for the standing of an account.
fn identity(
    calls: std::sync::Arc<std::sync::atomic::AtomicU64>,
) -> tehas_ports::Got<Box<dyn tehas_ports::Identity + Send>> {
    use tehas_ports::{Actor, Caller, Scope, Site};
    let counted = OPERATOR.lock().unwrap().is_some();
    let made = poll_site()?.identity(&Actor::Ours(Scope::Full), Caller::new("poll"))?;
    Ok(if counted {
        tehas_dispatch::counted::identity(made, &calls)
    } else {
        made
    })
}

/// The board the poll reads the blockers' states through, from the site.
fn board(
    _home: &Path,
    _repo: &str,
    calls: std::sync::Arc<std::sync::atomic::AtomicU64>,
) -> tehas_ports::Got<Box<dyn tehas_ports::Board + Send>> {
    let counted = OPERATOR.lock().unwrap().is_some().then(|| calls.clone());
    let made = board_of()?;
    Ok(match counted {
        Some(calls) => tehas_dispatch::counted::board(made, &calls),
        None => made,
    })
}

/// The board of `board` on the kept site.
fn board_of() -> tehas_ports::Got<Box<dyn tehas_ports::Board + Send>> {
    use tehas_ports::{Actor, Caller, Scope, Site};
    poll_site()?.board(&Actor::Ours(Scope::Full), Caller::new("poll"))
}

/// The handles a poll writes and settles through, from the site.
fn handles(
    _home: &Path,
    _repo: &str,
    calls: std::sync::Arc<std::sync::atomic::AtomicU64>,
) -> tehas_ports::Got<tehas_dispatch::apply::Handles> {
    let counted = OPERATOR.lock().unwrap().is_some().then(|| calls.clone());
    let made = handles_of()?;
    Ok(match counted {
        Some(calls) => tehas_dispatch::counted::handles(made, &calls),
        None => made,
    })
}

/// The handles of `handles` on the kept site. The poll's caller is
/// held to the set its socket serves (10.5): the dispatcher's takes every
/// handle the world exports, so the writes open as the reads do.
fn handles_of() -> tehas_ports::Got<tehas_dispatch::apply::Handles> {
    use tehas_ports::{Actor, Caller, Scope, Site};
    let site = poll_site()?;
    let (by, c) = (Actor::Ours(Scope::Full), Caller::new("poll"));
    let writes: Box<dyn tehas_ports::Writes> = if tehas_core::read_only::on() {
        Box::new(tehas_ports::ReadOnly)
    } else {
        Box::new(tehas_ports::Writer {
            tickets: site.ticket_writes(&by, c)?,
            blueprints: site.blueprint_writes(&by, c)?,
            code_host: site.code_host_writes(&by, c)?,
        })
    };
    Ok(tehas_dispatch::apply::Handles {
        writes,
        tickets: site.tickets(&by, c)?,
        blueprints: site.blueprints(&by, c)?,
        code_host: site.code_host(&by, c)?,
        board: site.board(&by, c)?,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        adapter_on, ask, assignee_of, board, board_of, dispatch_lender, handles, handles_of,
        let_go, marks_of, name_once, named_link, poll_refusal, poll_site, preflight, usage, Ask,
        Names, LINK, OPERATOR,
    };
    use std::io::Read as _;
    use std::os::unix::net::UnixListener;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use std::sync::{Arc, Mutex};
    use tehas_adapter_api::operator::SOCK_DIR;
    use tehas_adapter_api::serve::Served;
    use tehas_adapter_api::sockets::{opened_port, serves, Port, Socket, WORLD_PORTS};
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{AccountKind, Actor, Caller, Filter, Mark, Scope, Site, Standing};

    /// The repository the tests poll.
    const REPO: &str = "acme/widget";

    /// G1: the connect site's lender gives the Dispatch socket the
    /// writer's scope on a real setting, and lends no token: a wrong
    /// socket at the site reads a different scope here.
    #[test]
    fn the_connect_site_lender_stamps_the_dispatch_scope() {
        let lookup = |name: &str| {
            (name == "TEHAS_ADAPTER_UPSTREAM").then(|| "https://adapter.example.org".to_string())
        };
        let keys = dispatch_lender(&lookup).expect("an upstream named makes the lender");
        assert!(keys.lend().is_none(), "the upstream path lends no token");
        assert_eq!(
            keys.scope(),
            Some(Scope::Full),
            "the writer's scope, not the reader's"
        );
    }

    /// The direct path's lender is the one of the checked entry (10.3):
    /// it stands so the host dials by name, and it lends no token and
    /// stamps no scope, as the poll lent nothing and stamped nothing
    /// before the wrap.
    #[test]
    fn the_direct_lender_names_the_entrys_hosts() {
        let keys = dispatch_lender(&lookup(&[])).expect("the direct path lends the entry's hosts");
        assert!(keys.lend().is_none(), "the poll lends no token");
        assert_eq!(keys.scope(), None, "and stamps no scope");
    }

    /// A token of the laws: about 520 characters of a real shape,
    /// holding dots, as the longest answers of the host are.
    fn law_token() -> String {
        let head = "eyJhbGci0iJzdGEi0IJyczI10iIsInR5cCI6IkpXVCJ9";
        let body = "eyJpYXQiOjE3NjAwMDAwMDAsImV4cCI6MTc2MDAwMzYwMH0";
        format!(
            "{head}.{body}.{}",
            "Z".repeat(520 - head.len() - body.len() - 2)
        )
    }

    /// The console of the laws: it records each ask and answers with a
    /// token of the laws. It stands under `libexec`, as install.sh puts
    /// it, so the home whose kept folder holds the pair is this directory.
    fn law_console(dir: &std::path::Path, body: &str) -> PathBuf {
        let bin = dir.join("libexec/console");
        std::fs::create_dir_all(bin.parent().expect("the folder of the console"))
            .expect("the libexec folder is made");
        tehas_core::testing::write_exe(&bin, format!("#!/bin/sh\n{body}\n"))
            .expect("the law's console stands");
        bin
    }

    /// A console body that records each ask, keeps the token and its true
    /// end in the row's folder as the host's console does, and answers
    /// with a token.
    fn answer(record: &std::path::Path, kept: &std::path::Path) -> String {
        let until = tehas_core::time::now() + 86400;
        format!(
            "mkdir -p '{}'\necho \"$0 $*\" >> '{}'\nprintf '%s\\n' '{}' > '{}/token'\nprintf '%s\\n' '{}' > '{}/token.expires'\nprintf '%s\\n' '{}'",
            kept.display(),
            record.display(),
            law_token(),
            kept.display(),
            until,
            kept.display(),
            law_token()
        )
    }

    /// A name is asked for until there is one, and then no more; another
    /// mark's is its own.
    #[test]
    fn a_name_is_kept_and_an_empty_answer_is_not() {
        let mut names = Names::new();
        let epic = tehas_ports::Mark::Epic;
        let asked = std::cell::Cell::new(0);
        let mut ask = |mark, says: &str| {
            name_once(&mut names, mark, || {
                asked.set(asked.get() + 1);
                says.to_string()
            })
        };
        assert_eq!(ask(&epic, ""), "");
        assert_eq!(ask(&epic, "one"), "one");
        assert_eq!(ask(&epic, "other"), "one");
        assert_eq!(asked.get(), 2);
        let approve = tehas_ports::Mark::Act(tehas_ports::Act::Approve);
        assert_eq!(ask(&approve, "yes"), "yes");
        assert_eq!(asked.get(), 3);
    }

    /// The direct arm lends the host's own row of the token command: the
    /// record of the command shows the bare ask, adapter token with no
    /// row word, and the entry's lender stands beside the token.
    #[test]
    fn the_direct_lender_lends_the_bare_row_of_the_token_command() {
        let dir = tehas_core::testdir::TestDir::new("token-row");
        let record = dir.join("asked");
        let kept = tehas_core::home::Home::new(dir.path().to_path_buf())
            .token_dir(tehas_core::token_ask::Row::Host.kept_dir());
        let bin = law_console(&dir, &answer(&record, &kept));
        let keys = dispatch_lender(&lookup(&[("TEHAS_CONSOLE_CMD", bin.to_str().unwrap())]))
            .expect("the direct path lends the entry's hosts and the token");
        let token = keys
            .lend()
            .expect("the token had under the host row is lent");
        assert_eq!(
            token.secret.expose(),
            law_token(),
            "the very token of the law"
        );
        assert_eq!(
            std::fs::read_to_string(&record)
                .expect("the command said what it was asked")
                .trim(),
            format!("{} tehasbot adapter-token", bin.display()),
            "the bare ask, no row word"
        );
        assert_eq!(
            keys.scope(),
            None,
            "the entry's lender still stamps no scope"
        );
        assert_eq!(
            keys.resolved(Some(std::time::Duration::ZERO)),
            Vec::new(),
            "and answers past its time"
        );
    }

    /// A refused token stops no poll that needs none: with the command
    /// refusing, the lender is simply none of token, the entry's lender
    /// still composes, and the path that needs no credential stands
    /// unheld.
    #[test]
    fn a_refused_token_stops_no_poll_that_needs_none() {
        let dir = tehas_core::testdir::TestDir::new("token-refused");
        let bin = law_console(&dir, "echo 'the key is gone' >&2\nexit 78");
        let keys = dispatch_lender(&lookup(&[("TEHAS_CONSOLE_CMD", bin.to_str().unwrap())]))
            .expect("a refused token still gives the entry's lender");
        assert!(
            keys.lend().is_none(),
            "the host sends what needs no credential as it does today"
        );
        assert_eq!(
            keys.scope(),
            None,
            "and the poll is not stopped at the open"
        );
    }

    /// The whole law of the direct arm: a copy of this law binary beside
    /// its own console, both test names unset, lends the token of that console.
    #[test]
    fn the_direct_lender_lends_the_console_beside_the_running_program() {
        let dir = tehas_core::testdir::TestDir::new("token-beside");
        let record = dir.join("asked");
        let kept = tehas_core::home::Home::new(dir.path().to_path_buf())
            .token_dir(tehas_core::token_ask::Row::Host.kept_dir());
        let bin = law_console(&dir, &answer(&record, &kept));
        let child = dir.join("libexec/law-child");
        tehas_core::testing::copy_exe(std::env::current_exe().unwrap(), &child).expect("a copy");
        let out = dir.join("found");
        let ran = std::process::Command::new(&child)
            .args(["--exact", "tests::the_child_lends_beside_it"])
            .env("TEHAS_DISPATCH_LAW_CHILD", &out)
            .stdin(std::process::Stdio::null())
            .output()
            .expect("the child runs");
        assert!(ran.status.success(), "the child law ran to its end");
        let spoke = std::fs::read_to_string(&out).expect("the child spoke");
        let kept = std::fs::read_to_string(&record).expect("the ask was kept");
        let tok = law_token();
        let cmd = bin.display().to_string();
        let want = format!("{tok}|{cmd} tehasbot adapter-token");
        assert_eq!(format!("{}|{}", spoke.trim(), kept.trim()), want, "one ask");
    }

    /// The child's half, run by the law above: lends from the console beside it.
    #[test]
    fn the_child_lends_beside_it() {
        let out = match std::env::var("TEHAS_DISPATCH_LAW_CHILD") {
            Ok(o) if !o.is_empty() => o,
            _ => return,
        };
        let keys = dispatch_lender(&lookup(&[])).expect("the direct path lends");
        let token = keys.lend().expect("the console beside the program answers");
        let _ = std::fs::write(&out, token.secret.expose());
    }

    /// The argv table of the command: `poll --once` is the one pass, the
    /// plain poll's own form under its name. A pass runs once: the form
    /// never combines with `--dry-run`, and no other word asks for
    /// anything, which the person's command and the program hold alike.
    #[test]
    fn the_named_one_pass_is_the_poll_pass_and_a_second_word_is_misuse() {
        for (argv, want) in [
            (&["poll"][..], Ask::Poll { dry: false }),
            (&["poll", "--dry-run"], Ask::Poll { dry: true }),
            (&["poll", "--once"], Ask::Poll { dry: false }),
            (&["-h"], Ask::Help),
            (&["--help"], Ask::Help),
            (&["refresh"], Ask::Refresh),
            (&["refresh", "--pr", "12"], Ask::Refresh),
            // Misuse: the one pass is never combined with the dry run, and
            // a word outside the table asks for nothing. The misuse exit is
            // the program's own 64, held by its rows in the poll's start
            // tests beside this file.
            (&[], Ask::Misuse),
            (&["poll", "--once", "--dry-run"], Ask::Misuse),
            (&["poll", "--dry-run", "--once"], Ask::Misuse),
            (&["poll", "--once", "poll"], Ask::Misuse),
            (&["--once"], Ask::Misuse),
            (&["once"], Ask::Misuse),
            (&["poll", "--nope"], Ask::Misuse),
        ] {
            assert_eq!(ask(argv), want, "{argv:?}");
        }
    }

    /// The usage text names the one pass and its exits: the help the
    /// person and the control run read says the pass runs once, ends as
    /// the plain poll does, and stops with the same statuses.
    #[test]
    fn the_usage_text_names_the_one_pass() {
        let text = usage();
        assert!(
            text.contains("tehas-dispatch poll [--dry-run|--once]"),
            "the usage names the one pass:\n{text}"
        );
        assert!(
            text.contains("the pass runs once and the command"),
            "the usage says the pass runs once:\n{text}"
        );
        assert!(
            text.contains("and so does poll --once"),
            "the usage pins the one pass to the plain poll's exits:\n{text}"
        );
    }

    /// One pass only: the poll branch runs the pass once and exits on its
    /// answer, with no loop around it and no second call of it. The stop is
    /// the one preflight of the plain pass, its words appearing once: the
    /// named pass shares it and answers it with 78, before the lock, a
    /// write or any call.
    #[test]
    fn the_poll_runs_one_pass_behind_the_one_stop() {
        let program = tehas_core::testing::product_code(include_str!("main.rs"));
        let body = program
            .split("fn main(")
            .nth(1)
            .expect("the command's main")
            .split("/// Why the poll stops when the preflight kept no site")
            .next()
            .expect("its body");
        assert_eq!(body.matches("run_poll").count(), 1, "the poll runs once");
        for word in ["loop", "while", "for "] {
            assert!(!body.contains(word), "the poll branch holds a {word}");
        }
        assert_eq!(
            program
                .matches("tehas-dispatch: the adapter is not reachable")
                .count(),
            1,
            "one stop, its words shared by every poll form"
        );
    }

    /// A lookup over fixed pairs: what tehas_load and the operator leave in
    /// the environment for a test.
    fn lookup(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let owned: Vec<(String, String)> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |name| {
            owned
                .iter()
                .find(|(k, _)| k == name)
                .map(|(_, v)| v.clone())
        }
    }

    /// The environment of an adapter run: the pairs the case adds, the
    /// adapter named so that it is on, and no gh stub.
    fn on<'a>(pairs: &[(&'a str, &'a str)]) -> Vec<(&'a str, &'a str)> {
        let mut all = vec![(tehas_core::features::TEST_VAR, "adapter")];
        all.extend_from_slice(pairs);
        all
    }

    /// A home where install.sh put the adapter host's program. This
    /// process asks the direct path's names itself, so it takes the tests'
    /// resolver and never asks the machine's.
    fn installed() -> PathBuf {
        std::env::set_var(
            tehas_adapter_api::names::TEST_RESOLVER,
            tehas_core::testing::RESOLVER,
        );
        let home = temp("home");
        std::fs::create_dir_all(home.join("libexec")).expect("the directory is made");
        std::fs::write(home.join("libexec/tehas-adapter"), "").expect("the program is put");
        home
    }

    /// A temporary directory with a short name, so a socket bound under it
    /// stays within the kernel's limit for a socket path.
    fn temp(name: &str) -> PathBuf {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "ds-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            name
        ));
        std::fs::create_dir_all(&dir).expect("the directory is made");
        dir
    }

    /// A fresh count of the poll's counted port calls: the seam answers in
    /// the host alone and leaves it at nothing.
    fn calls() -> Arc<AtomicU64> {
        Arc::new(AtomicU64::new(0))
    }

    /// A home with no state files, never made on the disk: `site` asks the
    /// home for the bot's login and id, and a home that is not there
    /// answers the defaults and writes nothing.
    fn no_home() -> PathBuf {
        std::env::temp_dir().join(format!("ds-{}-nohome", std::process::id()))
    }

    /// The serial of the tests that keep a site for the process.
    static ADAPTER_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Empty the kept site: the state of a run whose preflight kept none.
    fn clear() {
        *OPERATOR.lock().unwrap() = None;
        *LINK.lock().unwrap() = None;
    }

    /// A directory holding a `dispatch.sock` that takes the bytes sent and
    /// answers nothing: a host that is up and broken. The bytes it took name
    /// what the caller asked before it gave up, which is what the stop test
    /// reads back.
    fn broken_host() -> (PathBuf, Arc<Mutex<Vec<u8>>>) {
        let dir = temp("broken");
        let listener =
            UnixListener::bind(dir.join(Socket::Dispatch.name())).expect("the socket binds");
        let got = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&got);
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut buf = [0u8; 4096];
                if let Ok(n) = stream.read(&mut buf) {
                    sink.lock().unwrap().extend_from_slice(&buf[..n]);
                }
            }
        });
        (dir, got)
    }

    /// The world of the served tests: the repository, and alice writing on
    /// the public project.
    fn world() -> World {
        World::new()
            .named(REPO)
            .with_account("alice", AccountKind::Person, Standing::Write)
    }

    /// The variables of a case, the home, and whether the adapter is taken.
    type Case<'a> = (&'a [(&'a str, &'a str)], &'a PathBuf, bool);

    #[test]
    fn core_names_the_socket_directory_the_operator_reads() {
        assert_eq!(tehas_core::features::ADAPTER_SOCK_VAR, SOCK_DIR);
    }

    #[test]
    fn the_adapter_is_taken_only_where_its_host_is_installed() {
        // The truth table in this (test) build. The adapter is taken only
        // when it is on, so install.sh installs its program, the program
        // is in the home, and the host's own units give it its socket
        // directory; never under the gh stub. The adapter is on by
        // default; a checkout installs no program for it, and so takes
        // the direct path, as does an install whose units give it none,
        // one without the plugin part.
        let stub = tehas_core::features::GH_STUB_VAR;
        let named = tehas_core::features::TEST_VAR;
        let sock = (SOCK_DIR, "/run/tehas-adapter");
        let (home, bare) = (installed(), no_home());
        let cases: &[Case] = &[
            // On by default, its program in the home and its directory
            // given: installed.
            (&[sock], &home, true),
            (&[("TEHAS_ADAPTER", ""), sock], &home, true),
            (&[(named, "adapter-upstream"), sock], &home, true),
            // Installed, but the units give no directory: direct.
            (&[], &home, false),
            (&[("TEHAS_ADAPTER", "")], &home, false),
            (&[(named, "adapter-upstream")], &home, false),
            (&[(named, "adapter")], &home, false),
            // Given but empty: taken, and the preflight stops on it.
            (&[(SOCK_DIR, "")], &home, true),
            (&[(named, "adapter"), (SOCK_DIR, "")], &home, true),
            // On by default, but its program is not in the home.
            (&[], &bare, false),
            (&[sock], &bare, false),
            // On, but its program is not in the home.
            (&[(named, "adapter")], &bare, false),
            (&[(named, "adapter"), sock], &bare, false),
            // Installed.
            (&[(named, "adapter"), sock], &home, true),
            (
                &[(named, "adapter"), ("TEHAS_ADAPTER", ""), sock],
                &home,
                true,
            ),
            (&[(named, "adapter"), (stub, ""), sock], &home, true),
            (&[(named, "adapter"), (stub, " "), sock], &home, true),
            // The selector given a value turns it off.
            (
                &[(named, "adapter"), ("TEHAS_ADAPTER", "on"), sock],
                &home,
                false,
            ),
            // The gh stub keeps the direct path.
            (&[(named, "adapter"), (stub, "1"), sock], &home, false),
            (&[(stub, "1"), sock], &home, false),
            (&[(stub, "1")], &home, false),
        ];
        for (pairs, at, want) in cases {
            assert_eq!(
                adapter_on(&lookup(pairs), at),
                *want,
                "for {pairs:?} at {at:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn an_adapter_not_installed_or_not_named_is_direct_and_one_not_ready_stops() {
        // The preflight's rows. Installed, named and reachable is
        // `the_poll_takes_its_ports_from_the_served_operator`, which alone
        // keeps a site for the process.
        let named = (tehas_core::features::TEST_VAR, "adapter");
        let stub = (tehas_core::features::GH_STUB_VAR, "1");
        let home = installed();
        // The gh stub: direct, whatever else is named.
        preflight(&lookup(&[named, stub, (SOCK_DIR, "")]), &home).expect("the gh stub, direct");
        // Not installed: its program not in the home, by default too.
        // The direct path needs no socket directory and keeps no site.
        preflight(&lookup(&[]), &no_home()).expect("by default, no program, the direct path");
        preflight(&lookup(&[named]), &no_home()).expect("no program, the direct path");
        // Installed, and the host's own units give no socket directory:
        // direct, as an install without the plugin part is.
        preflight(&lookup(&[]), &home).expect("installed, unset, the direct path");
        preflight(&lookup(&[named]), &home).expect("installed, unset, the direct path");
        // Installed and named empty: a stop with its own reason.
        let Err(why) = preflight(&lookup(&[named, (SOCK_DIR, "")]), &home) else {
            panic!("an installed adapter named empty ran direct");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is set but empty")),
            "{why}"
        );
        // Installed and set to bytes that are no text: a stop with the
        // named reason, never direct, whatever the read of the variable.
        use std::os::unix::ffi::OsStrExt as _;
        let odd = std::ffi::OsStr::from_bytes(b"/run/\xff")
            .to_string_lossy()
            .into_owned();
        let Err(why) = preflight(&lookup(&[named, (SOCK_DIR, odd.as_str())]), &home) else {
            panic!("an installed adapter set to bytes that are no text ran direct");
        };
        assert!(
            why.contains(&format!("{SOCK_DIR} is not readable as text")),
            "{why}"
        );
        // Installed and not ready: a directory where nothing listens. The
        // poll stops with the reason, never direct.
        let empty = temp("empty");
        let Err(why) = preflight(
            &lookup(&[named, (SOCK_DIR, empty.to_str().unwrap())]),
            &home,
        ) else {
            panic!("an installed adapter that serves nothing ran direct");
        };
        assert!(why.contains(Socket::Dispatch.name()), "{why}");
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_gh_stub_branch_asks_the_stub_alone_and_no_socket_directory() {
        let asked = Mutex::new(Vec::new());
        // A test keeps the gh stub, so the direct path answers.
        let found = |name: &str| -> Option<String> {
            asked.lock().unwrap().push(name.to_string());
            (name == tehas_core::features::GH_STUB_VAR).then(|| "1".to_string())
        };
        let home = installed();
        preflight(&found, &home).expect("the direct path needs no operator");
        // The only question was the stub's. Neither the selector nor the
        // operator's socket directory is named, so the direct path goes
        // looking for no host.
        assert_eq!(
            *asked.lock().unwrap(),
            vec![tehas_core::features::GH_STUB_VAR.to_string()]
        );
        let _ = std::fs::remove_dir_all(&home);
    }

    /// With no site kept the poll stops before its lock: the line says what
    /// failed and what a person does next, and it is the only refusal the
    /// program has on that road. With a site kept nothing is refused.
    #[test]
    fn the_poll_without_a_site_stops_naming_roots_step() {
        let line = poll_refusal(false).expect("a run with no site stops");
        assert!(line.contains("no site serves the ticket reads"), "{line}");
        assert!(
            line.contains("sudo /opt/tehas/bootstrap.sh plugins <user>"),
            "{line}"
        );
        assert!(line.contains("adapter host"), "{line}");
        assert!(poll_refusal(true).is_none(), "a kept site is refused");
    }

    /// The one test that takes the adapter branch: the operator's site it
    /// preflights is kept for the process, as it is by `main`, so every
    /// assertion of the seam runs on it in this one case.
    #[test]
    fn the_poll_takes_its_ports_from_the_served_operator() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let world = Arc::new(world());
        let served = Served::temp(Arc::new(FakeSite::new(&world))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&on(&[(name, dir.to_str().unwrap())]));
        let home = installed();
        preflight(&found, &home).expect("the operator answers");
        let kept = OPERATOR.lock().unwrap().is_some();
        assert!(kept, "the preflight kept the site");
        // The realms came from the question on the bare connection.
        assert!(!poll_site().expect("the kept site").realms().is_empty());
        let counted = calls();
        // The poll's word to mark map is made over the seam: the host names
        // its marks and the words answer them, and a word no mark names
        // stays None for the refusal at the send (#3325).
        let marks = marks_of();
        assert_eq!(marks("mark:epic"), Some(Mark::Epic));
        assert!(
            matches!(
                marks("act:approve"),
                Some(Mark::Act(tehas_ports::Act::Approve))
            ),
            "the word the host names answers its mark"
        );
        assert_eq!(marks("no*word"), None, "a word no mark names stays None");
        // A read answers from the world the host is served from, over the
        // seam, and the poll's own count of calls of gh stayed at nothing:
        // no site of its own was made and no runner ran.
        let made = poll_site().expect("the kept site");
        let mut tickets = made
            .tickets(&Actor::Ours(Scope::Full), Caller::new("poll"))
            .expect("the operator opens the tickets handle");
        assert_eq!(
            tickets.count(&Filter::default()),
            Ok(0),
            "the world answers the read over the socket"
        );
        assert_eq!(counted.load(Ordering::Relaxed), 0, "no runner ran");
        // The board of the blockers is the operator's too.
        let mut board = board_of().expect("the operator opens the board");
        assert!(board.take_reports().unwrap().is_empty());
        // And the handles a poll writes and settles through, reads and
        // writes alike, over the one caller socket of the dispatcher.
        let mut handles = handles_of().expect("the operator opens the write handles too");
        assert!(handles.board.take_reports().unwrap().is_empty());
        assert_eq!(counted.load(Ordering::Relaxed), 0);
        // `TEHAS_ASSIGNEE`'s account is the operator's identity's answer:
        // alice's id comes over the socket, and no site of the repository
        // was made to ask it.
        assert!(
            matches!(assignee_of("alice"), Some(Ok(_))),
            "the operator names the assignee"
        );
        // Opening handles and reading wrote nothing: the world saw reads
        // alone, for the poll asked no write of its own.
        assert!(world.wrote().is_empty(), "{:?}", world.wrote());
        drop(served);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The poll lets go of its kept site's link before each run of its own
    /// ([`let_go`]): the preflight keeps the adapter's own site for it, and
    /// a handle opened before answers again after, on a new link.
    #[test]
    fn the_kept_site_lets_go_of_its_link_and_answers_again_on_a_new_one() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let world = Arc::new(world());
        let served = Served::temp(Arc::new(FakeSite::new(&world))).expect("the sockets bind");
        let (name, dir) = served.env();
        let found = lookup(&on(&[(name, dir.to_str().unwrap())]));
        let home = installed();
        preflight(&found, &home).expect("the operator answers");
        assert!(
            LINK.lock().unwrap().is_some(),
            "the preflight kept the adapter's own site"
        );
        let mut tickets = poll_site()
            .expect("the kept site")
            .tickets(&Actor::Ours(Scope::Full), Caller::new("poll"))
            .expect("the operator opens the tickets handle");
        assert_eq!(tickets.count(&Filter::default()), Ok(0));
        let_go();
        assert_eq!(
            tickets.count(&Filter::default()),
            Ok(0),
            "the handle answers on a new link"
        );
        drop(tickets);
        clear();
        drop(served);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_dispatch_socket_serves_every_port_the_world_exports() {
        // Every port the world exports, opened as the dispatcher's caller
        // over its own socket, answers exactly as the table of 10.5 says
        // (`serves`): the poll's caller is held to that set and to no more.
        let world = world();
        let served = Served::temp(Arc::new(FakeSite::new(&world))).expect("the sockets bind");
        let site = served.site(Socket::Dispatch);
        let by = Actor::Ours(Scope::Full);
        let caller = Caller::new("test.dispatch");
        for word in WORLD_PORTS {
            let port = Port::parse(word).expect(word);
            let opened = opened_port(&site, &by, caller, served.dir(), Socket::Dispatch, port);
            assert_eq!(opened, serves(Socket::Dispatch, port), "{word}");
        }
        // The poll's caller opens all nine; the last two of the reads'
        // partners are the write handles the poll uses only to write, and
        // opening one writes nothing.
        assert!(serves(Socket::Dispatch, Port::TicketWrites));
        assert!(serves(Socket::Dispatch, Port::BlueprintWrites));
        assert!(serves(Socket::Dispatch, Port::CodeHostWrites));
        assert!(
            world.wrote().is_empty(),
            "opening a write handle writes nothing"
        );
    }

    #[test]
    fn a_down_or_broken_adapter_is_a_stop_before_any_write() {
        // A live host sits in another directory: none of the paths below
        // reaches it, so nothing is sent to it and nothing is written.
        let world = Arc::new(world());
        let served = Served::temp(Arc::new(FakeSite::new(&world))).expect("the sockets bind");

        // Installed, and the operator named the directory empty.
        let home = installed();
        let found = lookup(&on(&[(SOCK_DIR, "")]));
        let Err(why) = preflight(&found, &home) else {
            panic!("a poll ran with an empty socket directory to ask");
        };
        assert!(why.contains(SOCK_DIR), "{why}");

        // A directory given that holds no sockets.
        let empty = temp("empty");
        let found = lookup(&on(&[(SOCK_DIR, empty.to_str().unwrap())]));
        let Err(why) = preflight(&found, &home) else {
            panic!("a poll ran where nothing listens");
        };
        assert!(
            why.contains(Socket::Dispatch.name()),
            "{why} named the socket"
        );

        // A bound host that takes the bytes and answers nothing.
        let (broken, got) = broken_host();
        let found = lookup(&on(&[(SOCK_DIR, broken.to_str().unwrap())]));
        let Err(why) = preflight(&found, &home) else {
            panic!("a silent host answered as an operator");
        };
        assert!(why.contains("realm"), "{why} names the refused question");
        // Only the realm preflight crossed: the stop asked no handle of the
        // poll's own, so no read and no write port was named at all.
        let asked = String::from_utf8_lossy(&got.lock().unwrap()).to_string();
        assert!(asked.contains("realms"), "the preflight asked it: {asked}");
        for word in [
            "ticket-writes",
            "blueprint-writes",
            "code-host-writes",
            "tickets",
            "blueprints",
            "code-host",
            "identity",
            "board",
        ] {
            assert!(!asked.contains(word), "the stop asked {word}: {asked}");
        }

        // Nothing reached the live host and nothing was written anywhere.
        assert_eq!(world.sent(), 0, "no byte of the poll reached the host");
        assert!(world.wrote().is_empty());
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&broken);
        let _ = std::fs::remove_dir_all(&home);
        drop(served);
    }

    /// The upstream rows of the preflight's stop (#4441): with the
    /// upstream named, the poll is on the upstream path (the stamping
    /// lender, not the direct one), and every form of a host that does
    /// not answer stops it there: a directory set but empty, one of
    /// unreadable bytes, one the poll may not enter, one with no socket
    /// bound, and one bound but silent. Each stop names its reason, the
    /// preflight asks the realm question alone, and the live host in
    /// another directory is never reached and writes nothing.
    #[test]
    fn the_upstream_path_stops_before_any_write_when_the_host_does_not_answer() {
        // A live host sits in another directory: none of the rows below
        // reaches it, so nothing is sent to it and nothing is written.
        let world = Arc::new(world());
        let served = Served::temp(Arc::new(FakeSite::new(&world))).expect("the sockets bind");
        let named = (tehas_core::features::TEST_VAR, "adapter");
        let up = ("TEHAS_ADAPTER_UPSTREAM", "https://127.0.0.1");
        let home = installed();
        let Err(why) = preflight(&lookup(&[named, up, (SOCK_DIR, "")]), &home) else {
            panic!("a poll ran with an empty socket directory to ask");
        };
        assert!(why.contains(SOCK_DIR), "{why}");
        assert!(
            why.contains("is set but empty"),
            "{why} names the empty setting"
        );

        // Set to bytes that are no text: the named reason, never direct.
        use std::os::unix::ffi::OsStrExt as _;
        let odd = std::ffi::OsStr::from_bytes(b"/run/\xff")
            .to_string_lossy()
            .into_owned();
        let Err(why) = preflight(&lookup(&[named, up, (SOCK_DIR, odd.as_str())]), &home) else {
            panic!("a poll ran on a socket directory of unreadable bytes");
        };
        assert!(
            why.contains("is not readable as text"),
            "{why} names the unreadable bytes"
        );

        // A directory the poll may not enter, and one with nothing bound:
        // both are a host that does not answer, and the words name the
        // socket it could not reach. Root enters any directory: there the
        // stop is the same, for no socket is bound.
        use std::os::unix::fs::PermissionsExt as _;
        let denied = temp("denied");
        std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0o000))
            .expect("the mode is set");
        let Err(why) = preflight(
            &lookup(&[named, up, (SOCK_DIR, denied.to_str().unwrap())]),
            &home,
        ) else {
            panic!("a poll ran where its bytes may not enter");
        };
        assert!(
            why.contains(Socket::Dispatch.name()),
            "{why} names the socket"
        );
        let _ = std::fs::set_permissions(&denied, std::fs::Permissions::from_mode(0o700));
        let _ = std::fs::remove_dir_all(&denied);

        let empty = temp("empty");
        let Err(why) = preflight(
            &lookup(&[named, up, (SOCK_DIR, empty.to_str().unwrap())]),
            &home,
        ) else {
            panic!("a poll ran where nothing listens");
        };
        assert!(
            why.contains(Socket::Dispatch.name()),
            "{why} names the socket"
        );

        // Bound but silent: the realm question goes out and nothing comes
        // back. The stop names it, and the bytes the host took show the
        // preflight asked the realm question alone: no handle of the
        // poll's own was named, no read and no write port asked at all.
        let (broken, got) = broken_host();
        let Err(why) = preflight(
            &lookup(&[named, up, (SOCK_DIR, broken.to_str().unwrap())]),
            &home,
        ) else {
            panic!("a silent host answered as an operator on the upstream path");
        };
        assert!(why.contains("realm"), "{why} names the refused question");
        let asked = String::from_utf8_lossy(&got.lock().unwrap()).to_string();
        assert!(asked.contains("realms"), "the preflight asked it: {asked}");
        for word in [
            "ticket-writes",
            "blueprint-writes",
            "code-host-writes",
            "tickets",
            "blueprints",
            "code-host",
            "identity",
            "board",
        ] {
            assert!(!asked.contains(word), "the stop asked {word}: {asked}");
        }

        // Nothing reached the live host and nothing was written anywhere.
        assert_eq!(world.sent(), 0, "no byte of the poll reached the host");
        assert!(world.wrote().is_empty());
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&broken);
        let _ = std::fs::remove_dir_all(&home);
        drop(served);
    }

    /// The stamp and the stop answer for one another (#4441): with the
    /// upstream named the lender is the stamping one, its stamp Some; and
    /// with a stamp to keep, a host that does not answer is a stop, never
    /// the direct path. `Ok` from the preflight below would be the poll
    /// reading GitHub directly, which the upstream path forbids.
    #[test]
    fn a_named_upstream_that_does_not_answer_is_a_stop_never_the_direct_path() {
        let up = ("TEHAS_ADAPTER_UPSTREAM", "https://127.0.0.1");
        assert!(
            dispatch_lender(&lookup(&[up])).is_some(),
            "an upstream named makes the stamping lender"
        );
        let direct = dispatch_lender(&lookup(&[("TEHAS_ADAPTER_UPSTREAM", "")]))
            .expect("the direct path lends the entry's hosts");
        assert_eq!(
            direct.scope(),
            None,
            "no upstream named lends no stamp: that path is the direct one, and its lender stamps nothing"
        );
        let named = (tehas_core::features::TEST_VAR, "adapter");
        let home = installed();
        let empty = temp("empty");
        let Err(why) = preflight(
            &lookup(&[named, up, (SOCK_DIR, empty.to_str().unwrap())]),
            &home,
        ) else {
            panic!("a stamp with a host that does not answer ran direct");
        };
        assert!(
            why.contains(Socket::Dispatch.name()),
            "{why} names the host it could not reach"
        );
        let _ = std::fs::remove_dir_all(&empty);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The wiring builds no site of its own: with none kept every wiring
    /// stops with the one refused outcome its steps already answer.
    #[test]
    fn the_wiring_opens_no_handle_without_a_kept_site() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let refused = "refused: not supported here";
        for got in [
            handles(&no_home(), REPO, calls()).map(|_| ()),
            board(&no_home(), REPO, calls()).map(|_| ()),
        ] {
            let Err(o) = got else {
                panic!("a handle opened with no site kept");
            };
            assert_eq!(o.line(), refused, "{o:?}");
        }
        assert_eq!(
            assignee_of("alice"),
            Some(Err(refused.to_string())),
            "the assignee resolves to the refusal's line, which the poll says"
        );
        let marks = marks_of();
        assert_eq!(marks("mark:epic"), None);
    }

    /// The filed readings of the plan's end: one reading of the site for
    /// the whole list, a closing slash no word of the address as the
    /// cycle's report reads it, a list already read asked once, and a
    /// text with no address in it judged without a request.
    #[test]
    fn the_filed_readings_ask_once_judge_no_failed_reading_and_trim_the_slash() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let world = Arc::new(World::new().named(REPO));
        *OPERATOR.lock().unwrap() = Some(Arc::new(FakeSite::new(&world)));
        let read = named_link();
        let urls = [
            "https://fake.test/acme/widget/c/9".to_string(),
            "https://fake.test/acme/widget/c/9/".to_string(),
            "https://fake.test/acme/widget/t/41".to_string(),
            "not a link".to_string(),
        ];
        let got = read(&urls);
        assert!(
            matches!(got[0], tehas_dispatch::apply::LinkRead::Named(_)),
            "the change is named"
        );
        assert!(
            matches!(got[1], tehas_dispatch::apply::LinkRead::Named(_)),
            "a closing slash is no word of the address"
        );
        assert!(
            matches!(got[2], tehas_dispatch::apply::LinkRead::Named(_)),
            "the ticket is named"
        );
        assert_eq!(
            got[3],
            tehas_dispatch::apply::LinkRead::NoItem,
            "no whole address names nothing without a request"
        );
        let asked = world.names_asks();
        assert_eq!(asked, 1, "one reading for the whole list");
        read(&urls);
        assert_eq!(
            world.names_asks(),
            asked,
            "the list already read is not asked again"
        );
        clear();
    }

    /// The truth of a filed reading: the site's answer of the empty is
    /// its answer, a no item kept for the poll, while a reading that
    /// failed is `Unread`, never kept as no item, so the next ask reads
    /// again. With no site kept nothing names anything, and nothing is
    /// asked.
    #[test]
    fn a_failed_reading_is_asked_again_and_the_sites_empty_answer_is_kept() {
        let _serial = ADAPTER_TEST.lock().unwrap();
        clear();
        let world = Arc::new(World::new());
        *OPERATOR.lock().unwrap() = Some(Arc::new(FakeSite::new(&world)));
        let read = named_link();
        // A whole address of a host the kept site never names: the site
        // reads the text and names nothing, which is its answer. Any
        // address of the kept host the fake always names, whole.
        let urls = ["https://other.test/acme/widget/c/9".to_string()];
        assert_eq!(
            read(&urls),
            vec![tehas_dispatch::apply::LinkRead::NoItem],
            "the site's empty answer is the site's answer, not a failure"
        );
        let asked = world.names_asks();
        read(&urls);
        assert_eq!(world.names_asks(), asked, "the answer was kept");
        clear();
        *OPERATOR.lock().unwrap() = Some(Arc::new(
            tehas_ports::fake::Faulty::new(FakeSite::new(&world))
                .on_reads(tehas_ports::fake::Fault::Timeout),
        ));
        let read = named_link();
        assert_eq!(
            read(&urls),
            vec![tehas_dispatch::apply::LinkRead::Unread],
            "a reading that failed is no answer of a site"
        );
        assert_eq!(
            read(&urls),
            vec![tehas_dispatch::apply::LinkRead::Unread],
            "the failure was not kept as a judgment: the next ask reads again"
        );
        clear();
        let none = named_link();
        assert_eq!(
            none(&urls),
            vec![tehas_dispatch::apply::LinkRead::NoItem],
            "with no site kept an address names nothing"
        );
    }
}
