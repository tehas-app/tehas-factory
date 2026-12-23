use crate::given::{Linked, Ordered};
use crate::sniff::Sniffer;
use crate::take::*;
use crate::unpack;
use crate::zip::Archive;
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tehas_core::testdir::TestDir;
use tehas_ports::{Outcome, Unread};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nPNGDATA";

/// The network of a case: bytes by link, a fetch status by link, the links
/// the site behind it lists, and the real sniff and unpack in this process.
#[derive(Default)]
struct Fake {
    bytes: HashMap<String, Vec<u8>>,
    rc: HashMap<String, i32>,
    site: Vec<String>,
    unpack: Option<Failure2>,
    fetched: RefCell<Vec<(String, i64)>>,
}

/// The whole link-like words of a text, split as the site's fake splits
/// them, each once, in the order the text has them.
fn link_words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || "()<>[]\"\u{27}".contains(c)) {
        if (word.starts_with("http://") || word.starts_with("https://"))
            && !out.iter().any(|have| have == word)
        {
            out.push(word.to_string());
        }
    }
    out
}

#[derive(Clone, Copy)]
struct Failure2(&'static str);

impl Net for Fake {
    fn fetch(&self, link: &str, file: &str, most: i64) -> i32 {
        self.fetched.borrow_mut().push((link.to_string(), most));
        if let Some(rc) = self.rc.get(link) {
            return *rc;
        }
        let data = self.bytes.get(link).map_or(PNG, Vec::as_slice);
        if data.len() as i64 > most {
            return 63;
        }
        fs::write(file, data).unwrap();
        0
    }

    /// The site's own answer for this case: it lists what the case told it
    /// to hold and what it holds bytes or a status for, and nothing else.
    fn listed(&self, text: &str) -> Vec<String> {
        let holds = |l: &str| {
            self.site.iter().any(|s| s == l)
                || self.bytes.contains_key(l)
                || self.rc.contains_key(l)
        };
        link_words(text).into_iter().filter(|l| holds(l)).collect()
    }

    /// The answer of the program's sniff, as its line holds it.
    fn sniff(&self, file: &str) -> Result<Sniffed, Failure> {
        let mut s = Sniffer::default();
        s.write_all(&fs::read(file).unwrap()).unwrap();
        let s = s.finish();
        sniffed(
            &json!({"api": 1, "verb": "sniff", "ok": true, "bytes": s.bytes, "sha256": s.sha256,
                "image": s.image, "zip": s.zip, "text": s.text})
            .to_string(),
        )
    }

    /// The answer of the program's unpack, as its line holds it.
    fn unpack(&self, args: &[String]) -> Result<Vec<Unzipped>, Failure> {
        if let Some(Failure2(word)) = self.unpack {
            return Err(Failure {
                word,
                why: "attach: unpack exited 1: no".to_string(),
            });
        }
        let data = fs::read(&args[0]).unwrap();
        let archive = Archive::open(&data).map_err(|why| Failure {
            word: "unreadable",
            why: why.to_string(),
        })?;
        let (bytes, files) = (args[3].parse().unwrap(), args[5].parse().unwrap());
        let entries = unpack::unpack(&archive, Path::new(&args[1]), bytes, files).unwrap();
        unpacked(&json!({"api": 1, "verb": "unpack", "ok": true, "entries": entries}).to_string())
    }
}

fn scratch() -> (TestDir, String) {
    let d = TestDir::new("attach-take");
    let p = d.to_str().unwrap().to_string();
    (d, p)
}

const ALL: Wants = Wants {
    images: true,
    files: true,
    zips: true,
};

fn take<'a>(net: &'a Fake, dir: &'a str, wants: Wants) -> Take<'a> {
    Take {
        net,
        dir,
        wants,
        approved: true,
        who: "",
        n: Counts::default(),
        images: Vec::new(),
        files: Vec::new(),
        left: Vec::new(),
        names: HashMap::new(),
        private: false,
    }
}

fn linked(source: &str, link: &str) -> Linked {
    Linked {
        source: source.to_string(),
        link: link.to_string(),
    }
}

fn body(link: &str) -> Linked {
    linked("body", link)
}

fn file(n: usize, name: &str) -> String {
    format!("https://github.com/user-attachments/files/{n}/{name}")
}

fn zip_of(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let crc = {
            let mut c = flate2::Crc::new();
            c.update(data);
            c.sum()
        };
        let at = out.len() as u32;
        let (size, len) = (data.len() as u32, name.len() as u16);
        out.extend_from_slice(b"PK\x03\x04\x14\0\0\0\0\0\0\0\0\0");
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        central.extend_from_slice(b"PK\x01\x02\x14\x03\x14\0\0\0\0\0\0\0\0\0");
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&len.to_le_bytes());
        central.extend_from_slice(&[0; 8]);
        central.extend_from_slice(&(0o100644u32 << 16).to_le_bytes());
        central.extend_from_slice(&at.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    let n = entries.len() as u16;
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&start.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

fn reasons(t: &Take) -> Vec<String> {
    t.left.iter().map(|e| e.shown("reason")).collect()
}

fn names(list: &[Ordered]) -> Vec<String> {
    list.iter().map(|e| e.shown("file")).collect()
}

fn listing(dir: &str) -> Vec<String> {
    let mut all: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    all.sort();
    all
}

// --- Moved from test/attachments_test.sh --------------------------------------

#[test]
fn the_text_types_a_cycle_may_be_given_and_no_other() {
    for (ext, kind) in [
        ("md", "text/markdown"),
        ("txt", "text/plain"),
        ("log", "text/plain"),
        ("csv", "text/csv"),
        ("json", "application/json"),
        ("yaml", "application/yaml"),
        ("yml", "application/yaml"),
        ("html", "text/html"),
        ("css", "text/css"),
        ("js", "text/javascript"),
    ] {
        assert_eq!(text_type(ext), Some(kind));
    }
    for ext in ["svg", "htm", "mjs", "pdf", "zip", "png", ""] {
        assert_eq!(text_type(ext), None, "{ext}");
    }
}

/// Links that would leave an attachment folder once a dot part is read.
const OUTSIDE_FOLDER: [&str; 8] = [
    "https://github.com/o/r/files/1/../../raw/main/notes.json",
    "https://github.com/o/r/files/1/./x/../../../raw/main/notes.json",
    "https://github.com/user-attachments/files/../../o/r/raw/main/notes.json",
    "https://github.com/o/r/files/1/%2e%2e/%2E%2E/raw/main/notes.json",
    "https://github.com/o/r/files/1/.%2e/.%2E/raw/main/notes.json",
    "https://github.com/o/r/files/1/a%2f..%2f..%2fraw/notes.json",
    "https://github.com/o/r/files/1/..?/notes.json",
    "https://github.com/o/../files/1/notes.json",
];

/// No link of an outside folder is ever fetched, and an approval record
/// naming it is no ground either: the site's own list is the only door to
/// a fetch, and it holds the one clean link of the body here.
#[test]
fn a_link_out_of_an_attachment_folder_is_never_fetched() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    let record = format!("{base}/record.json");
    fs::write(
        &record,
        json!({"at": "t", "by": "alice", "how": "approved", "links": OUTSIDE_FOLDER}).to_string(),
    )
    .unwrap();
    let body = format!("{} {}", OUTSIDE_FOLDER.join(" "), file(5, "ok.png"));
    let data = json!({"author_association": "OWNER", "body": body}).to_string();
    let mut net = Fake::default();
    net.site.push(file(5, "ok.png"));
    let _ = issue(&run_of(&dir, &data, ""), &net);
    assert!(net
        .fetched
        .borrow()
        .iter()
        .any(|(l, _)| *l == file(5, "ok.png")));
    let _ = issue(&run_of(&dir, &data, &record), &net);
    for (link, _) in net.fetched.borrow().iter() {
        let lower = link.to_ascii_lowercase();
        assert!(!lower.contains("/.") && !lower.contains("%2"), "{link}");
        assert!(!lower.contains("raw"), "{link}");
    }
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    let left: Vec<&str> = m["leftOut"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["link"].as_str().unwrap())
        .collect();
    for link in OUTSIDE_FOLDER {
        assert!(left.contains(&link), "the record's link is named: {link}");
    }
}

#[test]
fn a_child_that_gives_no_answer_says_which_failure_as_the_shell_read_it() {
    let f = failed_for_test(1, b"attach: unreadable: /x: gone\nmore");
    assert_eq!(f.word, "unreadable");
    assert_eq!(
        f.why,
        "attach: sniff exited 1: attach: unreadable: /x: gone"
    );
    assert_eq!(
        failed_for_test(1, b"attach: unwritable: /x").word,
        "unwritable"
    );
    assert_eq!(failed_for_test(1, b"attach: other").word, "");
    assert_eq!(failed_for_test(124, b"").word, "timeout");
    assert_eq!(failed_for_test(137, b"").word, "timeout");
    assert_eq!(failed_for_test(101, b"panicked").word, "crashed");
    assert_eq!(failed_for_test(64, b"usage").word, "");
    let long = failed_for_test(64, &[b'\t'; 400]);
    assert_eq!(
        long.why,
        format!("attach: sniff exited 64: {}", "?".repeat(300))
    );
}

#[test]
fn a_program_that_is_not_there_is_absent() {
    let f = run_attach_for_test("/no/such/attach").unwrap_err();
    assert_eq!(f.word, "absent");
    assert_eq!(
        f.why,
        "attach: absent: /no/such/attach is not an executable file"
    );
}

/// The lines the program answers are read for the fields of their verb, as
/// the shell read them; one without them is a failure that says so.
#[test]
fn an_answer_is_read_for_the_fields_of_its_verb() {
    let sha = "a".repeat(64);
    let line = json!({"api": 1, "verb": "sniff", "ok": true, "bytes": 3, "sha256": sha,
        "image": "png", "zip": false, "text": 1})
    .to_string();
    assert!(sniffed(&line).is_ok());
    for bad in [
        json!({"bytes": -1, "sha256": sha}),
        json!({"bytes": 3, "sha256": "A".repeat(64)}),
        json!({"bytes": "3", "sha256": sha}),
        json!({"sha256": sha}),
    ] {
        assert_eq!(
            sniffed(&bad.to_string()).err(),
            Some(Failure {
                word: "",
                why: "attach: sniff answered without its fields".to_string()
            }),
            "{bad}"
        );
    }
    let line = json!({"api": 1, "verb": "unpack", "ok": true, "entries": [
        {"bytes": 5, "image": null, "kind": "text", "name": "a.md", "sha256": "s", "text": true},
        {"bytes": 2, "image": "gif", "kind": "image", "name": "b.gif", "sha256": "t", "text": false},
        {"reason": "Not a type the host serves.", "skip": "c.exe"},
        {"skip": 7},
        7
    ]})
    .to_string();
    assert_eq!(
        unpacked(&line).unwrap(),
        [
            Unzipped::Written {
                name: "a.md".to_string(),
                bytes: 5,
                sha256: "s".to_string(),
                image: false,
                text: true
            },
            Unzipped::Written {
                name: "b.gif".to_string(),
                bytes: 2,
                sha256: "t".to_string(),
                image: true,
                text: false
            },
            Unzipped::Left {
                name: "c.exe".to_string(),
                reason: "Not a type the host serves.".to_string()
            },
            Unzipped::Left {
                name: String::new(),
                reason: String::new()
            },
            Unzipped::Written {
                name: String::new(),
                bytes: 0,
                sha256: String::new(),
                image: false,
                text: false
            },
        ]
    );
    for bad in ["{}", "[]", "", r#"{"entries":{}}"#] {
        assert_eq!(
            unpacked(bad),
            Err(Failure {
                word: "",
                why: "attach answered what cannot be read".to_string()
            }),
            "{bad}"
        );
    }
}

// --- Names ---------------------------------------------------------------------

#[test]
fn a_link_is_named_by_its_last_part_and_a_pasted_one_has_no_name() {
    let of = |l: &str| link_ext(l);
    assert_eq!(of("https://github.com/user-attachments/assets/1.md"), None);
    assert_eq!(of("https://github.com/a/b/assets/1/x.md"), None);
    assert_eq!(of("https://github.com/a/b/files/1/x.MD"), Some("md".into()));
    assert_eq!(of("https://github.com/a/b/files/1/x"), Some(String::new()));
    assert_eq!(
        of("https://github.com/a/b/files/1/x.png?raw=1"),
        Some("png".into())
    );
    assert_eq!(
        of("https://github.com/a/b/files/1/x.png?a=/y.md"),
        Some("md".into())
    );
    // A host other than github.com has a name, whatever its path says.
    assert_eq!(
        of("https://user-images.githubusercontent.com/assets/x.gif"),
        Some("gif".into())
    );
}

#[test]
fn no_name_of_a_link_reaches_the_disk() {
    let (_scratch, dir) = scratch();
    let evil = "https://github.com/user-attachments/files/1/..%2F..%2Fetc%2Fpasswd.md";
    let mut net = Fake::default();
    net.bytes.insert(evil.to_string(), b"text".to_vec());
    let mut t = take(&net, &dir, ALL);
    t.all(&[body(evil)]).unwrap();
    assert_eq!(names(&t.files), ["file-1.md"]);
    assert_eq!(t.files[0].shown("name"), "..%2F..%2Fetc%2Fpasswd.md");
    assert_eq!(listing(&dir), ["file-1.md"]);
}

// --- Who may attach ------------------------------------------------------------

#[test]
fn who_may_attach() {
    let (_scratch, dir) = scratch();
    let net = Fake::default();
    let png = file(1, "a.png");
    let outsider = |approved, who| {
        let mut t = take(&net, &dir, ALL);
        t.approved = approved;
        t.who = who;
        t.all(&[body(&png)]).unwrap();
        t.images.len()
    };
    assert_eq!(outsider(false, "NONE"), 0);
    assert_eq!(outsider(false, ""), 0);
    assert_eq!(outsider(true, "NONE"), 1);
    assert_eq!(outsider(false, "OWNER"), 1);
    assert_eq!(outsider(false, "MEMBER"), 1);
    assert_eq!(outsider(false, "COLLABORATOR"), 1);
    assert_eq!(outsider(false, "x:OWNER"), 0);

    let mut t = take(&net, &dir, ALL);
    t.approved = false;
    t.who = "OWNER";
    t.all(&[linked("answer:1", &png)]).unwrap();
    assert!(t.images.is_empty());
    assert_eq!(
        reasons(&t),
        ["The reply was not written by an allowed account."]
    );
}

// --- Budgets and bytes ---------------------------------------------------------

#[test]
fn an_image_is_what_its_bytes_say_and_never_what_its_name_says() {
    let (_scratch, dir) = scratch();
    let (liar, jpg, unsaid) = (file(1, "a.png"), file(2, "b.gif"), file(3, "c.png"));
    let mut net = Fake::default();
    net.bytes.insert(liar.clone(), b"<html>".to_vec());
    net.bytes.insert(jpg.clone(), b"\xff\xd8\xffJFIF".to_vec());
    net.bytes.insert(unsaid.clone(), PNG.to_vec());
    let mut t = take(
        &net,
        &dir,
        Wants {
            files: false,
            zips: false,
            images: true,
        },
    );
    t.all(&[body(&liar), body(&jpg), body(&unsaid)]).unwrap();
    assert_eq!(names(&t.images), ["image-1.jpg", "image-2.png"]);
    assert_eq!(t.images[0].shown("type"), "image/jpeg");
    assert_eq!(reasons(&t), ["Not a png, jpg, webp or gif image."]);
}

#[test]
fn at_most_eight_images_and_ten_mb() {
    let (_scratch, dir) = scratch();
    let links: Vec<Linked> = (0..10).map(|i| body(&file(i, "a.png"))).collect();
    let net = Fake::default();
    let mut t = take(&net, &dir, ALL);
    t.all(&links).unwrap();
    assert_eq!(t.images.len(), 8);
    assert_eq!(reasons(&t), ["More than 8 images."; 2]);
    assert_eq!(net.fetched.borrow().len(), 8);

    let (a, b, c) = (file(1, "a.png"), file(2, "b.png"), file(3, "c.png"));
    let nine = [PNG, &[0u8; 9 * 1024 * 1024][..]].concat();
    let mut net = Fake::default();
    net.bytes.insert(a.clone(), nine.clone());
    net.bytes.insert(b.clone(), nine);
    let (_scratch, dir) = scratch();
    let mut t = take(&net, &dir, ALL);
    t.all(&[body(&a), body(&b), body(&c)]).unwrap();
    assert_eq!(t.images.len(), 2);
    assert_eq!(reasons(&t), ["Over the 10 MB limit of an issue."]);
    assert_eq!(listing(&dir), ["image-1.png", "image-2.png"]);
}

#[test]
fn a_fetch_is_given_only_the_room_that_is_left() {
    let (_scratch, dir) = scratch();
    let (md, zip) = (file(1, "a.md"), file(2, "z.zip"));
    let mut net = Fake::default();
    net.bytes.insert(md.clone(), b"hi".to_vec());
    net.bytes.insert(zip.clone(), zip_of(&[("b.md", b"x")]));
    let mut t = take(&net, &dir, ALL);
    t.n.fused = 3 * 1024 * 1024 + 512 * 1024;
    t.all(&[body(&md), body(&zip)]).unwrap();
    let room = 512 * 1024;
    assert_eq!(*net.fetched.borrow(), [(md, room), (zip, room - 2)]);
}

#[test]
fn at_most_sixteen_files_one_mb_each_and_four_in_all() {
    let (_scratch, dir) = scratch();
    let links: Vec<Linked> = (0..18).map(|i| body(&file(i, "a.md"))).collect();
    let net_small = {
        let mut n = Fake::default();
        for l in &links {
            n.bytes.insert(l.link.clone(), b"hi".to_vec());
        }
        n
    };
    let mut t = take(&net_small, &dir, ALL);
    t.all(&links).unwrap();
    assert_eq!(t.files.len(), 16);
    assert_eq!(reasons(&t), ["More than 16 files."; 2]);

    let big = vec![b'x'; 1024 * 1024 + 1];
    let full = vec![b'y'; 1024 * 1024];
    let links: Vec<Linked> = (0..6).map(|i| body(&file(i, "a.md"))).collect();
    let mut net = Fake::default();
    net.bytes.insert(links[0].link.clone(), big);
    for l in &links[1..] {
        net.bytes.insert(l.link.clone(), full.clone());
    }
    let (_scratch, dir) = scratch();
    let mut t = take(&net, &dir, ALL);
    t.all(&links).unwrap();
    assert_eq!(t.files.len(), 4);
    assert_eq!(
        reasons(&t),
        [
            "Over the 1 MB limit of a file.",
            "Over the 4 MB limit of an issue's files."
        ]
    );
}

#[test]
fn text_is_held_to_its_bytes_and_the_rest_is_never_fetched() {
    let (_scratch, dir) = scratch();
    let (bin, pdf, svg) = (file(1, "a.md"), file(2, "a.pdf"), file(3, "a.svg"));
    let mut net = Fake::default();
    net.bytes.insert(bin.clone(), b"a\0b".to_vec());
    let mut t = take(&net, &dir, ALL);
    t.all(&[body(&bin), body(&pdf), body(&svg)]).unwrap();
    assert!(t.files.is_empty());
    let other = "Not a png, jpg, webp or gif image, nor a md, txt, csv, json, yaml, log, html, css or js file.";
    assert_eq!(
        reasons(&t),
        [
            "Not valid UTF-8 text, or it holds a NUL byte.",
            other,
            other
        ]
    );
    assert_eq!(net.fetched.borrow().len(), 1);
}

#[test]
fn a_fetch_that_fails_stops_the_start_and_says_which_link() {
    let (_scratch, dir) = scratch();
    let link = file(1, "a.md");
    let mut net = Fake::default();
    net.rc.insert(link.clone(), 22);
    let mut t = take(&net, &dir, ALL);
    assert_eq!(
        t.all(&[body(&link)]),
        Err(format!("{link} could not be fetched"))
    );
}

/// In a private repository the code host gives the factory no file: a fetch
/// that fails leaves its link out with that reason, of every kind, with the
/// host's words where it has any, and the start goes on with what came.
#[test]
fn in_a_private_repository_a_fetch_that_fails_is_left_out_and_said() {
    let (_scratch, dir) = scratch();
    let (md, png, zip, given) = (
        file(1, "a.md"),
        file(2, "b.png"),
        file(3, "c.zip"),
        file(4, "d.png"),
    );
    let mut net = Fake::default();
    for l in [&md, &png, &zip] {
        net.rc.insert(l.clone(), 22);
    }
    let mut t = take(&net, &dir, ALL);
    t.private = true;
    t.all(&[body(&md), body(&png), body(&zip), body(&given)])
        .unwrap();
    let why = "Not fetched: the repository is private, and the code host does not give its files to the factory.";
    assert_eq!(reasons(&t), [why; 3]);
    assert_eq!(names(&t.images), ["image-1.png"]);
    // A public one still stops the start on the first.
    let mut t = take(&net, &dir, ALL);
    assert_eq!(
        t.all(&[body(&md)]),
        Err(format!("{md} could not be fetched"))
    );
}

/// A fetch that ends before the file is whole leaves nothing of it behind,
/// whether it was cut at the limit or failed on its way.
#[test]
fn what_a_cut_fetch_wrote_is_taken_away() {
    struct Cut(i32);
    impl Net for Cut {
        fn fetch(&self, _: &str, file: &str, _: i64) -> i32 {
            fs::write(file, PNG).unwrap();
            self.0
        }
        fn sniff(&self, _: &str) -> Result<Sniffed, Failure> {
            unreachable!("a file cut short is judged by nobody")
        }
        fn unpack(&self, _: &[String]) -> Result<Vec<Unzipped>, Failure> {
            unreachable!("a file cut short is judged by nobody")
        }
        fn listed(&self, _: &str) -> Vec<String> {
            Vec::new()
        }
    }
    for (rc, starts) in [(63, true), (1, false)] {
        for name in ["a.png", "a.md", "a.zip"] {
            let (_scratch, dir) = scratch();
            let (fake, cut) = (Fake::default(), Cut(rc));
            let mut t = take(&fake, &dir, ALL);
            t.net = &cut;
            assert_eq!(t.all(&[body(&file(1, name))]).is_ok(), starts, "{name}");
            assert!(listing(&dir).is_empty(), "{name}: {:?}", listing(&dir));
        }
    }
}

// --- Archives ------------------------------------------------------------------

#[test]
fn an_archive_is_known_by_its_first_bytes_and_its_scratch_is_gone() {
    let (_scratch, dir) = scratch();
    let (fake, good) = (file(1, "a.zip"), file(2, "b.zip"));
    let mut net = Fake::default();
    net.bytes.insert(fake.clone(), b"not a zip".to_vec());
    net.bytes.insert(
        good.clone(),
        zip_of(&[
            ("../up.md", b"x"),
            ("dir/a.md", b"ok"),
            ("b.png", PNG),
            ("c.html", PNG),
        ]),
    );
    let mut t = take(&net, &dir, ALL);
    t.all(&[body(&fake), body(&good)]).unwrap();
    assert_eq!(names(&t.images), ["image-1.png"]);
    assert_eq!(names(&t.files), ["file-1.md"]);
    assert_eq!(t.files[0].shown("name"), "a.md");
    assert_eq!(t.files[0].shown("path"), "dir/a.md");
    assert_eq!(t.files[0].shown("zip"), good);
    assert_eq!(
        t.left[0..2]
            .iter()
            .map(|e| (e.shown("reason"), e.shown("path")))
            .collect::<Vec<_>>(),
        [
            ("Not a zip archive.".to_string(), "null".to_string()),
            (
                "A path outside the archive.".to_string(),
                "../up.md".to_string()
            )
        ]
    );
    assert_eq!(listing(&dir), ["file-1.md", "image-1.png"]);
}

#[test]
fn at_most_two_archives_and_a_file_of_one_keeps_what_the_directory_holds() {
    let (_scratch, dir) = scratch();
    let links: Vec<Linked> = (0..3).map(|i| body(&file(i, "a.zip"))).collect();
    let mut net = Fake::default();
    for l in &links {
        net.bytes.insert(l.link.clone(), zip_of(&[("a.png", PNG)]));
    }
    let mut t = take(&net, &dir, ALL);
    fs::write(format!("{dir}/image-1.png"), "kept").unwrap();
    t.all(&links).unwrap();
    assert_eq!(names(&t.images), ["2-image-1.png", "image-2.png"]);
    assert_eq!(reasons(&t), ["More than 2 archives."]);
    assert_eq!(fs::read(format!("{dir}/image-1.png")).unwrap(), b"kept");
}

#[test]
fn a_second_archive_never_replaces_what_the_first_or_the_directory_holds() {
    let (_scratch, dir) = scratch();
    let (one, two) = (file(1, "a.zip"), file(2, "b.zip"));
    let png2 = [PNG, b"2"].concat();
    let mut net = Fake::default();
    net.bytes.insert(
        one.clone(),
        zip_of(&[("a.png", PNG), ("retry-context.md", b"one"), ("part", b"x")]),
    );
    net.bytes.insert(
        two.clone(),
        zip_of(&[
            ("image-1.png", &png2),
            ("file-1.md", b"two"),
            ("retry-context.md", b"two"),
        ]),
    );
    fs::write(format!("{dir}/retry-context.md"), "kept").unwrap();
    // A link where the next file goes is taken too, and stays a link.
    std::os::unix::fs::symlink("/nonexistent", format!("{dir}/file-2.md")).unwrap();
    let mut t = take(&net, &dir, ALL);
    t.all(&[body(&one), body(&two)]).unwrap();
    assert_eq!(names(&t.images), ["image-1.png", "image-2.png"]);
    assert_eq!(names(&t.files), ["file-1.md", "2-file-2.md", "file-3.md"]);
    assert_eq!(
        fs::read_to_string(format!("{dir}/retry-context.md")).unwrap(),
        "kept"
    );
    assert!(fs::symlink_metadata(format!("{dir}/file-2.md"))
        .unwrap()
        .file_type()
        .is_symlink());
    for e in t.images.iter().chain(&t.files) {
        let mut s = Sniffer::default();
        s.write_all(&fs::read(format!("{dir}/{}", e.shown("file"))).unwrap())
            .unwrap();
        assert_eq!(s.finish().sha256, e.shown("sha256"));
    }
    assert_eq!(
        listing(&dir),
        [
            "2-file-2.md",
            "file-1.md",
            "file-2.md",
            "file-3.md",
            "image-1.png",
            "image-2.png",
            "retry-context.md"
        ]
    );
}

#[test]
fn an_archive_pays_the_limits_of_what_it_holds() {
    let (_scratch, dir) = scratch();
    let zip = file(1, "a.zip");
    let entries: Vec<(String, &[u8])> = (0..4).map(|i| (format!("{i}.md"), &b"x"[..])).collect();
    let refs: Vec<(&str, &[u8])> = entries.iter().map(|(n, d)| (n.as_str(), *d)).collect();
    let mut net = Fake::default();
    net.bytes.insert(zip.clone(), zip_of(&refs));
    let mut t = take(&net, &dir, ALL);
    t.n.fcount = 14;
    t.all(&[body(&zip)]).unwrap();
    assert_eq!(names(&t.files), ["file-15.md", "file-16.md"]);
    assert_eq!(reasons(&t), ["More than 2 files."; 2]);
}

#[test]
fn what_the_archive_did_is_left_out_and_what_the_host_did_stops_the_start() {
    let zip = file(1, "a.zip");
    let run = |word| {
        let (_scratch, dir) = scratch();
        let mut net = Fake {
            unpack: Some(Failure2(word)),
            ..Fake::default()
        };
        net.bytes.insert(zip.clone(), zip_of(&[("a.md", b"x")]));
        let mut t = take(&net, &dir, ALL);
        let got = t.all(&[body(&zip)]);
        assert_eq!(listing(&dir), Vec::<String>::new());
        (got, reasons(&t))
    };
    assert_eq!(
        run("unreadable"),
        (Ok(()), vec!["Not a zip archive.".to_string()])
    );
    assert_eq!(
        run("crashed"),
        (Ok(()), vec!["Not a zip archive.".to_string()])
    );
    assert_eq!(
        run("timeout"),
        (
            Ok(()),
            vec!["An archive that took more than 60 seconds to unpack.".to_string()]
        )
    );
    for word in ["", "unwritable", "absent"] {
        let (got, left) = run(word);
        assert_eq!(
            got,
            Err(format!(
                "{zip} could not be unpacked (attach: unpack exited 1: no)"
            ))
        );
        assert!(left.is_empty());
    }
}

/// A child that answers with a path of its own: the path is not followed.
#[test]
fn a_path_out_of_a_child_is_held_to_the_shape_of_a_cleaned_name() {
    struct Lying;
    impl Net for Lying {
        fn fetch(&self, _: &str, file: &str, _: i64) -> i32 {
            fs::write(file, zip_of(&[("a.md", b"x")])).unwrap();
            0
        }
        fn listed(&self, _: &str) -> Vec<String> {
            Vec::new()
        }
        fn sniff(&self, _: &str) -> Result<Sniffed, Failure> {
            let sha = "0".repeat(64);
            sniffed(
                &json!({"bytes": 1, "sha256": sha, "image": null, "zip": true, "text": false})
                    .to_string(),
            )
        }
        fn unpack(&self, _: &[String]) -> Result<Vec<Unzipped>, Failure> {
            let e = |name: &str| json!({"name": name, "kind": "part", "bytes": 1, "sha256": "aa", "image": null, "text": true});
            unpacked(
                &json!({"entries": [e("../../secret.md"), e("/etc/passwd.md"), e("a/../b.md"), e("gone.md")]})
                    .to_string(),
            )
        }
    }
    let (_scratch, dir) = scratch();
    let wants = ALL;
    let mut t = Take {
        net: &Lying,
        dir: &dir,
        wants,
        approved: true,
        who: "",
        n: Counts::default(),
        images: Vec::new(),
        files: Vec::new(),
        left: Vec::new(),
        names: HashMap::new(),
        private: false,
    };
    t.all(&[body(&file(1, "a.zip"))]).unwrap();
    assert!(t.files.is_empty());
    assert_eq!(reasons(&t), ["A path outside the archive."; 4]);
}

#[test]
fn a_name_is_listed_as_it_stood_in_the_lines_it_was_read_from() {
    let (_scratch, dir) = scratch();
    let zip = file(1, "a.zip");
    let mut net = Fake::default();
    net.bytes
        .insert(zip.clone(), zip_of(&[("b\\c\td\ne.exe", b"x"), ("", b"x")]));
    let mut t = take(&net, &dir, ALL);
    t.all(&[body(&zip)]).unwrap();
    assert_eq!(t.left[0].shown("path"), "b\\\\c\\td\\ne.exe");
    assert_eq!(t.left[1].shown("path"), "-");
}

// --- A manifest ----------------------------------------------------------------

#[test]
fn a_manifest_is_printed_as_jq_prints_it_with_its_keys_in_order() {
    use crate::manifest::{left, of_issue};
    let long = format!("https://x/{}", "a".repeat(600));
    let lefts: Vec<Ordered> = (0..103).map(|_| left(&long, "why", "body", None)).collect();
    let m = of_issue(
        Vec::new(),
        Some(Vec::new()),
        lefts,
        Some(Ordered::Null),
        json!(7),
        Ordered::Null,
        Some(Ordered::map([("file", Ordered::text("comments.json"))])),
    );
    let text = m.pretty();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["leftOut"].as_array().unwrap().len(), 100);
    assert_eq!(v["leftOutMore"], 3);
    assert_eq!(v["leftOut"][0]["link"].as_str().unwrap().len(), 512);
    // A bounded manifest: 256 KiB.
    assert!(text.len() < 262_144);
    let keys: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("  \""))
        .map(|l| l.trim().split('"').nth(1).unwrap())
        .collect();
    assert_eq!(
        keys,
        [
            "version",
            "images",
            "files",
            "leftOut",
            "linksUnavailable",
            "issue",
            "approval",
            "comments",
            "leftOutMore"
        ]
    );
    let small = of_issue(
        Vec::new(),
        None,
        Vec::new(),
        None,
        json!(7),
        Ordered::Null,
        None,
    );
    assert_eq!(
        small.pretty(),
        "{\n  \"version\": 1,\n  \"images\": [],\n  \"leftOut\": [],\n  \"issue\": 7,\n  \"approval\": null,\n  \"leftOutMore\": 0\n}\n"
    );
}

