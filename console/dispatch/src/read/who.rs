//! Who an account of a comment counts as. The site gives a comment's writer
//! and its last editor as a login, a kind and a user id; a login alone says
//! nothing, since it can change hands and an app and a person can have the
//! same one. An account that names a listed login counts as it only with the
//! id on record for it, and only of its kind; any other is written as
//! `<login>#<id>`, which no list holds, with the login it claims beside it for
//! the readers that hold on a doubt. Who wrote or changed an issue, and who
//! put a label on it, is named the same way.

use super::comments::UNNAMED;
use crate::snapshot::Doubt;
use crate::Settings;
use serde::Serialize;
use std::path::Path;
use tehas_core::accounts::{self, account, bot_key, folded, key, Accounts, Kind};
use tehas_ports::{Account, AccountKind, At, Comment};

/// The listed logins, their ids on record, and the bare names that are apps'.
pub struct Who {
    accounts: Accounts,
    /// The keys of the listed logins: `<slug>[bot]` for the millwright.
    listed: Vec<String>,
    /// The bare names of the factory's own app and of the millwright.
    apps: Vec<String>,
}

/// An account as a comment's page names it (`Who::node`).
#[derive(Debug, Serialize)]
pub struct Node {
    login: String,
    #[serde(rename = "databaseId")]
    id: Option<Id>,
    #[serde(skip_serializing_if = "Option::is_none")]
    app: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    claims: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    doubt: Option<&'static str>,
}

/// An account's id: the user's number, or the site's word.
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum Id {
    Number(u64),
    Word(String),
}

/// The user's number of `a`, None where the site gave none or a node id.
fn number(a: &Account) -> Option<u64> {
    a.id.as_ref()?.as_str().parse().ok()
}

/// Whether words written at `at` were edited since and the read names no
/// `editor`: it has none, or the site's word for nobody. A site may give an
/// unedited comment the time it was written.
pub fn unnamed_edit(editor: Option<&Account>, edited: Option<At>, at: At) -> bool {
    match editor {
        Some(a) => a.names_nobody(),
        None => edited.is_some_and(|e| e != at),
    }
}

impl Who {
    /// Who the settings list, with the ids on record under `home`. A record
    /// that cannot be read counts no listed login.
    pub fn of(home: &Path, c: &Settings) -> Who {
        Who::new(home, &c.allowed, &c.millwright, &c.bot_login)
    }

    /// The same of the allowed logins, the millwright's and the bot's.
    pub fn new(home: &Path, allowed: &[String], millwright: &str, bot: &str) -> Who {
        let mill = if millwright.is_empty() {
            String::new()
        } else {
            bot_key(millwright)
        };
        let listed = accounts::listed(&allowed.join(" "), &mill);
        let accounts = match accounts::settled(home) {
            Ok(p) => Accounts::new(listed.clone(), p.ids),
            Err(u) => Accounts::unreadable(listed.clone(), &u),
        };
        Who {
            accounts,
            listed: listed.iter().map(|l| folded(l)).collect(),
            apps: [millwright, bot]
                .iter()
                .map(|l| folded(account(l)))
                .filter(|l| !l.is_empty())
                .collect(),
        }
    }

    /// Whether `a` gives the name of a listed login, of whatever kind.
    pub fn claims(&self, a: &Account) -> bool {
        let bare = folded(account(a.login.as_str()));
        self.listed.iter().any(|l| account(l) == bare)
    }

    /// Why `a` does not count as the listed login it names, None when it does
    /// or names none.
    pub fn doubt(&self, a: &Account) -> Option<Doubt> {
        let login = a.login.as_str();
        let kind = match a.kind {
            AccountKind::Bot | AccountKind::Ours => Kind::Bot,
            AccountKind::Person => Kind::Other,
            _ => Kind::Unknown,
        };
        let doubt = self.accounts.doubt_as(login, kind, number(a))?;
        if self.accounts.unread().is_some() {
            return Some(Doubt::Unreadable);
        }
        let as_its_kind = match kind {
            Kind::Bot => bot_key(login),
            _ => key(login),
        };
        if kind != Kind::Unknown && !self.listed.contains(&folded(&as_its_kind)) {
            return Some(Doubt::Kind);
        }
        Some(match doubt {
            accounts::Doubt::NoId => Doubt::NoId,
            accounts::Doubt::Unrecorded => Doubt::Unrecorded,
            accounts::Doubt::Other { .. } => Doubt::Other,
        })
    }

