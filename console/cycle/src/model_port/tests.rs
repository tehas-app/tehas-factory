use super::*;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use tehas_core::testdir::TestDir;

/// Made up, with what curl's config, JSON and a header could trip over.
const KEY: &str = r#"made-up"key\with/9f8E7d6C5b4A"#;
const NAME: &str = "TEHAS_MODEL_KEY_MAIN";
const LONG: Duration = Duration::from_secs(60);

/// A stand-in for the endpoint on this host: it reads each request whole, keeps
/// its bytes and lets `script` answer the connection.
struct Stand {
    at: SocketAddr,
    seen: Arc<Mutex<Vec<String>>>,
}

impl Stand {
    fn new(script: impl Fn(&mut TcpStream) + Send + Sync + 'static) -> Stand {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let (keep, script) = (seen.clone(), Arc::new(script));
        thread::spawn(move || {
            for stream in listener.incoming() {
                let (mut stream, keep, script) = (stream.unwrap(), keep.clone(), script.clone());
                thread::spawn(move || {
                    keep.lock().unwrap().push(request_of(&mut stream));
                    script(&mut stream);
                });
            }
        });
        Stand { at, seen }
    }

    /// One that gives `answer` and closes.
    fn says(answer: impl Into<Vec<u8>>) -> Stand {
        let answer = answer.into();
        Stand::new(move |c| {
            let _ = c.write_all(&answer);
        })
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }

    fn endpoint(&self, api: Api, base: &str) -> Endpoint {
        Endpoint {
            url: format!("http://{}{base}", self.at),
            https: false,
            host: self.at.ip().to_string(),
            port: self.at.port(),
            api,
            model: "m".into(),
            key: Some(NAME.into()),
        }
    }

    /// The path a client names for it.
    fn path(&self) -> String {
        format!("/{}/v1/chat/completions", self.at)
    }

    fn port(&self, dir: &Path, limits: Limits) -> Port {
        let to = self.endpoint(Api::Completions, "/v1");
        Port::start_within(dir, &to, Some(KEY), "", LONG, limits, &path()).unwrap()
    }
}

fn path() -> std::ffi::OsString {
    std::env::var_os("PATH").unwrap()
}

fn request_of(stream: &mut TcpStream) -> String {
    let (mut all, mut piece) = (Vec::new(), [0; 4096]);
    loop {
        let n = stream.read(&mut piece).unwrap_or(0);
        all.extend_from_slice(&piece[..n]);
        let text = String::from_utf8_lossy(&all).into_owned();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let length = head
                .lines()
                .find_map(|l| l.strip_prefix("Content-Length: "));
            if n == 0 || body.len() >= length.map_or(0, |l| l.parse().unwrap()) {
                return text;
            }
        }
        if n == 0 {
            return text;
        }
    }
}

const BODY: &str = r#"{"model":"m","messages":[]}"#;

fn post(path: &str, more: &str, body: &str) -> String {
    let n = body.len();
    format!("POST {path} HTTP/1.1\r\nhost: h\r\n{more}content-length: {n}\r\n\r\n{body}")
}

fn socket(dir: &Path) -> PathBuf {
    Port::folder(dir).join(MODEL_SOCKET)
}

fn connect(dir: &Path) -> UnixStream {
    let c = UnixStream::connect(socket(dir)).unwrap();
    c.set_read_timeout(Some(LONG)).unwrap();
    c
}

/// All a connection gets for `bytes`.
fn told(dir: &Path, bytes: &str) -> String {
    let mut c = connect(dir);
    let _ = c.write_all(bytes.as_bytes());
    rest(&mut c)
}

fn rest(c: &mut UnixStream) -> String {
    let (mut all, mut piece) = (Vec::new(), [0; 4096]);
    while let Ok(n @ 1..) = c.read(&mut piece) {
        all.extend_from_slice(&piece[..n]);
    }
    String::from_utf8_lossy(&all).into_owned()
}

/// Until `done`, for as long as a slow machine may take.
fn until(what: &str, done: impl Fn() -> bool) {
    let began = Instant::now();
    while !done() {
        assert!(began.elapsed() < Duration::from_secs(30), "never: {what}");
        thread::sleep(Duration::from_millis(5));
    }
}

const STREAM: &str = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\n";

fn plain(body: &str) -> String {
    format!("{STREAM}Content-Length: {}\r\n\r\n{body}", body.len())
}

const DONE: &str = "\r\n0\r\n\r\n";

#[test]
fn a_request_is_written_anew_for_each_api() {
    for (api, base, path, own, key) in [
        (
            Api::Completions,
            "/v1",
            "/chat/completions",
            "",
            "Authorization: Bearer ",
        ),
        (
            Api::Responses,
            "/v1",
            "/responses",
            "",
            "Authorization: Bearer ",
        ),
        (
            Api::Anthropic,
            "",
            "/v1/messages?beta=true",
            "anthropic-version: 2023-06-01\r\nanthropic-beta: a-1,b_2\r\n",
            "x-api-key: ",
        ),
        (
            Api::Google,
            "/v1beta",
            "/models/m:streamGenerateContent?alt=sse",
            "",
            "x-goog-api-key: ",
        ),
    ] {
        let d = TestDir::short();
        let stand = Stand::says(plain("data: hello\n\n"));
        let to = stand.endpoint(api, base);
        let port = Port::start(&d, &to, Some(KEY), "", LONG).unwrap();
        let more = format!(
            "{own}Authorization: Bearer unused\r\nx-api-key: unused\r\nx-goog-api-key: unused\r\n\
             cookie: a=b\r\nx-other: c\r\nanthropic-other: d\r\n"
        );
        let body = r#"{ "model": "m", "tools": [ ] }"#;
        let got = told(
            &d,
            &post(&format!("/{}{base}{path}", stand.at), &more, body),
        );
        assert_eq!(
            got,
            "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ntransfer-encoding: chunked\r\n\
             connection: close\r\n\r\nd\r\ndata: hello\n\n\r\n0\r\n\r\n",
            "{api:?}"
        );
        let agent = stand.seen()[0]
            .lines()
            .find(|l| l.starts_with("User-Agent: curl/"))
            .unwrap()
            .to_string();
        assert_eq!(
            stand.seen(),
            [format!(
                "POST {base}{path} HTTP/1.1\r\nHost: {}\r\n{agent}\r\nAccept: */*\r\n\
                 Content-Type: application/json\r\n{key}{KEY}\r\n{own}\
                 Content-Length: 24\r\n\r\n{{\"model\":\"m\",\"tools\":[]}}",
                stand.at
            )],
            "{api:?}"
        );
        assert!(!port.end().leaked);
    }
}