// --- The two verbs -------------------------------------------------------------

fn run_of<'a>(dir: &'a str, data: &'a str, record: &'a str) -> IssueRun<'a> {
    IssueRun {
        issue: "7",
        dir,
        repo: "acme/widget",
        approved: "approved",
        record,
        wants: ALL,
        data,
    }
}

#[test]
fn a_directory_is_remade_and_a_bad_answer_is_no_ground_to_fetch() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    fs::create_dir_all(&dir).unwrap();
    fs::write(format!("{dir}/old"), "x").unwrap();
    let mut net = Fake::default();
    net.site.push(file(1, "a.md"));
    for bad in ["[]", "{", r#"{"body":7}"#, "{}{}"] {
        assert_eq!(
            issue(&run_of(&dir, bad, ""), &net),
            Err("the issue could not be read for its images".to_string())
        );
    }
    assert!(net.fetched.borrow().is_empty());
    let data = json!({"author_association": "NONE", "body": file(1, "a.md")}).to_string();
    let mut run = run_of(&dir, &data, "");
    run.approved = "yes";
    issue(&run, &net).unwrap();
    assert_eq!(listing(&dir), ["manifest.json"]);
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    assert_eq!(m["approval"], Value::Null);
    assert_eq!(m["files"], json!([]));
    assert_eq!(m["leftOut"][0]["source"], "body");
}