    /// The account a comment's page names, or null for none: an id that is no
    /// number is named by its site word. A doubted one is named so that no list
    /// holds it, with what it claims and why it does not count. `app` says
    /// whether an account with an app's bare name is an app, where the site
    /// says its kind.
    pub fn node(&self, a: &Option<Account>) -> Option<Node> {
        let a = a.as_ref()?;
        let login = a.login.as_str();
        let id = a.id.as_ref().map(|id| match id.as_str().parse() {
            Ok(n) => Id::Number(n),
            Err(_) => Id::Word(id.as_str().to_string()),
        });
        let app = match a.kind {
            AccountKind::Bot | AccountKind::Ours => Some(true),
            AccountKind::Person => Some(false),
            _ => None,
        };
        let doubt = self.doubt(a);
        Some(Node {
            login: self.name(a),
            id,
            app: app.filter(|_| self.apps.contains(&folded(account(login)))),
            claims: doubt.map(|_| login.to_string()),
            doubt: doubt.map(Doubt::word),
        })
    }

    /// Who reads only whether an account is the factory's own app `bot`.
    pub fn app(bot: &str) -> Who {
        Who {
            accounts: Accounts::new(Vec::new(), Default::default()),
            listed: Vec::new(),
            apps: Some(folded(account(bot)))
                .filter(|l| !l.is_empty())
                .into_iter()
                .collect(),
        }
    }

    /// Whether `a` is a person whose login is the bare name of the factory's
    /// app, on no list.
    fn as_the_app(&self, a: &Account) -> bool {
        a.kind == AccountKind::Person
            && !self.claims(a)
            && self.apps.contains(&folded(account(a.login.as_str())))
    }

    /// Who wrote, edited or renamed an issue, or put a label on it or took
    /// one off, as the page names them, or null for none: the node of a
    /// comment's account, and a person with the name of the factory's app
    /// is named so that the rules do not take them for it.
    pub fn actor(&self, a: Option<&Account>) -> Option<Node> {
        let a = a?;
        let mut node = self.node(&Some(a.clone()))?;
        // Told only of one in doubt, whose healing command names an app whole.
        node.app = node.app.filter(|_| node.doubt.is_some());
        if self.as_the_app(a) {
            node.login = numbered(a);
            node.claims = Some(a.login.as_str().to_string());
            node.doubt = Some(Doubt::Kind.word());
        }
        Some(node)
    }

    /// The last editor of `c` as its page names them, or null for a comment
    /// nobody edited. An edit whose editor the read does not name is nobody's
    /// word: its editor is a name no login can be, with a doubt that it is the
    /// writer.
    pub fn editor(&self, c: &Comment) -> Option<Node> {
        if !unnamed_edit(c.editor.as_ref(), c.edited, c.created) {
            return self.node(&c.editor);
        }
        Some(Node {
            login: UNNAMED.to_string(),
            id: None,
            app: None,
            claims: c.author.as_ref().map(|a| a.login.as_str().to_string()),
            doubt: Some(Doubt::NoEditor.word()),
        })
    }

    /// The name `a` counts by: its login, or `<login>#<id>` of a doubted one.
    pub fn name(&self, a: &Account) -> String {
        match self.doubt(a) {
            None => a.login.as_str().to_string(),
            Some(_) => numbered(a),
        }
    }
}

/// `<login>#<id>`: a name no list holds, and no login is one.
fn numbered(a: &Account) -> String {
    let id = number(a).map(|n| n.to_string()).unwrap_or_default();
    format!("{}#{id}", a.login.as_str())
}

/// Who names no account at all: the pages of a test that asks for none.
#[cfg(test)]
pub(crate) fn nobody() -> &'static Who {
    static NOBODY: std::sync::OnceLock<Who> = std::sync::OnceLock::new();
    NOBODY.get_or_init(|| Who::app(""))
}
