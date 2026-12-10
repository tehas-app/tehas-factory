//! Masks tokens (the shapes of crate::secret), keys, passwords, the program's
//! own secret settings, the provider keys the host's models.json holds as
//! literals, and private network addresses.
//!
//! An agent can print its environment and the console file is served by the
//! dashboard, which may be on the internet. The mask is a net for accidents,
//! not a wall: an agent that means to can print a secret in a form no pattern
//! knows.
//!
//! The file of the host is read once for the run, bounded, and by the same
//! rule the store reads a host file by (file::read_regular): a missing,
//! unreadable, oversized, linked or malformed file adds nothing, and nothing
//! says so on any output.
//!
//! models::keys_ok refuses a literal apiKey that holds `$` or `!` at the load of
//! the commands that check it; the mask serves the programs that do not, so it
//! keeps the `$` half of that rule. A word such as "unused" is a supported
//! literal, and so is short: what keeps it out of the pattern is its length.

use crate::file::read_regular;
use crate::secret::secret_name;
use regex::{Captures, Regex};
use std::cmp::Reverse;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, OnceLock};

mod sums;

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern of the mask is not a regular expression")
}

static URL_PASSWORD: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)([a-z][a-z0-9+.-]*://[^:/\s@]*:)[^@\s/]+@"));
// `NAME=value` where the name is secret by crate::secret::secret_name.
static SECRET_ASSIGNMENT: LazyLock<Regex> = LazyLock::new(|| {
    let words = crate::secret::NAME_WORDS.join("|");
    regex(&format!(r"(?-u:\b)([A-Z0-9_]*(?:{words})[A-Z0-9_]*=)\S+"))
});
// A name that ends in one of these words, in any case, then `=` or `:`, as in
// a shell, a YAML file or JSON (`"apiKey": "..."`). The value ends where a
// quote, a separator or white space does, so the rest of the line is kept.
static KEYED_SECRET: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r#"(?i)((?:api[_-]?key|access[_-]?key|token|secret(?:[_-]?key)?|password|passwd)\\?["']?[ \t]*[:=][ \t]*\\?["']?)[^\s"'\\,;&}]+"#,
    )
});
static BEARER: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)(bearer[ \t]+)[A-Za-z0-9._~+/-]{16,}=*"));
// The private IPv4 ranges, the tailnet range and link-local, and the IPv6
// unique local range. The groups at either end take what would make the
// address part of something longer, see private_address.
static PRIVATE_IPV4: LazyLock<Regex> = LazyLock::new(|| {
    regex(
        r"([0-9.])?(?:10\.[0-9]{1,3}|192\.168|172\.(?:1[6-9]|2[0-9]|3[01])|169\.254|100\.(?:6[4-9]|[7-9][0-9]|1[01][0-9]|12[0-7]))\.[0-9]{1,3}\.[0-9]{1,3}([0-9])?",
    )
});
static PRIVATE_IPV6: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)([0-9a-f:])?f[cd][0-9a-f]{2}(?::[0-9a-f]{0,4}){2,}"));
static TAILNET_NAME: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?-u:\b)[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*\.ts\.net(?-u:\b)"));

/// A private network address: an agent can read the container's hosts file,
/// and a connection error names the address it failed to reach. An address
/// counts only when it does not continue a longer number, so a version such
/// as 1.10.2.3 is left alone: a match that took a neighbour into one of its
/// groups is written back as it was.
fn private_address(found: &Captures) -> String {
    if found.iter().skip(1).any(|group| group.is_some()) {
        found[0].to_string()
    } else {
        "[private address]".to_string()
    }
}

/// The format characters of Unicode (category Cf): invisible, and inside a
/// token they would hide it from the patterns.
pub fn is_format(c: char) -> bool {
    crate::textcheck::invisible(c)
}

pub fn mask(s: &str) -> String {
    let s: String = s.chars().filter(|c| !is_format(*c)).collect();
    let s = match ENV_SECRETS.as_ref() {
        Some(values) => values.replace_all(&s, "***").into_owned(),
        None => s,
    };
    let s = match SUMS.get() {
        Some(sums) => sums.hide(&s),
        None => s,
    };
    // The shapes of a token are the store's check's own: one list.
    let s = crate::secret::hide(&s);
    let s = URL_PASSWORD.replace_all(&s, "${1}***@");
    let s = SECRET_ASSIGNMENT.replace_all(&s, "${1}***");
    let s = KEYED_SECRET.replace_all(&s, "${1}***");
    let s = BEARER.replace_all(&s, "${1}***");
    let s = PRIVATE_IPV4.replace_all(&s, private_address);
    let s = PRIVATE_IPV6.replace_all(&s, private_address);
    let s = TAILNET_NAME.replace_all(&s, "[private name]");
    hide(PRIVATE.get().and_then(Option::as_ref), &s)
}

/// The lines of a window masked as one whole: what the single-string rule of
/// [`crate::secret`] does when a key is one string, a tail reader needs when
/// it keeps lines. A header whose footer is not on its line opens a block:
/// the line keeps its header, and the lines through the footer's line answer
/// `***`. A footer met with no open block mutes from the segment's start, the
/// window's first line or just after the last closed block, through itself:
/// the window can start inside a key, and its body lines have no shape of
/// their own to be caught by. A leading run of the key's body lines at the
/// window's start mutes the same way before any marker, and a plain line
/// ends the run; leading blanks, trailing blanks and the console line's
/// time-and-speaker prefix do not hide a body line.
/// A header the write-time mask hid behind stars opens a block when the
/// stars end the line: the mask saw only its entry, and the key may go on
/// in a later one; stars with text after them are a key the rule closed
/// within its entry, and open nothing. A footer sharing its line with a new
/// header closes the block and opens the new one. A footer of another type
/// than the open header's does not close it: the block, that footer and
/// what follows mute on, as the whole-string rule hides them too. #4056.
/// A block the window never ends mutes to the window's end. The state is
/// the open block's type words and a start index, so the buffer is the
/// caller's window, which both tail readers bound. #4019.
///
/// The second value is that state at the window's end, for a reader that
/// stopped short of it: `Some(i)` says the window ends inside a run of
/// blank and body lines that no footer has met, or inside a block from
/// where it opened; `None` says every run closed before the end. A reader
/// that can read on reads on and asks again. A reader that cannot, as a
/// search at its byte cap cannot, mutes from there and answers the rest as
/// it always did: a run a plain line closed is closed at the cap too, and
/// a plain log keeps its answers. #4093.
pub fn mask_lines(lines: &[String]) -> (Vec<String>, Option<usize>) {
    let mut out = Vec::with_capacity(lines.len());
    let mut open_label: Option<String> = None;
    let mut seg_start = 0;
    let mut open_from = 0;
    let mut leading = true;
    for (i, line) in lines.iter().enumerate() {
        if let Some(label) = &open_label {
            out.push("***".to_string());
            if crate::secret::line_footer(line).is_some_and(|foot| foot == *label) {
                // A new header on the closing line opens the next block.
                open_label = crate::secret::open_block_label(line);
                if open_label.is_some() {
                    open_from = i + 1;
                } else {
                    seg_start = i + 1;
                }
            }
        } else if crate::secret::block_end(line) {
            for muted in &mut out[seg_start..] {
                *muted = "***".to_string();
            }
            out.push("***".to_string());
            open_label = crate::secret::open_block_label(line);
            if open_label.is_some() {
                open_from = i + 1;
            } else {
                seg_start = i + 1;
            }
            leading = false;
        } else if let Some(label) = crate::secret::open_block_label(line) {
            open_label = Some(label);
            open_from = i + 1;
            leading = false;
            out.push(mask(line));
        } else if leading && (line.is_empty() || crate::secret::key_body_line(line)) {
            // The window starts inside a key: its body lines and blank lines
            // mute until a plain line or a marker ends the run.
            out.push(if line.is_empty() {
                String::new()
            } else {
                "***".to_string()
            });
        } else {
            leading = false;
            out.push(mask(line));
        }
    }
    // The tail probe. An open block is open from where it opened. A run of
    // blank and body lines that reaches the window's end could still be a
    // key: that is the one reading on asks about, and the one a reader at
    // its cap mutes. A run a plain line closed is closed, and a plain line
    // at the window's end reads as the plain log it is.
    let tail = if open_label.is_some() {
        Some(open_from)
    } else if lines
        .last()
        .is_some_and(|l| l.is_empty() || crate::secret::key_body_line(l))
    {
        let mut start = lines.len() - 1;
        while start > seg_start
            && (lines[start - 1].is_empty() || crate::secret::key_body_line(&lines[start - 1]))
        {
            start -= 1;
        }
        Some(start)
    } else {
        None
    };
    (out, tail)
}

// The literal values the mask hides: the values this program was started with
// whose names say they are secret, and the provider keys the host's models.json
// holds as literals. Each is hidden as literal text wherever it appears,
// whatever surrounds it, so a value printed without its name is hidden too. A
// literal key is in no setting, so it is read from the file, once for the run.
// Nothing here may panic: a LazyLock that panicked is poisoned, and every
// later mask() call in the process would panic with it. The read of the file
// and the parse of the text are both infallible, and so is the pattern: see
// secret_values. The environment is read with vars_os, so no variable's
// bytes panic it: see secret_env_vars.
static ENV_SECRETS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    let models = model_values();
    secret_values(secret_env_vars().into_iter(), &models)
});