/// The host reads the issue through its port and gives this crate only the
/// two fields it reads: the same bytes in the manifest, and the same refusals,
/// as GitHub's whole answer.
#[test]
fn the_hosts_two_field_input_gives_the_same_manifest_as_githubs_answer() {
    let (_scratch, base) = scratch();
    let net = Fake::default();
    let bodies = [
        Some("Words only.".to_string()),
        Some(format!("![a]({})", file(1, "a.png"))),
        Some(file(2, "notes.md")),
        None,
    ];
    for body in &bodies {
        for word in ["OWNER", "MEMBER", "COLLABORATOR", "NONE", ""] {
            let whole = json!({"number": 7, "title": "T", "state": "open", "user": {"login": "a"},
                "author_association": word, "body": body, "comments": 0});
            let mut seen = Vec::new();
            for (n, data) in [whole.to_string(), issue_input(body.as_deref(), word)]
                .iter()
                .enumerate()
            {
                let dir = format!("{base}/images-{n}");
                let mut run = run_of(&dir, data, "");
                run.approved = "";
                let got = issue(&run, &net);
                let manifest = fs::read(format!("{dir}/manifest.json")).ok();
                seen.push((got, manifest));
            }
            assert_eq!(seen[0], seen[1], "{body:?} {word}");
        }
    }
    let none: Value = serde_json::from_str(&issue_input(None, "NONE")).unwrap();
    assert_eq!(none, json!({"author_association": "NONE", "body": null}));
}

/// What the children answered of each link and of each entry of an archive,
/// as the manifest holds it, byte for byte.
#[test]
fn the_answers_of_sniff_and_unpack_give_this_manifest_byte_for_byte() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    let zip = file(1, "a.zip");
    let mut net = Fake::default();
    net.bytes.insert(
        zip.clone(),
        zip_of(&[
            ("a.png", PNG),
            ("notes.md", b"hello"),
            ("run.exe", b"x"),
            ("x.svg", b"<svg/>"),
            ("inner.zip", &zip_of(&[("b.md", b"b")])),
        ]),
    );
    net.bytes.insert(file(2, "c.txt"), b"text".to_vec());
    net.bytes.insert(file(3, "d.png"), [PNG, b"d"].concat());
    let body = format!("{zip} {} {}", file(2, "c.txt"), file(3, "d.png"));
    let data = json!({"author_association": "OWNER", "body": body}).to_string();
    issue(&run_of(&dir, &data, ""), &net).unwrap();
    let text = fs::read_to_string(format!("{dir}/manifest.json")).unwrap();
    assert_eq!(text, "{\n  \"version\": 1,\n  \"images\": [\n    {\n      \"file\": \"image-1.png\",\n      \"link\": \"https://github.com/user-attachments/files/1/a.zip\",\n      \"type\": \"image/png\",\n      \"bytes\": 15,\n      \"sha256\": \"b47b2ab453968cbd0c5244b3ac63140adc8c2019c5e4a1bfffe401e46835469f\",\n      \"source\": \"body\",\n      \"zip\": \"https://github.com/user-attachments/files/1/a.zip\",\n      \"path\": \"a.png\"\n    },\n    {\n      \"file\": \"image-2.png\",\n      \"link\": \"https://github.com/user-attachments/files/3/d.png\",\n      \"type\": \"image/png\",\n      \"bytes\": 16,\n      \"sha256\": \"1cd5a4d41baa4d463dcc3ea8934362f0630d1a5d47c9c7129b582f2524e665d9\",\n      \"source\": \"body\"\n    }\n  ],\n  \"files\": [\n    {\n      \"file\": \"file-1.md\",\n      \"link\": \"https://github.com/user-attachments/files/1/a.zip\",\n      \"name\": \"notes.md\",\n      \"type\": \"text/markdown\",\n      \"bytes\": 5,\n      \"sha256\": \"2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824\",\n      \"source\": \"body\",\n      \"zip\": \"https://github.com/user-attachments/files/1/a.zip\",\n      \"path\": \"notes.md\"\n    },\n    {\n      \"file\": \"file-2.txt\",\n      \"link\": \"https://github.com/user-attachments/files/2/c.txt\",\n      \"name\": \"c.txt\",\n      \"type\": \"text/plain\",\n      \"bytes\": 4,\n      \"sha256\": \"982d9e3eb996f559e633f4d194def3761d909f5a3b647d1a851fead67c32c9d1\",\n      \"source\": \"body\"\n    }\n  ],\n  \"leftOut\": [\n    {\n      \"link\": \"https://github.com/user-attachments/files/1/a.zip\",\n      \"reason\": \"Not a type the host serves.\",\n      \"source\": \"body\",\n      \"path\": \"run.exe\"\n    },\n    {\n      \"link\": \"https://github.com/user-attachments/files/1/a.zip\",\n      \"reason\": \"Not a png, jpg, webp or gif image, nor a md, txt, csv, json, yaml, log, html, css or js file.\",\n      \"source\": \"body\",\n      \"path\": \"x.svg\"\n    },\n    {\n      \"link\": \"https://github.com/user-attachments/files/1/a.zip\",\n      \"reason\": \"Not a type the host serves.\",\n      \"source\": \"body\",\n      \"path\": \"inner.zip\"\n    }\n  ],\n  \"linksUnavailable\": null,\n  \"issue\": 7,\n  \"approval\": null,\n  \"leftOutMore\": 0\n}\n");
}

