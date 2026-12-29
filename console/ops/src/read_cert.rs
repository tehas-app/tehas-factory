//! `tehas read-cert`: the certificate the read interface shows, and its
//! renewal. What each command does for a person is in
//! console/src/usage/read-cert.txt.
//!
//!   console tehas read-cert show [--json]
//!   console tehas read-cert make [--days N] [--replace] [--json]
//!   console tehas read-cert switch --to <pin> [--json]
//!
//! `current.pem` is served and `next.pem` waits. A reader learns the pin of
//! the waiting one before the switch, so whatever a cut leaves behind, the
//! served certificate is one that the reader trusts. The commands hold no
//! state of their own: each looks at the two files and does what is missing.
//!
//! The private key goes from [`cert::make`] into its file. A [`Cert`], which
//! is all the rest of this module sees, does not hold it, and it is given to
//! no other program.
//!
//! Exit: 0 done; 1 refused or failed; 64 usage; 75 another command holds the
//! folder; 78 no home is named.

mod cert;
pub mod confirm;
#[cfg(test)]
mod tests;

pub use cert::Cert;

use serde::Serialize;
use std::path::Path;
use tehas_core::clock;
use tehas_core::exit;
use tehas_core::file::ReadError;
use tehas_core::home::Home;
use tehas_core::read_folder::{
    LockError, Locked, ReadFile, ReadFolder, Standing, Written, LOCK_WAIT,
};
use tehas_core::time;

const USAGE: &str =
    "usage: tehas read-cert show [--json] | make [--days N] [--replace] [--json] | switch --to <pin> [--json]";
/// The life of a certificate in days, when none is given and at its bounds.
const DAYS: i64 = 90;
const DAYS_LEAST: i64 = 14;
const DAYS_MOST: i64 = 365;
/// A file of one key and one certificate is about 1 KiB.
const FILE_BOUND: u64 = 64 << 10;

/// The exit status and the line that says why.
type Fail = (u8, String);