// The secret-named variables of the process's environment, as text: the
// pairs secret_list keeps. Read with vars_os, where vars() would panic on
// any bytes that are no text. The name is asked in its lossy form, so a
// secret-named variable is kept whatever the bytes of its name: the words
// that make a name secret stand in the lossy text too, and a name that
// holds none of them keeps nothing. A value that is no text under a
// secret name is kept in its lossy form, the form any print of it would
// show, so the mask hides what a print of the secret would leak.
fn secret_env_vars() -> Vec<(String, String)> {
    std::env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.to_string_lossy().into_owned();
            if !secret_name(&name) {
                return None;
            }
            Some((name, value.to_string_lossy().into_owned()))
        })
        .collect()
}

// The name of the host's file under a home, as models::host_path writes it:
// .pi/agent/models.json. The mask keeps that one name, as the loader does.
fn models_of_home(home: &Path) -> PathBuf {
    home.join(".pi/agent/models.json")
}

// The home of a process that has one, read the way the dispatcher's reader of
// the same file reads it: a HOME that is not text names no file. An empty HOME
// is no file either: it would make the path relative to the working directory,
// which is not the host's.
fn home() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .filter(|h| !h.is_empty())
        .map(PathBuf::from)
}

// A host's file is a few KiB of providers, models and compat blocks; over the
// bound it is refused as any host read of it is.
const MODELS_BYTES: u64 = crate::file::READ_BOUND;

// Once per run, with the mask: a missing, unreadable, oversized or linked file
// holds nothing, and that is no error.
fn read_models_of_home(home: &Path) -> Option<String> {
    let (bytes, _) = read_regular(&models_of_home(home), MODELS_BYTES).ok()?;
    String::from_utf8(bytes).ok()
}

// The text to take keys from: the host's file.
fn model_values() -> Vec<String> {
    model_key_values(host_text())
}

// What the file of the host holds, read once for the run. Nothing here may
// panic: it runs inside the LazyLock above.
fn host_text() -> &'static String {
    HOST_TEXT.get_or_init(|| {
        home()
            .and_then(|h| read_models_of_home(&h))
            .unwrap_or_default()
    })
}

// Set by host_text, the first time the mask is asked for a value.
static HOST_TEXT: OnceLock<String> = OnceLock::new();

// Past these the file is no longer a provider list, and the pattern of the
// mask would grow with it: one alternation, once per run.
const MOST_KEYS: usize = 64;
const LONGEST_KEY: usize = 512;

/// The apiKey and backupApiKey written as literals in the models.json text:
/// a value that starts with `$` names a variable, whose value the environment
/// already gives, and one that holds white space or a format character is a
/// value the mask could never match in the whole, since it strips those
/// characters first and the MCP server masks a log line by line. models::keys_ok
/// refuses a value that holds `$` or `!` at the load of the commands that check
/// it; this is the net for the programs that do not, and it keeps only the `$`
/// half, because a short word such as "unused" is a supported literal.
/// Text is the argument, so the rule is tested without a file.
fn model_key_values(text: &str) -> Vec<String> {
    let Ok(file) = serde_json::from_str::<serde_json::Value>(text) else {
        return Vec::new();
    };
    let Some(providers) = file.get("providers").and_then(|p| p.as_object()) else {
        return Vec::new();
    };
    let mut values: Vec<String> = Vec::new();
    'providers: for provider in providers.values() {
        for name in ["apiKey", "backupApiKey"] {
            if values.len() == MOST_KEYS {
                break 'providers;
            }
            if let Some(literal) = provider
                .get(name)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|v| !v.starts_with('$'))
                .filter(|v| !v.chars().any(char::is_whitespace) && !v.chars().any(is_format))
                .filter(|v| v.chars().count() >= SHORTEST_SECRET)
                .filter(|v| v.chars().count() <= LONGEST_KEY)
            {
                values.push(literal.to_string());
            }
        }
    }
    values
}

// A shorter value would mask ordinary words.
const SHORTEST_SECRET: usize = 8;

/// The secret values: those of the environment whose names say they are
/// secret, and the literals of models.json, which name themselves. Both are
/// trimmed and measured here, by the one bound, so a list a caller brings is no
/// different from one read from the environment. The longest first, so a value
/// that holds another is hidden whole. A setting whose name ends in KEYS is a
/// list split at white space, as TEHAS_MCP_KEYS is, and each of its words is a
/// value of its own too.
fn secret_list(vars: impl Iterator<Item = (String, String)>, models: &[String]) -> Vec<String> {
    let mut values: Vec<String> = vars
        .filter(|(name, _)| secret_name(name))
        .flat_map(|(name, value)| {
            let words: Vec<String> = if name.to_ascii_uppercase().ends_with("KEYS") {
                value.split_whitespace().map(str::to_string).collect()
            } else {
                Vec::new()
            };
            std::iter::once(value).chain(words)
        })
        .chain(models.iter().cloned())
        .map(|value| value.trim().to_string())
        .filter(|v| v.chars().count() >= SHORTEST_SECRET)
        .collect();
    values.sort_by_key(|v| Reverse(v.len()));
    values.dedup();
    values
}

/// One pattern of the secret values. None when no value is kept, and none when
/// the file is so full of values that no pattern of them fits the regex
/// crate's own limit.
fn secret_values(vars: impl Iterator<Item = (String, String)>, models: &[String]) -> Option<Regex> {
    let values = secret_list(vars, models);
    if values.is_empty() {
        return None;
    }
    let alternation: Vec<String> = values.iter().map(|v| regex::escape(v)).collect();
    Regex::new(&alternation.join("|")).ok()
}

