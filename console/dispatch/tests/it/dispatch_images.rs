//! Issues that link images, what each retry box carries, and how holds are
//! logged, where the poll's process says more than its decision: whether the
//! model is asked, what it is sent, the record of a start and what the poll
//! does with a file or a probe that misbehaves. The answers of the site are
//! the ports' fake, served as the operator's site; the model endpoint, the
//! sandbox image and the host files stay the harness's own stubs.

use crate::common;

use common::*;
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Instant;
use tehas_adapter_api::serve::Served;
use tehas_core::home::{Home, Live};
use tehas_ports::fake::{CodeHostOp, FakeSite, Fault, Faulty, Op};
use tehas_ports::{AccountKind, At, Mark, Standing, State as PState};

/// The storage the images of these cases link.
const A: &str = "https://github.com/user-attachments/assets";
const MODELS: &str = r#"{"data":[{"id":"test-model"}]}"#;

/// The time of a park's question; the reply and the pull request's comment
/// come after it, as the fixtures of the built-in world had them.
const AT: i64 = 1767225600;

/// instance.env: the served world's instance and more lines, with `slots`
/// as the ceiling. The site's own project names the repository.
fn inst(w: &World, site: &tehas_ports::fake::World, slots: u32, more: &[&str]) {
    let mut lines: Vec<String> = slot_lines(site, w);
    lines.extend(more.iter().map(|s| s.to_string()));
    let words: Vec<&str> = lines.iter().map(String::as_str).collect();
    w.slots(slots, &words);
}

/// The model as models.json declares it, with the input it takes.
fn declares(w: &World, input: Value) {
    let v = json!({"providers": {"test-provider": {"baseUrl": "http://mesh.test/v1",
        "models": [{"id": "other", "input": ["text", "image"]}, {"id": "test-model", "input": input}]}}});
    w.fs("home/.pi/agent/models.json", &v.to_string());
}

/// An instance that gives a cycle images, and a model that offers what
/// models.json declares for it.
fn imaging(w: &World, site: &tehas_ports::fake::World, slots: u32, input: Value) {
    inst(w, site, slots, &["TEHAS_WORK_IMAGES=1"]);
    w.mesh(Some(MODELS));
    declares(w, input);
    w.rm_fx("reads-images");
}

/// An instance that gives a cycle nothing of what an issue attaches.
fn offline(w: &World, site: &tehas_ports::fake::World, slots: u32) {
    inst(w, site, slots, &["TEHAS_WORK_IMAGES=0"]);
    w.mesh(Some(MODELS));
}

/// An instance that reads comments, with a model that reads the images it
/// is given.
fn commented(w: &World, site: &tehas_ports::fake::World, slots: u32) {
    imaging(w, site, slots, json!(["text", "image"]));
    w.touch("reads-images");
}

/// A host that takes images and whose sandbox image says its pi-rukas does.
fn sandboxed(w: &World, site: &tehas_ports::fake::World, slots: u32) {
    imaging(w, site, slots, json!(["text", "image"]));
    w.touch("reads-images");
}

fn image_asks(w: &World) -> usize {
    w.calls("curl-config")
        .lines()
        .filter(|l| l.contains("chat/completions"))
        .count()
}

fn why(w: &World) -> Value {
    w.dispatch_state()["why"].clone()
}

fn started(w: &World) -> String {
    w.calls("fake-start").trim_end().to_string()
}

/// The commit and the answer the sandbox image's label gives about its
/// pi-rukas; None for no label.
fn image_says(w: &World, reads: Option<&str>) {
    w.rm_fx("image.label");
    if let Some(r) = reads {
        w.fx("image.label", &format!("{}|{r}\n", "c".repeat(40)));
    }
}

/// The input the last start of #7 recorded, in the shape the at-mark of the
/// built-in world gave it: the row's own words beside the keys of its
/// input. The served laws read the record, not the label call.
fn mark(w: &World, filter: &str) -> Value {
    let v = w.row(&["approval-current", "7"]);
    let cur = &v["current"];
    if !cur.is_object() {
        return Value::Null;
    }
    let mut m = serde_json::Map::new();
    for k in [
        "at",
        "by",
        "how",
        "label",
        "body_sha256",
        "title_sha256",
        "comment_id",
        "refresh_pr",
        "refresh_head",
    ] {
        if let Some(x) = cur.get(k) {
            m.insert(k.to_string(), x.clone());
        }
    }
    if let Some(inp) = cur.get("input").and_then(Value::as_object) {
        for (k, x) in inp {
            m.insert(k.clone(), x.clone());
        }
    }
    let out = jq(filter, &Value::Object(m).to_string());
    serde_json::from_str(&out).unwrap_or(Value::Null)
}

