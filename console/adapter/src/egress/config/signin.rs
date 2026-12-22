//! The sign-in's code exchange out through the upstream:
//! `POST /v2/signin/exchange`, the code and the back its whole body and
//! no credential on it, for the App's client secret is the gateway's
//! alone. Its head, dials and cap are the client's, owned beside the
//! mint's. This file owns the answer: the person's token, its end and
//! their account, read as strictly as the mint reads its own.
//!
//! A code is spent by its first exchange: nothing here asks twice, and
//! a failure after the request's first byte is `Sent::Maybe`. No token,
//! code or byte of a body reaches a fault, a line or a `Debug`.

use std::net::IpAddr;
use std::time::{Instant, SystemTime};

use tehas_adapter_api::http::wire::{Cause, Fault, Incoming};
use tehas_ports::{self as p, reach::login_ok, Secret, Sent};

use super::mint::{keys_of, named_as, read, refusal_word, token_of, Number, Word};
use super::{Inner, Upstream};

/// The word of a code the site refused. The other words of this route
/// are failures of the way, `signin` among them: here it is no word of
/// the App's key, as it is on the App's own route.
const REFUSED: &str = "code";

/// What the host asks the upstream to exchange, of the call's stamp.
pub(crate) struct SignIn<'a> {
    pub(crate) request: Option<[u8; 16]>,
    pub(crate) code: &'a Secret,
    pub(crate) back: &'a str,
    pub(crate) resolved: &'a [(String, Vec<IpAddr>)],
    pub(crate) until: SystemTime,
    pub(crate) deadline: Instant,
    pub(crate) answer: u32,
}

/// The exchange's answer as one of its kinds; every other end is a fault
/// of the way, and none keeps the bytes of a refused answer.
#[derive(Debug)]
pub(crate) enum Answer {
    /// The person, and their token with its end.
    Person(p::SignedIn),
    /// The site refused the code.
    Refused,
    /// The gateway does not serve the exchange: it holds no sign-in
    /// client, or the industry beside the host must be upgraded.
    NotYet,
}

impl Upstream {
    pub(crate) fn sign_in(&self, ask: &SignIn<'_>) -> Result<Answer, Fault> {
        let inner = &*self.0;
        if !inner.in_dates() {
            return Err(Fault::Upstream(Sent::No, Cause::CertificateExpired));
        }
        let unread = Fault::Upstream(Sent::Maybe, Cause::Other);
        let answered = match super::send::sign_in_answer(inner, ask) {
            // Past the cap is no answer, as one that cannot be read is.
            Err(Fault::TooLarge) => return Err(unread),
            answered => answered?,
        };
        match refusal_word(&answered.headers).as_deref() {
            Some(REFUSED) => return Ok(Answer::Refused),
            Some(p::APP_REFUSAL_NOT_YET) => return Ok(Answer::NotYet),
            _ => {}
        }
        if let Some(cause) = Cause::named(&answered.headers) {
            return Err(Fault::Upstream(Sent::Maybe, cause));
        }
        person(inner, &answered).map(Answer::Person).ok_or(unread)
    }
}

/// The person of a whole answer: a 200 of exactly the contract's keys,
/// each once, an id above zero and a login of the ports' own rule that
/// is no bot's.
fn person(inner: &Inner, answered: &Incoming) -> Option<p::SignedIn> {
    let Word::Object(top) = read(&answered.body).filter(|_| answered.status == 200)? else {
        return None;
    };
    if !named_as(&keys_of(&top), &["account", "expires_at", "token"]) {
        return None;
    }
    let token = token_of(inner, field(&top, "token"), field(&top, "expires_at"))?;
    let Some(Word::Object(account)) = field(&top, "account") else {
        return None;
    };
    if !named_as(&keys_of(account), &["id", "login"]) {
        return None;
    }
    let (Some(Word::Number(Number::Pos(id))), Some(Word::Text(login))) =
        (field(account, "id"), field(account, "login"))
    else {
        return None;
    };
    if *id == 0 || !login_ok(login) || login.ends_with("[bot]") {
        return None;
    }
    let login = p::Login::new(login.clone());
    let mut account = p::Account::new(p::Realm::CodeHost, login, p::AccountKind::Person);
    account.id = Some(p::AccountId::new(id.to_string()));
    Some(p::SignedIn::new(account, token))
}

/// The value an object gives under `name`.
fn field<'a>(object: &'a [(String, Word)], name: &str) -> Option<&'a Word> {
    object.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}