#[derive(Debug, PartialEq, Eq)]
enum Verb {
    Show,
    Make { days: i64, replace: bool },
    Switch { to: String },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Ask {
    verb: Verb,
    json: bool,
}

/// The words of the command, or 64 with the reason and the usage.
pub fn words(given: &[String]) -> Result<Ask, u8> {
    parse(given).map_err(|why| {
        if !why.is_empty() {
            eprintln!("tehas read-cert: {why}");
        }
        eprintln!("{USAGE}");
        exit::USAGE
    })
}

fn parse(given: &[String]) -> Result<Ask, String> {
    let (verb, rest) = given.split_first().ok_or("")?;
    let (mut json, mut replace, mut days, mut to) = (false, false, None, None);
    let mut rest = rest.iter();
    while let Some(word) = rest.next() {
        let again = match (verb.as_str(), word.as_str()) {
            (_, "--json") => std::mem::replace(&mut json, true),
            ("make", "--replace") => std::mem::replace(&mut replace, true),
            ("make", "--days") => days.replace(a_life(rest.next())?).is_some(),
            ("switch", "--to") => to.replace(a_pin(rest.next())?).is_some(),
            _ => return Err(String::new()),
        };
        if again {
            return Err(format!("{word} is given twice"));
        }
    }
    let verb = match verb.as_str() {
        "show" => Verb::Show,
        "make" => Verb::Make {
            days: days.unwrap_or(DAYS),
            replace,
        },
        "switch" => Verb::Switch { to: to.ok_or("")? },
        _ => return Err(String::new()),
    };
    Ok(Ask { verb, json })
}

fn a_life(word: Option<&String>) -> Result<i64, String> {
    word.filter(|w| w.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|w| w.parse().ok())
        .filter(|days| (DAYS_LEAST..=DAYS_MOST).contains(days))
        .ok_or_else(|| format!("--days is a number from {DAYS_LEAST} to {DAYS_MOST}"))
}

fn a_pin(word: Option<&String>) -> Result<String, String> {
    word.filter(|w| w.len() == 64 && w.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')))
        .cloned()
        .ok_or_else(|| "--to is a pin: 64 lower-case hexadecimal digits".to_string())
}

pub fn main(given: &[String]) -> u8 {
    let ask = match words(given) {
        Ok(ask) => ask,
        Err(rc) => return rc,
    };
    let Some(home) = Home::of_host() else {
        eprintln!("tehas read-cert: neither TEHAS_HOME nor HOME is set");
        return exit::SETTINGS;
    };
    match run(
        &ReadFolder::of(&home),
        &ask,
        time::now(),
        clock::synchronised,
    ) {
        // The answer is a certificate or a pin and never a key, so what was
        // done stands though nobody read it: each command gives it again.
        Ok(text) => {
            let rc = tehas_core::out::print(&format!("{text}\n"));
            if rc == exit::FAILED {
                eprintln!("tehas read-cert: the answer could not be written");
            }
            rc
        }
        Err((rc, why)) => {
            eprintln!("tehas read-cert: {why}");
            rc
        }
    }
}

/// What the command prints. `synchronised` says whether the system trusts its
/// clock, and `show` alone asks it.
fn run(
    folder: &ReadFolder,
    ask: &Ask,
    now: i64,
    synchronised: fn() -> bool,
) -> Result<String, Fail> {
    Ok(match &ask.verb {
        Verb::Show => {
            let held = served(folder)?;
            let state = State::of(folder, now, synchronised());
            if ask.json {
                line(&ShowObject {
                    api: 1,
                    now: time::iso(now),
                    state: StateObject::of(&state),
                    current: held.current.cert().map(CertObject::of),
                    next: held.next.cert().map(CertObject::of),
                })?
            } else {
                person(&held, &state, now)
            }
        }
        Verb::Make { days, replace } => {
            let locked = lock(folder)?;
            let made = make(&locked, *days, *replace, now)?;
            if ask.json {
                line(&MakeObject {
                    api: 1,
                    r#as: match made.file {
                        ReadFile::Current => "current",
                        _ => "next",
                    },
                    new: made.new,
                    cert: CertObject::of(&made.cert),
                })?
            } else {
                made_line(&made, now)
            }
        }
        Verb::Switch { to } => {
            let locked = lock(folder)?;
            let switched = switch(&locked, to)?;
            if ask.json {
                line(&SwitchObject {
                    api: 1,
                    switched,
                    pin: to,
                })?
            } else if switched {
                format!("switched: the read interface shows {to} from now on")
            } else {
                format!("nothing to do: {to} is the current certificate already")
            }
        }
    })
}

fn lock(folder: &ReadFolder) -> Result<Locked<'_>, Fail> {
    folder.lock(LOCK_WAIT).map_err(|e| match e {
        LockError::Busy => (
            exit::read::BUSY,
            "another command is changing the read interface's files: try again".to_string(),
        ),
        LockError::Io(e) => (
            exit::FAILED,
            format!("could not lock the read interface's files: {e}"),
        ),
    })
}

/// One of the two files.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Slot {
    Absent,
    /// It is there and no server could use it.
    Broken,
    Holds(Cert),
}

impl Slot {
    fn cert(&self) -> Option<&Cert> {
        match self {
            Slot::Holds(cert) => Some(cert),
            Slot::Absent | Slot::Broken => None,
        }
    }
}

/// The two files as they stand.
struct Files {
    current: Slot,
    next: Slot,
}

fn slot(folder: &ReadFolder, file: ReadFile) -> Result<Slot, Fail> {
    match folder.read(file, FILE_BOUND) {
        Ok(None) => Ok(Slot::Absent),
        Ok(Some(bytes)) => Ok(cert::read(&bytes).map_or(Slot::Broken, Slot::Holds)),
        Err(ReadError::Io(e)) => Err((
            exit::FAILED,
            format!("could not read {}: {e}", folder.path(file).display()),
        )),
        Err(_) => Ok(Slot::Broken),
    }
}

/// `next` is read first. `show` holds no lock, and a switch between the two
/// reads then shows the new certificate in both places; the other way round it
/// would show it in neither, and a reader would drop the pin that is served.
fn files_by(mut slot: impl FnMut(ReadFile) -> Result<Slot, Fail>) -> Result<Files, Fail> {
    let next = slot(ReadFile::Next)?;
    let current = slot(ReadFile::Current)?;
    let twice = next.cert().is_some() && next == current;
    Ok(Files {
        next: if twice { Slot::Absent } else { next },
        current,
    })
}