/// The first bytes base64 text stands for.
fn unbase64(text: &str) -> Vec<u8> {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let sextets: Vec<u32> = text
        .bytes()
        .take_while(|&b| b != b'=')
        .map(|b| ABC.iter().position(|&c| c == b).unwrap() as u32)
        .collect();
    sextets
        .chunks(4)
        .flat_map(|c| {
            let n = c
                .iter()
                .enumerate()
                .fold(0, |n, (i, s)| n | s << (18 - 6 * i));
            let bytes = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
            bytes[..c.len().saturating_sub(1)].to_vec()
        })
        .collect()
}

/// A ready ticket of the site, its text as given.
fn ready_ticket(
    n: u64,
    body: &str,
    ready: &tehas_ports::Mark,
    asked: &tehas_ports::TicketEvent,
    t: tehas_ports::fake::TicketSpec,
) -> tehas_ports::fake::TicketSpec {
    t.title(&format!("Issue {n}"))
        .text(body)
        .mark(ready.clone())
        .seeded(asked.clone())
}

/// An issue whose text links an attachment in the storage of the law.
fn pictured_body() -> String {
    common::with_spec(&format!("It looks like this:\n\n![shot]({A}/0f3e-41)"))
}

/// An issue whose text says a file goes there and links no attachment.
fn worded_body() -> String {
    "The screenshot is the place; this text deliberately does not say it. SCREENSHOT GOES HERE."
        .to_string()
}

/// A list of the issue's files that the site could not answer is never
/// taken for an empty one: the poll runs and says which list it could not
/// read, the start waits, and nothing is said on the issue.
#[test]
fn an_unread_list_of_its_files_holds_the_start_and_says_so() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let body = pictured_body();
    let world = site.ticket(7, |t| ready_ticket(7, &body, &ready, &asked, t));
    list_pictured(&world);
    let (w, served) = served_world_ask_faults(&world, "images-ask-unread", 1, Fault::Timeout);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    imaging(&w, &world, 1, json!(["text", "image"]));
    let r = w.poll();
    assert_eq!(r.rc, 0);
    assert_eq!(started(&w), "");
    has(
        &r.out,
        "hold #7: the site's list of its files could not be read; the start waits for the next poll",
    );
    lacks(&r.out, "its text links an attachment");
    assert!(patched_of(&world, 7).is_empty(), "{:?}", world.wrote());
    drop(served);
}

/// The site holds the pictured file of the laws' body as its own store's:
/// the queue's ask answers with it, and the judge decides on the site's
/// word, not on the text's shape.
fn list_pictured(world: &tehas_ports::fake::World) {
    assert!(world.list_file(
        &tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap()),
        &format!("{A}/0f3e-41")
    ));
}

/// The site of a stopped #7: its park question with `boxes`, the word of
/// `reply` an allowed account answered with, and its text. `pr` gives the
/// issue the bot's pull request with one comment of alice's after the park.
fn parked_site(body: &str, boxes: &[&str], reply: &str, pr: bool) -> tehas_ports::fake::World {
    let site =
        tehas_ports::fake::World::new().with_account("alice", AccountKind::Person, Standing::Write);
    parked_on(site, body, boxes, reply, pr)
}

/// The same, added to a site world that may hold more tickets.
fn parked_on(
    world: tehas_ports::fake::World,
    body: &str,
    boxes: &[&str],
    reply: &str,
    pr: bool,
) -> tehas_ports::fake::World {
    let mut world = world.ticket(7, |t| {
        t.title("Seven")
            .text(body)
            .mark(Mark::State(PState::Question))
            .mark(Mark::State(PState::NeedsPerson))
            .note(4001, "tehas-bot", At::new(AT), &park_body(boxes))
            .note(4002, "alice", At::new(AT + 3600), reply)
    });
    if pr {
        world = world.change(30, "feature/issue-7-search", |c| {
            c.talk(
                71,
                "alice",
                At::new(AT + 1200),
                &format!("The button goes here: ![shot]({A}/7171)"),
            )
        });
    }
    world
}

