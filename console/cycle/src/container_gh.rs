//! Which `gh` the container of a cycle or a planning turn is given: tehas-forge,
//! or, where that would serve it less than today, the one of the plugin's kit.
//! The kit's stays where the image has no switch or a `gh` of its own before
//! it, where the gateway of the host's upstream does not know the words of a
//! container's calls, where the App lacks a read the calls are lent, and, for a
//! container that may merge, where the adapter's component does not say how. That
//! last one is asked on the start's own forge.sock, the road that the container's
//! `gh` would take. Each is
//! one WARN line of the start's log and, until a start finds it well again,
//! one line of `tehas status`. A thing that cannot be asked is not known, and
//! the kit's `gh` stays then too.
//!
//! The choice takes no right away: the container's own token is mounted as it
//! always was.

use std::fs;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use tehas_adapter_api::credential::AdapterCredentials;
use tehas_adapter_api::sockets::{Port, Socket};
use tehas_adapter_api::stamp;
use tehas_adapter_api::typed::{decode, encode};
use tehas_core::home::{Home, State};
use tehas_core::sandbox::{self, Gh, ImageGh, Kind};
use tehas_core::token_ask::{self, Program, Refused, Row};
use tehas_forge_supervise::wire::{self, Reply};
use tehas_ports::{AppFacts, Credentials, Got, MergeWays, Outcome, Passing, Refusal, Sent, Unread};

/// How often the upstream is asked where the host does not answer: its places
/// may all be taken for a moment.
const TRIES: usize = 3;
const PAUSE: Duration = Duration::from_secs(1);
/// How long one ask of forge.sock is waited for.
const SOCK_WAIT: Duration = Duration::from_secs(30);

