//! The whole way of a request of the run that resolves a conflict: the program
//! in the container (`tehas-mcp model-pipe`), the socket, and the host's port
//! (`tehas_cycle::model_port`), which asks a stand-in for the endpoint. Each
//! end has its own tests in its crate; these are what the two do together.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use tehas_core::models::plain::{Api, Endpoint};
use tehas_core::sandbox::MODEL_SOCKET;
use tehas_core::testdir::TestDir;
use tehas_cycle::model_port::Port;

/// Made up.
const KEY: &str = "made-up-key-of-the-road-0123";

/// An endpoint that answers every request, each after a moment, and what it was
/// sent.
fn endpoint() -> (Endpoint, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let keep = seen.clone();
    thread::spawn(move || {
        for c in listener.incoming() {
            let (mut c, keep) = (c.unwrap(), keep.clone());
            thread::spawn(move || {
                let (mut all, mut piece) = (Vec::new(), [0; 4096]);
                while !all.ends_with(b"}") {
                    match c.read(&mut piece) {
                        Ok(n @ 1..) => all.extend_from_slice(&piece[..n]),
                        _ => return,
                    }
                }
                keep.lock().unwrap().push(String::from_utf8(all).unwrap());
                thread::sleep(Duration::from_millis(200));
                let _ = c.write_all(
                    b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 8\r\n\r\nanswered",
                );
            });
        }
    });
    let to = Endpoint {
        url: format!("http://{at}/v1"),
        https: false,
        host: at.ip().to_string(),
        port: at.port(),
        api: Api::Completions,
        model: "m".into(),
        key: Some("TEHAS_MODEL_KEY_MAIN".into()),
    };
    (to, seen)
}

/// Run `script` as the agent of a run whose port is `port`'s, `$U` the address
/// it asks and `$D` a folder of its own; its status.
fn agent(dir: &Path, to: &Endpoint, script: &str) -> i32 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    let path = to.url.strip_prefix("http://").unwrap();
    let script = format!(
        "D='{}'; U=http://{at}/{path}/chat/completions\n\
         ask() {{ curl -q -s --noproxy '*' -m 50 \"$@\" \"$U\"; }}\n{script}",
        dir.display()
    );
    let words = ["sh", "-c", &script].map(String::from);
    let socket = Port::folder(dir).join(MODEL_SOCKET);
    mcp::model_pipe::run(listener, &socket, &words).unwrap()
}

fn start(dir: &Path, to: &Endpoint) -> Port {
    Port::start(dir, to, Some(KEY), "", Duration::from_secs(100)).unwrap()
}

#[test]
fn an_agent_is_answered_through_both_ends_and_its_status_comes_back() {
    let d = TestDir::short();
    let (to, seen) = endpoint();
    let port = start(&d, &to);
    let ask = r#"ask -H 'Authorization: Bearer unused' -d '{"model":"m"}' >"$D/out""#;
    assert_eq!(agent(&d, &to, &format!("{ask}; exit 7")), 7);
    let said = std::fs::read_to_string(d.join("out")).unwrap();
    assert_eq!(said, "answered");
    let sent = seen.lock().unwrap().join("");
    assert!(
        sent.contains(&format!("Authorization: Bearer {KEY}\r\n")),
        "{sent}"
    );
    assert!(!sent.contains("unused"), "{sent}");
    assert_eq!(agent(&d, &to, "kill -9 $$"), 137);
    let ended = port.end();
    assert!(!ended.leaked && !ended.spent && !ended.said.contains(KEY));
}

#[test]
fn a_body_too_long_is_told_through_both_ends() {
    let d = TestDir::short();
    let (to, seen) = endpoint();
    let port = start(&d, &to);
    let script = "head -c 9000000 /dev/zero | tr '\\0' a >\"$D/long\"\n\
                  ask -o /dev/null -w 'told %{http_code}' --data-binary \"@$D/long\" >\"$D/out\"";
    agent(&d, &to, script);
    let said = std::fs::read_to_string(d.join("out")).unwrap();
    assert!(said.starts_with("told 403"), "{said}");
    assert!(seen.lock().unwrap().is_empty() && port.end().spent);
}

#[test]
fn many_connections_at_once_are_each_answered_and_the_next_one_too() {
    let d = TestDir::short();
    let (to, seen) = endpoint();
    let port = start(&d, &to);
    let script = r#"for i in $(seq 100); do
  ask -o /dev/null -w '%{http_code}\n' -d '{"model":"m"}' >"$D/many.$i" &
done
wait
cat "$D"/many.* >"$D/many"
ask -d '{"model":"m"}' >"$D/out""#;
    agent(&d, &to, script);
    let many = std::fs::read_to_string(d.join("many")).unwrap();
    let of = |code: &str| many.lines().filter(|l| *l == code).count();
    let (served, busy) = (
        of("200"),
        many.lines().filter(|l| l.starts_with("50")).count(),
    );
    assert!(served > 0 && busy > 0, "{many}");
    assert_eq!(served + busy, 100, "{many}");
    let said = std::fs::read_to_string(d.join("out")).unwrap();
    assert_eq!(said, "answered");
    assert_eq!(seen.lock().unwrap().len(), served + 1);
    assert!(!port.end().spent);
}
