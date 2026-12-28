//! The plugins' gate, `tehas-plugin-gate` (docs/specs/2026-11-21-plugins-web.md):
//! the one program that answers a plugin's names. It serves a plugin's view,
//! its kit, its actions and its hooks' findings, each only to a person GitHub
//! says has access to the factory's repository, and the sign-in at
//! `plugins.<domain>`.
//!
//! [`Gate::answer`] makes every answer from a request and the time; the
//! listener in [`serve`] only reads and writes. Every answer carries the
//! headers of [`base`], whatever it is. A read of a file under a version's
//! path ([`path::public`]), or of a file of a view with no version at its
//! plain path, needs no session, and its answer is shared with any origin,
//! so a view's opaque frame can load its modules.

pub mod auth;
pub mod catalog;
pub mod csp;
/// The cases of which entry runs, built only at the vetted seam, and the
/// code host read that gives them their one immutable id (plugin spec
/// 2.0.0, part 4.1; tehas-app/tehas-factory#4497).
pub mod entries;
pub mod frame;
/// What the gate asks GitHub, and the access check it shares with a call.
pub use tehas_core::access as github;
pub mod http;
pub mod page;
pub mod path;
pub mod ports;

use auth::{Memory, Session, Site};
use catalog::Catalog;
use github::{AccessSource, Level};
use http::{Body, Request, Response};
use path::Route;
use serde_json::json;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tehas_core::plugin::adapter_label;
use tehas_ports::{Account, Got, Identity, Outcome, SignInCode, Unread, WebLink};

/// A press within this many seconds of the plugin's last is 429.
pub const PRESS_GAP: u64 = 10 * 60;
/// The largest page of the kit the gate serves; a page of a view is held
/// to [`csp::PAGE_KEPT`].
pub const PAGE_MAX: u64 = 8 << 20;
/// The largest verdict kept for a hook.
pub const VERDICT_MAX: u64 = 64 * 1024;
/// The answer to a name that is none of the settings' names, as the edge
/// router says it for a name no plugin can have.
pub const NO_PLUGIN: &str = "No plugin is set at this address.\n";
/// The import map of a 2.x view's pages: compiled JSX imports Solid's
/// helpers from `@solidjs/web` and the author's names from `solid-js`, and
/// both are the kit's one library (docs/specs/2026-11-25-plugins-operator-floating.md,
/// part 6, "JSX").
/// A refresh keeps a page's policy with this map; the gate serves the
/// page with [`kit_map`] of the kit's version in its place.
pub const KIT_MAP: &str =
    r#"{"imports":{"@solidjs/web":"/_kit/vendor/solid.js","solid-js":"/_kit/vendor/solid.js"}}"#;

/// The import map of a 2.x view's pages with the kit at `version`, so a
/// factory's update that changes the kit changes its paths too.
fn kit_map(version: &str) -> String {
    KIT_MAP.replace("/_kit/", &format!("/_kit/_v/{version}/"))
}

/// `Cache-Control` of a file under a version's path: its bytes never
/// change at that path. Still private: only the person's browser keeps it.
const IMMUTABLE: &str = "private, max-age=31536000, immutable";

/// The version of the kit whose MANIFEST reads `manifest`: the start of
/// its sha256. The MANIFEST names each file's sha256, so it changes when
/// any file of the kit does.
fn kit_version(manifest: &[u8]) -> String {
    tehas_core::sum::sha256_hex(manifest)[..path::VERSION_LEN].to_string()
}
/// The edge name of the sign-in.
const SIGNIN: &str = "plugins";

/// The address GitHub sends a finished sign-in back to: the gate's own
/// `/_auth/callback` on the sign-in's name. The gate's wiring gives it to
/// the adapter's client for people, which carries it in the sign-in link.
pub fn signin_callback(domain: &str, one_level: bool) -> String {
    format!(
        "https://{}/_auth/callback",
        tehas_core::settings::edge_name(SIGNIN, domain, one_level)
    )
}

/// What a press came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Press {
    Asked,
    Running,
    /// The refresh could not be asked, in the gate's words.
    Failed(String),
}

/// Asks for a plugin's refresh. No runner is left since the 1.x run path
/// went (#3312): the gate's program wires one that refuses every press.
pub trait Refresh: Send + Sync {
    fn ask(&self, plugin: &str, action: &str, login: &str) -> Press;
}

/// The settings the gate is given.
#[derive(Debug, Clone)]
pub struct Settings {
    /// TEHAS_DOMAIN.
    pub domain: String,
    /// TEHAS_EDGE_ONE_LEVEL.
    pub one_level: bool,
    /// The names of TEHAS_PLUGINS.
    pub plugins: Vec<String>,
    /// TEHAS_PLUGIN_ACCESS.
    pub access: Level,
    /// TEHAS_HOME.
    pub home: PathBuf,
}

/// Makes the handle of the sign-in: the adapter's `Identity` of the
/// factory's own account. The wiring hands the adapter's site; a test
/// clones its fake.
pub trait Signins: Send + Sync {
    fn handle(&self) -> Got<Box<dyn Identity + Send>>;
}

/// The sign-in's exchange on the credential port: the one call the gate
/// has on it, `signed_in`, on the gate's own socket, and the entry's own
/// sign-in link that leads to it (10.1, 3.12). The gate opens no
/// connection of its own to a provider and asks no other call of the
/// port. The token the exchange hands back is dropped at the seam: the
/// account alone crosses it, and a session keeps no token. The gate's
/// program implements this over the adapter's caller; a test hands a
/// fake.
pub trait Exchange: Send + Sync {
    /// The entry's sign-in page, rendered by core from the reach the
    /// entry ships, for this flow's `state` and the caller's own
    /// callback `back`: never a value taken from a request (3.13).
    fn link(&self, state: &str, back: &str) -> Got<WebLink>;
    /// The person behind a finished sign-in's code, as the credential
    /// port's `signed_in` answers it with the caller's callback `back`.
    fn person(&self, code: &SignInCode, back: &WebLink) -> Got<Account>;
}

pub struct Gate {
    settings: Settings,
    github: Box<dyn AccessSource>,
    catalog: Box<dyn Catalog>,
    refresh: Box<dyn Refresh>,
    /// The sign-in's exchange on the credential port. None: the entry
    /// names no reach, so no exchange is wired and the sign-in steps
    /// keep the answer of the cut: no one is signed in by a gate with no
    /// exchange. The release's shipped entry names its reach, so a gate
    /// of the release is wired.
    exchange: Option<Box<dyn Exchange>>,
    memory: Mutex<Memory>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The headers of every answer, and never an `Access-Control-*` one but
/// those [`shared`] sets.
/// `Cache-Control` is `private, no-store` but for a file of a version's
/// path, which its route set to [`IMMUTABLE`].
pub fn base(r: &mut Response, dashboard: &str) {
    r.headers
        .retain(|(k, _)| !k.to_ascii_lowercase().starts_with("access-control-"));
    if r.header("Cache-Control") != Some(IMMUTABLE) {
        r.set("Cache-Control", "private, no-store");
    }
    r.set("Vary", "Cookie");
    r.set("Cross-Origin-Resource-Policy", "same-origin");
    r.set("X-Content-Type-Options", "nosniff");
    r.set("Referrer-Policy", "no-referrer");
    r.set("Permissions-Policy", csp::PERMISSIONS);
    if r.header("Content-Security-Policy").is_none() {
        r.set("Content-Security-Policy", &csp::file_policy(dashboard));
    }
}

/// The headers of an answer under a version's path, which needs no
/// session: any origin may read it, a view's opaque frame among them, and
/// no credential goes with it. It does not vary by the cookie, which the
/// gate did not read for it.
fn shared(r: &mut Response) {
    r.set("Access-Control-Allow-Origin", "*");
    r.set("Cross-Origin-Resource-Policy", "cross-origin");
    r.headers.retain(|(k, _)| !k.eq_ignore_ascii_case("Vary"));
}

/// The content type of a file of a view or the kit, by its name.
pub fn kind(name: &str) -> &'static str {
    let ext = name
        .rsplit_once('.')
        .map_or("", |(_, e)| e)
        .to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" | "map" => "application/json",
        "txt" | "md" => "text/plain; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn is_html(name: &str) -> bool {
    kind(name).starts_with("text/html")
}

