//! attach: the files attached to an issue, fetched and judged by a program and
//! not by the shell, and what a cycle was given, said as text. tehas-cycle
//! runs it as $TEHAS_HOME/libexec/attach for tehas work, and the console for
//! tehas plan and tehas dev. It reads no setting save
//! the one every opener reads: the adapter host's rule (the socket
//! directory of the environment or of the dispatcher's drop in) says who
//! answers the issue read of `issue` and the fetches of `issue` and
//! `answer`, on the console's socket, or on the cycles' where the cycle
//! that started it marked it so. The caller passes each other as a
//! flag, the approval word (rule 5) among them. No verb holds a token:
//! `issue` and `answer` bring down only what the site's own attachments
//! answer lists, through the adapter host's socket as this program's own
//! caller with read scope alone, and they
//! read what was fetched through `sniff` and `unpack` run as a child with no
//! environment (src/take.rs).
//!
//!   attach sniff <file>
//!     What the bytes of a regular file say. Answers
//!     {"api":1,"verb":"sniff","ok":true,"bytes":N,"sha256":"<hex>",
//!      "image":"png"|"jpg"|"gif"|"webp"|null,"zip":bool,"text":bool}.
//!     image is what the first bytes say, zip is true for the four bytes that
//!     start an archive, text is true for valid UTF-8 with no NUL byte.
//!   attach unpack <zip> <dir> --max-bytes N --max-files N
//!     The archive into <dir>, by the rules in src/unpack.rs. Answers
//!     {"api":1,"verb":"unpack","ok":true,"entries":[...]}, one entry per
//!     entry of the archive in its order: {"name","kind","bytes","sha256",
//!     "image","text"} for a file written under <dir>, {"skip","reason"} for
//!     one left out.
//!   attach said <dir> <what> --reads R --build PATH
//!     The comment on what <dir>/manifest.json gave a <what>. --reads is what
//!     the sandbox image says of its pi-rukas, --build the script that records
//!     it. Answers {"api":1,"verb":"said","ok":true,"text":"..."|null}.
//!   attach comments <issue> <dir> --record PATH --repo R
//!     Remake <dir> with comments.json of the approval record and a manifest
//!     that lists no file, for a retry of an instance that gives a cycle no
//!     images and no files. Answers "why" as issue does, and "count" and
//!     "dropped", the comments the blob holds and the oldest it left out.
//!   attach changed <kept manifest> <manifest>
//!     Answers "link": the first link that gave other bytes under the same
//!     approval, or null, also when a manifest cannot be read.
//!   attach left-out <issue> <file> <record> --images 0|1 --files 0|1
//!     What a cycle given nothing was not given, into <file> whole or not at
//!     all. --images and --files are the instance's settings; a cycle, which
//!     gives no files, leaves --files out. Answers "gap": the line that says
//!     it, or null when there is nothing to say.
//!
//!   attach issue <issue> <dir> --approved WORD --record PATH --repo R
//!       --images 0|1 --files 0|1 --zips 0|1 --attach PATH
//!     Remake <dir> from what the issue links, with a manifest.json. The issue
//!     as JSON on standard input; given nothing, the read asks this instance's
//!     operator's tickets port where it has one, and the host's tool elsewhere;
//!     a refusal of the operator is the answer, with no read of our own behind
//!     it. --approved is
//!     the word `approved`, or the links of an outsider's issue are left out.
//!     --attach is this program, run as the child that reads what was fetched.
//!     What the site's own attachments answer lists is brought down through
//!     the adapter host's socket; anything else the text links is named left
//!     out with its place in the text. Answers "why":
//!     null, or the reason nothing may start.
//!   attach answer <dir> <reply file> <comment id> --images 0|1 --files 0|1
//!       --zips 0|1 --attach PATH
//!     Add to a session's <dir> what the reply links. Answers "why", and "new"
//!     and "left", the lines that say what was added and what was left out.
//!
//! The rules of said, changed and left-out are in src/given.rs, those of
//! issue and answer in src/take.rs, and those of comments.json in
//! src/comments.rs, all in the library of src/lib.rs with the link rule and
//! the fetch. Each answers one line on
//! standard output. Exit: 0 the answer; 64 an argument the verb does not know;
//! 1 the file cannot be read (`attach: unreadable: ...`, which for unpack is an
//! archive it cannot read and nothing was written) or <dir> or <file> cannot be
//! written (`attach: unwritable: ...`).