#[test]
fn a_text_with_no_link_says_so_and_one_with_links_lists_each() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    let net = Fake::default();
    let read = |dir: &str| -> Value {
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap()
    };
    let words = json!({"author_association": "OWNER", "body": "Words only."}).to_string();
    issue(&run_of(&dir, &words, ""), &net).unwrap();
    let m = read(&dir);
    assert_eq!((&m["images"], &m["leftOut"]), (&json!([]), &json!([])));
    // No site was asked on this road: the manifest tells the host silent
    // and never claims a list it never read.
    assert!(
        m["linksUnavailable"]
            .as_str()
            .is_some_and(|s| s.starts_with(NO_HOST)),
        "the silent host is told itself: {m}"
    );
    let linked = json!({"author_association": "OWNER", "body": file(1, "a.exe")}).to_string();
    let mut net = Fake::default();
    net.site.push(file(1, "a.exe"));
    issue(&run_of(&dir, &linked, ""), &net).unwrap();
    let m = read(&dir);
    assert_eq!(m["leftOut"].as_array().unwrap().len(), 1);
    assert_eq!(m["linksUnavailable"], Value::Null);
}

#[test]
fn with_a_record_only_its_links_are_taken_and_it_is_named() {
    // A record written before 2.0 may still carry comment_links: they are ignored.
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    let record = format!("{base}/record.json");
    let link = file(1, "a.png");
    fs::write(
        &record,
        json!({
            "at": "t", "by": "alice", "how": "approved", "links": [link, "https://example.com/x.png"],
            "comment_links": [
                {"link": file(2, "b.png"), "source": "comment:1", "by": "alice"},
                {"link": file(3, "c.png"), "source": "comment:2", "by": "mallory"},
                {"link": file(4, "d.png"), "source": "other:3", "by": "alice"},
            ],
        })
        .to_string(),
    )
    .unwrap();
    let data = json!({"author_association": "OWNER", "body": file(9, "body.png")}).to_string();
    let mut net = Fake::default();
    // The site holds the one link of the record; the example address and
    // the record's other links are its list's silence, not a shape to read.
    net.site.push(link.clone());
    issue(&run_of(&dir, &data, &record), &net).unwrap();
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    assert_eq!(
        m["approval"],
        json!({"at": "t", "by": "alice", "how": "approved"})
    );
    let fetched: Vec<String> = net
        .fetched
        .borrow()
        .iter()
        .map(|(l, _)| l.clone())
        .collect();
    assert_eq!(fetched, [link]);
    // The record's strings all stand; only the site's list decides. The
    // address it does not hold is named left out, and none of the ignored
    // comment links is among them.
    let left: Vec<&str> = m["leftOut"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["link"].as_str().unwrap())
        .collect();
    assert_eq!(
        left,
        ["https://example.com/x.png"],
        "the record's one unheld string"
    );
}

#[test]
fn a_comments_retry_gets_its_blob_beside_the_images_and_in_the_manifest() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    let record = format!("{base}/record.json");
    fs::write(
        &record,
        json!({"at": "2026-11-04T10:12:00Z", "by": "alice", "how": "reply", "links": [],
            "retry_context": [{"source": "issue-comment", "id": 1, "by": "alice",
                "at": "2026-11-04T10:00:00Z", "url": "https://example.com/x#1", "text": "Use the other API."}]})
        .to_string(),
    )
    .unwrap();
    let data = json!({"author_association": "OWNER", "body": "no links"}).to_string();
    issue(&run_of(&dir, &data, &record), &Fake::default()).unwrap();
    assert_eq!(listing(&dir), ["comments.json", "manifest.json"]);
    let text = fs::read_to_string(format!("{dir}/comments.json")).unwrap();
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    assert_eq!(m["comments"]["file"], "comments.json");
    assert_eq!(m["comments"]["bytes"], text.len());
    assert_eq!(m["comments"]["sha256"].as_str().unwrap().len(), 64);
    assert!(m.get("retryContext").is_none());
    let blob: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(blob["items"][0]["text"], "Use the other API.");
    assert_eq!(
        fs::metadata(format!("{dir}/comments.json"))
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o644
    );

    // The text-only tick: no blob, no entry.
    fs::write(
        &record,
        json!({"at": "2026-11-04T10:12:00Z", "by": "alice", "how": "reply", "links": []})
            .to_string(),
    )
    .unwrap();
    issue(&run_of(&dir, &data, &record), &Fake::default()).unwrap();
    assert_eq!(listing(&dir), ["manifest.json"]);
}

/// A record whose own `at` cannot serve as the blob's `until` gives no file
/// at all: the whole blob goes, not a file the runner would drop as a whole.
#[test]
fn a_record_at_of_no_iso_gives_no_comments_file() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    fs::create_dir_all(&dir).unwrap();
    let record = format!("{base}/record.json");
    fs::write(
        &record,
        json!({"at": "yesterday", "by": "alice", "how": "reply", "links": [],
            "retry_context": [{"source": "issue-comment", "id": 1, "by": "alice",
                "at": "2026-11-04T10:00:00Z", "url": "https://example.com/x#1", "text": "x"}]})
        .to_string(),
    )
    .unwrap();
    let run = CommentsRun {
        issue: "7",
        dir: &dir,
        record: &record,
        repo: "acme/widget",
    };
    assert_eq!(comments_only(&run), Ok((0, 0)));
    assert_eq!(listing(&dir), ["manifest.json"]);
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    assert!(m.get("comments").is_none());
}

#[test]
fn with_no_images_and_no_files_the_directory_holds_the_manifest_and_the_blob() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    fs::create_dir_all(&dir).unwrap();
    fs::write(format!("{dir}/old"), "x").unwrap();
    let record = format!("{base}/record.json");
    fs::write(
        &record,
        json!({"at": "2026-11-04T10:12:00Z", "by": "alice", "how": "reply",
            "links": ["https://github.com/user-attachments/assets/1"],
            "retry_context": [{"source": "issue-comment", "id": 1, "by": "alice",
                "at": "2026-11-04T10:00:00Z", "url": "https://example.com/x#1", "text": "x"}]})
        .to_string(),
    )
    .unwrap();
    let run = CommentsRun {
        issue: "7",
        dir: &dir,
        record: &record,
        repo: "acme/widget",
    };
    assert_eq!(comments_only(&run), Ok((1, 0)));
    assert_eq!(listing(&dir), ["comments.json", "manifest.json"]);
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    assert_eq!(m["images"], json!([]));
    assert_eq!(m["leftOut"], json!([]));
    assert_eq!(m["issue"], 7);
    assert_eq!(
        m["approval"],
        json!({"at": "2026-11-04T10:12:00Z", "by": "alice", "how": "reply"})
    );
    assert_eq!(m["comments"]["file"], "comments.json");
}

#[test]
fn an_approval_value_that_is_no_scalar_prints_as_one_leaf_in_the_issue_manifest() {
    // The plain of issue() reaches the leaf arm too: the value is kept as
    // the compact text serde_json writes it, printed as one leaf, not split
    // across the indenting of pretty().
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    let record = format!("{base}/record.json");
    fs::write(
        &record,
        json!({"at": {"b": [2, true], "a": 1}, "by": "alice", "how": ["reply", "again"],
            "links": []})
        .to_string(),
    )
    .unwrap();
    let data = json!({"author_association": "OWNER", "body": "no links"}).to_string();
    issue(&run_of(&dir, &data, &record), &Fake::default()).unwrap();
    let text = fs::read_to_string(format!("{dir}/manifest.json")).unwrap();
    assert!(
        text.contains("\"at\": {\"a\":1,\"b\":[2,true]}")
            && text.contains("\"how\": [\"reply\",\"again\"]"),
        "the leaves are the compact text, keys sorted, unindented: {text}"
    );
    let m: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(m["approval"]["at"], json!({"a": 1, "b": [2, true]}));
    assert_eq!(m["approval"]["how"], json!(["reply", "again"]));
}

#[test]
fn an_approval_value_that_is_no_scalar_prints_as_one_leaf_in_the_comments_manifest() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    let record = format!("{base}/record.json");
    fs::write(
        &record,
        json!({"at": {"b": [2, true], "a": 1}, "by": "alice", "how": "reply", "links": []})
            .to_string(),
    )
    .unwrap();
    let run = CommentsRun {
        issue: "7",
        dir: &dir,
        record: &record,
        repo: "acme/widget",
    };
    assert_eq!(comments_only(&run), Ok((0, 0)));
    assert_eq!(listing(&dir), ["manifest.json"]);
    let text = fs::read_to_string(format!("{dir}/manifest.json")).unwrap();
    assert!(
        text.contains("\"at\": {\"a\":1,\"b\":[2,true]}"),
        "the leaf is the compact text, keys sorted, unindented: {text}"
    );
    let m: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(m["approval"]["at"], json!({"a": 1, "b": [2, true]}));
}

#[test]
fn a_reply_adds_to_the_session_and_a_failure_leaves_it_as_it_was() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    fs::create_dir_all(&dir).unwrap();
    let first = file(1, "a.png");
    fs::write(format!("{dir}/image-1.png"), PNG).unwrap();
    let manifest = json!({"images": [{"file": "image-1.png", "link": first, "bytes": PNG.len(), "source": "body"}],
        "files": [], "leftOut": [], "issue": 7, "approval": null, "leftOutMore": 0}).to_string();
    fs::write(format!("{dir}/manifest.json"), &manifest).unwrap();
    let text = format!("{base}/reply");
    let (second, gone, pdf) = (file(2, "b.png"), file(3, "c.md"), file(4, "d.pdf"));
    fs::write(&text, format!("{first} {second} {pdf}")).unwrap();
    let run = AnswerRun {
        dir: &dir,
        text: &text,
        id: "42",
        wants: ALL,
    };
    let mut net = Fake::default();
    net.site.push(second.clone());
    net.site.push(pdf.clone());
    let (new, left) = answer(&run, &net, NOT_LISTED).unwrap();
    assert_eq!(new, format!("- image-2.png, from {second}"));
    assert!(left.starts_with(&format!("- {pdf}: Not a png")));
    assert_eq!(net.fetched.borrow().len(), 1);
    assert_eq!(listing(&base), ["images", "reply"]);
    assert_eq!(
        listing(&dir),
        ["image-1.png", "image-2.png", "manifest.json"]
    );

    let before = fs::read(format!("{dir}/manifest.json")).unwrap();
    fs::write(&text, &gone).unwrap();
    let mut net = Fake::default();
    net.rc.insert(gone.clone(), 22);
    assert_eq!(
        answer(&run, &net, NOT_LISTED),
        Err(format!("{gone} could not be fetched"))
    );
    assert_eq!(fs::read(format!("{dir}/manifest.json")).unwrap(), before);
    assert_eq!(listing(&base), ["images", "reply"]);

    fs::write(format!("{dir}/manifest.json"), "{}").unwrap();
    assert_eq!(
        answer(&run, &net, NOT_LISTED),
        Err("the session's images could not be read".to_string())
    );
}

