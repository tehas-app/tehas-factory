//! The host's end of the one way out of the container that resolves a conflict:
//! a socket through which its agent asks the one model of the run. The key of
//! the model is in this process, which has it anyway, and is never in the
//! container. `models::plain` says which endpoint it is.
//!
//! Nothing a client sends is passed on. A request is one POST to one path with
//! the run's model in it; it is read whole and written anew, with the address,
//! the host and the key of the host's settings. Two headers of Anthropic's are
//! taken over, in plain characters, and no other, and of the body the fields
//! that Pi sends for the API ([`fields`]). curl asks the endpoint: its
//! address and the key go to its standard input, never to its command line, its
//! environment is empty, and it follows no redirect.
//!
//! An answer passes only as 200, of a type that is known, and piece by piece. It
//! is searched for the key on the way. Of any other answer the client is told
//! the number and nothing the endpoint said, since some repeat the key they were
//! sent.
//!
//! The port ends with the value that holds it, on every path: no connection is
//! taken, each curl is killed and waited for, and the threads are joined. When
//! this process is killed outright the socket answers nobody. A curl that was
//! asking then ends with the unit's other processes, or by itself: at the next
//! piece it cannot write, and at the run's time at the latest.
//!
//! No header, path, body, key or word of curl is in a log: [`Port::end`] gives
//! one line of counts.

use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fmt::Write as _;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tehas_core::file;
use tehas_core::jq::J;
use tehas_core::models::plain::{Api, Endpoint, SAMPLING};
use tehas_core::sandbox::{self, MODEL_SOCKET};
use tehas_forge_supervise::start;

/// The wait between two looks at the stop, the time and the client.
const LOOK: Duration = Duration::from_millis(50);

/// How long the end waits for the threads.
const END: Duration = Duration::from_secs(5);

/// The longest heads of one answer, those before the last included.
const ANSWER_HEAD: u64 = 64 * 1024;

const PIECE: usize = 16 * 1024;

/// What one run may use.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Limits {
    connections: usize,
    at_once: usize,
    requests: usize,
    head: usize,
    /// As it is sent and as it is written anew.
    body: usize,
    /// The values in a body: each takes many times its bytes while it is read.
    values: usize,
    answer: u64,
    /// Of all bodies and answers together.
    all: u64,
    head_wait: Duration,
    body_wait: Duration,
    /// For one piece of an answer to be taken by the client.
    piece_wait: Duration,
}

/// The requests of a run are named on the manual's page of it too.
const LIMITS: Limits = Limits {
    connections: 4,
    at_once: 2,
    requests: 300,
    head: 16 << 10,
    body: 8 << 20,
    values: 100_000,
    answer: 16 << 20,
    all: 512 << 20,
    head_wait: Duration::from_secs(10),
    body_wait: Duration::from_secs(30),
    piece_wait: Duration::from_secs(30),
};

