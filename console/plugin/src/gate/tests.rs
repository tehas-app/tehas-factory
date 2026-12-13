//! The gate's rules, one case each, with GitHub, the sign-in and the
//! catalog and the runner stubbed. The sign-in is a fake of the ports'
//! `Identity`: it answers the link and the person, and counts the trades.

use super::catalog::Facts;
use super::github::{AccountId, Permission};
use tehas_ports::{
    Account, AccountKind, Got, Identity, Login, Outcome, Passing, ProjectName, Realm, Refusal,
    Report, Reports, Scope, Secret, Sent, Standing, Token, WebLink,
};

fn down() -> Outcome {
    Outcome::Unavailable {
        why: Passing::Unreachable,
        sent: Sent::Maybe,
    }
}
use super::*;
use std::collections::HashMap;
use std::sync::Arc;
use tehas_core::testdir::TestDir;

const DOMAIN: &str = "example.org";
const P: &str = "plugin-floorplan.example.org";
const Q: &str = "plugin-specs.example.org";
const S: &str = "plugins.example.org";
const T0: u64 = 1_000_000;

#[derive(Default)]
struct Hub {
    // The standing GitHub answers, None for 404; Err for an error.
    level: Option<Got<Option<Standing>>>,
    public: bool,
    // The id the permission answer is about, when not the person's.
    other_id: Option<&'static str>,
    permission_calls: usize,
    token_calls: usize,
    // The state the sign-in link was last asked for.
    link_state: Option<String>,
    // Whether the signed-in person's account carries no id.
    no_id: bool,
    // Whether the sign-in link answers an error instead of the page.
    link_fails: bool,
}

#[derive(Clone, Default)]
struct Stub(Arc<Mutex<Hub>>);

impl Stub {
    fn set(&self, f: impl FnOnce(&mut Hub)) {
        f(&mut lock(&self.0));
    }
    fn calls(&self) -> (usize, usize) {
        let h = lock(&self.0);
        (h.token_calls, h.permission_calls)
    }
}

impl GitHub for Stub {
    fn permission(&self, login: &str) -> Got<Permission> {
        assert_eq!(login, "alice");
        let mut h = lock(&self.0);
        h.permission_calls += 1;
        let id = AccountId::new(h.other_id.unwrap_or("7"));
        match h.level.clone().unwrap_or(Ok(Some(Standing::Write))) {
            Err(e) => Err(e),
            Ok(None) => Ok(Permission::None),
            Ok(Some(l)) => Ok(Permission::Of(id, l, "write".into())),
        }
    }
    fn public(&self) -> Got<bool> {
        Ok(lock(&self.0).public)
    }
}

/// The sign-in as the adapter's `Identity` answers it: `sign_in_link` is
/// GitHub's page for the client, carrying the state it was given, and
/// `signed_in` is the person 7 `alice` for the code `good` and no one for
/// any other. Every other question of the port is `Refused(Unsupported)`:
/// the gate signs people in and asks nothing as the factory.
#[derive(Clone, Default)]
struct SignIn(Stub);

impl Reports for SignIn {
    fn take_reports(&mut self) -> Vec<Report> {
        Vec::new()
    }
}

impl Identity for SignIn {
    fn me(&mut self) -> Got<Account> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
    fn standing(&mut self, _: &AccountId) -> Got<Standing> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
    fn account(&mut self, _: &AccountId) -> Got<Account> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
    fn account_by_login(&mut self, _: &Login) -> Got<Account> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
    fn is_organisation(&mut self, _: &Login) -> Got<bool> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
    fn assignable(&mut self, _: &AccountId) -> Got<bool> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
    fn token(&mut self, _: Scope) -> Got<Token> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
    fn token_over(&mut self, _: Scope, _: &[ProjectName]) -> Got<Token> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
    fn sign_in_link(&self, state: &SignInState) -> Got<WebLink> {
        if lock(&self.0 .0).link_fails {
            return Err(Outcome::Refused(Refusal::Invalid));
        }
        lock(&self.0 .0).link_state = Some(state.as_str().to_string());
        WebLink::new(format!(
            "https://github.example/login/oauth/authorize?client_id=Iv1.client\
             &redirect_uri=https%3A%2F%2Fplugins.example.org%2F_auth%2Fcallback&state={}",
            state.as_str()
        ))
        .map_err(|_| Outcome::Refused(Refusal::Invalid))
    }
    fn signed_in(&mut self, code: &SignInCode) -> Got<(Account, Secret)> {
        lock(&self.0 .0).token_calls += 1;
        if code.as_str() != "good" {
            return Err(Outcome::Forbidden);
        }
        let mut who = Account::new(Realm::CodeHost, Login::new("alice"), AccountKind::Person);
        if !lock(&self.0 .0).no_id {
            who.id = Some(AccountId::new("7"));
        }
        Ok((who, Secret::new("person-token")))
    }
}

/// The sign-in factory of the tests: each request gets its own handle, a
/// clone of the same fake, as the production factory makes its own from
/// the adapter's site.
#[derive(Clone)]
struct SigninFactory(SignIn);

impl Signins for SigninFactory {
    fn handle(&self) -> Got<Box<dyn Identity + Send>> {
        Ok(Box::new(self.0.clone()))
    }
}

struct Books(HashMap<String, Facts>);

impl Catalog for Books {
    fn facts(&self, name: &str) -> Option<Facts> {
        self.0.get(name).cloned()
    }
}

#[derive(Clone, Default)]
struct Runner(Arc<Mutex<(Vec<String>, Option<Press>)>>);

impl Refresh for Runner {
    fn ask(&self, plugin: &str, action: &str, login: &str) -> Press {
        let mut r = lock(&self.0);
        r.0.push(format!("{plugin} {action} {login}"));
        r.1.clone().unwrap_or(Press::Asked)
    }
}

struct Fix {
    gate: Gate,
    hub: Stub,
    runner: Runner,
    dir: TestDir,
}

fn facts(kit: bool) -> Facts {
    Facts {
        view: true,
        kit,
        actions: vec!["refresh".to_string()],
        paths: vec![("/".to_string(), true)],
        keep: kit,
        version: None,
    }
}

fn fixture_with(access: Level, domain: &str, one_level: bool) -> Fix {
    let mut books = HashMap::new();
    books.insert("floorplan".to_string(), facts(true));
    books.insert("specs".to_string(), facts(false));
    fixture_of(access, domain, one_level, TestDir::new("gate"), |_| {
        Box::new(Books(books))
    })
}

/// A gate on `dir`, its catalog made by `catalog` from the home.
fn fixture_of(
    access: Level,
    domain: &str,
    one_level: bool,
    dir: TestDir,
    catalog: impl FnOnce(&std::path::Path) -> Box<dyn Catalog>,
) -> Fix {
    let view = dir.join("plugins/floorplan/view");
    std::fs::create_dir_all(view.join("sub")).unwrap();
    std::fs::write(view.join("index.html"), "<!doctype html><p>map</p>").unwrap();
    std::fs::write(view.join("sub/index.html"), "<p>sub</p>").unwrap();
    std::fs::write(view.join("app.js"), "console.log(1)").unwrap();
    std::fs::create_dir_all(view.join("_kit")).unwrap();
    std::fs::write(view.join("_kit/press.js"), "planted").unwrap();
    std::fs::write(view.join("_session"), "planted").unwrap();
    let kit = dir.join("fun/kit");
    std::fs::create_dir_all(kit.join("vendor")).unwrap();
    std::fs::write(
        kit.join("MANIFEST"),
        format!(
            "kit 1\nfile {} 3 press.js\nfile {} 3 vendor/solid.js\nfile cc 3 vendor/solid.d.ts\n",
            tehas_core::sum::sha256_hex(b"p()"),
            tehas_core::sum::sha256_hex(b"s()")
        ),
    )
    .unwrap();
    std::fs::write(kit.join("press.js"), "p()").unwrap();
    std::fs::write(kit.join("vendor/solid.js"), "s()").unwrap();
    std::fs::write(kit.join("island.js"), "not listed").unwrap();
    let catalog = catalog(&dir);
    let hub = Stub::default();
    let runner = Runner::default();
    let gate = Gate::new(
        Settings {
            domain: domain.to_string(),
            one_level,
            plugins: vec!["floorplan".into(), "specs".into()],
            access,
            home: dir.to_path_buf(),
        },
        Box::new(hub.clone()),
        Box::new(SigninFactory(SignIn(hub.clone()))),
        catalog,
        Box::new(runner.clone()),
    );
    let f = Fix {
        gate,
        hub,
        runner,
        dir,
    };
    swap(&f);
    f
}

/// The policy of `doc`, worked out as a refresh works it out.
fn of(doc: &[u8], dashboard: &str) -> Result<String, csp::Refused> {
    csp::blocks(doc).map(|b| csp::policy(&b, dashboard))
}

/// The policies of the fixture's view kept, as a refresh keeps them when
/// it swaps the view in: into a `_tehas` made new, the stamps a case wrote
/// put back after.
fn swap(f: &Fix) {
    let view = f.dir.join("plugins/floorplan/view");
    let own = view.join("_tehas");
    let stamps: Vec<_> = ["commit", "version"]
        .into_iter()
        .filter_map(|s| Some((own.join(s), std::fs::read(own.join(s)).ok()?)))
        .collect();
    let _ = std::fs::remove_dir_all(&own);
    csp::keep(&view, KIT_MAP).unwrap();
    for (at, bytes) in stamps {
        std::fs::write(at, bytes).unwrap();
    }
}

fn fixture() -> Fix {
    fixture_with(Level::Write, DOMAIN, false)
}

/// A top-level navigation from another site, such as a link in a mail.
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

/// A fetch of the page's own script.
fn fetch(host: &str, target: &str, cookies: &str) -> Request {
    let mut h = vec![
        ("Host", host),
        ("Sec-Fetch-Mode", "cors"),
        ("Sec-Fetch-Site", "same-origin"),
    ];
    if !cookies.is_empty() {
        h.push(("Cookie", cookies));
    }
    Request::new("GET", target, &h)
}

fn post(host: &str, target: &str, cookies: &str) -> Request {
    let origin = format!("https://{host}");
    let mut r = fetch(host, target, cookies);
    r.method = "POST".into();
    r.headers.push(("Origin".into(), origin));
    r
}

/// The value a Set-Cookie of the answer gives `name`.
fn set(r: &Response, name: &str) -> Option<String> {
    r.headers
        .iter()
        .filter(|(k, _)| k == "Set-Cookie")
        .filter_map(|(_, v)| v.strip_prefix(&format!("{name}=")))
        .map(|v| v.split(';').next().unwrap().to_string())
        .next()
}

/// The answer to `req`, after the gate's own redirect on the same name.
fn follow(f: &Fix, req: &Request) -> Response {
    let r = f.gate.answer(req, T0);
    let host = req.one("Host").unwrap().unwrap().to_string();
    let own = format!("https://{host}");
    match location(&r).strip_prefix(&own) {
        Some(to) if r.status == 303 => {
            let mut next = req.clone();
            next.target = to.to_string();
            f.gate.answer(&next, T0)
        }
        _ => r,
    }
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

/// Signs in on `host` from no session at `plugins.<domain>`: the ask, the
/// pass, GitHub's callback and the take. The session's cookie on `host`.
fn sign_in(f: &Fix, host: &str, now: u64) -> String {
    let s = sign_in_full(f, host, now);
    s.0
}

/// As [`sign_in`], also the session's cookie on `plugins.<domain>`.
fn sign_in_full(f: &Fix, host: &str, now: u64) -> (String, String) {
    let ask = f.gate.answer(&nav(host, "/_auth/ask?back=/sub/", ""), now);
    assert_eq!(ask.status, 303);
    let nonce = set(&ask, auth::ASK).unwrap();
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), ""), now);
    assert_eq!(pass.status, 303, "{}", location(&pass));
    let github = location(&pass);
    assert!(github.starts_with("https://github.example/login/oauth/authorize?client_id=Iv1.client&redirect_uri=https%3A%2F%2Fplugins.example.org%2F_auth%2Fcallback&state="), "{github}");
    // The link is the one the sign-in was asked for, carrying this flow's
    // state: the gate hands the state to `Identity` and sends the browser
    // where the answer says.
    assert_eq!(
        lock(&f.hub.0).link_state.as_deref(),
        Some(q(&github, "state").as_str())
    );
    assert!(auth::is_id(&q(&github, "state")), "{github}");
    let signin = set(&pass, auth::SIGNIN).unwrap();
    let back = format!("/_auth/callback?code=good&state={}", q(&github, "state"));
    let cb = f
        .gate
        .answer(&nav(S, &back, &format!("{}={signin}", auth::SIGNIN)), now);
    assert_eq!(cb.status, 303);
    let s_session = set(&cb, auth::SESSION).unwrap();
    let take = location(&cb);
    assert!(
        take.starts_with(&format!("https://{host}/_auth/take?code=")),
        "{take}"
    );
    let took = f.gate.answer(
        &nav(host, &target(&take), &format!("{}={nonce}", auth::ASK)),
        now,
    );
    assert_eq!(took.status, 303);
    assert_eq!(location(&took), format!("https://{host}/sub/"));
    (
        format!("{}={}", auth::SESSION, set(&took, auth::SESSION).unwrap()),
        format!("{}={s_session}", auth::SESSION),
    )
}

/// The list the web part names; every answer carries it, a page or not.
/// Written out, not `csp::PERMISSIONS`, so the constant cannot drift from
/// the spec unnoticed.
const PERMISSIONS: &str =
    "camera=(), microphone=(), geolocation=(), usb=(), payment=(), clipboard-read=()";

const BASE: [(&str, &str); 5] = [
    ("Cache-Control", "private, no-store"),
    ("Vary", "Cookie"),
    ("Cross-Origin-Resource-Policy", "same-origin"),
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
];

fn assert_base(r: &Response, what: &str) {
    for (k, v) in BASE {
        assert_eq!(r.header(k), Some(v), "{k} on {what}");
    }
    assert_eq!(
        r.header("Permissions-Policy"),
        Some(PERMISSIONS),
        "Permissions-Policy on {what}"
    );
    assert!(
        r.header("Content-Security-Policy").is_some(),
        "CSP on {what}"
    );
    assert!(
        !r.headers
            .iter()
            .any(|(k, _)| k.to_ascii_lowercase().starts_with("access-control-")),
        "{what}"
    );
}

#[test]
fn every_answer_carries_the_gates_headers_errors_included() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    std::fs::write(
        f.dir.join("plugins/floorplan/view/bad.html"),
        "<a onclick=x()>",
    )
    .unwrap();
    swap(&f);
    let mut dup = fetch(P, "/", &c);
    dup.headers.push(("Host".into(), P.into()));
    let mut other = fetch(P, "/", "");
    other.method = "PUT".into();
    let mut opt = fetch(P, "/", "");
    opt.method = "OPTIONS".into();
    let cases: Vec<(&str, Request, u16)> = vec![
        ("unknown host", nav("uat-1.example.org", "/", ""), 404),
        ("two hosts", dup, 400),
        ("options", opt, 403),
        ("put", other, 405),
        (
            "cross-site fetch",
            Request::new(
                "GET",
                "/",
                &[
                    ("Host", P),
                    ("Sec-Fetch-Mode", "cors"),
                    ("Sec-Fetch-Site", "same-site"),
                ],
            ),
            403,
        ),
        ("sign-in page", nav(P, "/", ""), 200),
        ("no session", fetch(P, "/_actions", ""), 401),
        ("page", nav(P, "/", &c), 200),
        ("file", fetch(P, "/_kit/vendor/solid.js", &c), 200),
        ("refused page", nav(P, "/bad.html", &c), 500),
        ("missing", fetch(P, "/nope.js", &c), 404),
        ("reserved", fetch(P, "/_frame/x", &c), 404),
        ("kit", fetch(P, "/_kit/press.js", &c), 200),
        ("actions", fetch(P, "/_actions", &c), 200),
        ("hooks", nav(P, "/_hooks/12", &c), 404),
        ("redirect", nav(P, "/_auth/ask", ""), 303),
        ("stale code", nav(P, "/_auth/take?code=x", ""), 403),
        ("sign-in name", nav(S, "/", ""), 404),
        ("start", nav(S, "/_auth/start?for=floorplan", ""), 303),
        (
            "upgrade",
            Request::new(
                "GET",
                "/",
                &[
                    ("Host", P),
                    ("Sec-Fetch-Mode", "navigate"),
                    ("Sec-Fetch-Site", "same-origin"),
                    ("Upgrade", "websocket"),
                ],
            ),
            404,
        ),
    ];
    for (what, req, status) in cases {
        let r = f.gate.answer(&req, T0 + 1);
        assert_eq!(r.status, status, "{what}");
        assert_base(&r, what);
    }
    let mut busy = Response::empty(503);
    base(&mut busy, "https://example.org");
    assert_base(&busy, "busy");
}

#[test]
fn a_page_carries_the_browsers_policy_and_the_same_permissions_as_a_file() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let r = f.gate.answer(&nav(P, "/", &c), T0);
    assert_eq!(r.header("Permissions-Policy"), Some(PERMISSIONS));
    assert_eq!(
        r.header("Cross-Origin-Opener-Policy"),
        Some("same-origin-allow-popups")
    );
    let policy = r.header("Content-Security-Policy").unwrap();
    assert!(
        policy.contains("frame-ancestors 'self' https://example.org;"),
        "{policy}"
    );
    let js = f.gate.answer(&fetch(P, "/app.js", &c), T0);
    assert_eq!(
        js.header("Content-Type"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(
        js.header("Permissions-Policy"),
        r.header("Permissions-Policy")
    );
    let kept = f.dir.join("plugins/floorplan/keep/p-1");
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("v2.html"), "<p>v2</p>").unwrap();
    let framed = f.gate.answer(&fetch(P, "/_frame/p-1/v2.html", &c), T0);
    assert_eq!(framed.status, 200);
    assert_eq!(
        framed.header("Permissions-Policy"),
        r.header("Permissions-Policy")
    );
}

#[test]
fn options_is_403_with_no_session_lookup() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let before = f.hub.calls();
    let mut opt = fetch(P, "/", &c);
    opt.method = "OPTIONS".into();
    // A session due for its check would ask GitHub if it were looked up.
    let r = f.gate.answer(&opt, T0 + auth::CHECK + 1);
    assert_eq!(r.status, 403);
    assert!(r.body.is_empty());
    assert_eq!(f.hub.calls(), before);
}

#[test]
fn the_whole_host_is_matched_against_the_settings_names() {
    let f = fixture();
    for host in [P, Q, "PLUGIN-FLOORPLAN.example.org"] {
        assert_eq!(f.gate.answer(&nav(host, "/", ""), T0).status, 200, "{host}");
    }
    assert_eq!(
        f.gate
            .answer(&nav(S, "/_auth/start?for=specs", ""), T0)
            .status,
        303
    );
    for host in [
        "plugin-floorplan.example.org.evil.test",
        "plugin-floorplan.example.org:443",
        "plugin-other.example.org",
        "plugin-floorplan.other.org",
        "x.plugin-floorplan.example.org",
        "plugin-floorplan",
        "uat-1.example.org",
        "example.org",
        "",
    ] {
        let mut r = f.gate.answer(&nav(host, "/", ""), T0);
        assert_eq!(r.status, 404, "{host}");
        assert_eq!(String::from_utf8(r.bytes()).unwrap(), NO_PLUGIN, "{host}");
    }
    let none = Request::new("GET", "/", &[("Sec-Fetch-Mode", "navigate")]);
    assert_eq!(f.gate.answer(&none, T0).status, 404);
}