#[test]
fn a_reply_whose_old_directory_cannot_be_removed_is_still_written() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    let stuck = format!("{dir}/stuck");
    fs::create_dir_all(&stuck).unwrap();
    fs::write(format!("{stuck}/x"), "x").unwrap();
    let mode = |path: &str, bits| fs::set_permissions(path, fs::Permissions::from_mode(bits));
    mode(&stuck, 0o555).unwrap();
    if fs::write(format!("{stuck}/y"), "y").is_ok() {
        // Permissions do not hold for this user, so nothing can fail to go.
        mode(&stuck, 0o755).unwrap();
        return;
    }
    let manifest = json!({"images": [], "files": [], "leftOut": [], "issue": 7,
        "approval": null, "leftOutMore": 0})
    .to_string();
    fs::write(format!("{dir}/manifest.json"), &manifest).unwrap();
    let text = format!("{base}/reply");
    let link = file(2, "b.png");
    fs::write(&text, &link).unwrap();
    let run = AnswerRun {
        dir: &dir,
        text: &text,
        id: "42",
        wants: ALL,
    };
    let mut net = Fake::default();
    net.site.push(link.clone());
    let said = answer(&run, &net, NOT_LISTED);
    let old = format!("{dir}.old");
    let left = Path::new(&old).exists();
    mode(&stuck, 0o755).unwrap();
    if left {
        mode(&format!("{old}/stuck"), 0o755).unwrap();
    }
    assert_eq!(
        said,
        Ok((format!("- image-1.png, from {link}"), String::new()))
    );
    assert_eq!(listing(&dir), ["image-1.png", "manifest.json", "stuck"]);
    assert!(left);
}

#[test]
fn a_swap_that_fails_says_which_step_and_why() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    fs::create_dir_all(&dir).unwrap();
    let copy = format!("{dir}.new");
    let why = swap(&dir, &copy, &format!("{copy}/manifest.json")).unwrap_err();
    assert!(
        why.starts_with("the session's images could not be written (the copy's mode: "),
        "{why}"
    );
    assert!(why.contains("No such file or directory"), "{why}");
    assert_eq!(listing(&base), ["images"]);
}

#[test]
fn a_text_file_of_an_archive_is_held_to_the_1_mb_of_a_file() {
    let (_scratch, dir) = scratch();
    let zip = file(1, "a.zip");
    let (fits, big) = (vec![b'x'; 1024 * 1024], vec![b'x'; 1024 * 1024 + 1]);
    let mut net = Fake::default();
    net.bytes
        .insert(zip.clone(), zip_of(&[("fits.md", &fits), ("big.md", &big)]));
    let mut t = take(&net, &dir, ALL);
    t.all(&[body(&zip)]).unwrap();
    assert_eq!(names(&t.files), ["file-1.md"]);
    assert_eq!(reasons(&t), ["Over the 1 MB limit of a file."]);
    assert_eq!(listing(&dir), ["file-1.md"]);
}

#[test]
fn an_image_of_an_archive_is_held_to_what_is_left_of_the_10_mb() {
    let (_scratch, dir) = scratch();
    let zip = file(1, "a.zip");
    let png = [PNG, &vec![0; 3 * 1024 * 1024][..]].concat();
    let mut net = Fake::default();
    net.bytes.insert(zip.clone(), zip_of(&[("a.png", &png)]));
    let mut t = take(&net, &dir, ALL);
    t.n.used = 9 * 1024 * 1024;
    t.all(&[body(&zip)]).unwrap();
    assert!(t.images.is_empty());
    assert_eq!(reasons(&t), ["Over the 10 MB limit of an issue."]);
    assert_eq!(listing(&dir), Vec::<String>::new());
}

/// Each field of an answer reads as the shell read it, whatever its shape:
/// a field that is not there, null or of another type, a key written twice
/// and a key it does not read.
#[test]
fn an_answer_reads_each_field_as_the_shell_did() {
    let sha = "a".repeat(64);
    let shown = |line: &str| format!("{:?}", sniffed(line).unwrap());
    assert_eq!(
        shown(&json!({"bytes": 3, "sha256": sha, "zeta": 1}).to_string()),
        format!("Sniffed {{ bytes: 3, sha256: \"{sha}\", image: None, zip: false, text: false }}")
    );
    assert_eq!(
        shown(
            &json!({"bytes": 0, "sha256": sha, "image": 7, "zip": "true", "text": 1}).to_string()
        ),
        format!("Sniffed {{ bytes: 0, sha256: \"{sha}\", image: None, zip: false, text: false }}")
    );
    assert_eq!(
        shown(
            &json!({"bytes": 3, "sha256": sha, "image": null, "zip": true, "text": true})
                .to_string()
        ),
        format!("Sniffed {{ bytes: 3, sha256: \"{sha}\", image: None, zip: true, text: true }}")
    );
    // A key written twice is read at its last value.
    let twice =
        format!(r#"{{"bytes":"x","bytes":4,"sha256":"{sha}","image":"png","image":"gif"}}"#);
    assert_eq!(
        shown(&twice),
        format!("Sniffed {{ bytes: 4, sha256: \"{sha}\", image: Some(\"gif\"), zip: false, text: false }}")
    );
    // A size that is no whole number of i64, or a line that is no object, is
    // an answer without its fields.
    for bad in [
        json!({"bytes": 3.0, "sha256": sha}).to_string(),
        json!({"bytes": 9223372036854775808u64, "sha256": sha}).to_string(),
        json!({"bytes": 3, "sha256": null}).to_string(),
        json!([sha, 3]).to_string(),
        json!([3, sha]).to_string(),
        "null".to_string(),
        format!(r#"{{"bytes":3,"sha256":"{sha}"}} 1"#),
    ] {
        assert_eq!(
            sniffed(&bad).err().map(|f| f.why),
            Some("attach: sniff answered without its fields".to_string()),
            "{bad}"
        );
    }
    let written =
        |name: &str, bytes: i64, sha256: &str, image: bool, text: bool| Unzipped::Written {
            name: name.to_string(),
            bytes,
            sha256: sha256.to_string(),
            image,
            text,
        };
    let left = |name: &str, reason: &str| Unzipped::Left {
        name: name.to_string(),
        reason: reason.to_string(),
    };
    let line = json!({"zeta": 1, "entries": [
        {"skip": null, "reason": 7},
        {"skip": "a", "reason": null, "name": "n", "bytes": 1},
        {"name": 7, "bytes": 1.5, "sha256": ["s"], "image": 1, "text": "true", "zeta": 2},
        {"name": "b", "bytes": -2, "sha256": "s", "image": "", "text": true},
        null,
        ["c", 1],
        "d"
    ]})
    .to_string();
    assert_eq!(
        unpacked(&line).unwrap(),
        [
            left("", ""),
            left("a", ""),
            written("", 0, "", false, false),
            written("b", -2, "s", true, true),
            written("", 0, "", false, false),
            written("", 0, "", false, false),
            written("", 0, "", false, false),
        ]
    );
    // A key written twice is read at its last value, in the answer and in an
    // entry.
    let twice = r#"{"entries":7,"entries":[{"name":"x","name":"y","skip":"s","skip":"t"}]}"#;
    assert_eq!(unpacked(twice).unwrap(), [left("t", "")]);
    for bad in [
        r#"{"entries":null}"#,
        r#"[[]]"#,
        r#"{"entries":[]} 1"#,
        "null",
    ] {
        assert_eq!(
            unpacked(bad).err().map(|f| f.why),
            Some("attach answered what cannot be read".to_string()),
            "{bad}"
        );
    }
    assert_eq!(unpacked(r#"{"entries":[]}"#).unwrap(), []);
}

// --- The served issue read: the tickets port answers, the tool starts no process ---

use tehas_ports::fake::{BlueprintsOp, CodeHostOp, FakeSite, Fault, Faulty, Op, TicketsOp, World};
use tehas_ports::{
    Actor, At, BlueprintWrites, Blueprints, Board, Caller, CodeHost, CodeHostWrites, Got, Identity,
    Mark, MeterRow, Named, Realm, Refusal, Relation, Scope, Site, SitePage, TicketWrites, WebLink,
};

/// The served site of a case: #7 on the ports' fake, `body` its text as the
/// site holds it, filed by `login`, which stands to the project as
/// `standing`.
fn served_site(body: &str, login: &str, standing: Relation) -> World {
    World::new().relation(login, standing).ticket(7, |t| {
        t.title("The issue")
            .text(body)
            .raw(body)
            .author(login)
            .attachment("a.png", PNG)
    })
}

/// The read handle `site` gives a checker run: its own caller, read scope
/// alone, as the entry opens them.
fn served_handle(site: &dyn Site) -> Box<dyn tehas_ports::Tickets + Send> {
    site.tickets(&Actor::Ours(Scope::Read), Caller::new("attach"))
        .unwrap()
}

fn served_files(site: &dyn Site) -> Handle {
    site.blueprints(&Actor::Ours(Scope::Read), Caller::new("attach"))
        .unwrap()
}

/// The net of a served law: the Fake's fetch and reads, and a site whose
/// own attachments answer lists only links of its own store, under
/// `https://fake.test/files/`. No other link is ever fetched here.
struct Listed<'a>(&'a Fake);

impl Net for Listed<'_> {
    fn fetch(&self, link: &str, file: &str, most: i64) -> i32 {
        self.0.fetch(link, file, most)
    }

    fn sniff(&self, file: &str) -> Result<Sniffed, Failure> {
        self.0.sniff(file)
    }

    fn unpack(&self, args: &[String]) -> Result<Vec<Unzipped>, Failure> {
        self.0.unpack(args)
    }

    fn listed(&self, text: &str) -> Vec<String> {
        link_words(text)
            .into_iter()
            .filter(|l| l.starts_with("https://fake.test/files/"))
            .collect()
    }
}

/// The one file came from the link the site named, not an address of ours.
fn took_the_named_file(net: &Fake, given_link: &str) {
    let fetched = net.fetched.borrow();
    assert_eq!(fetched.len(), 1, "the one file of the issue was fetched");
    assert!(fetched[0].0.starts_with("https://fake.test/files/"));
    assert_eq!(given_link, fetched[0].0);
}

#[test]
fn a_served_checker_answers_through_the_port_and_starts_no_process() {
    let (d, base) = scratch();
    let _ = d;
    let dir = format!("{base}/images");
    let link = file(1, "a.png");
    let w = served_site(&format!("See {link}"), "alice", Relation::Member);
    let faulty = Faulty::new(FakeSite::new(&w));
    let mut tickets = served_handle(&faulty);
    let mut files = Some(served_files(&faulty));
    let net = Fake::default();
    issue_served(
        &run_of(&dir, "", ""),
        &net,
        tickets.as_mut(),
        &mut files,
        false,
    )
    .unwrap();
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    took_the_named_file(&net, m["images"][0]["link"].as_str().unwrap());
    assert_eq!(
        faulty.calls(Op::Tickets(TicketsOp::Ticket)),
        1,
        "the read was one ask of the tickets port"
    );
    assert_eq!(faulty.calls(Op::Blueprints(BlueprintsOp::Attachments)), 1);
}

/// One served read of a body that links a file of the site's folders by
/// shape: with the site's answer standing as `files` gives it, or absent.
/// Nothing the site does not list is fetched, and no link the shape alone
/// knows stands anywhere in the manifest. A faulted files question is
/// another law's road: a failed ask holds the start.
fn served_shape_read(site: &dyn Site, base: &str, files: Option<Handle>) -> String {
    let dir = format!("{base}/images");
    let mut fake = Fake::default();
    fake.bytes.insert(file(2, "c.txt"), b"text".to_vec());
    let net = Listed(&fake);
    let mut tickets = served_handle(site);
    let mut blues = files;
    issue_served(
        &run_of(&dir, "", ""),
        &net,
        tickets.as_mut(),
        &mut blues,
        false,
    )
    .unwrap();
    assert!(
        fake.fetched.borrow().is_empty(),
        "a link the site does not list is never fetched, though its bytes stand ready"
    );
    let said = fs::read_to_string(format!("{dir}/manifest.json")).unwrap();
    let m: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(
        m["images"],
        json!([]),
        "nothing is fetched by the site's word"
    );
    assert_eq!(
        m["files"],
        json!([]),
        "nothing is fetched by the site's word"
    );
    assert_eq!(
        m["leftOut"],
        json!([]),
        "a link only the shape of the text knows stands nowhere: the site is the only reader of it"
    );
    said
}

/// A site whose answer names no files lists nothing for the body, even a
/// body that links a file of the site's own folders by shape: nothing is
/// fetched, nothing is named, and the site's empty answer is what the
/// manifest tells. (Retold: it told a rule fallback before.)
#[test]
fn a_served_answer_naming_no_files_leaves_the_body_link_unfetched() {
    let (d, base) = scratch();
    let _ = d;
    let text = format!("See {} and go", file(2, "c.txt"));
    let w = World::new()
        .relation("alice", Relation::Member)
        .ticket(7, |t| {
            t.title("The issue").text(&text).raw(&text).author("alice")
        });
    let faulty = Faulty::new(FakeSite::new(&w));
    let said = served_shape_read(&faulty, &base, Some(served_files(&faulty)));
    let m: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(
        m["linksUnavailable"],
        crate::manifest::NO_LINKS,
        "a site that answered and listed nothing says so itself"
    );
}

/// A files question the site cannot answer is no answer at all: the start
/// is held with the reason the read always gave, and no manifest stands to
/// say the issue has no files. (Retold: it told the rule fallback of the
/// old stub world, where a faulted ask and an empty one were one road.)
#[test]
fn a_served_files_question_that_faults_holds_the_start_and_never_says_no_files() {
    let (d, base) = scratch();
    let _ = d;
    let w = served_site(
        &format!("See {} and go", file(2, "c.txt")),
        "alice",
        Relation::Member,
    );
    let faulty = Faulty::new(FakeSite::new(&w)).on(
        Op::Blueprints(BlueprintsOp::Attachments),
        Fault::Unreachable,
    );
    let dir = format!("{base}/images");
    let fake = Fake::default();
    let net = Listed(&fake);
    let mut tickets = served_handle(&faulty);
    let mut blues = Some(served_files(&faulty));
    assert_eq!(
        issue_served(
            &run_of(&dir, "", ""),
            &net,
            tickets.as_mut(),
            &mut blues,
            false
        ),
        Err("the issue could not be read for its images".to_string()),
        "the faulted files question holds the start with the reason the read gives"
    );
    assert!(
        !Path::new(&dir).join("manifest.json").exists(),
        "no manifest stands where the ask faulted: no answer of no files"
    );
    assert!(
        fake.fetched.borrow().is_empty(),
        "a held start fetches nothing"
    );
}

/// Where no adapter host answers for the instance, the caller's own words
/// carry the issue and no list was ever asked: the manifest tells the host
/// silent, never the site listing nothing, and nothing is fetched. Those
/// are two different faults, and no link of the body is known either way.
#[test]
fn where_no_site_stands_the_answer_names_the_host_silent_and_nothing_is_fetched() {
    let (d, base) = scratch();
    let _ = d;
    let dir = format!("{base}/images");
    // The road a person's run takes when no adapter host answers: the
    // children net, which has never been given a handle, so the site's
    // list was never asked.
    let net = Children::new("attach-under-law");
    let body = format!("See {} and {}", file(1, "a.png"), file(2, "c.txt"));
    let data = json!({"body": body, "author_association": "member"}).to_string();
    issue_read(&run_of(&dir, &data, ""), &net, None, &mut None, false).unwrap();
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    assert_eq!(m["images"], json!([]), "no host, so no bytes");
    assert_eq!(m["files"], json!([]), "no host, so no bytes");
    let held: Vec<String> = fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        held,
        vec!["manifest.json".to_string()],
        "the directory holds the manifest alone: nothing was fetched"
    );
    assert_eq!(
        m["leftOut"],
        json!([]),
        "no link of the body is known by shape"
    );
    let said = m["linksUnavailable"].as_str().unwrap();
    assert!(
        said.starts_with(NO_HOST),
        "the manifest tells the host silent, never the site silent: {said}"
    );
    assert!(
        !said.contains(NOT_LISTED),
        "never the site listing nothing: {said}"
    );
}

/// The children's net given a handle asks the site for the text's files,
/// and an ask the site cannot answer is no empty answer: the manifest says
/// the files could not be asked for, with the reason the port gave, never
/// the site listing nothing, and nothing is fetched.
#[test]
fn a_childs_files_ask_that_fails_says_the_files_could_not_be_asked_for() {
    let (d, base) = scratch();
    let _ = d;
    let dir = format!("{base}/images");
    let body = format!("See {}", file(1, "a.png"));
    let w = World::new()
        .relation("alice", Relation::Member)
        .ticket(7, |t| {
            t.title("The issue").text(&body).raw(&body).author("alice")
        });
    let faulty = Faulty::new(FakeSite::new(&w)).on_attachments_in(Fault::Unreachable);
    let net = Children::new("attach-under-law");
    net.open(served_files(&faulty));
    let data = json!({"body": body, "author_association": "member"}).to_string();
    let mut blues = Some(served_files(&faulty));
    issue_read(&run_of(&dir, &data, ""), &net, None, &mut blues, false).unwrap();
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    assert_eq!(m["images"], json!([]), "a failed ask fetches nothing");
    assert_eq!(m["files"], json!([]), "a failed ask fetches nothing");
    assert_eq!(listing(&dir), ["manifest.json"], "nothing was fetched");
    assert_eq!(
        m["leftOut"],
        json!([]),
        "no link is known over an ask that faulted"
    );
    let why = m["linksUnavailable"].as_str().unwrap();
    assert!(
        why.starts_with(NOT_ASKED),
        "the ask's own words stand: {why}"
    );
    assert!(
        !why.contains(NOT_LISTED),
        "never the site listing nothing: {why}"
    );
    assert!(
        why != crate::manifest::NO_LINKS,
        "an unread list is never told as no files"
    );
}

/// An opening of the files handle the site refuses is a failed ask, not an
/// empty answer: the reply is held with the reason the read always gave, the
/// person is never told the site listed nothing, and the session's images
/// stand as they were.
#[test]
fn a_refused_files_opening_holds_the_reply_and_never_says_the_site_listed_nothing() {
    let (d, base) = scratch();
    let home = adapter_home(&d, "refused-home");
    let person = d.join("person-refused");
    fs::create_dir_all(&person).unwrap();
    let dir = format!("{base}/images");
    fs::create_dir_all(&dir).unwrap();
    let manifest = json!({"images": [], "files": [], "leftOut": [], "issue": 7,
        "approval": null, "leftOutMore": 0})
    .to_string();
    fs::write(format!("{dir}/manifest.json"), &manifest).unwrap();
    let text = format!("{base}/reply");
    fs::write(&text, file(1, "a.png")).unwrap();
    let run = AnswerRun {
        dir: &dir,
        text: &text,
        id: "42",
        wants: ALL,
    };
    let net = Fake::default();
    let w = Box::leak(Box::new(served_site(
        &format!("See {}", file(1, "a.png")),
        "alice",
        Relation::Member,
    )));
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        pair(tehas_core::features::ADAPTER_SOCK_VAR, "/run/under-law"),
        pair("HOME", person.to_str().unwrap()),
    ];
    // A site of no Issues realm refuses the blueprints opening outright.
    let got = answer_entry(&run, &net, &fixed(&pairs), Some(&home), &|_l, _h, _d| {
        Ok(Box::new(FakeSite::realm(w, Realm::Tickets)) as Box<dyn Site>)
    });
    let why = got.expect_err("a refused opening is a failed ask, held as one");
    assert_eq!(
        why, "the issue could not be read for its images",
        "the refusal is said as the read says it"
    );
    assert!(
        !why.contains("does not list"),
        "the person is never told a site listed nothing when nobody was answered: {why}"
    );
    assert_eq!(
        fs::read_to_string(format!("{dir}/manifest.json")).unwrap(),
        manifest,
        "the session's images stand as they were: no answer was read"
    );
    assert!(
        net.fetched.borrow().is_empty(),
        "a held reply fetches nothing"
    );
}

