//! The gate's rules, one case each, with GitHub, the catalog and the
//! runner stubbed. The sign-in's code exchange is cut: the tests that
//! signed a person in leave with it, and come back with the exchange.

use super::catalog::Facts;
use super::github::{AccountId, Permission};
use super::*;
use std::collections::HashMap;
use std::sync::Arc;
use tehas_core::testdir::TestDir;
use tehas_core::testing::processor_time;
use tehas_ports::{Account, AccountKind, Got, Login, Realm, Standing};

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
}

#[derive(Clone, Default)]
struct Stub(Arc<Mutex<Hub>>);

impl AccessSource for Stub {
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
        catalog,
        Box::new(runner.clone()),
    );
    let f = Fix { gate, dir };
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

fn location(r: &Response) -> String {
    r.header("Location").unwrap_or("").to_string()
}

fn q(url: &str, name: &str) -> String {
    path::query(url, name).unwrap_or_default()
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

/// `/_auth/start?for=<name>` answers the page that says no plugin of that
/// name is served here.
fn refused_at_start(f: &Fix, name: &str) {
    let mut r = f
        .gate
        .answer(&nav(S, &format!("/_auth/start?for={name}"), ""), T0);
    assert_eq!(r.status, 404, "{name}");
    assert_eq!(
        r.header("Content-Type"),
        Some("text/html; charset=utf-8"),
        "{name}"
    );
    let text = String::from_utf8(r.bytes()).unwrap();
    assert!(
        text.contains("No plugin of that name is served here"),
        "{name}: {text}"
    );
}

#[test]
fn a_sign_in_for_a_plugin_not_served_here_says_so() {
    // specs is pinned, but the catalog holds no view of it to serve: the
    // facts the host's catalog gives a plugin that is not ready or is
    // turned off.
    let mut books = HashMap::new();
    books.insert("floorplan".to_string(), facts(true));
    books.insert("specs".to_string(), Facts::default());
    let f = fixture_of(Level::Write, DOMAIN, false, TestDir::new("gate-s"), |_| {
        Box::new(Books(books))
    });
    for name in ["specs", "other", ""] {
        refused_at_start(&f, name);
    }
    let r = f.gate.answer(&nav(S, "/_auth/start?for=floorplan", ""), T0);
    assert_eq!(r.status, 303);

    // The host's catalog: both pinned, neither ready, as no state.json
    // says so.
    let pin = |name: &str| tehas_core::plugin::Pin {
        name: name.to_string(),
        url: format!("https://github.com/o/{name}"),
        commit: "a".repeat(40),
    };
    let f = fixture_of(
        Level::Write,
        DOMAIN,
        false,
        TestDir::new("gate-s"),
        |home| {
            Box::new(catalog::Installed::new(
                home.to_path_buf(),
                vec![pin("floorplan"), pin("specs")],
                HashMap::new(),
            ))
        },
    );
    for name in ["floorplan", "specs"] {
        refused_at_start(&f, name);
    }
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
        let at = tehas_core::plugin::page::import_map_at(doc.as_bytes());
        let got = csp::placed(doc.as_bytes(), at, KIT_MAP);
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
            let start = processor_time();
            let deep = of(deep.as_bytes(), "https://tehas.test");
            let fine = of(fine.as_bytes(), "https://tehas.test");
            let wide = of(wide.as_bytes(), "https://tehas.test");
            (deep, fine, wide, processor_time() - start)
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
    assert!(took.as_secs() < 20, "{took:?} of processor time");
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
fn the_kit_s_version_is_the_start_of_its_manifest_s_sha256() {
    let v = kit_version(b"kit 1\n");
    assert!(path::is_version(&v), "{v}");
    assert_eq!(v, tehas_core::sum::sha256_hex(b"kit 1\n")[..16]);
}

// --- Versions of the view's contents ---------------------------------------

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
