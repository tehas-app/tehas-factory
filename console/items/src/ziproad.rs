//! The zip road: the one fetch of a zip named by address, a road of its own.
//! It holds no credential of any kind: no token stands in this file, none is
//! asked for, and none is ever given to curl. curl runs with its standard
//! input closed, so nothing can ride to it that way either.
//!
//! What the road guarantees has not weakened since it shared a file with the
//! fetches that carried a credential:
//!
//!   its host list     an address is asked only when its host is one of the
//!                   instance's list, given as `hosts` (domains one space
//!                   apart, exact, no port, no account), and its path is of
//!                   plain characters with no `.` or `..` and no escape of
//!                   `.`, `/` or `\`;
//!   its pin           the sha256 the line names must match the bytes, or
//!                   they are removed;
//!   its byte limit    curl's `--max-filesize`, and the caller's own count
//!                   after it;
//!   its redirects     none is left to curl: each hop is asked on its own
//!                   and followed only to an address on the list, ending
//!                   with [`MOVED`] on any other, after [`HOPS`] at most.
//!
//! A file the site lists as attached is not this road's: it comes through
//! the blueprints port. This road takes the address and sha256 of a `Zip:`
//! line alone.

use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::{Command, Stdio};

/// curl's exit status for a file over the cap.
pub const TOO_BIG: i32 = 63;
/// curl's exit status for an answer of 400 or more.
pub const REFUSED: i32 = 22;
/// curl's exit status for too many redirects, and [`fetch_within`]'s for a
/// redirect to an address it may not follow.
pub const MOVED: i32 = 47;
/// The redirects a fetch follows.
const HOPS: usize = 3;
/// What curl prints after one step of [`fetch_within`]: the content type,
/// the HTTP status of the answer, and on a third line the address a redirect
/// sends it on to.
const HOP_WRITE_OUT: &str = "%{content_type}\\n%{response_code}\\n%{redirect_url}";

/// What a fetch ended with: curl's exit status, 128 and the signal when one
/// ended it, 127 when it could not run, the content type it printed and the
/// HTTP status of the last answer, 0 when it printed none.
#[derive(Debug, Clone, PartialEq)]
pub struct Fetched {
    pub code: i32,
    pub content_type: String,
    pub http: u16,
}

/// The content type, the HTTP status and the address it was sent on to, of
/// what curl printed for `HOP_WRITE_OUT`. A part it did not print is empty, or
/// 0 for the status.
fn hop_answer(out: &str) -> (String, u16, String) {
    let mut parts = out.trim_end_matches('\n').splitn(3, '\n');
    let kind = parts.next().unwrap_or("").to_string();
    let http = parts.next().map_or(0, |h| h.trim().parse().unwrap_or(0));
    let moved = parts.next().unwrap_or("").trim().to_string();
    (kind, http, moved)
}

/// curl's arguments for one step of [`fetch_within`]: no redirect is followed,
/// and curl prints the address it was sent on to after the content type and
/// the HTTP status. The road holds no credential, so no header of any kind
/// stands between the flags and the address.
pub fn hop_args(link: &str, file: &str, most: i64) -> Vec<String> {
    let mut args: Vec<String> = [
        "-sSf",
        "--path-as-is",
        "--proto",
        "=https",
        "--max-time",
        "120",
        "--max-filesize",
    ]
    .map(String::from)
    .to_vec();
    args.push(most.to_string());
    args.extend(["-o".to_string(), file.to_string()]);
    args.extend(["-w".to_string(), HOP_WRITE_OUT.to_string()]);
    args.push(link.to_string());
    args
}

fn status_of(status: std::process::ExitStatus) -> i32 {
    status
        .code()
        .or_else(|| status.signal().map(|signal| 128 + signal))
        .unwrap_or(1)
}

/// What one step of [`fetch_within`] says to do next.
#[derive(Debug, PartialEq)]
pub enum Hop {
    /// The fetch is over: this is its answer.
    Done(Fetched),
    /// Fetch this address next.
    Next(String),
}

