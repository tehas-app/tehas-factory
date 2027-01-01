//! The account a private plugin's repository is asked with
//! (tehas-app/tehas-factory#5861): a token of the adapter's app that reads
//! that repository alone, made for one command and kept nowhere. It stands
//! between what asks a repository and what runs git, so the fetch of a
//! commit and the question for a tag go out the same way.

use super::exec::{Cmd, Done, Exec, Lent};
use super::versions::TIMED_OUT;
use crate::github::NoReader;
use tehas_ports::Secret;

type Reader = Result<(String, Secret), NoReader>;

/// An [`Exec`] whose git goes out with the app's account to a repository of
/// the app's own code host, and as before to every other.
pub struct WithAccount<'a> {
    x: &'a mut dyn Exec,
    /// The code host's address. None: no repository is one of its.
    origin: Option<String>,
    reader: &'a (dyn Fn(&str) -> Reader + Sync),
}

impl<'a> WithAccount<'a> {
    pub fn new(
        x: &'a mut dyn Exec,
        origin: Option<String>,
        reader: &'a (dyn Fn(&str) -> Reader + Sync),
    ) -> WithAccount<'a> {
        WithAccount { x, origin, reader }
    }

    /// `x` with the account of this instance's app.
    pub fn of_the_app(x: &'a mut dyn Exec) -> WithAccount<'a> {
        let origin = tehas_core::sandbox::adapter_origin().ok();
        WithAccount::new(x, origin, &crate::github::reader_of)
    }

    /// `x` on a host whose app has no code host: no account for any.
    #[cfg(test)]
    pub fn of_no_app(x: &'a mut dyn Exec) -> WithAccount<'a> {
        WithAccount::new(x, None, &crate::github::reader_of)
    }
}

/// The repository `<owner>/<name>` at `url`, when `origin` holds it: the
/// host whole, in any case of its letters, and nothing after the name but
/// `.git` and one slash.
fn held_by<'u>(origin: &str, url: &'u str) -> Option<&'u str> {
    let host = url.get(..origin.len())?;
    let path = url[origin.len()..].strip_prefix('/')?;
    let path = path.strip_suffix('/').unwrap_or(path);
    let path = path.strip_suffix(".git").unwrap_or(path);
    let (owner, name) = path.split_once('/')?;
    let word = |w: &str| !["", ".", ".."].contains(&w) && !w.contains('/');
    let whole = word(owner) && word(name);
    (origin.starts_with("https://") && host.eq_ignore_ascii_case(origin) && whole).then_some(path)
}

/// A command as it goes out, with the repository it asks and why it has no
/// account, where the code host is the app's.
struct Out {
    cmd: Cmd,
    asked: Option<(String, Option<NoReader>)>,
}

fn out(origin: Option<&str>, reader: &(dyn Fn(&str) -> Reader + Sync), cmd: &Cmd) -> Out {
    let mut cmd = cmd.clone();
    let url = cmd.asks.clone().unwrap_or_default();
    let Some(repo) = origin.and_then(|o| held_by(o, &url)) else {
        return Out { cmd, asked: None };
    };
    let without = match reader(repo) {
        Ok((user, token)) => {
            cmd.lent = Some(Lent::new(&url, &user, &token));
            None
        }
        Err(why) => Some(why),
    };
    match without {
        Some(NoReader::Dropped) => eprintln!(
            "tehas: the token the code host gave for {repo} was not for reading it alone, and is dropped"
        ),
        Some(NoReader::Failed(why)) => {
            eprintln!("tehas: {repo} is asked without the account of the adapter's app: {why}");
        }
        _ => {}
    }
    let asked = Some((repo.to_string(), without));
    Out { cmd, asked }
}