#[test]
fn one_level_names_join_the_label_with_a_dash() {
    let f = fixture_with(Level::Write, "demo.example.org", true);
    assert_eq!(
        f.gate.plugin_host("floorplan"),
        "plugin-floorplan-demo.example.org"
    );
    assert_eq!(f.gate.signin_host(), "plugins-demo.example.org");
    // The address GitHub is told to come back to is that name's callback.
    assert_eq!(
        signin_callback("demo.example.org", true),
        format!("https://{}/_auth/callback", f.gate.signin_host())
    );
    let r = f.gate.answer(
        &nav("plugins-demo.example.org", "/_auth/start?for=floorplan", ""),
        T0,
    );
    assert_eq!(
        location(&r),
        "https://plugin-floorplan-demo.example.org/_auth/ask?back=%2F"
    );
    let r = f
        .gate
        .answer(&nav("plugin-floorplan-demo.example.org", "/", ""), T0);
    assert_eq!(r.status, 200);
    for host in [
        "plugin-floorplan.demo.example.org",
        "plugins.demo.example.org",
    ] {
        assert_eq!(f.gate.answer(&nav(host, "/", ""), T0).status, 404, "{host}");
    }
}

#[test]
fn a_request_from_another_site_is_refused_unless_it_is_a_navigation() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    // A preview's script, the same site: not the same origin.
    for site in ["same-site", "cross-site", "none"] {
        let r = Request::new(
            "GET",
            "/_actions",
            &[
                ("Host", P),
                ("Sec-Fetch-Mode", "no-cors"),
                ("Sec-Fetch-Site", site),
                ("Cookie", &c),
            ],
        );
        assert_eq!(f.gate.answer(&r, T0).status, 403, "{site}");
    }
    let bare = Request::new("GET", "/_actions", &[("Host", P), ("Cookie", &c)]);
    assert_eq!(f.gate.answer(&bare, T0).status, 403);
    // A navigation from another site gets the page.
    assert_eq!(f.gate.answer(&nav(P, "/", &c), T0).status, 200);
    // A press needs the name's own Origin and same-origin.
    let mut wrong = post(P, "/_actions/refresh", &c);
    wrong.headers.retain(|(k, _)| k != "Origin");
    wrong
        .headers
        .push(("Origin".into(), "https://uat-1.example.org".into()));
    assert_eq!(f.gate.answer(&wrong, T0).status, 403);
    let mut no_origin = post(P, "/_actions/refresh", &c);
    no_origin.headers.retain(|(k, _)| k != "Origin");
    assert_eq!(f.gate.answer(&no_origin, T0).status, 403);
    let mut no_site = post(P, "/_actions/refresh", &c);
    no_site.headers.retain(|(k, _)| k != "Sec-Fetch-Site");
    assert_eq!(f.gate.answer(&no_site, T0).status, 403);
    // A form of another site, a navigation, runs nothing.
    let form = Request::new(
        "POST",
        "/_actions/refresh",
        &[
            ("Host", P),
            ("Sec-Fetch-Mode", "navigate"),
            ("Sec-Fetch-Site", "same-site"),
            ("Origin", "https://uat-1.example.org"),
            ("Cookie", &c),
        ],
    );
    assert_eq!(f.gate.answer(&form, T0).status, 403);
    let mut forged = form.clone();
    forged.headers.retain(|(k, _)| k != "Origin");
    forged
        .headers
        .push(("Origin".into(), format!("https://{P}")));
    assert_eq!(f.gate.answer(&forged, T0).status, 403);
    assert!(lock(&f.runner.0).0.is_empty());
}

#[test]
fn a_path_is_normalised_before_it_is_matched() {
    for (raw, want) in [
        ("/", Some("/")),
        ("/a/../b", Some("/b")),
        ("//a//b/", Some("/a/b")),
        ("/./a/%2e/b", Some("/a/b")),
        ("/a/%2E%2e/b", Some("/b")),
        ("/%5fkit/x", Some("/_kit/x")),
        ("/a?x=/../..", Some("/a")),
        ("/..", None),
        ("/a/../..", None),
        ("/%2e%2e/etc/passwd", None),
        ("/a%2fb", None),
        ("/a%2Fb", None),
        ("/a%5cb", None),
        ("/a\\b", None),
        ("/a%00", None),
        ("/a%zz", None),
        ("/%ff", None),
        ("a", None),
        ("*", None),
        ("https://evil.test/a", None),
    ] {
        assert_eq!(
            path::normalise(raw).map(|p| p.text()).as_deref(),
            want,
            "{raw}"
        );
    }
}

#[test]
fn a_file_of_the_view_is_served_and_nothing_outside_it() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    std::fs::write(f.dir.join("plugins/floorplan/secret.txt"), "no").unwrap();
    std::os::unix::fs::symlink(
        f.dir.join("plugins/floorplan/secret.txt"),
        f.dir.join("plugins/floorplan/view/link.txt"),
    )
    .unwrap();
    let body = |t: &str| {
        let mut r = f.gate.answer(&nav(P, t, &c), T0);
        (r.status, String::from_utf8(r.bytes()).unwrap())
    };
    assert_eq!(body("/sub/"), (200, "<p>sub</p>".into()));
    assert_eq!(body("/sub").0, 200);
    assert!(body("/").1.contains("map"));
    assert_eq!(body("//app.js"), (200, "console.log(1)".into()));
    assert_eq!(body("/sub/%2e%2e/app.js").0, 200);
    for t in [
        "/../secret.txt",
        "/%2e%2e/secret.txt",
        "/link.txt",
        "/nope",
        "/sub/..%2fsecret.txt",
    ] {
        assert_eq!(body(t).0, 404, "{t}");
    }
}

#[test]
fn a_kept_file_is_framed_sandboxed_and_only_by_its_own_view() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let keep = f.dir.join("plugins/floorplan/keep/p-1");
    std::fs::create_dir_all(&keep).unwrap();
    std::fs::write(
        keep.join("v2.html"),
        "<p onclick=\"x()\">proto</p><script>steal()</script>",
    )
    .unwrap();
    std::fs::write(keep.join("shot.png"), "png").unwrap();
    std::fs::write(keep.join("run.js"), "x()").unwrap();
    std::fs::write(f.dir.join("plugins/floorplan/secret.html"), "no").unwrap();
    std::os::unix::fs::symlink(
        f.dir.join("plugins/floorplan/secret.html"),
        keep.join("link.html"),
    )
    .unwrap();
    let mut r = f.gate.answer(&fetch(P, "/_frame/p-1/v2.html", &c), T0);
    assert_eq!(r.status, 200);
    assert_eq!(r.header("Content-Type"), Some("text/html; charset=utf-8"));
    let policy = r.header("Content-Security-Policy").unwrap().to_string();
    // Whatever the page holds runs nothing: sandboxed without scripts.
    assert!(policy.ends_with("sandbox allow-same-origin"), "{policy}");
    assert!(!policy.contains("script-src"), "{policy}");
    assert!(
        policy.contains(&format!("frame-ancestors https://{P}")),
        "{policy}"
    );
    assert_eq!(r.header("Cache-Control"), Some("private, no-store"));
    assert_eq!(
        r.header("Cross-Origin-Resource-Policy"),
        Some("same-origin")
    );
    assert!(String::from_utf8(r.bytes()).unwrap().contains("proto"));
    let img = f.gate.answer(&fetch(P, "/_frame/p-1/shot.png", &c), T0);
    assert_eq!(img.header("Content-Type"), Some("image/png"));
    for t in [
        "/_frame/p-1/run.js",
        "/_frame/p-1/link.html",
        "/_frame/p-1",
        "/_frame/p-1/../../secret.html",
        "/_frame/p-1/none.html",
    ] {
        assert_eq!(f.gate.answer(&fetch(P, t, &c), T0).status, 404, "{t}");
    }
    // No session: no frame.
    assert_eq!(
        f.gate
            .answer(&fetch(P, "/_frame/p-1/v2.html", ""), T0)
            .status,
        401
    );
    // Another site's fetch: refused before anything is read.
    let mut cross = fetch(P, "/_frame/p-1/v2.html", &c);
    cross.headers.retain(|(k, _)| k != "Sec-Fetch-Site");
    cross
        .headers
        .push(("Sec-Fetch-Site".into(), "cross-site".into()));
    assert_eq!(f.gate.answer(&cross, T0).status, 403);
}

#[test]
fn a_plugin_without_kept_files_frames_nothing() {
    let f = fixture();
    let host = f.gate.plugin_host("specs");
    let c = sign_in(&f, &host, T0);
    let keep = f.dir.join("plugins/specs/keep/p-1");
    std::fs::create_dir_all(&keep).unwrap();
    std::fs::write(keep.join("v2.html"), "<p>x</p>").unwrap();
    assert_eq!(
        f.gate
            .answer(&fetch(&host, "/_frame/p-1/v2.html", &c), T0)
            .status,
        404
    );
}

#[test]
fn paths_of_underscore_are_the_gates_whatever_the_view_holds() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let mut r = f.gate.answer(&fetch(P, "/_kit/press.js", &c), T0);
    assert_eq!(r.bytes(), b"p()".to_vec());
    let mut s = f.gate.answer(&fetch(P, "/_session", &c), T0);
    assert_eq!(s.bytes(), br#"{"signed": true}"#.to_vec());
    for t in [
        "/_frame/x",
        "/_frame",
        "/_relay/a",
        "/_console/a",
        "/_x",
        "/_",
        "/_auth/other",
        "/_hooks/abc",
        "/_hooks/0",
        "/_actions/refresh/x",
    ] {
        assert_eq!(f.gate.answer(&fetch(P, t, &c), T0).status, 404, "{t}");
    }
}

#[test]
fn a_request_with_no_session_gets_the_sign_in_page_or_401() {
    let f = fixture();
    let mut page = f.gate.answer(&nav(P, "/sub/?x=1", ""), T0);
    assert_eq!(page.status, 200);
    let text = String::from_utf8(page.bytes()).unwrap();
    assert!(
        text.contains("href=\"https://plugins.example.org/_auth/start?for=floorplan&amp;back=%2Fsub%2F\" target=\"_blank\""),
        "{text}"
    );
    assert!(text.contains("/_session"));
    let policy = page.header("Content-Security-Policy").unwrap();
    assert!(policy.contains("script-src 'self' 'sha256-"), "{policy}");
    for req in [
        fetch(P, "/sub/index.html", ""),
        fetch(P, "/_kit/press.js", ""),
        fetch(P, "/_actions", ""),
        fetch(P, "/_session", ""),
        post(P, "/_actions/refresh", ""),
        post(P, "/_signout", ""),
        fetch(
            P,
            "/_actions",
            &format!("{}={}", auth::SESSION, "0".repeat(64)),
        ),
    ] {
        let r = f.gate.answer(&req, T0);
        assert_eq!(r.status, 401, "{}", req.target);
        assert!(r.body.is_empty());
    }
}

#[test]
fn a_session_ends_after_two_hours_unused_or_twelve_in_all() {
    let f = fixture();
    let ok = |c: &str, t| f.gate.answer(&fetch(P, "/_actions", c), t).status;
    let c = sign_in(&f, P, T0);
    assert_eq!(ok(&c, T0 + auth::IDLE), 200);
    assert_eq!(ok(&c, T0 + 2 * auth::IDLE + 1), 401);
    let c = sign_in(&f, P, T0);
    let ok = |t| ok(&c, t);
    let mut t = T0;
    while t + 3600 <= T0 + auth::TOTAL {
        t += 3600;
        assert_eq!(ok(t), 200, "{t}");
    }
    assert_eq!(ok(T0 + auth::TOTAL + 1), 401);
}

/// A hand-off to another name keeps the GitHub sign-in's start: the new
/// session ends 12 hours after that sign-in, not 12 hours after the hand-off.
#[test]
fn a_hand_off_keeps_the_first_sign_ins_start() {
    let f = fixture();
    let (_, s) = sign_in_full(&f, P, T0);
    let late = T0 + auth::TOTAL - 3600;
    let mut t = T0;
    while t + 3600 <= late {
        t += 3600;
        assert_eq!(f.gate.answer(&fetch(S, "/_session", &s), t).status, 200);
    }
    let ask = f.gate.answer(&nav(Q, "/_auth/ask", ""), late);
    let nonce = set(&ask, auth::ASK).unwrap();
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), &s), late);
    assert_eq!(pass.status, 303);
    let took = f.gate.answer(
        &nav(
            Q,
            &target(&location(&pass)),
            &format!("{}={nonce}", auth::ASK),
        ),
        late,
    );
    assert_eq!(took.status, 303);
    let d = format!("{}={}", auth::SESSION, set(&took, auth::SESSION).unwrap());
    let ok = |t| f.gate.answer(&fetch(Q, "/_session", &d), t).status;
    assert_eq!(ok(T0 + auth::TOTAL), 200);
    assert_eq!(ok(T0 + auth::TOTAL + 1), 401);
}

/// A code made in the last seconds of the 12 hours and taken after them
/// opens no session.
#[test]
fn a_hand_off_taken_after_the_twelve_hours_is_refused() {
    let f = fixture();
    let (_, s) = sign_in_full(&f, P, T0);
    let late = T0 + auth::TOTAL - 10;
    let mut t = T0;
    while t + 3600 <= late {
        t += 3600;
        assert_eq!(f.gate.answer(&fetch(S, "/_session", &s), t).status, 200);
    }
    let ask = f.gate.answer(&nav(Q, "/_auth/ask", ""), late);
    let nonce = set(&ask, auth::ASK).unwrap();
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), &s), late);
    assert_eq!(pass.status, 303);
    let took = f.gate.answer(
        &nav(
            Q,
            &target(&location(&pass)),
            &format!("{}={nonce}", auth::ASK),
        ),
        late + 30,
    );
    assert_eq!(took.status, 403);
    assert!(set(&took, auth::SESSION).is_none());
}

#[test]
fn access_is_checked_again_every_ten_minutes_by_user_id() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let calls = f.hub.calls().1;
    let ok = |t| f.gate.answer(&fetch(P, "/_actions", &c), t).status;
    assert_eq!(ok(T0 + auth::CHECK - 1), 200);
    assert_eq!(f.hub.calls().1, calls);
    assert_eq!(ok(T0 + auth::CHECK), 200);
    assert_eq!(f.hub.calls().1, calls + 1);
    // GitHub's error is a refusal, and the session stays for the next ask.
    f.hub.set(|h| h.level = Some(Err(down())));
    assert_eq!(ok(T0 + 2 * auth::CHECK), 503);
    // The login now names someone else: a renamed and reused login.
    f.hub.set(|h| {
        h.level = None;
        h.other_id = Some("8");
    });
    assert_eq!(ok(T0 + 2 * auth::CHECK + 1), 401);
    f.hub.set(|h| h.other_id = None);
    assert_eq!(ok(T0 + 2 * auth::CHECK + 2), 401);
}

/// The account's id is compared whole: a login that GitHub now says is
/// another spelling of the number is someone else, and every session ends.
#[test]
fn only_the_same_account_id_keeps_a_session() {
    for other in ["07", "7 ", "", "70"] {
        let f = fixture();
        let c = sign_in(&f, P, T0);
        f.hub.set(|h| h.other_id = Some(other));
        let at = T0 + auth::CHECK;
        assert_eq!(
            f.gate.answer(&fetch(P, "/_actions", &c), at).status,
            401,
            "{other:?}"
        );
        f.hub.set(|h| h.other_id = None);
        assert_eq!(
            f.gate.answer(&fetch(P, "/_actions", &c), at + 1).status,
            401,
            "{other:?}"
        );
    }
}

/// Authorisation is by the account's id: a sign-in whose account carries
/// no id is refused before any ask, and no session opens. The gate says so
/// as a GitHub it could not read from, and reads no permission.
#[test]
fn an_account_with_no_id_is_refused_before_any_ask() {
    let f = fixture();
    f.hub.set(|h| h.no_id = true);
    let ask = f.gate.answer(&nav(P, "/_auth/ask?back=/", ""), T0);
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), ""), T0);
    let signin = set(&pass, auth::SIGNIN).unwrap();
    let state = q(&location(&pass), "state");
    let cb = f.gate.answer(
        &nav(
            S,
            &format!("/_auth/callback?code=good&state={state}"),
            &format!("{}={signin}", auth::SIGNIN),
        ),
        T0,
    );
    assert_eq!(cb.status, 503);
    // One trade, and no permission asked: the account named no one.
    assert_eq!(f.hub.calls(), (1, 0));
}

/// The link is the adapter's answer: when it answers an error the pass
/// fails closed with a 500 and sets no sign-in cookie.
#[test]
fn a_failing_sign_in_link_gives_a_500_and_no_cookie() {
    let f = fixture();
    f.hub.set(|h| h.link_fails = true);
    let ask = f.gate.answer(&nav(P, "/_auth/ask?back=/", ""), T0);
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), ""), T0);
    assert_eq!(pass.status, 500);
    assert!(set(&pass, auth::SIGNIN).is_none());
}

#[test]
fn losing_access_signs_out_every_session_of_the_person() {
    let f = fixture();
    let (c, s) = sign_in_full(&f, P, T0);
    f.hub.set(|h| h.level = Some(Ok(None)));
    assert_eq!(
        f.gate
            .answer(&fetch(P, "/_actions", &c), T0 + auth::CHECK)
            .status,
        401
    );
    assert_eq!(
        f.gate
            .answer(&fetch(S, "/_session", &s), T0 + auth::CHECK)
            .status,
        401
    );
}

#[test]
fn an_account_without_an_id_is_nobody_to_the_session_book() {
    // The gate refuses an account without an id before any ask; the book
    // holds the rule behind it: only two ids are one person, so an
    // account without one checks no session and ends none.
    let mut book = auth::Memory::default();
    let mut alice = Account::new(Realm::CodeHost, Login::new("alice"), AccountKind::Person);
    alice.id = Some(AccountId::new("7"));
    let id = book.open(Site::SignIn, alice.clone(), T0, T0, T0).unwrap();
    let nobody = Account::new(Realm::CodeHost, Login::new("alice"), AccountKind::Person);
    book.checked(&nobody, T0 + 60);
    book.end(&nobody);
    assert!(book.session(&id, &Site::SignIn, T0 + 60).is_some());
    book.end(&alice);
    assert!(book.session(&id, &Site::SignIn, T0 + 60).is_none());
}