use attach::{given, sniff, take, unpack, zip};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::exit;

/// The most bytes of an archive read at all: a fetch is capped well below it.
const MAX_ARCHIVE: u64 = 64 * 1024 * 1024;

fn usage(why: &str) -> ! {
    eprintln!("attach: usage: {why}");
    eprintln!("usage: attach sniff <file> | attach unpack <zip> <dir> --max-bytes N --max-files N");
    eprintln!("       attach said <dir> <what> --reads R --build PATH");
    eprintln!("       attach comments <issue> <dir> --record PATH --repo R");
    eprintln!("       attach changed <kept manifest> <manifest>");
    eprintln!("       attach left-out <issue> <file> <record> --images 0|1 --files 0|1");
    eprintln!("       attach issue <issue> <dir> --approved WORD --record PATH --repo R --images 0|1 --files 0|1 --zips 0|1 --attach PATH");
    eprintln!("       attach answer <dir> <reply file> <comment id> --images 0|1 --files 0|1 --zips 0|1 --attach PATH");
    exit(64);
}

fn refuse(word: &str, why: &str) -> ! {
    eprintln!("attach: {word}: {why}");
    exit(1);
}

fn answer(verb: &str, mut v: Value) {
    v["api"] = json!(1);
    v["verb"] = json!(verb);
    v["ok"] = json!(true);
    tehas_core::outln!("{v}");
}

/// A regular file and not a link, opened for reading.
fn open_file(path: &str) -> fs::File {
    match fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_file() => {}
        Ok(_) => refuse("unreadable", &format!("{path} is not a regular file")),
        Err(e) => refuse("unreadable", &format!("{path}: {e}")),
    }
    fs::File::open(path).unwrap_or_else(|e| refuse("unreadable", &format!("{path}: {e}")))
}

fn sniff_verb(args: &[String]) {
    let [path] = args else { usage("sniff <file>") };
    let mut file = open_file(path);
    let mut sniffer = sniff::Sniffer::default();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => sniffer.feed(&buf[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => refuse("unreadable", &format!("{path}: {e}")),
        }
    }
    let s = sniffer.finish();
    answer(
        "sniff",
        json!({"bytes": s.bytes, "sha256": s.sha256, "image": s.image, "zip": s.zip, "text": s.text}),
    );
}

fn unpack_verb(args: &[String]) {
    let mut pos = Vec::new();
    let (mut max_bytes, mut max_files) = (None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--max-bytes" => {
                let v = it.next().and_then(|v| v.parse::<u64>().ok());
                max_bytes = Some(v.unwrap_or_else(|| usage("--max-bytes needs a whole number")));
            }
            "--max-files" => {
                let v = it.next().and_then(|v| v.parse::<i64>().ok());
                max_files = Some(v.unwrap_or_else(|| usage("--max-files needs a whole number")));
            }
            s if s.starts_with("--") => usage(&format!("unpack does not know {s}")),
            _ => pos.push(a),
        }
    }
    let ([zip, dir], Some(max_bytes), Some(max_files)) = (pos.as_slice(), max_bytes, max_files)
    else {
        usage("unpack <zip> <dir> --max-bytes N --max-files N")
    };
    let mut data = Vec::new();
    let file = open_file(zip);
    if let Err(e) = file.take(MAX_ARCHIVE + 1).read_to_end(&mut data) {
        refuse("unreadable", &format!("{zip}: {e}"));
    }
    if data.len() as u64 > MAX_ARCHIVE {
        refuse("unreadable", &format!("{zip} is over {MAX_ARCHIVE} bytes"));
    }
    let archive = zip::Archive::open(&data)
        .unwrap_or_else(|why| refuse("unreadable", &format!("{zip}: {why}")));
    let entries = unpack::unpack(&archive, Path::new(dir), max_bytes, max_files)
        .unwrap_or_else(|e| refuse("unwritable", &format!("{dir}: {e}")));
    answer("unpack", json!({"entries": entries}));
}

/// The arguments that are no flag, and the value of each flag in `known`, in
/// that order; a flag not given is empty.
fn flagged<'a, const N: usize>(
    verb: &str,
    args: &'a [String],
    known: [&str; N],
) -> (Vec<&'a str>, [&'a str; N]) {
    let mut pos = Vec::new();
    let mut values = [""; N];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match known.iter().position(|k| k == a) {
            Some(i) => match it.next() {
                Some(v) => values[i] = v,
                None => usage(&format!("{a} needs a value")),
            },
            None if a.starts_with("--") => usage(&format!("{verb} does not know {a}")),
            None => pos.push(a.as_str()),
        }
    }
    (pos, values)
}

