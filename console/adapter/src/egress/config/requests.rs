//! The requests that this client sends to an upstream, a gateway: the method and
//! the path of each. A gateway of an older release answers them, so they are
//! frozen for each minor (console/xtask/relied-on.json), and `send` takes them
//! from here alone.

use super::send::SCOPES;
use hyper::Method;
use std::fmt::Display;
use tehas_adapter_api::http::grant::Credential;

/// The methods of a port call.
const METHODS: [Method; 6] = [
    Method::GET,
    Method::HEAD,
    Method::POST,
    Method::PUT,
    Method::PATCH,
    Method::DELETE,
];

/// The method of a port call by its word.
pub(super) fn method(word: &str) -> Option<Method> {
    METHODS.into_iter().find(|m| m.as_str() == word)
}

/// The word of a port call's credential. The credential port's classes are not on
/// the upstream's wire yet: a hop of one is no request this way can form
/// (tehas-app/tehas-factory#5179).
pub(super) fn class(credential: Credential) -> Option<&'static str> {
    match credential {
        Credential::Factory => Some("adapter"),
        Credential::Person => Some("person"),
        Credential::None => Some("none"),
        Credential::App | Credential::Taken => None,
    }
}

/// The path of a port call; `path` begins with its `/`.
pub(super) fn call(class: &str, host: impl Display, path: &str) -> String {
    format!("/v2/{class}/{host}{path}")
}

/// A request the host makes of its own, no port call.
#[derive(Clone, Copy)]
pub(super) enum Own<'a> {
    /// A credential of the scope.
    Mint(&'a str),
    /// What the site says of the App.
    App,
    /// The exchange of a person's sign-in.
    SignIn,
}

impl Own<'_> {
    pub(super) fn method(self) -> Method {
        match self {
            Own::Mint(_) | Own::SignIn => Method::POST,
            Own::App => Method::GET,
        }
    }

    pub(super) fn path(self) -> String {
        match self {
            Own::Mint(scope) => format!("/v2/mint/{scope}"),
            Own::App => "/v2/app".to_string(),
            Own::SignIn => "/v2/signin/exchange".to_string(),
        }
    }

    /// The one after it, so that [`forms`] has each: a new one does not compile
    /// until it stands here.
    fn next(self) -> Option<Self> {
        match self {
            Own::Mint(_) => Some(Own::App),
            Own::App => Some(Own::SignIn),
            Own::SignIn => None,
        }
    }
}

/// Every request in the form of the frozen list, with the words that can stand
/// for its class and its scope.
pub fn forms() -> Vec<String> {
    let path = call("<class>", "<host>", "/<path>");
    let mut out: Vec<String> = METHODS.iter().map(|m| format!("{m} {path}")).collect();
    let own = std::iter::successors(Some(Own::Mint("<scope>")), |o| o.next());
    out.extend(own.map(|o| format!("{} {}", o.method(), o.path())));
    let classes = [
        Credential::Factory,
        Credential::Person,
        Credential::None,
        Credential::App,
        Credential::Taken,
    ];
    let classes = classes.into_iter().filter_map(class);
    out.extend(classes.map(|w| format!("class {w}")));
    out.extend(SCOPES.iter().map(|(word, _)| format!("scope {word}")));
    out.sort();
    out.dedup();
    out
}
