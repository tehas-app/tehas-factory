//! The secrets this host holds, gathered for the search of what a model left.
//! The run of the model is given none of them; the search is for the way nobody
//! meant.
//!
//! They are the variables of this program whose names say so, the files of the
//! factory's own folder ([`kept::FILES`]), the tokens under `state/` and the
//! private keys of the read interface under `read/`. A file
//! that is there and cannot be read is named in the log of the cycle: the search
//! does not know what it holds.

use crate::spelled::Secrets;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use tehas_core::home::{Home, TokenDir};
use tehas_core::kept::{self, Holds};
use tehas_core::read_folder::{ReadFile, ReadFolder};
use tehas_core::{env_file, file, secret, settings};

/// The longest file of a secret that is read.
const LONGEST: u64 = 64 * 1024;

/// Where the host keeps its secrets.
pub struct Places<'a> {
    /// The variables of this program.
    pub vars: &'a [(String, String)],
    /// The home of the account, and the factory's own.
    pub account: &'a Path,
    pub factory: &'a Path,
}

#[derive(Default)]
struct Gathered {
    secrets: Secrets,
    /// What the search does not know, each in words.
    unread: Vec<String>,
}

/// Every secret of `from`. Err is a reason that names a variable or a file,
/// never a value: one that is too short is found in any text, so nothing could
/// be said of the result.
pub fn secrets(from: &Places) -> Result<Secrets, String> {
    // Without them every file is one that is not there.
    for (name, at) in [("HOME", from.account), ("TEHAS_HOME", from.factory)] {
        if !at.is_absolute() {
            return Err(format!(
                "{name} is no absolute path, so the secrets of this host are not known"
            ));
        }
    }
    let mut all = Gathered::default();
    for (name, value) in from.vars {
        all.setting(name, value)?;
    }
    for row in kept::FILES {
        all.kept(row, &row.of_home(from.account))?;
    }
    let home = Home::new(from.factory);
    let logins = fs::read_dir(home.token_dir(TokenDir::Logins));
    let logins = logins.into_iter().flatten().flatten().map(|e| e.path());
    let folders = TokenDir::ALL.into_iter().map(|t| home.token_dir(t));
    for folder in folders.chain(logins) {
        let token = folder.join("token");
        if let Some(text) = all.text(&token) {
            all.one(&token.display().to_string(), &text, true)?;
        }
    }
    let read = ReadFolder::of(&home);
    for file in [ReadFile::Current, ReadFile::Next] {
        let path = read.path(file);
        if let Some(text) = all.text(&path) {
            all.beside_a_certificate(&path, &text)?;
        }
    }
    for what in &all.unread {
        eprintln!("tehas work: {what}, so what a model leaves is not searched for it");
    }
    Ok(all.secrets)
}

/// Whether `name` has one of `words` between its underscores.
fn has_word(name: &str, words: &[&str]) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.split('_').any(|w| words.contains(&w))
}

/// Whether a variable is a secret by its name and value. The names with PAT and
/// AUTH the mask's rule does not know.
fn is_secret(name: &str, value: &str) -> bool {
    // How many tokens, or how long something waits for one, is no token.
    let counts = has_word(name, &["BUDGET", "LIMIT", "COUNT", "WAIT"])
        && value.bytes().all(|b| b.is_ascii_digit());
    !counts && (secret::secret_name(name) || has_word(name, &["PAT", "AUTH"]))
}

/// Whether a value of this name can only be a secret, so a short one stops the
/// run. A name that holds KEY or TOKEN in another word, KEYBOARD for one, can be
/// anything, and a short value of it is told in the log.
fn is_surely_secret(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    has_word(name, &["KEY", "KEYS", "TOKEN", "TOKENS"])
        || ["SECRET", "PASSWORD", "PASSWD", "CREDENTIAL"]
            .iter()
            .any(|w| upper.contains(w))
}

/// Whether the value of `name` is the path of a file and not the secret. A model
/// key is a key, whatever it looks like.
fn is_path(name: &str, value: &str) -> bool {
    if name.starts_with(settings::rules::MODEL_KEY) {
        return false;
    }
    let last = value.rsplit('/').next().unwrap_or("");
    settings::rules::holds_path(name)
        || (value.starts_with('/')
            && (last.contains('.')
                || has_word(name, &["DIR", "FILE", "PATH", "HOME"])
                || Path::new(value).exists()))
}