/// How a request ends before its answer does.
#[derive(Debug, PartialEq)]
enum No {
    /// The client is told this status, with this module's own words.
    Say(&'static str, &'static str),
    /// The endpoint's status, a number, and how many seconds it asks to wait.
    Status(String, Option<String>),
    /// The connection is closed: the client is gone, or has a head already.
    Cut(&'static str),
}

const WRONG: &str = "400 Bad Request";
const DENIED: &str = "403 Forbidden";
const SLOW: &str = "408 Request Timeout";
const FAILED: &str = "502 Bad Gateway";
const BUSY: &str = "503 Service Unavailable";

/// The endpoint, ready to be asked.
struct Upstream {
    api: Api,
    model: String,
    /// The one path a client may name.
    path: String,
    /// curl's lines that are the same for every request, the key in them.
    lines: String,
    /// The one protocol curl may speak.
    proto: &'static str,
    /// What the key looks like in an answer.
    forms: Vec<Vec<u8>>,
}

/// One line of curl's config. Every value goes through here: one with a control
/// character, which could end the line and start another option, is refused.
fn line(option: &str, value: &str) -> Option<String> {
    if value.chars().any(char::is_control) {
        return None;
    }
    let value = value.replace('\\', "\\\\").replace('"', "\\\"");
    Some(format!("{option} = \"{value}\"\n"))
}

/// The address `aliases` gives `host`, which curl is told as docker's containers
/// are.
fn aliased(aliases: &str, host: &str) -> Result<Option<String>, String> {
    const NAME: &str = "PI_ENSEMBLE_HOST_ALIASES";
    sandbox::hosts(aliases).map_err(|why| format!("{NAME} is not valid: {why}"))?;
    let mut pairs = aliases.split(',').filter_map(|p| p.split_once([':', '=']));
    match pairs.find(|(name, _)| name.eq_ignore_ascii_case(host)) {
        Some((_, "host-gateway")) => Err(format!(
            "{NAME} gives the model's endpoint the address host-gateway, which only a container has"
        )),
        Some((_, at)) if at.contains(':') && !at.starts_with('[') => Ok(Some(format!("[{at}]"))),
        Some((_, at)) => Ok(Some(at.to_string())),
        None => Ok(None),
    }
}

impl Upstream {
    /// `value` is what the variable of the key holds. Err names a setting, never
    /// its value.
    fn new(to: &Endpoint, value: Option<&str>, aliases: &str) -> Result<Upstream, String> {
        let behind = match to.api {
            Api::Completions => "/chat/completions".to_string(),
            Api::Responses => "/responses".to_string(),
            Api::Anthropic => "/v1/messages?beta=true".to_string(),
            Api::Google => format!("/models/{}:streamGenerateContent?alt=sse", to.model),
        };
        let shape = "baseUrl of the model's provider has a control character in it";
        let mut lines = line("url", &format!("{}{behind}", to.url)).ok_or(shape)?;
        if let Some(at) = aliased(aliases, &to.host)? {
            let pair = format!("{}:{}:{at}", to.host, to.port);
            lines += &line("resolve", &pair).ok_or(shape)?;
        }
        lines += "header = \"Content-Type: application/json\"\n";
        // curl would ask for an interim answer before a long body.
        lines += "header = \"Expect:\"\n";
        let mut forms = vec![];
        if let Some(name) = &to.key {
            let key = value.filter(|v| !v.is_empty());
            let key = key.ok_or_else(|| format!("{name} is not set, and the model needs it"))?;
            if key.trim() != key {
                return Err(format!("{name} has a blank at an end"));
            }
            if to.api == Api::Anthropic && key.contains("sk-ant-oat") {
                return Err(format!(
                    "{name} holds the token of a sign-in, and the run is served with a key alone"
                ));
            }
            let header = match to.api {
                Api::Completions | Api::Responses => "Authorization: Bearer ",
                Api::Anthropic => "x-api-key: ",
                Api::Google => "x-goog-api-key: ",
            };
            lines += &line("header", &format!("{header}{key}")).ok_or_else(|| {
                format!("{name} has a line end or another control character in it")
            })?;
            forms = spelled(key);
        }
        let (_, path) = to.url.split_once("://").ok_or(shape)?;
        Ok(Upstream {
            api: to.api,
            model: to.model.clone(),
            path: format!("/{path}{behind}"),
            lines,
            proto: if to.https { "=https" } else { "=http" },
            forms,
        })
    }
}

/// The key as it stands, and as a text of JSON holds it, with a slash escaped or
/// not.
///
/// Not found is a key in any other form: in base64, with other characters
/// escaped, or in parts that the texts of several events hold. What a model
/// writes in such parts and the agent puts together is found by the search of
/// the merge, if it stands there whole.
fn spelled(key: &str) -> Vec<Vec<u8>> {
    let json = J::str(key).dump();
    let json = json[1..json.len() - 1].to_string();
    let mut forms = vec![key.to_string(), json.replace('/', "\\/"), json];
    forms.sort();
    forms.dedup();
    forms.into_iter().map(String::into_bytes).collect()
}

/// The search of one answer, whatever pieces it comes in.
struct Search<'a> {
    forms: &'a [Vec<u8>],
    /// The end of what came, when it can be the start of a key.
    held: Vec<u8>,
}