fn refused<T>(r: Result<T, given::Refused>) -> T {
    r.unwrap_or_else(|(word, why)| refuse(word, &why))
}

fn said_verb(args: &[String]) {
    let (pos, [reads, build]) = flagged("said", args, ["--reads", "--build"]);
    let [dir, what] = pos.as_slice() else {
        usage("said <dir> <what> --reads R --build PATH")
    };
    let text = refused(given::said_of(dir, what, reads, build));
    answer("said", json!({"text": text}));
}

fn comments_verb(args: &[String]) {
    let (pos, [record, repo]) = flagged("comments", args, ["--record", "--repo"]);
    let ([issue, dir], false) = (pos.as_slice(), record.is_empty()) else {
        usage("comments <issue> <dir> --record PATH --repo R")
    };
    let run = take::CommentsRun {
        issue,
        dir,
        record,
        repo,
    };
    let v = match take::comments_only(&run) {
        Ok((count, dropped)) => json!({"why": null, "count": count, "dropped": dropped}),
        Err(why) => json!({"why": why, "count": 0, "dropped": 0}),
    };
    answer("comments", v);
}

fn changed_verb(args: &[String]) {
    let [kept, new] = args else {
        usage("changed <kept manifest> <manifest>")
    };
    answer("changed", json!({"link": given::changed_of(kept, new)}));
}

fn left_out_verb(args: &[String]) {
    let (pos, [images, files]) = flagged("left-out", args, ["--images", "--files"]);
    let [issue, file, record] = pos.as_slice() else {
        usage("left-out <issue> <file> <record> --images 0|1 --files 0|1")
    };
    let gap = refused(given::left_out(issue, file, record, images, files));
    answer("left-out", json!({"gap": gap}));
}

fn issue_verb(args: &[String]) {
    let (pos, [approved, record, repo, images, files, zips, program]) = flagged(
        "issue",
        args,
        [
            "--approved",
            "--record",
            "--repo",
            "--images",
            "--files",
            "--zips",
            "--attach",
        ],
    );
    let [issue, dir] = pos.as_slice() else {
        usage("issue <issue> <dir> and its flags")
    };
    let mut data = Vec::new();
    if let Err(e) = std::io::stdin().read_to_end(&mut data) {
        refuse("unreadable", &format!("standard input: {e}"));
    }
    let run = take::IssueRun {
        issue,
        dir,
        repo,
        approved,
        record,
        wants: take::Wants::of(images, files, zips),
        data: &String::from_utf8_lossy(&data),
    };
    let net = take::Children::new(program);
    let home = std::env::var_os("TEHAS_HOME")
        .filter(|h| !h.is_empty())
        .map(std::path::PathBuf::from);
    let why = take::issue_entry(
        &run,
        &net,
        None,
        &tehas_core::features::env_lookup,
        home.as_deref(),
        &operator_site,
    )
    .err();
    answer("issue", json!({"why": why}));
}

