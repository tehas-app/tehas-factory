//! The store's build against the ports' fake site, a stub curl and a stub
//! attach: the limits of an item, a download tried again, the names it keeps,
//! and a zip attached or named by address. What is attached is what the
//! site's answer to the handle says is attached; the fake lists files and
//! hands out their bytes. The unpacking itself is attach's and tested there;
//! the stub answers with what the zip's bytes say. Each case was a case of
//! the Protolab's shell test, which built pages through the store.
//!
//! One test runs every case in turn, after it made the stubs and set PATH.
//! curl stands only for the zip road: it hands out
//! `<net>/<address, every other character _>`: a file `<key>.rc` is an exit
//! status to fail with, `<key>.moved` an address a redirect sends it on to.
//! Every address asked is written to `<net>/asked`, and anything written to
//! curl's standard input to `<net>/asked-stdin`: the zip road gives nothing,
//! which one of the laws reads back. Each case uses addresses of its own.

use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tehas_core::issue_feed::{Refs, Zip};
use tehas_core::testdir::TestDir;
use tehas_items::page::{File, Skipped, Ticket};
use tehas_items::store::{build, Store, LIMIT};
use tehas_ports::fake::{BlueprintsOp, FakeSite, Fault, Faulty, Op, World};
use tehas_ports::{Actor, Blueprints, Caller, Scope, Site, TicketKey};

const F: &str = "https://github.com/user-attachments/files";
const X: &str = "https://files.example.org/p";

const CURL: &str = r#"#!/bin/sh
net=$(dirname "$0")/net
out="" url="" max=0 flags=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out=$2; shift ;;
    --max-filesize) max=$2; shift ;;
    -w|-H|--proto|--proto-redir|--max-redirs|--max-time) shift ;;
    -*) flags="$flags $1" ;;
    *) url=$1 ;;
  esac
  shift
done
printf '%s%s\n' "$url" "$flags" >>"$net/asked"
in=$(cat)
[ -n "$in" ] && printf '%s %s\n' "$url" "$in" >>"$net/asked-stdin"
key=$(printf %s "$url" | tr -c 'A-Za-z0-9' _)
[ -f "$net/$key.rc" ] && exit "$(cat "$net/$key.rc")"
if [ -f "$net/$key.moved" ]; then
  : >"$out"
  printf 'text/html\n302\n%s' "$(cat "$net/$key.moved")"
  exit 0
fi
[ -f "$net/$key" ] || exit 22
[ "$(stat -c %s "$net/$key")" -le "$max" ] || exit 63
cp "$net/$key" "$out"
printf '%s\n200\n' "$(cat "$net/$key.type" 2>/dev/null)"
"#;

/// attach unpack <zip> <folder> --max-bytes <n> --max-files <n>: the zip's
/// bytes are its answer, or, when they start BAD, a zip it cannot read. What
/// it was asked goes to attach.args in the work area, three above the folder.
const ATTACH: &str = r#"#!/bin/sh
folder=$3
printf '%s %s\n' "$5" "$7" >>"${folder%/*/*/*}/attach.args"
case "$(head -c 3 "$2")" in
  BAD) echo "attach: unreadable: not a zip"; exit 1 ;;
esac
mkdir -p "$folder"
cat "$2"
"#;

/// The directory of the stubs, which [`the_store`] makes and holds.
static STUBS: OnceLock<PathBuf> = OnceLock::new();

fn stubs() -> &'static Path {
    STUBS.get().expect("the stubs are made")
}

/// The stubs, with PATH set to find curl there. PATH is the process's, and
/// the stubs' directory goes when the one test ends.
fn made() -> TestDir {
    let dir = TestDir::new("items-stubs");
    fs::create_dir_all(dir.join("net")).unwrap();
    for (name, body) in [("curl", CURL), ("attach", ATTACH)] {
        fs::write(dir.join(name), body).unwrap();
        fs::set_permissions(
            dir.join(name),
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
    }
    let path = std::env::var("PATH").unwrap_or_default();
    std::env::set_var("PATH", format!("{}:{path}", dir.display()));
    STUBS.set(dir.to_path_buf()).unwrap();
    dir
}

fn key(address: &str) -> PathBuf {
    let k: String = address
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                b as char
            } else {
                '_'
            }
        })
        .collect();
    stubs().join("net").join(k)
}