/// The error page in place of a plugin's page that is refused, and why.
fn refused(why: &str) -> Response {
    Response::with(
        500,
        "text/html; charset=utf-8",
        page::refusal(
            "This page is refused",
            &format!("The plugin's page is not served: {why}."),
        ),
    )
}

/// The sign-in's answer to a name that is not pinned, is turned off or is
/// not ready: the names are public in `live/plugins.json`, so the cause is
/// said.
fn not_served() -> Response {
    Response::with(
        404,
        "text/html; charset=utf-8",
        page::refusal(
            "No such plugin",
            "No plugin of that name is served here. A sign-in starts from the view of a plugin that is pinned, turned on and ready on this host.",
        ),
    )
}

/// A page with the policy `policy`.
fn document(status: u16, bytes: Vec<u8>, policy: &str) -> Response {
    let mut r = Response::with(status, "text/html; charset=utf-8", bytes);
    r.set("Content-Security-Policy", policy);
    r.set("Cross-Origin-Opener-Policy", csp::OPENER);
    r
}

/// The answer to a path of a version that is not the installed one: never
/// another version's bytes, so a page loaded before an update fails where
/// it can be seen.
fn gone() -> Response {
    Response::with(
        404,
        "text/html; charset=utf-8",
        page::refusal(
            "This version is gone",
            "The page asked for a file of a version that is no longer installed. Reload the page.",
        ),
    )
}

/// A file served at a version's path: sent immutable, but a page, whose
/// import map and policy the gate makes on each request.
fn immutable(mut r: Response) -> Response {
    let page = r
        .header("Content-Type")
        .is_some_and(|k| k.starts_with("text/html"));
    if r.status == 200 && !page {
        r.set("Cache-Control", IMMUTABLE);
    }
    r
}

/// A request's target as its path and its query, `?` and all.
fn split_target(target: &str) -> (&str, String) {
    match target.split_once('?') {
        Some((p, q)) => (p, format!("?{q}")),
        None => (target, String::new()),
    }
}

fn see(location: &str) -> Response {
    let mut r = Response::empty(303);
    r.set("Location", location);
    r
}

/// The fetch metadata of a request.
struct Fetch<'a> {
    mode: Option<&'a str>,
    site: Option<&'a str>,
    origin: Option<&'a str>,
}

impl Fetch<'_> {
    fn navigation(&self) -> bool {
        self.mode == Some("navigate")
    }
}

impl Gate {
    pub fn new(
        settings: Settings,
        github: Box<dyn AccessSource>,
        catalog: Box<dyn Catalog>,
        refresh: Box<dyn Refresh>,
    ) -> Gate {
        Gate {
            settings,
            github,
            catalog,
            refresh,
            exchange: None,
            memory: Mutex::new(Memory::default()),
        }
    }

    /// As [`Gate::new`], with the sign-in's exchange on the credential
    /// port: the pass sends the browser to the entry's own sign-in page,
    /// and the callback trades the person's code with the one
    /// `signed_in` call on the gate's own socket.
    pub fn wired(
        settings: Settings,
        github: Box<dyn AccessSource>,
        catalog: Box<dyn Catalog>,
        refresh: Box<dyn Refresh>,
        exchange: Box<dyn Exchange>,
    ) -> Gate {
        Gate {
            exchange: Some(exchange),
            ..Gate::new(settings, github, catalog, refresh)
        }
    }

    pub fn dashboard(&self) -> String {
        format!("https://{}", self.settings.domain)
    }

    fn name_of(&self, label: &str) -> String {
        tehas_core::settings::edge_name(label, &self.settings.domain, self.settings.one_level)
    }

    /// The name of a plugin's view.
    pub fn plugin_host(&self, plugin: &str) -> String {
        self.name_of(&format!("plugin-{plugin}"))
    }

    /// The name of the sign-in.
    pub fn signin_host(&self) -> String {
        self.name_of(SIGNIN)
    }

    /// The site of a whole `Host`, against the names the settings make.
    fn site(&self, host: &str) -> Option<Site> {
        if host == self.signin_host() {
            return Some(Site::SignIn);
        }
        self.settings
            .plugins
            .iter()
            .find(|p| self.plugin_host(p) == host)
            .map(|p| Site::Plugin(p.clone()))
    }

    fn host_of(&self, site: &Site) -> String {
        match site {
            Site::SignIn => self.signin_host(),
            Site::Plugin(p) => self.plugin_host(p),
        }
    }

    /// Whether the route of `req` takes a body: a press, and a sign-out on
    /// any name. No other request's body is read.
    pub fn takes_body(&self, req: &Request) -> bool {
        let (Some(p), Ok(Some(host))) = (path::normalise(&req.target), req.one("Host")) else {
            return false;
        };
        if req.method != "POST" {
            return false;
        }
        match self.site(&host.to_ascii_lowercase()) {
            Some(Site::SignIn) => p.0 == ["_signout"],
            Some(Site::Plugin(_)) => matches!(path::route(&p), Route::Action(_) | Route::Signout),
            None => false,
        }
    }

    /// The answer to `req` at `now`, in seconds.
    pub fn answer(&self, req: &Request, now: u64) -> Response {
        let dashboard = self.dashboard();
        let public = self.public(req);
        let mut r = self.route(req, public, now);
        if r.header("Content-Type")
            .is_some_and(|k| k.starts_with("text/html"))
            && r.header("Content-Security-Policy").is_none()
        {
            // The gate's own page: its blocks are the gate's, known
            // without a read. A cookie the route set rides the page.
            let mut kept = std::mem::take(&mut r.headers);
            kept.retain(|(k, _)| k.eq_ignore_ascii_case("Set-Cookie"));
            let bytes = r.bytes();
            r = document(r.status, bytes, &csp::policy(&page::blocks(), &dashboard));
            r.headers.extend(kept);
        }
        base(&mut r, &dashboard);
        // What is not served is not shared: an error, an upgrade among them,
        // keeps the guarded headers.
        if public && r.status < 400 {
            shared(&mut r);
        }
        r
    }

    /// Whether `req` reads a file anyone may read: a GET or HEAD, as it
    /// was sent, of a file under a version's path of a plugin's name, or a
    /// file of a view with no version at its plain path ([`Gate::own_file`]).
    fn public(&self, req: &Request) -> bool {
        let Ok(Some(h)) = req.one("Host") else {
            return false;
        };
        let Some(Site::Plugin(name)) = self.site(&h.to_ascii_lowercase()) else {
            return false;
        };
        if !matches!(req.method.as_str(), "GET" | "HEAD") {
            return false;
        }
        if path::public(&req.target) {
            return true;
        }
        match path::sent(&req.target).map(|p| path::route(&p)) {
            Some(Route::File(segs)) => self.own_file(&name, &segs),
            _ => false,
        }
    }

    /// Whether `segs` is a file of the view of `name` at its plain path
    /// that anyone may read: the view has no version, so its page's
    /// relative files are fetched there from its opaque frame; the view
    /// covers the path; and it is a file that is not a page, never a
    /// folder or a link. A page keeps the session.
    fn own_file(&self, name: &str, segs: &[String]) -> bool {
        let Some(facts) = self.catalog.facts(name) else {
            return false;
        };
        if !facts.view || facts.version.is_some() || !catalog::covered(&facts.paths, segs) {
            return false;
        }
        let Some(last) = segs.last() else {
            return false;
        };
        !is_html(last) && self.in_view(name, segs).is_some_and(|(_, m)| m.is_file())
    }

    /// The entry at `segs` in the view of `name`, and what it is, reached
    /// through no link: None when any segment on the way is a link or is
    /// not there. The one walk of the view's files, for a read and for
    /// whether anyone may read it.
    fn in_view(&self, name: &str, segs: &[String]) -> Option<(PathBuf, std::fs::Metadata)> {
        let mut at = catalog::dir(&self.settings.home, name).join("view");
        for s in segs {
            at.push(s);
            if std::fs::symlink_metadata(&at)
                .ok()?
                .file_type()
                .is_symlink()
            {
                return None;
            }
        }
        let meta = std::fs::symlink_metadata(&at).ok()?;
        Some((at, meta))
    }