/// The password in the address `value`, `scheme://name:password@host`.
fn password(value: &str) -> Option<&str> {
    let (_, rest) = value.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let (account, _) = authority.rsplit_once('@')?;
    Some(account.split_once(':').map_or(account, |(_, p)| p))
}

impl Gathered {
    fn setting(&mut self, name: &str, value: &str) -> Result<(), String> {
        let value = value.trim();
        if !is_secret(name, value) {
            return match password(value).filter(|p| !p.is_empty()) {
                Some(p) => self.one(name, p, true),
                None => Ok(()),
            };
        }
        if is_path(name, value) {
            let path = PathBuf::from(value);
            if !path.exists() {
                let gone = format!("the file that {name} names is not there");
                self.unread.push(gone);
            }
            return match self.text(&path) {
                Some(text) => self.one(name, &text, true),
                None => Ok(()),
            };
        }
        // A list of keys is split at its spaces, or at commas.
        let upper = name.to_ascii_uppercase();
        if upper.ends_with("KEYS") || upper.ends_with("TOKENS") {
            let parts = value.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';'));
            for part in parts.filter(|p| !p.is_empty()) {
                self.one(name, part, true)?;
            }
            return Ok(());
        }
        self.one(name, value, is_surely_secret(name))
    }

    fn kept(&mut self, row: kept::Kept, path: &Path) -> Result<(), String> {
        if matches!(row.holds(), Holds::Nothing(_)) {
            return Ok(());
        }
        let Some(text) = self.text(path) else {
            return Ok(());
        };
        match row.holds() {
            Holds::Value | Holds::Block => self.one(row.name(), &text, true),
            Holds::Lines => env_file::assigned(&text)
                .iter()
                .try_for_each(|(name, value)| self.setting(name, value)),
            // The list of the run is searched for by who writes it anew.
            Holds::Models | Holds::Nothing(_) => Ok(()),
        }
    }

    /// The private keys of a file that holds a certificate too. The certificate
    /// is shown to whoever connects, so it is not looked for.
    fn beside_a_certificate(&mut self, path: &Path, text: &str) -> Result<(), String> {
        let is = |line: &str, edge: &str| {
            let line = line.trim();
            line.starts_with(edge) && line.ends_with("PRIVATE KEY-----")
        };
        let (mut lines, mut found) = (text.lines(), false);
        while let Some(first) = lines.find(|l| is(l, "-----BEGIN ")) {
            let body = lines.by_ref().take_while(|l| !is(l, "-----END "));
            let block: Vec<&str> = [first].into_iter().chain(body).collect();
            self.one(&path.display().to_string(), &block.join("\n"), true)?;
            found = true;
        }
        if !found {
            self.unread
                .push(format!("{} holds no private key", path.display()));
        }
        Ok(())
    }

    /// One secret of `whose`, a private key without its first and last line. A
    /// short one stops the run where it is surely a secret.
    fn one(&mut self, whose: &str, value: &str, sure: bool) -> Result<(), String> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(());
        }
        let known = match value.contains("-----BEGIN") {
            true => self.secrets.private_key(value),
            false => self.secrets.key(value),
        };
        if known {
            return Ok(());
        }
        let short = format!("the value of {whose} is too short to be looked for");
        if sure {
            return Err(format!("{short} in what a model leaves"));
        }
        self.unread.push(short);
        Ok(())
    }

    /// What a file holds, None when there is none.
    fn text(&mut self, path: &Path) -> Option<String> {
        if path.is_dir() {
            return None;
        }
        match file::read_regular(path, LONGEST) {
            Ok((bytes, _)) => Some(String::from_utf8_lossy(&bytes).into_owned()),
            Err(_) => {
                let gone = fs::metadata(path).is_err_and(|e| e.kind() == ErrorKind::NotFound);
                if !gone {
                    self.unread
                        .push(format!("{} cannot be read", path.display()));
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tehas_core::testdir::TestDir;

    /// Made up.
    const KEY: &str = "ghs_MadeUp0123456789abcdefghijKLMNOP";

    fn of(vars: &[(&str, &str)]) -> Result<Secrets, String> {
        let nowhere = Path::new("/nonexistent");
        let vars: Vec<(String, String)> = vars
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        secrets(&Places {
            vars: &vars,
            account: nowhere,
            factory: nowhere,
        })
    }

    #[test]
    fn a_variable_that_is_a_secret_is_known() {
        let has =
            |name: &str, value: &str, text: &str| of(&[(name, value)]).unwrap().stand_in(text);
        let piece = &KEY[3..KEY.len() - 2];
        for (name, value) in [
            ("GH_CYCLE_TOKEN", KEY.to_string()),
            ("TEHAS_MODEL_KEY_MAIN", KEY.to_string()),
            ("GH_PAT", KEY.to_string()),
            ("GITHUB_AUTH", KEY.to_string()),
            ("DATABASE_URL", format!("postgres://u:{KEY}@h/d")),
            ("HTTPS_PROXY", format!("http://{KEY}@h")),
            ("X_KEYS", format!("first-of-the-list {KEY}")),
            ("X_TOKENS", format!("first-of-the-list,{KEY}")),
        ] {
            assert!(has(name, &value, KEY), "{name}");
            assert!(has(name, &value, piece), "a piece of {name}");
        }
        assert!(!has("PATH", KEY, KEY));
        assert!(!has("DATABASE_URL", "postgres://h/d", "postgres://h/d"));
        // Two parts of a list are not one secret.
        let two = "aaaa1111 bbbb2222";
        assert!(!has("X_KEYS", two, "11 bbbb"));
        assert!(has("X_KEYS", two, "bbbb2222"));
    }

    #[test]
    fn a_secret_too_short_to_look_for_is_said_and_not_dropped() {
        for name in ["GH_CYCLE_TOKEN", "TEHAS_MODEL_KEY_MAIN"] {
            let why = of(&[(name, "a-b-c-1")]).err().unwrap();
            assert!(why.contains(name) && why.contains("too short"), "{why}");
            assert!(!why.contains("a-b-c-1"), "{why}");
        }
        assert!(of(&[("X_KEYS", "one-long-enough short")]).is_err());
        assert!(of(&[("GH_TOKEN", ""), ("TEHAS_DEV_TOKEN_WAIT", "5")]).is_ok());
        for (name, value) in [
            ("PI_ENSEMBLE_TOKEN_BUDGET_OPS", "200000"),
            ("X_KEY_LIMIT", "12"),
            ("X_TOKEN_COUNT", "3"),
            ("SOME_KEYBOARD_LAYOUT", "us"),
            ("KEYTIMEOUT", "1"),
        ] {
            assert!(of(&[(name, value)]).is_ok(), "{name}");
        }
        // Digits alone are what makes it a number, and a long one is searched.
        assert!(of(&[("X_KEY_LIMIT", "a-1")]).is_err());
        assert!(of(&[("MYTOKEN", KEY)]).unwrap().stand_in(KEY));
        // One that is not surely a secret is told in the log.
        let mut all = Gathered::default();
        all.setting("SOME_KEYBOARD_LAYOUT", "us").unwrap();
        assert!(all.unread[0].contains("SOME_KEYBOARD_LAYOUT"));
    }

    #[test]
    fn a_model_key_that_looks_like_a_path_is_a_key() {
        let key = "/made/up.0123456789abcdef";
        let all = of(&[("TEHAS_MODEL_KEY_A", key)]).unwrap();
        assert!(all.stand_in(key));
    }

    #[test]
    fn a_host_without_its_homes_is_no_host_without_secrets() {
        let here = Path::new("/nonexistent");
        for (account, factory, name) in [
            (Path::new(""), here, "HOME"),
            (here, Path::new(""), "TEHAS_HOME"),
            (here, Path::new("tehas"), "TEHAS_HOME"),
        ] {
            let why = secrets(&Places {
                vars: &[],
                account,
                factory,
            });
            assert!(why.err().unwrap().starts_with(name), "{name}");
        }
    }

    #[test]
    fn what_the_files_of_the_host_hold_is_known() {
        let d = TestDir::new("held");
        let (account, factory) = (d.join("home"), d.join("tehas"));
        let write = |path: PathBuf, text: &str| {
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let body: Vec<String> = (0..6)
            .map(|n| format!("MadeUp{n}Body{n}OfAKey{n}Line{n}abcdefgh{n}"))
            .collect();
        let pem = format!(
            "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
            body.join("\n")
        );
        let named = d.join("named.pem");
        write(named.clone(), &pem.replace("MadeUp", "Another"));
        write(kept::APP_KEY.of_home(&account), &pem);
        write(
            kept::CLIENT_SECRET.of_home(&account),
            "client-secret-0001\n",
        );
        write(
            kept::ENV.of_home(&account),
            "TEHAS_MODEL_KEY_A='in-the-file-0002'\nA=plain-0003\n",
        );
        let home = Home::new(&factory);
        write(
            home.token_dir(TokenDir::Cycle).join("token"),
            "cycle-token-0004\n",
        );
        write(
            home.token_dir(TokenDir::Cycle).join("login"),
            "the-bot-of-tehas\n",
        );
        write(
            home.login_token_dir("alice").join("token"),
            "login-token-0005\n",
        );
        let path = named.display().to_string();
        let vars = [("TEHAS_ADAPTER_APP_KEY".to_string(), path.clone())];
        let all = secrets(&Places {
            vars: &vars,
            account: &account,
            factory: &factory,
        })
        .unwrap();
        let another = body[2].replace("MadeUp", "Another");
        for (what, text) in [
            (
                "the key's body without its first line",
                body[1..].join("\n"),
            ),
            ("a line of the key", body[3].clone()),
            ("a key a variable names", another),
            ("a file of one value", "client-secret-0001".into()),
            ("a line of env", "in-the-file-0002".into()),
            ("the cycle's token", "cycle-token-0004".into()),
            ("a login's token", "login-token-0005".into()),
        ] {
            assert!(all.stand_in(&text), "{what}");
        }
        for text in [
            path.as_str(),
            "-----BEGIN PRIVATE KEY-----",
            "plain-0003",
            "the-bot-of-tehas",
        ] {
            assert!(!all.stand_in(text), "{text}");
        }
    }

    #[test]
    fn the_read_interface_s_private_keys_are_known_and_its_certificates_not() {
        let d = TestDir::new("held-read");
        let factory = d.join("tehas");
        let folder = ReadFolder::of(&Home::new(&factory));
        fs::create_dir_all(folder.dir()).unwrap();
        let block = |kind: &str, what: &str| {
            let line = |n| format!("{what}{n}").repeat(6);
            let body: Vec<String> = (0..4).map(line).collect();
            let text = format!(
                "-----BEGIN {kind}-----\n{}\n-----END {kind}-----\n",
                body.join("\n")
            );
            (body, text)
        };
        let known = || {
            secrets(&Places {
                vars: &[],
                account: Path::new("/nonexistent"),
                factory: &factory,
            })
        };
        // With no file yet nothing is wrong.
        assert!(known().is_ok());
        let (cert, cert_text) = block("CERTIFICATE", "MadeUpCert");
        let mut keys = vec![];
        for (file, kind, what, first) in [
            (ReadFile::Current, "PRIVATE KEY", "OfNow", true),
            (ReadFile::Next, "EC PRIVATE KEY", "OfThen", false),
        ] {
            let (key, text) = block(kind, what);
            let text = match first {
                true => format!("{cert_text}{text}"),
                false => format!("{text}{cert_text}").replace('\n', " \r\n"),
            };
            fs::write(folder.path(file), text).unwrap();
            keys.push(key);
        }
        fs::write(
            folder.path(ReadFile::Keys),
            r#"{"hash":"MadeUpHash0123456789"}"#,
        )
        .unwrap();
        let all = known().unwrap();
        for key in &keys {
            assert!(all.stand_in(&key[2]) && all.stand_in(&key[1..].join("\n")));
        }
        assert!(!all.stand_in(&cert_text) && !all.stand_in(&cert[2]));
        assert!(!all.stand_in("MadeUpHash0123456789"));
        // One with no key in it is told.
        let mut one = Gathered::default();
        one.beside_a_certificate(Path::new("/a/next.pem"), &cert_text)
            .unwrap();
        assert_eq!(one.unread, ["/a/next.pem holds no private key"]);
    }

    #[test]
    fn a_file_that_cannot_be_read_is_named() {
        let d = TestDir::new("held-unread");
        let mut all = Gathered::default();
        assert_eq!(all.text(&d.join("none")), None);
        assert!(all.unread.is_empty());
        fs::write(d.join("large"), vec![b'x'; LONGEST as usize + 1]).unwrap();
        assert_eq!(all.text(&d.join("large")), None);
        let large = format!("{} cannot be read", d.join("large").display());
        assert_eq!(all.unread, [large]);
        // A path that leads nowhere is told by its variable.
        all.unread.clear();
        all.setting("A_KEY", "/nonexistent/a.pem").unwrap();
        all.setting("A_TOKEN_FILE", "/nonexistent/a").unwrap();
        let told = |name: &str| format!("the file that {name} names is not there");
        assert_eq!(all.unread, [told("A_KEY"), told("A_TOKEN_FILE")]);
    }
}