/// Something the zip road's curl hands out at `address`.
fn net(address: &str, bytes: &[u8]) {
    fs::write(key(address), bytes).unwrap();
}

fn mark(address: &str, what: &str, text: &str) {
    fs::write(key(address).with_extension(what), text).unwrap();
}

fn unmark(address: &str, what: &str) {
    fs::remove_file(key(address).with_extension(what)).unwrap();
}

/// Every address asked that starts with `prefix`, in order.
fn asked(prefix: &str) -> Vec<String> {
    fs::read_to_string(stubs().join("net/asked"))
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with(prefix))
        .map(str::to_string)
        .collect()
}

/// Anything any curl was given on its standard input: the zip road's law
/// reads this back empty.
fn asked_stdin() -> String {
    fs::read_to_string(stubs().join("net/asked-stdin")).unwrap_or_default()
}

struct Case {
    store: Store,
    _home: TestDir,
    _work: TestDir,
}

/// A store whose home has the stub attach, or none.
fn case(name: &str, zip_hosts: &str, with_attach: bool) -> Case {
    let home = TestDir::new(&format!("items-home-{name}"));
    let work = TestDir::new(&format!("items-work-{name}"));
    fs::create_dir_all(home.join("libexec")).unwrap();
    if with_attach {
        std::os::unix::fs::symlink(stubs().join("attach"), home.join("libexec/attach")).unwrap();
    }
    Case {
        store: Store {
            home: home.to_path_buf(),
            work: work.to_path_buf(),
            zip_hosts: zip_hosts.to_string(),
        },
        _home: home,
        _work: work,
    }
}

fn refs(fetch: &[&str], zips: Vec<Result<Zip, String>>) -> Refs {
    Refs {
        fetch: fetch.iter().map(|l| l.to_string()).collect(),
        zips,
        outside: 0,
    }
}

fn zip(link: &str, sha256: &str) -> Result<Zip, String> {
    Ok(Zip {
        link: link.to_string(),
        sha256: sha256.to_string(),
    })
}

/// The site of a case: item `n` stands, so the store can ask which files it
/// has.
fn site(n: u64) -> World {
    World::new().ticket(n, |t| t.text("the item"))
}

fn number(n: u64) -> TicketKey {
    TicketKey::Number(std::num::NonZeroU64::new(n).unwrap())
}

/// The site lists `link` as the item's own file, the store holding `bytes`
/// under it. The name follows the link's last part, as the site gives it: no
/// ending, no name.
fn attach(w: &World, n: u64, link: &str, bytes: &[u8]) {
    assert!(w.list_file(&number(n), link), "the item stands");
    assert!(
        w.give_store_bytes(link, bytes.to_vec()),
        "the link is listed"
    );
}

/// The handle the caller lends: read scope, and the store holds no more.
fn handle(w: &World) -> Box<dyn Blueprints + Send> {
    FakeSite::new(w)
        .blueprints(&Actor::Ours(Scope::Read), Caller::new("items.test"))
        .expect("the blueprints handle opens")
}

/// A handle whose answer to the files question is `fault`.
fn faulty_attachments(w: &World, fault: Fault) -> Box<dyn Blueprints + Send> {
    Faulty::new(FakeSite::new(w))
        .on(Op::Blueprints(BlueprintsOp::Attachments), fault)
        .blueprints(&Actor::Ours(Scope::Read), Caller::new("items.test"))
        .expect("the blueprints handle opens")
}