impl Search<'_> {
    /// What may go on of the answer with `piece` added, None when a key is in it.
    fn push(&mut self, piece: &[u8]) -> Option<Vec<u8>> {
        self.held.extend_from_slice(piece);
        let held = &self.held;
        let has = |f: &Vec<u8>| held.windows(f.len()).any(|w| w == f.as_slice());
        if self.forms.iter().any(has) {
            return None;
        }
        let start = |f: &Vec<u8>| (1..f.len()).rev().find(|n| held.ends_with(&f[..*n]));
        let kept = self.forms.iter().filter_map(start).max().unwrap_or(0);
        let rest = self.held.split_off(self.held.len() - kept);
        Some(std::mem::replace(&mut self.held, rest))
    }
}

/// What a request says of itself.
#[derive(Debug, PartialEq)]
struct Asked {
    length: usize,
    /// The headers that go on.
    pass: Vec<(&'static str, String)>,
}

/// The head of a request, without the empty line behind it.
fn asked(head: &[u8], to: &Upstream) -> Result<Asked, No> {
    let wrong = |why| No::Say(WRONG, why);
    let text = std::str::from_utf8(head).map_err(|_| wrong("a head that is no text"))?;
    let mut lines = text.split("\r\n");
    let words: Vec<&str> = lines.next().unwrap_or("").split(' ').collect();
    let [method, path, "HTTP/1.1"] = words[..] else {
        return Err(wrong("a first line that is no request"));
    };
    // Anthropic's path is known without its question too.
    let plain = to.path.strip_suffix("?beta=true");
    if method != "POST" || (path != to.path && Some(path) != plain) {
        return Err(No::Say(DENIED, "another method or path than the run's"));
    }
    let (mut seen, mut length, mut pass) = (vec![], None, vec![]);
    for one in lines {
        let (name, value) = one
            .split_once(':')
            .ok_or(wrong("a line that is no header"))?;
        let token = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_');
        if name.is_empty() || !name.bytes().all(token) || value.chars().any(char::is_control) {
            return Err(wrong("a line that is no header"));
        }
        let (name, value) = (name.to_ascii_lowercase(), value.trim_matches(' '));
        if seen.contains(&name) {
            return Err(wrong("a header that stands there twice"));
        }
        match name.as_str() {
            "transfer-encoding" => return Err(wrong("a body with no length")),
            "content-length" => {
                let digits =
                    (1..=9).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit());
                length = value.parse().ok().filter(|_| digits);
            }
            "anthropic-version" | "anthropic-beta" if to.api == Api::Anthropic => {
                let sign = |b: u8| b.is_ascii_alphanumeric() || b"-_., ".contains(&b);
                if value.len() > 512 || !value.bytes().all(sign) {
                    return Err(wrong("a version of the API that is no plain word"));
                }
                let known = ["anthropic-version", "anthropic-beta"];
                let known = known.into_iter().find(|k| *k == name);
                pass.extend(known.map(|k| (k, value.to_string())));
            }
            _ => {}
        }
        seen.push(name);
    }
    let length = length.ok_or(wrong("a body with no length"))?;
    Ok(Asked { length, pass })
}

/// The fields of a body that Pi 1.10 can send for each API with the list of
/// models a run is given, beside `model` and, for OpenAI's two, [`SAMPLING`].
/// They are few, and each is written out in one function of Pi's. None names
/// another model, another supplier, a tool the supplier runs or a text it
/// fetches; a later Pi that sends another is refused, and the log says why.
fn fields(api: Api) -> &'static [&'static str] {
    match api {
        Api::Completions => &[
            "messages",
            "stream",
            "stream_options",
            "store",
            "prompt_cache_key",
            "prompt_cache_retention",
            "max_tokens",
            "max_completion_tokens",
            "tools",
            "tool_stream",
            "tool_choice",
            "reasoning",
            "reasoning_effort",
            "thinking",
            "enable_thinking",
            "chat_template_kwargs",
            "chat_template_args",
            "thinking_token_budget",
            "thinking_budget",
            "thinking_budget_tokens",
        ],
        Api::Responses => &[
            "input",
            "stream",
            "store",
            "prompt_cache_key",
            "prompt_cache_retention",
            "prompt_cache_options",
            "max_output_tokens",
            "tools",
            "tool_choice",
            "reasoning",
            "include",
        ],
        Api::Anthropic => &[
            "messages",
            "system",
            "stream",
            "max_tokens",
            "temperature",
            "tools",
            "tool_choice",
            "thinking",
            "output_config",
            "metadata",
            "thread",
        ],
        Api::Google => &[
            "contents",
            "systemInstruction",
            "tools",
            "toolConfig",
            "generationConfig",
        ],
    }
}