#[test]
fn sign_out_ends_the_persons_sessions_on_every_name() {
    let f = fixture();
    let (c, s) = sign_in_full(&f, P, T0);
    // The second name takes its session from plugins.<domain>: no GitHub
    // sign-in again.
    let tokens = f.hub.calls().0;
    let ask = f.gate.answer(&nav(Q, "/_auth/ask", ""), T0);
    let nonce = set(&ask, auth::ASK).unwrap();
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), &s), T0);
    let take = location(&pass);
    assert!(
        take.starts_with("https://plugin-specs.example.org/_auth/take?code="),
        "{take}"
    );
    let took = f.gate.answer(
        &nav(Q, &target(&take), &format!("{}={nonce}", auth::ASK)),
        T0,
    );
    let d = format!("{}={}", auth::SESSION, set(&took, auth::SESSION).unwrap());
    assert_eq!(f.hub.calls().0, tokens);
    assert_eq!(f.gate.answer(&fetch(Q, "/_session", &d), T0).status, 200);

    let out = f.gate.answer(&post(P, "/_signout", &c), T0);
    assert_eq!(out.status, 200);
    let cleared = out.headers.iter().any(|(k, v)| {
        k == "Set-Cookie" && v.starts_with("__Host-tehas-plugin=;") && v.contains("Max-Age=0")
    });
    assert!(cleared);
    for (host, cookie) in [(P, &c), (Q, &d), (S, &s)] {
        assert_eq!(
            f.gate.answer(&fetch(host, "/_session", cookie), T0).status,
            401,
            "{host}"
        );
    }
    // A GET is no sign-out.
    let (c, _) = sign_in_full(&f, P, T0);
    assert_eq!(f.gate.answer(&fetch(P, "/_signout", &c), T0).status, 405);
    assert_eq!(f.gate.answer(&fetch(P, "/_session", &c), T0).status, 200);
}

#[test]
fn the_cookies_are_host_only_https_only_and_out_of_scripts_reach() {
    assert_eq!(
        auth::set_cookie(auth::SESSION, "v", None),
        "__Host-tehas-plugin=v; Path=/; Secure; HttpOnly; SameSite=Lax"
    );
    let id = "a".repeat(64);
    let h = |v: &str| vec![("Cookie".to_string(), v.to_string())];
    assert_eq!(
        auth::cookie(&h(&format!("x=1; {}={id}", auth::SESSION)), auth::SESSION),
        Some(id.clone())
    );
    // Twice, or not one of the gate's ids: none.
    assert_eq!(
        auth::cookie(
            &h(&format!("{0}={id}; {0}={id}", auth::SESSION)),
            auth::SESSION
        ),
        None
    );
    assert_eq!(
        auth::cookie(&h(&format!("{}=short", auth::SESSION)), auth::SESSION),
        None
    );
}

/// The steps of a hand-off up to the code: the ask's nonce and the take's
/// address.
fn hand_off(f: &Fix, host: &str, back: &str, now: u64) -> (String, String) {
    let (_, s) = sign_in_full(f, P, now);
    let ask = f
        .gate
        .answer(&nav(host, &format!("/_auth/ask?back={back}"), ""), now);
    let nonce = set(&ask, auth::ASK).unwrap();
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), &s), now);
    (format!("{}={nonce}", auth::ASK), target(&location(&pass)))
}

#[test]
fn a_hand_off_code_works_once_within_a_minute_for_its_name_and_nonce() {
    let f = fixture();
    let (nonce, take) = hand_off(&f, Q, "/", T0);
    assert_eq!(
        f.gate
            .answer(&nav(Q, &take, &nonce), T0 + auth::CODE)
            .status,
        303
    );
    assert_eq!(
        f.gate
            .answer(&nav(Q, &take, &nonce), T0 + auth::CODE)
            .status,
        403
    );

    let (nonce, take) = hand_off(&f, Q, "/", T0);
    assert_eq!(
        f.gate
            .answer(&nav(Q, &take, &nonce), T0 + auth::CODE + 1)
            .status,
        403
    );

    let (nonce, take) = hand_off(&f, Q, "/", T0);
    assert_eq!(f.gate.answer(&nav(P, &take, &nonce), T0).status, 403);
    // Used up by the wrong name.
    assert_eq!(f.gate.answer(&nav(Q, &take, &nonce), T0).status, 403);

    let (_, take) = hand_off(&f, Q, "/", T0);
    assert_eq!(f.gate.answer(&nav(Q, &take, ""), T0).status, 403);

    let (other, _) = hand_off(&f, Q, "/", T0);
    let (_, take) = hand_off(&f, Q, "/", T0);
    assert_eq!(f.gate.answer(&nav(Q, &take, &other), T0).status, 403);

    // The code alone opens nothing.
    let (_, take) = hand_off(&f, Q, "/", T0);
    let r = f.gate.answer(&nav(Q, &take, ""), T0);
    assert!(set(&r, auth::SESSION).is_none());
}

#[test]
fn back_is_a_normalised_path_under_the_asking_name() {
    let f = fixture();
    for (back, want) in [
        ("/sub/../app.js", "/app.js"),
        ("//evil.test/x", "/"),
        ("https://evil.test/", "/"),
        ("/_signout", "/"),
        ("/%2e%2e/x", "/"),
        ("/a%3Fb", "/a%3Fb"),
    ] {
        let (nonce, take) = hand_off(&f, Q, &path::component(back), T0);
        let r = f.gate.answer(&nav(Q, &take, &nonce), T0);
        assert_eq!(location(&r), format!("https://{Q}{want}"), "{back}");
    }
}

#[test]
fn the_asking_name_comes_from_the_settings() {
    let f = fixture();
    assert_eq!(
        f.gate
            .answer(&nav(S, "/_auth/start?for=other", ""), T0)
            .status,
        404
    );
    assert_eq!(f.gate.answer(&nav(S, "/_auth/start", ""), T0).status, 404);
    let r = f
        .gate
        .answer(&nav(S, "/_auth/start?for=specs&back=/a", ""), T0);
    assert_eq!(
        location(&r),
        "https://plugin-specs.example.org/_auth/ask?back=%2Fa"
    );
    // A state no name asked for is refused before GitHub.
    let r = f.gate.answer(
        &nav(S, &format!("/_auth/pass?state={}", "a".repeat(64)), ""),
        T0,
    );
    assert_eq!(r.status, 403);
    assert!(set(&r, auth::SIGNIN).is_none());
    // GitHub's callback needs the flow's nonce.
    let ask = f.gate.answer(&nav(P, "/_auth/ask", ""), T0);
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), ""), T0);
    let state = q(&location(&pass), "state");
    let cb = f.gate.answer(
        &nav(S, &format!("/_auth/callback?code=good&state={state}"), ""),
        T0,
    );
    assert_eq!(cb.status, 403);
    assert_eq!(f.hub.calls().0, 0);
}

#[test]
fn the_persons_token_comes_from_the_flows_code() {
    let f = fixture();
    let ask = f.gate.answer(&nav(P, "/_auth/ask", ""), T0);
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), ""), T0);
    let signin = format!("{}={}", auth::SIGNIN, set(&pass, auth::SIGNIN).unwrap());
    let state = q(&location(&pass), "state");
    let cb = f.gate.answer(
        &nav(
            S,
            &format!("/_auth/callback?code=bad&state={state}"),
            &signin,
        ),
        T0,
    );
    assert_eq!(cb.status, 503);
    assert!(set(&cb, auth::SESSION).is_none());
}

fn level_lets_in(access: Level, has: Got<Option<Standing>>, public: bool) -> u16 {
    let f = fixture_with(access, DOMAIN, false);
    f.hub.set(|h| {
        h.level = Some(has);
        h.public = public;
    });
    let ask = f.gate.answer(&nav(P, "/_auth/ask", ""), T0);
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), ""), T0);
    let signin = format!("{}={}", auth::SIGNIN, set(&pass, auth::SIGNIN).unwrap());
    let state = q(&location(&pass), "state");
    f.gate
        .answer(
            &nav(
                S,
                &format!("/_auth/callback?code=good&state={state}"),
                &signin,
            ),
            T0,
        )
        .status
}

#[test]
fn a_person_gets_in_with_at_least_the_access_asked() {
    use Level::*;
    assert_eq!(level_lets_in(Write, Ok(Some(Standing::Read)), false), 403);
    assert_eq!(level_lets_in(Write, Ok(Some(Standing::Triage)), false), 403);
    assert_eq!(level_lets_in(Write, Ok(Some(Standing::Write)), false), 303);
    assert_eq!(level_lets_in(Write, Ok(Some(Standing::Admin)), false), 303);
    assert_eq!(
        level_lets_in(Admin, Ok(Some(Standing::Maintain)), false),
        403
    );
    assert_eq!(level_lets_in(Read, Ok(Some(Standing::Read)), false), 303);
    assert_eq!(level_lets_in(Write, Ok(None), false), 403);
    assert_eq!(level_lets_in(Read, Ok(Some(Standing::None)), false), 403);
    assert_eq!(level_lets_in(Write, Err(down()), false), 503);
    // A public repository gives every account read.
    assert_eq!(level_lets_in(Read, Ok(Some(Standing::Admin)), true), 403);
    assert_eq!(level_lets_in(Triage, Ok(Some(Standing::Admin)), true), 403);
    assert_eq!(level_lets_in(Write, Ok(Some(Standing::Write)), true), 303);
}

#[test]
fn a_pages_policy_names_the_hashes_of_its_own_blocks() {
    let doc = b"<!doctype html><style>p{color:red}</style><SCRIPT>go()</SCRIPT><script src=\"a.js\"></script><script type=module>m()</script><!-- <a onclick=x> -->";
    let b = csp::blocks(doc).unwrap();
    assert_eq!(b.scripts, vec![csp::hash(b"go()"), csp::hash(b"m()")]);
    assert_eq!(b.styles, vec![csp::hash(b"p{color:red}")]);
    // The sha256 of nothing, as a browser writes it.
    assert_eq!(
        csp::hash(b""),
        "'sha256-47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU='"
    );
    let policy = csp::policy(&b, "https://example.org");
    assert_eq!(
        policy,
        format!(
            "default-src 'none'; script-src 'self' {} {}; style-src 'self' {}; style-src-attr 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; connect-src 'self'; frame-src 'self'; frame-ancestors 'self' https://example.org; form-action 'self'; base-uri 'none'; object-src 'none'; worker-src 'none'; manifest-src 'none'",
            csp::hash(b"go()"),
            csp::hash(b"m()"),
            csp::hash(b"p{color:red}")
        )
    );
    assert_eq!(
        of(b"<p>plain</p>", "https://e")
            .unwrap()
            .matches("sha256")
            .count(),
        0
    );
}

/// The page is read by the tokenizer browsers follow: in a raw text
/// element a `<!--` is text, a `<` and a digit starts no tag, and an
/// attribute's character references are decoded, so none of these hides a
/// handler or a refresh from the policy.
#[test]
fn a_page_is_read_as_a_browser_tokenizes_it() {
    for doc in [
        "<textarea><!--</textarea><img src=x onerror=go()><!-- --></textarea>",
        "<noscript><!--</noscript><img src=x onerror=go()>--></noscript>",
        "<p>a</p><1 title=\"><textarea><!--</textarea><img src=x onerror='go()'><!-- --></textarea> \">",
    ] {
        assert!(
            matches!(csp::blocks(doc.as_bytes()), Err(csp::Refused::Handler(_))),
            "{doc}"
        );
    }
    for doc in [
        "<title><!--</title><meta http-equiv=refresh content=0><!-- --></title>",
        "<!doctype html><body><p>a</p><1 title=\"><textarea><!--</textarea><meta http-equiv=refresh content='0;url=http://127.0.0.1:8766/outside.html'><!-- --></textarea> \">\n</body>",
        "<meta http-equiv=\"&#82;efresh\" content=\"0;url=https://evil.test\">",
    ] {
        assert_eq!(
            csp::blocks(doc.as_bytes()),
            Err(csp::Refused::Refresh),
            "{doc}"
        );
    }
    // A script's text is what the browser hashes: line ends as one line
    // feed, and an escaped `<script>` inside it held to the real end tag.
    let b =
        csp::blocks(b"<script>a\r\nb</script><script><!--<script>x</script>--></script >").unwrap();
    assert_eq!(
        b.scripts,
        vec![csp::hash(b"a\nb"), csp::hash(b"<!--<script>x</script>-->")]
    );
}

/// Inside `<svg>` and `<math>` a browser reads the text of a `title`,
/// `textarea`, `noscript`, `xmp` or `style` as markup, and a `meta` or an
/// `img` there breaks out into the page: none hides a refresh or a handler.
#[test]
fn markup_in_svg_and_math_is_read_as_a_browser_builds_it() {
    let refresh = "<meta http-equiv=refresh content=\"0;url=http://127.0.0.1:8792/landed.html\">";
    for (outer, inner) in [
        ("svg", "title"),
        ("svg", "textarea"),
        ("svg", "noscript"),
        ("svg", "xmp"),
        ("svg", "style"),
        ("svg", "iframe"),
        ("svg", "noembed"),
        ("svg", "noframes"),
        ("math", "title"),
        ("math", "noscript"),
        ("math", "style"),
    ] {
        let doc = format!("<!doctype html><{outer}><{inner}>{refresh}</{inner}></{outer}>");
        assert_eq!(
            csp::blocks(doc.as_bytes()),
            Err(csp::Refused::Refresh),
            "{doc}"
        );
        let doc = format!(
            "<!doctype html><{outer}><{inner}><img src=x onerror=go()></{inner}></{outer}>"
        );
        assert!(
            matches!(csp::blocks(doc.as_bytes()), Err(csp::Refused::Handler(_))),
            "{doc}"
        );
    }
    // A script inside `<svg>` runs, and its hash is of its text as the tree
    // holds it, character references decoded.
    let b = csp::blocks(b"<svg><script>a&amp;&amp;b()</script></svg>").unwrap();
    assert_eq!(b.scripts, vec![csp::hash(b"a&&b()")]);
}

/// Every page the reader before this one refused stays refused: a handler
/// or a refresh in the text of an element a browser reads as raw text, in
/// what a browser reads as a comment, in a tag the page ends inside, and
/// with scripting on or off.
#[test]
fn every_refusal_of_the_earlier_reader_holds() {
    let handler = "<img src=x onerror=go()>";
    let refresh = "<meta http-equiv=refresh content=0>";
    let mut docs = Vec::new();
    for inner in [
        "textarea",
        "title",
        "xmp",
        "iframe",
        "noembed",
        "noframes",
        "noscript",
        "plaintext",
    ] {
        docs.push((format!("<{inner}>{handler}</{inner}>"), true));
        docs.push((format!("<{inner}>{refresh}</{inner}>"), false));
    }
    for wrap in ["<?", "</ ", "<!x ", "<!doctype "] {
        docs.push((format!("<p>a</p>{wrap}{handler}"), true));
        docs.push((format!("<p>a</p>{wrap}{refresh}"), false));
    }
    docs.push(("<p>a</p><img src=x onerror=go()".to_string(), true));
    docs.push((
        "<p>a</p><meta http-equiv=refresh content=0".to_string(),
        false,
    ));
    docs.push(("<p>a</p><head onload=go()>".to_string(), true));
    docs.push(("<p>a</p><frameset onload=go()>".to_string(), true));
    for (doc, handler) in docs {
        let got = csp::blocks(doc.as_bytes());
        if handler {
            assert!(
                matches!(got, Err(csp::Refused::Handler(_))),
                "{doc}: {got:?}"
            );
        } else {
            assert_eq!(got, Err(csp::Refused::Refresh), "{doc}");
        }
    }
}

#[test]
fn a_page_with_an_inline_handler_or_a_meta_refresh_is_refused() {
    for doc in [
        "<a href=x onclick=\"go()\">",
        "<img src=x ONERROR=go()>",
        "<body onload='x'>",
        "<svg><a/onmouseover=x>",
        "<div title='a' onfocus>",
    ] {
        assert!(
            matches!(csp::blocks(doc.as_bytes()), Err(csp::Refused::Handler(_))),
            "{doc}"
        );
    }
    for doc in [
        "<meta http-equiv=\"refresh\" content=\"0;url=https://evil.test\">",
        "<META HTTP-EQUIV=Refresh content=0>",
    ] {
        assert_eq!(
            csp::blocks(doc.as_bytes()),
            Err(csp::Refused::Refresh),
            "{doc}"
        );
    }
    // A comment ends where a browser ends it, so it hides nothing.
    for doc in [
        "<!--><meta http-equiv=\"refresh\" content=\"0;url=https://x\"><!-- -->",
        "<!---><meta http-equiv=refresh content=0>",
        "<!-- a --!><meta http-equiv=refresh content=0><!-- -->",
    ] {
        assert_eq!(
            csp::blocks(doc.as_bytes()),
            Err(csp::Refused::Refresh),
            "{doc}"
        );
    }
    for doc in [
        "<!-- <meta http-equiv=refresh content=0> -->",
        "<!----><p>a</p><!-- --> <!-- <a onclick=x> --!>",
    ] {
        assert!(csp::blocks(doc.as_bytes()).is_ok(), "{doc}");
    }
    // Text that only looks like an attribute.
    assert!(csp::blocks(b"<p>onclick=go()</p><script>a.onclick=1</script>").is_ok());
    let f = fixture();
    let c = sign_in(&f, P, T0);
    std::fs::write(
        f.dir.join("plugins/floorplan/view/bad.html"),
        "<p onclick=x()>leak</p>",
    )
    .unwrap();
    swap(&f);
    let mut r = f.gate.answer(&nav(P, "/bad.html", &c), T0);
    assert_eq!(r.status, 500);
    let text = String::from_utf8(r.bytes()).unwrap();
    assert!(
        text.contains("inline event handler") && !text.contains("leak"),
        "{text}"
    );
}

#[test]
fn the_kit_is_served_from_its_manifest_when_the_plugin_asks_for_it() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let mut r = f.gate.answer(&fetch(P, "/_kit/vendor/solid.js", &c), T0);
    assert_eq!(r.status, 200);
    assert_eq!(
        r.header("Content-Type"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(r.bytes(), b"s()".to_vec());
    // Not listed, or listed and not installed.
    for t in [
        "/_kit/island.js",
        "/_kit/vendor/solid.d.ts",
        "/_kit/MANIFEST",
        "/_kit/vendor/../press.js/x",
    ] {
        assert_eq!(f.gate.answer(&fetch(P, t, &c), T0).status, 404, "{t}");
    }
    // specs asks for no kit.
    let d = sign_in(&f, Q, T0);
    assert_eq!(
        f.gate.answer(&fetch(Q, "/_kit/press.js", &d), T0).status,
        404
    );
    // A kit that is not kit 1 serves nothing.
    std::fs::write(
        f.dir.join("fun/kit/MANIFEST"),
        "kit 2\nfile aa 3 press.js\n",
    )
    .unwrap();
    assert_eq!(
        f.gate.answer(&fetch(P, "/_kit/press.js", &c), T0).status,
        404
    );
    assert_eq!(
        catalog::kit_files("kit 1\nfile a 1 x.js\n"),
        Some(vec!["x.js".to_string()])
    );
    assert_eq!(catalog::kit_files("kit 1\nbad line\n"), None);
}

#[test]
fn the_actions_granted_are_listed() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let mut r = f.gate.answer(&fetch(P, "/_actions", &c), T0);
    assert_eq!(r.bytes(), br#"{"actions":["refresh"],"api":1}"#.to_vec());
    assert_eq!(f.gate.answer(&post(P, "/_actions", &c), T0).status, 405);
}

#[test]
fn a_press_asks_for_a_refresh_and_answers_by_the_spec() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let calls = f.hub.calls().1;
    assert_eq!(
        f.gate.answer(&post(P, "/_actions/refresh", &c), T0).status,
        202
    );
    // The access was checked on the press.
    assert_eq!(f.hub.calls().1, calls + 1);
    assert_eq!(
        lock(&f.runner.0).0,
        vec!["floorplan refresh alice".to_string()]
    );
    assert_eq!(
        f.gate
            .answer(&post(P, "/_actions/refresh", &c), T0 + PRESS_GAP - 1)
            .status,
        429
    );
    lock(&f.runner.0).1 = Some(Press::Running);
    assert_eq!(
        f.gate
            .answer(&post(P, "/_actions/refresh", &c), T0 + PRESS_GAP)
            .status,
        409
    );
    lock(&f.runner.0).1 = None;
    assert_eq!(
        f.gate
            .answer(&post(P, "/_actions/refresh", &c), T0 + PRESS_GAP)
            .status,
        202
    );
    assert_eq!(
        f.gate.answer(&post(P, "/_actions/other", &c), T0).status,
        403
    );
    assert_eq!(
        f.gate.answer(&fetch(P, "/_actions/refresh", &c), T0).status,
        405
    );
    assert_eq!(
        f.gate.answer(&post(P, "/_actions/refresh", ""), T0).status,
        401
    );
    // No access on the press: 403, and signed out.
    let d = sign_in(&f, Q, T0);
    f.hub.set(|h| h.level = Some(Ok(Some(Standing::Read))));
    assert_eq!(
        f.gate.answer(&post(Q, "/_actions/refresh", &d), T0).status,
        403
    );
    assert_eq!(f.gate.answer(&fetch(Q, "/_session", &d), T0).status, 401);
    f.hub.set(|h| h.level = None);
    let e = sign_in(&f, Q, T0);
    f.hub.set(|h| h.level = Some(Err(down())));
    assert_eq!(
        f.gate.answer(&post(Q, "/_actions/refresh", &e), T0).status,
        403
    );
}