/// A handle whose first `n` fetches end with `fault`.
fn faulty_fetch(w: &World, n: u32, fault: Fault) -> Box<dyn Blueprints + Send> {
    Faulty::new(FakeSite::new(w))
        .on(Op::Blueprints(BlueprintsOp::Fetch), fault)
        .times(n)
        .blueprints(&Actor::Ours(Scope::Read), Caller::new("items.test"))
        .expect("the blueprints handle opens")
}

/// What an item's .meta.json says.
struct Meta {
    json: Value,
}

impl Meta {
    fn names(&self, key: &str) -> Vec<String> {
        self.json[key]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap().to_string())
            .collect()
    }

    fn reason(&self, name: &str) -> String {
        self.json["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == name)
            .map(|s| s["reason"].as_str().unwrap().to_string())
            .unwrap_or_else(|| panic!("{name} is not left out: {}", self.json))
    }

    fn skipped(&self) -> Vec<String> {
        self.json["skipped"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["reason"].as_str().unwrap().to_string())
            .collect()
    }

    fn bytes(&self) -> i64 {
        self.json["bytes"].as_i64().unwrap()
    }
}

/// Build item `n` on the handle and give its meta and the line for the log.
/// The item carries no time of its own: the store copies it as it copies the
/// rest.
fn built(c: &Case, blues: &mut dyn Blueprints, n: u64, found: &Refs) -> (Meta, String) {
    let item = json!({
        "number": n,
        "title": "Item",
        "url": format!("https://example.org/item/{n}"),
        "author": "alice",
    });
    let page = |_: &Ticket, files: &[File], _: &[Skipped], _: i64| format!("{} files", files.len());
    let (dir, line) = build(&c.store, blues, n, &item, found, "stamp", &page).expect("built");
    let meta = fs::read_to_string(dir.join(".meta.json")).unwrap();
    let json = serde_json::from_str(&meta).unwrap();
    (Meta { json }, line)
}

fn stamped(c: &Case, n: u64) -> bool {
    c.store.work.join(n.to_string()).join(".stamp").exists()
}