/// Whether the client itself runs `tool`. The other kinds are the supplier's: it
/// searches the web, runs code or asks another server.
fn is_own(tool: &J, api: Api) -> bool {
    let J::Obj(entries) = tool else {
        return false;
    };
    let kind = tool.get("type");
    match api {
        Api::Completions | Api::Responses => matches!(kind.as_str(), Some("function" | "custom")),
        Api::Anthropic => kind.is_null() || kind.as_str() == Some("custom"),
        Api::Google => entries.iter().all(|(k, _)| k == "functionDeclarations"),
    }
}

/// The body of a request, written anew.
fn body(bytes: &[u8], to: &Upstream, values: usize) -> Result<String, No> {
    let text = std::str::from_utf8(bytes).ok();
    let json = text.and_then(|t| J::parse_once_within(t, values));
    let Some(json) = json else {
        return Err(No::Say(
            WRONG,
            "a body that is no JSON or has too many values",
        ));
    };
    let J::Obj(entries) = &json else {
        return Err(No::Say(WRONG, "a body that is no object of JSON"));
    };
    let model = json.get("model");
    // Google's stands in the path.
    let named = model.as_str() == Some(&to.model) || (to.api == Api::Google && model.is_null());
    if !named {
        return Err(No::Say(DENIED, "another model than the run's"));
    }
    let samples = matches!(to.api, Api::Completions | Api::Responses);
    let known = |name: &str| {
        name == "model" || fields(to.api).contains(&name) || (samples && SAMPLING.contains(&name))
    };
    if !entries.iter().all(|(name, _)| known(name)) {
        return Err(No::Say(DENIED, "a field that no run sends"));
    }
    let tools = json.get("tools");
    let own = match tools {
        J::Null => true,
        J::Arr(tools) => tools.iter().all(|tool| is_own(tool, to.api)),
        _ => false,
    };
    if !own {
        return Err(No::Say(DENIED, "a tool that the supplier runs"));
    }
    Ok(json.dump())
}

/// The last head of an answer.
#[derive(Debug, PartialEq)]
struct Head {
    status: String,
    kind: Option<&'static str>,
    /// In an encoding, which a search does not see through.
    encoded: bool,
    retry: Option<String>,
}

/// The first head that is no interim one, None when there is none in `from`.
fn head(from: &mut impl Read) -> Option<Head> {
    let mut from = std::io::BufReader::new(from.take(ANSWER_HEAD));
    let mut next = || {
        let mut one = Vec::new();
        std::io::BufRead::read_until(&mut from, b'\n', &mut one).ok()?;
        // A line that was cut off is none.
        let one = String::from_utf8_lossy(one.strip_suffix(b"\n")?).into_owned();
        Some(one.trim_end_matches('\r').to_string())
    };
    loop {
        let first = next()?;
        let status = first.strip_prefix("HTTP/")?.split(' ').nth(1)?.to_string();
        if status.len() != 3 || !status.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let mut head = Head {
            status,
            kind: None,
            encoded: false,
            retry: None,
        };
        loop {
            let one = next()?;
            if one.is_empty() {
                break;
            }
            let (name, value) = one.split_once(':').unwrap_or((&one, ""));
            let value = value.trim().to_ascii_lowercase();
            match name.to_ascii_lowercase().as_str() {
                "content-type" => {
                    let kind = value.split(';').next().unwrap_or("").trim();
                    let known = ["text/event-stream", "application/json"];
                    head.kind = known.into_iter().find(|k| *k == kind);
                }
                "content-encoding" => head.encoded |= value != "identity",
                "retry-after" => {
                    let digits =
                        (1..=6).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit());
                    head.retry = digits.then_some(value);
                }
                _ => {}
            }
        }
        if !head.status.starts_with('1') {
            return Some(head);
        }
    }
}

/// What the run asked, for its one line in the log.
#[derive(Default)]
struct Told {
    requests: usize,
    bytes: u64,
    answers: BTreeMap<String, usize>,
    refused: BTreeMap<&'static str, usize>,
}