/// The answer's road when no adapter host answers at all: the lines the
/// person sees tell the host silent, never the site listing nothing, and
/// no link of the reply is known by shape. Nothing is fetched, the operator
/// is asked nothing, and the answer still completes.
#[test]
fn where_no_site_stands_the_reply_names_the_host_silent_and_nothing_is_fetched() {
    let (d, base) = scratch();
    let _ = d;
    let dir = format!("{base}/images");
    fs::create_dir_all(&dir).unwrap();
    let manifest = json!({"images": [], "files": [], "leftOut": [], "issue": 7,
        "approval": null, "leftOutMore": 0})
    .to_string();
    fs::write(format!("{dir}/manifest.json"), &manifest).unwrap();
    let text = format!("{base}/reply");
    let (first, second) = (file(1, "a.png"), file(2, "c.txt"));
    fs::write(&text, format!("Both {first} and {second}")).unwrap();
    let run = AnswerRun {
        dir: &dir,
        text: &text,
        id: "42",
        wants: ALL,
    };
    // The road a person's run takes when no adapter host answers: the
    // children net, which has never been given a handle.
    let net = Children::new("attach-under-law");
    let (new, out) = answer_entry(&run, &net, &fixed(&[]), None, &|_l, _h, _d| {
        unreachable!("no host is installed, so no operator is asked")
    })
    .expect("an answer with no site still completes");
    assert_eq!(new, "", "nothing came down with no host");
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    assert_eq!(m["images"], json!([]), "no host, so no bytes");
    assert_eq!(
        m["leftOut"],
        json!([]),
        "no link of the reply is named by shape alone: {m}"
    );
    assert!(
        out.contains("No adapter host answers"),
        "the lines the person sees tell the host silent too: {out}"
    );
    assert!(
        !out.contains(NOT_LISTED),
        "never the site listing nothing: {out}"
    );
    assert_eq!(
        listing(&dir),
        ["manifest.json"],
        "the directory holds the manifest alone: nothing was fetched"
    );
}

/// A reply that links nothing passes even where no host stands: the answer
/// completes and the session's images stand as they were. The lines still
/// tell the host silent, for on this road no list was ever read, and an
/// unread list is never told as an empty one.
#[test]
fn a_reply_that_links_nothing_passes_where_no_host_stands() {
    let (d, base) = scratch();
    let _ = d;
    let dir = format!("{base}/images");
    fs::create_dir_all(&dir).unwrap();
    let manifest = json!({"images": [], "files": [], "leftOut": [], "issue": 7,
        "approval": null, "leftOutMore": 0})
    .to_string();
    fs::write(format!("{dir}/manifest.json"), &manifest).unwrap();
    let text = format!("{base}/reply");
    fs::write(&text, "Nothing to add here.").unwrap();
    let run = AnswerRun {
        dir: &dir,
        text: &text,
        id: "42",
        wants: ALL,
    };
    let net = Children::new("attach-under-law");
    let (new, out) = answer_entry(&run, &net, &fixed(&[]), None, &|_l, _h, _d| {
        unreachable!("no host is installed, so no operator is asked")
    })
    .expect("a reply that links nothing passes with no host");
    assert_eq!(new, "", "nothing was added");
    assert!(
        out.contains("No adapter host answers"),
        "the silent host is told itself, never an empty list: {out}"
    );
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    assert_eq!(m["leftOut"], json!([]), "a text of no links names nothing");
    assert_eq!(m["images"], json!([]), "a text of no links fetches nothing");
    assert_eq!(listing(&dir), ["manifest.json"]);
}

/// A reply is told only what was left out of it. Where the site answers that
/// the reply links none of its files, nothing was, so there is no line to say.
#[test]
fn a_reply_the_site_lists_no_file_for_has_no_line_to_say() {
    let (d, base) = scratch();
    let home = adapter_home(&d, "plain-home");
    let person = d.join("person-plain");
    fs::create_dir_all(&person).unwrap();
    let dir = format!("{base}/images");
    fs::create_dir_all(&dir).unwrap();
    let manifest = json!({"images": [], "files": [], "leftOut": [], "issue": 7,
        "approval": null, "leftOutMore": 0})
    .to_string();
    fs::write(format!("{dir}/manifest.json"), &manifest).unwrap();
    let text = format!("{base}/reply");
    fs::write(&text, "Yes, the second one.").unwrap();
    let run = AnswerRun {
        dir: &dir,
        text: &text,
        id: "42",
        wants: ALL,
    };
    let w = Box::leak(Box::new(served_site(
        "The issue.",
        "alice",
        Relation::Member,
    )));
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        pair(tehas_core::features::ADAPTER_SOCK_VAR, "/run/under-law"),
        pair("HOME", person.to_str().unwrap()),
    ];
    let net = Children::new("attach-under-law");
    let said = answer_entry(&run, &net, &fixed(&pairs), Some(&home), &|_l, _h, _d| {
        Ok(Box::new(FakeSite::new(w)) as Box<dyn Site>)
    });
    assert_eq!(said, Ok((String::new(), String::new())));
}

/// The site's-word law: one attachment the site lists, one link of another
/// project's folders and one link of another site. The listed one comes
/// down to its bytes; the other two are never fetched and stand nowhere in
/// the manifest: only the site reads a text for files.
#[test]
fn what_the_site_does_not_list_is_never_fetched() {
    let (d, base) = scratch();
    let _ = d;
    let other = "https://github.com/other/repo/files/2/x.md";
    let outside = "https://user-images.githubusercontent.com/1/x.png";
    let body = format!("See {other} and {outside}");
    let w = World::new()
        .relation("alice", Relation::Member)
        .ticket(7, |t| {
            t.title("The issue")
                .text(&body)
                .raw(&body)
                .author("alice")
                .attachment("a.png", PNG)
        });
    let faulty = Faulty::new(FakeSite::new(&w));
    let dir = format!("{base}/images");
    let net = Fake::default();
    let mut tickets = served_handle(&faulty);
    let mut files = Some(served_files(&faulty));
    issue_served(
        &run_of(&dir, "", ""),
        &net,
        tickets.as_mut(),
        &mut files,
        false,
    )
    .unwrap();
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    took_the_named_file(&net, m["images"][0]["link"].as_str().unwrap());
    assert_eq!(m["leftOut"], json!([]), "the site lists nothing else");
    assert!(
        !said_of(&dir).contains(other) && !said_of(&dir).contains(outside),
        "a link only the shape of the body knows stands nowhere: the site reads the text"
    );
}