fn attach_args(c: &Case) -> Vec<String> {
    fs::read_to_string(c.store.work.join("attach.args"))
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

fn ten_megabytes_an_item_what_does_not_fit_is_left_out_what_still_fits_is_taken() {
    let c = case("big", "", true);
    let w = site(9);
    let (a, b, d) = (
        format!("{F}/51/part1.html"),
        format!("{F}/52/part2.html"),
        format!("{F}/53/part3.html"),
    );
    attach(&w, 9, &a, &vec![b'x'; 6 << 20]);
    attach(&w, 9, &b, &vec![b'x'; 6 << 20]);
    attach(&w, 9, &d, &vec![b'x'; 1 << 20]);
    let (meta, line) = built(&c, handle(&w).as_mut(), 9, &refs(&[&a, &b, &d], Vec::new()));
    assert_eq!(meta.names("files"), ["part1.html", "part3.html"]);
    assert_eq!(
        meta.reason("part2.html"),
        "Over the 10 MB limit of a ticket."
    );
    assert_eq!(line, format!("#9: 2 files, {} bytes, 1 left out", 7 << 20));
    assert!(meta.bytes() <= LIMIT);
}

fn a_download_that_answers_more_than_it_promised_is_still_held_to_the_limit() {
    let c = case("unbounded", "", true);
    let w = site(10);
    let (first, late) = (format!("{F}/61/first.html"), format!("{F}/62/late.html"));
    attach(&w, 10, &first, &vec![b'x'; 9 << 20]);
    attach(&w, 10, &late, &vec![b'x'; 2 << 20]);
    let (meta, _) = built(
        &c,
        handle(&w).as_mut(),
        10,
        &refs(&[&first, &late], Vec::new()),
    );
    assert_eq!(meta.names("files"), ["first.html"]);
    assert_eq!(
        meta.reason("late.html"),
        "Over the 10 MB limit of a ticket."
    );
}

/// A link the site does not list as attached is never fetched: the store
/// asks nothing of it and keeps nothing of it. Two files may still share a
/// name. (The Protolab's shell test, which the T14 port had turned into the
/// fetched-and-cleaned side; #3698 rules that the shell was right.)
fn what_the_site_does_not_list_is_never_fetched_and_two_files_may_share_a_name() {
    let c = case("names", "", true);
    let w = site(11);
    let evil = format!("{F}/71/..%2F..%2Fevil.html");
    let (one, two) = (format!("{F}/72/same.html"), format!("{F}/73/same.html"));
    attach(&w, 11, &one, b"<p>one</p>");
    attach(&w, 11, &two, b"<p>two</p>");
    let (meta, _) = built(
        &c,
        handle(&w).as_mut(),
        11,
        &refs(&[&evil, &one, &two], Vec::new()),
    );
    assert_eq!(meta.names("files"), ["same.html", "2-same.html"]);
    assert_eq!(
        meta.reason("2F..-2Fevil.html"),
        "Not from a host the instance allows."
    );
    let files = c.store.work.join("11/files");
    assert_eq!(
        fs::read_to_string(files.join("2-same.html")).unwrap(),
        "<p>two</p>"
    );
    assert!(!files.join("2F..-2Fevil.html").exists());
    assert!(!files.join("evil.html").exists());
}

/// A name the site gives that would leave the folder is cut to the
/// characters a file name may hold: the bytes come, the name stays inside.
fn a_name_that_would_leave_the_folder_is_cut_and_stays_inside() {
    let c = case("cutname", "", true);
    let w = site(11);
    let evil = format!("{F}/71/..%2F..%2Fevil.html");
    attach(&w, 11, &evil, b"<p>evil</p>");
    let (meta, _) = built(&c, handle(&w).as_mut(), 11, &refs(&[&evil], Vec::new()));
    assert_eq!(meta.names("files"), ["2F..-2Fevil.html"]);
    let files = c.store.work.join("11/files");
    assert_eq!(
        fs::read_to_string(files.join("2F..-2Fevil.html")).unwrap(),
        "<p>evil</p>"
    );
    assert!(!files.join("evil.html").exists());
}

fn a_download_that_fails_for_now_is_tried_again_on_the_next_run() {
    let c = case("retry", "", true);
    let w = site(12);
    let slow = format!("{F}/81/slow.html");
    attach(&w, 12, &slow, b"<p>slow</p>");
    let (meta, _) = built(
        &c,
        faulty_fetch(&w, 1, Fault::Timeout).as_mut(),
        12,
        &refs(&[&slow], Vec::new()),
    );
    assert_eq!(
        meta.reason("slow.html"),
        "Could not be fetched. It is tried again."
    );
    assert!(!stamped(&c, 12));
    let (meta, _) = built(&c, handle(&w).as_mut(), 12, &refs(&[&slow], Vec::new()));
    assert_eq!(meta.names("files"), ["slow.html"]);
    assert!(stamped(&c, 12));
}

/// The site's list could not be read: nothing is fetched, every link is
/// said with its own reason, and the item is built again next run. An
/// unread list is never taken for an empty one.
fn an_unread_list_of_its_files_is_never_taken_for_an_empty_one() {
    let c = case("unread", "", true);
    let w = site(13);
    let (a, b) = (format!("{F}/91/a.html"), format!("{F}/92/b.html"));
    attach(&w, 13, &a, b"<p>a</p>");
    attach(&w, 13, &b, b"<p>b</p>");
    let (meta, _) = built(
        &c,
        faulty_attachments(&w, Fault::Unreachable).as_mut(),
        13,
        &refs(&[&a, &b], Vec::new()),
    );
    let unread = "The site's list of its files could not be read. It is tried again.";
    assert_eq!(meta.reason("a.html"), unread);
    assert_eq!(meta.reason("b.html"), unread);
    assert!(meta.names("files").is_empty());
    assert!(!stamped(&c, 13));
    // The next run asks again, and this time the files come.
    let (meta, _) = built(&c, handle(&w).as_mut(), 13, &refs(&[&a, &b], Vec::new()));
    assert_eq!(meta.names("files"), ["a.html", "b.html"]);
    assert!(stamped(&c, 13));
}

fn an_items_meta_keeps_its_keys_in_the_order_it_always_had() {
    let c = case("meta", "", true);
    let w = site(66);
    let (a, tar) = (format!("{F}/70/a.html"), format!("{F}/71/b.tar"));
    attach(&w, 66, &a, b"<p>a</p>");
    attach(&w, 66, &tar, b"tar");
    built(&c, handle(&w).as_mut(), 66, &refs(&[&a, &tar], Vec::new()));
    let text = fs::read_to_string(c.store.work.join("66/.meta.json")).unwrap();
    // The item's time, which it does not carry here, is the one null.
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[5].ends_with("\": null,"), "{text}");
    lines
        .iter()
        .filter(|l| l.contains("null"))
        .for_each(|l| assert_eq!(*l, lines[5]));
    let rest: Vec<&str> = lines
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != 5)
        .map(|(_, l)| *l)
        .collect();
    assert_eq!(
        rest.join("\n"),
        r#"{
  "number": 66,
  "title": "Item",
  "url": "https://example.org/item/66",
  "author": "alice",
  "files": [
    {
      "name": "a.html",
      "kind": "app",
      "bytes": 8
    }
  ],
  "skipped": [
    {
      "name": "b.tar",
      "reason": "Not a type the host serves."
    }
  ],
  "outside": 0,
  "bytes": 8
}"#
    );
    assert!(text.ends_with("}\n"));
    // A type the host does not serve is never asked for: the fetch of the
    // tar never ran.
    let fresh = site_replay(66, &[(a.as_str(), "<p>a</p>"), (tar.as_str(), "tar")]);
    let counted = Faulty::new(FakeSite::new(&fresh));
    let mut blues = counted
        .blueprints(&Actor::Ours(Scope::Read), Caller::new("items.test"))
        .unwrap();
    built(&c, blues.as_mut(), 66, &refs(&[&a, &tar], Vec::new()));
    assert_eq!(
        counted.calls(Op::Blueprints(BlueprintsOp::Fetch)),
        1,
        "the tar was never asked for"
    );
}