    fn route(&self, req: &Request, public: bool, now: u64) -> Response {
        let one = |name: &str| req.one(name);
        let (Ok(host), Ok(mode), Ok(site), Ok(origin)) = (
            one("Host"),
            one("Sec-Fetch-Mode"),
            one("Sec-Fetch-Site"),
            one("Origin"),
        ) else {
            return Response::empty(400);
        };
        let Some(at) = host.and_then(|h| self.site(&h.to_ascii_lowercase())) else {
            return Response::with(
                404,
                "text/plain; charset=utf-8",
                NO_PLUGIN.as_bytes().to_vec(),
            );
        };
        if req.method == "OPTIONS" {
            return Response::empty(403);
        }
        if !matches!(req.method.as_str(), "GET" | "HEAD" | "POST") {
            return Response::empty(405);
        }
        let fetch = Fetch { mode, site, origin };
        let own = format!("https://{}", self.host_of(&at));
        if !fetch.navigation() && fetch.site != Some("same-origin") && !public {
            return Response::empty(403);
        }
        if req.method == "POST"
            && (fetch.origin != Some(own.as_str()) || fetch.site != Some("same-origin"))
        {
            return Response::empty(403);
        }
        // The one WebSocket path, `/_relay/<id>` and `/_console/<id>`, joins
        // here once it is built, under the rules above and a session.
        if req.has("Upgrade") {
            return Response::empty(404);
        }
        let Some(p) = path::normalise(&req.target) else {
            return Response::empty(404);
        };
        match at {
            Site::SignIn => self.signin(req, &p, now),
            Site::Plugin(name) => self.plugin(req, &name, &p, &fetch, public, now),
        }
    }

    // --- Who gets in ------------------------------------------------------

    /// Whether `person` has access now: the account GitHub names for the
    /// login must be the sign-in's, id compared whole. An account with no
    /// id is refused before any ask, and so is a GitHub that could not say,
    /// which is an error, not a no.
    fn access(&self, person: &Account) -> Got<bool> {
        let id = person
            .id
            .as_ref()
            .ok_or(Outcome::Unread(Unread::Malformed))?;
        let v = github::check(
            self.github.as_ref(),
            self.settings.access,
            person.login.as_str(),
            Some(id),
        )?;
        eprintln!("tehas-plugin-gate: {}", v.said);
        Ok(v.user.is_some())
    }

    /// The live session of the request's cookie on `site`, checked again if
    /// its last check is older than 10 minutes, or now with `fresh`. Ok(None):
    /// no session. Err: GitHub could not say.
    fn session(&self, req: &Request, site: &Site, fresh: bool, now: u64) -> Got<Option<Session>> {
        let Some(id) = auth::cookie(&req.headers, auth::SESSION) else {
            return Ok(None);
        };
        let Some(s) = lock(&self.memory).session(&id, site, now) else {
            return Ok(None);
        };
        if !fresh && now.saturating_sub(s.checked) < auth::CHECK {
            return Ok(Some(s));
        }
        if self.access(&s.person)? {
            lock(&self.memory).checked(&s.person, now);
            Ok(Some(s))
        } else {
            lock(&self.memory).end(&s.person);
            Ok(None)
        }
    }

    fn access_refusal(&self) -> Response {
        let who = adapter_label();
        Response::with(
            503,
            "text/html; charset=utf-8",
            page::refusal(
                &format!("{who} could not be asked"),
                &format!("{who} did not answer whether you have access, so you are not let in. Try again in a minute."),
            ),
        )
    }

    /// The callback's 503, with the sign-in cookie cleared as the other
    /// callback answers do: the flow is spent, so its cookie is detritus.
    fn signin_refusal(&self) -> Response {
        let mut r = self.access_refusal();
        r.add("Set-Cookie", &auth::clear_cookie(auth::SIGNIN));
        r
    }

    // --- plugins.<domain> -------------------------------------------------

    fn signin(&self, req: &Request, p: &path::Path, now: u64) -> Response {
        let segs: Vec<&str> = p.0.iter().map(String::as_str).collect();
        let get = matches!(req.method.as_str(), "GET" | "HEAD");
        match (segs.as_slice(), get) {
            (["_auth", "start"], true) => self.start(req),
            (["_auth", "pass"], true) => self.pass(req, now),
            (["_auth", "callback"], true) => self.callback(req, now),
            (["_session"], true) => self.signed(req, &Site::SignIn, now),
            (["_signout"], false) => self.signout(req, &Site::SignIn, now),
            (["_auth", _] | ["_session"] | ["_signout"], _) => Response::empty(405),
            _ => Response::empty(404),
        }
    }

    /// `/_auth/start?for=<name>&back=<path>`: the dock's link. The name is
    /// one of the settings' that the catalog holds a view of to serve:
    /// pinned, ready at its pin, granted a view and turned on. The browser
    /// goes on to that name's ask.
    fn start(&self, req: &Request) -> Response {
        let asked = path::query(&req.target, "for").unwrap_or_default();
        let Some(name) = self
            .settings
            .plugins
            .iter()
            .find(|p| **p == asked && self.catalog.facts(p).is_some_and(|f| f.view))
        else {
            return not_served();
        };
        let back = path::query(&req.target, "back")
            .and_then(|b| path::back(&b))
            .unwrap_or_else(|| "/".to_string());
        see(&format!(
            "https://{}/_auth/ask?back={}",
            self.plugin_host(name),
            path::component(&back)
        ))
    }

    /// `/_auth/pass?state=<ask>&back=<path>`: with a session here, a code for
    /// the ask; without, the entry's sign-in page first.
    fn pass(&self, req: &Request, now: u64) -> Response {
        let state = path::query(&req.target, "state").unwrap_or_default();
        let back = path::query(&req.target, "back")
            .and_then(|b| path::back(&b))
            .unwrap_or_else(|| "/".to_string());
        if !auth::is_id(&state) || lock(&self.memory).asked(&state, now).is_none() {
            return self.stale();
        }
        match self.session(req, &Site::SignIn, false, now) {
            Err(_) => return self.access_refusal(),
            Ok(Some(s)) => return self.hand(&state, &back, &s, now),
            Ok(None) => {}
        }
        let (flow, nonce) = match lock(&self.memory).flow(&state, &back, now) {
            Ok(made) => made,
            Err(why) => return self.busy(why),
        };
        // The sign-in page is the entry's, rendered by core from the
        // reach the entry ships: the gate sends the browser to the link
        // the exchange answers, carrying the flow's state and the gate's
        // own callback, never a value taken from the request (3.13).
        let Some(exchange) = self.exchange.as_ref() else {
            return Response::empty(500);
        };
        let link = match exchange.link(&flow, &self.back_link()) {
            Ok(link) => link,
            Err(_) => return Response::empty(500),
        };
        let mut r = see(link.as_str());
        r.add(
            "Set-Cookie",
            &auth::set_cookie(auth::SIGNIN, &nonce, Some(auth::FLOW)),
        );
        r
    }

    /// The address the person comes back to: the gate's own callback,
    /// the one `back` the sign-in link carries and the exchange names
    /// (3.13). It is never read from a request.
    fn back_link(&self) -> String {
        signin_callback(&self.settings.domain, self.settings.one_level)
    }

    /// Sends the browser to the asking name with a code for the ask.
    fn hand(&self, state: &str, back: &str, s: &Session, now: u64) -> Response {
        let Some((code, plugin)) = lock(&self.memory).code(state, back, s, now) else {
            return self.stale();
        };
        see(&format!(
            "https://{}/_auth/take?code={code}",
            self.plugin_host(&plugin)
        ))
    }

    /// A sign-in table is full, or no random bytes could be read.
    fn busy(&self, why: auth::Refused) -> Response {
        if why == auth::Refused::Random {
            return Response::empty(500);
        }
        Response::with(
            503,
            "text/html; charset=utf-8",
            page::refusal(
                "Too many sign-ins under way",
                "The gate holds as many sign-ins as it can. Try again in a minute.",
            ),
        )
    }

    fn stale(&self) -> Response {
        Response::with(
            403,
            "text/html; charset=utf-8",
            page::refusal(
                "This sign-in is used or too old",
                "Close this tab and sign in again from the plugin's page.",
            ),
        )
    }

    /// The callback's stale 403, the spent flow's cookie cleared as on the
    /// refusals.
    fn signin_stale(&self) -> Response {
        let mut r = self.stale();
        r.add("Set-Cookie", &auth::clear_cookie(auth::SIGNIN));
        r
    }