/// The step after one answer of curl run with [`hop_args`], `moved` the
/// address it printed: that address when `allowed` takes it and `hops`
/// redirects are not yet used, [`MOVED`] when not, or the answer itself.
pub fn next_hop(got: Fetched, moved: &str, hops: usize, allowed: &dyn Fn(&str) -> bool) -> Hop {
    if got.code != 0 || moved.is_empty() {
        return Hop::Done(got);
    }
    if hops >= HOPS || !allowed(moved) {
        return Hop::Done(Fetched { code: MOVED, ..got });
    }
    Hop::Next(moved.to_string())
}

/// Download `link` into `file`, at most `most` bytes, following a redirect
/// only to an address `allowed` takes, so every address asked is one the
/// caller allows. Ends with [`MOVED`] on any other. curl's standard input is
/// closed: the road asks for nothing and hands over nothing.
pub fn fetch_within(link: &str, file: &Path, most: i64, allowed: &dyn Fn(&str) -> bool) -> Fetched {
    let mut at = link.to_string();
    for hops in 0.. {
        let (code, out) = run_curl(hop_args(&at, &file.to_string_lossy(), most));
        let (content_type, http, moved) = hop_answer(&out);
        let got = Fetched {
            code,
            content_type,
            http,
        };
        match next_hop(got, &moved, hops, allowed) {
            Hop::Done(got) => {
                if got.code != 0 {
                    let _ = fs::remove_file(file);
                }
                return got;
            }
            Hop::Next(next) => at = next,
        }
    }
    unreachable!("next_hop ends the walk after {HOPS} redirects")
}

/// curl's exit status, as [`Fetched`] has it, and what it printed. The
/// standard input is closed and nothing is ever written to it.
fn run_curl(args: Vec<String>) -> (i32, String) {
    let mut curl = Command::new("curl");
    curl.args(args).stdin(Stdio::null()).stdout(Stdio::piped());
    let Ok(child) = curl.spawn() else {
        return (127, String::new());
    };
    match child.wait_with_output() {
        Ok(done) => (
            status_of(done.status),
            String::from_utf8_lossy(&done.stdout).into_owned(),
        ),
        Err(_) => (127, String::new()),
    }
}

