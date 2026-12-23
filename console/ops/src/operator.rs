//! The settle of the operator's site: where a read a person waits on is
//! answered, by the adapter host or directly. The three answers and the
//! branch rule are the same for every caller, and the module names no
//! supplier: it is the seam to the adapter host, so it stands beside the
//! App module, not inside it (10.6, tehas-factory #3325).

/// The operator's site of the instance the settings `lookup` and `home`
/// name, the three answers a caller of the adapter host acts on:
/// `Ok(Some(site))` names the operator's site, over the console's own
/// caller socket, at the socket directory this instance's operator is
/// asked at, `Ok(None)` means this instance has no adapter host to ask and
/// the caller stops and says so, as the poll's callers do, and `Err`
/// is the line naming what stands in the way, so a person can act on it.
/// `pin` is the project's id on record as the caller read it, which the
/// site holds its writes to. The rule is the one the reads follow: the gh
/// stub of the suites and a lab build keeps its callers on the gh of their
/// own PATH, whatever the host holds, as every other caller of the adapter
/// host does there; the adapter host is taken only where it is installed
/// and on for this home (`tehas_core::features::adapter_installed_in`, the
/// half the poll's callers check through `adapter_host_in` before them),
/// so a host with no adapter program asks GitHub none of its own whatever
/// a drop in names; and the socket directory is the one `adapter_sock_dir`
/// settles, from the environment or the plugin part's drop in, its
/// refusals passing through in the drop in's own words. A caller refuses
/// on an `Err` and asks GitHub no other way, and so it does on `Ok(None)`:
/// no runner of gh is made on either. A host that closed the connection
/// unread is asked once more after [`TURNED_AWAY_PAUSE`].
pub fn operator_site_in(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
) -> Result<Option<Box<dyn tehas_ports::Site>>, String> {
    site_in(lookup, home, pin, true)
}

/// As [`operator_site_in`], asking the host once and no more: for the
/// status run, which waits and asks again by a rule of its own that a stop
/// ends.
pub fn operator_site_once(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
) -> Result<Option<Box<dyn tehas_ports::Site>>, String> {
    site_in(lookup, home, pin, false)
}

/// The settle of both; `again` says whether a host that closed the
/// connection unread is asked once more.
fn site_in(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
    again: bool,
) -> Result<Option<Box<dyn tehas_ports::Site>>, String> {
    // The suites and a lab build keep their callers on the gh of their own
    // PATH: under the gh stub the direct path answers, whatever the host
    // holds, as every other caller of the adapter host does there.
    let get = |name: &str| lookup(name).unwrap_or_default();
    if tehas_core::features::gh_stub_in(&get) {
        return Ok(None);
    }
    // The branch is the poll's rule with the directory settled the
    // helper's way: the adapter host is taken only where it is installed
    // and on for this home, the half the poll's callers check through
    // adapter_host_in before them. Where no host is installed, the caller
    // is stopped and told whatever a drop in names, as the poll is.
    if !tehas_core::features::adapter_installed_in(lookup, home) {
        return Ok(None);
    }
    match tehas_core::features::adapter_sock_dir(lookup)? {
        // The instance has an adapter host: the caller asks its operator,
        // and no runner of the direct path is made behind this answer.
        // On a read-only instance its writes are held: every command that
        // writes opens its handle on this site.
        Some(dir) => operator_site(lookup, home, &dir, pin, again)
            .map(|site| Some(tehas_core::read_only::held_site(lookup, site))),
        // The plugin part never ran for this instance: no adapter host
        // stands to ask, and the caller stops and says so, as the poll's
        // callers do.
        None => Ok(None),
    }
}