struct Shared {
    to: Upstream,
    limits: Limits,
    curl: PathBuf,
    /// The folder of the bodies, which no container is given.
    bodies: PathBuf,
    ends: Instant,
    stop: AtomicBool,
    leaked: AtomicBool,
    /// The run needed more than a bound of its size.
    spent: AtomicBool,
    /// Held while a body is read into values: one at a time.
    reading: Mutex<()>,
    connections: AtomicUsize,
    at_once: AtomicUsize,
    told: Mutex<Told>,
}

/// One of a number of places, free again when this drops.
struct Slot<'a>(&'a AtomicUsize);

impl<'a> Slot<'a> {
    fn take(of: &'a AtomicUsize, most: usize) -> Option<Slot<'a>> {
        let slot = Slot(of);
        (of.fetch_add(1, Ordering::SeqCst) < most).then_some(slot)
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The file of one body, gone with this.
struct Kept(PathBuf);

impl Drop for Kept {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// A curl, ended with this.
struct Curl(Child);

impl Drop for Curl {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A connection, each read and write of it bounded by the stop and a time.
struct Client<'a> {
    stream: UnixStream,
    shared: &'a Shared,
}

impl Client<'_> {
    fn read(&mut self, into: &mut [u8], until: Instant) -> Result<usize, No> {
        loop {
            self.shared.go_on()?;
            if Instant::now() >= until {
                return Err(No::Say(SLOW, "a client that was too slow"));
            }
            match self.stream.read(into) {
                Ok(0) => return Err(No::Cut("a client that left")),
                Ok(n) => return Ok(n),
                Err(e) if waits(&e) => {}
                Err(_) => return Err(No::Cut("a client that left")),
            }
        }
    }

    fn write(&mut self, mut bytes: &[u8]) -> Result<(), No> {
        let until = Instant::now() + self.shared.limits.piece_wait;
        while !bytes.is_empty() {
            self.shared.go_on()?;
            if Instant::now() >= until {
                return Err(No::Cut("a client that was too slow"));
            }
            match self.stream.write(bytes) {
                Ok(n) => bytes = &bytes[n..],
                Err(e) if waits(&e) => {}
                Err(_) => return Err(No::Cut("a client that left")),
            }
        }
        Ok(())
    }

    /// Whether the client still waits for its answer and sent no more.
    fn waits(&mut self) -> Result<(), No> {
        let _ = self.stream.set_nonblocking(true);
        let read = self.stream.read(&mut [0]);
        let _ = self.stream.set_nonblocking(false);
        match read {
            Err(e) if waits(&e) => Ok(()),
            Ok(1..) => Err(No::Cut("bytes behind the body")),
            _ => Err(No::Cut("a client that left")),
        }
    }

    /// The head of the request, and what came behind it.
    fn head(&mut self) -> Result<(Vec<u8>, Vec<u8>), No> {
        let until = Instant::now() + self.shared.limits.head_wait;
        let (mut all, mut piece) = (Vec::new(), [0; 4096]);
        loop {
            let end = all.windows(4).position(|w| w == b"\r\n\r\n");
            if end.unwrap_or(all.len()) > self.shared.limits.head {
                return Err(No::Say(WRONG, "a head that is too long"));
            }
            if let Some(end) = end {
                let rest = all.split_off(end + 4);
                all.truncate(end);
                return Ok((all, rest));
            }
            let n = self.read(&mut piece, until)?;
            all.extend_from_slice(&piece[..n]);
        }
    }

    /// The body of `length` bytes, of which `body` is the start.
    fn body(&mut self, mut body: Vec<u8>, length: usize) -> Result<Vec<u8>, No> {
        if length > self.shared.limits.body {
            return Err(No::Say(DENIED, self.shared.over("a body that is too long")));
        }
        let until = Instant::now() + self.shared.limits.body_wait;
        let mut piece = [0; PIECE];
        while body.len() < length {
            let n = self.read(&mut piece, until)?;
            body.extend_from_slice(&piece[..n]);
        }
        if body.len() > length {
            return Err(No::Say(WRONG, "bytes behind the body"));
        }
        Ok(body)
    }
}

fn waits(e: &std::io::Error) -> bool {
    matches!(
        e.kind(),
        ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
    )
}

impl Shared {
    fn told(&self) -> MutexGuard<'_, Told> {
        self.told.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn go_on(&self) -> Result<(), No> {
        if self.stop.load(Ordering::SeqCst) || Instant::now() >= self.ends {
            return Err(No::Cut("the end of the run"));
        }
        Ok(())
    }

    /// `why`, a bound of the run's size that it went over.
    fn over(&self, why: &'static str) -> &'static str {
        self.spent.store(true, Ordering::SeqCst);
        why
    }

    /// Add `n` bytes to those of the run.
    fn count(&self, n: usize) -> Result<(), &'static str> {
        let mut told = self.told();
        told.bytes += n as u64;
        if told.bytes > self.limits.all {
            return Err(self.over("more bytes than a run may use"));
        }
        Ok(())
    }

    /// The next of `from`, None at its end. It ends with the run and with the
    /// client.
    fn next<T>(&self, from: &Receiver<T>, client: &mut Client) -> Result<Option<T>, No> {
        loop {
            match from.recv_timeout(LOOK) {
                Ok(one) => return Ok(Some(one)),
                Err(RecvTimeoutError::Disconnected) => return Ok(None),
                Err(RecvTimeoutError::Timeout) => {
                    self.go_on()?;
                    client.waits()?;
                }
            }
        }
    }

    fn serve(&self, stream: UnixStream) {
        let set = stream
            .set_nonblocking(false)
            .and_then(|()| stream.set_read_timeout(Some(LOOK)))
            .and_then(|()| stream.set_write_timeout(Some(LOOK)));
        if set.is_err() {
            return;
        }
        let mut client = Client {
            stream,
            shared: self,
        };
        let place = Slot::take(&self.connections, self.limits.connections);
        let done = match place {
            Some(_) => self.answer(&mut client),
            None => Err(No::Say(BUSY, "more connections than a run may have")),
        };
        let (status, retry) = match done {
            Ok(()) => return,
            Err(No::Cut(why)) => {
                *self.told().refused.entry(why).or_default() += 1;
                return;
            }
            Err(No::Say(status, why)) => {
                *self.told().refused.entry(why).or_default() += 1;
                (status.to_string(), None)
            }
            Err(No::Status(status, retry)) => (format!("{status} Refused"), retry),
        };
        let text = r#"{"error":{"message":"the host did not get an answer of the model for this request","type":"tehas"}}"#;
        let retry = retry.map(|s| format!("retry-after: {s}\r\n"));
        let _ = client.write(
            format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n{}connection: close\r\n\r\n{text}",
                text.len(),
                retry.unwrap_or_default()
            )
            .as_bytes(),
        );
    }

    fn answer(&self, client: &mut Client) -> Result<(), No> {
        let (head, rest) = client.head()?;
        let asked = asked(&head, &self.to)?;
        let bytes = client.body(rest, asked.length)?;
        let body = {
            let _one = self.reading.lock().unwrap_or_else(|e| e.into_inner());
            self.go_on()?;
            let body = body(&bytes, &self.to, self.limits.values)?;
            drop(bytes);
            // A character can be written in more bytes than it came in.
            if body.len() > self.limits.body {
                return Err(No::Say(DENIED, self.over("a body that is too long")));
            }
            body
        };
        self.go_on()?;
        let _place = Slot::take(&self.at_once, self.limits.at_once)
            .ok_or(No::Say(BUSY, "more requests at once than a run may have"))?;
        if self.leaked.load(Ordering::SeqCst) {
            return Err(No::Say(DENIED, "a request after the key was in an answer"));
        }
        let n = {
            let mut told = self.told();
            if told.requests >= self.limits.requests {
                return Err(No::Say(
                    DENIED,
                    self.over("more requests than a run may have"),
                ));
            }
            told.requests += 1;
            told.requests
        };
        self.count(body.len()).map_err(|why| No::Say(DENIED, why))?;
        let failed = |_| No::Say(FAILED, "a request the host could not write");
        let kept = Kept(self.bodies.join(n.to_string()));
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&kept.0)
            .and_then(|mut f| f.write_all(body.as_bytes()))
            .map_err(failed)?;
        let mut lines = self.to.lines.clone();
        let more = asked
            .pass
            .iter()
            .map(|(k, v)| ("header", format!("{k}: {v}")));
        for (option, value) in more.chain([("data-binary", format!("@{}", kept.0.display()))]) {
            lines += &line(option, &value).ok_or(No::Say(WRONG, "a line that is no header"))?;
        }
        // The last look before the key goes out.
        self.go_on()?;
        self.ask(client, &lines)
    }

    /// curl's one request and its answer.
    fn ask(&self, client: &mut Client, lines: &str) -> Result<(), No> {
        let failed = |why| No::Say(FAILED, why);
        // So that one this process can no longer kill ends too.
        let left = self.ends.saturating_duration_since(Instant::now());
        // The head has a stream of its own, since what stands behind a body, a
        // trailer, would come with the body otherwise.
        let mut child = Command::new(&self.curl)
            .args(["-q", "-s", "-N", "-K", "-", "-D", "/dev/stderr"])
            .args(["--http1.1", "--globoff", "--noproxy", "*"])
            .args(["--proto", self.to.proto])
            .args(["-m", &(left.as_secs() + 1).to_string()])
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|_| failed("a curl that did not start"))?;
        let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let curl = Curl(child);
        let (Some(mut to), Some(mut out), Some(mut err)) = pipes else {
            return Err(failed("a curl that did not start"));
        };
        let _ = to.write_all(lines.as_bytes());
        drop(to);
        let (send_head, heads) = sync_channel(1);
        let (send, pieces) = sync_channel(2);
        thread::scope(|threads| {
            // They end with their pipes: dropped first, on every way out.
            let (mut curl, heads, pieces) = (curl, heads, pieces);
            threads.spawn(move || {
                if let Some(head) = head(&mut err) {
                    let _ = send_head.send(head);
                }
                drop(send_head);
                let _ = std::io::copy(&mut err, &mut std::io::sink());
            });
            threads.spawn(move || loop {
                let mut piece = vec![0; PIECE];
                match out.read(&mut piece) {
                    Ok(n) if n > 0 => piece.truncate(n),
                    _ => return,
                }
                if send.send(piece).is_err() {
                    return;
                }
            });
            let Some(head) = self.next(&heads, client)? else {
                return Err(failed("an endpoint that gave no head"));
            };
            *self.told().answers.entry(head.status.clone()).or_default() += 1;
            if head.status != "200" {
                return Err(match head.status.as_bytes()[0] {
                    b'3'..=b'5' => No::Status(head.status, head.retry),
                    _ => failed("an answer of another kind"),
                });
            }
            let Some(kind) = head.kind.filter(|_| !head.encoded) else {
                return Err(failed("an answer of another kind"));
            };
            let say = format!("HTTP/1.1 200 OK\r\ncontent-type: {kind}\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n");
            client.write(say.as_bytes())?;
            let mut search = Search {
                forms: &self.to.forms,
                held: Vec::new(),
            };
            let mut long = 0;
            while let Some(piece) = self.next(&pieces, client)? {
                long += piece.len() as u64;
                if long > self.limits.answer {
                    return Err(No::Cut(self.over("an answer that is too long")));
                }
                self.count(piece.len()).map_err(No::Cut)?;
                let Some(good) = search.push(&piece) else {
                    self.leaked.store(true, Ordering::SeqCst);
                    return Err(No::Cut("an answer with the key in it"));
                };
                client.write(&chunk(&good))?;
            }
            // Its output is closed, so it is at its end.
            if !curl.0.wait().is_ok_and(|s| s.success()) {
                return Err(No::Cut("an answer that was cut off"));
            }
            client.write(&chunk(&search.held))?;
            client.write(b"0\r\n\r\n")
        })
    }
}