/// The sha256 of a file, in lower-case hex.
pub fn sha256_of(file: &Path) -> io::Result<String> {
    let mut f = fs::File::open(file)?;
    let mut sha = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => sha.update(&buf[..n]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(sha.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// A link and the sha256 its bytes were approved with.
pub struct Pin<'a> {
    pub link: &'a str,
    pub sha256: &'a str,
    pub most: i64,
}

/// Why a pinned fetch gave no file.
#[derive(Debug, PartialEq)]
pub enum Unpinned {
    /// curl failed: its answer.
    Fetch(Fetched),
    /// The bytes are not the ones pinned: the sha256 they have.
    Other(String),
    /// The file fetched could not be read back.
    Unreadable(String),
}

/// Whether bytes of this sha256 are the ones `pin` holds. A pin is 64 hex
/// characters, either case.
pub fn holds(pin: &str, sha256: &str) -> bool {
    pin.len() == 64
        && pin.bytes().all(|b| b.is_ascii_hexdigit())
        && pin.eq_ignore_ascii_case(sha256)
}

/// Check a fetched file against its pin; a file of other bytes is removed.
pub fn check_pin(pin: &str, file: &Path) -> Result<(), Unpinned> {
    let sha256 = sha256_of(file).map_err(|e| {
        let _ = fs::remove_file(file);
        Unpinned::Unreadable(e.to_string())
    })?;
    if holds(pin, &sha256) {
        return Ok(());
    }
    let _ = fs::remove_file(file);
    Err(Unpinned::Other(sha256))
}

/// Fetch a pinned link into `file`, following the redirects of
/// [`fetch_within`]: every address asked is one `allowed` takes. The file is
/// there only when its bytes are the ones pinned.
pub fn fetch_pinned_within(
    pin: &Pin,
    file: &Path,
    allowed: &dyn Fn(&str) -> bool,
) -> Result<Fetched, Unpinned> {
    let _ = fs::remove_file(file);
    let got = fetch_within(pin.link, file, pin.most, allowed);
    if got.code != 0 {
        let _ = fs::remove_file(file);
        return Err(Unpinned::Fetch(got));
    }
    check_pin(pin.sha256, file)?;
    Ok(got)
}

/// Whether `link` is an address outside the site's own storage that tehas may
/// fetch with a sha256 beside it: https, a host that is one of `hosts`
/// (domains one space apart) exactly, with no port and no account, and a path
/// of plain characters. No part of the path is `.` or `..` or holds an
/// escaped `.`, `/` or `\`. No fragment. An empty `hosts` allows nothing.
pub fn is_external(link: &str, hosts: &str) -> bool {
    let Some(rest) = link.strip_prefix("https://") else {
        return false;
    };
    let Some((host, tail)) = rest.split_once('/') else {
        return false;
    };
    let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
    !host.is_empty()
        && hosts.split(' ').any(|h| h == host)
        && !path.is_empty()
        && path.split('/').all(plain_part)
        && query.bytes().all(|b| plain(b) || b == b'%' || b == b'/')
}

fn plain(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"._~&=+-".contains(&b)
}

/// One part of an external path: not empty, not `.` or `..`, plain characters
/// and escapes of anything but `.`, `/` and `\`.
fn plain_part(part: &str) -> bool {
    if part.is_empty() || part.bytes().all(|b| b == b'.') {
        return false;
    }
    let b = part.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let Some(hex) = part.get(i + 1..i + 3) else {
                return false;
            };
            match u8::from_str_radix(hex, 16) {
                Ok(c) if hex.bytes().all(|h| h.is_ascii_hexdigit()) && !b"./\\".contains(&c) => {}
                _ => return false,
            }
            i += 3;
        } else if plain(b[i]) {
            i += 1;
        } else {
            return false;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;

    // sha256 of "abc".
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn an_external_link_is_https_on_a_listed_host_with_a_plain_path() {
        let hosts = "files.example.org cdn.example.net";
        for link in [
            "https://files.example.org/p/proto.zip",
            "https://cdn.example.net/a/b-c_d.e~f.zip",
            "https://files.example.org/proto%20one.zip",
            "https://files.example.org/proto.zip?sig=a%2Fb&exp=1",
        ] {
            assert!(is_external(link, hosts), "{link}");
        }
        for link in [
            "http://files.example.org/p.zip",
            "https://files.example.org",
            "https://files.example.org/",
            "https://other.example.org/p.zip",
            "https://example.org/p.zip",
            "https://sub.files.example.org/p.zip",
            "https://files.example.org.evil.example/p.zip",
            "https://Files.example.org/p.zip",
            "https://files.example.org:8443/p.zip",
            "https://user@files.example.org/p.zip",
            "https://evil.example@files.example.org/p.zip",
            "https://files.example.org/../p.zip",
            "https://files.example.org/a/./p.zip",
            "https://files.example.org/a//p.zip",
            "https://files.example.org/%2e%2e/p.zip",
            "https://files.example.org/a%2Fb.zip",
            "https://files.example.org/a%5cb.zip",
            "https://files.example.org/a%2",
            "https://files.example.org/a%zz.zip",
            "https://files.example.org/p.zip#x",
            "https://files.example.org/p zip",
            "https://files.example.org/p\"x.zip",
            "https://files.example.org/p.zip?a=<b>",
        ] {
            assert!(!is_external(link, hosts), "{link}");
        }
        assert!(!is_external("https://files.example.org/p.zip", ""));
        assert!(!is_external("https:///p.zip", " "));
    }

    #[test]
    fn a_step_follows_no_redirect_and_says_where_it_was_sent() {
        let args = hop_args("https://files.example.org/p.zip", "f", 9);
        assert_eq!(
            args.join(" "),
            "-sSf --path-as-is --proto =https --max-time 120 --max-filesize 9 -o f -w %{content_type}\\n%{response_code}\\n%{redirect_url} https://files.example.org/p.zip"
        );
    }

    /// No credential rides the zip road: no header of any kind stands in the
    /// arguments, the road's own text holds no token and no authorization
    /// word, and a step asks nothing of the address it was sent on to.
    #[test]
    fn no_credential_rides_the_zip_road() {
        for link in [
            "https://files.example.org/p.zip",
            "https://github.com/user-attachments/files/1/zip.zip",
        ] {
            let args = hop_args(link, "/d/.part", 9);
            assert!(!args.iter().any(|a| a.starts_with("-H")), "{args:?}");
            assert!(!args.iter().any(|a| a.contains('@')), "{args:?}");
            assert!(!args.iter().any(|a| a.contains("Bearer")), "{args:?}");
            assert!(!args.iter().any(|a| a.contains("token")), "{args:?}");
            // The address stands last, with nothing between the flags and it.
            assert_eq!(args.last().unwrap(), link);
        }
    }

    #[test]
    fn what_curl_prints_for_a_step_gives_the_type_the_status_and_the_address() {
        let moved = |t: &str, h: u16, m: &str| (t.to_string(), h, m.to_string());
        assert_eq!(
            hop_answer("application/zip\n200\n"),
            moved("application/zip", 200, "")
        );
        assert_eq!(
            hop_answer("text/html\n302\nhttps://files.example.org/b.zip"),
            moved("text/html", 302, "https://files.example.org/b.zip")
        );
        assert_eq!(hop_answer("\n404\n"), moved("", 404, ""));
        // A curl that printed the type alone, as a stand-in may.
        assert_eq!(hop_answer("image/png"), moved("image/png", 0, ""));
        assert_eq!(hop_answer(""), moved("", 0, ""));
    }

    fn got(code: i32, content_type: &str, http: u16) -> Fetched {
        Fetched {
            code,
            content_type: content_type.to_string(),
            http,
        }
    }

    #[test]
    fn a_redirect_is_followed_only_to_an_allowed_address_and_three_times() {
        let ok = |a: &str| a.starts_with("https://files.example.org/");
        let zip = got(0, "application/zip", 200);
        assert_eq!(next_hop(zip.clone(), "", 0, &ok), Hop::Done(zip));
        let refused = got(22, "text/html", 404);
        assert_eq!(next_hop(refused.clone(), "", 0, &ok), Hop::Done(refused));
        let sent = got(0, "", 302);
        assert_eq!(
            next_hop(sent.clone(), "https://files.example.org/b.zip", 2, &ok),
            Hop::Next("https://files.example.org/b.zip".to_string())
        );
        assert_eq!(
            next_hop(sent, "https://files.example.org/b.zip", 3, &ok),
            Hop::Done(got(MOVED, "", 302))
        );
        assert_eq!(
            next_hop(
                got(0, "text/html", 301),
                "https://elsewhere.example/b.zip",
                0,
                &ok
            ),
            Hop::Done(got(MOVED, "text/html", 301))
        );
    }

    #[test]
    fn a_file_is_hashed_as_sha256_in_lower_case() {
        let dir = TestDir::new("items-ziproad-sha");
        let file = dir.path().join("f");
        fs::write(&file, "abc").unwrap();
        assert_eq!(sha256_of(&file).unwrap(), ABC);
    }

    #[test]
    fn a_pin_holds_only_its_own_bytes() {
        assert!(holds(ABC, ABC));
        assert!(holds(&ABC.to_uppercase(), ABC));
        assert!(!holds(&ABC[..63], &ABC[..63]));
        assert!(!holds("", ""));
        let other = format!("{}0", &ABC[..63]);
        assert!(!holds(&other, ABC));
        let not_hex = "g".repeat(64);
        assert!(!holds(&not_hex, &not_hex));
    }

    #[test]
    fn a_file_of_other_bytes_is_removed() {
        let dir = TestDir::new("items-ziproad-pin");
        let file = dir.path().join("f");
        fs::write(&file, "abc").unwrap();
        assert_eq!(check_pin(ABC, &file), Ok(()));
        assert!(file.exists());
        fs::write(&file, "abd").unwrap();
        let Err(Unpinned::Other(got)) = check_pin(ABC, &file) else {
            panic!("other bytes held the pin");
        };
        assert_eq!(got.len(), 64);
        assert!(!file.exists());
        assert!(matches!(
            check_pin(ABC, &file),
            Err(Unpinned::Unreadable(_))
        ));
    }
}