/// The manifest bytes of a case's directory, for a law that asks what no
/// line of it names.
fn said_of(dir: &str) -> String {
    fs::read_to_string(format!("{dir}/manifest.json")).unwrap()
}

/// The place the changelog promises: with an approval record the links it
/// holds are the links read, and one the site does not list is named with
/// the byte of the record it stands at, so the person can point at it there.
#[test]
fn with_an_approval_record_the_left_out_link_keeps_its_place_in_the_record() {
    let (d, base) = scratch();
    let _ = d;
    let listed = file(1, "a.png");
    let w = World::new()
        .relation("alice", Relation::Member)
        .ticket(7, |t| {
            t.title("The issue")
                .text(&format!("See {listed}"))
                .raw(&format!("See {listed}"))
                .author("alice")
                .listed_of_text(&["https://github.com/user-attachments/"])
        });
    let faulty = Faulty::new(FakeSite::new(&w));
    let other = file(2, "x.md");
    let record = format!("{base}/record.json");
    let record_text = json!({
        "at": "not an iso",
        "by": "alice",
        "how": "reply",
        "links": [listed, other],
    })
    .to_string();
    fs::write(&record, &record_text).unwrap();
    let at = record_text.find(&other).unwrap();
    let dir = format!("{base}/images");
    let net = Fake::default();
    let mut tickets = served_handle(&faulty);
    let mut files = Some(served_files(&faulty));
    issue_served(
        &run_of(&dir, "", &record),
        &net,
        tickets.as_mut(),
        &mut files,
        false,
    )
    .unwrap();
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    let fetched = net.fetched.borrow();
    assert_eq!(fetched.len(), 1, "the record's one listed link came down");
    assert_eq!(fetched[0].0, listed, "the site's own link, as it named it");
    drop(fetched);
    assert_eq!(
        m["leftOut"][0]["link"], other,
        "the record's link the site does not list is named left out: {m}"
    );
    let why = m["leftOut"][0]["reason"].as_str().unwrap();
    assert!(
        why.starts_with(NOT_LISTED),
        "a listed site that named nothing, told apart from the silent host: {why}"
    );
    assert!(
        why.contains(&format!("Its place in the text: byte {at}.")),
        "the place is the byte of the record the link stands at: {why}"
    );
}

/// The entry asks as its own caller and with read scope alone: every call
/// the issue read made carries the caller `attach` and our read actor, and
/// no wider scope ever stands before the site.
#[test]
fn the_entry_asks_as_its_own_caller_with_read_scope_alone() {
    let (d, base) = scratch();
    let home = adapter_home(&d, "caller-home");
    let person = d.join("person-caller");
    fs::create_dir_all(&person).unwrap();
    let w = Box::leak(Box::new(served_site(
        &format!("See {}", file(1, "a.png")),
        "alice",
        Relation::Member,
    )));
    let faulty: &'static Faulty<FakeSite> = Box::leak(Box::new(Faulty::new(FakeSite::new(w))));
    let dir = format!("{base}/images");
    let net = Fake::default();
    let mut run = run_of(&dir, "", "");
    run.approved = "host";
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        pair(tehas_core::features::ADAPTER_SOCK_VAR, "/run/under-law"),
        pair("HOME", person.to_str().unwrap()),
    ];
    issue_entry(
        &run,
        &net,
        None,
        &fixed(&pairs),
        Some(&home),
        &|_l, _h, _d| Ok(Box::new(faulty.clone()) as Box<dyn Site>),
    )
    .expect("the served site answers the read");
    let asked = faulty.asked();
    assert!(!asked.is_empty(), "the read asked the site");
    for c in &asked {
        assert_eq!(
            c.by,
            Actor::Ours(Scope::Read),
            "no call carried another actor: {c:?}"
        );
        assert_eq!(
            c.caller,
            Caller::new("attach"),
            "an ask came from another caller: {c:?}"
        );
    }
    assert_eq!(faulty.calls(Op::Tickets(TicketsOp::Ticket)), 1);
    assert_eq!(faulty.calls(Op::Blueprints(BlueprintsOp::Attachments)), 1);
}

/// The net of a code host that gives no file: every fetch fails.
#[derive(Default)]
struct NoFiles(Fake);

impl Net for NoFiles {
    fn fetch(&self, link: &str, _file: &str, most: i64) -> i32 {
        self.0.fetched.borrow_mut().push((link.to_string(), most));
        22
    }

    fn sniff(&self, file: &str) -> Result<Sniffed, Failure> {
        self.0.sniff(file)
    }

    fn unpack(&self, args: &[String]) -> Result<Vec<Unzipped>, Failure> {
        self.0.unpack(args)
    }

    fn listed(&self, text: &str) -> Vec<String> {
        self.0.listed(text)
    }
}

/// A site that serves every port but the code host, whose handle it
/// refuses: what the code host says of the repository cannot be read.
#[derive(Clone)]
struct NoCodeHost(Faulty<FakeSite>);

impl Site for NoCodeHost {
    fn realms(&self) -> &[Realm] {
        self.0.realms()
    }
    fn tickets(&self, by: &Actor, c: Caller) -> Got<Box<dyn tehas_ports::Tickets + Send>> {
        self.0.tickets(by, c)
    }
    fn ticket_writes(&self, by: &Actor, c: Caller) -> Got<Box<dyn TicketWrites + Send>> {
        self.0.ticket_writes(by, c)
    }
    fn blueprints(&self, by: &Actor, c: Caller) -> Got<Box<dyn Blueprints + Send>> {
        self.0.blueprints(by, c)
    }
    fn blueprint_writes(&self, by: &Actor, c: Caller) -> Got<Box<dyn BlueprintWrites + Send>> {
        self.0.blueprint_writes(by, c)
    }
    fn code_host(&self, _: &Actor, _: Caller) -> Got<Box<dyn CodeHost + Send>> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
    fn code_host_writes(&self, _: &Actor, _: Caller) -> Got<Box<dyn CodeHostWrites + Send>> {
        Err(Outcome::Refused(Refusal::Unsupported))
    }
    fn identity(&self, by: &Actor, c: Caller) -> Got<Box<dyn Identity + Send>> {
        self.0.identity(by, c)
    }
    fn board(&self, by: &Actor, c: Caller) -> Got<Box<dyn Board + Send>> {
        self.0.board(by, c)
    }
    fn meter(&self) -> Vec<MeterRow> {
        self.0.meter()
    }
    fn mark_name(&self, mark: &Mark) -> String {
        self.0.mark_name(mark)
    }
    fn read_names(&self, text: &str) -> Got<Vec<Named>> {
        self.0.read_names(text)
    }
    fn read_page(&self, page: &SitePage) -> Got<Option<WebLink>> {
        self.0.read_page(page)
    }
    fn until(&self, until: At) -> std::sync::Arc<dyn Site> {
        self.0.until(until)
    }
}

/// The entry's read, over `site`, of #7, which holds one file that cannot
/// be fetched: what the start says, the link it asked, and the reason its
/// manifest gives the first link left out, where it wrote one.
fn entry_of_an_unfetched_file<S: Site + Clone + 'static>(
    site: S,
) -> (Result<(), String>, String, Option<String>) {
    let (d, base) = scratch();
    let home = adapter_home(&d, "unfetched-home");
    let person = d.join("person-unfetched");
    fs::create_dir_all(&person).unwrap();
    let dir = format!("{base}/images");
    let net = NoFiles::default();
    let mut run = run_of(&dir, "", "");
    run.approved = "host";
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        pair(tehas_core::features::ADAPTER_SOCK_VAR, "/run/under-law"),
        pair("HOME", person.to_str().unwrap()),
    ];
    let got = issue_entry(
        &run,
        &net,
        None,
        &fixed(&pairs),
        Some(&home),
        &move |_l, _h, _d| Ok(Box::new(site.clone()) as Box<dyn Site>),
    );
    let fetched = net.0.fetched.borrow();
    assert_eq!(fetched.len(), 1, "the one file was asked: {got:?}");
    let reason = fs::read_to_string(format!("{dir}/manifest.json"))
        .ok()
        .map(|m| {
            let m: Value = serde_json::from_str(&m).unwrap();
            m["leftOut"][0]["reason"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        });
    (got, fetched[0].0.clone(), reason)
}

/// Whether the repository is private is what the code host's facts say. A
/// read of them that fails, the code host's handle refused or its facts
/// call failing, says nothing: the repository counts as not private, and
/// a link whose fetch failed stops the start as it always did, here in a
/// repository that is private (tehas-app/tehas-factory#5775).
#[test]
fn a_facts_read_that_fails_counts_as_not_private_and_an_unfetched_link_stops_the_start() {
    let w = served_site(
        &format!("See {}", file(1, "a.png")),
        "alice",
        Relation::Member,
    )
    .private();

    let (got, _, reason) = entry_of_an_unfetched_file(Faulty::new(FakeSite::new(&w)));
    assert_eq!(got, Ok(()), "facts that say private let the start go on");
    assert_eq!(
        reason.as_deref(),
        Some("Not fetched: the repository is private, and the code host does not give its files to the factory."),
        "the start that goes on names the link left out in its manifest"
    );

    let facts_fail =
        Faulty::new(FakeSite::new(&w)).on(Op::CodeHost(CodeHostOp::Facts), Fault::Unreachable);
    let (got, link, _) = entry_of_an_unfetched_file(facts_fail);
    assert_eq!(
        got,
        Err(format!("{link} could not be fetched")),
        "a facts call that fails is no word that the repository is private"
    );

    let refused = NoCodeHost(Faulty::new(FakeSite::new(&w)));
    let (got, link, _) = entry_of_an_unfetched_file(refused);
    assert_eq!(
        got,
        Err(format!("{link} could not be fetched")),
        "a code host handle refused is no word that the repository is private"
    );
}

#[test]
fn a_served_read_of_a_missing_issue_refuses_as_the_direct_read_does() {
    let (d, base) = scratch();
    let _ = d;
    let dir = format!("{base}/images");
    let w = World::new();
    let faulty = Faulty::new(FakeSite::new(&w));
    let mut tickets = served_handle(&faulty);
    let run = run_of(&dir, "", "");
    assert_eq!(
        issue_served(&run, &Fake::default(), tickets.as_mut(), &mut None, false),
        Err("the issue could not be read for its images".to_string()),
        "an issue the site says is not there is refused with the words the failed read always gave"
    );
    assert_eq!(
        faulty.calls(Op::Tickets(TicketsOp::Ticket)),
        1,
        "the site's word that the issue is not there is final: asking again answers the same"
    );
}

#[test]
fn a_served_site_fault_reads_as_a_fault_and_is_tried_three_times() {
    let (d, base) = scratch();
    let _ = d;
    let dir = format!("{base}/images");
    let w = served_site("Words only.", "alice", Relation::Member);
    let faulty = Faulty::new(FakeSite::new(&w)).on(Op::Tickets(TicketsOp::Ticket), Fault::Timeout);
    let mut tickets = served_handle(&faulty);
    let run = run_of(&dir, "", "");
    assert_eq!(
        issue_served(&run, &Fake::default(), tickets.as_mut(), &mut None, false),
        Err("the issue could not be read for its images".to_string()),
        "a site that never answers leaves the empty directory, as a failed read always did"
    );
    assert_eq!(
        faulty.calls(Op::Tickets(TicketsOp::Ticket)),
        3,
        "a passing fault is a fault, not a missing issue: it is tried three times, a refusal once"
    );
}

/// The refresh note's url: the link the site's handle gives for the issue,
/// not the one built from the repository's name.
#[test]
fn a_served_refresh_note_takes_the_link_the_site_gives() {
    let (d, base) = scratch();
    let _ = d;
    let dir = format!("{base}/images");
    let record = format!("{base}/record.json");
    fs::write(
        &record,
        json!({"at": "2026-11-04T10:12:00Z", "by": "tehas", "how": "refresh", "links": [],
            "retry_context": [{"source": "refresh", "by": "tehas", "at": "2026-11-04T10:00:00Z", "text": "Merge it."}]})
        .to_string(),
    )
    .unwrap();
    let net = Fake::default();
    let mut run = run_of(&dir, "", &record);
    run.approved = "host";
    let w = served_site("Words only.", "alice", Relation::Member);
    let faulty = Faulty::new(FakeSite::new(&w));
    let mut tickets = served_handle(&faulty);
    issue_served(&run, &net, tickets.as_mut(), &mut None, false).unwrap();
    let blob: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/comments.json")).unwrap()).unwrap();
    assert_eq!(
        blob["items"][0]["url"], "https://fake.test/fake/project/t/7",
        "the note carries the link of the site that answered the read"
    );
}