/// #7 stopped on record: its last cycle, on alice's approval, ended parked
/// with its question 4001 asked.
fn stopped(w: &World) {
    w.t_ended(7, "alice", "approved", &["--parked"]);
    w.t_park(7, "failed", "4001", &[]);
}

/// The site served again over the same host, the code host's answers to
/// `ops` cut off. The command of a later poll takes the later socket; keep
/// the returned host alive while that poll runs.
fn serve_faulty(w: &World, world: &tehas_ports::fake::World, ops: &[CodeHostOp]) -> Served {
    let mut site = Faulty::new(FakeSite::new(world));
    for op in ops {
        site = site.on(Op::CodeHost(*op), Fault::Unreachable);
    }
    let served = Served::temp(Arc::new(CleanIds::new(Arc::new(site)))).expect("the sockets bind");
    let (sock, dir) = served.env();
    w.env(sock, &dir.to_string_lossy());
    served
}

// The whole poll, the read layer's image probe included, never names the
// endpoint it asked.
#[test]
fn an_issue_that_links_an_image_waits_while_the_model_does_not_answer_an_image() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let body = pictured_body();
    let world = site.ticket(7, |t| ready_ticket(7, &body, &ready, &asked, t));
    list_pictured(&world);
    let (w, served) = served_world(&world, "images-unanswered", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    imaging(&w, &world, 1, json!(["text", "image"]));
    let r = w.poll();
    assert_eq!(r.rc, 0);
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(None), 0);
    has(
        &r.out,
        "hold #7: its text links an attachment and TEHAS_WORK_IMAGES is 1, but test-model does not answer an image",
    );
    lacks(&r.out, "mesh.test");
    drop(served);
    // No issue edit of the site, and no run of the built-in reader.
    assert!(patched_of(&world, 7).is_empty(), "{:?}", world.wrote());
    no_pinned_tool_ran(&w);
}

#[test]
fn without_images_for_a_cycle_the_model_is_not_asked_to_read_one() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site.ticket(7, |t| ready_ticket(7, common::WORDS, &ready, &asked, t));
    let (w, served) = served_world(&world, "images-off", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    w.mesh(Some(MODELS));
    w.poll();
    assert_eq!(started(&w), "7");
    has(&w.calls("curl-config"), "/v1/models");
    assert_eq!(image_asks(&w), 0);
    drop(served);
}