    /// The provider's callback: the flow this browser started, the person
    /// behind its code as the credential port's one `signed_in` call
    /// answers it, and their access. The call carries the gate's own
    /// callback as `back`, never a value read from this request, and the
    /// token the exchange hands back is dropped at the seam: a session
    /// keeps no token. A refused exchange lets no one in.
    fn callback(&self, req: &Request, now: u64) -> Response {
        let state = path::query(&req.target, "state").unwrap_or_default();
        let code = path::query(&req.target, "code").unwrap_or_default();
        let nonce = auth::cookie(&req.headers, auth::SIGNIN);
        let Some(flow) = lock(&self.memory).finish(&state, nonce.as_deref(), now) else {
            return self.signin_stale();
        };
        let good = !code.is_empty()
            && code.len() <= 128
            && code
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !good {
            return self.signin_stale();
        }
        let Some(exchange) = self.exchange.as_ref() else {
            return self.signin_refusal();
        };
        let back = match WebLink::new(self.back_link()) {
            Ok(link) => link,
            Err(_) => return self.signin_refusal(),
        };
        let person = match exchange.person(&SignInCode::new(&code), &back) {
            Ok(person) => person,
            Err(_) => return self.signin_refusal(),
        };
        let mut r = match self.access(&person) {
            Err(_) => self.access_refusal(),
            Ok(false) => Response::with(
                403,
                "text/html; charset=utf-8",
                page::refusal(
                    "No access",
                    &format!(
                        "The {} account {} does not have the access to the factory's repository that this factory's plugins need.",
                        adapter_label(),
                        person.login.as_str()
                    ),
                ),
            ),
            Ok(true) => {
                let opened = lock(&self.memory).open(Site::SignIn, person.clone(), now, now, now);
                match opened {
                    None => Response::empty(500),
                    Some(id) => {
                        let s = Session {
                            site: Site::SignIn,
                            person,
                            started: now,
                            used: now,
                            checked: now,
                        };
                        let mut r = self.hand(&flow.ask, &flow.back, &s, now);
                        r.add("Set-Cookie", &auth::set_cookie(auth::SESSION, &id, None));
                        r
                    }
                }
            }
        };
        r.add("Set-Cookie", &auth::clear_cookie(auth::SIGNIN));
        r
    }

