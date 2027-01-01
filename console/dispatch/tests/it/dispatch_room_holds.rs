//! The free disk that holds a start, and the model endpoint and its backup,
//! as the poll reads them from df, docker, models.json and curl. The pure
//! rules are in tests/fixtures/room.json. The site answers from the ports'
//! fake, served as the operator's site.
//!
//! The model endpoint's hold sits above the disk's, so a case about the disk
//! brings its own answer for it.

use crate::common;

use common::{default_world, has, no_gh_ran, World};
use serde_json::json;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

const OFFERS: &str = r#"{"data":[{"id":"test-model"}]}"#;

/// The instance's model list and the installed copy of it.
fn models_json(w: &World, text: &str) {
    for list in ["instance/models.json", "home/.pi/agent/models.json"] {
        w.fs(list, &format!("{text}\n"));
    }
}

/// The stand-in for curl of a main endpoint and a backup: main.test answers
/// from mesh.json and backup.test from backup.json.
const BACKED_CURL: &str = r####"conf=""
case " $* " in *" -K - "*) conf=$(cat) ;; esac
for a; do case "$a" in /dev/fd/*) cat "$a" >>"$T/calls/curl-config" ;; esac; done
if [ -n "$conf" ]; then
  printf "%s\n" "$conf" | grep -v "^data = " >>"$T/calls/curl-config"
  body=$(printf "%s\n" "$conf" | sed -n "s/^data = //p")
  [ -z "$body" ] || jq -r . <<<"$body" >"$T/calls/curl-body"
fi
heard() { [ -n "$conf" ] || cat >"$T/calls/curl-body"; }
case "$* $conf" in
  *"/chat/completions"*) heard; [ -e "$T/fx/reads-images" ] ;;
  *backup.test*) cat "$T/fx/backup.json" 2>/dev/null ;;
  *) cat "$T/fx/mesh.json" 2>/dev/null ;;
esac"####;

/// A main endpoint and a backup, each with its own token, and the backup's
/// answer when one is given.
fn backed(w: &World, answer: Option<&str>) {
    fs::create_dir_all(w.t().join("home/.pi/agent")).unwrap();
    let v = json!({"providers": {"test-provider": {
        "baseUrl": "http://mesh.test/v1", "apiKey": "$TEHAS_MODEL_KEY_MAIN",
        "backupBaseUrl": "http://backup.test/v1",
        "backupApiKey": "$TEHAS_MODEL_KEY_BACKUP"}}});
    models_json(w, &v.to_string());
    w.rm_fx("backup.json");
    if let Some(a) = answer {
        w.fx("backup.json", &format!("{a}\n"));
    }
}

#[test]
fn a_token_models_json_names_and_the_host_has_not_set_stops_the_dispatcher_exit_78() {
    let w = World::new("room-holds");
    let s = w.serve(default_world());
    w.stub("curl", BACKED_CURL);
    w.env("TEHAS_MODEL_KEY_MAIN", "main-secret");
    backed(&w, Some(OFFERS));
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        "models.json names TEHAS_MODEL_KEY_BACKUP and it is not set",
    );
    assert_eq!(format!("{}{}", w.calls("curl"), w.started()), "");
    // Nothing ran and the site was never reached: the guard ends the poll
    // before any port opens.
    no_gh_ran(&w);
    assert!(
        s.asked().is_empty(),
        "the poll called the site before its guard: {:?}",
        s.asked()
    );
    drop(s);
}

/// A listener on this machine that answers as a model endpoint does, and what
/// each request said to it.
fn endpoint() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/v1", listener.local_addr().unwrap());
    let heard = Arc::new(Mutex::new(Vec::new()));
    let said = heard.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut head = String::new();
            let mut lines = BufReader::new(stream.try_clone().unwrap());
            while lines.read_line(&mut head).is_ok_and(|n| n > 2) {}
            said.lock().unwrap().push(head);
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{OFFERS}",
                OFFERS.len()
            );
        }
    });
    (url, heard)
}

/// With both lists the same the endpoint is asked, so the poll that stops
/// stops by the lists and not by the listener.
#[test]
fn a_poll_stops_while_the_installed_list_is_not_the_instance_s() {
    let w = World::new("room-holds");
    let s = w.serve(default_world());
    w.stub("curl", "PATH=/usr/bin:/bin exec curl \"$@\"");
    w.env("TEHAS_MODEL_KEY_MAIN", "made-up-key");
    let (old, heard) = endpoint();
    let list = |url: &str| {
        json!({"providers": {"test-provider": {
            "baseUrl": url, "apiKey": "$TEHAS_MODEL_KEY_MAIN"}}})
        .to_string()
    };
    models_json(&w, &list(&old));
    w.fs("instance/models.json", &list("http://127.0.0.1:1/v1"));
    let r = w.poll();
    assert_eq!(
        *heard.lock().unwrap(),
        [""; 0],
        "an endpoint was asked: {}",
        r.out
    );
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "is not the model list of the settings");
    has(&r.out, "run the install.sh");
    assert_eq!(w.started(), "");

    // The instance's list that cannot be read is named, with what is wrong.
    let own = w.t().join("instance/models.json");
    w.fs("instance/models.json", "{");
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, &format!("{} is not valid JSON", own.display()));
    fs::remove_file(&own).unwrap();
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, &format!("{} is not there", own.display()));
    assert_eq!(*heard.lock().unwrap(), [""; 0]);

    w.fs("instance/models.json", &list(&old));
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    let heard = heard.lock().unwrap();
    assert!(
        heard.iter().any(|h| h.contains("Bearer made-up-key")),
        "{heard:?}: {}",
        r.out
    );
    drop(s);
}

#[test]
fn providers_given_as_a_list_stop_the_dispatcher_exit_78() {
    let w = World::new("room-holds");
    let s = w.serve(default_world());
    w.mesh_curl();
    fs::create_dir_all(w.t().join("home/.pi/agent")).unwrap();
    models_json(&w, r#"{"providers": [{"apiKey": "$GH_TOKEN"}]}"#);
    let r = w.poll();
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "providers is not a map of provider names");
    assert_eq!(format!("{}{}", w.calls("curl"), w.started()), "");
    // Nothing ran and the site was never reached: the guard ends the poll
    // before any port opens.
    no_gh_ran(&w);
    assert!(
        s.asked().is_empty(),
        "the poll called the site before its guard: {:?}",
        s.asked()
    );
    drop(s);
}