#[test]
fn with_images_for_a_cycle_an_issue_that_links_one_starts_when_the_model_declares_image_input_and_answers_one(
) {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let body = pictured_body();
    let world = site.ticket(7, |t| ready_ticket(7, &body, &ready, &asked, t));
    list_pictured(&world);
    let (w, served) = served_world(&world, "images-on", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    imaging(&w, &world, 1, json!(["text", "image"]));
    w.touch("reads-images");
    w.poll();
    assert_eq!(started(&w), "7");
    assert_eq!(why(&w), json!(""));
    let body: Value =
        serde_json::from_str(&std::fs::read_to_string(w.t().join("calls/curl-body")).unwrap())
            .unwrap();
    let types: Vec<&Value> = body["messages"][0]["content"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["type"])
        .collect();
    assert_eq!(
        json!([body["model"], body["max_tokens"], types]),
        json!(["test-model", 1, ["text", "image_url"]])
    );
    let url = body["messages"][0]["content"][1]["image_url"]["url"]
        .as_str()
        .unwrap();
    let data = url.split(',').nth(1).unwrap();
    assert_eq!(
        unbase64(data)[..8],
        [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]
    );
    drop(served);
}

#[test]
fn an_issue_that_links_no_image_starts_while_the_model_cannot_read_one_and_the_model_is_not_asked()
{
    for (i, input) in [json!(["text"]), json!(["text", "image"])]
        .into_iter()
        .enumerate()
    {
        let site = tehas_ports::fake::World::new();
        let (ready, asked) = ready_credit(&site);
        let world = site.ticket(7, |t| ready_ticket(7, common::WORDS, &ready, &asked, t));
        let (w, served) = served_world(&world, &format!("images-none-{i}"), 1);
        bot_by_login(&w);
        w.mesh_curl();
        pin_ready(&w);
        imaging(&w, &world, 1, input);
        w.poll();
        assert_eq!(started(&w), "7");
        assert_eq!(image_asks(&w), 0);
        assert_eq!(why(&w), json!(""));
        drop(served);
        // No comment of the site says the images are off.
        for said in said_of(&world, 7) {
            lacks(&said, "images are off");
        }
        no_pinned_tool_ran(&w);
    }
}

#[test]
fn an_issue_that_links_an_image_waits_while_the_model_does_not_declare_image_input_and_it_is_not_asked(
) {
    for (i, input) in [json!(["text"]), Value::Null].into_iter().enumerate() {
        let site = tehas_ports::fake::World::new();
        let (ready, asked) = ready_credit(&site);
        let body = pictured_body();
        let world = site.ticket(7, |t| ready_ticket(7, &body, &ready, &asked, t));
        list_pictured(&world);
        let (w, served) = served_world(&world, &format!("images-undeclared-{i}"), 1);
        bot_by_login(&w);
        w.mesh_curl();
        pin_ready(&w);
        imaging(&w, &world, 1, input);
        w.touch("reads-images");
        let r = w.poll();
        assert_eq!(r.rc, 0);
        assert_eq!(started(&w), "");
        assert_eq!(w.marks(None), 0);
        has(&r.out, "hold #7: its text links an attachment and TEHAS_WORK_IMAGES is 1, but test-model does not declare image input in models.json");
        assert_eq!(image_asks(&w), 0);
        assert_eq!(why(&w), json!(""));
        drop(served);
        assert!(patched_of(&world, 7).is_empty(), "{:?}", world.wrote());
        no_pinned_tool_ran(&w);
    }
}

/// What a poll sends to the model server, arguments and standard input
/// alike: the main endpoint that offers nothing, its backup, and one picture.
#[test]
fn the_requests_of_a_poll_to_the_model_server_are_these_bytes() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let body = pictured_body();
    let world = site.ticket(7, |t| ready_ticket(7, &body, &ready, &asked, t));
    list_pictured(&world);
    let (w, served) = served_world(&world, "images-requests", 1);
    bot_by_login(&w);
    pin_ready(&w);
    commented(&w, &world, 1);
    let list = json!({"providers": {"test-provider": {
        "baseUrl": "http://mesh.test/v1", "apiKey": "$TEHAS_MODEL_KEY_MAIN",
        "backupBaseUrl": "http://backup.test/v1", "backupApiKey": "$TEHAS_MODEL_KEY_BACKUP",
        "models": [{"id": "test-model", "input": ["text", "image"]}]}}});
    for file in ["instance/models.json", "home/.pi/agent/models.json"] {
        w.fs(file, &list.to_string());
    }
    w.env("TEHAS_MODEL_KEY_MAIN", "main-key");
    w.env("TEHAS_MODEL_KEY_BACKUP", "backup-key");
    w.stub(
        "curl",
        r#"conf=$(cat); { printf '%s\n' "$@" "$conf"; echo --; } >>"$T/calls/model-server"
case "$conf" in
  *mesh.test*) printf '{"data":[]}' ;;
  *) cat "$T/fx/mesh.json" ;;
esac"#,
    );
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "7", "{}", r.out);
    assert_eq!(
        w.calls("model-server"),
        include_str!("../fixtures/model-server.requests")
    );
    drop(served);
}

#[test]
fn the_model_is_asked_to_read_an_image_once_a_poll() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let pic = pictured_body();
    let world = site
        .ticket(7, |t| ready_ticket(7, &pic, &ready, &asked, t))
        .ticket(8, |t| ready_ticket(8, &pic, &ready, &asked, t))
        .ticket(9, |t| ready_ticket(9, common::WORDS, &ready, &asked, t));
    list_pictured(&world);
    let (w, served) = served_world(&world, "images-once", 3);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    imaging(&w, &world, 3, json!(["text", "image"]));
    let r = w.poll();
    assert_eq!(image_asks(&w), 1);
    assert_eq!(started(&w), "9");
    has(&r.out, "hold #8:");
    drop(served);
}