fn files(folder: &ReadFolder) -> Result<Files, Fail> {
    files_by(|file| slot(folder, file))
}

/// The two files for `show`, which readers compare their pins with. One that
/// cannot be used as the served certificate is an error and not an empty
/// place, or every reader would drop the pin it holds.
fn served(folder: &ReadFolder) -> Result<Files, Fail> {
    let held = files(folder)?;
    if held.current == Slot::Broken {
        return Err((
            exit::FAILED,
            format!(
                "{} is no private key with its certificate: put it back, or make a new one (tehas read-cert make) and switch to it",
                folder.path(ReadFile::Current).display()
            ),
        ));
    }
    Ok(held)
}

/// Whether the server would open its port on this folder, judged by the rule
/// of its start. Nothing is written: a fresh time would hide an old state.
pub(crate) struct State {
    standing: Standing,
    written: Written,
}

impl State {
    pub(crate) fn of(folder: &ReadFolder, now: i64, synchronised: bool) -> State {
        State {
            standing: folder.standing(now, synchronised),
            written: folder.written(),
        }
    }

    pub(crate) fn standing(&self) -> Standing {
        self.standing
    }

    fn at(&self) -> Option<i64> {
        match self.written {
            Written::At(t) => Some(t),
            Written::Never | Written::Unreadable => None,
        }
    }

    /// Why the port would stay shut and what a person does about it.
    pub(crate) fn shut(&self) -> Option<String> {
        let at = self.at().map(time::iso).unwrap_or_default();
        let why =
            match self.standing {
                Standing::Good | Standing::New => return None,
                Standing::Clock => return Some(
                    "stays shut until the system says that its clock is synchronised (timedatectl)"
                        .to_string(),
                ),
                Standing::Old => format!("the last written time is {at}, more than an hour ago"),
                Standing::Ahead => format!("the last written time is {at}, which is still to come"),
                Standing::Missing => "there is no written time that can be read".to_string(),
            };
        Some(format!(
            "stays shut: {why}. A person who knows that this machine was only stopped says so: tehas read confirm. After a restore or a copy the steps in tehas help read-cert come first"
        ))
    }
}

/// Why the port is shut by the rule of the server's start: the state of `home`
/// may be an old one, or the system does not call its clock synchronised and
/// nothing was compared.
pub fn shut_port(home: &Path, now: i64, synchronised: bool) -> Option<String> {
    let state = State::of(&ReadFolder::of(&Home::new(home)), now, synchronised);
    state.shut().map(|why| format!("the port {why}"))
}

/// What `make` gives.
struct Made {
    cert: Cert,
    /// Which file it is in.
    file: ReadFile,
    /// Made by this run, and not given again.
    new: bool,
}

/// The first certificate, or the one that waits for the switch. A waiting one
/// is given again, so a renewal that was cut off goes on with the pin that
/// readers may know already. One past half its life is replaced, because
/// readers would soon refuse it.
///
/// With `replace` no waiting one is left, whichever place the new one takes:
/// its private key may be the one that was lost.
fn make(locked: &Locked, days: i64, replace: bool, now: i64) -> Result<Made, Fail> {
    let folder = locked.folder();
    let held = files(folder)?;
    let file = match held.current {
        Slot::Absent => ReadFile::Current,
        _ => ReadFile::Next,
    };
    let waits = held.next != Slot::Absent;
    if let (ReadFile::Next, false, Slot::Holds(cert)) = (file, replace, held.next) {
        if cert.young(now) {
            return Ok(Made {
                cert,
                file,
                new: false,
            });
        }
    }
    let failed = |why| (exit::FAILED, why);
    let bytes = cert::make(now, days).map_err(failed)?;
    let cert = cert::read(&bytes)
        .ok_or_else(|| failed("the certificate that was made does not read".to_string()))?;
    // Over the waiting one and then into the empty place, so a cut or a full
    // disk leaves the old one or the new one there and never both.
    let over = replace && file == ReadFile::Current && waits;
    locked
        .first_alive(now)
        .and_then(|_| {
            if !over {
                return locked.write(file, &bytes);
            }
            locked.write(ReadFile::Next, &bytes)?;
            locked.rename(ReadFile::Next, file)
        })
        .map_err(|e| {
            let path = folder.path(file);
            failed(format!("could not write {}: {e}", path.display()))
        })?;
    Ok(Made {
        cert,
        file,
        new: true,
    })
}