/// A site like `w` for a replay: the same files, a fresh world.
fn site_replay(n: u64, files: &[(&str, &str)]) -> World {
    let w = site(n);
    for (link, bytes) in files {
        attach(&w, n, link, bytes.as_bytes());
    }
    w
}

/// Nothing else is left behind: a built item's folder holds its files, the
/// meta the page was drawn from, the page, and the stamp, and nothing more.
/// (A case of the Protolab's shell test: the pass left no stray files.)
fn an_item_folder_holds_its_files_the_meta_the_page_and_the_stamp_and_nothing_else() {
    let c = case("shape", "", true);
    let w = site(11);
    let a = format!("{F}/73/one.html");
    let b = format!("{F}/74/two.html");
    attach(&w, 11, &a, b"one");
    attach(&w, 11, &b, b"two");
    built(&c, handle(&w).as_mut(), 11, &refs(&[&a, &b], Vec::new()));
    let dir = c.store.work.join("11");
    let mut left: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    left.sort();
    assert_eq!(left, [".meta.json", ".stamp", "files", "index.html"]);
    assert!(dir.join("files/one.html").is_file());
    assert!(dir.join("files/two.html").is_file());
}

/// A file the site names not is a pasted image: the bytes at its head name
/// it. A file the bytes do not name is left out, not stored untyped.
fn a_pasted_image_is_named_by_the_type_its_bytes_answer_with() {
    let c = case("pasted", "", true);
    let w = site(13);
    let shot = "https://github.com/user-attachments/assets/11111111-2222-3333-4444-000000000013";
    attach(&w, 13, shot, b"\x89PNG\r\n\x1a\nPNGDATA");
    let plain = "https://github.com/user-attachments/assets/11111111-2222-3333-4444-000000000014";
    attach(&w, 13, plain, b"just words");
    let (meta, _) = built(
        &c,
        handle(&w).as_mut(),
        13,
        &refs(&[shot, plain], Vec::new()),
    );
    assert_eq!(meta.names("files"), ["image-1.png"]);
    assert_eq!(
        meta.reason("11111111-2222-3333-4444-000000000014"),
        "Not a type the host serves."
    );
}