/// A tickets handle for a read a person waits on, on the branch the
/// instance holds: the operator's site where `operator_site_in` settles
/// one, asked as the factory by `caller`; `Err` with the reason when there
/// is no handle, the refusal in the words `operator_site_in` gives, or the
/// answer of a site that serves no tickets port. The caller refuses on an
/// `Err` and asks GitHub no other way. Where `operator_site_in` answers no
/// site, `direct` is the handle, as on a host before the plugin part and
/// as the poll reads; on the adapter branch it never runs, so no runner of
/// gh is made there.
pub fn operator_tickets(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    caller: &'static str,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
    direct: impl FnOnce() -> Box<dyn tehas_ports::Tickets>,
) -> Result<Box<dyn tehas_ports::Tickets>, String> {
    match operator_site_in(lookup, home, pin)? {
        // The read asks the operator's site, and the caller's maker of a
        // gh handle never runs.
        Some(site) => {
            use tehas_ports::{Actor, Caller, Scope};
            site.tickets(&Actor::Ours(Scope::Full), Caller::new(caller))
                .map(|h| h as Box<dyn tehas_ports::Tickets>)
                .map_err(|_| "no site serves the tickets port".to_string())
        }
        None => Ok(direct()),
    }
}

/// The operator's site over the console's own caller socket, or the
/// cycles' where the cycle that started this command set its mark, or the
/// dispatcher's where the dispatcher that started it set its own
/// ([`tehas_adapter_api::sockets::console_cycle_or_dispatch`], the one
/// pick the attachment checker makes too): a cycle's status pass and
/// every other command a cycle runs then counts with the cycles', and the
/// poll's status run and tidy count as the dispatcher's own work, and
/// none of them takes the place the host keeps for the console. It is
/// asked at the
/// socket directory `sock_dir` the caller settled on, or the reason the
/// site could not be had: the host down or silent, or the project's id on
/// record unreadable, each said as the poll's preflight says its
/// `down.why`. The given directory stands where the environment's own name
/// would have it: the drop in is the witness, not the shell. The id on
/// record names the factory to the host, as the poll's site names it, and
/// the site holds its writes to that id.
fn operator_site(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    sock_dir: &str,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
    again: bool,
) -> Result<Box<dyn tehas_ports::Site>, String> {
    // An id on record that cannot be read is refused before the host is
    // asked, in the store's own words: the site holds its writes to a pin
    // it does not have, and a read that cannot say what it pins is no read
    // to answer with the host's silence or health.
    if let Err(why) = pin.as_ref() {
        return Err(why.clone());
    }
    let bot = home.map(|home| tehas_core::accounts::bot(home).1);
    let ask = |name: &str| -> Option<String> {
        if name == tehas_adapter_api::operator::SOCK_DIR {
            Some(sock_dir.to_string())
        } else {
            lookup(name)
        }
    };
    let socket = tehas_adapter_api::sockets::console_cycle_or_dispatch(lookup);
    let keys = operator_lender(socket, lookup)?;
    let connect = || {
        tehas_adapter_api::operator::connect_with(
            &ask,
            socket,
            pin.clone(),
            bot.flatten(),
            keys.clone(),
        )
    };
    // The host's places are shared by all its callers, and a cycle that
    // starts takes several at once: a fresh connection it closed unread is
    // asked once more, after a pause in which a place may come free
    // (tehas-app/tehas-factory#5719).
    let site = match connect() {
        Err(down) if again && down.turned_away => {
            std::thread::sleep(TURNED_AWAY_PAUSE);
            connect()
        }
        got => got,
    };
    site.map(|site| Box::new(site) as Box<dyn tehas_ports::Site>)
        .map_err(|down| down.why)
}

/// The pause before the one more ask of a host that turned a connection
/// away.
const TURNED_AWAY_PAUSE: std::time::Duration = std::time::Duration::from_secs(2);