/// The first certificate, for the start of the server: made when there is none
/// and none waits, as `make` makes it. Its pin when it was made now.
///
/// One that is there and cannot be used stays as it is, and so does one that
/// waits without a current one: a new one in its place would lock the readers
/// out without a word. The status is the server's: 1 when a new start may mend
/// it, a lock that is held among that, and 78 when not.
pub(crate) fn first(folder: &ReadFolder, now: i64) -> Result<Option<String>, Fail> {
    let locked = lock(folder).map_err(|(_, why)| (exit::FAILED, why))?;
    // A new start mends neither a file that cannot be read nor a broken one.
    let shut = |why| (exit::SETTINGS, format!("the port stays shut: {why}"));
    let held = files(folder).map_err(|(_, why)| shut(why))?;
    let current = folder.path(ReadFile::Current);
    match (held.current, held.next) {
        (Slot::Holds(_), _) => Ok(None),
        (Slot::Absent, Slot::Absent) => {
            make(&locked, DAYS, false, now).map(|made| Some(made.cert.pin))
        }
        (Slot::Broken, _) => Err(shut(format!(
            "{} is no private key with its certificate, and a new one in its place would lock the readers out. Put it back, or make a new one (tehas read-cert make), give its pin to each reader and switch to it",
            current.display()
        ))),
        (Slot::Absent, Slot::Broken) => Err(shut(no_use(folder))),
        (Slot::Absent, Slot::Holds(_)) => Err(shut(format!(
            "there is no {}, though a certificate waits. Switch to that one (tehas read-cert show has its pin), or make a new one (tehas read-cert make --replace) and give its pin to each reader",
            current.display()
        ))),
    }
}

/// That no certificate is served and the one that waits cannot be.
fn no_use(folder: &ReadFolder) -> String {
    format!(
        "there is no {}, and {} is no private key with its certificate. Make a new one (tehas read-cert make --replace) and give its pin to each reader",
        folder.path(ReadFile::Current).display(),
        folder.path(ReadFile::Next).display()
    )
}

/// Whether the waiting certificate became the current one; false when `to` is
/// current already.
fn switch(locked: &Locked, to: &str) -> Result<bool, Fail> {
    let folder = locked.folder();
    let held = files(folder)?;
    let is = |slot: &Slot| slot.cert().is_some_and(|c| c.pin == to);
    if is(&held.current) {
        return Ok(false);
    }
    let failed = |why| (exit::FAILED, why);
    if !is(&held.next) {
        return Err(failed(
            "no waiting certificate has this pin, nothing was changed: tehas read-cert show gives the pins"
                .to_string(),
        ));
    }
    locked
        .rename(ReadFile::Next, ReadFile::Current)
        .map_err(|e| {
            let path = folder.path(ReadFile::Next);
            failed(format!("could not rename {}: {e}", path.display()))
        })?;
    Ok(true)
}

/// A certificate as every object holds it.
#[derive(Serialize)]
struct CertObject<'a> {
    pin: &'a str,
    made: String,
    ends: String,
    certificate: &'a str,
}

impl<'a> CertObject<'a> {
    fn of(cert: &'a Cert) -> CertObject<'a> {
        CertObject {
            pin: &cert.pin,
            made: time::iso(cert.made),
            ends: time::iso(cert.ends),
            certificate: &cert.text,
        }
    }
}

#[derive(Serialize)]
struct StateObject {
    word: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    written: Option<String>,
}

impl StateObject {
    fn of(state: &State) -> StateObject {
        StateObject {
            word: state.standing.word(),
            written: state.at().map(time::iso),
        }
    }
}

/// api/read-cert-show.schema.json.
#[derive(Serialize)]
struct ShowObject<'a> {
    api: u8,
    now: String,
    state: StateObject,
    #[serde(skip_serializing_if = "Option::is_none")]
    current: Option<CertObject<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next: Option<CertObject<'a>>,
}