    fn signed(&self, req: &Request, site: &Site, now: u64) -> Response {
        match self.session(req, site, false, now) {
            Ok(Some(_)) => Response::with(200, "application/json", br#"{"signed": true}"#.to_vec()),
            Ok(None) => Response::empty(401),
            Err(_) => Response::empty(503),
        }
    }

    /// Ends every session of the person, on every name, and clears the
    /// cookie.
    fn signout(&self, req: &Request, site: &Site, now: u64) -> Response {
        let id = auth::cookie(&req.headers, auth::SESSION);
        let mut memory = lock(&self.memory);
        let person = id.and_then(|id| memory.session(&id, site, now));
        let mut r = match person {
            Some(s) => {
                memory.end(&s.person);
                Response::with(200, "application/json", br#"{"signed": false}"#.to_vec())
            }
            None => Response::empty(401),
        };
        r.add("Set-Cookie", &auth::clear_cookie(auth::SESSION));
        r
    }

    // --- plugin-<name>.<domain> -------------------------------------------

    fn plugin(
        &self,
        req: &Request,
        name: &str,
        p: &path::Path,
        fetch: &Fetch,
        public: bool,
        now: u64,
    ) -> Response {
        let Some(facts) = self.catalog.facts(name) else {
            return Response::empty(404);
        };
        if public {
            return match path::route(p) {
                Route::File(segs) => self.file(name, &segs, false),
                route => self
                    .versioned(req, name, &route, &facts, fetch)
                    .unwrap_or_else(|| Response::empty(404)),
            };
        }
        let site = Site::Plugin(name.to_string());
        let get = matches!(req.method.as_str(), "GET" | "HEAD");
        let route = path::route(p);
        match (&route, get) {
            (Route::Auth(step), true) if step == "ask" => return self.ask(req, name, now),
            (Route::Auth(step), true) if step == "take" => return self.take(req, name, now),
            (Route::Auth(_), _) => return Response::empty(404),
            _ => {}
        }
        let session = match self.session(req, &site, false, now) {
            Err(_) => {
                return if fetch.navigation() && get {
                    self.access_refusal()
                } else {
                    Response::empty(503)
                }
            }
            Ok(s) => s,
        };
        let Some(session) = session else {
            if fetch.navigation() && get && !matches!(route, Route::Session | Route::Signout) {
                let raw = req
                    .target
                    .split_once('?')
                    .map_or(req.target.as_str(), |(p, _)| p);
                let back = path::back(raw).unwrap_or_else(|| "/".to_string());
                let start = format!(
                    "https://{}/_auth/start?for={name}&back={}",
                    self.signin_host(),
                    path::component(&back)
                );
                return Response::with(
                    200,
                    "text/html; charset=utf-8",
                    page::sign_in(name, &start),
                );
            }
            return Response::empty(401);
        };
        if get {
            if let Some(r) = self.versioned(req, name, &route, &facts, fetch) {
                return r;
            }
        }
        match (route, get) {
            (Route::File(segs), true) if facts.view && catalog::covered(&facts.paths, &segs) => {
                match (&facts.version, fetch.navigation()) {
                    (Some(v), true) => self.to_version(req, name, Some(v)),
                    _ => self.file(name, &segs, catalog::spec_2(&facts.paths, &segs)),
                }
            }
            (Route::Kit(file), true) if catalog::serves_kit(&facts) => self.kit(&file),
            (Route::Frame(segs), true) if facts.keep => frame::serve(
                &self.settings.home,
                name,
                &segs,
                &format!("https://{}", self.plugin_host(name)),
            ),
            (Route::Actions, true) => Response::with(
                200,
                "application/json",
                json!({"api": 1, "actions": facts.actions})
                    .to_string()
                    .into_bytes(),
            ),
            (Route::Action(id), false) => self.press(name, &id, &facts, &session, now),
            (Route::Hooks(pr), true) => self.hooks(name, pr),
            (Route::Session, true) => self.signed(req, &site, now),
            (Route::Signout, false) => self.signout(req, &site, now),
            (Route::Action(_) | Route::Signout, true)
            | (Route::Actions | Route::Session, false) => Response::empty(405),
            _ => Response::empty(404),
        }
    }

    /// A read of a path under a version: a file of the view or of the kit,
    /// or the view's relative address of the kit. None: no such path, or
    /// one not granted.
    fn versioned(
        &self,
        req: &Request,
        name: &str,
        route: &Route,
        facts: &catalog::Facts,
        fetch: &Fetch,
    ) -> Option<Response> {
        Some(match route {
            Route::Versioned(v, segs) if facts.view && catalog::covered(&facts.paths, segs) => {
                let (raw, query) = split_target(&req.target);
                if segs.is_empty() && !raw.ends_with('/') {
                    return Some(see(&format!(
                        "https://{}/_v/{v}/{query}",
                        self.plugin_host(name)
                    )));
                }
                if facts.version.as_deref() != Some(v.as_str()) {
                    return Some(match fetch.navigation() {
                        true => self.to_version(req, name, facts.version.as_deref()),
                        false => gone(),
                    });
                }
                let r = self.file(name, segs, catalog::spec_2(&facts.paths, segs));
                // The file is open: a view swapped in since the check is
                // never served under this version.
                let now = self.catalog.facts(name).and_then(|f| f.version);
                if now.as_deref() != Some(v.as_str()) {
                    return Some(gone());
                }
                immutable(r)
            }
            Route::KitAt(v, file) if catalog::serves_kit(facts) => self.kit_of(v, file),
            Route::KitOfView(file) if catalog::serves_kit(facts) => self.to_kit(name, file),
            _ => return None,
        })
    }

    /// A navigation to a path of the view, plain or of another version,
    /// goes to the same path at the installed version, so the page's
    /// relative URLs are of that version too; with none installed, to the
    /// plain path.
    fn to_version(&self, req: &Request, name: &str, version: Option<&str>) -> Response {
        let (raw, query) = split_target(&req.target);
        let Some(back) = path::back(&format!("/{}", raw.trim_start_matches('/'))) else {
            return Response::empty(404);
        };
        let at = version.map_or(String::new(), |v| format!("/_v/{v}"));
        see(&format!(
            "https://{}{at}{back}{query}",
            self.plugin_host(name)
        ))
    }

    /// `/_v/<version>/_kit/<file>`, a view's relative address of a file of
    /// the kit: sent on to the file at the kit's version.
    fn to_kit(&self, name: &str, file: &str) -> Response {
        let Some(m) = self.manifest() else {
            return Response::empty(404);
        };
        let listed = std::str::from_utf8(&m)
            .ok()
            .and_then(catalog::kit_files)
            .is_some_and(|files| files.iter().any(|f| f == file));
        if !listed {
            return Response::empty(404);
        }
        see(&format!(
            "https://{}/_kit/_v/{}/{}",
            self.plugin_host(name),
            kit_version(&m),
            path::encode(file)
        ))
    }

    /// `/_auth/ask?back=<path>`: sets the ask's nonce here and sends the
    /// browser to the sign-in with its hash.
    fn ask(&self, req: &Request, name: &str, now: u64) -> Response {
        let back = path::query(&req.target, "back")
            .and_then(|b| path::back(&b))
            .unwrap_or_else(|| "/".to_string());
        let nonce = match lock(&self.memory).ask(name, now) {
            Ok(nonce) => nonce,
            Err(why) => return self.busy(why),
        };
        let mut r = see(&format!(
            "https://{}/_auth/pass?state={}&back={}",
            self.signin_host(),
            auth::sha256(&nonce),
            path::component(&back)
        ));
        r.add(
            "Set-Cookie",
            &auth::set_cookie(auth::ASK, &nonce, Some(auth::FLOW)),
        );
        r
    }

    /// `/_auth/take?code=<code>`: a code for this name and this browser's
    /// ask opens a session here.
    fn take(&self, req: &Request, name: &str, now: u64) -> Response {
        let code = path::query(&req.target, "code").unwrap_or_default();
        let nonce = auth::cookie(&req.headers, auth::ASK);
        let mut memory = lock(&self.memory);
        let taken = auth::is_id(&code)
            .then(|| memory.take(&code, name, nonce.as_deref(), now))
            .flatten();
        let Some(c) = taken else {
            drop(memory);
            return self.stale();
        };
        let site = Site::Plugin(name.to_string());
        let Some(id) = memory.open(site, c.person, c.checked, c.started, now) else {
            return Response::empty(500);
        };
        drop(memory);
        let mut r = see(&format!("https://{}{}", self.plugin_host(name), c.back));
        r.add("Set-Cookie", &auth::set_cookie(auth::SESSION, &id, None));
        r.add("Set-Cookie", &auth::clear_cookie(auth::ASK));
        r
    }

    fn press(
        &self,
        name: &str,
        id: &str,
        facts: &catalog::Facts,
        s: &Session,
        now: u64,
    ) -> Response {
        if !facts.actions.iter().any(|a| a == id) {
            return Response::empty(403);
        }
        match self.access(&s.person) {
            Ok(true) => lock(&self.memory).checked(&s.person, now),
            Ok(false) => {
                lock(&self.memory).end(&s.person);
                return Response::empty(403);
            }
            Err(_) => return Response::empty(403),
        }
        let mut memory = lock(&self.memory);
        if memory
            .presses
            .get(name)
            .is_some_and(|t| now.saturating_sub(*t) < PRESS_GAP)
        {
            return Response::empty(429);
        }
        match self.refresh.ask(name, id, s.person.login.as_str()) {
            Press::Asked => {
                memory.presses.insert(name.to_string(), now);
                eprintln!(
                    "tehas-plugin-gate: {} pressed {id} of {name}",
                    s.person.login.as_str()
                );
                Response::empty(202)
            }
            Press::Running => Response::empty(409),
            Press::Failed(why) => {
                eprintln!("tehas-plugin-gate: a press of {id} of {name} was not asked: {why}");
                Response::empty(503)
            }
        }
    }

    /// A file of the view: `index.html` for a directory, never through a
    /// link, never outside `view/`. A page of a 2.x view (`map`) gets the
    /// kit's import map.
    fn file(&self, name: &str, segs: &[String], map: bool) -> Response {
        let Some((mut at, meta)) = self.in_view(name, segs) else {
            return Response::empty(404);
        };
        if meta.is_dir() {
            at.push("index.html");
        }
        let view = catalog::dir(&self.settings.home, name).join("view");
        self.serve_file(&at, map, Some(&view))
    }

    /// A file at `at`; a page with the policy `view` kept for it, the kit's
    /// import map placed where it says when `map`.
    fn serve_file(
        &self,
        at: &std::path::Path,
        map: bool,
        view: Option<&std::path::Path>,
    ) -> Response {
        let Ok(meta) = std::fs::symlink_metadata(at) else {
            return Response::empty(404);
        };
        if !meta.is_file() {
            return Response::empty(404);
        }
        let name = at
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if is_html(&name) {
            let most = if view.is_some() {
                csp::PAGE_KEPT
            } else {
                PAGE_MAX
            };
            if meta.len() > most {
                return Response::empty(404);
            }
            return match std::fs::read(at) {
                Ok(bytes) => self.page(at, bytes, map, view),
                Err(_) => Response::empty(404),
            };
        }
        match std::fs::File::open(at) {
            Ok(f) => {
                let mut r = Response::empty(200);
                r.set("Content-Type", kind(&name));
                r.body = Body::File(f, meta.len());
                r
            }
            Err(_) => Response::empty(404),
        }
    }

    /// A page of a view, `bytes` read from `at`, with the policy the view
    /// kept for it when its refresh swapped it in: the gate takes the
    /// sha256 of the bytes and reads the record, and reads no page. A page
    /// with no record that the refresh marked past the 16 MiB it reads gets
    /// the error page; any other page with no record is served with the
    /// strictest policy, and said in the log.
    fn page(
        &self,
        at: &std::path::Path,
        bytes: Vec<u8>,
        map: bool,
        view: Option<&std::path::Path>,
    ) -> Response {
        let dashboard = self.dashboard();
        let Some(kept) = view.and_then(|v| csp::kept(v, &bytes)) else {
            let past = view.is_some_and(|v| at.strip_prefix(v).is_ok_and(|rel| csp::past(v, rel)));
            if past {
                return refused(&format!(
                    "it is past the {} MiB of pages a refresh reads",
                    csp::VIEW_KEPT >> 20
                ));
            }
            eprintln!(
                "tehas-plugin-gate: {} has no kept policy, served with the strictest",
                at.display()
            );
            return document(200, bytes, &csp::strictest(&dashboard));
        };
        let (sources, bytes) = if map {
            // The kept sources name the hash of [`KIT_MAP`]; the page gets
            // the map of the kit's version, and the policy its hash.
            let (sources, placed) = match self.kit_at() {
                Some(v) => {
                    let m = kit_map(&v);
                    let sources = kept.mapped.map(|s| {
                        s.replace(&csp::hash(KIT_MAP.as_bytes()), &csp::hash(m.as_bytes()))
                    });
                    (sources, m)
                }
                None => (kept.mapped, KIT_MAP.to_string()),
            };
            (sources, csp::placed(&bytes, kept.at, &placed))
        } else {
            (kept.plain, bytes)
        };
        match sources {
            Ok(sources) => document(200, bytes, &csp::around(&sources, &dashboard)),
            Err(why) => refused(&why),
        }
    }

    /// The installed kit's MANIFEST, read once for each use. None: none.
    fn manifest(&self) -> Option<Vec<u8>> {
        let at = self.settings.home.join("fun/kit/MANIFEST");
        let meta = std::fs::symlink_metadata(&at).ok()?;
        if !meta.is_file() || meta.len() > PAGE_MAX {
            return None;
        }
        std::fs::read(at).ok()
    }

    /// The version of the installed kit, read from its MANIFEST on each
    /// ask, so a kit swapped in place is never served under the version of
    /// the one before. None: no MANIFEST.
    fn kit_at(&self) -> Option<String> {
        self.manifest().map(|m| kit_version(&m))
    }

    /// The path of `file` in the kit, through no link.
    fn kit_path(&self, file: &str) -> Option<PathBuf> {
        let mut at = self.settings.home.join("fun/kit");
        for s in file.split('/') {
            at.push(s);
            if std::fs::symlink_metadata(&at).map_or(true, |m| m.file_type().is_symlink()) {
                return None;
            }
        }
        Some(at)
    }

    /// A file of the installed kit's MANIFEST.
    fn kit(&self, file: &str) -> Response {
        let listed = self
            .manifest()
            .and_then(|m| String::from_utf8(m).ok())
            .and_then(|m| catalog::kit_files(&m))
            .is_some_and(|files| files.iter().any(|f| f == file));
        match self.kit_path(file) {
            Some(at) if listed => self.serve_file(&at, false, None),
            _ => Response::empty(404),
        }
    }

    /// `/_kit/_v/<version>/<file>`: a file of the kit at `version`, from one
    /// read of the MANIFEST. Sent immutable only when its bytes are the
    /// sha256 and size that read lists, so a kit part way through an update
    /// is never sent immutable under a version.
    fn kit_of(&self, version: &str, file: &str) -> Response {
        let Some(m) = self.manifest() else {
            return gone();
        };
        if kit_version(&m) != version {
            return gone();
        }
        let listed = std::str::from_utf8(&m)
            .ok()
            .and_then(|m| catalog::kit_file(m, file));
        let (Some((sum, size)), Some(at)) = (listed, self.kit_path(file)) else {
            return Response::empty(404);
        };
        let fits = std::fs::symlink_metadata(&at).is_ok_and(|m| m.is_file() && m.len() == size);
        if is_html(file) || !fits || size > PAGE_MAX {
            return self.serve_file(&at, false, None);
        }
        let Ok(bytes) = std::fs::read(&at) else {
            return Response::empty(404);
        };
        let kept = bytes.len() as u64 == size && tehas_core::sum::sha256_hex(&bytes) == sum;
        let mut r = Response::with(200, kind(file), bytes);
        if kept {
            r.set("Cache-Control", IMMUTABLE);
        }
        r
    }

    /// The findings of the plugin's last hook on `pr`, in a page the gate
    /// makes.
    fn hooks(&self, name: &str, pr: u64) -> Response {
        let at = catalog::dir(&self.settings.home, name)
            .join("hooks")
            .join(format!("{pr}.verdict.json"));
        let bytes = match std::fs::symlink_metadata(&at) {
            Ok(m) if m.is_file() && m.len() <= VERDICT_MAX => std::fs::read(&at).ok(),
            _ => None,
        };
        match bytes.and_then(|b| page::findings(name, pr, &b)) {
            Some(page) => Response::with(200, "text/html; charset=utf-8", page),
            None => Response::with(
                404,
                "text/html; charset=utf-8",
                page::refusal(
                    "No findings",
                    &format!("{name} has no findings kept for #{pr}."),
                ),
            ),
        }
    }
}

/// Serves the gate on `listener` until the process ends, one thread a
/// connection, at most `most` at once. At most `bodies` of them read a body;
/// a body route past that is 503 before its body is read, so slow bodies
/// leave the other connections to the other routes.
pub fn serve(
    listener: std::net::TcpListener,
    gate: std::sync::Arc<Gate>,
    most: usize,
    bodies: usize,
) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let open = std::sync::Arc::new(AtomicUsize::new(0));
    let reading = std::sync::Arc::new(AtomicUsize::new(0));
    for conn in listener.incoming() {
        let Ok(mut stream) = conn else { continue };
        if open.fetch_add(1, Ordering::SeqCst) >= most {
            open.fetch_sub(1, Ordering::SeqCst);
            let mut r = Response::empty(503);
            base(&mut r, &gate.dashboard());
            http::write(&mut stream, r, false);
            continue;
        }
        let (g, o, b) = (
            std::sync::Arc::clone(&gate),
            std::sync::Arc::clone(&open),
            std::sync::Arc::clone(&reading),
        );
        std::thread::spawn(move || {
            let deadline = std::time::Instant::now() + http::IO_TIMEOUT;
            let read = http::read_head(&mut stream, deadline).and_then(|h| {
                if h.length == 0 || !g.takes_body(&h.request) {
                    return Ok(h.request);
                }
                if b.fetch_add(1, Ordering::SeqCst) >= bodies {
                    b.fetch_sub(1, Ordering::SeqCst);
                    return Err(503);
                }
                let read = http::read_body(&mut stream, h, deadline);
                b.fetch_sub(1, Ordering::SeqCst);
                read
            });
            let (r, head) = match read {
                Ok(req) => (g.answer(&req, now()), req.method == "HEAD"),
                Err(status) => {
                    let mut r = Response::empty(status);
                    base(&mut r, &g.dashboard());
                    (r, false)
                }
            };
            http::write(&mut stream, r, head);
            http::linger(&mut stream);
            o.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests;

/// The sign-in's rules, one case each, back with the exchange: the pass
/// sends the browser to the entry's own sign-in page, the callback trades
/// the code with the credential port's one call on the gate's socket, and
/// a refusal lets no one in. The exchange is a fake of the seam and
/// GitHub a stub; the other routes of the gate are the sibling module's.
#[cfg(test)]
mod signin {
    use super::auth;
    use super::catalog::Facts;
    use super::github::Permission;
    use super::*;
    use std::collections::HashMap;
    use std::sync::Arc;
    use tehas_core::testdir::TestDir;
    use tehas_ports::{AccountId, AccountKind, Login, Realm, Refusal, Standing};

    const DOMAIN: &str = "example.org";
    const S: &str = "plugins.example.org";
    const P: &str = "plugin-floorplan.example.org";
    const T0: u64 = 1_000_000;
    const CALLBACK: &str = "https://plugins.example.org/_auth/callback";

    /// GitHub's two answers: the permission of alice as the person with
    /// the id `id`, or none, or not being able to say.
    struct Stub {
        id: &'static str,
        down: bool,
    }

    impl Default for Stub {
        fn default() -> Self {
            Stub {
                id: "7",
                down: false,
            }
        }
    }

    impl AccessSource for Stub {
        fn permission(&self, login: &str) -> Got<Permission> {
            if self.down {
                return Err(Outcome::Unavailable {
                    why: tehas_ports::Passing::Unreachable,
                    sent: tehas_ports::Sent::Maybe,
                });
            }
            if login != "alice" {
                return Ok(Permission::None);
            }
            Ok(Permission::Of(
                AccountId::new(self.id),
                Standing::Write,
                "write".to_string(),
            ))
        }
        fn public(&self) -> Got<bool> {
            Ok(false)
        }
    }

    /// The seam's fake: the link answers as the live sign-in page was
    /// always worded, and the code trades `good` for alice and no one
    /// for any other. What it was asked is kept for the laws to read.
    #[derive(Clone, Default)]
    struct Trader(Arc<Mutex<Trade>>);

    #[derive(Default)]
    struct Trade {
        link_state: Option<String>,
        link_back: Option<String>,
        codes: Vec<String>,
        call_back: Option<String>,
        refuse: bool,
        id: Option<&'static str>,
    }

    impl Trader {
        fn new(id: Option<&'static str>, refuse: bool) -> Trader {
            let t = Trader::default();
            {
                let mut t = lock(&t.0);
                t.id = id;
                t.refuse = refuse;
            }
            t
        }
        fn asked(&self) -> (Vec<String>, Option<String>, Option<String>, Option<String>) {
            let t = lock(&self.0);
            (
                t.codes.clone(),
                t.call_back.clone(),
                t.link_state.clone(),
                t.link_back.clone(),
            )
        }
    }

    impl Exchange for Trader {
        fn link(&self, state: &str, back: &str) -> Got<WebLink> {
            lock(&self.0).link_state = Some(state.to_string());
            lock(&self.0).link_back = Some(back.to_string());
            WebLink::new(format!(
                "https://depot.test/login/oauth/authorize?client_id=Iv1.client\
                 &redirect_uri=https%3A%2F%2Fplugins.example.org%2F_auth%2Fcallback&state={state}"
            ))
            .map_err(|_| Outcome::Refused(Refusal::Invalid))
        }
        fn person(&self, code: &SignInCode, back: &WebLink) -> Got<Account> {
            let mut t = lock(&self.0);
            t.codes.push(code.as_str().to_string());
            t.call_back = Some(back.as_str().to_string());
            if t.refuse || code.as_str() != "good" {
                return Err(Outcome::Forbidden);
            }
            let mut who = Account::new(Realm::CodeHost, Login::new("alice"), AccountKind::Person);
            who.id = Some(AccountId::new(t.id.unwrap_or("7")));
            Ok(who)
        }
    }

    struct Books(HashMap<String, Facts>);

    impl Catalog for Books {
        fn facts(&self, name: &str) -> Option<Facts> {
            self.0.get(name).cloned()
        }
    }

    struct Runner;

    impl Refresh for Runner {
        fn ask(&self, _: &str, _: &str, _: &str) -> Press {
            Press::Asked
        }
    }

    struct Fix {
        gate: Gate,
        trader: Trader,
        _dir: TestDir,
    }

    fn fixture_of(stub: Stub, trader: Trader) -> Fix {
        let dir = TestDir::new("gate-signin");
        let mut books = HashMap::new();
        books.insert(
            "floorplan".to_string(),
            Facts {
                view: true,
                kit: false,
                actions: vec![],
                paths: vec![("/".to_string(), true)],
                keep: false,
                version: None,
            },
        );
        let gate = Gate::wired(
            Settings {
                domain: DOMAIN.to_string(),
                one_level: false,
                plugins: vec!["floorplan".into()],
                access: Level::Write,
                home: dir.to_path_buf(),
            },
            Box::new(stub),
            Box::new(Books(books)),
            Box::new(Runner),
            Box::new(trader.clone()),
        );
        Fix {
            gate,
            trader,
            _dir: dir,
        }
    }

    fn fixture() -> Fix {
        fixture_of(Stub::default(), Trader::default())
    }

    fn nav(host: &str, target: &str, cookies: &str) -> Request {
        let mut h = vec![
            ("Host", host),
            ("Sec-Fetch-Mode", "navigate"),
            ("Sec-Fetch-Site", "cross-site"),
        ];
        if !cookies.is_empty() {
            h.push(("Cookie", cookies));
        }
        Request::new("GET", target, &h)
    }

    fn set(r: &Response, name: &str) -> Option<String> {
        r.headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case("Set-Cookie"))
            .map(|(_, v)| v)
            .find(|v| v.starts_with(&format!("{name}=")))
            .and_then(|v| {
                v.split(';')
                    .next()
                    .unwrap_or("")
                    .split_once('=')
                    .map(|(_, x)| x.to_string())
            })
    }

    fn location(r: &Response) -> String {
        r.header("Location").unwrap_or("").to_string()
    }

    fn q(url: &str, name: &str) -> String {
        path::query(url, name).unwrap_or_default()
    }

    fn target(url: &str) -> String {
        let rest = url.strip_prefix("https://").unwrap();
        format!("/{}", rest.split_once('/').unwrap().1)
    }

    /// The ask and the pass: the link of the entry's page, this browser's
    /// sign-in cookie, and the ask's nonce.
    fn begin(f: &Fix, host: &str, now: u64) -> (String, String, String) {
        let ask = f.gate.answer(&nav(host, "/_auth/ask?back=/sub/", ""), now);
        assert_eq!(ask.status, 303);
        let nonce = set(&ask, auth::ASK).expect("the ask's nonce");
        let pass = f.gate.answer(&nav(S, &target(&location(&ask)), ""), now);
        assert_eq!(pass.status, 303, "{}", location(&pass));
        let signin = set(&pass, auth::SIGNIN).expect("the sign-in cookie");
        (location(&pass), signin, nonce)
    }

    #[test]
    fn a_person_signs_in_on_the_credential_port() {
        let f = fixture();
        let (github, signin, nonce) = begin(&f, P, T0);
        assert!(
            github.starts_with(
                "https://depot.test/login/oauth/authorize?client_id=Iv1.client&redirect_uri=https%3A%2F%2Fplugins.example.org%2F_auth%2Fcallback&state="
            ),
            "{github}"
        );
        let state = q(&github, "state");
        assert!(auth::is_id(&state), "{github}");
        // The link carries this flow's state, and the gate's own back.
        let (codes, call_back, link_state, link_back) = f.trader.asked();
        assert_eq!(link_state.as_deref(), Some(state.as_str()));
        assert_eq!(link_back.as_deref(), Some(CALLBACK));
        assert_eq!(codes, Vec::<String>::new(), "the pass trades no code");
        assert!(call_back.is_none());
        // The page sent the browser back with the code: the callback
        // trades it with the one call, naming the gate's own back.
        let back = format!("/_auth/callback?code=good&state={state}");
        let cb = f
            .gate
            .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), T0);
        assert_eq!(cb.status, 303);
        let (codes, call_back, _, _) = f.trader.asked();
        assert_eq!(codes, vec!["good".to_string()], "the code is traded once");
        assert_eq!(call_back.as_deref(), Some(CALLBACK));
        let take = location(&cb);
        assert!(
            take.starts_with(&format!("https://{P}/_auth/take?code=")),
            "{take}"
        );
        let s_session = set(&cb, auth::SESSION).expect("the sign-in's session");
        assert!(
            set(&cb, auth::SIGNIN).is_none_or(|v| v.is_empty()),
            "the sign-in cookie is cleared with the flow"
        );
        let took = f.gate.answer(
            &nav(P, &target(&take), &format!("{}={nonce}", auth::ASK)),
            T0,
        );
        assert_eq!(took.status, 303);
        assert_eq!(location(&took), format!("https://{P}/sub/"));
        // The session rides on, checked as any other.
        let session = format!("{}={s_session}", auth::SESSION);
        assert_eq!(
            f.gate.answer(&nav(S, "/_session", &session), T0).status,
            200
        );
    }

    /// The adapter host refuses the gate past its bound: it closes each
    /// new connection of the gate's socket unread. The gate's ports ride
    /// the host's own site, whose link was given up, so the next access
    /// question connects anew and is refused, at once and unsent. The
    /// web caller is answered as when the host is away: the page of a
    /// signed-in person whose access is due a check is the gate's 503
    /// saying the host could not be asked, a call of the view is a bare
    /// 503, and a press, whose access is checked on the press itself, is
    /// the 403 the spec gives a check that failed. No session is ended,
    /// and nothing hangs.
    #[test]
    fn a_host_that_refuses_the_gate_answers_its_web_callers_cleanly() {
        use std::os::unix::fs::DirBuilderExt as _;
        use std::os::unix::net::UnixListener;
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::time::{Duration, Instant};
        use tehas_adapter_api::sockets::Socket;
        use tehas_ports::fake::{FakeSite, World};

        let world = World::new().with_account("alice", AccountKind::Person, Standing::Write);
        let dir = TestDir::new("gate-refused");
        let sock = dir.join("s");
        std::fs::DirBuilder::new()
            .mode(0o700)
            .create(&sock)
            .expect("the socket folder");
        let listener =
            UnixListener::bind(sock.join(Socket::PluginGate.name())).expect("the socket binds");
        let taken = Arc::new(AtomicUsize::new(0));
        let count = taken.clone();
        let served = world.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                // The first connection is the site's own, served; every
                // later one finds the gate's places taken.
                if count.fetch_add(1, Ordering::SeqCst) > 0 {
                    drop(stream);
                    continue;
                }
                let served = served.clone();
                std::thread::spawn(move || {
                    let site = FakeSite::new(&served);
                    let desk = tehas_adapter_api::lend::Desk::new(tehas_adapter_api::lend::RENEW);
                    tehas_adapter_api::serve::answer(stream, Socket::PluginGate, &site, &desk);
                });
            }
        });
        let site = Arc::new(
            tehas_adapter_api::site::AdapterSite::connect(&sock, Socket::PluginGate, Ok(None))
                .expect("the host answers the gate's preflight"),
        );
        site.let_go_of_link();
        let mut books = HashMap::new();
        books.insert(
            "floorplan".to_string(),
            Facts {
                view: true,
                kit: false,
                actions: vec!["refresh".to_string()],
                paths: vec![("/".to_string(), true)],
                keep: false,
                version: None,
            },
        );
        // The gate's own wiring: its questions ride the host's site.
        let f = Fix {
            gate: Gate::wired(
                Settings {
                    domain: DOMAIN.to_string(),
                    one_level: false,
                    plugins: vec!["floorplan".into()],
                    access: Level::Write,
                    home: dir.to_path_buf(),
                },
                Box::new(ports::Ports::new(site.clone())),
                Box::new(Books(books)),
                Box::new(Runner),
                Box::new(Trader::default()),
            ),
            trader: Trader::default(),
            _dir: dir,
        };
        let mut alice = Account::new(Realm::CodeHost, Login::new("alice"), AccountKind::Person);
        alice.id = Some(AccountId::new("7"));
        let id = lock(&f.gate.memory)
            .open(Site::Plugin("floorplan".to_string()), alice, T0, T0, T0)
            .expect("a session");
        let session = format!("{}={id}", auth::SESSION);
        let due = T0 + auth::CHECK + 1;
        let origin = format!("https://{P}");
        let view = |method: &str, target: &str| {
            let mut h = vec![
                ("Host", P),
                ("Sec-Fetch-Mode", "cors"),
                ("Sec-Fetch-Site", "same-origin"),
                ("Cookie", session.as_str()),
            ];
            if method == "POST" {
                h.push(("Origin", origin.as_str()));
            }
            Request::new(method, target, &h)
        };
        let asked = Instant::now();
        let mut page = f.gate.answer(&nav(P, "/sub/", &session), due);
        assert_eq!(page.status, 503, "the page of a due check");
        let text = String::from_utf8(page.bytes()).unwrap_or_default();
        assert!(text.contains("could not be asked"), "{text}");
        let call = f.gate.answer(&view("GET", "/_session"), due);
        assert_eq!(call.status, 503, "a call of the view");
        assert!(call.body.is_empty());
        let press = f.gate.answer(&view("POST", "/_actions/refresh"), T0 + 1);
        assert_eq!(press.status, 403, "a press whose check failed");
        assert!(
            asked.elapsed() < Duration::from_secs(8),
            "each refusal comes at once: {:?}",
            asked.elapsed()
        );
        assert!(
            taken.load(Ordering::SeqCst) >= 4,
            "each question asked the host anew and was refused"
        );
        assert!(
            lock(&f.gate.memory)
                .session(&id, &Site::Plugin("floorplan".to_string()), T0 + 2)
                .is_some(),
            "the session is kept: a host that could not be asked ends none"
        );
        assert!(world.wrote().is_empty(), "nothing was written");
    }

    #[test]
    fn a_refused_exchange_lets_no_one_in() {
        let f = fixture_of(Stub::default(), Trader::new(None, true));
        let (github, signin, _) = begin(&f, P, T0);
        let back = format!("/_auth/callback?code=good&state={}", q(&github, "state"));
        let cb = f
            .gate
            .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), T0);
        assert_eq!(cb.status, 503, "a refused call answers the refusal");
        assert!(set(&cb, auth::SESSION).is_none(), "no one is signed in");
        assert_eq!(set(&cb, auth::SIGNIN), Some(String::new()));
        let (codes, _, _, _) = f.trader.asked();
        assert_eq!(codes, vec!["good".to_string()], "asked once");
    }

    #[test]
    fn the_gate_names_the_account_without_access() {
        // The person the exchange answers is not the account GitHub
        // names for the name: no access, and no session.
        let f = fixture_of(Stub::default(), Trader::new(Some("8"), false));
        let (github, signin, _) = begin(&f, P, T0);
        let back = format!("/_auth/callback?code=good&state={}", q(&github, "state"));
        let mut cb = f
            .gate
            .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), T0);
        assert_eq!(cb.status, 403);
        let page = String::from_utf8(cb.bytes()).unwrap();
        assert!(
            page.contains(&format!(
                "The {} account alice does not have the access to the factory&#39;s repository that this factory&#39;s plugins need.",
                adapter_label()
            )),
            "{page}"
        );
        assert!(set(&cb, auth::SESSION).is_none());
    }

    #[test]
    fn github_not_able_to_say_is_no_sign_in() {
        let f = fixture_of(
            Stub {
                id: "7",
                down: true,
            },
            Trader::default(),
        );
        let (github, signin, _) = begin(&f, P, T0);
        let back = format!("/_auth/callback?code=good&state={}", q(&github, "state"));
        let cb = f
            .gate
            .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), T0);
        assert_eq!(cb.status, 503);
        assert!(set(&cb, auth::SESSION).is_none());
    }

    #[test]
    fn a_flow_is_traded_once_and_a_code_of_the_wrong_shape_is_stale() {
        let f = fixture();
        let (github, signin, _) = begin(&f, P, T0);
        let state = q(&github, "state");
        let back = format!("/_auth/callback?code=good&state={state}");
        let cb = f
            .gate
            .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), T0);
        assert_eq!(cb.status, 303);
        // The same flow answered once: the second callback is stale, and
        // the exchange is not asked again.
        let mut again = f
            .gate
            .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), T0);
        assert_eq!(again.status, 403);
        let body = String::from_utf8(again.bytes()).unwrap();
        assert!(body.contains("This sign-in is used or too old"), "{body}");
        let (codes, _, _, _) = f.trader.asked();
        assert_eq!(codes, vec!["good".to_string()], "the flow traded once");
        // A malformed code is stale at the shape gate itself: bytes no
        // provider hands reach no exchange.
        let (github, signin, _) = begin(&f, P, T0);
        let state = q(&github, "state");
        let back = format!("/_auth/callback?code=bad code!&state={state}");
        let mut cb = f
            .gate
            .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), T0);
        assert_eq!(cb.status, 403);
        let body = String::from_utf8(cb.bytes()).unwrap();
        assert!(body.contains("This sign-in is used or too old"), "{body}");
        let (codes, _, _, _) = f.trader.asked();
        assert_eq!(codes, vec!["good".to_string()], "bad code, no exchange");
    }

    #[test]
    fn a_stale_flow_page_clears_the_sign_in_cookie() {
        // The answered once flow is spent: its stale page clears the cookie.
        let f = fixture();
        let (github, signin, _) = begin(&f, P, T0);
        let back = format!("/_auth/callback?code=good&state={}", q(&github, "state"));
        let cb = f
            .gate
            .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), T0);
        assert_eq!(cb.status, 303, "the flow traded the first time");
        let again = f
            .gate
            .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), T0);
        assert_eq!(again.status, 403, "the spent flow answers stale");
        assert_eq!(set(&again, auth::SIGNIN), Some(String::new()));
    }

    #[test]
    fn a_wrong_shaped_code_stale_page_clears_the_sign_in_cookie() {
        // A code of no provider's shape is stale: its flow is spent, cleared.
        let f = fixture();
        let (github, signin, _) = begin(&f, P, T0);
        let state = q(&github, "state");
        let back = format!("/_auth/callback?code=bad code!&state={state}");
        let cb = f
            .gate
            .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), T0);
        assert_eq!(cb.status, 403, "bytes no provider hands are stale");
        assert_eq!(set(&cb, auth::SIGNIN), Some(String::new()));
    }

    #[test]
    fn an_unwired_gate_keeps_the_answer_of_the_cut() {
        // A release whose entry names no reach wires no exchange (the
        // shipped entry names its reach): the pass answers as it did
        // with the exchange cut, sets no sign-in cookie, and a code lets
        // no one in.
        let dir = TestDir::new("gate-cut");
        let mut books = HashMap::new();
        books.insert(
            "floorplan".to_string(),
            Facts {
                view: true,
                kit: false,
                actions: vec![],
                paths: vec![("/".to_string(), true)],
                keep: false,
                version: None,
            },
        );
        let gate = Gate::new(
            Settings {
                domain: DOMAIN.to_string(),
                one_level: false,
                plugins: vec!["floorplan".into()],
                access: Level::Write,
                home: dir.to_path_buf(),
            },
            Box::new(Stub::default()),
            Box::new(Books(books)),
            Box::new(Runner),
        );
        let ask = gate.answer(&nav(P, "/_auth/ask?back=/sub/", ""), T0);
        assert_eq!(ask.status, 303);
        let pass = gate.answer(&nav(S, &target(&location(&ask)), ""), T0);
        assert_eq!(pass.status, 500);
        assert!(set(&pass, auth::SIGNIN).is_none(), "no sign-in cookie");
        let cb = gate.answer(
            &nav(
                S,
                "/_auth/callback?code=good&state=x",
                &format!("{}=n", auth::SIGNIN),
            ),
            T0,
        );
        assert_eq!(cb.status, 403, "a code no one can trade is stale");
    }
}