/// The secret values this process masks, as a line of their salted sums for a
/// program that is to mask them without holding them: the MCP server. The
/// salt is the caller's, fresh for each start.
pub fn sums_line(salt: &[u8; 16]) -> String {
    sums::line(
        &secret_list(secret_env_vars().into_iter(), &model_values()),
        salt,
    )
}

/// The same for values a caller brings, through the same bound.
pub fn sums_line_of(values: &[String], salt: &[u8; 16]) -> String {
    sums::line(&secret_list(std::iter::empty(), values), salt)
}

/// Sets the sums for the rest of the run, from a line of sums_line. Once: the
/// first call wins. A line that is not one is refused, naming what is wrong.
pub fn set_sums(line: &str) -> Result<(), String> {
    let _ = SUMS.set(sums::parse(line)?);
    Ok(())
}

// The values a program was given as sums; none in a program that holds them.
static SUMS: OnceLock<sums::Sums> = OnceLock::new();

// Names the host knows and an agent can print: the host aliases, the model
// host, the bot's email. tehas work gives them with --private.
static PRIVATE: OnceLock<Option<Regex>> = OnceLock::new();

// A shorter name would mask ordinary words.
const SHORTEST_PRIVATE: usize = 4;

/// The host part of a model endpoint's url.
fn url_host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    match host.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        None => host.split(':').next().unwrap_or(""),
    }
}

/// The names the host knows that an agent can print, for a mask to hide: the
/// host aliases of PI_ENSEMBLE_HOST_ALIASES, the host of every endpoint of
/// every provider the agents use, and the bot's email. They are names, not
/// secrets, so they may go on a command line; a token never does.
pub fn host_names(models_file: &str, email: &str) -> Vec<String> {
    let aliases = std::env::var("PI_ENSEMBLE_HOST_ALIASES").unwrap_or_default();
    let file = crate::models::ModelFile::read(models_file);
    names_of(&aliases, &file, &crate::models::used(), email)
}

fn names_of(
    aliases: &str,
    file: &crate::models::ModelFile,
    used: &[(String, String)],
    email: &str,
) -> Vec<String> {
    let mut names: Vec<&str> = vec![];
    for pair in aliases.lines().next().unwrap_or("").split(',') {
        match pair.split_once([':', '=']) {
            Some((a, b)) => names.extend([a, b.trim_start_matches('[').trim_end_matches(']')]),
            None => names.push(pair),
        }
    }
    let urls: Vec<String> = used
        .iter()
        .flat_map(|(p, _)| [file.url(p, "main"), file.url(p, "backup")])
        .collect();
    names.extend(
        urls.iter()
            .flat_map(|u| u.split('\n'))
            .map(|line| url_host(line.trim_matches([' ', '\t']))),
    );
    names.push(email);
    names
        .into_iter()
        .filter(|n| n.chars().count() >= SHORTEST_PRIVATE)
        .map(String::from)
        .collect()
}

/// One pattern of the names, matched as text in any case, the longest first
/// so that a name is not masked in part. None when no name is kept.
fn private_names(names: &[String]) -> Result<Option<Regex>, String> {
    let own = "[private address] [private name] ***";
    let mut kept: Vec<&str> = names
        .iter()
        .map(|n| n.trim())
        .filter(|n| n.chars().count() >= SHORTEST_PRIVATE)
        // A name in the mask's own words would mask what the mask wrote.
        .filter(|n| !own.to_lowercase().contains(&n.to_lowercase()))
        .collect();
    if kept.is_empty() {
        return Ok(None);
    }
    kept.sort_by_key(|n| std::cmp::Reverse(n.len()));
    let alternation: Vec<String> = kept.iter().map(|n| regex::escape(n)).collect();
    Regex::new(&format!("(?i){}", alternation.join("|")))
        .map(Some)
        .map_err(|e| format!("console: --private: {e}"))
}

/// Sets the names for the rest of the run. Once: the first call wins.
pub fn set_private(names: &[String]) -> Result<(), String> {
    let _ = PRIVATE.set(private_names(names)?);
    Ok(())
}

