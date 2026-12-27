//! The secrets this host holds, gathered for the search of what a model left.
//! The run of the model is given none of them; the search is for the way nobody
//! meant.
//!
//! They are the variables of this program whose names say so, the files of the
//! factory's own folder ([`kept::FILES`]) and the tokens under `state/`. A file
//! that is there and cannot be read is named in the log of the cycle: the search
//! does not know what it holds.

use crate::spelled::Secrets;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use tehas_core::home::{Home, TokenDir};
use tehas_core::kept::{self, Holds};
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
    unread: Vec<String>,
}

/// Every secret of `from`. Err is a reason that names a variable or a file,
/// never a value: one that is too short is found in any text, so nothing could
/// be said of the result.
pub fn secrets(from: &Places) -> Result<Secrets, String> {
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
            all.one(&token.display().to_string(), &text)?;
        }
    }
    for what in &all.unread {
        eprintln!(
            "tehas work: {what} cannot be read, so what a model leaves is not searched for what it holds"
        );
    }
    Ok(all.secrets)
}

/// Whether a variable's name says that its value is a secret. The last two are
/// names the mask's rule does not know.
fn secret_name(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    // How long something waits for a token is no token.
    !upper.ends_with("_WAIT")
        && (secret::secret_name(name) || upper.ends_with("_PAT") || upper.ends_with("_AUTH"))
}

/// Whether the value of `name` is the path of a file and not the secret.
fn is_path(name: &str, value: &str) -> bool {
    let last = value.rsplit('/').next().unwrap_or("");
    settings::rules::holds_path(name)
        || (value.starts_with('/') && (last.contains('.') || Path::new(value).exists()))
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
        if !secret_name(name) {
            return match password(value).filter(|p| !p.is_empty()) {
                Some(p) => self.one(name, p),
                None => Ok(()),
            };
        }
        if is_path(name, value) {
            let path = PathBuf::from(value);
            return match self.text(&path) {
                Some(text) => self.one(name, &text),
                None => Ok(()),
            };
        }
        // A list of keys is split at its spaces, or at commas.
        let upper = name.to_ascii_uppercase();
        if upper.ends_with("KEYS") || upper.ends_with("TOKENS") {
            let parts = value.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';'));
            for part in parts.filter(|p| !p.is_empty()) {
                self.one(name, part)?;
            }
            return Ok(());
        }
        self.one(name, value)
    }

    fn kept(&mut self, row: kept::Kept, path: &Path) -> Result<(), String> {
        if matches!(row.holds(), Holds::Nothing(_)) {
            return Ok(());
        }
        let Some(text) = self.text(path) else {
            return Ok(());
        };
        match row.holds() {
            Holds::Value | Holds::Block => self.one(row.name(), &text),
            Holds::Lines => env_file::assigned(&text)
                .iter()
                .try_for_each(|(name, value)| self.setting(name, value)),
            // The list of the run is searched for by who writes it anew.
            Holds::Models | Holds::Nothing(_) => Ok(()),
        }
    }

    /// One secret of `whose`, a private key without its first and last line.
    fn one(&mut self, whose: &str, value: &str) -> Result<(), String> {
        let value = value.trim();
        if value.is_empty() {
            return Ok(());
        }
        let known = match value.contains("-----BEGIN") {
            true => self.secrets.private_key(value),
            false => self.secrets.key(value),
        };
        known.then_some(()).ok_or_else(|| {
            format!("the secret of {whose} is too short to be looked for in what a model leaves")
        })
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
                    self.unread.push(path.display().to_string());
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
    fn a_file_that_cannot_be_read_is_named() {
        let d = TestDir::new("held-unread");
        let mut all = Gathered::default();
        assert_eq!(all.text(&d.join("none")), None);
        assert!(all.unread.is_empty());
        fs::write(d.join("large"), vec![b'x'; LONGEST as usize + 1]).unwrap();
        assert_eq!(all.text(&d.join("large")), None);
        assert_eq!(all.unread, [d.join("large").display().to_string()]);
    }
}