/// The options that give a container of `kind` its `gh`, after `docker run`:
/// asked of `image`, of this host and, for a cycle that may merge, of `sock`, the
/// start's own forge.sock, a
/// reason against tehas-forge said as the program `by` and kept for
/// `tehas status`.
pub fn options(
    by: &str,
    kind: Kind,
    image: &str,
    home: &Path,
    sock: &Path,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Vec<String> {
    let kept = of_image(image, home, sandbox::image_gh(image))
        .and_then(|()| host(lookup))
        .and_then(
            |()| match merges(kind, tehas_core::read_only::on_in(lookup)) {
                true => component(asked(|| merge_ways(sock), PAUSE)),
                false => Ok(()),
            },
        );
    let gh = match &kept {
        Ok(()) => Gh::Forge,
        Err(_) => Gh::Kit,
    };
    let line = kept.err().map(|why| tehas_core::mask::mask(&why));
    if let Some(line) = &line {
        eprintln!("{by}: WARN: {line}");
    }
    record(home, line.as_deref());
    sandbox::gh_options(kind, gh)
}

/// Kept for `tehas status` in place of an older start's line, where a start has
/// no forge.sock: tehas-forge has no other road, so the kit's `gh` stays. The
/// start's log says why the socket is not served.
pub fn unserved(home: &Path) {
    record(
        home,
        Some(&format!(
            "{KIT}: forge.sock was not served at the last start, and tehas-forge has no other road"
        )),
    );
}

const KIT: &str = "gh in the container is the one of the plugin's kit, not tehas-forge";

/// Err says why the image runs no tehas-forge as `gh`.
fn of_image(image: &str, home: &Path, asked: Result<ImageGh, String>) -> Result<(), String> {
    let build = home.join("sandbox/build.sh");
    let build = build.display();
    match asked {
        Ok(ImageGh::Switch) => Ok(()),
        Ok(ImageGh::None) => Err(format!(
            "{KIT}: the sandbox image {image} has no switch for it, as one of an older release; build it with {build}"
        )),
        Ok(ImageGh::Own) => Err(format!(
            "gh in the container is not tehas-forge: the sandbox image {image} has a gh of its own first on its path; take it out of the image's layer, then build it with {build}"
        )),
        Err(why) => Err(format!(
            "{KIT}: the sandbox image {image} could not be asked for its gh ({why})"
        )),
    }
}

/// Err says why this host's calls for a container would be served less.
fn host(lookup: &dyn Fn(&str) -> Option<String>) -> Result<(), String> {
    let read_only = tehas_core::read_only::on_in(lookup);
    let Some(keys) = stamp::lender(Socket::Cycle, lookup) else {
        if read_only {
            return Ok(());
        }
        let program = Program::of_this_host(lookup);
        return lend(token_ask::token_or_refused(&program, Row::Lend, None).map(drop));
    };
    let dir = tehas_adapter_api::operator::sock_dir(lookup)
        .map_err(|down| format!("{KIT}: {}", down.why))?;
    let mut creds = AdapterCredentials::new(&dir, Socket::Cycle, keys, None);
    gateway(asked(|| creds.app(), PAUSE), read_only)
}

/// What `ask` is answered, asked again where the host did not answer.
fn asked<T>(mut ask: impl FnMut() -> Got<T>, pause: Duration) -> Got<T> {
    let mut got = ask();
    for _ in 1..TRIES {
        if !matches!(got, Err(Outcome::Unavailable { .. })) {
            break;
        }
        std::thread::sleep(pause);
        got = ask();
    }
    got
}

/// On the direct path: whether the token of a container's calls may be made.
fn lend(asked: Result<(), Refused>) -> Result<(), String> {
    match asked {
        Ok(()) => Ok(()),
        Err(Refused::NotGranted(line)) => Err(format!(
            "{KIT}: {}; {GRANT}",
            line.trim_start_matches("tehas: ")
        )),
        Err(why) => Err(format!(
            "{KIT}: whether the App may read checks is not known ({})",
            why.line()
        )),
    }
}

const GRANT: &str = "give the App read on Actions, Checks and Commit statuses, and accept the new permissions on its installation";

/// Behind a gateway: whether it knows the words, which is not that it grants
/// them, and whether the App it answers for lacks a read of the lend.
fn gateway(asked: Got<AppFacts>, read_only: bool) -> Result<(), String> {
    let facts = match asked {
        Ok(facts) if facts.container_words => facts,
        Ok(_) | Err(Outcome::Refused(Refusal::Unsupported)) => {
            return Err(format!(
                "{KIT}: the gateway of TEHAS_ADAPTER_UPSTREAM does not know the words of a container's calls, as one older than this release; upgrade it"
            ));
        }
        Err(why) => {
            return Err(format!(
                "{KIT}: whether the gateway of TEHAS_ADAPTER_UPSTREAM knows the words of a container's calls is not known ({})",
                why.line()
            ));
        }
    };
    let lacks: Vec<String> = stamp::lent(read_only)
        .iter()
        .filter(|(name, level)| !holds(&facts, name, level))
        .map(|(name, level)| format!("{name} {level}"))
        .collect();
    match lacks.is_empty() {
        true => Ok(()),
        false => Err(format!(
            "{KIT}: the App of the gateway lacks {}; {GRANT}",
            lacks.join(", ")
        )),
    }
}

/// Whether a container of `kind` is served a merge at all: a cycle alone, and none
/// on a read-only instance. No other is asked for it. The code host shows the
/// settings of a merge only to a token that may push, which a read-only
/// instance's may not.
fn merges(kind: Kind, read_only: bool) -> bool {
    kind == Kind::Cycle && !read_only
}

/// The ways a merge of the project may take, asked on `sock` as the container's
/// `gh` would ask. It is a read, and it came to the component's interface
/// together with the merge that a cycle may ask.
fn merge_ways(sock: &Path) -> Got<MergeWays> {
    let gone = |_| Outcome::Unavailable {
        why: Passing::Unreachable,
        sent: Sent::No,
    };
    let unread = || Outcome::Unread(Unread::Malformed);
    let ask = wire::Ask {
        port: Port::CodeHost,
        method: "merge-ways".to_string(),
        args: encode(&()).map_err(|_| unread())?,
    };
    let mut stream = UnixStream::connect(sock).map_err(gone)?;
    stream.set_read_timeout(Some(SOCK_WAIT)).map_err(gone)?;
    stream.write_all(&wire::encode(&ask)).map_err(gone)?;
    match wire::read_reply(&mut stream).map_err(|_| unread())? {
        Reply::Answer(item) => decode::<Got<MergeWays>>(&item).map_err(|_| unread())?,
        Reply::Outcome(outcome, _) => Err(outcome),
        _ => Err(unread()),
    }
}

/// Err says why the adapter's component would serve the container's calls less.
/// It gives one answer for a method it does not have and for settings that its
/// token is not shown.
fn component(asked: Got<MergeWays>) -> Result<(), String> {
    match asked {
        Ok(_) => Ok(()),
        Err(Outcome::Refused(Refusal::Unsupported)) => Err(format!(
            "{KIT}: the adapter's component does not say how a cycle may merge, as one made for an older interface, or as where the App may not see the project's merge settings; look at the plugin's release, and that the App has Contents write"
        )),
        Err(why) => Err(format!(
            "{KIT}: whether the adapter's component can merge for a cycle is not known ({})",
            why.line()
        )),
    }
}

/// Whether the App holds `name` at `level` or above.
fn holds(facts: &AppFacts, name: &str, level: &str) -> bool {
    let mut held = facts.grants.iter().filter(|(n, _)| n == name);
    held.any(|(_, have)| have == level || have == "admin" || (level == "read" && have == "write"))
}

/// The line kept for `tehas status`, or taken off.
fn record(home: &Path, line: Option<&str>) {
    let path = Home::new(home).state(State::ContainerGh);
    let Some(line) = line else {
        let _ = fs::remove_file(path);
        return;
    };
    let doc = serde_json::json!({
        "at": tehas_core::time::iso(tehas_core::time::now()),
        "line": line,
    });
    let made = path.parent().map(fs::create_dir_all);
    if let Some(Ok(())) = made {
        let _ = tehas_core::file::write_atomic(
            &path,
            format!("{doc}\n").as_bytes(),
            0o600,
            &tehas_core::file::Temp::Predictable,
        );
    }
}

#[cfg(test)]
mod tests;