#[test]
fn a_served_read_leaves_an_outsiders_links_and_takes_a_members() {
    let link = file(1, "a.png");
    let body = format!("See {link}");
    for (standing, left) in [(Relation::Member, false), (Relation::Outside, true)] {
        let (d, base) = scratch();
        let _ = d;
        let dir = format!("{base}/images");
        let w = served_site(&body, "alice", standing);
        let faulty = Faulty::new(FakeSite::new(&w));
        let mut tickets = served_handle(&faulty);
        let mut files = Some(served_files(&faulty));
        let net = Fake::default();
        let mut run = run_of(&dir, "", "");
        run.approved = "host";
        issue_served(&run, &net, tickets.as_mut(), &mut files, false).unwrap();
        let m: Value =
            serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap())
                .unwrap();
        if left {
            assert_eq!(
                m["leftOut"][0]["reason"],
                "The issue was not opened by an owner, member or collaborator, and its label was not applied by an allowed account.",
                "{standing:?}"
            );
            assert_eq!(m["images"], json!([]), "{standing:?}");
            assert!(net.fetched.borrow().is_empty(), "{standing:?}");
        } else {
            took_the_named_file(&net, m["images"][0]["link"].as_str().unwrap());
            assert_eq!(m["leftOut"], json!([]), "{standing:?}");
        }
        assert_eq!(faulty.calls(Op::Tickets(TicketsOp::Ticket)), 1);
    }
}

// --- The entry of the issue verb: the operator's site where the instance
// has one, the caller's own answer where it has none, the named refusal where
// named and cannot be had (tehas-app/tehas-factory#4373) ---

/// The fixed environment of a case, as the host's units leave it.
fn fixed(pairs: &[(String, String)]) -> impl Fn(&str) -> Option<String> {
    let owned = pairs.to_vec();
    move |name| {
        owned
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.clone())
    }
}

fn pair(name: &str, value: &str) -> (String, String) {
    (name.to_string(), value.to_string())
}

/// A home as the plugin part leaves it for the adapter branch: the
/// adapter's own program stands beside the checker.
fn adapter_home(d: &TestDir, name: &str) -> std::path::PathBuf {
    let home = d.join(name);
    fs::create_dir_all(home.join("libexec")).unwrap();
    fs::write(home.join("libexec/tehas-adapter"), "").unwrap();
    home
}

/// The `gh` stub of an entry case: its body answers the read, and its run
/// touches `marker` so a law can say whether the tool ever stood up.
fn logging_gh(d: &TestDir, body: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let marker = d.join("gh-ran");
    let gh = d.join("gh");
    tehas_core::testing::write_exe(
        &gh,
        format!(
            "#!/bin/sh\ntouch '{}'\nprintf '%s' '{}'\n",
            marker.display(),
            body
        ),
    )
    .unwrap();
    (gh, marker)
}

/// The answer of the tool as GitHub holds the member's issue.
const MEMBER_ANSWER: &str = r#"{"body":"See https://github.com/user-attachments/files/1/a.png","author_association":"MEMBER"}"#;

#[test]
fn a_served_entry_asks_the_tickets_port_and_never_the_tool() {
    let (d, base) = scratch();
    let home = adapter_home(&d, "served-home");
    let person = d.join("person-served");
    fs::create_dir_all(&person).unwrap();
    let link = file(1, "a.png");
    let w = Box::leak(Box::new(served_site(
        &format!("See {link}"),
        "alice",
        Relation::Member,
    )));
    let dir = format!("{base}/images");
    let net = Fake::default();
    let mut run = run_of(&dir, "", "");
    run.approved = "host";
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        pair(tehas_core::features::ADAPTER_SOCK_VAR, "/run/under-law"),
        pair("HOME", person.to_str().unwrap()),
    ];
    let (gh, marker) = logging_gh(&d, MEMBER_ANSWER);
    let got = issue_entry(
        &run,
        &net,
        Some(&gh.to_string_lossy()),
        &fixed(&pairs),
        Some(&home),
        &|_lookup, _home, sock_dir| {
            assert_eq!(
                sock_dir, "/run/under-law",
                "the entry hands the directory it settled"
            );
            Ok(Box::new(Faulty::new(FakeSite::new(w))) as Box<dyn Site>)
        },
    );
    got.expect("the served site answers the read");
    let m: Value =
        serde_json::from_str(&fs::read_to_string(format!("{dir}/manifest.json")).unwrap()).unwrap();
    took_the_named_file(&net, m["images"][0]["link"].as_str().unwrap());
    assert!(
        !marker.exists(),
        "a served checker starts no process of the tool"
    );
}

#[test]
fn a_refused_operator_refuses_by_name_and_starts_no_tool() {
    let (d, base) = scratch();
    let home = adapter_home(&d, "down-home");
    let person = d.join("person-down");
    fs::create_dir_all(&person).unwrap();
    let dir = format!("{base}/images");
    let net = Fake::default();
    let mut run = run_of(&dir, "", "");
    run.approved = "host";
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        pair(tehas_core::features::ADAPTER_SOCK_VAR, "/run/under-law"),
        pair("HOME", person.to_str().unwrap()),
    ];
    let (gh, marker) = logging_gh(&d, MEMBER_ANSWER);
    let got = issue_entry(
        &run,
        &net,
        Some(&gh.to_string_lossy()),
        &fixed(&pairs),
        Some(&home),
        &|_lookup, _home, _dir| Err("the adapter host is down: no answer".to_string()),
    );
    assert_eq!(
        got,
        Err("the adapter host is down: no answer".to_string()),
        "the refusal is said as the host said it"
    );
    assert!(
        !Path::new(&dir).join("manifest.json").exists(),
        "nothing was made"
    );
    assert!(
        !marker.exists(),
        "a refusal asks GitHub no other way: no tool stood up"
    );
}

#[test]
fn a_drop_in_that_names_no_socket_directory_refuses_by_name() {
    let (d, base) = scratch();
    let home = adapter_home(&d, "drop-home");
    let person = d.join("person-drop");
    let drop_in = person
        .join(".config/systemd/user/tehas-dispatch.service.d")
        .join("tehas-adapter.conf");
    fs::create_dir_all(drop_in.parent().unwrap()).unwrap();
    fs::write(&drop_in, "[Service]\nExecStart=/usr/bin/true\n").unwrap();
    let dir = format!("{base}/images");
    let net = Fake::default();
    let mut run = run_of(&dir, "", "");
    run.approved = "host";
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        pair("HOME", person.to_str().unwrap()),
    ];
    let (gh, marker) = logging_gh(&d, MEMBER_ANSWER);
    let got = issue_entry(
        &run,
        &net,
        Some(&gh.to_string_lossy()),
        &fixed(&pairs),
        Some(&home),
        &|_lookup, _home, _dir| unreachable!("no directory was settled, so no host is asked"),
    );
    let why = got.expect_err("a drop in that names nothing is refused, not skipped");
    assert!(
        why.contains("names no TEHAS_ADAPTER_SOCK_DIR"),
        "the refusal is the drop in's own words: {why}"
    );
    assert!(!marker.exists(), "the refusal sends no reader of its own");
}

#[test]
fn unserved_the_entry_refuses_a_read_the_caller_cannot_carry() {
    let (d, base) = scratch();
    let dir = format!("{base}/images");
    let net = Fake::default();
    let mut run = run_of(&dir, "", "");
    run.approved = "host";
    let (gh, marker) = logging_gh(&d, MEMBER_ANSWER);
    let got = issue_entry(
        &run,
        &net,
        Some(&gh.to_string_lossy()),
        &fixed(&[]),
        None,
        &|_lookup, _home, _dir| unreachable!("the direct path asks no operator"),
    );
    assert_eq!(
        got,
        Err("the issue could not be read for its images".to_string()),
        "no answer and no operator: the read is refused"
    );
    assert!(!marker.exists(), "the refused read starts no tool");
}

#[test]
fn an_installed_host_with_no_directory_named_refuses_the_read() {
    let (d, base) = scratch();
    let home = adapter_home(&d, "nodir-home");
    let person = d.join("person-nodir");
    fs::create_dir_all(&person).unwrap();
    let dir = format!("{base}/images");
    let net = Fake::default();
    let mut run = run_of(&dir, "", "");
    run.approved = "host";
    let pairs = vec![
        pair(tehas_core::features::TEST_VAR, "adapter"),
        pair("HOME", person.to_str().unwrap()),
    ];
    let (gh, marker) = logging_gh(&d, MEMBER_ANSWER);
    let got = issue_entry(
        &run,
        &net,
        Some(&gh.to_string_lossy()),
        &fixed(&pairs),
        Some(&home),
        &|_lookup, _home, _dir| unreachable!("no directory was settled, so no host is asked"),
    );
    assert_eq!(
        got,
        Err("the issue could not be read for its images".to_string()),
        "with the plugin part never run, the refusal says no answer was had"
    );
    assert!(
        !marker.exists(),
        "the read went to no tool, and to no operator either"
    );
}

/// The net of a files ask that faulted, or answered empty: it offers no
/// list, fetches nothing it was not asked to, and keeps the ask's words.
#[derive(Default)]
struct Asked {
    said: Option<String>,
}

impl Net for Asked {
    fn fetch(&self, _link: &str, _file: &str, _most: i64) -> i32 {
        unreachable!("nothing may be fetched over an ask that faulted or an empty list")
    }
    fn sniff(&self, _file: &str) -> Result<Sniffed, Failure> {
        unreachable!("a list that was not given is fetched from nothing")
    }
    fn unpack(&self, _args: &[String]) -> Result<Vec<Unzipped>, Failure> {
        unreachable!("a list that was not given is fetched from nothing")
    }
    fn listed(&self, _text: &str) -> Vec<String> {
        Vec::new()
    }
    fn ask_said(&self) -> String {
        self.said.clone().unwrap_or_default()
    }
}

/// An image directory whose session holds nothing yet.
fn empty_session(dir: &str) {
    fs::create_dir_all(dir).unwrap();
    let manifest = json!({"images": [], "files": [], "leftOut": [], "issue": 7, "approval": null, "leftOutMore": 0});
    fs::write(format!("{dir}/manifest.json"), manifest.to_string()).unwrap();
}

/// A files ask that faulted gives the checker its own words, with the
/// reason the port gave: the answer is never told as the site listing
/// nothing, and nothing is fetched over an ask that faulted.
#[test]
fn a_failed_files_ask_says_the_files_could_not_be_asked_for_and_never_the_not_listed_sentence() {
    let o = Outcome::Unread(Unread::TooLarge);
    let said = asked_said(&o);
    assert!(
        said.starts_with(NOT_ASKED) && said.contains(o.line()),
        "{said}"
    );
    assert!(!said.contains(NOT_LISTED), "{said}");
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    empty_session(&dir);
    let text = format!("{base}/reply");
    let png = file(2, "b.png");
    fs::write(&text, format!("see {png}")).unwrap();
    let run = AnswerRun {
        dir: &dir,
        text: &text,
        id: "42",
        wants: ALL,
    };
    let net = Asked { said: Some(said) };
    let (new, left) = answer(&run, &net, NOT_LISTED).unwrap();
    assert_eq!(new, "");
    assert!(
        left.starts_with(NOT_ASKED) && left.contains(o.line()),
        "{left}"
    );
    assert!(!left.contains(NOT_LISTED), "{left}");
    assert!(
        !left.contains("b.png"),
        "the reply's links are not known over an ask that faulted: {left}"
    );
}

/// An ask that answered, empty, keeps the empty list: the answer says the
/// site lists nothing, and no ask-fault word stands behind an answer that
/// did come.
#[test]
fn the_answered_empty_list_stays_empty_and_no_ask_fault_is_invented_behind_it() {
    let (_scratch, base) = scratch();
    let dir = format!("{base}/images");
    empty_session(&dir);
    let text = format!("{base}/reply");
    let png = file(3, "c.png");
    fs::write(&text, format!("see {png}")).unwrap();
    let run = AnswerRun {
        dir: &dir,
        text: &text,
        id: "42",
        wants: ALL,
    };
    let net = Asked::default();
    let (new, left) = answer(&run, &net, NOT_LISTED).unwrap();
    assert_eq!(new, "");
    assert_eq!(
        left, NOT_LISTED,
        "the site's own empty answer, told as its word"
    );
    assert!(!left.contains(NOT_ASKED), "{left}");
}