#[test]
fn with_every_slot_taken_no_image_request_is_sent() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let pic = pictured_body();
    let world = site
        .ticket(7, |t| ready_ticket(7, &pic, &ready, &asked, t))
        .ticket(9, |t| t.title("Nine").mark(Mark::State(PState::Running)));
    let (w, served) = served_world(&world, "images-full", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    imaging(&w, &world, 1, json!(["text", "image"]));
    w.touch("reads-images");
    w.hold(9);
    w.poll();
    assert_eq!(image_asks(&w), 0);
    assert_eq!(started(&w), "");
    assert_eq!(why(&w), json!("count"));
    drop(served);
}

#[test]
fn a_retry_of_an_issue_that_links_an_image_waits_for_a_model_that_reads_one_and_the_tick_stays() {
    let body = pictured_body();
    let world = parked_site(&body, &[" ", " "], "retry", false);
    list_pictured(&world);
    let (w, served) = served_world(&world, "images-retry", 1);
    bot_by_login(&w);
    w.mesh_curl();
    inst(&w, &world, 1, &["TEHAS_WORK_IMAGES=1"]);
    w.mesh(Some(MODELS));
    declares(&w, json!(["text"]));
    stopped(&w);
    let r = w.poll();
    assert_eq!(r.rc, 0);
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(None), 0);
    has(&r.out, "hold #7: its text links an attachment");
    drop(served);
    // No edit of the issue's text, no label, and no run of the built-in
    // reader: the hold asks for no pull request and changes nothing.
    assert!(patched_of(&world, 7).is_empty(), "{:?}", world.wrote());
    no_pinned_tool_ran(&w);
}

#[test]
fn a_planning_session_is_not_held_by_the_image_part_of_the_check() {
    let site = tehas_ports::fake::World::new();
    let plan = plan_mark(&site);
    let asked = credited_mark(
        &site,
        plan.clone(),
        "alice",
        tehas_core::time::now() - 120,
        PLAN_PIN,
    );
    let body = pictured_body();
    let world = site.ticket(7, |t| t.title("Seven").text(&body).mark(plan).seeded(asked));
    let (w, served) = served_world(&world, "images-plan", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pins_saved(&w, &[("tehas:plan", PLAN_PIN)]);
    imaging(&w, &world, 1, json!(["text"]));
    w.poll();
    assert_eq!(w.plan_calls().lines().count(), 1);
    assert_eq!(image_asks(&w), 0);
    drop(served);
}

#[test]
fn the_hold_needs_neither_images_for_a_cycle_nor_a_model_that_reads_one() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let body = worded_body();
    let world = site.ticket(7, |t| ready_ticket(7, &body, &ready, &asked, t));
    let (w, served) = served_world(&world, "images-offline", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    offline(&w, &world, 1);
    let r = w.poll();
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(None), 0);
    assert_eq!(image_asks(&w), 0);
    has(
        &r.out,
        "hold #7: its text says SCREENSHOT GOES HERE and links no attachment",
    );
    drop(served);
    assert!(patched_of(&world, 7).is_empty(), "{:?}", world.wrote());
    no_pinned_tool_ran(&w);
}

#[test]
fn a_retry_held_on_its_image_holds_that_issue_not_the_poll_the_next_ready_issue_starts() {
    let site =
        tehas_ports::fake::World::new().with_account("alice", AccountKind::Person, Standing::Write);
    let (ready, asked) = ready_credit(&site);
    let pic = pictured_body();
    // #7 stopped, held on its image; #8 ready beside it.
    let world = parked_on(site, &pic, &[" ", " "], "retry", false)
        .ticket(8, |t| ready_ticket(8, common::WORDS, &ready, &asked, t));
    list_pictured(&world);
    let (w, served) = served_world(&world, "images-retry-next", 3);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    inst(&w, &world, 3, &["TEHAS_WORK_IMAGES=1"]);
    w.mesh(Some(MODELS));
    declares(&w, json!(["text"]));
    stopped(&w);
    let r = w.poll();
    assert_eq!(r.rc, 0);
    assert_eq!(started(&w), "8");
    has(&r.out, "hold #7: its text links an attachment");
    drop(served);
}