#[test]
fn no_value_starts_another_option_of_curl() {
    assert_eq!(line("a", r#"q"b\"#).unwrap(), "a = \"q\\\"b\\\\\"\n");
    let stand = Stand::says(plain(""));
    let to = stand.endpoint(Api::Completions, "/v1");
    // A key with a quote and a backslash is the one of every other test here.
    for odd in [
        "a\"\nurl = \"http://other",
        "a\rb",
        "a\0b",
        "a\u{85}b",
        "a\tb",
    ] {
        assert_eq!(line("a", odd), None, "{odd:?}");
        let d = TestDir::short();
        let no = Port::start(&d, &to, Some(odd), "", LONG).err().unwrap();
        assert!(no.starts_with(NAME) && no.len() < 90, "{no}");
        let address = Endpoint {
            url: format!("{}{odd}", to.url),
            ..to.clone()
        };
        let no = Port::start(&d, &address, Some(KEY), "", LONG)
            .err()
            .unwrap();
        assert!(no.starts_with("baseUrl") && !no.contains("other"), "{no}");
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
    }
}

#[test]
fn what_cannot_be_served_is_named_before_a_start() {
    let stand = Stand::says("");
    let to = |api| stand.endpoint(api, "/v1");
    let d = TestDir::short();
    let no = |to: &Endpoint, key: Option<&str>, aliases: &str| {
        let no = Port::start(&d, to, key, aliases, LONG).err().unwrap();
        assert!(key.is_none_or(|k| k.is_empty() || !no.contains(k)), "{no}");
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0, "{no}");
        no
    };
    assert!(no(&to(Api::Completions), None, "").contains(NAME));
    assert!(no(&to(Api::Completions), Some(""), "").contains(NAME));
    let token = "sk-ant-oat01-made-up";
    assert!(no(&to(Api::Anthropic), Some(token), "").contains(NAME));
    for (key, api) in [
        (format!("{KEY} "), Api::Completions),
        (format!(" {KEY}"), Api::Google),
        (format!("{KEY}\u{a0}"), Api::Anthropic),
    ] {
        let said = no(&to(api), Some(&key), "");
        assert!(said.contains(NAME) && said.contains("blank"), "{said}");
    }
    for path in ["", "/nonexistent", "."] {
        let to = to(Api::Completions);
        let made = Port::start_within(&d, &to, Some(KEY), "", LONG, LIMITS, OsStr::new(path));
        assert!(made.err().unwrap().contains("no curl"));
        assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
    }
    let host = Endpoint {
        host: "M.example".into(),
        ..to(Api::Completions)
    };
    for aliases in ["m.example:host-gateway", "m.example"] {
        let said = no(&host, Some(KEY), aliases);
        assert!(said.contains("PI_ENSEMBLE_HOST_ALIASES"), "{said}");
    }
}

#[test]
fn a_name_that_only_the_containers_know_is_asked_at_its_address() {
    let d = TestDir::short();
    let stand = Stand::says(plain("x"));
    let host = "model.invalid";
    let to = Endpoint {
        url: format!("http://{host}:{}/v1", stand.at.port()),
        host: host.into(),
        ..stand.endpoint(Api::Completions, "/v1")
    };
    let aliases = "other:192.0.2.1,Model.invalid=127.0.0.1";
    let _port = Port::start(&d, &to, Some(KEY), aliases, LONG).unwrap();
    let path = format!("/{host}:{}/v1/chat/completions", stand.at.port());
    assert!(told(&d, &post(&path, "", BODY)).ends_with(DONE));
    assert!(stand.seen()[0].contains(&format!("Host: {host}:")));
    let six = aliased("a:::1,b=[::2]", "a").unwrap();
    assert_eq!(six.as_deref(), Some("[::1]"));
}

#[test]
fn a_request_that_is_not_the_run_s_is_not_sent() {
    let d = TestDir::short();
    let stand = Stand::says(plain("x"));
    let port = stand.port(&d, LIMITS);
    let path = stand.path();
    let good = post(&path, "", BODY);
    let with = |a: &str, b: &str| {
        assert!(good.contains(a), "{a}");
        good.replacen(a, b, 1)
    };
    let header = |h: &str| post(&path, h, BODY);
    let body = |b: &str| post(&path, "", b);
    for (status, bytes) in [
        (DENIED, with("POST", "GET")),
        (DENIED, with("POST", "post")),
        (DENIED, with(&format!("POST {path}"), "CONNECT other:443")),
        (DENIED, with(&path, &format!("http:/{path}"))),
        (DENIED, with(&path, "http://192.0.2.1/v1/chat/completions")),
        (DENIED, with(&path, &format!("{path}?a=b"))),
        (DENIED, with(&path, &format!("{path}/../models"))),
        (DENIED, with(&path, "/v1/chat/completions")),
        (WRONG, with("HTTP/1.1", "HTTP/1.0")),
        (WRONG, with("HTTP/1.1", "HTTP/1.1 x")),
        (WRONG, header("Transfer-Encoding: chunked\r\n")),
        (WRONG, header("transfer-encoding: identity\r\n")),
        (WRONG, header("Content-Length: 27\r\n")),
        (WRONG, header("x-a: 1\r\nX-A: 1\r\n")),
        (WRONG, header("x-a: 1\r\n folded: 2\r\n")),
        (WRONG, header("x-a: 1\nx-b: 2\r\n")),
        (WRONG, header("x-a: 1\rx-b: 2\r\n")),
        (WRONG, header("x-a : 1\r\n")),
        (WRONG, header("no header\r\n")),
        (WRONG, header(": 1\r\n")),
        (WRONG, header("x-a: \0\r\n")),
        (WRONG, with("content-length: 27\r\n", "")),
        (WRONG, with("length: 27", "length: +27")),
        (WRONG, with("length: 27", "length: 27, 27")),
        (WRONG, with("length: 27", "length: 0x1b")),
        (WRONG, with("length: 27", "length:")),
        (WRONG, format!("{good}{good}")),
        (WRONG, format!("{good} ")),
        (WRONG, body("")),
        (WRONG, body("[]")),
        (WRONG, body(r#"{"model":"m"} x"#)),
        (WRONG, body(r#"{"model":"m","model":"other"}"#)),
        (WRONG, body(r#"{"model":"m","mod\u0065l":"other"}"#)),
        (WRONG, body("{\"model\":\"m\",\"a\":\"\0\"}")),
        (DENIED, body(r#"{"model":"other"}"#)),
        (DENIED, body(r#"{"messages":[]}"#)),
        (DENIED, body(r#"{"model":["m"]}"#)),
    ] {
        let got = told(&d, &bytes);
        assert!(
            got.starts_with(&format!("HTTP/1.1 {status}\r\n")),
            "{bytes}: {got}"
        );
        // The client's words are in no answer.
        assert!(!got.contains("other") && !got.contains("x-a"), "{got}");
    }
    assert_eq!(stand.seen(), Vec::<String>::new());
    assert!(told(&d, &good).ends_with(DONE));
    let said = port.end().said;
    assert!(
        said.starts_with("the model was asked 1 times, 1 answered 200"),
        "{said}"
    );
}

#[test]
fn a_header_of_anthropic_s_passes_in_plain_words_alone() {
    let to = Endpoint {
        api: Api::Anthropic,
        url: "http://h".into(),
        https: false,
        host: "h".into(),
        port: 80,
        model: "m".into(),
        key: None,
    };
    let to = Upstream::new(&to, None, "").unwrap();
    let head = |v: &str| {
        let text =
            format!("POST /h/v1/messages HTTP/1.1\r\ncontent-length: 1\r\nanthropic-beta: {v}");
        asked(text.as_bytes(), &to)
    };
    assert_eq!(
        head("a-1, b").unwrap().pass,
        [("anthropic-beta", "a-1, b".to_string())]
    );
    assert!(head(&"a".repeat(512)).is_ok() && head(&"a".repeat(513)).is_err());
    for odd in ["a\"b", "a\\b", "a:b", "ä", "@/etc/hostname"] {
        assert!(head(odd).is_err(), "{odd}");
    }
    // A run whose endpoint needs no key sends none.
    assert!(!to.lines.contains("api-key") && to.forms.is_empty());
}

#[test]
fn an_answer_s_interim_heads_and_trailers_are_not_in_it() {
    let chunked =
        format!("{STREAM}Transfer-Encoding: chunked\r\n\r\n2\r\nab\r\n0\r\nx-trailer: t\r\n\r\n");
    for before in [
        "",
        "HTTP/1.1 100 Continue\r\n\r\n",
        "HTTP/1.1 103 Early Hints\r\nlink: a\r\ncontent-type: text/html\r\n\r\nHTTP/1.1 103 Early Hints\r\n\r\n",
    ] {
        let d = TestDir::short();
        let stand = Stand::says(format!("{before}{chunked}"));
        let _port = stand.port(&d, LIMITS);
        let got = told(&d, &post(&stand.path(), "expect: 100-continue\r\n", BODY));
        assert!(got.starts_with("HTTP/1.1 200 OK\r\n"), "{got}");
        assert!(got.ends_with("\r\n\r\n2\r\nab\r\n0\r\n\r\n"), "{got}");
        assert!(!stand.seen()[0].contains("Expect"));
    }
}

#[test]
fn an_endpoint_that_does_not_answer_as_one_is_a_failure_of_the_host() {
    let huge = format!(
        "HTTP/1.1 200 OK\r\n{}\r\n",
        "x-words: made-up\r\n".repeat(5000)
    );
    for answer in [
        "".to_string(),
        "words\r\n".into(),
        "HTTP/1.1 100 Continue\r\n\r\n".into(),
        huge,
        "HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nwords".into(),
        "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 5\r\n\r\nwords".into(),
        format!("{STREAM}Content-Encoding: gzip\r\nContent-Length: 5\r\n\r\nwords"),
        "HTTP/1.1 204 words\r\n\r\n".into(),
    ] {
        let d = TestDir::short();
        let stand = Stand::says(answer.clone());
        let _port = stand.port(&d, LIMITS);
        let got = told(&d, &post(&stand.path(), "", BODY));
        assert!(got.starts_with(&format!("HTTP/1.1 {FAILED}\r\n")), "{got}");
        assert!(!got.contains("words"), "{got}");
        assert_eq!(stand.seen().len(), 1);
    }
}

#[test]
fn an_answer_that_is_cut_off_is_seen_as_cut_off() {
    for behind in [
        "Content-Length: 9\r\n\r\nab",
        "Transfer-Encoding: chunked\r\n\r\n2\r\nab\r\n",
    ] {
        let d = TestDir::short();
        let stand = Stand::says(format!("{STREAM}{behind}"));
        let _port = stand.port(&d, LIMITS);
        let got = told(&d, &post(&stand.path(), "", BODY));
        assert!(got.ends_with("2\r\nab\r\n"), "{got}");
    }
}

#[test]
fn of_an_error_the_client_is_told_the_number() {
    let other = Stand::says(plain("other"));
    for (status, more, retry) in [
        ("401 words", format!("X-Key: {KEY}\r\n"), ""),
        (
            "429 words",
            "Retry-After: 12\r\n".into(),
            "retry-after: 12\r\n",
        ),
        ("503 words", "Retry-After: words\r\n".into(), ""),
        (
            "307 words",
            format!("Location: http://{}/v1\r\n", other.at),
            "",
        ),
    ] {
        let d = TestDir::short();
        let text = format!("no such key: {KEY} in words");
        let stand = Stand::says(format!(
            "HTTP/1.1 {status}\r\n{more}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{text}",
            text.len()
        ));
        let port = stand.port(&d, LIMITS);
        let got = told(&d, &post(&stand.path(), "", BODY));
        let status = &status[..3];
        assert!(
            got.starts_with(&format!("HTTP/1.1 {status} Refused\r\n")),
            "{got}"
        );
        assert!(
            got.contains(retry) && got.contains("retry-after") != retry.is_empty(),
            "{got}"
        );
        for word in ["words", "made-up", "ocation"] {
            assert!(!got.contains(word), "{got}");
        }
        // None of it reached the agent, so the run goes on.
        assert!(!port.end().leaked);
    }
    assert!(other.seen().is_empty());
}

#[test]
fn a_key_is_found_wherever_the_pieces_of_an_answer_end() {
    let forms = spelled(KEY);
    let json = r#"made-up\"key\\with/9f8E7d6C5b4A"#;
    let slash = r#"made-up\"key\\with\/9f8E7d6C5b4A"#;
    for form in [KEY, json, slash] {
        let text = format!("data: {form} end").into_bytes();
        for cut in 0..=text.len() {
            let mut search = Search {
                forms: &forms,
                held: vec![],
            };
            let passed = search.push(&text[..cut]);
            let went = String::from_utf8(passed.clone().unwrap_or_default()).unwrap();
            assert!(!went.contains("made-up"), "{cut}: {went}");
            assert!(
                passed.is_none() || search.push(&text[cut..]).is_none(),
                "{cut}"
            );
        }
        // One byte at a time.
        let mut search = Search {
            forms: &forms,
            held: vec![],
        };
        assert!(text.iter().any(|b| search.push(&[*b]).is_none()));
    }
    // The start of a key that does not go on is passed, late.
    let mut search = Search {
        forms: &forms,
        held: vec![],
    };
    assert_eq!(search.push(b"a made-").unwrap(), b"a ");
    assert_eq!(search.push(b"made-").unwrap(), b"made-");
    assert_eq!(search.push(b"x").unwrap(), b"made-x");
}

#[test]
fn an_answer_with_the_key_is_cut_and_the_run_is_lost() {
    let d = TestDir::short();
    let stand = Stand::new(|c| {
        let text = format!("data: {KEY}\n\n");
        let head = format!("{STREAM}Content-Length: {}\r\n\r\n", text.len());
        let (a, b) = text.split_at(20);
        let _ = c.write_all(format!("{head}{a}").as_bytes());
        thread::sleep(Duration::from_millis(300));
        let _ = c.write_all(b.as_bytes());
    });
    let port = stand.port(&d, LIMITS);
    let ask = post(&stand.path(), "", BODY);
    let got = told(&d, &ask);
    assert!(got.starts_with("HTTP/1.1 200 OK"), "{got}");
    assert!(!got.contains("made-up") && !got.ends_with(DONE), "{got}");
    // Nor is another request sent for this run.
    assert!(told(&d, &ask).starts_with(&format!("HTTP/1.1 {DENIED}")));
    assert_eq!(stand.seen().len(), 1);
    let ended = port.end();
    assert!(
        ended.leaked && !ended.said.contains("made-up"),
        "{}",
        ended.said
    );
}

fn starts(got: &str, status: &str) -> bool {
    got.starts_with(&format!("HTTP/1.1 {status}\r\n"))
}

#[test]
fn a_head_and_a_body_may_be_as_long_as_their_bounds() {
    let stand = Stand::says(plain("x"));
    let ask = post(&stand.path(), "", BODY);
    let head = ask.find("\r\n\r\n").unwrap();
    for (less, good) in [(0, true), (1, false)] {
        let d = TestDir::short();
        let limits = Limits {
            head: head - less,
            ..LIMITS
        };
        let _port = stand.port(&d, limits);
        let got = told(&d, &ask);
        assert_eq!(got.ends_with(DONE), good, "{got}");
        assert_eq!(starts(&got, WRONG), !good, "{got}");
        let d = TestDir::short();
        let limits = Limits {
            body: BODY.len() - less,
            ..LIMITS
        };
        let _port = stand.port(&d, limits);
        let got = told(&d, &ask);
        assert_eq!(got.ends_with(DONE), good, "{got}");
        assert_eq!(starts(&got, DENIED), !good, "{got}");
    }
    // The length a client says counts, though a blank is not written anew.
    let d = TestDir::short();
    let limits = Limits {
        body: BODY.len(),
        ..LIMITS
    };
    let port = stand.port(&d, limits);
    let got = told(&d, &post(&stand.path(), "", &format!("{BODY} ")));
    assert!(starts(&got, DENIED) && port.end().spent, "{got}");
    // Nor is a body longer than its bound when it is written anew: this
    // character comes in one byte and goes out in six.
    let grows = r#"{"model":"m","input":"D"}"#;
    let to = Endpoint {
        api: Api::Responses,
        ..stand.endpoint(Api::Responses, "/v1")
    };
    let ask = post(
        &format!("/{}/v1/responses", stand.at),
        "",
        &grows.replace('D', "\u{7f}"),
    );
    for (less, good) in [(0, true), (1, false)] {
        let d = TestDir::short();
        let limits = Limits {
            body: grows.len() + 5 - less,
            ..LIMITS
        };
        let port = Port::start_within(&d, &to, Some(KEY), "", LONG, limits, &path()).unwrap();
        let got = told(&d, &ask);
        assert_eq!(got.ends_with(DONE), good, "{got}");
        assert_eq!(starts(&got, DENIED), !good, "{got}");
        assert_eq!(port.end().spent, !good);
        let sent = stand.seen().pop().unwrap();
        assert!(
            !good || sent.ends_with(&grows.replace('D', "\\u007f")),
            "{sent}"
        );
    }
    // The object, its model, the list and what is in it.
    let ask = post(&stand.path(), "", r#"{"model":"m","messages":[0,0]}"#);
    for (values, good) in [(5, true), (4, false)] {
        let d = TestDir::short();
        let _port = stand.port(&d, Limits { values, ..LIMITS });
        let got = told(&d, &ask);
        assert_eq!(got.ends_with(DONE), good, "{got}");
        assert_eq!(starts(&got, WRONG), !good, "{got}");
    }
    // A head without an end is not read for ever.
    let d = TestDir::short();
    let _port = stand.port(&d, LIMITS);
    let got = told(&d, &"a".repeat(LIMITS.head + 8192));
    assert!(starts(&got, WRONG), "{got}");
}

#[test]
fn an_answer_and_a_run_may_have_as_many_bytes_as_their_bounds() {
    let stand = Stand::says(plain("0123456789"));
    let ask = post(&stand.path(), "", BODY);
    for (less, good) in [(0, true), (1, false)] {
        let d = TestDir::short();
        let limits = Limits {
            answer: 10 - less,
            ..LIMITS
        };
        let _port = stand.port(&d, limits);
        let got = told(&d, &ask);
        assert!(got.starts_with("HTTP/1.1 200 OK"), "{got}");
        assert_eq!(got.ends_with(DONE), good, "{got}");
        // Two requests with their answers.
        let d = TestDir::short();
        let limits = Limits {
            all: 2 * (BODY.len() as u64 + 10) - less,
            ..LIMITS
        };
        let port = stand.port(&d, limits);
        assert!(told(&d, &ask).ends_with(DONE));
        assert_eq!(told(&d, &ask).ends_with(DONE), good);
        assert!(starts(&told(&d, &ask), DENIED));
        assert!(port.end().said.contains("ended for more bytes"));
    }
}

#[test]
fn a_run_may_ask_as_often_as_its_bound() {
    let d = TestDir::short();
    let stand = Stand::says(plain("x"));
    let limits = Limits {
        requests: 3,
        ..LIMITS
    };
    let _port = stand.port(&d, limits);
    let ask = post(&stand.path(), "", BODY);
    for _ in 0..3 {
        assert!(told(&d, &ask).ends_with(DONE));
    }
    assert!(starts(&told(&d, &ask), DENIED));
    assert_eq!(stand.seen().len(), 3);
}

#[test]
fn the_bounds_are_those_the_manual_says() {
    let page = include_str!("../../../../host/docs/host.md");
    let words = page.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains(&format!("at most {} requests", LIMITS.requests)));
    assert!(words.contains("its key can be read on the network"));
    assert_eq!((LIMITS.connections, LIMITS.at_once), (4, 2));
    assert_eq!((LIMITS.head, LIMITS.body), (16 * 1024, 8 * 1024 * 1024));
    assert_eq!(LIMITS.values, 100_000);
    assert_eq!((LIMITS.answer, LIMITS.all), (16 << 20, 512 << 20));
}

#[test]
fn a_body_holds_the_fields_of_its_api_and_no_tool_of_the_supplier_s() {
    let stand = Stand::says("");
    let of = |api, more: &str| {
        let to = Upstream::new(&stand.endpoint(api, ""), Some(KEY), "").unwrap();
        let text = format!(r#"{{"model":"m",{more}}}"#);
        body(text.as_bytes(), &to, LIMITS.values).map_err(|no| match no {
            No::Say(DENIED, why) => why,
            no => panic!("{no:?}"),
        })
    };
    use Api::*;
    for api in [Completions, Responses, Anthropic, Google] {
        for name in fields(api).iter().filter(|n| **n != "tools") {
            assert!(of(api, &format!(r#""{name}":1"#)).is_ok(), "{name}");
        }
        let sampled = of(api, r#""repetition_penalty":1"#).is_ok();
        assert_eq!(sampled, matches!(api, Completions | Responses));
        for name in [
            "models",
            "fallbacks",
            "fallback_model",
            "route",
            "provider",
            "providerOptions",
            "plugins",
            "web_search_options",
            "mcp_servers",
            "container",
            "background",
            "previous_response_id",
            "conversation",
            "prompt",
            "service_tier",
            "serviceTier",
            "cachedContent",
            "Messages",
            "model ",
        ] {
            let no = of(api, &format!(r#""{name}":["other"]"#)).unwrap_err();
            assert_eq!(no, "a field that no run sends", "{name}");
        }
    }
    let function = r#"{"type":"function","name":"read"}"#;
    let plain = r#"{"name":"read","input_schema":{}}"#;
    let google = r#"{"functionDeclarations":[]}"#;
    for (api, own) in [
        (Completions, function),
        (Responses, function),
        (Anthropic, plain),
        (Google, google),
    ] {
        assert!(of(api, &format!(r#""tools":[{own},{own}]"#)).is_ok());
        for other in [
            r#"{"type":"web_search_20250305","name":"web_search"}"#,
            r#"{"type":"mcp","server_url":"https://h"}"#,
            r#"{"type":"code_interpreter"}"#,
            r#"{"googleSearch":{},"type":"x"}"#,
            r#"{"functionDeclarations":[],"urlContext":{},"type":"x"}"#,
            r#""web_search""#,
        ] {
            let no = of(api, &format!(r#""tools":[{own},{other}]"#)).unwrap_err();
            assert_eq!(no, "a tool that the supplier runs", "{api:?} {other}");
        }
        assert!(of(api, r#""tools":{"a":1}"#).is_err());
    }
}

#[test]
fn a_body_of_many_values_does_not_outlive_the_run() {
    let d = TestDir::short();
    let stand = Stand::says(plain("x"));
    let port = stand.port(&d, LIMITS);
    // As many fields as fit, and as many as may be.
    let wide = |most: usize| {
        let mut body = String::from(r#"{"model":"m","messages":{"a":0"#);
        for n in 0..most {
            if body.len() + 20 > LIMITS.body {
                break;
            }
            body += &format!(r#","{n:06x}":0"#);
        }
        body + "}}"
    };
    let many = post(&stand.path(), "", &wide(usize::MAX));
    let most = post(&stand.path(), "", &wide(LIMITS.values - 4));
    assert!(starts(&told(&d, &many), WRONG));
    assert!(told(&d, &most).ends_with(DONE));
    let mut held: Vec<_> = (0..4).map(|_| connect(&d)).collect();
    for (n, c) in held.iter_mut().enumerate() {
        let ask = if n % 2 == 0 { &many } else { &most };
        c.write_all(ask.as_bytes()).unwrap();
    }
    let shared = Arc::downgrade(&port.shared);
    port.end();
    // Every thread was joined: none holds what they share.
    assert_eq!(shared.strong_count(), 0);
}

#[test]
fn a_body_is_read_alone_and_nothing_is_asked_after_the_stop() {
    let d = TestDir::short();
    let stand = Stand::says(plain("x"));
    let port = stand.port(&d, LIMITS);
    let ask = post(&stand.path(), "", BODY);
    for stop in [false, true] {
        let before = stand.seen().len();
        let one = port.shared.reading.lock().unwrap();
        let mut c = connect(&d);
        c.write_all(ask.as_bytes()).unwrap();
        thread::sleep(Duration::from_millis(500));
        assert_eq!(stand.seen().len(), before);
        port.shared.stop.store(stop, Ordering::SeqCst);
        drop(one);
        assert_eq!(rest(&mut c).ends_with(DONE), !stop);
        assert_eq!(stand.seen().len(), before + usize::from(!stop));
    }
}

/// An endpoint that answers once `go` is set.
fn waiting(go: &Arc<AtomicBool>) -> Stand {
    let go = go.clone();
    Stand::new(move |c| {
        while !go.load(Ordering::SeqCst) {
            thread::sleep(Duration::from_millis(5));
        }
        let _ = c.write_all(plain("x").as_bytes());
    })
}

#[test]
fn only_so_many_requests_are_asked_at_once() {
    let d = TestDir::short();
    let go = Arc::new(AtomicBool::new(false));
    let stand = waiting(&go);
    let _port = stand.port(&d, LIMITS);
    let ask = post(&stand.path(), "", BODY);
    let mut two = [connect(&d), connect(&d)];
    for (n, c) in two.iter_mut().enumerate() {
        c.write_all(ask.as_bytes()).unwrap();
        until("a request is there", || stand.seen().len() == n + 1);
    }
    assert!(starts(&told(&d, &ask), BUSY));
    go.store(true, Ordering::SeqCst);
    for c in &mut two {
        assert!(rest(c).ends_with(DONE));
    }
    until("a place is free", || told(&d, &ask).ends_with(DONE));
}

#[test]
fn only_so_many_connections_are_held_and_a_slow_one_not_past_its_time() {
    let d = TestDir::short();
    let stand = Stand::says(plain("x"));
    let limits = Limits {
        head_wait: Duration::from_secs(2),
        body_wait: Duration::from_secs(2),
        ..LIMITS
    };
    let port = stand.port(&d, limits);
    let ask = post(&stand.path(), "", BODY);
    let began = Instant::now();
    let mut held: Vec<_> = (0..4).map(|_| connect(&d)).collect();
    // One sends its head byte by byte, one its body, and two nothing.
    let body = ask.len() - BODY.len();
    held[1].write_all(&ask.as_bytes()[..body]).unwrap();
    until("four are held", || {
        port.shared.connections.load(Ordering::SeqCst) == 4
    });
    assert!(starts(&told(&d, &ask), BUSY));
    let slow: Vec<_> = held
        .into_iter()
        .enumerate()
        .map(|(n, mut c)| {
            let bytes = ask.as_bytes()[if n == 1 { body } else { 0 }..].to_vec();
            thread::spawn(move || {
                let mut out = c.try_clone().unwrap();
                let sends = thread::spawn(move || {
                    for b in bytes.iter().take(if n < 2 { 25 } else { 0 }) {
                        if out.write_all(&[*b]).is_err() {
                            return;
                        }
                        thread::sleep(Duration::from_millis(200));
                    }
                });
                let got = rest(&mut c);
                let took = began.elapsed();
                sends.join().unwrap();
                (got, took)
            })
        })
        .collect();
    for one in slow {
        let (got, took) = one.join().unwrap();
        assert!(starts(&got, SLOW), "{got}");
        assert!(took < Duration::from_secs(4), "{took:?}");
    }
    until("the places are free", || told(&d, &ask).ends_with(DONE));
}

#[test]
fn a_client_that_takes_nothing_or_leaves_gives_its_place_back() {
    let d = TestDir::short();
    // Without an end, and more than the buffers on the way hold.
    let stand = Stand::new(|c| {
        let _ = c.write_all(format!("{STREAM}\r\n").as_bytes());
        while c.write_all(&[b'x'; 65536]).is_ok() {}
    });
    let limits = Limits {
        piece_wait: Duration::from_secs(1),
        answer: u64::MAX,
        all: u64::MAX,
        ..LIMITS
    };
    let port = stand.port(&d, limits);
    let ask = post(&stand.path(), "", BODY);
    let mut c = connect(&d);
    c.write_all(ask.as_bytes()).unwrap();
    until("it is asked", || stand.seen().len() == 1);
    until("its place is free", || {
        port.shared.connections.load(Ordering::SeqCst) == 0
    });
    assert!(port
        .end()
        .said
        .contains("ended for a client that was too slow"));
    // One that leaves while the endpoint says nothing.
    let d = TestDir::short();
    let stand = waiting(&Arc::new(AtomicBool::new(false)));
    let port = stand.port(&d, LIMITS);
    let mut c = connect(&d);
    c.write_all(
        ask.replace(&ask[5..ask.find(" HTTP").unwrap()], &stand.path())
            .as_bytes(),
    )
    .unwrap();
    until("it is asked", || stand.seen().len() == 1);
    drop(c);
    until("its place is free", || {
        port.shared.at_once.load(Ordering::SeqCst) == 0
    });
}

/// Whether the connection the endpoint holds is closed from the other side.
fn closing(gone: &Arc<AtomicBool>) -> Stand {
    let gone = gone.clone();
    Stand::new(move |c| {
        let _ = c.read(&mut [0]);
        gone.store(true, Ordering::SeqCst);
    })
}

fn mode(p: &Path) -> u32 {
    fs::metadata(p).unwrap().permissions().mode() & 0o777
}

#[test]
fn a_request_s_key_and_body_are_where_only_the_host_reads_them() {
    let d = TestDir::short();
    let gone = Arc::new(AtomicBool::new(false));
    let stand = closing(&gone);
    let port = stand.port(&d, LIMITS);
    let bodies = d.join("bodies");
    assert_eq!((mode(&Port::folder(&d)), mode(&bodies)), (0o700, 0o700));
    assert_eq!(mode(&socket(&d)), 0o600);
    let mut c = connect(&d);
    c.write_all(post(&stand.path(), "", BODY).as_bytes())
        .unwrap();
    until("it is asked", || stand.seen().len() == 1);
    assert_eq!(mode(&bodies.join("1")), 0o600);
    // What the container is given holds the socket alone.
    assert_eq!(fs::read_dir(Port::folder(&d)).unwrap().count(), 1);
    // This process's curls, of the other tests too.
    let own = std::process::id().to_string();
    let mut curls = 0;
    for p in fs::read_dir("/proc").unwrap().flatten() {
        let read = |f: &str| fs::read(p.path().join(f)).unwrap_or_default();
        let stat = String::from_utf8_lossy(&read("stat")).into_owned();
        let Some((name, behind)) = stat.rsplit_once(") ") else {
            continue;
        };
        if !name.ends_with("(curl") || behind.split(' ').nth(1) != Some(&own) {
            continue;
        }
        curls += 1;
        let (words, env) = (read("cmdline"), read("environ"));
        let env = String::from_utf8_lossy(&env).into_owned();
        let words = String::from_utf8_lossy(&words).into_owned();
        assert!(
            !words.contains("made-up") && !words.contains("http://"),
            "{words}"
        );
        assert!(
            !words.contains("insecure") && !words.contains("-k\0"),
            "{words}"
        );
        assert_eq!(env, "");
    }
    assert!(curls > 0);
    let began = Instant::now();
    port.end();
    assert!(began.elapsed() < END);
    // At the end nothing is left of it, and curl is gone.
    assert!(!socket(&d).exists() && UnixStream::connect(socket(&d)).is_err());
    assert_eq!(fs::read_dir(&bodies).unwrap().count(), 0);
    until("curl is gone", || gone.load(Ordering::SeqCst));
    assert_eq!(rest(&mut c), "");
}

#[test]
fn a_body_is_gone_after_its_request() {
    let d = TestDir::short();
    let stand = Stand::says(plain("x"));
    let port = stand.port(&d, LIMITS);
    assert!(told(&d, &post(&stand.path(), "", BODY)).ends_with(DONE));
    until("it is gone", || {
        fs::read_dir(d.join("bodies")).unwrap().count() == 0
    });
    drop(port);
}

#[test]
fn a_panic_ends_the_port_too() {
    let d = TestDir::short();
    let gone = Arc::new(AtomicBool::new(false));
    let stand = closing(&gone);
    let at = d.path().to_path_buf();
    let port = stand.port(&d, LIMITS);
    let mut c = connect(&d);
    c.write_all(post(&stand.path(), "", BODY).as_bytes())
        .unwrap();
    until("it is asked", || stand.seen().len() == 1);
    let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _port = port;
        std::panic::resume_unwind(Box::new("made up"));
    }));
    assert!(ended.is_err() && !socket(&at).exists());
    until("curl is gone", || gone.load(Ordering::SeqCst));
}

#[test]
fn a_run_s_time_ends_its_requests() {
    let d = TestDir::short();
    let stand = waiting(&Arc::new(AtomicBool::new(false)));
    let to = stand.endpoint(Api::Completions, "/v1");
    let _port = Port::start(&d, &to, Some(KEY), "", Duration::from_secs(1)).unwrap();
    let began = Instant::now();
    assert_eq!(told(&d, &post(&stand.path(), "", BODY)), "");
    assert!(began.elapsed() < Duration::from_secs(10));
}

#[test]
fn an_https_endpoint_is_sent_nothing_in_plain() {
    let d = TestDir::short();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let stand = Stand {
        at: listener.local_addr().unwrap(),
        seen: Arc::default(),
    };
    // What comes first, which a server on plain http then answers.
    let first = thread::spawn(move || {
        let (mut c, mut bytes) = (listener.accept().unwrap().0, vec![0; 65536]);
        let n = c.read(&mut bytes).unwrap();
        let _ = c.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
        bytes.truncate(n);
        bytes
    });
    let to = Endpoint {
        url: format!("https://{}/v1", stand.at),
        https: true,
        ..stand.endpoint(Api::Completions, "/v1")
    };
    let _port = Port::start(&d, &to, Some(KEY), "", LONG).unwrap();
    let got = told(&d, &post(&stand.path(), "", BODY));
    assert!(starts(&got, FAILED), "{got}");
    // The first byte of a handshake of TLS.
    let first = first.join().unwrap();
    assert_eq!(first[0], 0x16);
    assert!(!String::from_utf8_lossy(&first).contains("made-up"));
    // Only a key on plain http is told of.
    assert_eq!(readable(&to), Ok(None));
    let open = stand.endpoint(Api::Completions, "/v1");
    assert!(readable(&open).unwrap().is_some());
    assert_eq!(readable(&Endpoint { key: None, ..open }), Ok(None));
}

const KILLED: &str = "MADEUP_PORT_OF_A_KILLED_PROGRAM";

/// The case `name` again in a process of its own, which holds a port in `d` for
/// `seconds` until it is killed.
fn holder(name: &str, d: &Path, to: &Stand, seconds: u64) -> Curl {
    let given = format!("{} {} {seconds}", d.display(), to.at.port());
    let child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("model_port::tests::{name}")])
        .env(KILLED, given)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    until("the other holds its port", || {
        UnixStream::connect(socket(d)).is_ok()
    });
    Curl(child)
}

/// In that process: hold the port, for good.
fn holds() {
    let Ok(given) = std::env::var(KILLED) else {
        return;
    };
    let words: Vec<&str> = given.split(' ').collect();
    let stand = Stand {
        at: format!("127.0.0.1:{}", words[1]).parse().unwrap(),
        seen: Arc::default(),
    };
    let to = stand.endpoint(Api::Completions, "/v1");
    let wait = Duration::from_secs(words[2].parse().unwrap());
    let _port = Port::start(Path::new(words[0]), &to, Some(KEY), "", wait).unwrap();
    thread::sleep(LONG);
    std::process::exit(9);
}

#[test]
fn the_port_of_a_killed_program_answers_nobody() {
    holds();
    // A curl in flight: one that is answered goes at the next piece, one that
    // is not at the run's time.
    for talks in [true, false] {
        let d = TestDir::short();
        let gone = Arc::new(Mutex::new(None));
        let went = gone.clone();
        let stand = Stand::new(move |c| {
            let _ = c.write_all(format!("{STREAM}\r\n").as_bytes());
            c.set_read_timeout(Some(Duration::from_millis(100)))
                .unwrap();
            while !matches!(c.read(&mut [0]), Ok(0)) {
                if talks && c.write_all(b"x").is_err() {
                    break;
                }
            }
            *went.lock().unwrap() = Some(Instant::now());
        });
        let name = "the_port_of_a_killed_program_answers_nobody";
        let began = Instant::now();
        let program = holder(name, &d, &stand, if talks { 50 } else { 4 });
        let mut c = connect(&d);
        c.write_all(post(&stand.path(), "", BODY).as_bytes())
            .unwrap();
        until("it is asked", || stand.seen().len() == 1);
        let killed = Instant::now();
        drop(program);
        rest(&mut c);
        assert!(socket(&d).exists() && UnixStream::connect(socket(&d)).is_err());
        until("curl is gone", || gone.lock().unwrap().is_some());
        let went = gone.lock().unwrap().unwrap();
        if talks {
            assert!(went - killed < Duration::from_secs(5));
        } else {
            assert!(went - began < Duration::from_secs(12));
        }
        // What it leaves goes with the next start (`merge`).
        assert!(d.join("bodies/1").exists());
    }
}