/// The end of a command that asked a repository of the app's code host. What
/// git said is told in our words where we know them. The rest is git's own,
/// as for any other host, but never of a run that had the account.
fn told(mut done: Done, asked: Option<(String, Option<NoReader>)>, cmd: &Cmd) -> Done {
    if done.ok {
        return done;
    }
    let Some((repo, without)) = asked else {
        // Another host's words stay git's own, but for the one end that has a
        // cure and that a cut would hide.
        if let Some(url) = cmd.asks.as_deref().filter(|_| moved(done.words_as_said())) {
            done.why = Some(elsewhere(url));
        }
        return done;
    };
    // Where git gave no end the host says why, and holds nothing of git's words.
    done.why = why(&done, &repo, without).or(done.why);
    if done.why.is_none() && without.is_none() {
        let end = done
            .exit
            .map_or("no exit code".to_string(), |n| n.to_string());
        done.why = Some(format!(
            "git ended with {end}, asked with the account of the adapter's app"
        ));
    }
    done
}

/// Whether git ended at a redirect it does not follow.
fn moved(words: &str) -> bool {
    ["returned error: 30", "url base from redirection"]
        .iter()
        .any(|w| words.contains(w))
}

fn elsewhere(repo: &str) -> String {
    format!("the code host sends {repo} elsewhere, and no redirect is followed: name its address of today")
}

fn why(done: &Done, repo: &str, without: Option<NoReader>) -> Option<String> {
    if done.exit == Some(TIMED_OUT) {
        return Some("it did not end in its time".to_string());
    }
    // The repository's own name is none of git's words.
    let words = done.words_as_said().replace(repo, "");
    let said = |all: &[&str]| all.iter().any(|w| words.contains(w));
    if said(&["not our ref", "couldn't find remote ref"]) {
        return Some(format!("{repo} has no such commit"));
    }
    if moved(&words) {
        return Some(elsewhere(repo));
    }
    if said(&["certificate"]) {
        return Some("the code host's certificate could not be checked".to_string());
    }
    if said(&["No space left on device"]) {
        return Some("no space is left on this host".to_string());
    }
    if said(&[
        "returned error: 407",
        "from proxy after CONNECT",
        "CONNECT tunnel failed",
    ]) {
        return Some("this host's proxy refused it".to_string());
    }
    if said(&["returned error: 429"]) {
        return Some("the code host takes no more questions for now".to_string());
    }
    if said(&[
        "Could not resolve",
        "Failed to connect",
        "Couldn't connect",
        "Connection refused",
        "Connection reset",
        "Connection timed out",
        "Operation timed out",
        "returned error: 5",
    ]) {
        return Some("the code host was not reached, or has a fault of its own".to_string());
    }
    let refused = [
        "could not read Username",
        "Authentication failed",
        "not found",
        "returned error: 401",
        "returned error: 403",
        "returned error: 404",
    ];
    if !said(&refused) {
        return None;
    }
    let private = format!("{repo} is private or is not there");
    Some(match without {
        None => format!("the account of the adapter's app may not read {repo}, there is none, or git's settings here change its address"),
        Some(NoReader::NotInstalled) => format!("{private}, and the adapter's app is not installed on it: install the app on it"),
        Some(NoReader::Upstream) => format!("{private}, and an instance with TEHAS_ADAPTER_UPSTREAM set has no account to fetch a private plugin with"),
        Some(NoReader::Dropped) => format!("{private}, and the token the code host gave was not for reading it alone"),
        Some(NoReader::Failed(why)) => format!("{private}, and the adapter's app has no account for it: {why}"),
    })
}