// The comments of the issue itself are the park's question and the reply
// that ticked its box: the question is the bot's and goes no further than
// the reply, so the record holds the reply and the pull request's comment.
// The built-in world proved by the arguments of the reads that the pull
// request was listed and its comments read; the served laws keep the
// outcome on the record and say that no built-in reader ran.
#[test]
fn a_start_by_the_clean_start_box_carries_the_comment_an_allowed_account_wrote_after_the_park() {
    let body = pictured_body();
    let world = parked_site(&body, &[" ", " ", " "], "retry", true);
    let (w, served) = served_world(&world, "images-clean", 1);
    bot_by_login(&w);
    w.mesh_curl();
    commented(&w, &world, 1);
    stopped(&w);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "7", "{}", r.out);
    assert_eq!(mark(&w, r#"has("comment_links")"#), json!(false));
    // The pull request's comment and the reply that ticked the box.
    assert_eq!(mark(&w, ".retry_context | length"), json!(2));
    let first = mark(&w, ".retry_context[0].text");
    has(first.as_str().unwrap_or_default(), "The button goes here");
    drop(served);
    no_pinned_tool_ran(&w);
}

#[test]
fn a_start_by_the_issue_alone_box_names_no_comment_link_and_no_retry_context() {
    let body = pictured_body();
    let world = parked_site(&body, &[" ", " ", " "], "retry-text", true);
    let (w, served) = served_world(&world, "images-alone", 1);
    bot_by_login(&w);
    w.mesh_curl();
    commented(&w, &world, 1);
    stopped(&w);
    assert_eq!(w.poll().rc, 0);
    assert_eq!(started(&w), "7");
    assert_eq!(mark(&w, ".how"), json!("reply"));
    assert_eq!(
        mark(&w, r#"[has("comment_links"), has("retry_context")]"#),
        json!([false, false])
    );
    drop(served);
    // The alone start asked for nothing of the pull request: no built-in
    // reader ran, and the record names no comment of one.
    no_pinned_tool_ran(&w);
}

#[test]
fn both_retries_give_the_cycle_the_image_the_issues_own_body_links() {
    for (i, ticked) in ["clean", "alone"].into_iter().enumerate() {
        let body = pictured_body();
        let (boxes, reply) = if ticked == "clean" {
            (&[" ", " ", " "][..], "retry")
        } else {
            (&[" ", " ", " "][..], "retry-text")
        };
        let world = parked_site(&body, boxes, reply, true);
        let (w, served) = served_world(&world, &format!("images-both-{i}"), 1);
        bot_by_login(&w);
        w.mesh_curl();
        commented(&w, &world, 1);
        stopped(&w);
        let r = w.poll();
        assert_eq!(r.rc, 0, "{ticked} {}", r.out);
        assert_eq!(started(&w), "7", "{ticked} {}", r.out);
        assert_eq!(
            mark(&w, ".links"),
            json!([format!("{A}/0f3e-41")]),
            "{ticked}"
        );
        drop(served);
    }
}

#[test]
fn an_issue_alone_tick_whose_pull_request_cannot_be_listed_still_starts_nothing_of_it_is_read() {
    let body = pictured_body();
    let world = parked_site(&body, &[" ", " ", " "], "retry-text", true);
    let (w, served) = served_world(&world, "images-alone-pr", 1);
    bot_by_login(&w);
    w.mesh_curl();
    commented(&w, &world, 1);
    stopped(&w);
    // The pull request's comments cannot be read: the alone start never
    // asks for them, so it starts as if they answered.
    let faulty = serve_faulty(&w, &world, &[CodeHostOp::Conversation]);
    let r = w.poll();
    assert_eq!(r.rc, 0);
    assert_eq!(started(&w), "7");
    lacks(&r.out, "ERROR");
    drop(faulty);
    drop(served);
    no_pinned_tool_ran(&w);
}

#[test]
fn a_clean_start_tick_whose_pull_request_cannot_be_listed_starts_nothing_as_it_did() {
    let body = pictured_body();
    let world = parked_site(&body, &[" ", " ", " "], "retry", true);
    let (w, served) = served_world(&world, "images-clean-pr", 1);
    bot_by_login(&w);
    w.mesh_curl();
    commented(&w, &world, 1);
    stopped(&w);
    let faulty = serve_faulty(&w, &world, &[CodeHostOp::Conversation]);
    let r = w.poll();
    assert_eq!(r.rc, 1);
    assert_eq!(started(&w), "");
    has(
        &r.out,
        "ERROR: the comments on the pull request of #7 could not be read",
    );
    drop(faulty);
    drop(served);
}

#[test]
fn a_park_of_the_old_two_boxes_still_gives_the_clean_start_its_pull_requests_comments() {
    let body = pictured_body();
    let world = parked_site(&body, &[" ", " "], "retry", true);
    let (w, served) = served_world(&world, "images-old", 1);
    bot_by_login(&w);
    w.mesh_curl();
    commented(&w, &world, 1);
    stopped(&w);
    let r = w.poll();
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(started(&w), "7", "{}", r.out);
    assert_eq!(mark(&w, r#"has("comment_links")"#), json!(false));
    // The pull request's comment and the reply that ticked the box.
    assert_eq!(mark(&w, ".retry_context | length"), json!(2));
    drop(served);
    no_pinned_tool_ran(&w);
}

#[test]
fn under_the_issue_alone_box_a_start_reads_neither_the_issues_comments_nor_the_pull_request() {
    let body = pictured_body();
    let world = parked_site(&body, &[" ", " ", " "], "retry-text", true);
    let (w, served) = served_world(&world, "images-alone-off", 1);
    bot_by_login(&w);
    w.mesh_curl();
    commented(&w, &world, 1);
    stopped(&w);
    assert_eq!(w.poll().rc, 0);
    assert_eq!(started(&w), "7");
    assert_eq!(
        mark(&w, r#"[has("comment_links"), has("retry_context")]"#),
        json!([false, false])
    );
    drop(served);
    no_pinned_tool_ran(&w);
}

// The hold comes before either start, so it asks for no pull request and
// changes no label.
#[test]
fn an_issue_that_links_an_attachment_waits_for_a_model_that_reads_one_under_either_retry_box() {
    for (i, ticked) in ["clean", "alone"].into_iter().enumerate() {
        let body = pictured_body();
        let reply = if ticked == "clean" {
            "retry"
        } else {
            "retry-text"
        };
        let world = parked_site(&body, &[" ", " ", " "], reply, false);
        list_pictured(&world);
        let (w, served) = served_world(&world, &format!("images-either-{i}"), 1);
        bot_by_login(&w);
        w.mesh_curl();
        inst(&w, &world, 1, &["TEHAS_WORK_IMAGES=1"]);
        w.mesh(Some(MODELS));
        declares(&w, json!(["text"]));
        stopped(&w);
        let r = w.poll();
        assert_eq!(started(&w), "", "{ticked}");
        assert_eq!(w.marks(None), 0);
        has(&r.out, "hold #7: its text links an attachment");
        drop(served);
        assert!(patched_of(&world, 7).is_empty(), "{ticked}");
        no_pinned_tool_ran(&w);
    }
}

#[test]
fn a_retry_of_an_issue_whose_text_promises_a_file_waits_and_the_tick_stays() {
    let body = worded_body();
    let world = parked_site(&body, &[" ", " "], "retry", false);
    let (w, served) = served_world(&world, "images-retry-worded", 1);
    bot_by_login(&w);
    w.mesh_curl();
    inst(&w, &world, 1, &["TEHAS_WORK_IMAGES=1"]);
    w.mesh(Some(MODELS));
    declares(&w, json!(["text", "image"]));
    w.touch("reads-images");
    stopped(&w);
    let r = w.poll();
    assert_eq!(r.rc, 0);
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(None), 0);
    has(&r.out, "hold #7: its text says SCREENSHOT GOES HERE");
    drop(served);
    assert!(patched_of(&world, 7).is_empty(), "{:?}", world.wrote());
    no_pinned_tool_ran(&w);
}

#[test]
fn an_issue_that_links_an_image_waits_while_the_sandbox_image_says_its_pi_rukas_does_not_read_them_and_the_model_is_not_asked(
) {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let body = pictured_body();
    let world = site.ticket(7, |t| ready_ticket(7, &body, &ready, &asked, t));
    list_pictured(&world);
    let (w, served) = served_world(&world, "images-rukas-0", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    sandboxed(&w, &world, 1);
    image_says(&w, Some("0"));
    let r = w.poll();
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(None), 0);
    assert_eq!(image_asks(&w), 0);
    has(&r.out, "hold #7: its text links an attachment and TEHAS_WORK_IMAGES is 1, but the pi-rukas in the sandbox image cccccccccccc does not read them");
    assert_eq!(why(&w), json!(""));
    drop(served);
    assert!(patched_of(&world, 7).is_empty(), "{:?}", world.wrote());
    no_pinned_tool_ran(&w);
}

#[test]
fn an_image_that_reads_them_is_held_for_nothing_and_the_model_is_still_asked() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let body = pictured_body();
    let world = site.ticket(7, |t| ready_ticket(7, &body, &ready, &asked, t));
    list_pictured(&world);
    let (w, served) = served_world(&world, "images-rukas-1", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    sandboxed(&w, &world, 1);
    image_says(&w, Some("1"));
    w.poll();
    assert_eq!(started(&w), "7");
    assert_eq!(why(&w), json!(""));
    assert_eq!(image_asks(&w), 1);
    drop(served);
}

#[test]
fn a_dispatch_json_that_cannot_be_read_does_not_stop_the_poll() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site.ticket(7, |t| ready_ticket(7, common::WORDS, &ready, &asked, t));
    let (w, served) = served_world(&world, "images-bad-state", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    w.home_file(Home::new(&w.home).live(Live::Dispatch), "{\"time\":\n");
    assert_eq!(w.poll().rc, 0);
    assert_eq!(started(&w), "7");
    assert_eq!(why(&w), json!(""));
    drop(served);
}

#[test]
fn a_dispatch_json_that_cannot_be_written_is_said_with_its_path() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site.ticket(7, |t| ready_ticket(7, common::WORDS, &ready, &asked, t));
    let (w, served) = served_world(&world, "images-report-dir", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    std::fs::create_dir_all(Home::new(&w.home).live(Live::Dispatch).join("x")).unwrap();
    let r = w.poll();
    has(
        &r.out,
        &format!(
            "WARN: could not write {}/live/dispatch.json (",
            w.home.display()
        ),
    );
    drop(served);
}

/// The harness's systemctl, with a slice probe that hangs for 120 seconds.
const SYSTEMCTL_HANGS: &str = r#"case "$1 $2" in
  "show tehas.slice")
    [ ! -e "$T/fx/slice-hangs" ] || exec sleep 120
    cat "$T/fx/slice.show" ;;
  "--user show")
    if [ -e "$T/fx/plan-runs" ] && [ "${6:-}" = "tehas-plan-$(<"$T/fx/plan-runs").service" ]; then echo active; else echo inactive; fi ;;
esac"#;

// TEHAS_SLICE_WAIT is 1. A loaded runner makes the poll slower, but not by a
// minute: a poll under 60 seconds was cut short by the bound, not by luck.
#[test]
fn a_slice_probe_that_hangs_holds_within_its_bound() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site.ticket(7, |t| ready_ticket(7, common::WORDS, &ready, &asked, t));
    let (w, served) = served_world(&world, "images-slice-hangs", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    w.touch("slice-hangs");
    w.stub("systemctl", SYSTEMCTL_HANGS);
    w.env("TEHAS_SLICE_WAIT", "1");
    let began = Instant::now();
    let r = w.poll();
    assert!(began.elapsed().as_secs() < 60, "{:?}", began.elapsed());
    assert_eq!(r.rc, 0);
    has(&r.out, "holding: systemctl gave no answer");
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(None), 0);
    drop(served);
    assert!(patched_of(&world, 7).is_empty(), "{:?}", world.wrote());
    no_pinned_tool_ran(&w);
}

/// A time that is none holds the poll by its own name: no cycle is started that would
/// end on the same setting.
#[test]
fn a_wrong_time_of_the_slice_check_holds_the_poll_and_names_itself() {
    let site = tehas_ports::fake::World::new();
    let (ready, asked) = ready_credit(&site);
    let world = site.ticket(7, |t| ready_ticket(7, common::WORDS, &ready, &asked, t));
    let (w, served) = served_world(&world, "images-slice-wait", 1);
    bot_by_login(&w);
    w.mesh_curl();
    pin_ready(&w);
    w.env("TEHAS_SLICE_WAIT", "10s");
    let r = w.poll();
    assert_eq!(r.rc, 0);
    has(
        &r.out,
        "holding: TEHAS_SLICE_WAIT must be whole seconds, at least 1, not \"10s\"",
    );
    assert_eq!(started(&w), "");
    assert_eq!(w.marks(None), 0);
    drop(served);
    assert!(patched_of(&world, 7).is_empty(), "{:?}", world.wrote());
}