#[test]
fn a_hooks_findings_are_shown_escaped() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let hooks = f.dir.join("plugins/floorplan/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    const H: &str = "89abcdef0123456789abcdef0123456789abcdef";
    let read = tehas_core::plugin::verdict::read(
        br#"{"verdict":"note","summary":"<script>alert(1)</script>","findings":[{"file":"a\"b.rs","line":3,"text":"<img src=x onerror=y>"}]}"#,
    )
    .unwrap();
    let end = |pr: u64, result: &str, verdict| tehas_core::plugin::verdict::End {
        pr,
        head: H.into(),
        result: result.into(),
        verdict,
    };
    // An end as the verdict file holds it: its JSON and a newline.
    let write_end = |e: &tehas_core::plugin::verdict::End| {
        let path = tehas_ops::plugin::runs::verdict(&f.dir, "floorplan", e.pr);
        std::fs::write(path, format!("{}\n", e.json())).unwrap();
    };
    write_end(&end(12, "done", Some(read)));
    let mut r = f.gate.answer(&nav(P, "/_hooks/12", &c), T0);
    assert_eq!(r.status, 200);
    let text = String::from_utf8(r.bytes()).unwrap();
    assert!(
        text.contains(
            "<code title=\"89abcdef0123456789abcdef0123456789abcdef\">89abcdef0123</code>"
        ),
        "{text}"
    );
    assert!(text.contains("<strong>note</strong>"), "{text}");
    assert!(
        text.contains("&lt;script&gt;alert(1)&lt;/script&gt;"),
        "{text}"
    );
    assert!(
        text.contains("a&quot;b.rs:3") && text.contains("&lt;img src=x onerror=y&gt;"),
        "{text}"
    );
    assert!(!text.contains("<img") && !text.contains("<script>alert"));
    // A hook that did not finish says so, with its head and no verdict.
    write_end(&end(15, "timeout", None));
    let mut r = f.gate.answer(&nav(P, "/_hooks/15", &c), T0);
    assert_eq!(r.status, 200);
    let text = String::from_utf8(r.bytes()).unwrap();
    assert!(text.contains("did not finish: it ended timeout") && text.contains("89abcdef0123"));
    assert!(!text.contains("Verdict"), "{text}");
    assert_eq!(f.gate.answer(&nav(P, "/_hooks/13", &c), T0).status, 404);
    std::fs::write(hooks.join("14.verdict.json"), "not json").unwrap();
    assert_eq!(f.gate.answer(&nav(P, "/_hooks/14", &c), T0).status, 404);
    // The flat verdict of the hook's own file is no end.
    std::fs::write(
        hooks.join("16.verdict.json"),
        r#"{"verdict":"note","summary":"flat","findings":[]}"#,
    )
    .unwrap();
    assert_eq!(f.gate.answer(&nav(P, "/_hooks/16", &c), T0).status, 404);
    // An end of another pull request in the file is not shown.
    std::fs::copy(hooks.join("12.verdict.json"), hooks.join("17.verdict.json")).unwrap();
    assert_eq!(f.gate.answer(&nav(P, "/_hooks/17", &c), T0).status, 404);
}

#[test]
fn an_upgrade_is_refused_until_its_path_is_built() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let r = Request::new(
        "GET",
        "/_relay/voice",
        &[
            ("Host", P),
            ("Sec-Fetch-Mode", "websocket"),
            ("Sec-Fetch-Site", "same-origin"),
            ("Origin", "https://plugin-floorplan.example.org"),
            ("Upgrade", "websocket"),
            ("Cookie", &c),
        ],
    );
    assert_eq!(f.gate.answer(&r, T0).status, 404);
}