/// One chunk, nothing for no bytes: an empty one would be the last.
fn chunk(bytes: &[u8]) -> Vec<u8> {
    if bytes.is_empty() {
        return Vec::new();
    }
    let size = format!("{:x}\r\n", bytes.len());
    [size.as_bytes(), bytes, b"\r\n"].concat()
}

/// What a person is told of an endpoint whose key others can read on the way.
/// The one place that lets such a key go out.
fn readable(to: &Endpoint) -> Result<Option<&'static str>, String> {
    let open = to.key.is_some() && !to.https;
    Ok(open.then_some(
        "the model's endpoint is asked on plain http, so its key can be read on the network",
    ))
}

/// The port of one run.
pub struct Port {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
    socket: PathBuf,
}

/// What a run did with its port.
pub struct Ended {
    /// The key of the model was in an answer. The result of the run is not used.
    pub leaked: bool,
    /// It needed more than a run may use, so it did not get to its end.
    pub spent: bool,
    /// The line for the log.
    pub said: String,
}

impl Port {
    /// The folder of the socket in `dir`, which the container is given.
    pub fn folder(dir: &Path) -> PathBuf {
        dir.join("model")
    }

    /// A port in `dir`, the folder of a merge, for `wait`. `key` is what the
    /// variable of the endpoint's key holds, `aliases` the names the containers
    /// of this host are given.
    pub fn start(
        dir: &Path,
        to: &Endpoint,
        key: Option<&str>,
        aliases: &str,
        wait: Duration,
    ) -> Result<Port, String> {
        let path = std::env::var_os("PATH").unwrap_or_default();
        Port::start_within(dir, to, key, aliases, wait, LIMITS, &path)
    }