impl Exec for WithAccount<'_> {
    fn run(&mut self, cmd: &Cmd) -> Done {
        let Out { cmd, asked } = out(self.origin.as_deref(), self.reader, cmd);
        told(self.x.run(&cmd), asked, &cmd)
    }

    fn run_all(&mut self, cmds: &[Cmd]) -> Vec<Done> {
        let (origin, reader) = (self.origin.as_deref(), self.reader);
        let bare = |c: &Cmd| Out {
            cmd: c.clone(),
            asked: None,
        };
        // All at once, as the questions themselves: together they take as long
        // as the slowest.
        let outs: Vec<Out> = std::thread::scope(|s| {
            let made: Vec<_> = cmds
                .iter()
                .map(|c| s.spawn(move || out(origin, reader, c)))
                .collect();
            let ends = made.into_iter().zip(cmds);
            ends.map(|(m, c)| m.join().unwrap_or_else(|_| bare(c)))
                .collect()
        });
        let (cmds, asked): (Vec<_>, Vec<_>) = outs.into_iter().map(|o| (o.cmd, o.asked)).unzip();
        self.x
            .run_all(&cmds)
            .into_iter()
            .zip(asked)
            .zip(&cmds)
            .map(|((d, a), c)| told(d, a, c))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::super::exec::fake::{exited, ok};
    use super::super::exec::{Git, Host};
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::sync::Mutex;

    const ORIGIN: &str = "https://code.example";

    /// Keeps each command as it went out, and answers all with one end.
    struct Seen(Vec<Cmd>, Done);

    impl Exec for Seen {
        fn run(&mut self, cmd: &Cmd) -> Done {
            self.0.push(cmd.clone());
            self.1.clone()
        }
    }

    fn asks(url: &str) -> Cmd {
        Cmd {
            asks: Some(url.to_string()),
            ..Cmd::git(Git::Fetch, vec!["x".to_string()])
        }
    }

    fn token(repo: &str) -> Reader {
        Ok(("test-u".to_string(), Secret::new(format!("test-{repo}"))))
    }

    /// What git said decides as it came, and none of it is told.
    #[test]
    fn words_that_are_not_shown_still_say_what_failed() {
        for (said, want) in [
            (
                "fatal: robot@host.example: upload-pack: not our ref 01",
                "has no such commit",
            ),
            (
                "fatal: robot@host.example returned error: 301",
                "its address of today",
            ),
            (
                "fatal: robot@host.example server certificate",
                "certificate",
            ),
            (
                "fatal: robot@host.example: Authentication failed",
                "is private or is not there",
            ),
        ] {
            let done = exited(1, "", said);
            let why = why(&done, "a/b", Some(NoReader::NotInstalled)).unwrap_or_default();
            assert!(
                why.contains(want) && !why.contains("robot"),
                "{want}: {why}"
            );
        }
    }

    #[test]
    fn only_a_repository_of_the_apps_own_code_host_is_one_of_its() {
        for (url, want) in [
            ("https://code.example/a/b", Some("a/b")),
            ("https://CODE.example/a/b.git", Some("a/b")),
            ("https://code.example.evil.example/a/b", None),
            ("https://code.example:444/a/b", None),
            ("https://u@code.example/a/b", None),
            ("https://code.example@evil.example/a/b", None),
            ("http://code.example/a/b", None),
            ("https://code.example/a/b/c", None),
            ("https://code.example/a/b/", Some("a/b")),
            ("https://code.example/a/b.git/", Some("a/b")),
            ("https://code.example/a/b//", None),
            ("https://code.example/a/...git", None),
            ("https://code.example/../b", None),
            ("https://code.example/a", None),
            ("https://code.example/a/.git", None),
            ("https://code.example", None),
            ("https://code.exampl\u{e9}/a/b", None),
            ("", None),
        ] {
            assert_eq!(held_by(ORIGIN, url), want, "{url}");
        }
    }

    #[test]
    fn each_repository_goes_out_with_its_own_account_and_another_host_with_none() {
        let minted = Mutex::new(Vec::new());
        let reader = |repo: &str| {
            minted.lock().unwrap().push(repo.to_string());
            token(repo)
        };
        let mut x = Seen(Vec::new(), ok(""));
        let urls = [
            "https://code.example/a/b",
            "https://h.example/a/b",
            "https://code.example/a/c",
        ];
        let mut cmds: Vec<Cmd> = urls.iter().map(|u| asks(u)).collect();
        cmds.push(Cmd::new("x", vec![]));
        let mut with = WithAccount::new(&mut x, Some(ORIGIN.to_string()), &reader);
        assert_eq!(with.run_all(&cmds).len(), 4);
        with.run(&cmds[0]);
        let lent: Vec<bool> = x.0.iter().map(|c| c.lent.is_some()).collect();
        assert_eq!(lent, [true, false, true, false, true]);
        for cmd in x.0.iter().filter(|c| c.lent.is_some()) {
            let url = cmd.asks.as_deref().unwrap();
            let token = format!(
                "test-u:test-{}",
                url.trim_start_matches("https://code.example/")
            );
            let header = tehas_core::file::base64(token.as_bytes());
            let made = super::super::exec::command(cmd);
            let env: Vec<String> = made
                .get_envs()
                .filter_map(|(_, v)| Some(v?.to_string_lossy().into_owned()))
                .collect();
            assert!(
                env.contains(&format!("Authorization: Basic {header}")),
                "{url}"
            );
            assert!(env.contains(&format!("http.{url}.extraHeader")), "{url}");
        }
        let mut minted = minted.into_inner().unwrap();
        minted.sort();
        assert_eq!(minted, ["a/b", "a/b", "a/c"]);
        let shown = format!("{:?}", x.0);
        assert!(!shown.contains("test-a"), "{shown}");
        // Without a code host of the app's own nothing is minted.
        let none = |_: &str| -> Reader { panic!("minted") };
        assert!(WithAccount::new(&mut x, None, &none).run(&cmds[0]).ok);
    }

    #[test]
    fn a_refusal_says_what_is_missing_in_our_words_alone() {
        let wants = "fatal: could not read Username for 'https://code.example': SECRET";
        let absent = "remote: SECRET\nfatal: repository 'https://code.example/a/b/' not found";
        for (reader, code, err, want) in [
            (token("a/b"), 128, absent, "may not read a/b"),
            (
                Err(NoReader::NotInstalled),
                128,
                wants,
                "install the app on it",
            ),
            (
                Err(NoReader::Upstream),
                128,
                wants,
                "TEHAS_ADAPTER_UPSTREAM",
            ),
            (
                Err(NoReader::Dropped),
                128,
                wants,
                "not for reading it alone",
            ),
            (Err(NoReader::Failed("test-why")), 128, wants, "test-why"),
            (
                Err(NoReader::NotInstalled),
                128,
                "SECRET Could not resolve host: x",
                "not reached",
            ),
            (
                token("a/b"),
                128,
                "SECRET upload-pack: not our ref 01",
                "has no such commit",
            ),
            (
                token("a/b"),
                128,
                "SECRET returned error: 301",
                "its address of today",
            ),
            (
                Err(NoReader::NotInstalled),
                128,
                "SECRET server certificate",
                "certificate",
            ),
            (
                token("a/b"),
                128,
                "SECRET returned error: 503",
                "not reached",
            ),
            (token("a/b"), 3, "SECRET", "git ended with 3"),
            (token("a/b"), 124, "SECRET", "in its time"),
        ] {
            let reader = move |_: &str| match &reader {
                Ok((user, token)) => Ok((user.clone(), token.clone())),
                Err(why) => Err(*why),
            };
            let mut x = Seen(Vec::new(), exited(code, "", err));
            let mut with = WithAccount::new(&mut x, Some(ORIGIN.to_string()), &reader);
            let done = with.run(&asks("https://code.example/a/b"));
            let why = done.why.unwrap_or_default();
            assert!(why.contains(want), "{want}: {why}");
            assert!(!why.contains("SECRET"), "{why}");
            // Of another host nothing is known but a redirect.
            let other = with.run(&asks("https://h.example/a/b"));
            if err.contains("error: 301") {
                let why = other.why.unwrap_or_default();
                assert!(
                    why.contains("sends https://h.example/a/b elsewhere"),
                    "{why}"
                );
            } else {
                assert_eq!((other.words_as_said(), &other.why), (err, &None));
            }
        }
    }

    /// Where git gave no end, the host's own word for it is told.
    #[test]
    fn an_end_that_the_host_knows_is_told_by_the_host() {
        let held = Done {
            why: Some("timeout: held".to_string()),
            ..Done::default()
        };
        let mut x = Seen(Vec::new(), held);
        let reader = |_: &str| token("a/b");
        let mut with = WithAccount::new(&mut x, Some(ORIGIN.to_string()), &reader);
        let done = with.run(&asks("https://code.example/a/b"));
        assert_eq!(done.told(), "timeout: held");
    }

    #[test]
    fn a_failure_without_an_account_that_we_have_no_words_for_keeps_gits() {
        let none = |_: &str| -> Reader { Err(NoReader::NotInstalled) };
        for err in ["fatal: early EOF", "fatal: connection-pool: odd"] {
            let mut x = Seen(Vec::new(), exited(128, "", err));
            let mut with = WithAccount::new(&mut x, Some(ORIGIN.to_string()), &none);
            let done = with.run(&asks("https://code.example/a/connection-pool"));
            assert_eq!((done.words_as_said(), &done.why), (err, &None));
        }
    }

    #[test]
    fn a_refusal_reaches_the_person_whole_from_the_fetch_and_from_the_question() {
        const C: &str = "0123456789abcdef0123456789abcdef01234567";
        let home = tehas_core::testdir::TestDir::new("account-whole");
        let pin = tehas_core::plugin::Pin {
            name: "demo".to_string(),
            url: format!("{ORIGIN}/a/b"),
            commit: C.to_string(),
        };
        let none = |_: &str| -> Reader { Err(NoReader::NotInstalled) };
        let wants = "could not read Username for 'https://code.example': SECRET";
        let mut x = super::super::exec::fake::Fake::new();
        x.on(" init ", ok("")).on("init --quiet", ok(""));
        x.on(" fetch ", exited(128, "", wants));
        x.on("ls-remote", exited(128, "", wants));
        let mut with = WithAccount::new(&mut x, Some(ORIGIN.to_string()), &none);
        let fetch = super::super::prepare::fetched(&mut with, &home, &pin, C).unwrap_err();
        let of = ("demo", &*pin.url, "v1.2.0");
        let tag = super::super::versions::named(&mut with, &home, of, 7).unwrap_err();
        let want = "a/b is private or is not there, and the adapter's app is not installed on it: install the app on it";
        for said in [fetch, tag] {
            assert!(said.contains(want) && !said.contains("SECRET"), "{said}");
        }
    }

    /// The paths a listener was asked for, each with whether an account came
    /// along: `/moved` sends the asker elsewhere on it, all else wants one.
    fn heard(urls: &dyn Fn(&str) -> Vec<Cmd>) -> Vec<(String, bool)> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let cmds = urls(&at);
        let heard = std::thread::spawn(move || {
            let mut heard = Vec::new();
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let first = lines.next().and_then(Result::ok).unwrap_or_default();
                if first.starts_with("END") {
                    return heard;
                }
                let rest = lines.map_while(Result::ok).take_while(|l| !l.is_empty());
                let account = rest.filter(|l| l.starts_with("Authorization:")).count() > 0;
                let path = first
                    .split([' ', '?'])
                    .nth(1)
                    .unwrap_or_default()
                    .to_string();
                let answer = if path.starts_with("/a/moved") {
                    "302 Found\r\nLocation: /a/other/info/refs"
                } else {
                    "401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"x\""
                };
                let head = "Content-Length: 0\r\nConnection: close";
                write!(stream, "HTTP/1.1 {answer}\r\n{head}\r\n\r\n").unwrap();
                heard.push((path, account));
            }
            heard
        });
        for cmd in &cmds {
            assert!(!Host.run(cmd).ok);
        }
        let mut end = std::net::TcpStream::connect(at.trim_start_matches("http://")).unwrap();
        end.write_all(b"END\r\n").unwrap();
        heard.join().unwrap()
    }

    #[test]
    fn a_fetch_without_an_account_follows_no_redirect_that_the_hosts_git_allows() {
        let home = tehas_core::testdir::TestDir::new("account-redirect");
        let got = heard(&|at| {
            let url = format!("{at}/a/moved");
            let allows = format!("[http \"{url}\"]\n\tfollowRedirects = true\n");
            std::fs::write(home.join(".gitconfig"), allows).unwrap();
            let words = [
                &format!("HOME={}", home.display()),
                "XDG_CONFIG_HOME=/dev/null",
                // No helper of this machine answers for an account.
                "SSH_ASKPASS=",
                "GIT_CONFIG_NOSYSTEM=1",
                tehas_core::testing::GIT_BIN,
                "-c",
                "http.followRedirects=false",
                "ls-remote",
                &url,
            ];
            let bare = Cmd {
                git: Git::Fetch,
                ..Cmd::new("env", words.map(str::to_string).to_vec())
            };
            let named = Cmd {
                asks: Some(url.clone()),
                ..bare.clone()
            };
            vec![bare, named]
        });
        let paths: Vec<&str> = got.iter().map(|(path, _)| path.as_str()).collect();
        // The first names no repository: it shows that the setting is read.
        let moved = "/a/moved/info/refs";
        assert_eq!(paths, [moved, "/a/other/info/refs", moved]);
    }

    #[test]
    fn git_sends_the_account_to_its_repository_alone_and_asks_once() {
        for git in [Git::Fetch, Git::Stranger] {
            let got = heard(&|at| {
                let lent = |of: &str, asked: &str| {
                    // What a host's own git config may hold: a redirect allowed
                    // for the code host, and a program that is asked.
                    let words = [
                        "-c",
                        "http.followRedirects=false",
                        "-c",
                        &format!("http.{at}/.followRedirects=true"),
                        "-c",
                        "core.askPass=echo",
                        "ls-remote",
                    ];
                    let mut words = words.map(str::to_string).to_vec();
                    words.push(format!("{at}{asked}"));
                    let token = Secret::new("test-token");
                    Cmd {
                        lent: Some(Lent::new(&format!("{at}{of}"), "test-u", &token)),
                        ..Cmd::git(git, words)
                    }
                };
                vec![
                    lent("/a/b", "/a/b"),
                    lent("/a/b", "/a/bc"),
                    lent("/a/moved", "/a/moved"),
                ]
            });
            let refs = |p: &str| format!("{p}/info/refs");
            let want = [
                (refs("/a/b"), true),
                (refs("/a/bc"), false),
                (refs("/a/moved"), true),
            ];
            assert_eq!(got, want, "{git:?}");
        }
    }

    /// A command keeps its bounds through the one that lends the account: on
    /// its own, and beside others.
    #[test]
    fn the_bounds_of_a_command_are_handed_on() {
        let within = Some(super::super::exec::Within {
            until: std::time::Instant::now(),
            most: 7,
        });
        let cmds = [URL, "https://h.example/a/b"].map(|url| Cmd {
            within,
            ..asks(url)
        });
        let mut x = Seen(Vec::new(), ok(""));
        let reader = |repo: &str| token(repo);
        let mut with = WithAccount::new(&mut x, Some(ORIGIN.to_string()), &reader);
        with.run(&cmds[0]);
        with.run_all(&cmds);
        assert_eq!(x.0.len(), 3);
        assert!(x.0.iter().all(|c| c.within == within), "{:?}", x.0);
    }

    const URL: &str = "https://code.example/a/b";
}
