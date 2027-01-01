//! What a person is told of the words of another program: nothing of them but what stands
//! in [`FAULTS`]. A program can cut its own words, or it or a helper of it can break off in
//! the middle of one, and leave no trace of it. The mask knows a value only whole, so it
//! hides no part of one, and nobody can say of such a text that it is whole. What is said
//! of it is this program's own, and no part of it comes from the text.

/// What is said of such a text where it names none of [`FAULTS`].
pub const NOT_SHOWN: &str = "its own words are not shown";

/// What stands behind those that it names.
const REST: &str = " (rest hidden)";

/// What git, ssh, curl, tar, the code host and the system say of a fault that a person can do something
/// about, with `LC_ALL=C`. None has a part that varies, as a name or an address would.
pub const FAULTS: [&str; 59] = [
    "Could not resolve host",
    "Could not resolve proxy",
    "Failed to connect",
    "Connection refused",
    "connect to the Docker daemon",
    "Connection reset",
    "Connection timed out",
    "Operation timed out",
    "Host key verification failed",
    "Permission denied",
    "permission denied",
    "Authentication failed",
    "could not read Username",
    "could not read Password",
    "returned error: 401",
    "returned error: 403",
    "returned error: 404",
    "returned error: 407",
    "returned error: 429",
    "returned error: 500",
    "returned error: 502",
    "returned error: 503",
    "SSL certificate problem",
    "denied to",
    "access to repository not granted",
    "read from remote repository",
    "Invalid username or token",
    "Invalid username or password",
    "account is suspended",
    "archived so it is read-only",
    "IP allow list enabled",
    "enforced SAML SSO",
    "protected branch",
    "refusing to allow",
    "not found",
    "not appear to be a git repository",
    "detected dubious ownership",
    "couldn't find remote ref",
    "not our ref",
    "remote end hung up unexpectedly",
    "No such file or directory",
    "No space left on device",
    "Disk quota exceeded",
    "Read-only file system",
    "Input/output error",
    "Operation not permitted",
    "Out of memory",
    "Unsupported proxy syntax",
    "not a git repository",
    "cannot lock ref",
    "bad object",
    "early EOF",
    "unresolved delta",
    "did not receive expected object",
    "fsck error",
    "disallowed submodule url",
    "not in gzip format",
    "Not found in archive",
    "Unexpected EOF in archive",
];

/// What a person is told of `text`: each of [`FAULTS`] that stands in it, or [`NOT_SHOWN`].
/// Never nothing, also where the text is empty. One fault with what stands behind it has at most
/// 48 characters, so a caller that keeps so many of a reason keeps all of it.
pub fn told(text: &[u8]) -> String {
    let stands = |fault: &&&str| {
        let fault = fault.as_bytes();
        // A number that goes on is another one.
        let goes_on = |at: usize| {
            let digit = |sign: Option<&u8>| sign.is_some_and(u8::is_ascii_digit);
            digit(fault.last()) && digit(text.get(at + fault.len()))
        };
        let mut parts = text.windows(fault.len()).enumerate();
        parts.any(|(at, part)| part == fault && !goes_on(at))
    };
    let faults: Vec<&str> = FAULTS.iter().filter(stands).copied().collect();
    if faults.is_empty() {
        return NOT_SHOWN.to_string();
    }
    format!("{}{REST}", faults.join(", "))
}

/// What a program said, looked at and never shown.
///
/// No text for a person is made of it but by [`Said::told`], and by [`Said::told_as_ours`]
/// for a program that is tehas itself. curl holds a message in 256 bytes and git in 4096, and
/// each ends the line itself.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Said {
    words: String,
    /// Whether what it wrote to was read to its end.
    ended: bool,
}

impl std::fmt::Debug for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("***")
    }
}

impl Said {
    pub fn of(words: &[u8], ended: bool) -> Said {
        Said {
            words: String::from_utf8_lossy(words).into_owned(),
            ended,
        }
    }

    /// For a caller that decides by the words and shows none of them.
    pub fn words_as_said(&self) -> &str {
        self.words.trim_end()
    }