    fn start_within(
        dir: &Path,
        to: &Endpoint,
        key: Option<&str>,
        aliases: &str,
        wait: Duration,
        limits: Limits,
        path: &OsStr,
    ) -> Result<Port, String> {
        let mut curls = std::env::split_paths(path).map(|d| d.join("curl"));
        let curl = curls
            .find(|c| c.is_absolute() && file::runnable(c))
            .ok_or("the host has no curl, which asks the model for the run")?;
        let upstream = Upstream::new(to, key, aliases)?;
        if let Some(open) = readable(to)? {
            eprintln!("tehas work: {open}");
        }
        let (folder, bodies) = (Port::folder(dir), dir.join("bodies"));
        let cannot = |e: std::io::Error| format!("the way to the model could not be made: {e}");
        for one in [&folder, &bodies] {
            DirBuilder::new().mode(0o700).create(one).map_err(cannot)?;
        }
        let listener = start::bind_as(&folder, MODEL_SOCKET).map_err(cannot)?;
        listener.set_nonblocking(true).map_err(cannot)?;
        let shared = Arc::new(Shared {
            to: upstream,
            limits,
            curl,
            bodies,
            ends: Instant::now() + wait,
            stop: AtomicBool::new(false),
            leaked: AtomicBool::new(false),
            spent: AtomicBool::new(false),
            reading: Mutex::default(),
            connections: AtomicUsize::new(0),
            at_once: AtomicUsize::new(0),
            told: Mutex::default(),
        });
        let own = shared.clone();
        Ok(Port {
            shared,
            thread: Some(thread::spawn(move || accept(&own, &listener))),
            socket: folder.join(MODEL_SOCKET),
        })
    }