fn hide(names: Option<&Regex>, s: &str) -> String {
    match names {
        Some(names) => names.replace_all(s, "[private name]").into_owned(),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        mask, mask_lines, model_key_values, models_of_home, read_models_of_home, secret_values,
        MODELS_BYTES,
    };
    use crate::testdir::TestDir;
    use std::path::Path;

    // The pattern of the secret values is a LazyLock, so HOME cannot be
    // repointed within a process: the tests of the file go through the same
    // builders the mask does, with the home as an argument, and the console's
    // own tests run it as a child with a HOME of its own.
    // Built here, not written out: scripts/check-generic.sh reads this file too.
    fn ip(parts: [u8; 4]) -> String {
        parts.map(|p| p.to_string()).join(".")
    }

    #[test]
    fn masks_a_fine_grained_github_token() {
        let out = mask("token is github_pat_ABC123DEF456GHI789JOK012 and done");
        assert_eq!(out, "token is github_pat_*** and done");
    }

    #[test]
    fn masks_classic_github_tokens() {
        for prefix in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_"] {
            assert_eq!(
                mask(&format!("x={prefix}ABCDEFGHIJKLMNOPQRSTUVWXYZ")),
                format!("x={prefix}***")
            );
        }
    }

    #[test]
    fn does_not_mask_a_short_or_incomplete_github_token_prefix() {
        // Fewer than 16 secret characters: the prefix is not a real token.
        assert_eq!(mask("github_pat_short123"), "github_pat_short123");
    }

    #[test]
    fn masks_the_password_in_a_postgres_url() {
        assert_eq!(
            mask("DB=postgres://tehas:supersecretvalue@db:5432/prod"),
            "DB=postgres://tehas:***@db:5432/prod"
        );
        assert_eq!(
            mask("DB=postgresql://user:hunter2@host:5432/db"),
            "DB=postgresql://user:***@host:5432/db"
        );
    }

    #[test]
    fn masks_key_value_secrets_for_token_like_names() {
        assert_eq!(mask("FOO_TOKEN=abcdef123456"), "FOO_TOKEN=***");
        assert_eq!(
            mask("DATABASE_PASSWORD=hunter2 x"),
            "DATABASE_PASSWORD=*** x"
        );
        assert_eq!(mask("GH_TOKEN=ghp_whatever"), "GH_TOKEN=***");
        assert_eq!(mask("CF_API_KEY=s3cr3t"), "CF_API_KEY=***");
    }

    #[test]
    fn a_secret_ends_at_white_space_of_any_kind() {
        assert_eq!(mask("A_TOKEN=abc\tnext"), "A_TOKEN=***\tnext");
        assert_eq!(mask("A_TOKEN=abc\u{a0}next"), "A_TOKEN=***\u{a0}next");
        assert_eq!(mask("A_SECRET=päivää and"), "A_SECRET=*** and");
    }

    #[test]
    fn masks_a_token_glued_to_a_letter_or_a_digit() {
        let token = format!("ghp_{}", "A".repeat(36));
        assert_eq!(
            mask(&format!("GITHUB_TOKEN%3D{token}&x=1")),
            "GITHUB_TOKEN%3Dghp_***&x=1"
        );
        assert_eq!(mask(&format!("x9{token}")), "x9ghp_***");
    }

    #[test]
    fn a_format_character_does_not_hide_a_token() {
        let token = format!("ghp_{}\u{200b}{}", "A".repeat(10), "B".repeat(26));
        assert_eq!(mask(&format!("is {token} ok")), "is ghp_*** ok");
        assert_eq!(mask("gh\u{2060}p_ABCDEFGHIJKLMNOPQRSTUVWXYZ"), "ghp_***");
        assert_eq!(mask("a\u{feff}b"), "ab");
    }

    #[test]
    fn masks_a_key_in_json() {
        assert_eq!(
            mask(r#"{"apiKey": "sk-abc123", "baseUrl": "http://models/v1"}"#),
            r#"{"apiKey": "***", "baseUrl": "http://models/v1"}"#
        );
        assert_eq!(mask(r#"{"api_key":"sk-abc"}"#), r#"{"api_key":"***"}"#);
    }

    #[test]
    fn masks_a_bearer_token() {
        assert_eq!(
            mask("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.e30.abc next"),
            "Authorization: Bearer *** next"
        );
        assert_eq!(
            mask("authorization: bearer abcdefghijklmnopqrstuv=="),
            "authorization: bearer ***"
        );
    }

    #[test]
    fn masks_the_password_in_any_url() {
        assert_eq!(mask("mysql://u:p4ss@db:3306/x"), "mysql://u:***@db:3306/x");
        assert_eq!(mask("redis://:p4ss@cache:6379"), "redis://:***@cache:6379");
        assert_eq!(
            mask("https://bot:hunter2@git.example/r.git"),
            "https://bot:***@git.example/r.git"
        );
    }

    #[test]
    fn masks_a_secret_named_in_lower_case() {
        assert_eq!(mask("token=abc123 rest"), "token=*** rest");
        assert_eq!(mask("password: hunter2"), "password: ***");
        assert_eq!(mask("--client-secret=xyz"), "--client-secret=***");
        assert_eq!(mask("?access_token=abc&page=2"), "?access_token=***&page=2");
    }

    #[test]
    fn masks_any_upper_case_name_with_key_in_it() {
        assert_eq!(
            mask("TEHAS_MODEL_KEY_MAIN=abcdef0123456789 x"),
            "TEHAS_MODEL_KEY_MAIN=*** x"
        );
        assert_eq!(mask("SIGNING_KEY=s3cr3t"), "SIGNING_KEY=***");
        assert_eq!(mask("A_CREDENTIAL=xyz"), "A_CREDENTIAL=***");
    }

    #[test]
    fn masks_every_shape_the_store_refuses() {
        let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.c2lnbmF0dXJl";
        for (text, masked) in [
            (
                format!("slack xoxb-{} no", "1".repeat(12)),
                "slack xoxb-*** no".to_string(),
            ),
            (
                format!("aws AKIA{} no", "B".repeat(16)),
                "aws AKIA*** no".to_string(),
            ),
            (format!("jwt {jwt} no"), "jwt eyJ*** no".to_string()),
            (
                "-----BEGIN EC PRIVATE KEY-----\nMHcCAQEE\n-----END EC PRIVATE KEY-----"
                    .to_string(),
                "-----BEGIN EC PRIVATE KEY-----***".to_string(),
            ),
        ] {
            assert!(crate::secret::secret(text.as_bytes()), "{text}");
            assert_eq!(mask(&text), masked);
            assert!(!crate::secret::secret(mask(&text).as_bytes()), "{text}");
        }
    }

    #[test]
    fn masks_a_provider_shaped_key() {
        let key = format!("sk-{}", "a1B2".repeat(8));
        assert_eq!(mask(&format!("key is {key} ok")), "key is sk-*** ok");
        assert_eq!(mask(&format!("sk-ant-{}", "x".repeat(30))), "sk-***");
        assert_eq!(mask("a task-oriented run"), "a task-oriented run");
        assert_eq!(mask("sk-short"), "sk-short");
    }

    // The tail readers keep lines and mask them one by one, so a key that
    // crosses lines needs the one owner to answer for the window too. #4019.

    #[test]
    fn masks_a_key_across_the_lines_of_a_window() {
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----",
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=",
            "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=",
            "-----END EC PRIVATE KEY-----",
        ];
        let out = mask_lines(&lines.map(String::from)).0;
        assert_eq!(
            out,
            vec![
                "-----BEGIN EC PRIVATE KEY-----***".to_string(),
                "***".to_string(),
                "***".to_string(),
                "***".to_string(),
            ],
        );
        let joined = out.join("\n");
        assert!(!joined.contains("MHcCAQEE"), "{joined}");
        assert!(!joined.contains("dGVzdGluZ2xpbmVz"), "{joined}");
    }

    #[test]
    fn a_mismatched_footer_closes_no_block_and_the_key_mutes_on() {
        // #4056. A footer whose type words differ from the open header's is
        // no closing of that block: the body, that footer and what stands
        // after it mute on to the end of the window, as the whole-string
        // rule hides them too. A rule that let an RSA footer close an EC
        // block answered whatever stood after that footer: the hole.
        for (head, foot) in [
            (
                "-----BEGIN EC PRIVATE KEY-----",
                "-----END RSA PRIVATE KEY-----",
            ),
            (
                "-----BEGIN RSA PRIVATE KEY-----",
                "-----END EC PRIVATE KEY-----",
            ),
        ] {
            let lines = [
                head.to_string(),
                "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
                foot.to_string(),
                "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=".to_string(),
            ];
            let (out, tail) = mask_lines(&lines);
            assert_eq!(
                out,
                vec![
                    format!("{head}***"),
                    "***".to_string(),
                    "***".to_string(),
                    "***".to_string(),
                ],
            );
            // The window ends inside the block, from where it opened: a
            // reader at its cap mutes the rest.
            assert_eq!(tail, Some(1));
        }
    }

    #[test]
    fn a_matching_footer_still_closes_the_block_of_its_header() {
        // The pairing is equality, not a ban: the footer of the header's own
        // words closes, and the plain log below the block answers. #4056.
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "-----END RSA PRIVATE KEY-----".to_string(),
            "-----END EC PRIVATE KEY-----".to_string(),
            "the cycle is running".to_string(),
        ];
        let (out, tail) = mask_lines(&lines);
        assert_eq!(out[0], "-----BEGIN EC PRIVATE KEY-----***");
        assert!(out[1..4].iter().all(|l| l == "***"), "{out:?}");
        assert_eq!(out[4], "the cycle is running");
        assert_eq!(tail, None);
    }

    #[test]
    fn an_orphan_footer_mutes_the_window_above_it() {
        // The window can start inside a key: body lines and a footer, with
        // no header before them. The muting starts at the window's first line.
        let lines = [
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "-----END EC PRIVATE KEY-----".to_string(),
            "the cycle is running".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "***".to_string(),
                "***".to_string(),
                "the cycle is running".to_string(),
            ],
        );
    }

    #[test]
    fn an_unterminated_block_masks_to_the_end_of_the_window() {
        let lines = [
            "key -----BEGIN PRIVATE KEY-----".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRn".to_string(),
            "and the file stops mid-key".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "key -----BEGIN PRIVATE KEY-----***".to_string(),
                "***".to_string(),
                "***".to_string(),
            ],
        );
    }

    #[test]
    fn a_whole_key_on_one_line_mutes_itself_only() {
        // A header and its footer on one line are the whole-string rule's:
        // the lines above it are logs and stay.
        let lines = [
            "the cycle started".to_string(),
            "-----BEGIN RSA PRIVATE KEY-----TVh5Z2lmd2FiMTIzNDU=-----END RSA PRIVATE KEY-----"
                .to_string(),
            "done".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "the cycle started".to_string(),
                "-----BEGIN RSA PRIVATE KEY-----***".to_string(),
                "done".to_string(),
            ],
        );
    }

    // A header written as stars is a block the whole-string rule masked at
    // write time, and the key may go on in a LATER entry whose lines the
    // write-time mask never saw: such a header opens a block, and only stars
    // with text after them, a key the rule closed within its entry, do not.
    // #4019 review round.

    #[test]
    fn a_masked_header_with_no_footer_in_the_window_mutes_to_the_end() {
        let key = format!("sk-{}", "a1B2".repeat(8));
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----***".to_string(),
            "nothing secret here".to_string(),
            format!("key is {key} ok"),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "-----BEGIN EC PRIVATE KEY-----***".to_string(),
                "***".to_string(),
                "***".to_string(),
            ],
        );
    }

    #[test]
    fn a_masked_header_mutes_through_a_footer_that_comes_later() {
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----***".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "-----END EC PRIVATE KEY-----".to_string(),
            "the cycle is running".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "-----BEGIN EC PRIVATE KEY-----***".to_string(),
                "***".to_string(),
                "***".to_string(),
                "the cycle is running".to_string(),
            ],
        );
    }

    #[test]
    fn an_indented_masked_header_opens_a_block_too() {
        // The further lines of an entry are indented in the file, so a
        // masked header can meet the rule behind the indent.
        let lines = [
            "                    -----BEGIN EC PRIVATE KEY-----***".to_string(),
            "the cycle is running".to_string(),
        ];
        let out = mask_lines(&lines).0;
        assert_eq!(out[1], "***");
    }

    #[test]
    fn a_key_closed_within_its_entry_masks_nothing_after_it() {
        // Stars with text after them are the whole-string rule's own work on
        // a key it saw whole: the footer was eaten into the stars, the key
        // ended inside its entry, and the log lines that follow are logs.
        let lines = [
            "-----BEGIN RSA PRIVATE KEY-----*** the key was shown here".to_string(),
            "the cycle is running".to_string(),
        ];
        let out = mask_lines(&lines).0;
        assert_eq!(out[0], lines[0]);
        assert_eq!(out[1], "the cycle is running");
    }

    // The bounded read cuts whole lines and drops the one it cut: a window
    // can start on a body entry's own first line, time and speaker before
    // the base64, with the header already gone above the read. Judged whole,
    // such a line ends the leading run and the key prints from there on;
    // judged after the time-and-speaker columns it is body. #4030 round.

    #[test]
    fn a_window_starting_on_a_prefixed_body_line_mutes_to_its_end() {
        let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
        let lines = [
            format!("00:00:01 agent      {body}"),
            format!("{}{body}", " ".repeat(crate::secret::ENTRY_PREFIX_COLUMNS)),
            format!("00:00:02 agent      {body}"),
        ];
        let out = mask_lines(&lines).0;
        assert!(out.iter().all(|l| l == "***"), "{out:?}");
    }

    #[test]
    fn a_trailing_space_or_tab_does_not_end_the_leading_run() {
        let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
        let lines = [
            format!("{body} "),
            format!("{body}\t"),
            "plain log line here".to_string(),
        ];
        let out = mask_lines(&lines).0;
        assert_eq!(out[0], "***");
        assert_eq!(out[1], "***");
        assert_eq!(out[2], "plain log line here");
    }

    // A footer sharing its line with a new header, as when PEM files are
    // concatenated without a newline: the block closes and a new one opens
    // on that line, in both states. #4030 review round.

    #[test]
    fn a_footer_with_a_new_header_on_its_line_closes_and_reopens() {
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----",
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=",
            "-----END EC PRIVATE KEY----------BEGIN RSA PRIVATE KEY-----",
            "TVh5Z2lmd2FiMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWZ=",
            "-----END RSA PRIVATE KEY-----",
            "done",
        ];
        let out = mask_lines(&lines.map(String::from)).0;
        let joined = out.join("\n");
        assert!(!joined.contains("MHcCAQEE"), "{joined}");
        assert!(!joined.contains("TVh5Z2lmd2Fi"), "{joined}");
        assert_eq!(out[2], "***");
        assert_eq!(out[4], "***");
        assert_eq!(out[5], "done");
    }

    #[test]
    fn an_orphan_footer_with_a_new_header_on_its_line_mutes_above_and_reopens() {
        let lines = [
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=",
            "-----END RSA PRIVATE KEY----------BEGIN EC PRIVATE KEY-----",
            "TVh5Z2lmd2FiMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWZ=",
            "-----END EC PRIVATE KEY-----",
        ];
        let out = mask_lines(&lines.map(String::from)).0;
        let joined = out.join("\n");
        assert!(!joined.contains("MHcCAQEE"), "{joined}");
        assert!(!joined.contains("TVh5Z2lmd2Fi"), "{joined}");
        assert!(out.iter().all(|l| l == "***"), "{joined}");
    }

    #[test]
    fn a_malformed_footer_after_the_header_on_its_line_leaves_the_block_open() {
        // The whole-string rule sees no footer in "-----END x" and masks to
        // the end; the line rule answers the same: the block stays open.
        let lines = [
            "key -----BEGIN RSA PRIVATE KEY----- and -----END x here".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRn".to_string(),
        ];
        let out = mask_lines(&lines).0;
        let joined = out.join("\n");
        assert!(!joined.contains("MHcCAQEE"), "{joined}");
        assert_eq!(out[1], "***");
    }

    #[test]
    fn a_leading_run_of_body_lines_is_masked_until_a_plain_line() {
        // The window can start inside a key with neither marker in it: a
        // run of key-body-shaped lines at its start mutes, and a plain log
        // line ends the run.
        let lines = [
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=".to_string(),
            "the cycle is running".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "***".to_string(),
                "***".to_string(),
                "the cycle is running".to_string(),
            ],
        );
    }

    #[test]
    fn indented_and_cr_terminated_body_lines_start_the_run() {
        // A console file indents the further lines of an entry and a file's
        // line can end with a CR: the run must still read them as body.
        let lines = [
            "                    MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "dGVzdGluZ2xpbmVzMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWY=\r".to_string(),
            "the cycle is running".to_string(),
        ];
        assert_eq!(
            mask_lines(&lines).0,
            vec![
                "***".to_string(),
                "***".to_string(),
                "the cycle is running".to_string(),
            ],
        );
    }

    #[test]
    fn a_short_last_line_inside_an_open_block_is_masked_too() {
        // Inside an open block the state masks every line: a last line too
        // short to be a body line does not print under a key.
        let lines = [
            "-----BEGIN EC PRIVATE KEY-----".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "abc".to_string(),
        ];
        let out = mask_lines(&lines).0;
        assert_eq!(out[0], "-----BEGIN EC PRIVATE KEY-----***");
        assert_eq!(out[1], "***");
        assert_eq!(out[2], "***");
    }

    #[test]
    fn a_plain_log_line_ends_the_leading_run() {
        // Spaces and punctuation end the run: a plain log is not masked, and
        // a body-shaped line after it is a log too, until a header opens.
        let lines = [
            "the cycle started".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "-----BEGIN EC PRIVATE KEY-----".to_string(),
            "TVh5Z2lmd2FiMTIzNDU2Nzg5MDEyMzQ1Njc4OTBhYmNkZWZ=".to_string(),
        ];
        let out = mask_lines(&lines).0;
        assert_eq!(out[0], "the cycle started");
        assert_eq!(
            out[1],
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0="
        );
        assert_eq!(out[2], "-----BEGIN EC PRIVATE KEY-----***");
        assert_eq!(out[3], "***");
    }

    // The tail probe answers one question about the window's end: whether
    // it stands open, for the reader that can read on and for the one that
    // cannot, which mutes from where the tail opens. A plain log with a
    // blank line and a commit SHA closes its runs at the stop: the probe
    // sees it closed. #4093.

    #[test]
    fn the_tail_probe_sees_a_plain_log_with_a_blank_and_a_sha_line_closed() {
        let lines = [
            "needle one".to_string(),
            String::new(),
            "needle two".to_string(),
            "3f789abcdef0123456789abcdef0123456789ab".to_string(),
            "needle three".to_string(),
        ];
        assert_eq!(mask_lines(&lines).1, None);
        let lines = [
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
            "the cycle is running".to_string(),
        ];
        assert_eq!(mask_lines(&lines).1, None);
    }

    #[test]
    fn the_tail_probe_opens_at_the_run_that_reaches_the_window_end() {
        let body = "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=";
        let lines = [
            "saw one".to_string(),
            "saw two".to_string(),
            body.to_string(),
        ];
        assert_eq!(mask_lines(&lines).1, Some(2));
        let lines = ["saw one".to_string(), body.to_string(), String::new()];
        assert_eq!(mask_lines(&lines).1, Some(1));
    }

    #[test]
    fn the_tail_probe_of_an_open_block_names_where_the_block_opened() {
        let lines = [
            "-----BEGIN OPENSSH PRIVATE KEY-----".to_string(),
            "MHcCAQEEf0oDcB0Kk8Z0FqMhVw7uG0yLXaJcQeRnTbSdUvWxYz0=".to_string(),
        ];
        assert_eq!(mask_lines(&lines).1, Some(1));
    }

    #[test]
    fn hides_secret_values_of_the_environment_as_text() {
        let vars = vec![
            (
                "TEHAS_MODEL_KEY_MAIN".to_string(),
                "Zq9xLm2Pw8Rt".to_string(),
            ),
            ("SOME_TOKEN".to_string(), "short".to_string()),
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
        ];
        let values = secret_values(vars.into_iter(), &[]).expect("one value is kept");
        let out = values.replace_all("got Zq9xLm2Pw8Rt back, PATH=/usr/bin:/bin", "***");
        assert_eq!(out, "got *** back, PATH=/usr/bin:/bin");
        assert!(values.find("short").is_none());
        assert!(secret_values(std::iter::empty(), &[]).is_none());
        // A value the caller brings goes through the same bound as one of the
        // environment: trimmed, and kept only at the shortest secret or longer.
        let (kept, short) = (key(9), key(7));
        let given = [format!(" {kept} "), short.clone()];
        let values = secret_values(std::iter::empty(), &given).expect("one value is kept");
        assert_eq!(
            values.replace_all(&format!("{kept} and {short}"), "***"),
            format!("*** and {short}")
        );
    }

    #[test]
    fn each_key_of_a_list_setting_is_hidden_alone() {
        let (one, two) = (key(32), format!("{}x", key(32)));
        let vars = vec![("TEHAS_MCP_KEYS".to_string(), format!("{one}\t{two}\n"))];
        let values = secret_values(vars.into_iter(), &[]).expect("values are kept");
        assert_eq!(
            values.replace_all(&format!("a {two} b {one} c"), "***"),
            "a *** b *** c"
        );
        // Any other setting is one value: a word of it alone is no secret.
        let vars = vec![("SOME_TOKEN".to_string(), format!("{one} {two}"))];
        let values = secret_values(vars.into_iter(), &[]).expect("one value is kept");
        assert_eq!(values.replace_all(&one, "***"), one);
    }

    #[test]
    fn a_value_given_as_a_sum_is_masked_bare() {
        // The process's own sums: no other test's text holds this value.
        let value = "Hq7vNc3Xs9Jd2Wr5Tb";
        let line = super::sums_line_of(&[format!(" {value} "), "short".to_string()], &[7; 16]);
        assert!(!line.contains(value));
        assert_eq!(line.split(' ').count(), 2);
        super::set_sums(&line).unwrap();
        assert_eq!(mask(&format!("said {value}\n")), "said ***\n");
        assert!(super::set_sums("not a line").is_err());
    }

    // models.json of the host that runs this test would join the mask too, so
    // a rule of it is tested on the text of a file.
    fn models_with(providers: &str) -> String {
        format!("{{\"providers\": {providers}}}")
    }

    // The keys this mask hides, built here and not written out: a literal of
    // one would name the very words it must leave alone.
    fn key(n: usize) -> String {
        "wY3tKp9mRx7Lq2Zb8Nd4Fc5Vg1"
            .chars()
            .cycle()
            .take(n)
            .collect()
    }

    fn write_models(home: &Path, text: &str) {
        let file = models_of_home(home);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
    }

    #[test]
    fn a_literal_key_of_the_host_file_is_a_value_the_mask_hides() {
        let home = TestDir::new("host");
        std::fs::create_dir_all(models_of_home(&home).parent().unwrap()).unwrap();
        let (main, backup, kept) = (key(13), key(14), key(15));
        std::fs::write(
            models_of_home(&home),
            models_with(&format!(
                "{{\"main\": {{\"apiKey\": \"{main}\", \"backupApiKey\": \"{backup}\"}}, \"fleet\": {{\"apiKey\": \"{kept}\"}}}}"
            )),
        )
        .unwrap();
        let read = read_models_of_home(&home).expect("the file of the host is read");
        let values = model_key_values(&read);
        let pattern = secret_values(std::iter::empty(), &values).expect("the keys are kept");
        assert_eq!(
            pattern.replace_all(&format!("printed: {main} {backup} {kept}"), "***"),
            "printed: *** *** ***"
        );
        // No file at all is no error, and hides nothing beyond the environment.
        let _ = std::fs::remove_dir_all(&home);
        assert!(read_models_of_home(&home).is_none());
        assert!(model_key_values(&read_models_of_home(&home).unwrap_or_default()).is_empty());
    }

    #[test]
    fn a_file_that_is_no_file_a_link_or_over_the_bound_is_read_as_none() {
        // The failure of the read is none, and none is "nothing to add":
        // what the mask hides does not depend on the file being good.
        let home = TestDir::new("mask-refused");
        assert!(read_models_of_home(&home).is_none());
        write_models(&home, "not json at all");
        assert_eq!(
            read_models_of_home(&home).as_deref(),
            Some("not json at all")
        );
        assert!(model_key_values(&read_models_of_home(&home).unwrap()).is_empty());
        // A link: the mask reads no file through one, whatever it holds. The
        // name of the host's file is taken from HOME, so the link sits where
        // the file would, and holds the keys of the host it points at.
        let models = models_of_home(&home);
        std::fs::remove_file(&models).unwrap();
        let real = home.join("real.json");
        std::fs::write(
            &real,
            models_with(&format!("{{\"main\": {{\"apiKey\": \"{}\"}}}}", key(12))),
        )
        .unwrap();
        std::os::unix::fs::symlink(&real, &models).unwrap();
        assert!(read_models_of_home(&home).is_none());
        assert!(model_key_values(&read_models_of_home(&home).unwrap_or_default()).is_empty());
        // The directory in its place, and a file over the bound.
        std::fs::remove_file(&models).unwrap();
        std::fs::create_dir(&models).unwrap();
        assert!(read_models_of_home(&home).is_none());
        std::fs::remove_dir(&models).unwrap();
        let f = std::fs::File::create(&models).unwrap();
        f.set_len(MODELS_BYTES + 1).unwrap();
        drop(f);
        assert!(read_models_of_home(&home).is_none());
        // Bytes that are not text are no file, and not a mask that hides less.
        std::fs::write(&models, [0xff, 0xfe]).unwrap();
        assert!(read_models_of_home(&home).is_none());
    }

    #[test]
    fn text_that_is_no_file_adds_nothing() {
        // The reading of the host's file takes what it holds and nothing else:
        // no file at all is empty text, and that is no error.
        assert!(model_key_values("").is_empty());
        assert!(model_key_values("   ").is_empty());
    }

    #[test]
    fn a_literal_key_of_models_json_is_kept() {
        // A reference and a short value join nothing, whatever provider they
        // are in; the other cases here cover them.
        let (main, backup, spare) = (key(12), key(13), key(14));
        let text = models_with(&format!(
            r#"{{"main": {{"apiKey": "{main}", "backupApiKey": "{backup}"}},
                 "other": {{"apiKey": "{spare}", "backupApiKey": "$TEHAS_MODEL_KEY_FLEET"}},
                 "spare": {{"apiKey": "unused"}}}}"#
        ));
        let values = model_key_values(&text);
        assert_eq!(values, [main.clone(), backup.clone(), spare.clone()]);
        let values = secret_values(std::iter::empty(), &values).expect("a value is kept");
        assert_eq!(
            values.replace_all(&format!("got {main} and {backup} and {spare} back"), "***"),
            "got *** and *** and *** back"
        );
    }

    #[test]
    fn a_reference_a_short_value_and_a_file_that_is_not_json_add_nothing() {
        // A value that starts with $ names a variable: its value is in the
        // environment, which the mask already reads.
        let text = models_with(r#"{"main": {"apiKey": "$TEHAS_MODEL_KEY_MAIN"}}"#);
        assert!(model_key_values(&text).is_empty());
        // A shorter value would mask ordinary words: 7 characters are kept
        // out, as for the environment.
        let text = models_with(&format!(
            "{{\"main\": {{\"apiKey\": \"{}\", \"backupApiKey\": \"{}\"}}}}",
            key(7),
            key(8)
        ));
        assert_eq!(model_key_values(&text), [key(8)]);
        // The same key written for two providers is kept once by the pattern,
        // and one that only differs in white space is the same value as its
        // neighbour.
        let text = models_with(&format!(
            "{{\"a\": {{\"apiKey\": \"{same}\"}}, \"b\": {{\"backupApiKey\": \" {same} \"}}}}",
            same = key(9)
        ));
        assert_eq!(model_key_values(&text), [key(9), key(9)]);
        let pattern =
            secret_values(std::iter::empty(), &model_key_values(&text)).expect("the key is kept");
        assert_eq!(pattern.replace_all(&key(9), "***"), "***");
        // A value padded with white space is the key it holds, and a `$` that
        // the padding hides is still a reference: it joins nothing.
        let padded = models_with(&format!(
            "{{\"a\": {{\"apiKey\": \" {padded} \"}}}}",
            padded = key(9)
        ));
        assert_eq!(model_key_values(&padded), [key(9)]);
        let reference = models_with("{\"a\": {\"apiKey\": \" $TEHAS_MODEL_KEY_MAIN \"}}");
        assert!(model_key_values(&reference).is_empty());
        // One that holds a line the mask of a log read line by line could
        // never match, or a character the mask strips first.
        assert!(model_key_values(&models_with(&format!(
            "{{\"a\": {{\"apiKey\": \"{}\\n{}\"}}}}",
            key(9),
            key(9)
        )))
        .is_empty());
        assert!(model_key_values(&models_with(&format!(
            "{{\"a\": {{\"apiKey\": \"{}\\u{{200b}}{}\"}}}}",
            key(9),
            key(9)
        )))
        .is_empty());
        assert!(model_key_values("not json at all").is_empty());
        // Providers are not an object, and there is no providers at all.
        assert!(model_key_values(r#"{"providers": []}"#).is_empty());
        assert!(model_key_values(r#"{"providers": null}"#).is_empty());
        assert!(model_key_values(r#"{"models": []}"#).is_empty());
        // A provider that is not an object holds no keys for anybody.
        assert!(model_key_values(r#"{"providers":{"main":[]}}"#).is_empty());
        assert!(model_key_values(r#"{"providers":{"main":"x"}}"#).is_empty());
        // A key that is not a string, for either of the two names, and a
        // provider that has no keys.
        let text = models_with(r#"{"main": {"apiKey": 7}, "other": {}}"#);
        assert!(model_key_values(&text).is_empty());
        let text = models_with(r#"{"main": {"backupApiKey": ["a"]}}"#);
        assert!(model_key_values(&text).is_empty());
        // White space that would bring a value under the shortest secret.
        let text = models_with(&format!("{{\"a\": {{\"apiKey\": \"   {}   \"}}}}", key(7)));
        assert!(model_key_values(&text).is_empty());
        // A long list of providers gives the mask at most MOST_KEYS values.
        let many: Vec<String> = (0..(super::MOST_KEYS + 20))
            .map(|n| {
                // Each key of each provider is its own word, so no two of
                // them are the same value.
                let seed: String = format!("p{n}QxW")
                    .chars()
                    .filter(|c| c.is_alphabetic())
                    .collect();
                let seed: String = seed
                    .chars()
                    .flat_map(|c| [c, c.to_ascii_lowercase()])
                    .collect();
                format!(
                    "\"p{n}\": {{\"apiKey\": \"{}\"}}",
                    seed.chars().cycle().take(12).collect::<String>()
                )
            })
            .collect();
        let text = models_with(&format!("{{{}}}", many.join(",")));
        assert_eq!(model_key_values(&text).len(), super::MOST_KEYS);
        // The whole of a pattern is built from what the file holds, so the cap
        // is what keeps the first mask() of a process cheap.
        let values = model_key_values(&text);
        assert!(secret_values(std::iter::empty(), &values).is_some());
    }

    #[test]
    fn the_longer_of_two_keys_of_models_json_is_masked_whole() {
        let short = key(8);
        let long = key(10);
        let text = models_with(&format!(
            r#"{{"a": {{"apiKey": "{short}"}}, "b": {{"backupApiKey": "{long}"}}}}"#
        ));
        let values =
            secret_values(std::iter::empty(), &model_key_values(&text)).expect("values are kept");
        assert_eq!(values.replace_all(&long, "***"), "***");
    }

    #[test]
    fn leaves_prose_and_counts_alone() {
        for s in [
            "max_tokens: 4096",
            r#"{"totalTokens": 120, "input_tokens": 7}"#,
            "the bearer of bad news",
            "laughs_at_everything_and_nothing",
            "a token is a word, a secret is kept",
            "the password field is empty",
            "http://host:8080/path@v1",
        ] {
            assert_eq!(mask(s), s);
        }
    }

    #[test]
    fn leaves_ordinary_text_untouched() {
        let plain = "no secrets here, just a postgres://user@host:5432/db url";
        assert_eq!(mask(plain), plain);
    }

    #[test]
    fn masks_private_network_addresses() {
        assert_eq!(
            mask(&format!("models {} ok", ip([10, 1, 2, 3]))),
            "models [private address] ok"
        );
        assert_eq!(
            mask(&format!("{}:8086", ip([192, 168, 1, 10]))),
            "[private address]:8086"
        );
        assert_eq!(
            mask(&format!("at {}.", ip([172, 16, 0, 5]))),
            "at [private address]."
        );
        assert_eq!(mask(&ip([172, 31, 255, 1])), "[private address]");
        assert_eq!(
            mask(&format!("host_{}", ip([100, 100, 2, 3]))),
            "host_[private address]"
        );
        assert_eq!(mask(&ip([169, 254, 1, 1])), "[private address]");
        assert_eq!(
            mask(&format!(
                "{}:8086",
                ["node", "tail1234", "ts", "net"].join(".")
            )),
            "[private name]:8086"
        );
    }

    #[test]
    fn masks_unique_local_ipv6_addresses() {
        let address = ["fd7a", "115c", "a1e0", "", "1"].join(":");
        assert_eq!(
            mask(&format!("at [{address}]:80")),
            "at [[private address]]:80"
        );
        assert_eq!(mask(&address.to_uppercase()), "[private address]");
        // Not the end of a longer run of hexadecimal, and not a time.
        for s in [
            format!("0{address}"),
            format!("a:{address}"),
            ["fd12", "30"].join(":"),
        ] {
            assert_eq!(mask(&s), s);
        }
    }

    #[test]
    fn an_address_beside_another_or_inside_a_number_is_judged_alone() {
        let (a, b) = (ip([10, 0, 0, 1]), ip([10, 0, 0, 2]));
        assert_eq!(
            mask(&format!("{a} {b}")),
            "[private address] [private address]"
        );
        assert_eq!(
            mask(&format!("{a}:{b}")),
            "[private address]:[private address]"
        );
        for s in [format!("1.{a}"), format!("5{a}"), format!(".{a}")] {
            assert_eq!(mask(&s), s);
        }
        assert_eq!(mask(&format!("{a}.{b}")), format!("[private address].{b}"));
        assert_eq!(mask(&format!("ä{a}ä")), "ä[private address]ä");
    }

    #[test]
    fn masks_every_address_on_a_line() {
        let line = format!(
            "{} then {},{}",
            ip([10, 0, 0, 1]),
            ip([10, 0, 0, 2]),
            ip([192, 168, 0, 3])
        );
        assert_eq!(
            mask(&line),
            "[private address] then [private address],[private address]"
        );
    }

    #[test]
    fn leaves_public_and_documentation_addresses_and_versions_alone() {
        for s in [
            "192.0.2.7",
            "8.8.8.8",
            "172.32.0.1",
            "100.128.0.1",
            "version 1.10.2.3",
            "210.1.2.3",
            "127.0.0.1",
        ] {
            assert_eq!(mask(s), s);
        }
        // An address that runs on into more digits is a longer number.
        let long = format!("{}456", ip([10, 1, 2, 3]));
        assert_eq!(mask(&long), long);
    }
}

#[cfg(test)]
mod private_tests {
    use super::{hide, private_names};

    fn names(given: &[&str]) -> Vec<String> {
        given.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_name_the_host_knows_is_masked_wherever_it_is() {
        let known = private_names(&names(&["models.lan", "bot@example.com"])).unwrap();
        assert_eq!(
            hide(
                known.as_ref(),
                "curl http://models.lan:8086/v1 by bot@example.com."
            ),
            "curl http://[private name]:8086/v1 by [private name]."
        );
    }

    #[test]
    fn a_name_is_masked_in_any_case_and_as_text_not_a_pattern() {
        let known = private_names(&names(&["a.b-c"])).unwrap();
        assert_eq!(hide(known.as_ref(), "A.B-C axb-c"), "[private name] axb-c");
    }

    #[test]
    fn the_longer_of_two_names_is_masked_whole() {
        let known = private_names(&names(&["gpu1", "gpu1.lan"])).unwrap();
        assert_eq!(hide(known.as_ref(), "at gpu1.lan"), "at [private name]");
    }

    #[test]
    fn short_and_empty_names_are_left_out() {
        assert!(private_names(&names(&["", "abc", "  "])).unwrap().is_none());
        let known = private_names(&names(&["abc", "host1"])).unwrap();
        assert_eq!(hide(known.as_ref(), "abc host1"), "abc [private name]");
    }

    #[test]
    fn a_name_in_the_mask_s_own_words_is_left_out() {
        let known = private_names(&names(&["private", "name"])).unwrap();
        assert!(known.is_none());
    }

    #[test]
    fn without_names_nothing_changes() {
        assert_eq!(hide(None, "models.lan"), "models.lan");
    }
}

#[cfg(test)]
mod host_name_tests {
    use super::{names_of, url_host};
    use crate::models::ModelFile;

    #[test]
    fn a_host_name_is_the_host_of_a_url_of_any_shape() {
        for (url, host) in [
            ("http://models.lan:8086/v1", "models.lan"),
            ("https://user:pw@models.lan/v1", "models.lan"),
            ("http://[::1]:8080/v1", "::1"),
            ("http://[2001:db8::1]/v1", "2001:db8::1"),
            ("models.lan:8086", "models.lan"),
            ("https://a@b@models.lan:1/", "models.lan"),
            ("", ""),
        ] {
            assert_eq!(url_host(url), host, "{url}");
        }
    }

    #[test]
    fn every_line_of_an_endpoint_is_a_name() {
        let file = ModelFile {
            json: serde_json::json!({"providers": {
                "p": {"baseUrl": "http://one.lan/v1\n\thttp://two.lan/v1 "}}}),
        };
        let used = [("p".to_string(), "a".to_string())];
        assert_eq!(names_of("", &file, &used, ""), ["one.lan", "two.lan"]);
    }

    #[test]
    fn the_names_are_those_of_four_characters_or_more_in_order() {
        let file = ModelFile {
            json: serde_json::json!({"providers": {
                "p": {"baseUrl": "http://models.lan:1/v1", "backupBaseUrl": "http://[2001:db8::1]/v1"},
                "q": {"baseUrl": "http://abc/v1"},
                "r": {"baseUrl": "http://unused.lan/v1"}}}),
        };
        let used = [
            ("p".to_string(), "a".to_string()),
            ("p".to_string(), "b".to_string()),
            ("q".to_string(), "c".to_string()),
        ];
        assert_eq!(
            names_of("gpu1:192.0.2.9:x,ab,,solo", &file, &used, "bot@example.com"),
            [
                "gpu1",
                "192.0.2.9:x",
                "solo",
                "models.lan",
                "2001:db8::1",
                "models.lan",
                "2001:db8::1",
                "bot@example.com"
            ]
        );
        // Docker's other two forms of a pair give the same two names.
        assert_eq!(
            names_of("gpu2=192.0.2.7,gpu3:[2001:db8::3]", &file, &[], ""),
            ["gpu2", "192.0.2.7", "gpu3", "2001:db8::3"]
        );
    }
}