fn forty_files_an_item_the_one_after_is_left_out() {
    let c = case("count", "", true);
    let w = site(14);
    let links: Vec<String> = (0..41).map(|i| format!("{F}/14{i}/f{i}.txt")).collect();
    for link in &links {
        attach(&w, 14, link, b"x");
    }
    let found: Vec<&str> = links.iter().map(String::as_str).collect();
    let (meta, _) = built(&c, handle(&w).as_mut(), 14, &refs(&found, Vec::new()));
    assert_eq!(meta.names("files").len(), 40);
    assert_eq!(meta.reason("f40.txt"), "More than 40 files.");
}

fn entries(base: &str) -> String {
    json!({"api": 1, "ok": true, "verb": "unpack", "entries": [
        {"name": "index.html", "kind": "app", "bytes": 20},
        {"name": "app.js", "kind": "part", "bytes": 10},
        {"skip": "notes.pdf", "reason": "Not a type the host serves."},
        {"skip": format!("f{base}.txt"), "reason": "More than 3 files."},
    ]})
    .to_string()
}

fn an_attached_zip_is_unpacked_into_a_folder_with_what_is_left_of_the_limits() {
    let c = case("zip", "", true);
    let w = site(15);
    let (first, good) = (format!("{F}/15/first.html"), format!("{F}/16/good.zip"));
    attach(&w, 15, &first, b"<p>first</p>");
    attach(&w, 15, &good, entries("45").as_bytes());
    let (meta, line) = built(
        &c,
        handle(&w).as_mut(),
        15,
        &refs(&[&first, &good], Vec::new()),
    );
    assert_eq!(
        meta.names("files"),
        ["first.html", "good/index.html", "good/app.js"]
    );
    assert_eq!(meta.reason("good/notes.pdf"), "Not a type the host serves.");
    // Its own count of files is said as the item's.
    assert_eq!(meta.reason("good/f45.txt"), "More than 40 files.");
    assert_eq!(line, "#15: 3 files, 42 bytes, 2 left out");
    // The zip has what the first file left of the 10 MB and the 40 files.
    assert_eq!(attach_args(&c), [format!("{} 39", LIMIT - 12)]);
    assert!(!c.store.work.join("15/.part").exists());
    // The zip came through the handle: no curl ran on it.
    assert!(asked(&good).is_empty());
}

fn a_zip_the_host_cannot_read_or_cannot_unpack_is_left_out_with_its_reason() {
    let c = case("badzip", "", true);
    let w = site(17);
    let fake = format!("{F}/17/fake.zip");
    attach(&w, 17, &fake, b"BAD not a zip");
    let (meta, _) = built(&c, handle(&w).as_mut(), 17, &refs(&[&fake], Vec::new()));
    assert_eq!(meta.reason("fake.zip"), "Not a zip the host can read.");
    assert!(!c.store.work.join("17/files/fake").exists());

    let bare = case("noattach", "", false);
    let w = site(18);
    let good = format!("{F}/18/good.zip");
    attach(&w, 18, &good, entries("1").as_bytes());
    let (meta, _) = built(&bare, handle(&w).as_mut(), 18, &refs(&[&good], Vec::new()));
    assert_eq!(meta.reason("good.zip"), "This host cannot unpack a zip.");
}