/// The one lender of the operator's connect, as the dispatcher's arm
/// shapes it: the stamp's where the environment names an upstream, and
/// else the entry's lender of `direct.rs` over the host row's kept token.
/// The else runs only where the instance's own file says there is no
/// upstream, the law that keeps a factory behind an industry from being
/// answered a direct handle by a shell that knows nothing; where the file
/// names one and the stamp could not be made, the Err is the sentence
/// naming what is missing, and the well host is never called down.
fn operator_lender(
    socket: tehas_adapter_api::sockets::Socket,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>>, String> {
    if let Some(keys) = tehas_adapter_api::stamp::lender(socket, lookup) {
        return Ok(Some(keys));
    }
    tehas_core::features::direct_allowed(lookup)?;
    Ok(tehas_adapter_api::direct::lender(
        tehas_core::features::release_entry_hosts(),
        operator_token(lookup),
        &|why| eprintln!("tehas: {why}, so the console dials no host"),
    ))
}

/// The token the direct arm lends: the host row's kept token through the
/// holder, which says its refusal once and never prints the token. The
/// ask is the console's own command of this host; where that command is
/// this very process, the ask is the function in the process and the own
/// program is not started as its own child.
pub(crate) fn operator_token(
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<std::sync::Arc<dyn tehas_adapter_api::site::Lender>> {
    use tehas_core::token_ask::{Program, Row};
    let program = Program::of_this_host(lookup);
    // The desk asks only where the row's folder stands to keep answers
    // in: with none the call carries no token, which is said once, and the
    // token command is started for no one.
    let kept = tehas_core::token_ask::kept_folder(&program, Row::Host, None, lookup);
    if !kept.as_ref().is_some_and(|dir| dir.is_dir()) {
        static TOLD: std::sync::Once = std::sync::Once::new();
        let at = kept.unwrap_or_default();
        TOLD.call_once(|| {
            eprintln!(
                "tehas: no folder keeps a token at {}, so this call carries no token",
                at.display()
            )
        });
        return None;
    }
    let in_process = program.is_this_process();
    let child = tehas_core::token_ask::whole_token_ask(program, Row::Host, None, lookup);
    let ask = move || {
        if in_process {
            return crate::github::host_whole_token();
        }
        child()
    };
    Some(tehas_adapter_api::holder::lender(
        Box::new(ask),
        Box::new(|why| eprintln!("tehas: {why}, so this call carries no token")),
        Box::new(std::time::Instant::now),
    ))
}

/// The project's id on record of setup's record (#3437, `store
/// project-pin --show`), read from the state store of `home` for
/// the pinned handles of the trio above. It tells the three states apart, so a run
/// cannot write unpinned on a store it merely failed to read:
/// `Ok(Some(id))` where an id stands on record, `Ok(None)` where none
/// pins (an instance set up before the record, or one whose store is not
/// there at all, as an unpinned read has always answered), and Err where
/// a store that is there could not be read: busy or timed out past its
/// three tries, refusing, or answering something that does not read. Err
/// is told on stderr once, where the runs of the factory report, and
/// leaves a site's write handles refused: the pin fails closed on its own
/// read as it does on GitHub's. A store that is there can be asked and
/// can answer no id; a run that cannot see it can do no more, which is
/// why its absence unpins rather than refuses. The one read of the pin:
/// a wiring that gives a site its id calls this and never a copy of it.
pub fn project_pin(home: &std::path::Path) -> Result<Option<tehas_ports::ProjectId>, String> {
    use tehas_core::verb::Verb;
    let program = home.join("libexec").join("store");
    let program = program.to_string_lossy();
    if !tehas_core::call::store_executable(&program) {
        return Ok(None);
    }
    let Some(given) = home.to_str() else {
        return Err(told_pin_unreadable(
            "the home names no directory the store can be asked in",
        ));
    };
    let words = Verb::ProjectPinShow.args();
    let args: Vec<&str> = words.iter().map(String::as_str).collect();
    let ask = || {
        tehas_core::call::store(
            &program,
            &args,
            std::time::Duration::from_secs(20),
            std::time::Duration::from_secs(2),
            &[("TEHAS_HOME", given)],
        )
    };
    // busy or timeout: asked again, a second apart, as every other read
    // of the store is.
    match tehas_core::call::store_try(3, std::time::Duration::from_secs(1), ask) {
        Ok(answer) => match &answer["id"] {
            serde_json::Value::Null => Ok(None),
            serde_json::Value::String(id) => Ok(Some(tehas_ports::ProjectId::new(id))),
            _ => Err(told_pin_unreadable("the store's answer held no id to read")),
        },
        Err(no) => Err(told_pin_unreadable(
            no.get("line")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("the store did not answer"),
        )),
    }
}

/// The reason the record could not be read, told on stderr once a process
/// and returned for the caller's words (#3437).
fn told_pin_unreadable(why: &str) -> String {
    use std::sync::Once;
    static TOLD: Once = Once::new();
    TOLD.call_once(|| {
        eprintln!("tehas: the id on record could not be read ({why}); writes are refused until the store answers (#3437)")
    });
    why.to_string()
}

#[cfg(test)]
mod tests;