/// Open this instance's operator site to read its issues: the console's
/// own caller socket, or the cycles' where the cycle that started it set
/// its mark ([`tehas_adapter_api::sockets::console_cycle_or_dispatch`],
/// the one pick the operator's site of the console makes too), so its
/// connection counts with the cycles' and takes no place the host keeps
/// for the console. The dispatcher's mark never reaches it: its closed
/// start drops it. At the directory the entry settled, asking as the
/// factory. The checker records no project of its own: it is given the
/// issue to speak of, so the site is asked bare. A host that is down or
/// silent is the refusal, in its own words: the read then asks GitHub no
/// other way.
fn operator_site(
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    dir: &str,
) -> Result<Box<dyn tehas_ports::Site>, String> {
    let ask = |name: &str| {
        if name == tehas_adapter_api::operator::SOCK_DIR {
            Some(dir.to_string())
        } else {
            lookup(name)
        }
    };
    // The direct arm, the operator's shape: the entry's hosts and the host
    // row's kept token, and the file's law: where the instance's own file
    // names an upstream the stamp could not be made from, the checker
    // refuses by name rather than dial the entry and take a factory behind
    // an industry for a standalone one.
    let socket = tehas_adapter_api::sockets::console_cycle_or_dispatch(lookup);
    let keys = match tehas_adapter_api::stamp::lender(socket, lookup) {
        Some(keys) => Some(keys),
        None => {
            tehas_core::features::direct_allowed(lookup)?;
            // The ask goes through the home's own command, which loads
            // the instance's settings itself: this program's environment
            // is closed and holds none of them. The desk asks only where
            // it has something kept to ask about, as the operator's arm
            // does.
            use tehas_core::token_ask::{kept_folder, whole_token_ask, Program, Row};
            let program = Program::Home(home.map(Into::into).unwrap_or_default());
            let kept = kept_folder(&program, Row::Host, None, lookup);
            let stands = kept.as_ref().is_some_and(|dir| dir.is_dir());
            if !stands {
                let at = kept.unwrap_or_default();
                eprintln!(
                    "attach: no folder keeps a token at {}, so the checker carries no token",
                    at.display()
                );
            }
            let inner = stands.then(|| {
                let ask_token = whole_token_ask(program, Row::Host, None, lookup);
                tehas_adapter_api::holder::lender(
                    Box::new(ask_token),
                    Box::new(|why| eprintln!("attach: {why}, so the checker carries no token")),
                    Box::new(std::time::Instant::now),
                )
            });
            tehas_adapter_api::direct::lender(
                tehas_core::features::release_entry_hosts(),
                inner,
                &|why| eprintln!("attach: {why}, so the checker dials no host"),
            )
        }
    };
    tehas_adapter_api::operator::connect_with(
        &ask,
        socket,
        Ok(None),
        home.and_then(|home| tehas_core::accounts::bot(home).1),
        keys,
    )
    .map(|site| Box::new(site) as Box<dyn tehas_ports::Site>)
    .map_err(|down| down.why)
}

fn answer_verb(args: &[String]) {
    let (pos, [images, files, zips, program]) = flagged(
        "answer",
        args,
        ["--images", "--files", "--zips", "--attach"],
    );
    let [dir, text, id] = pos.as_slice() else {
        usage("answer <dir> <reply file> <comment id> and its flags")
    };
    let run = take::AnswerRun {
        dir,
        text,
        id,
        wants: take::Wants::of(images, files, zips),
    };
    let net = take::Children::new(program);
    let home = std::env::var_os("TEHAS_HOME")
        .filter(|h| !h.is_empty())
        .map(std::path::PathBuf::from);
    let v = match take::answer_entry(
        &run,
        &net,
        &tehas_core::features::env_lookup,
        home.as_deref(),
        &operator_site,
    ) {
        Ok((new, left)) => json!({"why": null, "new": new, "left": left}),
        Err(why) => json!({"why": why, "new": "", "left": ""}),
    };
    answer("answer", v);
}

fn main() {
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|a| {
            a.into_string()
                .unwrap_or_else(|_| usage("an argument that is not UTF-8"))
        })
        .collect();
    match args.first().map(String::as_str) {
        Some("sniff") => sniff_verb(&args[1..]),
        Some("unpack") => unpack_verb(&args[1..]),
        Some("said") => said_verb(&args[1..]),
        Some("comments") => comments_verb(&args[1..]),
        Some("changed") => changed_verb(&args[1..]),
        Some("left-out") => left_out_verb(&args[1..]),
        Some("issue") => issue_verb(&args[1..]),
        Some("answer") => answer_verb(&args[1..]),
        Some(other) => usage(&format!("no verb {other}")),
        None => usage("no verb"),
    }
}

#[cfg(test)]
mod tests {
    use super::operator_site;
    use std::sync::Arc;
    use tehas_adapter_api::serve::Served;
    use tehas_adapter_api::sockets::Socket;
    use tehas_ports::fake::{FakeSite, World};
    use tehas_ports::{Actor, Caller, Item, Scope};

    /// The closed environment the checker is started with passes the tests'
    /// resolver, so a checker a test's program starts asks the machine's
    /// resolver nothing (tehas-app/tehas-factory#5771).
    #[test]
    fn the_checkers_closed_environment_passes_the_tests_resolver() {
        let name = tehas_adapter_api::names::TEST_RESOLVER;
        std::env::set_var(name, tehas_core::testing::RESOLVER);
        let out = tehas_core::attach_env::start("printenv")
            .arg(name)
            .output()
            .expect("printenv runs");
        let given = String::from_utf8_lossy(&out.stdout);
        assert_eq!(given.trim_end(), tehas_core::testing::RESOLVER);
    }