fn sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut sha = Sha256::new();
    sha.update(bytes);
    sha.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn a_zip_by_address_from_an_allowed_host_with_its_sha256_is_unpacked_as_an_attached_zip() {
    let c = case("byaddress", "files.example.org", true);
    let w = site(19);
    let (first, good) = (format!("{F}/19/first.html"), format!("{X}/19/good.zip"));
    let bytes = entries("1");
    attach(&w, 19, &first, b"<p>first</p>");
    net(&good, bytes.as_bytes());
    let (meta, _) = built(
        &c,
        handle(&w).as_mut(),
        19,
        &refs(&[&first], vec![zip(&good, &sha256(bytes.as_bytes()))]),
    );
    assert_eq!(
        meta.names("files"),
        ["first.html", "good/index.html", "good/app.js"]
    );
    // After the attached files: what is left of the 40 and the 10 MB.
    assert_eq!(attach_args(&c), [format!("{} 39", LIMIT - 12)]);
    // No redirect is left to curl, and no credential rides the road: the
    // args hold no header and nothing stands on its standard input.
    assert_eq!(asked(&good), [format!("{good} -sSf --path-as-is")]);
    assert!(asked_stdin().is_empty(), "a credential rode the road");
}

fn a_zip_by_address_of_another_sha256_is_refused_and_nothing_of_it_kept() {
    let c = case("othersum", "files.example.org", true);
    let w = site(20);
    let good = format!("{X}/20/good.zip");
    net(&good, entries("1").as_bytes());
    let (meta, line) = built(
        &c,
        handle(&w).as_mut(),
        20,
        &refs(&[], vec![zip(&good, &"0".repeat(64))]),
    );
    assert_eq!(meta.reason("good.zip"), "Not the bytes its sha256 names.");
    assert_eq!(line, "#20: 0 files, 0 bytes, 1 left out");
    assert!(attach_args(&c).is_empty());
    assert!(!c.store.work.join("20/.part").exists());
}

fn a_zip_by_address_from_a_host_off_the_list_is_never_asked() {
    let sum = "a".repeat(64);
    for (n, hosts) in [(21, "files.example.org"), (22, "")] {
        let c = case("offlist", hosts, true);
        let w = site(n);
        let other = format!("https://other.example.org/{n}/good.zip");
        let plain = format!("http://files.example.org/p/{n}/good.zip");
        let listed = format!("{X}/{n}/listed.zip");
        let zips = if hosts.is_empty() {
            vec![zip(&listed, &sum)]
        } else {
            vec![zip(&other, &sum), zip(&plain, &sum)]
        };
        let (meta, _) = built(&c, handle(&w).as_mut(), n, &refs(&[], zips));
        let skipped = meta.skipped();
        assert_eq!(skipped.len(), if hosts.is_empty() { 1 } else { 2 });
        for reason in skipped {
            assert_eq!(reason, "Not from a host the instance allows.");
        }
        assert!(asked(&other).is_empty() && asked(&plain).is_empty() && asked(&listed).is_empty());
    }
}

/// A zip the site lists is the site's file: it comes through the handle,
/// and the address of a `Zip:` line that matches a listed file is not
/// handed to curl.
fn a_zip_the_site_lists_comes_through_the_handle_and_not_the_road() {
    let c = case("sitezip", "files.example.org", true);
    let w = site(26);
    let good = format!("{X}/26/good.zip");
    // The site lists the very address the Zip: line names.
    attach(&w, 26, &good, entries("1").as_bytes());
    let (meta, _) = built(
        &c,
        handle(&w).as_mut(),
        26,
        &refs(&[], vec![zip(&good, &sha256(entries("1").as_bytes()))]),
    );
    assert_eq!(meta.names("files"), ["good/index.html", "good/app.js"]);
    assert!(
        asked(&good).is_empty(),
        "curl was asked for the site's file"
    );
}