    /// The port ended, and what the run did with it.
    pub fn end(mut self) -> Ended {
        self.close();
        let told = self.shared.told();
        let mut said = format!("the model was asked {} times", told.requests);
        for (status, n) in &told.answers {
            let _ = write!(said, ", {n} answered {status}");
        }
        let _ = write!(said, ", {} bytes in all", told.bytes);
        for (why, n) in &told.refused {
            let _ = write!(said, "; {n} ended for {why}");
        }
        Ended {
            leaked: self.shared.leaked.load(Ordering::SeqCst),
            spent: self.shared.spent.load(Ordering::SeqCst),
            said,
        }
    }

    fn close(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        let Some(thread) = self.thread.take() else {
            return;
        };
        let began = Instant::now();
        while !thread.is_finished() && began.elapsed() < END {
            thread::sleep(Duration::from_millis(5));
        }
        if thread.is_finished() {
            let _ = thread.join();
        }
        let _ = fs::remove_file(&self.socket);
    }
}

impl Drop for Port {
    fn drop(&mut self) {
        self.close();
    }
}

/// Take connections until the stop, and wait for each: it sees the stop too.
fn accept(shared: &Shared, listener: &UnixListener) {
    thread::scope(|threads| {
        while !shared.stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, _)) => {
                    threads.spawn(move || shared.serve(stream));
                }
                Err(_) => thread::sleep(Duration::from_millis(10)),
            }
        }
    });
}

#[cfg(test)]
mod tests;