    /// The checker of a factory that stands alone is answered by its
    /// healthy host and not with unavailable: the connect carries the
    /// entry's hosts, and the token command of this host is asked once for
    /// the host row bare, so the kept token rides the read.
    #[test]
    fn the_checker_connect_carries_the_addresses_and_the_token() {
        // The connect asks the direct path's names in this process: the
        // tests' resolver answers them, never the machine's.
        std::env::set_var(
            tehas_adapter_api::names::TEST_RESOLVER,
            tehas_core::testing::RESOLVER,
        );
        let w = World::new().ticket(12, |t| t.title("law"));
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        let home = std::env::temp_dir().join(format!("attach-law-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let kept = tehas_core::home::Home::new(home.clone())
            .token_dir(tehas_core::token_ask::Row::Host.kept_dir());
        std::fs::create_dir_all(&kept).expect("the row's folder");
        std::fs::write(kept.join("token"), "ghs_law_line\n").expect("the token kept");
        std::fs::write(
            kept.join("token.expires"),
            format!("{}\n", tehas_core::time::now() + 86400),
        )
        .expect("the end kept");
        let record = home.join("asked");
        let bin = home.join("bin/tehasbot");
        std::fs::create_dir_all(bin.parent().expect("the folder of the command")).expect("made");
        tehas_core::testing::write_exe(
            &bin,
            format!(
                "#!/bin/sh\necho \"$0 $*\" >> '{}'\nprintf '%s\\n' 'ghs_law_line'",
                record.display()
            ),
        )
        .expect("the law's command stands");
        let lookup = |_: &str| None;
        let dir = served
            .dir()
            .to_str()
            .expect("the name is plain text")
            .to_string();
        let site =
            operator_site(&lookup, Some(&home), &dir).expect("the served host answers the checker");
        let mut handle = site
            .tickets(&Actor::Ours(Scope::Read), Caller::new("attach"))
            .expect("the served host serves the read");
        assert!(
            matches!(
                handle.what_is(std::num::NonZeroU64::new(12).expect("twelve")),
                Ok(Item::Ticket(_))
            ),
            "a healthy host is not answered unavailable"
        );
        let asked = std::fs::read_to_string(&record)
            .expect("the connect asked the token command of the host");
        assert_eq!(
            asked.trim(),
            format!("{} adapter-token", bin.display()),
            "the host's own row, asked once"
        );
        drop(served);
        let _ = std::fs::remove_dir_all(&home);
    }

    /// The checker a cycle runs, marked so by the cycle's start, rides
    /// the cycles' socket, where its connection counts with the cycles'
    /// and takes no place the host keeps for the console. Any other run,
    /// and a mark of any other word, rides the console's socket: here the
    /// console's is gone, so such a checker is not answered.
    #[test]
    fn a_cycles_checker_rides_the_cycles_socket_and_no_other_run_does() {
        // The connect asks the direct path's names in this process: the
        // tests' resolver answers them, never the machine's.
        std::env::set_var(
            tehas_adapter_api::names::TEST_RESOLVER,
            tehas_core::testing::RESOLVER,
        );
        let w = World::new().ticket(12, |t| t.title("law"));
        let served = Served::temp(Arc::new(FakeSite::new(&w))).expect("the sockets bind");
        std::fs::remove_file(served.dir().join(Socket::Console.name()))
            .expect("the console's socket taken away");
        let dir = served.dir().to_str().expect("plain text").to_string();
        let marked = |word: Option<&'static str>| {
            move |name: &str| match name {
                "TEHAS_ADAPTER_UPSTREAM" => Some("direct".to_string()),
                _ if name == tehas_adapter_api::sockets::CYCLE_MARK => word.map(str::to_string),
                _ => None,
            }
        };
        let cycle = marked(Some(Socket::Cycle.name()));
        let site = operator_site(&cycle, None, &dir).expect("the cycles' socket answers");
        let mut handle = site
            .tickets(&Actor::Ours(Scope::Read), Caller::new("attach"))
            .expect("the cycles' socket serves the read");
        assert!(
            matches!(
                handle.what_is(std::num::NonZeroU64::new(12).expect("twelve")),
                Ok(Item::Ticket(_))
            ),
            "a cycle's checker is answered on the cycles' socket"
        );
        for word in [
            None,
            Some("console.sock"),
            Some("dispatch.sock"),
            Some("cycle"),
        ] {
            let other = marked(word);
            assert!(
                operator_site(&other, None, &dir).is_err(),
                "{word:?}: the checker rode no socket but the console's"
            );
        }
    }
}