fn a_zip_by_address_follows_a_redirect_on_the_listed_hosts_and_nowhere_else() {
    let c = case("moved", "files.example.org", true);
    let w = site(23);
    let bytes = entries("1");
    let sum = sha256(bytes.as_bytes());
    let (good, there) = (format!("{X}/23/good.zip"), format!("{X}/23/moved/good.zip"));
    let (away, evil) = (
        format!("{X}/23/away.zip"),
        "https://evil.example/23/good.zip".to_string(),
    );
    mark(&good, "moved", &there);
    net(&there, bytes.as_bytes());
    mark(&away, "moved", &evil);
    net(&evil, bytes.as_bytes());
    let (meta, _) = built(
        &c,
        handle(&w).as_mut(),
        23,
        &refs(&[], vec![zip(&good, &sum), zip(&away, &sum)]),
    );
    assert_eq!(meta.names("files"), ["good/index.html", "good/app.js"]);
    assert_eq!(
        meta.reason("away.zip"),
        "Sent on to an address the instance does not allow."
    );
    assert_eq!(asked(&there).len(), 1);
    assert!(asked(&evil).is_empty());
}

fn a_zip_by_address_that_fails_for_now_is_tried_again_on_the_next_run() {
    let c = case("ziplater", "files.example.org", true);
    let w = site(24);
    let bytes = entries("1");
    let good = format!("{X}/24/good.zip");
    net(&good, bytes.as_bytes());
    mark(&good, "rc", "7");
    let found = refs(&[], vec![zip(&good, &sha256(bytes.as_bytes()))]);
    let (meta, _) = built(&c, handle(&w).as_mut(), 24, &found);
    assert_eq!(
        meta.reason("good.zip"),
        "Could not be fetched. It is tried again."
    );
    assert!(!stamped(&c, 24));
    unmark(&good, "rc");
    let (meta, _) = built(&c, handle(&w).as_mut(), 24, &found);
    assert_eq!(meta.names("files"), ["good/index.html", "good/app.js"]);
    assert!(stamped(&c, 24));
}

fn a_zip_line_of_another_form_is_left_out_and_said() {
    let c = case("notamark", "files.example.org", true);
    let w = site(25);
    let (meta, _) = built(
        &c,
        handle(&w).as_mut(),
        25,
        &refs(
            &[],
            vec![Err(format!("{X}/25/good.zip")), Err(String::new())],
        ),
    );
    let not_a_mark = "Not a zip and its sha256: the line is Zip:, the address and sha256: with 64 lower-case hex digits.";
    assert_eq!(meta.reason("good.zip"), not_a_mark);
    assert_eq!(meta.reason("Zip:"), not_a_mark);
    assert!(asked(&format!("{X}/25/")).is_empty());
}

#[test]
fn the_store() {
    let _stubs = made();
    let cases: [fn(); 19] = [
        ten_megabytes_an_item_what_does_not_fit_is_left_out_what_still_fits_is_taken,
        a_download_that_answers_more_than_it_promised_is_still_held_to_the_limit,
        what_the_site_does_not_list_is_never_fetched_and_two_files_may_share_a_name,
        a_name_that_would_leave_the_folder_is_cut_and_stays_inside,
        a_download_that_fails_for_now_is_tried_again_on_the_next_run,
        an_unread_list_of_its_files_is_never_taken_for_an_empty_one,
        an_items_meta_keeps_its_keys_in_the_order_it_always_had,
        an_item_folder_holds_its_files_the_meta_the_page_and_the_stamp_and_nothing_else,
        a_pasted_image_is_named_by_the_type_its_bytes_answer_with,
        forty_files_an_item_the_one_after_is_left_out,
        an_attached_zip_is_unpacked_into_a_folder_with_what_is_left_of_the_limits,
        a_zip_the_host_cannot_read_or_cannot_unpack_is_left_out_with_its_reason,
        a_zip_by_address_from_an_allowed_host_with_its_sha256_is_unpacked_as_an_attached_zip,
        a_zip_by_address_of_another_sha256_is_refused_and_nothing_of_it_kept,
        a_zip_by_address_from_a_host_off_the_list_is_never_asked,
        a_zip_the_site_lists_comes_through_the_handle_and_not_the_road,
        a_zip_by_address_follows_a_redirect_on_the_listed_hosts_and_nowhere_else,
        a_zip_by_address_that_fails_for_now_is_tried_again_on_the_next_run,
        a_zip_line_of_another_form_is_left_out_and_said,
    ];
    for case in cases {
        case();
    }
}