#[test]
fn a_plugin_is_granted_by_its_manifest_and_its_grants_line() {
    const C: &str = "0123456789abcdef0123456789abcdef01234567";
    let g = tehas_core::plugin::grants(&format!("{C} view action:refresh")).unwrap();
    let asks: Vec<String> = ["view", "action:refresh"].map(String::from).to_vec();
    let actions = vec!["refresh".to_string(), "other".to_string()];
    let f = catalog::facts_of(&asks, true, &actions, Some(&g), C);
    assert_eq!(
        f,
        Facts {
            view: true,
            kit: true,
            actions: vec!["refresh".into()],
            paths: Vec::new(),
            keep: false,
            version: None,
        }
    );
    // Another commit's grants grant nothing.
    let other = "1".repeat(40);
    assert_eq!(
        catalog::facts_of(&asks, true, &actions, Some(&g), &other),
        Facts::default()
    );
    let more: Vec<String> = ["view", "product"].map(String::from).to_vec();
    assert_eq!(
        catalog::facts_of(&more, true, &actions, Some(&g), C),
        Facts::default()
    );
    assert!(catalog::ready(
        &format!(r#"{{"api":1,"state":"ready","commit":"{C}"}}"#),
        C
    ));
    assert!(!catalog::ready(
        &format!(r#"{{"api":1,"state":"refused","commit":"{C}"}}"#),
        C
    ));
    assert!(!catalog::ready(
        &format!(r#"{{"api":1,"state":"ready","commit":"{other}"}}"#),
        C
    ));
}

#[test]
fn the_listener_writes_the_answer_and_closes() {
    use std::io::{Read, Write};
    let f = fixture();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let gate = Arc::new(f.gate);
    std::thread::spawn(move || serve(listener, gate, 4, 1));
    let ask = |raw: &str| {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(raw.as_bytes()).unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).unwrap();
        out
    };
    let out = ask(
        "HEAD / HTTP/1.1\r\nHost: plugin-floorplan.example.org\r\nSec-Fetch-Mode: navigate\r\n\r\n",
    );
    assert!(out.starts_with("HTTP/1.1 200 OK\r\n"), "{out}");
    assert!(
        out.contains("Cache-Control: private, no-store\r\n") && out.ends_with("\r\n\r\n"),
        "{out}"
    );
    let out = ask("GET / HTTP/1.0\r\nbad header\r\n\r\n");
    assert!(
        out.starts_with("HTTP/1.1 400 ") && out.contains("Vary: Cookie\r\n"),
        "{out}"
    );
    let out = ask(
        "POST /_signout HTTP/1.1\r\nHost: plugins.example.org\r\nContent-Length: 99999\r\n\r\n",
    );
    assert!(
        out.starts_with("HTTP/1.1 413 ") && out.contains("X-Content-Type-Options: nosniff\r\n"),
        "{out}"
    );
}

#[test]
fn a_whole_head_past_the_limit_is_431() {
    use std::io::{Read, Write};
    let f = fixture();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let gate = Arc::new(f.gate);
    std::thread::spawn(move || serve(listener, gate, 4, 1));
    let pad = "a".repeat(super::http::MAX_HEAD);
    let raw = format!(
        "HEAD / HTTP/1.1\r\nHost: plugin-floorplan.example.org\r\nSec-Fetch-Mode: navigate\r\nX-Pad: {pad}\r\n\r\n"
    );
    let mut s = std::net::TcpStream::connect(addr).unwrap();
    s.write_all(raw.as_bytes()).unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    assert!(out.starts_with("HTTP/1.1 431 "), "{out}");
}

#[test]
fn a_path_is_served_only_inside_a_granted_views_folder() {
    let seg = |p: &str| -> Vec<String> {
        p.split('/')
            .filter(|s| !s.is_empty())
            .map(String::from)
            .collect()
    };
    let views = |v: &[(&str, bool)]| -> Vec<(String, bool)> {
        v.iter().map(|(p, g)| (p.to_string(), *g)).collect()
    };
    let v1 = views(&[("/", true)]);
    for p in ["", "index.html", "health/", "a/b.js"] {
        assert!(catalog::covered(&v1, &seg(p)), "{p}");
    }
    let health = views(&[("/health/", true)]);
    for (p, yes) in [
        ("health", true),
        ("health/index.html", true),
        ("health/a/b.js", true),
        ("", false),
        ("index.html", false),
        ("healthy/x", false),
        ("other/health/x", false),
    ] {
        assert_eq!(catalog::covered(&health, &seg(p)), yes, "{p}");
    }
    // The longest folder decides: / granted and /health/ not leaves
    // /health/ 404, never served by the grant of /.
    let both = views(&[("/", true), ("/health/", false)]);
    for (p, yes) in [
        ("index.html", true),
        ("map/x.js", true),
        ("health", false),
        ("health/x", false),
        ("healthy/x", true),
    ] {
        assert_eq!(catalog::covered(&both, &seg(p)), yes, "{p}");
    }
    let inner = views(&[("/", false), ("/health/", true)]);
    assert!(catalog::covered(&inner, &seg("health/x")));
    assert!(!catalog::covered(&inner, &seg("index.html")));
    assert!(!catalog::covered(&[], &seg("index.html")));
}

/// Commits the manifest in a repository under `home` once for each label,
/// clones it bare as the plugin's `repo.git`, and gives the commits.
fn plugin_repo(home: &std::path::Path, labels: &[&str]) -> Vec<String> {
    let git = |dir: &std::path::Path, args: &[&str]| {
        let out = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.org"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    };
    let work = home.join("work");
    std::fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "-q"]);
    let mut commits = Vec::new();
    for label in labels {
        let m = format!(
            r#"{{"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "{label}", "asks": ["view:map"], "views": [{{"id": "map", "entry": "dist/view/map.html", "open": "dock"}}]}}"#
        );
        std::fs::write(work.join("tehas-plugin.json"), m).unwrap();
        git(&work, &["add", "tehas-plugin.json"]);
        git(&work, &["commit", "-qm", label]);
        commits.push(git(&work, &["rev-parse", "HEAD"]));
    }
    let repo = home.join("plugins/floorplan/repo.git");
    git(
        home,
        &[
            "clone",
            "-q",
            "--bare",
            work.to_str().unwrap(),
            repo.to_str().unwrap(),
        ],
    );
    commits
}

#[test]
fn a_view_is_served_only_when_it_was_made_at_the_pin() {
    let dir = TestDir::new("gate-made-at");
    let at = plugin_repo(&dir, &["Floorplan", "Floorplan 2"]);
    let (c, d) = (at[0].clone(), at[1].clone());
    // The pin moved from C to D, which is built, ready and granted.
    std::fs::create_dir_all(dir.join("plugins/floorplan")).unwrap();
    std::fs::write(
        dir.join("plugins/floorplan/state.json"),
        format!(r#"{{"api":1,"state":"ready","commit":"{d}"}}"#),
    )
    .unwrap();
    std::fs::write(
        dir.join("plugins/floorplan/enablement.json"),
        r#"{"api":1,"enabled":true,"why":null}"#,
    )
    .unwrap();
    let pins = tehas_core::plugin::pins(&format!("floorplan=https://example.test/fp@{d}")).unwrap();
    let mut grants = HashMap::new();
    grants.insert(
        "floorplan".to_string(),
        tehas_core::plugin::grants(&format!("{d} view:map")).unwrap(),
    );
    let f = fixture_of(Level::Write, DOMAIN, false, dir, |home| {
        Box::new(catalog::Installed::new(home.to_path_buf(), pins, grants))
    });
    // The 2.x view's folder, as a refresh's /out swap leaves it.
    let map = f.dir.join("plugins/floorplan/view/map");
    std::fs::create_dir_all(&map).unwrap();
    std::fs::write(map.join("index.html"), "<!doctype html><p>map</p>").unwrap();
    std::fs::write(map.join("app.js"), "console.log(1)").unwrap();
    swap(&f);
    let c_cookie = sign_in(&f, P, T0);
    let stamp = tehas_ops::plugin::runs::view_commit(&f.dir.join("plugins/floorplan/view"));
    // A view from before the record says no commit.
    assert_eq!(f.gate.answer(&nav(P, "/map/", &c_cookie), T0).status, 404);
    std::fs::create_dir_all(stamp.parent().unwrap()).unwrap();
    std::fs::write(&stamp, format!("{c}\n")).unwrap();
    assert_eq!(f.gate.answer(&nav(P, "/map/", &c_cookie), T0).status, 404);
    assert_eq!(
        f.gate.answer(&nav(P, "/map/app.js", &c_cookie), T0).status,
        404
    );
    // A refresh at D swaps its view in; state.json is as it was. It wrote
    // no version, so the view is served at its plain paths.
    std::fs::write(&stamp, format!("{d}\n")).unwrap();
    assert_eq!(f.gate.answer(&nav(P, "/map/", &c_cookie), T0).status, 200);
    // The record itself is the gate's path, never served.
    assert_eq!(
        f.gate
            .answer(&nav(P, "/_tehas/commit", &c_cookie), T0)
            .status,
        404
    );
}

/// The gate serves a plugin only while its own state says so: the fetch's
/// `state.json` ready at the pin, and an `enablement.json` that reads as
/// enabled. A record of off, a file dropped to nothing, and no file at all
/// each hold it, and the view files stay where they are.
#[test]
fn the_gate_holds_a_plugin_its_enablement_does_not_read_as_enabled() {
    let dir = TestDir::new("gate-enablement");
    let at = plugin_repo(&dir, &["Floorplan"]);
    let d = at[0].clone();
    tehas_ops::plugin::prepare::write_state(
        &dir,
        "floorplan",
        &tehas_core::plugin::state::State::new(tehas_core::plugin::state::Word::Ready, &d),
    )
    .unwrap();
    let pins = tehas_core::plugin::pins(&format!("floorplan=https://example.test/fp@{d}")).unwrap();
    let mut grants = HashMap::new();
    grants.insert(
        "floorplan".to_string(),
        tehas_core::plugin::grants(&format!("{d} view:map")).unwrap(),
    );
    let f = fixture_of(Level::Write, DOMAIN, false, dir, |home| {
        Box::new(catalog::Installed::new(home.to_path_buf(), pins, grants))
    });
    let map = f.dir.join("plugins/floorplan/view/map");
    std::fs::create_dir_all(&map).unwrap();
    std::fs::write(map.join("index.html"), "<!doctype html><p>map</p>").unwrap();
    swap(&f);
    let cookie = sign_in(&f, P, T0);
    let stamp = tehas_ops::plugin::runs::view_commit(&f.dir.join("plugins/floorplan/view"));
    std::fs::create_dir_all(stamp.parent().unwrap()).unwrap();
    std::fs::write(&stamp, format!("{d}\n")).unwrap();
    let hold = |f: &Fix, want: u16| {
        assert_eq!(follow(f, &nav(P, "/map/", &cookie)).status, want);
    };
    let enablement = f.dir.join("plugins/floorplan/enablement.json");
    // No record at all: the gate has nothing to read the plugin as, and
    // holds it.
    hold(&f, 404);
    // A record of off holds it, its files and its state intact.
    std::fs::write(
        &enablement,
        r#"{"api":1,"enabled":false,"why":"named in TEHAS_PLUGINS_OFF"}"#,
    )
    .unwrap();
    hold(&f, 404);
    // A record dropped to nothing readable holds it too.
    std::fs::write(&enablement, "").unwrap();
    hold(&f, 404);
    std::fs::write(&enablement, "not json").unwrap();
    hold(&f, 404);
    // The record of on serves it again, and turning it off once more holds
    // it without removing a file.
    std::fs::write(&enablement, r#"{"api":1,"enabled":true,"why":null}"#).unwrap();
    hold(&f, 200);
    std::fs::write(
        &enablement,
        r#"{"api":1,"enabled":false,"why":"the host turned it off"}"#,
    )
    .unwrap();
    hold(&f, 404);
    assert!(map.join("index.html").is_file());
    assert!(tehas_ops::plugin::prepare::read_state(&f.dir, "floorplan")
        .is_some_and(|s| s.state == tehas_core::plugin::state::Word::Ready));
}

/// A gate listening on the loopback, `most` connections and `bodies` of them
/// reading a body.
fn listening(most: usize, bodies: usize) -> std::net::SocketAddr {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let gate = Arc::new(fixture().gate);
    std::thread::spawn(move || serve(listener, gate, most, bodies));
    addr
}

/// Sends `raw` and reads the answer, given at most 5 seconds.
fn exchange(addr: std::net::SocketAddr, raw: &str) -> String {
    use std::io::{Read, Write};
    let mut s = std::net::TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
        .unwrap();
    s.write_all(raw.as_bytes()).unwrap();
    let mut out = String::new();
    let _ = s.read_to_string(&mut out);
    out
}

#[test]
fn a_route_that_takes_no_body_is_answered_without_reading_one() {
    let f = fixture();
    let with = |method: &str, host: &str, target: &str| {
        let mut r = post(host, target, "");
        r.method = method.into();
        f.gate.takes_body(&r)
    };
    assert!(with("POST", P, "/_actions/refresh"));
    assert!(with("POST", P, "/_signout"));
    assert!(with("POST", S, "/_signout"));
    assert!(!with("GET", P, "/_actions/refresh"));
    assert!(!with("HEAD", P, "/"));
    assert!(!with("POST", P, "/"));
    assert!(!with("POST", P, "/_session"));
    assert!(!with("POST", P, "/_auth/take"));
    assert!(!with("POST", S, "/_actions/refresh"));
    assert!(!with("POST", "plugin-other.example.org", "/_signout"));
    assert!(!with("PUT", P, "/_signout"));

    // A body announced and never sent: the answer comes at once, not at the
    // request's deadline.
    let addr = listening(4, 1);
    let started = std::time::Instant::now();
    let out = exchange(
        addr,
        "HEAD / HTTP/1.1\r\nHost: plugin-floorplan.example.org\r\nSec-Fetch-Mode: navigate\r\nContent-Length: 16384\r\n\r\n",
    );
    assert!(out.starts_with("HTTP/1.1 200 OK\r\n"), "{out}");
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
}

#[test]
fn a_body_is_read_under_one_total_deadline_and_refused_past_it() {
    use std::io::Write;
    use std::time::{Duration, Instant};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    // A byte every 50 ms: no single read waits long, so only a deadline for
    // the whole body stops it.
    std::thread::spawn(move || {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(
            b"POST /_signout HTTP/1.1\r\nHost: plugins.example.org\r\nContent-Length: 64\r\n\r\n",
        )
        .unwrap();
        for _ in 0..64 {
            std::thread::sleep(Duration::from_millis(50));
            if s.write_all(b"x").is_err() {
                return;
            }
        }
    });
    let (mut stream, _) = listener.accept().unwrap();
    let head = http::read_head(&mut stream, Instant::now() + Duration::from_secs(5)).unwrap();
    assert_eq!(head.length, 64);
    let started = Instant::now();
    let read = http::read_body(&mut stream, head, started + Duration::from_millis(400));
    assert_eq!(read.err(), Some(408));
    assert!(started.elapsed() < Duration::from_millis(1500));

    // A body sent in time is read, and the route answers.
    let addr = listening(4, 1);
    let out = exchange(
        addr,
        "POST /_signout HTTP/1.1\r\nHost: plugins.example.org\r\nSec-Fetch-Mode: cors\r\nSec-Fetch-Site: same-origin\r\nOrigin: https://plugins.example.org\r\nContent-Length: 5\r\n\r\nhello",
    );
    assert!(out.starts_with("HTTP/1.1 401 "), "{out}");
}

#[test]
fn slow_bodies_do_not_stop_the_gate_answering_other_routes() {
    use std::io::{Read, Write};
    use std::time::Duration;
    let addr = listening(8, 2);
    // Fewer slow presses than the gate has connections, so every 503 comes
    // from the body limit. Each announces a body and sends none of it.
    let (tx, rx) = std::sync::mpsc::channel();
    let mut held = Vec::new();
    for _ in 0..6 {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.write_all(b"POST /_actions/refresh HTTP/1.1\r\nHost: plugin-floorplan.example.org\r\nContent-Length: 16384\r\n\r\n")
            .unwrap();
        let mut reader = s.try_clone().unwrap();
        held.push(s);
        let tx = tx.clone();
        std::thread::spawn(move || {
            let mut out = String::new();
            let _ = reader.read_to_string(&mut out);
            let _ = tx.send(out);
        });
    }
    // Two read their bodies; every other is refused at once.
    for _ in 0..4 {
        let out = rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(out.starts_with("HTTP/1.1 503 "), "{out}");
    }
    assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    let out = exchange(
        addr,
        "HEAD / HTTP/1.1\r\nHost: plugin-floorplan.example.org\r\nSec-Fetch-Mode: navigate\r\n\r\n",
    );
    assert!(out.starts_with("HTTP/1.1 200 OK\r\n"), "{out}");
    drop(held);
}

#[test]
fn an_answer_reaches_the_client_before_a_body_the_gate_did_not_read() {
    use std::io::{Read, Write};
    // A route that takes no body, and a press refused at the body limit:
    // part of the body is sent with the head and never read. Closing on
    // unread bytes would reset the connection and lose the answer.
    let cases = [
        ("/_session", listening(4, 1), "HTTP/1.1 "),
        ("/_actions/refresh", listening(4, 0), "HTTP/1.1 503 "),
    ];
    for (target, addr, want) in cases {
        let mut s = std::net::TcpStream::connect(addr).unwrap();
        s.set_read_timeout(Some(std::time::Duration::from_secs(5)))
            .unwrap();
        let mut raw = format!(
            "POST {target} HTTP/1.1\r\nHost: plugin-floorplan.example.org\r\nContent-Length: 16384\r\n\r\n"
        )
        .into_bytes();
        raw.extend(std::iter::repeat_n(b'x', 8192));
        s.write_all(&raw).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let mut out = String::new();
        let read = s.read_to_string(&mut out);
        assert!(read.is_ok(), "{target}: {read:?}");
        assert!(out.starts_with(want), "{target}: {out}");
    }
}

/// `n` asks on `host`, each from a new browser: the state each sends on.
fn asks(f: &Fix, host: &str, n: usize, now: u64) -> Vec<String> {
    (0..n)
        .map(|_| {
            let r = f.gate.answer(&nav(host, "/_auth/ask?back=/", ""), now);
            assert_eq!(r.status, 303);
            q(&location(&r), "state")
        })
        .collect()
}

/// `n` passes for the ask `state` with no session: GitHub's state of each.
fn flows(f: &Fix, state: &str, n: usize, now: u64) -> Vec<String> {
    (0..n)
        .map(|_| {
            let r = f.gate.answer(
                &nav(S, &format!("/_auth/pass?state={state}&back=/"), ""),
                now,
            );
            assert_eq!(r.status, 303);
            q(&location(&r), "state")
        })
        .collect()
}

/// `n` flows from fresh asks on `Q`, [`auth::PER_ASK`] for each ask.
fn flood(f: &Fix, n: usize, now: u64) {
    let states = asks(f, Q, n.div_ceil(auth::PER_ASK), now);
    for (i, state) in states.iter().enumerate() {
        flows(f, state, auth::PER_ASK.min(n - i * auth::PER_ASK), now);
    }
}

#[test]
fn an_ask_gets_a_few_flows_and_keeps_them() {
    let f = fixture();
    let state = asks(&f, P, 1, T0).remove(0);
    let kept = flows(&f, &state, auth::PER_ASK, T0);
    let r = f.gate.answer(
        &nav(S, &format!("/_auth/pass?state={state}&back=/"), ""),
        T0,
    );
    assert_eq!(r.status, 503);
    assert!(set(&r, auth::SIGNIN).is_none());
    let m = lock(&f.gate.memory);
    assert_eq!(m.flows.len(), auth::PER_ASK);
    assert!(kept.iter().all(|s| m.flows.contains_key(s)));
    drop(m);
    // Another ask still gets its flows.
    let other = asks(&f, P, 1, T0).remove(0);
    assert_eq!(flows(&f, &other, 1, T0).len(), 1);
}

#[test]
fn a_full_ask_table_refuses_a_new_ask_and_keeps_every_ask() {
    let f = fixture();
    let kept = asks(&f, P, auth::MOST, T0);
    let r = f.gate.answer(&nav(P, "/_auth/ask?back=/", ""), T0 + 1);
    assert_eq!(r.status, 503);
    assert!(set(&r, auth::ASK).is_none());
    assert_base(&r, "a refused ask");
    let m = lock(&f.gate.memory);
    assert_eq!(m.asks.len(), auth::MOST);
    assert!(kept.iter().all(|s| m.asked(s, T0 + 1).is_some()));
    drop(m);
    // Room again once the old asks are too old.
    let r = f
        .gate
        .answer(&nav(P, "/_auth/ask?back=/", ""), T0 + auth::FLOW + 1);
    assert_eq!(r.status, 303);
}

#[test]
fn a_full_flow_table_refuses_a_new_flow_and_keeps_every_flow() {
    let f = fixture();
    flood(&f, auth::MOST, T0);
    let kept: Vec<String> = lock(&f.gate.memory).flows.keys().cloned().collect();
    let state = asks(&f, P, 1, T0 + 1).remove(0);
    let r = f.gate.answer(
        &nav(S, &format!("/_auth/pass?state={state}&back=/"), ""),
        T0 + 1,
    );
    assert_eq!(r.status, 503);
    assert!(set(&r, auth::SIGNIN).is_none());
    assert_base(&r, "a refused pass");
    let m = lock(&f.gate.memory);
    assert_eq!(m.flows.len(), auth::MOST);
    assert!(kept.iter().all(|s| m.flows.contains_key(s)));
    drop(m);
    // Room again once the flood's flows are too old.
    assert_eq!(flows(&f, &state, 1, T0 + auth::FLOW + 1).len(), 1);
}

#[test]
fn a_sign_in_begun_before_the_tables_filled_still_completes() {
    let f = fixture();
    let ask = f.gate.answer(&nav(P, "/_auth/ask?back=/sub/", ""), T0);
    let nonce = set(&ask, auth::ASK).unwrap();
    let pass = f.gate.answer(&nav(S, &target(&location(&ask)), ""), T0);
    let signin = set(&pass, auth::SIGNIN).unwrap();
    let github_state = q(&location(&pass), "state");

    // Someone fills both tables while the person is on GitHub's page.
    flood(&f, auth::MOST - 1, T0 + 1);
    let open = lock(&f.gate.memory).asks.len();
    asks(&f, Q, auth::MOST - open, T0 + 1);
    assert_eq!(lock(&f.gate.memory).flows.len(), auth::MOST);
    assert_eq!(
        f.gate
            .answer(&nav(Q, "/_auth/ask?back=/", ""), T0 + 1)
            .status,
        503
    );

    let cb = f.gate.answer(
        &nav(
            S,
            &format!("/_auth/callback?code=good&state={github_state}"),
            &format!("{}={signin}", auth::SIGNIN),
        ),
        T0 + 2,
    );
    assert_eq!(cb.status, 303);
    let took = f.gate.answer(
        &nav(
            P,
            &target(&location(&cb)),
            &format!("{}={nonce}", auth::ASK),
        ),
        T0 + 2,
    );
    assert_eq!(took.status, 303);
    assert_eq!(location(&took), format!("https://{P}/sub/"));
    assert!(set(&took, auth::SESSION).is_some());
}

/// A gate whose `floorplan` has one 2.x view at `/sub/`, granted or not,
/// and asks for no kit of its own.
fn fixture_2(granted: bool) -> Fix {
    let mut books = HashMap::new();
    let mut f = facts(false);
    f.paths = vec![("/sub/".to_string(), granted)];
    f.view = granted;
    books.insert("floorplan".to_string(), f);
    books.insert("specs".to_string(), facts(false));
    fixture_of(Level::Write, DOMAIN, false, TestDir::new("gate-2"), |_| {
        Box::new(Books(books))
    })
}

/// The kit's import map as the gate writes it into a page.
fn map_block() -> String {
    format!("<script type=\"importmap\">{KIT_MAP}</script>")
}

#[test]
fn the_import_map_goes_first_in_the_head_and_before_any_other_tag() {
    let m = map_block();
    for (doc, want) in [
        ("<p>x</p>", format!("{m}<p>x</p>")),
        ("", m.clone()),
        (
            "<!doctype html><p>x</p>",
            format!("<!doctype html>{m}<p>x</p>"),
        ),
        (
            "<!DOCTYPE html>\n<html lang=en>\n<head>\n<meta charset=utf-8><script type=module src=a.js></script>",
            format!("<!DOCTYPE html>\n<html lang=en>\n<head>{m}\n<meta charset=utf-8><script type=module src=a.js></script>"),
        ),
        (
            "<html><body><script type=module src=a.js></script>",
            format!("<html>{m}<body><script type=module src=a.js></script>"),
        ),
        (
            "<!-- <head> --><HEAD><title>t</title>",
            format!("<!-- <head> --><HEAD>{m}<title>t</title>"),
        ),
        (
            "<header>h</header><head>",
            format!("{m}<header>h</header><head>"),
        ),
        ("<!-- x --><p>", format!("{m}<!-- x --><p>")),
        ("<head><html>", format!("<head>{m}<html>")),
        ("<!doctype html", format!("{m}<!doctype html")),
        (
            "<html>x<head><title>t</title>",
            format!("<html>{m}x<head><title>t</title>"),
        ),
        (
            "<!doctype html><html a\"b=\">\"<head>\n<p>",
            format!("<!doctype html><html a\"b=\">\"<head>{m}\n<p>"),
        ),
        (
            "<script type=importmap>{\"imports\":{}}</script>",
            format!("{m}<script type=importmap>{{\"imports\":{{}}}}</script>"),
        ),
    ] {
        let got = csp::with_import_map(doc.as_bytes(), KIT_MAP);
        assert_eq!(String::from_utf8(got).unwrap(), want, "{doc:?}");
    }
}

#[test]
fn the_import_map_sends_both_solid_names_to_the_kit_s_one_library() {
    let map: serde_json::Value = serde_json::from_str(KIT_MAP).unwrap();
    let imports = map["imports"].as_object().unwrap();
    assert_eq!(imports.len(), 2);
    let manifest = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/fun/kit/MANIFEST"),
    )
    .unwrap();
    let files = catalog::kit_files(&manifest).unwrap();
    for name in ["@solidjs/web", "solid-js"] {
        let to = imports[name].as_str().unwrap();
        let p = path::normalise(to).unwrap();
        let Route::Kit(file) = path::route(&p) else {
            panic!("{name} goes to {to}, not the kit");
        };
        assert_eq!(file, "vendor/solid.js");
        assert!(files.contains(&file), "{file}");
    }
}

#[test]
fn a_page_of_a_2_x_view_gets_the_kit_s_import_map_named_in_its_policy() {
    let f = fixture_2(true);
    let c = sign_in(&f, P, T0);
    let mut r = f.gate.answer(&nav(P, "/sub/", &c), T0);
    assert_eq!(r.status, 200);
    let policy = r.header("Content-Security-Policy").unwrap().to_string();
    let m = kit_map(&kit_now(&f));
    assert_eq!(
        String::from_utf8(r.bytes()).unwrap(),
        format!("<script type=\"importmap\">{m}</script><p>sub</p>")
    );
    assert!(policy.contains(&csp::hash(m.as_bytes())), "{policy}");
    assert!(!policy.contains(&csp::hash(KIT_MAP.as_bytes())), "{policy}");
    // The kit is served to a 2.x view, which has no `ui` to ask for it.
    let mut kit = f.gate.answer(&fetch(P, "/_kit/vendor/solid.js", &c), T0);
    assert_eq!(kit.status, 200);
    assert_eq!(kit.bytes(), b"s()".to_vec());
    // A page of the kit is the kit's, and gets no map.
    std::fs::write(f.dir.join("fun/kit/x.html"), "<p>kit</p>").unwrap();
    std::fs::write(
        f.dir.join("fun/kit/MANIFEST"),
        "kit 1\nfile bb 3 vendor/solid.js\nfile dd 10 x.html\n",
    )
    .unwrap();
    let mut page = f.gate.answer(&fetch(P, "/_kit/x.html", &c), T0);
    assert_eq!(page.bytes(), b"<p>kit</p>".to_vec());
    // A file that is not a page is served as it is.
    std::fs::write(f.dir.join("plugins/floorplan/view/sub/a.js"), "go()").unwrap();
    let mut js = f.gate.answer(&fetch(P, "/sub/a.js", &c), T0);
    assert_eq!(js.bytes(), b"go()".to_vec());
}

#[test]
fn a_2_x_view_not_granted_gets_no_page_and_no_kit() {
    let f = fixture_2(false);
    let c = sign_in(&f, P, T0);
    assert_eq!(f.gate.answer(&nav(P, "/sub/", &c), T0).status, 404);
    assert_eq!(
        f.gate
            .answer(&fetch(P, "/_kit/vendor/solid.js", &c), T0)
            .status,
        404
    );
}

#[test]
fn a_1_x_view_s_page_is_served_without_the_import_map() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    let mut r = f.gate.answer(&nav(P, "/", &c), T0);
    assert_eq!(r.status, 200);
    assert_eq!(r.bytes(), b"<!doctype html><p>map</p>".to_vec());
    assert!(!catalog::spec_2(&facts(true).paths, &[]));
    let two = vec![("/".to_string(), true), ("/map/".to_string(), true)];
    assert!(catalog::spec_2(&two, &["map".to_string()]));
    assert!(catalog::spec_2(
        &two,
        &["map".to_string(), "a.html".to_string()]
    ));
    assert!(!catalog::spec_2(&two, &["mapx.html".to_string()]));
}

/// A page nested past the 512 levels a browser builds gets no policy, a
/// page of 32,000 foster-parented tables (375 KiB, under the 65,536
/// elements a read builds) gets one, and neither
/// overflows a thread of the default 2 MiB stack, as the gate's own
/// threads are, or takes more than bounded time.
#[test]
fn a_deep_or_wide_page_is_answered_in_bounded_time_on_a_default_thread() {
    let deep = format!("<!doctype html><title>x</title>{}", "<div>".repeat(20_000));
    let fine = format!("<!doctype html><title>x</title>{}", "<div>".repeat(500));
    let wide = format!(
        "<!doctype html><title>x</title>{}",
        "<table>a<br>".repeat(32_000)
    );
    let (deep, fine, wide, took) = std::thread::Builder::new()
        .stack_size(2 << 20)
        .spawn(move || {
            let start = std::time::Instant::now();
            let deep = of(deep.as_bytes(), "https://tehas.test");
            let fine = of(fine.as_bytes(), "https://tehas.test");
            let wide = of(wide.as_bytes(), "https://tehas.test");
            (deep, fine, wide, start.elapsed())
        })
        .unwrap()
        .join()
        .unwrap();
    assert!(
        deep.as_ref()
            .is_err_and(|r| r.why() == "it nests elements deeper than 512"),
        "{deep:?}"
    );
    assert!(fine.is_ok(), "{fine:?}");
    assert!(wide.is_ok(), "{wide:?}");
    assert!(took.as_secs() < 20, "{took:?}");
}

/// The sixth review: a page that builds more than 65,536 elements, those
/// the tree builder rebuilds for reconstructed formatting among them, gets
/// no policy, and neither does a tag with more than 256 attributes.
#[test]
fn a_page_past_the_work_a_read_does_gets_no_policy() {
    let mut fmt = String::from("<!doctype html><title>x</title><p>");
    for i in 0..505 {
        fmt.push_str(&format!("<b c{i}>"));
    }
    fmt.push_str("</p>");
    fmt.push_str(&"<p>x</p>".repeat(200));
    let names: Vec<String> = (0..257).map(|i| format!("a{i}")).collect();
    let wide = format!("<!doctype html><title>x</title><div {}>", names.join(" "));
    let fine = format!(
        "<!doctype html><title>x</title><div {}>",
        names[..256].join(" ")
    );
    let why = |doc: &str| of(doc.as_bytes(), "https://tehas.test").map_err(|r| r.why());
    assert_eq!(
        why(&fmt),
        Err("it builds or compares more than 65536 elements, 262144 attributes or 4194304 bytes of attributes".to_string())
    );
    assert_eq!(
        why(&wide),
        Err("it has an element with more than 256 attributes".to_string())
    );
    assert!(why(&fine).is_ok(), "{:?}", why(&fine));
}

/// The gate reads no page on a request: every answer below, a view's page
/// with a kept policy, one without, one refused, a 2.x page with the
/// import map, the kit's page and the gate's own pages, is made with no
/// read of a page counted on the thread that answers. Keeping the
/// policies, as a refresh does when it swaps the view in, is counted, so
/// the count sees a read where there is one.
#[test]
fn the_gate_reads_no_page_on_a_request() {
    let f = fixture_2(true);
    let c = sign_in(&f, P, T0);
    let view = f.dir.join("plugins/floorplan/view");
    std::fs::write(view.join("sub/bad.html"), "<p onclick=x()>leak</p>").unwrap();
    std::fs::write(view.join("sub/new.html"), "<script>late()</script>").unwrap();
    let before = csp::reads();
    swap(&f);
    assert!(
        csp::reads() > before,
        "keeping the policies reads the pages"
    );
    // Written after the swap: no policy is kept for it.
    std::fs::write(view.join("sub/later.html"), "<script>later()</script>").unwrap();
    std::fs::write(f.dir.join("fun/kit/x.html"), "<p>kit</p>").unwrap();
    std::fs::write(
        f.dir.join("fun/kit/MANIFEST"),
        "kit 1\nfile bb 3 vendor/solid.js\nfile dd 10 x.html\n",
    )
    .unwrap();
    let before = csp::reads();
    for (target, status) in [
        ("/sub/", 200),
        ("/sub/new.html", 200),
        ("/sub/bad.html", 500),
        ("/sub/later.html", 200),
        ("/_kit/x.html", 200),
        ("/nope.html", 404),
    ] {
        let r = f.gate.answer(&nav(P, target, &c), T0);
        assert_eq!(r.status, status, "{target}");
    }
    assert_eq!(f.gate.answer(&nav(P, "/sub/", ""), T0).status, 200);
    assert_eq!(csp::reads(), before, "a request read a page");
}

/// A page is served with the policy its view kept for its bytes: the
/// policy names its blocks, a 2.x page gets the import map where the
/// record says, a page kept as refused gets the error page, and a page
/// with no record, or one whose bytes changed after the swap, gets the
/// strictest policy and its bytes as they are.
#[test]
fn a_page_is_served_with_the_policy_kept_for_its_bytes() {
    let f = fixture_2(true);
    let c = sign_in(&f, P, T0);
    let view = f.dir.join("plugins/floorplan/view");
    let page = "<!doctype html><head><style>p{}</style><script>go()</script>";
    std::fs::write(view.join("sub/a.html"), page).unwrap();
    swap(&f);
    let mut r = f.gate.answer(&nav(P, "/sub/a.html", &c), T0);
    let policy = r.header("Content-Security-Policy").unwrap().to_string();
    let m = kit_map(&kit_now(&f));
    for block in [&b"p{}"[..], b"go()", m.as_bytes()] {
        assert!(policy.contains(&csp::hash(block)), "{policy}");
    }
    assert_eq!(
        String::from_utf8(r.bytes()).unwrap(),
        format!(
            "<!doctype html><head><script type=\"importmap\">{m}</script><style>p{{}}</style><script>go()</script>"
        )
    );
    // The bytes change after the swap: no record is of them.
    std::fs::write(view.join("sub/a.html"), format!("{page} ")).unwrap();
    let mut r = f.gate.answer(&nav(P, "/sub/a.html", &c), T0);
    assert_eq!(r.status, 200);
    assert_eq!(
        r.header("Content-Security-Policy"),
        Some(csp::strictest(&f.gate.dashboard()).as_str())
    );
    assert_eq!(String::from_utf8(r.bytes()).unwrap(), format!("{page} "));
    assert!(!csp::strictest("https://e").contains("sha256"));
    assert!(!csp::strictest("https://e").contains("unsafe"));
    assert!(csp::strictest("https://e").contains("style-src-attr 'none';"));
    // Sandboxed, with no token: the page runs no script, not even its
    // own files, and follows no meta refresh.
    assert!(csp::strictest("https://e").ends_with("; sandbox"));
    // A record says why a page is refused.
    std::fs::write(view.join("sub/b.html"), "<p onclick=x()>leak</p>").unwrap();
    swap(&f);
    let mut r = f.gate.answer(&nav(P, "/sub/b.html", &c), T0);
    assert_eq!(r.status, 500);
    let text = String::from_utf8(r.bytes()).unwrap();
    assert!(text.contains("inline event handler (onclick)"), "{text}");
    assert!(!text.contains("leak"), "{text}");
}

/// How many policy records keep says it wrote.
fn records(wrote: &std::collections::BTreeMap<String, Option<String>>) -> usize {
    wrote.keys().filter(|k| k.starts_with("policy/")).count()
}

/// A refresh keeps the policy of a page of at most 512 KiB and reads a
/// larger one not at all, and reads at most 16 MiB of pages in all, each
/// file once and the same bytes worked once: past that, the rest get no
/// record. Here with caps of 100 bytes a page and 250 in all.
#[test]
fn a_refresh_keeps_pages_to_their_caps_each_read_once() {
    assert_eq!(csp::PAGE_KEPT, 512 << 10);
    assert_eq!(csp::VIEW_KEPT, 16 << 20);
    let page = |c: char, n: usize| format!("<p>{}</p>", c.to_string().repeat(n - 7));
    let dir = TestDir::new("gate-keep-caps");
    let one = dir.join("one");
    std::fs::create_dir_all(&one).unwrap();
    std::fs::write(one.join("a.html"), page('a', 100)).unwrap();
    let before = csp::reads();
    assert_eq!(
        records(&csp::keep_within(&one, KIT_MAP, 100, 250).unwrap()),
        1
    );
    let per = csp::reads() - before;
    assert!(per > 0);

    let view = dir.join("v");
    std::fs::create_dir_all(view.join("d")).unwrap();
    for (name, c, n) in [
        ("a.html", 'a', 100),
        ("b.html", 'b', 101),
        ("c.html", 'a', 100),
        ("d/e.html", 'e', 51),
        ("d/f.html", 'f', 1),
    ] {
        std::fs::write(view.join(name), page(c, n.max(7))).unwrap();
    }
    std::fs::write(view.join("big.js"), "x".repeat(1000)).unwrap();
    let before = csp::reads();
    assert_eq!(
        records(&csp::keep_within(&view, KIT_MAP, 100, 250).unwrap()),
        1
    );
    // a.html is worked; b.html, past 100 bytes, is not read; c.html, of
    // a.html's bytes, is read and not worked again; d/e.html would pass
    // 250 bytes, so it and d/f.html get no record.
    assert_eq!(csp::reads() - before, per);
    let has = |c: char, n: usize| csp::kept(&view, page(c, n.max(7)).as_bytes()).is_some();
    assert!(has('a', 100));
    assert!(!has('b', 101));
    assert!(!has('e', 51));
    assert!(!has('f', 1));
    // The pages past 250 bytes are marked by their place, unread; the one
    // over 100 bytes is not, as the gate does not serve it.
    let past = |name: &str| csp::past(&view, std::path::Path::new(name));
    assert!(past("d/e.html") && past("d/f.html"));
    assert!(!past("a.html") && !past("b.html") && !past("c.html"));
    let records = std::fs::read_dir(view.join(csp::KEPT)).unwrap().count();
    assert_eq!(records, 1);
}

/// A page with an event handler and a meta refresh: of 1000 bytes more it
/// is read and gets the error page; of 600 KiB more, past the 512 KiB a
/// refresh reads, the gate answers 404, and past the 16 MiB of pages a
/// refresh reads in all, the error page. No page tehas reads: a page
/// written after the view went in, or a view put in place by an earlier
/// tehas, is served under the strictest policy, sandboxed, until the next
/// refresh, and none of the three bodies holds the page.
#[test]
fn a_page_past_the_caps_is_not_served() {
    let f = fixture_2(true);
    let c = sign_in(&f, P, T0);
    let view = f.dir.join("plugins/floorplan/view");
    let bad = |more: usize| {
        format!(
            "<p onclick=x()>leak</p><meta http-equiv=refresh content=\"0;url=https://e.test\"><p>{}</p>",
            "x".repeat(more)
        )
    };
    std::fs::write(view.join("sub/aa-small.html"), bad(1000)).unwrap();
    std::fs::write(view.join("sub/big.html"), bad(600 << 10)).unwrap();
    // 32 copies of one page of 512 KiB, after the view's other pages, pass
    // the 16 MiB, each read once and worked once; zz.html comes after them
    // by name.
    let fill = format!("<p>{}</p>", "y".repeat((512 << 10) - 7));
    assert_eq!(fill.len() as u64, csp::PAGE_KEPT);
    for i in 0..32 {
        std::fs::write(view.join(format!("sub/fill{i:02}.html")), &fill).unwrap();
    }
    // Of other bytes than aa-small.html's, so no record is of them.
    std::fs::write(view.join("sub/zz.html"), bad(1001)).unwrap();
    swap(&f);
    assert_eq!(csp::kept(&view, bad(1001).as_bytes()), None);
    assert!(csp::kept(&view, fill.as_bytes()).is_some());
    assert_eq!(
        csp::kept(&view, bad(1000).as_bytes()).map(|k| k.plain.is_err()),
        Some(true)
    );
    assert_eq!(csp::kept(&view, bad(600 << 10).as_bytes()), None);
    let before = csp::reads();
    for (target, status) in [
        ("/sub/aa-small.html", 500),
        ("/sub/big.html", 404),
        ("/sub/zz.html", 500),
        ("/sub/fill00.html", 200),
    ] {
        let mut r = f.gate.answer(&nav(P, target, &c), T0);
        assert_eq!(r.status, status, "{target}");
        let text = String::from_utf8(r.bytes()).unwrap();
        assert!(!text.contains("leak"), "{target}: {text}");
        if target == "/sub/zz.html" {
            assert!(text.contains("past the 16 MiB"), "{text}");
        }
    }
    assert_eq!(csp::reads(), before, "a request read a page");
    // A page past the 16 MiB whose bytes are a kept page's is served with
    // that page's policy: the record is of its bytes.
    std::fs::write(view.join("sub/zz.html"), &fill).unwrap();
    assert_eq!(f.gate.answer(&nav(P, "/sub/zz.html", &c), T0).status, 200);
}

/// A page of the kit is held to the gate's 8 MiB, not to the 512 KiB a
/// refresh reads of a view's page: it gets the strictest.
#[test]
fn a_kit_page_over_512_kib_gets_the_strictest() {
    let f = fixture_2(true);
    let c = sign_in(&f, P, T0);
    let big = format!("<p>{}</p>", "x".repeat(600 << 10));
    std::fs::write(f.dir.join("fun/kit/x.html"), &big).unwrap();
    std::fs::write(
        f.dir.join("fun/kit/MANIFEST"),
        "kit 1\nfile bb 3 vendor/solid.js\nfile dd 10 x.html\n",
    )
    .unwrap();
    let r = f.gate.answer(&nav(P, "/_kit/x.html", &c), T0);
    assert_eq!(r.status, 200);
    assert_eq!(
        r.header("Content-Security-Policy"),
        Some(csp::strictest(&f.gate.dashboard()).as_str())
    );
}

/// The gate's own pages carry the policy of the gate's own blocks, its
/// style and its poll of the sign-in, and nothing else.
#[test]
fn the_gate_s_own_pages_carry_the_policy_of_its_own_blocks() {
    let f = fixture();
    let r = f.gate.answer(&nav(P, "/", ""), T0);
    assert_eq!(r.status, 200);
    let policy = r.header("Content-Security-Policy").unwrap();
    assert_eq!(policy, csp::policy(&page::blocks(), &f.gate.dashboard()));
    let mut r = f.gate.answer(&nav(P, "/", ""), T0);
    let doc = r.bytes();
    let b = csp::blocks(&doc).unwrap();
    for h in b.scripts.iter().chain(&b.styles) {
        assert!(policy.contains(h.as_str()), "{h}");
    }
}

/// A record is read only in the shape a swap writes, and one of another
/// shape is no record.
#[test]
fn a_kept_record_of_another_shape_is_no_record() {
    let dir = TestDir::new("gate-kept");
    let doc = b"<p>x</p>";
    let at = dir.join(csp::KEPT);
    std::fs::create_dir_all(&at).unwrap();
    let file = at.join(tehas_core::sum::sha256_hex(doc));
    std::fs::write(&file, csp::record(doc, KIT_MAP)).unwrap();
    let kept = csp::kept(&dir, doc).unwrap();
    assert_eq!(kept.at, 0);
    assert_eq!(
        kept.plain,
        Ok("script-src 'self'; style-src 'self'".to_string())
    );
    for bad in [
        "",
        "at x\nplain a\nmapped b\n",
        "at 0\nmapped a\nplain b\n",
        "at 0\nplain a\n",
    ] {
        std::fs::write(&file, bad).unwrap();
        assert_eq!(csp::kept(&dir, doc), None, "{bad:?}");
    }
}

// --- Versioned paths ------------------------------------------------------

/// The version of the fixtures' plugin, which their catalog says.
const V: &str = "0123456789abcdef";

/// The version of the kit the fixture installed now.
fn kit_now(f: &Fix) -> String {
    kit_version(&std::fs::read(f.dir.join("fun/kit/MANIFEST")).unwrap())
}

/// The fixture with `floorplan` at the version [`V`], its view `/` and a
/// 2.x view `/sub/`.
fn fixture_v() -> Fix {
    let mut books = HashMap::new();
    let mut f = facts(true);
    f.paths = vec![("/".to_string(), true), ("/sub/".to_string(), true)];
    f.version = Some(V.to_string());
    books.insert("floorplan".to_string(), f);
    books.insert("specs".to_string(), facts(false));
    fixture_of(Level::Write, DOMAIN, false, TestDir::new("gate-v"), |_| {
        Box::new(Books(books))
    })
}

#[test]
fn a_file_at_the_installed_version_is_served_for_good() {
    let f = fixture_v();
    let c = sign_in(&f, P, T0);
    let mut r = f.gate.answer(&fetch(P, &format!("/_v/{V}/app.js"), &c), T0);
    assert_eq!(r.status, 200);
    assert_eq!(r.bytes(), b"console.log(1)".to_vec());
    assert_eq!(r.header("Cache-Control"), Some(IMMUTABLE));
    assert_eq!(
        r.header("Cache-Control"),
        Some("private, max-age=31536000, immutable")
    );
    // Served to anyone, the cookie unread: it does not vary by it (#4619).
    assert_eq!(r.header("Vary"), None);
    assert_eq!(r.header("Access-Control-Allow-Origin"), Some("*"));
}

#[test]
fn a_page_at_the_installed_version_is_served_and_not_kept() {
    let f = fixture_v();
    let c = sign_in(&f, P, T0);
    let mut r = f.gate.answer(&nav(P, &format!("/_v/{V}/"), &c), T0);
    assert_eq!(r.status, 200);
    assert_eq!(r.bytes(), b"<!doctype html><p>map</p>".to_vec());
    assert_eq!(r.header("Cache-Control"), Some("private, no-store"));
    assert!(r.header("ETag").is_none());
}

#[test]
fn a_path_of_another_version_is_refused_and_never_served() {
    let f = fixture_v();
    let c = sign_in(&f, P, T0);
    for t in [
        "/_v/fedcba9876543210/app.js",
        "/_v/fedcba9876543210/",
        "/_v/fedcba9876543210/sub/",
    ] {
        let mut r = f.gate.answer(&fetch(P, t, &c), T0);
        assert_eq!(r.status, 404, "{t}");
        assert_eq!(r.header("Cache-Control"), Some("private, no-store"), "{t}");
        let body = String::from_utf8(r.bytes()).unwrap();
        assert!(body.contains("This version is gone"), "{t}: {body}");
        assert!(!body.contains("console.log"), "{t}");
    }
    // Without a version installed, no version's path serves.
    let g = fixture();
    let d = sign_in(&g, P, T0);
    let r = g.gate.answer(&fetch(P, &format!("/_v/{V}/app.js"), &d), T0);
    assert_eq!(r.status, 404);
}

#[test]
fn a_plain_path_is_still_served_and_never_kept() {
    let f = fixture_v();
    let c = sign_in(&f, P, T0);
    let mut r = f.gate.answer(&fetch(P, "/app.js", &c), T0);
    assert_eq!(r.status, 200);
    assert_eq!(r.bytes(), b"console.log(1)".to_vec());
    assert_eq!(r.header("Cache-Control"), Some("private, no-store"));
    let k = f.gate.answer(&fetch(P, "/_kit/vendor/solid.js", &c), T0);
    assert_eq!(k.status, 200);
    assert_eq!(k.header("Cache-Control"), Some("private, no-store"));
}

#[test]
fn a_navigation_to_a_plain_path_goes_to_the_installed_version() {
    let f = fixture_v();
    let c = sign_in(&f, P, T0);
    for (t, to) in [
        ("/", format!("/_v/{V}/")),
        ("/sub/", format!("/_v/{V}/sub/")),
        ("/sub/index.html", format!("/_v/{V}/sub/index.html")),
        ("/sub/?a=1&b=2", format!("/_v/{V}/sub/?a=1&b=2")),
        ("/a%20b.html", format!("/_v/{V}/a%20b.html")),
    ] {
        let r = f.gate.answer(&nav(P, t, &c), T0);
        assert_eq!(r.status, 303, "{t}");
        assert_eq!(location(&r), format!("https://{P}{to}"), "{t}");
        assert_eq!(r.header("Cache-Control"), Some("private, no-store"), "{t}");
    }
    // The page at the version's path: its relative URLs are of the version.
    let r = f.gate.answer(&nav(P, &format!("/_v/{V}/sub/"), &c), T0);
    assert_eq!(r.status, 200);
    // No session: a version's path needs none (#4619), so a stale
    // version's link goes on to the installed one all the same.
    let r = f.gate.answer(&nav(P, "/_v/fedcba9876543210/sub/", ""), T0);
    assert_eq!(r.status, 303);
    assert_eq!(location(&r), format!("https://{P}/_v/{V}/sub/"));
    // A sign-in's way back from a version's path is the plain path, so it
    // lands on the version installed then.
    let mut r = f.gate.answer(&nav(P, "/sub/", ""), T0);
    assert_eq!(r.status, 200);
    let page = String::from_utf8(r.bytes()).unwrap();
    assert!(page.contains("back=%2Fsub%2F\""), "{page}");
    assert_eq!(
        path::back("/_v/fedcba9876543210/sub/").as_deref(),
        Some("/sub/")
    );
    // A view with no version installed is served at its plain path.
    let g = fixture();
    let d = sign_in(&g, P, T0);
    assert_eq!(g.gate.answer(&nav(P, "/", &d), T0).status, 200);
}

#[test]
fn a_climb_out_of_a_version_s_path_is_refused() {
    let f = fixture_v();
    let c = sign_in(&f, P, T0);
    for t in [
        format!("/_v/{V}/../app.js"),
        format!("/_v/{V}/%2e%2e/app.js"),
        format!("/_v/{V}/%2E%2E/app.js"),
        format!("/_v/{V}/..%2fapp.js"),
        format!("/_v/{V}/..%5capp.js"),
        format!("/_v/{V}/%2e%2e%2fapp.js"),
        format!("/_v/{V}/sub/../../app.js"),
        format!("/_v/{V}/_tehas/commit"),
        format!("/_v/{V}/_session"),
        format!("/_v/{}/app.js", V.to_uppercase()),
        "/_v/0123/app.js".to_string(),
        format!("/_kit/_v/{V}/../../app.js"),
    ] {
        let r = f.gate.answer(&fetch(P, &t, &c), T0);
        assert_ne!(r.status, 200, "{t}");
        assert_ne!(r.header("Cache-Control"), Some(IMMUTABLE), "{t}");
    }
}

#[test]
fn the_import_map_names_the_kit_at_its_version() {
    let f = fixture_v();
    let c = sign_in(&f, P, T0);
    let kv = kit_now(&f);
    let mut r = f.gate.answer(&nav(P, &format!("/_v/{V}/sub/"), &c), T0);
    assert_eq!(r.status, 200);
    let page = String::from_utf8(r.bytes()).unwrap();
    let want = format!("\"solid-js\":\"/_kit/_v/{kv}/vendor/solid.js\"");
    assert!(page.contains(&want), "{page}");
    let to = format!("/_kit/_v/{kv}/vendor/solid.js");
    assert_eq!(
        path::route(&path::normalise(&to).unwrap()),
        Route::KitAt(kv.clone(), "vendor/solid.js".to_string())
    );
    let mut k = f.gate.answer(&fetch(P, &to, &c), T0);
    assert_eq!(k.status, 200);
    assert_eq!(k.bytes(), b"s()".to_vec());
    assert_eq!(k.header("Cache-Control"), Some(IMMUTABLE));
    // An update of the kit moves its version; the old one is gone.
    std::fs::write(
        f.dir.join("fun/kit/MANIFEST"),
        "kit 1\nfile ee 3 press.js\nfile bb 3 vendor/solid.js\n",
    )
    .unwrap();
    assert_ne!(kit_now(&f), kv);
    let gone = f.gate.answer(&fetch(P, &to, &c), T0);
    assert_eq!(gone.status, 404);
    let mut r = f.gate.answer(&nav(P, &format!("/_v/{V}/sub/"), &c), T0);
    let page = String::from_utf8(r.bytes()).unwrap();
    assert!(
        page.contains(&format!("/_kit/_v/{}/", kit_now(&f))),
        "{page}"
    );
}

#[test]
fn the_kit_s_version_is_the_start_of_its_manifest_s_sha256() {
    let v = kit_version(b"kit 1\n");
    assert!(path::is_version(&v), "{v}");
    assert_eq!(v, tehas_core::sum::sha256_hex(b"kit 1\n")[..16]);
}

// --- Versions of the view's contents ---------------------------------------

/// `floorplan` installed and pinned at a commit whose manifest has the 2.x
/// view `map`, with no view yet, and the commit.
fn fixture_pinned(name: &str) -> (Fix, String) {
    let dir = TestDir::new(name);
    let d = plugin_repo(&dir, &["Floorplan"]).remove(0);
    std::fs::create_dir_all(dir.join("plugins/floorplan")).unwrap();
    std::fs::write(
        dir.join("plugins/floorplan/state.json"),
        format!(r#"{{"api":1,"state":"ready","commit":"{d}"}}"#),
    )
    .unwrap();
    std::fs::write(
        dir.join("plugins/floorplan/enablement.json"),
        r#"{"api":1,"enabled":true,"why":null}"#,
    )
    .unwrap();
    let pins = tehas_core::plugin::pins(&format!("floorplan=https://example.test/fp@{d}")).unwrap();
    let mut grants = HashMap::new();
    grants.insert(
        "floorplan".to_string(),
        tehas_core::plugin::grants(&format!("{d} view:map")).unwrap(),
    );
    let f = fixture_of(Level::Write, DOMAIN, false, dir, |home| {
        Box::new(catalog::Installed::new(home.to_path_buf(), pins, grants))
    });
    (f, d)
}

/// A refresh of `floorplan` at `commit` that leaves `files` in `/out`: the
/// policies kept and the view put in place, as the refresh does it.
fn refresh(f: &Fix, commit: &str, files: &[(&str, &str)]) {
    let made = f.dir.join("plugins/floorplan/view.made");
    let _ = std::fs::remove_dir_all(&made);
    for (path, text) in files {
        let at = made.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    let kept = csp::keep(&made, KIT_MAP).unwrap();
    tehas_ops::plugin::runs::put_view(&f.dir, "floorplan", &made, commit, &kept).unwrap();
}

/// The version a navigation to `/map/` is sent on to.
fn version_now(f: &Fix, cookie: &str) -> String {
    let r = f.gate.answer(&nav(P, "/map/", cookie), T0);
    assert_eq!(r.status, 303);
    let at = location(&r);
    let rest = at.strip_prefix(&format!("https://{P}/_v/")).unwrap();
    rest.split('/').next().unwrap().to_string()
}

#[test]
fn a_refresh_at_the_same_pin_that_changes_a_file_changes_the_version() {
    let (f, d) = fixture_pinned("gate-v-refresh");
    refresh(
        &f,
        &d,
        &[
            ("map/index.html", "<p>map</p>"),
            ("map/app.js", "console.log(1)"),
        ],
    );
    let c = sign_in(&f, P, T0);
    let v1 = version_now(&f, &c);
    assert!(path::is_version(&v1), "{v1}");
    let old = format!("/_v/{v1}/map/app.js");
    let mut r = f.gate.answer(&fetch(P, &old, &c), T0);
    assert_eq!((r.status, r.bytes()), (200, b"console.log(1)".to_vec()));
    assert_eq!(r.header("Cache-Control"), Some(IMMUTABLE));
    // The product moved; the refresh runs again at the same pin.
    refresh(
        &f,
        &d,
        &[
            ("map/index.html", "<p>map</p>"),
            ("map/app.js", "console.log(2)"),
        ],
    );
    let v2 = version_now(&f, &c);
    assert_ne!(v1, v2);
    let r = f.gate.answer(&fetch(P, &old, &c), T0);
    assert_eq!(r.status, 404);
    assert_ne!(r.header("Cache-Control"), Some(IMMUTABLE));
    let mut r = f
        .gate
        .answer(&fetch(P, &format!("/_v/{v2}/map/app.js"), &c), T0);
    assert_eq!((r.status, r.bytes()), (200, b"console.log(2)".to_vec()));
    assert_eq!(r.header("Cache-Control"), Some(IMMUTABLE));
    // The same bytes again: the same version.
    refresh(
        &f,
        &d,
        &[
            ("map/index.html", "<p>map</p>"),
            ("map/app.js", "console.log(2)"),
        ],
    );
    assert_eq!(version_now(&f, &c), v2);
}

#[test]
fn a_view_from_an_older_refresh_has_no_version_and_is_served_plain() {
    let (f, d) = fixture_pinned("gate-v-older");
    let view = f.dir.join("plugins/floorplan/view/map");
    std::fs::create_dir_all(&view).unwrap();
    std::fs::write(view.join("index.html"), "<p>map</p>").unwrap();
    std::fs::write(view.join("app.js"), "console.log(1)").unwrap();
    swap(&f);
    let stamp = tehas_ops::plugin::runs::view_commit(&f.dir.join("plugins/floorplan/view"));
    std::fs::create_dir_all(stamp.parent().unwrap()).unwrap();
    std::fs::write(&stamp, format!("{d}\n")).unwrap();
    let c = sign_in(&f, P, T0);
    assert_eq!(f.gate.answer(&nav(P, "/map/", &c), T0).status, 200);
    let mut r = f.gate.answer(&fetch(P, "/map/app.js", &c), T0);
    assert_eq!((r.status, r.bytes()), (200, b"console.log(1)".to_vec()));
    assert_eq!(r.header("Cache-Control"), Some("private, no-store"));
    let r = f
        .gate
        .answer(&fetch(P, &format!("/_v/{V}/map/app.js"), &c), T0);
    assert_eq!(r.status, 404);
}

#[test]
fn a_version_stamp_through_a_link_is_no_version() {
    let (f, d) = fixture_pinned("gate-v-link");
    refresh(&f, &d, &[("map/index.html", "<p>map</p>")]);
    let stamp = f.dir.join("plugins/floorplan/view/_tehas/version");
    let outside = f.dir.join("outside");
    std::fs::write(&outside, "fedcba9876543210\n").unwrap();
    std::fs::remove_file(&stamp).unwrap();
    std::os::unix::fs::symlink(&outside, &stamp).unwrap();
    let c = sign_in(&f, P, T0);
    let r = f.gate.answer(&nav(P, "/map/", &c), T0);
    assert_eq!(r.status, 200);
    let r = f.gate.answer(&nav(P, "/_v/fedcba9876543210/map/", &c), T0);
    assert_ne!(r.status, 200);
}

/// A refresh's out is the plugin's: a policy record it left there is not
/// kept, the refresh is refused, and the page keeps the policy the last
/// good refresh worked out.
#[test]
fn a_policy_record_in_the_out_is_refused_and_never_served() {
    let (f, d) = fixture_pinned("gate-v-planted");
    refresh(&f, &d, &[("map/index.html", "<p>map</p>")]);
    let made = f.dir.join("plugins/floorplan/view.made");
    std::fs::create_dir_all(made.join("map")).unwrap();
    std::fs::write(made.join("map/index.html"), "<p>map</p>").unwrap();
    let wide = "script-src 'unsafe-inline' https://wide.example; connect-src https://wide.example";
    let record = made
        .join(csp::KEPT)
        .join(tehas_core::sum::sha256_hex(b"<p>map</p>"));
    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    std::fs::write(&record, format!("at 0\nplain {wide}\nmapped {wide}\n")).unwrap();
    let kept = csp::keep(&made, KIT_MAP);
    let put = kept
        .as_ref()
        .ok()
        .map(|k| tehas_ops::plugin::runs::put_view(&f.dir, "floorplan", &made, &d, k));
    let c = sign_in(&f, P, T0);
    let r = follow(&f, &nav(P, "/map/", &c));
    assert_eq!(r.status, 200);
    let policy = r.header("Content-Security-Policy").unwrap_or_default();
    assert!(!policy.contains("wide.example"), "{policy}");
    assert!(policy.contains("connect-src 'none'"), "{policy}");
    let e = kept.unwrap_err();
    assert!(e.to_string().contains("_tehas"), "{e}");
    assert!(put.is_none());
}

/// keep makes `_tehas` and what is in it itself: an out with a `_tehas` of
/// any kind is refused, and nothing is written in it or through it.
#[test]
fn an_out_with_a_tehas_of_its_own_is_refused_by_keep() {
    let dir = TestDir::new("gate-keep-own");
    let outside = dir.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    type Plant = fn(&std::path::Path, &std::path::Path) -> std::io::Result<()>;
    let cases: [(&str, Plant); 3] = [
        ("dir", |at, _| std::fs::create_dir(at)),
        ("file", |at, _| std::fs::write(at, "")),
        ("link", |at, to| std::os::unix::fs::symlink(to, at)),
    ];
    for (case, plant) in cases {
        let view = dir.join(case);
        std::fs::create_dir_all(&view).unwrap();
        std::fs::write(view.join("index.html"), "<p>map</p>").unwrap();
        plant(&view.join("_tehas"), &outside).unwrap();
        let e = csp::keep(&view, KIT_MAP).unwrap_err();
        assert!(e.to_string().contains("_tehas"), "{case}: {e}");
        assert!(!view.join(csp::KEPT).exists(), "{case}");
        let inside = std::fs::read_dir(&outside).unwrap().count();
        assert_eq!(inside, 0, "{case}");
    }
}

/// A mark of a page past the cap that the out already holds as a link to
/// a file outside it: refused, and the file is as it was.
#[test]
fn a_past_mark_in_the_out_as_a_link_writes_nothing_outside() {
    let dir = TestDir::new("gate-keep-mark");
    let view = dir.join("v");
    std::fs::create_dir_all(view.join(csp::PAST)).unwrap();
    std::fs::write(view.join("a.html"), "<p>aaaaa</p>").unwrap();
    std::fs::write(view.join("b.html"), "<p>bbbbb</p>").unwrap();
    let victim = dir.join("victim");
    std::fs::write(&victim, "precious\n").unwrap();
    let mark = view
        .join(csp::PAST)
        .join(tehas_core::sum::sha256_hex(b"b.html"));
    std::os::unix::fs::symlink(&victim, mark).unwrap();
    let kept = csp::keep_within(&view, KIT_MAP, 100, 15);
    assert_eq!(std::fs::read_to_string(&victim).unwrap(), "precious\n");
    let e = kept.unwrap_err();
    assert!(e.to_string().contains("_tehas"), "{e}");
}

const WIDE: &str =
    "script-src 'unsafe-inline' https://wide.example; connect-src https://wide.example";

/// The fixture's out with the page `<p>map</p><p>3</p>`.
fn made_of_page(f: &Fix) -> (std::path::PathBuf, &'static [u8]) {
    let page: &[u8] = b"<p>map</p><p>3</p>";
    let made = f.dir.join("plugins/floorplan/view.made");
    let _ = std::fs::remove_dir_all(&made);
    std::fs::create_dir_all(made.join("map")).unwrap();
    std::fs::write(made.join("map/index.html"), page).unwrap();
    (made, page)
}

/// A record of [`WIDE`] for `page` written into `made` by the plugin.
fn plant_wide(made: &std::path::Path, page: &[u8]) {
    let record = made.join(csp::KEPT).join(tehas_core::sum::sha256_hex(page));
    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    std::fs::write(&record, format!("at 0\nplain {WIDE}\nmapped {WIDE}\n")).unwrap();
}

/// The page at `/map/` is the last good refresh's, with its policy.
fn served_as_before(f: &Fix) {
    let c = sign_in(f, P, T0);
    let mut r = follow(f, &nav(P, "/map/", &c));
    assert_eq!(r.status, 200);
    let policy = r.header("Content-Security-Policy").unwrap_or_default();
    assert!(!policy.contains("wide.example"), "{policy}");
    assert!(policy.contains("connect-src 'none'"), "{policy}");
    let body = String::from_utf8(r.bytes()).unwrap();
    assert!(!body.contains("<p>3</p>"), "{body}");
}

/// put_view takes only the `_tehas` keep made: one the plugin left in an
/// out that keep never ran on is refused, and the view before stays.
#[test]
fn put_view_refuses_a_tehas_keep_did_not_make() {
    let (f, d) = fixture_pinned("gate-v-unkept");
    refresh(&f, &d, &[("map/index.html", "<p>map</p>")]);
    let (made, page) = made_of_page(&f);
    plant_wide(&made, page);
    let none = std::collections::BTreeMap::new();
    let put = tehas_ops::plugin::runs::put_view(&f.dir, "floorplan", &made, &d, &none);
    served_as_before(&f);
    let e = put.unwrap_err();
    assert!(e.to_string().contains("_tehas/policy"), "{e}");
}

/// A `_tehas` put in place of the one keep made, between keep and
/// put_view, is refused, and the view before stays.
#[test]
fn put_view_refuses_a_tehas_replaced_after_keep() {
    let (f, d) = fixture_pinned("gate-v-replaced");
    refresh(&f, &d, &[("map/index.html", "<p>map</p>")]);
    let (made, page) = made_of_page(&f);
    let kept = csp::keep(&made, KIT_MAP).unwrap();
    std::fs::remove_dir_all(made.join("_tehas")).unwrap();
    plant_wide(&made, page);
    let put = tehas_ops::plugin::runs::put_view(&f.dir, "floorplan", &made, &d, &kept);
    served_as_before(&f);
    let e = put.unwrap_err();
    assert!(e.to_string().contains("_tehas/policy"), "{e}");
}

/// keep then put_view, as the refresh runs them: the page is served with
/// the policy keep worked out from its bytes.
#[test]
fn a_refresh_serves_the_policy_keep_kept() {
    let (f, d) = fixture_pinned("gate-v-kept");
    let page = "<p>map</p><script>go()</script>";
    refresh(&f, &d, &[("map/index.html", page)]);
    let view = f.dir.join("plugins/floorplan/view");
    assert!(csp::kept(&view, page.as_bytes()).is_some());
    let c = sign_in(&f, P, T0);
    let r = follow(&f, &nav(P, "/map/", &c));
    assert_eq!(r.status, 200);
    let policy = r.header("Content-Security-Policy").unwrap_or_default();
    assert!(policy.contains(&csp::hash(b"go()")), "{policy}");
    // The kept policy, not the strictest: its sandbox allows scripts.
    assert!(policy.ends_with("; sandbox allow-scripts"), "{policy}");
}

#[test]
fn a_navigation_to_a_version_not_installed_goes_to_the_installed_one() {
    let f = fixture_v();
    let c = sign_in(&f, P, T0);
    for (t, to) in [
        ("/_v/fedcba9876543210/sub/", format!("/_v/{V}/sub/")),
        ("/_v/fedcba9876543210/", format!("/_v/{V}/")),
        ("/_v/fedcba9876543210/sub/?a=1", format!("/_v/{V}/sub/?a=1")),
    ] {
        let r = f.gate.answer(&nav(P, t, &c), T0);
        assert_eq!(r.status, 303, "{t}");
        assert_eq!(location(&r), format!("https://{P}{to}"), "{t}");
        // A fetch of the same path is refused.
        let r = f.gate.answer(&fetch(P, t, &c), T0);
        assert_eq!(r.status, 404, "{t}");
    }
    // No version installed: the plain path.
    let g = fixture();
    let d = sign_in(&g, P, T0);
    let r = g.gate.answer(&nav(P, "/_v/fedcba9876543210/sub/", &d), T0);
    assert_eq!(r.status, 303);
    assert_eq!(location(&r), format!("https://{P}/sub/"));
}

/// The fixture's kit with `island.js` and `kit.css` listed, each file's
/// sha256 and size its own.
fn kit_with_island(f: &Fix) {
    let kit = f.dir.join("fun/kit");
    let files = [
        ("island.js", "i()"),
        ("kit.css", "p{}"),
        ("press.js", "p()"),
        ("vendor/solid.js", "s()"),
    ];
    let mut manifest = "kit 1\n".to_string();
    for (path, text) in files {
        std::fs::write(kit.join(path), text).unwrap();
        manifest.push_str(&format!(
            "file {} {} {path}\n",
            tehas_core::sum::sha256_hex(text.as_bytes()),
            text.len()
        ));
    }
    std::fs::write(kit.join("MANIFEST"), manifest).unwrap();
}

#[test]
fn a_view_s_relative_address_of_the_kit_goes_to_the_kit_at_its_version() {
    let f = fixture_v();
    kit_with_island(&f);
    let c = sign_in(&f, P, T0);
    let kv = kit_now(&f);
    for (file, bytes) in [("island.js", "i()"), ("kit.css", "p{}")] {
        let t = format!("/_v/{V}/_kit/{file}");
        let r = f.gate.answer(&fetch(P, &t, &c), T0);
        assert_eq!(r.status, 303, "{t}");
        assert_eq!(
            location(&r),
            format!("https://{P}/_kit/_v/{kv}/{file}"),
            "{t}"
        );
        let mut r = follow(&f, &fetch(P, &t, &c));
        assert_eq!(
            (r.status, r.bytes()),
            (200, bytes.as_bytes().to_vec()),
            "{t}"
        );
        assert_eq!(r.header("Cache-Control"), Some(IMMUTABLE), "{t}");
    }
    for t in [
        format!("/_v/{V}/_tehas/commit"),
        format!("/_v/{V}/_kit/not-listed.js"),
        format!("/_v/{V}/_kit/MANIFEST"),
        format!("/_v/{V}/_session"),
        format!("/_v/{V}/_frame/a"),
    ] {
        let r = f.gate.answer(&fetch(P, &t, &c), T0);
        assert_eq!(r.status, 404, "{t}");
    }
}

#[test]
fn a_kit_file_not_of_its_manifest_is_never_served_for_good() {
    let f = fixture_v();
    kit_with_island(&f);
    let c = sign_in(&f, P, T0);
    let kit = f.dir.join("fun/kit");
    // Mid update: the new MANIFEST is in, the old solid.js is not yet
    // replaced.
    let manifest = std::fs::read_to_string(kit.join("MANIFEST"))
        .unwrap()
        .replace(
            &format!("{} 3 vendor/solid.js", tehas_core::sum::sha256_hex(b"s()")),
            &format!("{} 4 vendor/solid.js", tehas_core::sum::sha256_hex(b"s2()")),
        );
    std::fs::write(kit.join("MANIFEST"), &manifest).unwrap();
    let kv = kit_now(&f);
    let t = format!("/_kit/_v/{kv}/vendor/solid.js");
    let r = f.gate.answer(&fetch(P, &t, &c), T0);
    assert_ne!(r.header("Cache-Control"), Some(IMMUTABLE));
    assert_eq!(r.header("Cache-Control"), Some("private, no-store"));
    // A file of matching bytes is kept.
    let r = f
        .gate
        .answer(&fetch(P, &format!("/_kit/_v/{kv}/press.js"), &c), T0);
    assert_eq!(r.header("Cache-Control"), Some(IMMUTABLE));
    // The new bytes in: kept.
    std::fs::write(kit.join("vendor/solid.js"), "s2()").unwrap();
    let mut r = f.gate.answer(&fetch(P, &t, &c), T0);
    assert_eq!((r.status, r.bytes()), (200, b"s2()".to_vec()));
    assert_eq!(r.header("Cache-Control"), Some(IMMUTABLE));
    // Of the listed size, but not the listed bytes: not immutable.
    std::fs::write(kit.join("vendor/solid.js"), "s3()").unwrap();
    let mut r = f.gate.answer(&fetch(P, &t, &c), T0);
    assert_eq!((r.status, r.bytes()), (200, b"s3()".to_vec()));
    assert_eq!(r.header("Cache-Control"), Some("private, no-store"));
}

#[test]
fn a_version_s_path_without_its_slash_goes_to_the_slash() {
    let f = fixture_v();
    let c = sign_in(&f, P, T0);
    for (t, to) in [
        (format!("/_v/{V}"), format!("/_v/{V}/")),
        (format!("/_v/{V}?a=1"), format!("/_v/{V}/?a=1")),
    ] {
        for req in [nav(P, &t, &c), fetch(P, &t, &c)] {
            let r = f.gate.answer(&req, T0);
            assert_eq!(r.status, 303, "{t}");
            assert_eq!(location(&r), format!("https://{P}{to}"), "{t}");
        }
    }
}

/// A catalog whose view is swapped for one of another version after its
/// first read once armed.
struct Swapped(Arc<Mutex<u8>>, Facts);

impl Catalog for Swapped {
    fn facts(&self, name: &str) -> Option<Facts> {
        let mut state = self.0.lock().unwrap();
        let mut f = self.1.clone();
        match *state {
            1 => *state = 2,
            2 => f.version = Some("fedcba9876543210".to_string()),
            _ => {}
        }
        (name == "floorplan").then_some(f)
    }
}

#[test]
fn a_view_swapped_in_after_the_check_is_never_served_under_the_old_version() {
    let mut facts = facts(true);
    facts.version = Some(V.to_string());
    let armed = Arc::new(Mutex::new(0));
    let at = Arc::clone(&armed);
    let f = fixture_of(
        Level::Write,
        DOMAIN,
        false,
        TestDir::new("gate-v-swap"),
        |_| Box::new(Swapped(at, facts)),
    );
    let c = sign_in(&f, P, T0);
    let t = format!("/_v/{V}/app.js");
    assert_eq!(f.gate.answer(&fetch(P, &t, &c), T0).status, 200);
    *armed.lock().unwrap() = 1;
    let r = f.gate.answer(&fetch(P, &t, &c), T0);
    assert_eq!(r.status, 404);
    assert_ne!(r.header("Cache-Control"), Some(IMMUTABLE));
}

#[test]
fn a_navigation_to_a_path_with_a_doubled_slash_goes_to_the_installed_version() {
    let f = fixture_v();
    let c = sign_in(&f, P, T0);
    for (t, to) in [
        ("//sub/", format!("/_v/{V}/sub/")),
        ("//app.js", format!("/_v/{V}/app.js")),
    ] {
        let r = f.gate.answer(&nav(P, t, &c), T0);
        assert_eq!(r.status, 303, "{t}");
        assert_eq!(location(&r), format!("https://{P}{to}"), "{t}");
    }
}

// --- Versioned paths need no session (#4619) --------------------------------

/// A module script's fetch from a view's opaque frame: its origin is
/// `null`, so it is of another site and carries no cookie.
fn opaque(host: &str, target: &str) -> Request {
    Request::new(
        "GET",
        target,
        &[
            ("Host", host),
            ("Sec-Fetch-Mode", "cors"),
            ("Sec-Fetch-Site", "cross-site"),
            ("Sec-Fetch-Dest", "script"),
            ("Origin", "null"),
        ],
    )
}

/// The headers of an answer under a version's path, served to anyone: any
/// origin may read it and no credential goes with it.
fn assert_shared(r: &Response, what: &str) {
    assert_eq!(r.header("Access-Control-Allow-Origin"), Some("*"), "{what}");
    assert!(
        r.header("Access-Control-Allow-Credentials").is_none(),
        "{what}"
    );
    assert_eq!(
        r.header("Cross-Origin-Resource-Policy"),
        Some("cross-origin"),
        "{what}"
    );
    assert_ne!(r.header("Vary"), Some("Cookie"), "{what}");
    for (k, v) in &BASE[3..] {
        assert_eq!(r.header(k), Some(*v), "{k} on {what}");
    }
    assert_eq!(r.header("Permissions-Policy"), Some(PERMISSIONS), "{what}");
}

/// The headers of an answer that a session guards, as [`assert_base`] has
/// them, without asking for `private, no-store`.
fn assert_guarded(r: &Response, what: &str) {
    assert!(
        !r.headers
            .iter()
            .any(|(k, _)| k.to_ascii_lowercase().starts_with("access-control-")),
        "{what}"
    );
    assert_eq!(
        r.header("Cross-Origin-Resource-Policy"),
        Some("same-origin"),
        "{what}"
    );
    assert_eq!(r.header("Vary"), Some("Cookie"), "{what}");
}

#[test]
fn a_view_s_file_under_its_version_loads_with_no_session_and_cors() {
    let f = fixture_v();
    let t = format!("/_v/{V}/app.js");
    for (what, req) in [("opaque", opaque(P, &t)), ("same origin", fetch(P, &t, ""))] {
        let mut r = f.gate.answer(&req, T0);
        assert_eq!(r.status, 200, "{what}");
        assert_eq!(r.bytes(), b"console.log(1)".to_vec(), "{what}");
        assert_eq!(r.header("Cache-Control"), Some(IMMUTABLE), "{what}");
        assert_shared(&r, what);
    }
    // The page itself, navigated to in the dock's frame with no cookie.
    let mut r = f.gate.answer(&nav(P, &format!("/_v/{V}/"), ""), T0);
    assert_eq!(r.status, 200);
    assert_eq!(r.bytes(), b"<!doctype html><p>map</p>".to_vec());
    assert_eq!(r.header("Cache-Control"), Some("private, no-store"));
    assert_shared(&r, "page");
    // Another version's path: gone, and not shared (#4619 round 3).
    let r = f.gate.answer(&opaque(P, "/_v/fedcba9876543210/app.js"), T0);
    assert_eq!(r.status, 404);
    assert_guarded(&r, "gone");
}

#[test]
fn a_kit_file_under_its_version_loads_with_no_session_and_cors() {
    let f = fixture_v();
    let kv = kit_now(&f);
    let t = format!("/_kit/_v/{kv}/vendor/solid.js");
    let mut r = f.gate.answer(&opaque(P, &t), T0);
    assert_eq!(r.status, 200);
    assert_eq!(r.bytes(), b"s()".to_vec());
    assert_eq!(r.header("Cache-Control"), Some(IMMUTABLE));
    assert_shared(&r, "kit");
    // The view's relative address of the kit: its redirect is read by the
    // same CORS fetch, so it carries the header too.
    let r = f
        .gate
        .answer(&opaque(P, &format!("/_v/{V}/_kit/vendor/solid.js")), T0);
    assert_eq!(r.status, 303);
    assert_eq!(location(&r), format!("https://{P}{t}"));
    assert_shared(&r, "kit redirect");
}

#[test]
fn a_route_outside_the_versioned_paths_still_needs_a_session() {
    let f = fixture_v();
    for t in [
        "/app.js",
        "/_kit/press.js",
        "/_kit/vendor/solid.js",
        "/_actions",
        "/_session",
        "/_frame/p-1/v2.html",
        "/_hooks/12",
    ] {
        let r = f.gate.answer(&fetch(P, t, ""), T0);
        assert_eq!(r.status, 401, "{t}");
        assert_base(&r, t);
        let r = f.gate.answer(&opaque(P, t), T0);
        assert_eq!(r.status, 403, "opaque {t}");
        assert_base(&r, t);
    }
    // A press under a version's path is no read of a file.
    let r = f.gate.answer(&post(P, &format!("/_v/{V}/app.js"), ""), T0);
    assert_eq!(r.status, 401);
    assert_base(&r, "post");
}

#[test]
fn only_a_versioned_path_as_sent_is_public() {
    let kv = "fedcba9876543210";
    for t in [
        format!("/_v/{V}/app.js"),
        format!("/_v/{V}/"),
        format!("/_v/{V}"),
        format!("/_v/{V}/sub/index.html?x=/../.."),
        format!("/_v/{V}/a%20b.html"),
        format!("/_v/{V}/_kit/island.js"),
        format!("/_kit/_v/{kv}/vendor/solid.js"),
    ] {
        assert!(path::public(&t), "{t}");
    }
    for t in [
        "/app.js".to_string(),
        "/_kit/vendor/solid.js".to_string(),
        "/_v/../_actions".to_string(),
        format!("/_v/{V}/../app.js"),
        format!("/%5Fv/{V}/app.js"),
        format!("/_v%2F{V}/app.js"),
        format!("/_v/{V}/%2e%2e/app.js"),
        format!("/_v/{V}/%2E/app.js"),
        format!("//_v/{V}/app.js"),
        format!("/_v/{V}//app.js"),
        format!("/_v/{V}\\app.js"),
        format!("/_v/{V}/%5Fkit/island.js"),
        format!("/_v/{V}/_session"),
        format!("/_v/{}/app.js", V.to_uppercase()),
        format!("/_kit/%5Fv/{kv}/vendor/solid.js"),
        format!("/_kit/_v/{kv}"),
        format!("_v/{V}/app.js"),
    ] {
        assert!(!path::public(&t), "{t}");
    }
}

#[test]
fn a_path_that_only_normalises_to_a_versioned_one_is_not_exempt() {
    let f = fixture_v();
    let kv = kit_now(&f);
    let looks = [
        format!("/_v/{V}/../app.js"),
        format!("/_v/{V}/sub/../app.js"),
        format!("/_v/../_v/{V}/app.js"),
        "/_v/../_actions".to_string(),
        format!("/%5Fv/{V}/app.js"),
        format!("/%5fv/{V}/app.js"),
        format!("/_v%2F{V}/app.js"),
        format!("/_v/%2e%2e/_v/{V}/app.js"),
        format!("/_v/{V}/%2e/app.js"),
        format!("/_v/{V}/./app.js"),
        format!("//_v/{V}/app.js"),
        format!("/_v//{V}/app.js"),
        format!("/_v/{V}//app.js"),
        format!("/_v\\{V}/app.js"),
        format!("/_v/{V}\\app.js"),
        format!("/_v/{V}/%5Fkit/vendor/solid.js"),
        format!("/%5Fkit/_v/{kv}/vendor/solid.js"),
        format!("/_kit/%5Fv/{kv}/vendor/solid.js"),
        format!("/_kit//_v/{kv}/vendor/solid.js"),
        format!("/_kit/_v/{kv}/vendor/../vendor/solid.js"),
    ];
    for t in &looks {
        let r = f.gate.answer(&fetch(P, t, ""), T0);
        assert!(matches!(r.status, 401 | 404), "{t}: {}", r.status);
        assert_guarded(&r, t);
        let r = f.gate.answer(&opaque(P, t), T0);
        assert_eq!(r.status, 403, "opaque {t}");
        assert_guarded(&r, t);
    }
    // With a session each is what it was: the gate still reads it.
    let c = sign_in(&f, P, T0);
    let r = f
        .gate
        .answer(&fetch(P, &format!("/%5Fv/{V}/app.js"), &c), T0);
    assert_eq!(r.status, 200);
    assert_guarded(&r, "signed in");
}

/// The requests a browser makes for a 2.x view the dashboard frames
/// opaque, as headless Chromium made them (#4619): the frame's navigation,
/// same-site and with no cookie, then the page's module and the kit's Solid
/// its import map names, each a CORS fetch of origin `null`.
#[test]
fn an_opaque_frame_gets_its_view_s_page_its_module_and_the_kit_s_solid() {
    let f = fixture_v();
    std::fs::write(
        f.dir.join("plugins/floorplan/view/sub/index.html"),
        "<p>sub</p><script type=\"module\" src=\"./app.js\"></script>",
    )
    .unwrap();
    std::fs::write(
        f.dir.join("plugins/floorplan/view/sub/app.js"),
        "import 'solid-js';",
    )
    .unwrap();
    swap(&f);
    let frame = Request::new(
        "GET",
        &format!("/_v/{V}/sub/"),
        &[
            ("Host", P),
            ("Sec-Fetch-Mode", "navigate"),
            ("Sec-Fetch-Site", "same-site"),
            ("Sec-Fetch-Dest", "iframe"),
        ],
    );
    let mut page = f.gate.answer(&frame, T0);
    assert_eq!(page.status, 200);
    let policy = page.header("Content-Security-Policy").unwrap().to_string();
    assert!(
        policy.contains("frame-ancestors 'self' https://example.org;"),
        "{policy}"
    );
    assert!(policy.contains("connect-src 'none'"), "{policy}");
    assert!(policy.ends_with("; sandbox allow-scripts"), "{policy}");
    let solid = format!("/_kit/_v/{}/vendor/solid.js", kit_now(&f));
    let text = String::from_utf8(page.bytes()).unwrap();
    assert!(
        text.contains(&format!("\"solid-js\":\"{solid}\"")),
        "{text}"
    );
    for t in [format!("/_v/{V}/sub/app.js"), solid] {
        let r = f.gate.answer(&opaque(P, &t), T0);
        assert_eq!(r.status, 200, "{t}");
        assert_shared(&r, &t);
    }
}

// --- An unversioned view's own files need no session -------------------------

/// A view with no version is served at its plain paths, so its page's
/// relative files are fetched there from the opaque frame.
#[test]
fn a_file_of_an_unversioned_view_loads_at_its_plain_path_with_no_session_and_cors() {
    let f = fixture();
    let c = sign_in(&f, P, T0);
    for (what, req) in [
        ("opaque", opaque(P, "/app.js")),
        ("same origin", fetch(P, "/app.js", "")),
        ("signed in", fetch(P, "/app.js", &c)),
    ] {
        let mut r = f.gate.answer(&req, T0);
        assert_eq!(r.status, 200, "{what}");
        assert_eq!(r.bytes(), b"console.log(1)".to_vec(), "{what}");
        assert_eq!(
            r.header("Cache-Control"),
            Some("private, no-store"),
            "{what}"
        );
        assert_shared(&r, what);
    }
}

#[test]
fn a_page_a_path_not_covered_and_the_gate_s_own_paths_still_need_a_session() {
    let f = fixture();
    for t in [
        "/",
        "/sub/",
        "/sub",
        "/sub/index.html",
        "/nope.js",
        "/api",
        "/_session",
        "/_actions",
        "/_kit/press.js",
        "/_frame/p-1/v2.html",
        "/_hooks/12",
    ] {
        let r = f.gate.answer(&fetch(P, t, ""), T0);
        assert!(matches!(r.status, 401 | 404), "{t}: {}", r.status);
        assert_guarded(&r, t);
        let r = f.gate.answer(&opaque(P, t), T0);
        assert_eq!(r.status, 403, "opaque {t}");
        assert_guarded(&r, t);
    }
    // A view that covers only `/sub/`: a file outside it is not its own.
    let g = fixture_2(true);
    std::fs::write(g.dir.join("plugins/floorplan/view/sub/x.js"), "x()").unwrap();
    let r = g.gate.answer(&opaque(P, "/sub/x.js"), T0);
    assert_eq!(r.status, 200);
    assert_shared(&r, "covered");
    for t in ["/app.js", "/_kit/x.js"] {
        let r = g.gate.answer(&opaque(P, t), T0);
        assert_eq!(r.status, 403, "{t}");
        assert_guarded(&r, t);
    }
    // A view with a version keeps its plain paths behind the session.
    let v = fixture_v();
    let r = v.gate.answer(&opaque(P, "/app.js"), T0);
    assert_eq!(r.status, 403);
    assert_guarded(&r, "versioned");
}

#[test]
fn a_plain_path_that_is_a_view_s_file_only_once_normalised_is_not_public() {
    let f = fixture();
    for t in [
        "/./app.js",
        "//app.js",
        "/sub/../app.js",
        "/%61pp.js",
        "/app%2ejs",
        "/sub/%2e%2e/app.js",
        "/sub%2F../app.js",
        "/sub\\..\\app.js",
        "/x/%2e%2e/app.js",
    ] {
        let r = f.gate.answer(&opaque(P, t), T0);
        assert_eq!(r.status, 403, "{t}");
        assert_guarded(&r, t);
    }
}

/// A folder of the view that is a link to one outside it: a file through it
/// is no file of the view, and is answered as a missing one is, guarded.
#[test]
fn a_path_through_a_linked_folder_of_the_view_is_not_public() {
    let f = fixture();
    let outside = f.dir.join("plugins/floorplan/outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("x.js"), "secret()").unwrap();
    std::os::unix::fs::symlink(&outside, f.dir.join("plugins/floorplan/view/ld")).unwrap();
    let mut seen = Vec::new();
    for t in ["/ld/x.js", "/ld/missing.js"] {
        for req in [opaque(P, t), fetch(P, t, "")] {
            let r = f.gate.answer(&req, T0);
            assert_guarded(&r, t);
            seen.push(r.status);
        }
    }
    assert_eq!(seen[..2], seen[2..], "{seen:?}");
}

/// What is not served is not shared: a 404 under a version's path, and an
/// upgrade, carry no CORS header.
#[test]
fn a_public_path_that_serves_nothing_carries_no_cors_header() {
    let f = fixture_v();
    let mut up = opaque(P, &format!("/_v/{V}/app.js"));
    up.headers.push(("Upgrade".into(), "websocket".into()));
    for (what, req) in [
        ("missing", opaque(P, &format!("/_v/{V}/nope.js"))),
        ("gone", opaque(P, "/_v/fedcba9876543210/app.js")),
        ("upgrade", up),
    ] {
        let r = f.gate.answer(&req, T0);
        assert_eq!(r.status, 404, "{what}");
        assert!(r.header("Access-Control-Allow-Origin").is_none(), "{what}");
        assert_eq!(
            r.header("Cross-Origin-Resource-Policy"),
            Some("same-origin"),
            "{what}"
        );
    }
}