    /// Whether it is known to have said nothing: a program that it left running may still.
    pub fn silent(&self) -> bool {
        self.ended && self.words_as_said().is_empty()
    }

    /// What a person is told of the words of another program.
    pub fn told(&self) -> String {
        told(self.words.as_bytes())
    }

    /// What a person is told of tehas's own program, which starts others that write where it
    /// writes: its own whole lines, masked, and behind them of all the rest what [`told`]
    /// says. Its own begin with one of `begins`; one that was begun and not ended is none.
    pub fn told_as_ours(&self, begins: &[&str]) -> String {
        let ours = |line: &&str| line.ends_with('\n') && begins.iter().any(|b| line.starts_with(b));
        let lines = self.words.split_inclusive('\n');
        let (ours, rest): (String, String) = lines.partition(ours);
        let ours = crate::text::masked(&ours);
        if self.ended && !ours.is_empty() && rest.trim().is_empty() {
            return ours;
        }
        format!("{ours}{}", told(rest.as_bytes()))
    }
}

/// Whether `told` is made of this module's own words alone.
#[cfg(any(test, feature = "testing"))]
pub fn is_ours(told: &str) -> bool {
    let faults = told.strip_suffix(REST);
    let all_ours = |all: &str| all.split(", ").all(|fault| FAULTS.contains(&fault));
    told == NOT_SHOWN || faults.is_some_and(all_ours)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// openssl, cargo and docker speak between the lines of a program of ours, and can break
    /// off there.
    #[test]
    fn of_our_own_program_its_own_lines_alone_are_shown() {
        let begins = &["tehas: ", "build: "][..];
        let of = |words: &str| Said::of(words.as_bytes(), true);
        let words = "error: no madeUp01\ntehas: x did not build\nConnection refused madeUp02\n\
                     madeUp03tehas: y\nbuild: https://robot:madeUp04@git.example\ntehas: madeUp05";
        let ours = "tehas: x did not build\nbuild: https://robot:***@git.example\n";
        let named = "Connection refused (rest hidden)";
        assert_eq!(of(words).told(), named);
        assert_eq!(of(words).told_as_ours(begins), format!("{ours}{named}"));
        assert_eq!(of("tehas: x\n").told_as_ours(begins), "tehas: x\n");
        for none in ["", "\n", "madeUp01\n", "tehas: madeUp01"] {
            assert_eq!(of(none).told_as_ours(begins), NOT_SHOWN, "{none:?}");
        }
        let held = Said::of(b"tehas: x\n", false).told_as_ours(begins);
        assert_eq!(held, format!("tehas: x\n{NOT_SHOWN}"));
    }

    #[test]
    fn a_text_that_is_not_shown_is_told_by_our_own_words_alone() {
        for text in [
            &b""[..],
            b" \r\n\n",
            b"returned error: 4041",
            b"RETURNED ERROR: 404",
        ] {
            assert_eq!(told(text), NOT_SHOWN);
        }
        assert_eq!(told(b"fatal: no https://robot:madeUp01"), NOT_SHOWN);
        assert_eq!(told("\u{dc}".as_bytes().split_at(1).0), NOT_SHOWN);
        let said = "fatal: unable to access 'https://robot:madeUp01@git.example/a.git/': \
                    Could not resolve host: git.example\nfatal: Permission den";
        let want = "Could not resolve host (rest hidden)";
        assert_eq!(told(said.as_bytes()), want);
        let two = told(b"git@git.example: Permission denied (publickey).\nfatal: 'a' does not appear to be a git repository\n");
        assert_eq!(
            two,
            "Permission denied, not appear to be a git repository (rest hidden)"
        );
        for fault in FAULTS {
            let one = told(format!("x{fault}y").as_bytes());
            assert!(one.contains(fault) && is_ours(&one), "{one}");
            assert!(!fault.contains(", ") && fault.len() > 7, "{fault}");
            assert!(one.len() <= 48, "{one}");
        }
        for not_ours in ["", "fatal: first", "madeUp01 (rest hidden)", "not found"] {
            assert!(!is_ours(not_ours), "{not_ours}");
        }
    }
}
