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
/// the caller reads GitHub directly, as the poll's callers do, and `Err`
/// is the line naming what stands in the way, so a person can act on it.
/// `pin` is the project's id on record as the caller read it, which the
/// site holds its writes to. The rule is the one the reads follow: the gh
/// stub of the suites and a lab build keeps its callers on the gh of their
/// own PATH, whatever the host holds, as every other caller of the adapter
/// host does there; the adapter host is taken only where it is installed
/// and on for this home (`tehas_core::features::adapter_installed_in`, the
/// half the poll's callers check through `adapter_host_in` before them),
/// so a host with no adapter program reads GitHub directly whatever a
/// drop in names; and the socket directory is the one `adapter_sock_dir`
/// settles, from the environment or the plugin part's drop in, its
/// refusals passing through in the drop in's own words. A caller refuses
/// on an `Err` and asks GitHub no other way; on `Ok(None)` its own handle
/// of the direct path answers, and on the adapter branch no runner of gh
/// is made.
pub fn operator_site_in(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    pin: Result<Option<tehas_ports::ProjectId>, String>,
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
    // reads GitHub directly whatever a drop in names, as the poll does.
    if !tehas_core::features::adapter_installed_in(lookup, home) {
        return Ok(None);
    }
    match tehas_core::features::adapter_sock_dir(lookup)? {
        // The instance has an adapter host: the caller asks its operator,
        // and no runner of the direct path is made behind this answer.
        Some(dir) => operator_site(lookup, home, &dir, pin).map(Some),
        // The plugin part never ran for this instance: the caller reads
        // GitHub directly, as the poll's callers do.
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

/// The operator's site over the console's own caller socket, asked at the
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
    tehas_adapter_api::operator::connect_with(
        &ask,
        tehas_adapter_api::sockets::Socket::Console,
        pin,
        bot.flatten(),
        tehas_adapter_api::stamp::lender(tehas_adapter_api::sockets::Socket::Console, lookup),
    )
    .map(|site| Box::new(site) as Box<dyn tehas_ports::Site>)
    .map_err(|down| down.why)
}

#[cfg(test)]
mod tests;