/// api/read-cert-make.schema.json.
#[derive(Serialize)]
struct MakeObject<'a> {
    api: u8,
    r#as: &'a str,
    new: bool,
    #[serde(flatten)]
    cert: CertObject<'a>,
}

/// api/read-cert-switch.schema.json.
#[derive(Serialize)]
struct SwitchObject<'a> {
    api: u8,
    switched: bool,
    pin: &'a str,
}

fn line(object: &impl Serialize) -> Result<String, Fail> {
    serde_json::to_string(object).map_err(|e| (exit::FAILED, format!("could not print: {e}")))
}

/// `show` for a person.
fn person(held: &Files, state: &State, now: i64) -> String {
    let mut out = format!("now      {}", time::iso(now));
    if let Some(why) = state.shut() {
        out.push_str(&format!("\nport     {why}"));
    }
    for (name, slot) in [("current", &held.current), ("next", &held.next)] {
        let said = match slot {
            Slot::Holds(c) => format!(
                "{}\n         made {}, {} {}\n{}",
                c.pin,
                time::iso(c.made),
                if c.ended(now) { "ended" } else { "ends" },
                time::iso(c.ends),
                c.text.trim_end()
            ),
            Slot::Absent => "none".to_string(),
            Slot::Broken => "cannot be used: tehas read-cert make replaces it".to_string(),
        };
        out.push_str(&format!("\n{name:<8} {said}"));
    }
    out
}

fn made_line(made: &Made, now: i64) -> String {
    let pin = &made.cert.pin;
    let what = if made.new { "made" } else { "waiting already" };
    let days = (made.cert.ends - now) / 86_400;
    let then = match made.file {
        ReadFile::Current => {
            "It is the current certificate: give the pin to each reader.".to_string()
        }
        _ => format!("Give the pin to each reader, then: tehas read-cert switch --to {pin}"),
    };
    format!(
        "{what}: {pin}\nends {}, in {days} days\n{then}",
        time::iso(made.cert.ends)
    )
}

/// What the health file says of the served certificate.
#[derive(Debug, PartialEq, Eq)]
pub struct Health {
    /// When it ends, Unix seconds; None when there is none to read.
    pub ends: Option<i64>,
    /// Why a person should look. Never a reason to call the factory failed:
    /// it takes work without a reader.
    pub reason: Option<String>,
}

/// The served certificate of `home` at `now`. The warning comes when a fifth
/// of the life is left; a reader renews at a third, so a renewal that goes
/// well never shows.
pub fn health(home: &Path, now: i64) -> Health {
    let slot = match slot(&ReadFolder::of(&Home::new(home)), ReadFile::Current) {
        Ok(slot) => slot,
        Err((_, why)) => {
            return Health {
                ends: None,
                reason: Some(why),
            }
        }
    };
    let ends = slot.cert().map(|c| c.ends);
    let reason = match &slot {
        Slot::Absent => Some("there is no certificate: run tehas read-cert make".to_string()),
        Slot::Broken => Some(
            "the certificate's file cannot be used: run tehas read-cert make and switch to the new one"
                .to_string(),
        ),
        Slot::Holds(c) if c.ended(now) => Some(format!(
            "the certificate ended at {} and readers refuse it: renew it (tehas help read-cert)",
            time::iso(c.ends)
        )),
        Slot::Holds(c) if c.at_most(5, now) => Some(format!(
            "the certificate ends at {}: renew it (tehas help read-cert)",
            time::iso(c.ends)
        )),
        Slot::Holds(_) => None,
    };
    Health { ends, reason }
}

/// The first certificate of `home`, made at `now`, for the tests of others.
#[cfg(test)]
pub fn plant(home: &Path, now: i64) {
    let folder = ReadFolder::of(&Home::new(home));
    make(&lock(&folder).unwrap(), DAYS, false, now).unwrap();
}

/// The time that the server of `home` writes while it runs, for the tests of
/// others.
#[cfg(test)]
pub fn run_at(home: &Path, now: i64) {
    let folder = ReadFolder::of(&Home::new(home));
    let text = tehas_core::read_folder::alive_text(now);
    let locked = lock(&folder).unwrap();
    locked.write(ReadFile::Alive, text.as_bytes()).unwrap();
}
