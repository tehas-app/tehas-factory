//! The issue feed: which links of an issue's texts an allowed account wrote.
//! Authorisation is the account, not the mark (AGENTS.md rule 5).
//!
//!   which links    Only links the site lists as its own files, in the issue
//!                  text and its comments, written by an allowed account and
//!                  last edited by none outside the list, on a line that is
//!                  no quote. With zips on, a `Zip: <link> sha256:<hex>`
//!                  line names a zip.
//!
//! Nothing here asks a site or writes.

use serde_json::Value;

/// The links of an issue to fetch, the zips it names by address, and how many
/// came from outside.
pub struct Refs {
    pub fetch: Vec<String>,
    pub zips: Vec<ZipMark>,
    pub outside: i64,
}

/// What a `Zip:` line says: the zip's link and sha256, or, for a line of
/// another form, its first word.
pub type ZipMark = Result<Zip, String>;

#[derive(Clone, Debug, PartialEq, Hash)]
pub struct Zip {
    pub link: String,
    pub sha256: String,
}

/// The word that opens a line naming a zip by address.
pub const ZIP_MARK: &str = "Zip:";

/// The zip a line names: `Zip: <link> sha256:<64 lower-case hex>`. None when
/// the line does not start with [`ZIP_MARK`].
pub fn zip_mark(line: &str) -> Option<ZipMark> {
    let rest = line.trim().strip_prefix(ZIP_MARK)?;
    let words: Vec<&str> = rest.split_whitespace().collect();
    let hex = |h: &str| {
        h.len() == 64
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    };
    Some(match words[..] {
        [link, sum] if sum.strip_prefix("sha256:").is_some_and(hex) => Ok(Zip {
            link: link.to_string(),
            sha256: sum["sha256:".len()..].to_string(),
        }),
        _ => Err(words.first().map_or_else(String::new, |w| w.to_string())),
    })
}

impl Refs {
    /// What a page is built from besides the files themselves: the title, the
    /// links taken and the count of the rest. The same key needs no fetch.
    pub fn key(&self, title: &str) -> String {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        std::hash::Hash::hash(&(title, &self.fetch, self.outside), &mut hasher);
        if !self.zips.is_empty() {
            std::hash::Hash::hash(&self.zips, &mut hasher);
        }
        format!("{:016x}", std::hash::Hasher::finish(&hasher))
    }
}

/// The links of one issue: its body and its comments under
/// `comments.nodes`, each with its author and its last editor, the logins
/// vouched. A link is fetched when an allowed account wrote the text, nobody
/// off the list edited it last, and the line is no quote: a quote reply
/// carries someone else's words. Any other link is only counted. With `zips`,
/// a `Zip:` line is read by the same words and its link is no file of the
/// site. `links` is the site's word on a line: the links of the line that
/// the site holds as its own files, answered on the blueprints port by the
/// caller. The site's answer, not the shape of the line, decides what is
/// fetched. A caller whose ask the site could not answer hands no list and
/// holds the issue for the next read: an unread list is never carried here
/// as an empty one.
pub fn refs(
    issue: &Value,
    allowed: &dyn Fn(&str) -> bool,
    zips: bool,
    links: &dyn Fn(&str) -> Vec<String>,
) -> Refs {
    let mut texts = vec![issue];
    if let Some(nodes) = issue.pointer("/comments/nodes").and_then(Value::as_array) {
        texts.extend(nodes);
    }
    let mut mine = Vec::new();
    let mut named: Vec<ZipMark> = Vec::new();
    let mut theirs = Vec::new();
    for text in texts {
        let ours = allowed(&login_of(text, "author"))
            && match text.get("editor") {
                None | Some(Value::Null) => true,
                Some(_) => allowed(&login_of(text, "editor")),
            };
        let body = text.get("body").and_then(Value::as_str).unwrap_or("");
        for line in body.lines() {
            let quoted = line.trim_start().starts_with('>');
            let unquoted = line.trim_start_matches(|c: char| c == '>' || c.is_whitespace());
            if let Some(mark) = zip_mark(unquoted).filter(|_| zips) {
                if ours && !quoted {
                    if !named.contains(&mark) {
                        named.push(mark);
                    }
                } else {
                    let link = mark.map_or_else(|word| word, |zip| zip.link);
                    if !theirs.contains(&link) {
                        theirs.push(link);
                    }
                }
                continue;
            }
            for link in links(line) {
                let keep = if ours && !quoted {
                    &mut mine
                } else {
                    &mut theirs
                };
                if !keep.contains(&link) {
                    keep.push(link);
                }
            }
        }
    }
    Refs {
        fetch: mine,
        zips: named,
        outside: theirs.len() as i64,
    }
}

/// The login of an account a text names, empty when it names none.
fn login_of(text: &Value, key: &str) -> String {
    match text.get(key).and_then(|who| who.get("login")) {
        Some(Value::String(login)) => login.clone(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alice(who: &str) -> bool {
        who == "alice"
    }

    /// An issue as [`refs`] reads it: its body and its comments under
    /// `comments.nodes`, each with its `author` and, when edited, its
    /// `editor`, the logins vouched: the shape the lab plugin's `issues:`
    /// feed reads.
    fn issue(body: &str, author: &str, editor: Option<&str>, comments: Value) -> Value {
        serde_json::json!({
            "body": body,
            "author": {"login": author},
            "editor": editor.map(|e| serde_json::json!({"login": e})),
            "comments": {"nodes": comments},
        })
    }

    fn comment(body: &str, author: &str, editor: Option<&str>) -> Value {
        serde_json::json!({
            "body": body,
            "author": {"login": author},
            "editor": editor.map(|e| serde_json::json!({"login": e})),
        })
    }

    const SHOT: &str =
        "https://github.com/user-attachments/assets/11111111-2222-3333-4444-555555555555";

    /// A site of the ports' fake that holds each of `held` as an item's
    /// file: the store behind the blueprints port, so the ask answers with
    /// these links and no other.
    fn site_with(held: &[&str]) -> tehas_ports::fake::World {
        let w = tehas_ports::fake::World::new().ticket(1, |t| t.text("the feed item"));
        let at = tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(1).unwrap());
        for link in held {
            assert!(w.list_file(&at, link), "{link} is not a whole web address");
        }
        w
    }

    /// The site's word on a line, asked on the blueprints port: the links
    /// of the line that the site holds as its own files.
    fn asked(world: &tehas_ports::fake::World) -> impl Fn(&str) -> Vec<String> + '_ {
        use tehas_ports::{Actor, Caller, Scope, Site};
        let h = tehas_ports::fake::FakeSite::new(world)
            .blueprints(&Actor::Ours(Scope::Read), Caller::new("feed"))
            .unwrap();
        move |line| {
            h.attachments_in(line)
                .unwrap_or_default()
                .into_iter()
                .map(|a| a.link.as_str().to_string())
                .collect()
        }
    }

    #[test]
    fn only_allowed_accounts_give_links_to_fetch() {
        let body = format!(
            "shot [x]({SHOT}) and [again]({SHOT}) and {}",
            "https://github.com/acme/widget/files/21/proto.html"
        );
        let comments = serde_json::json!([
            comment(
                "https://github.com/user-attachments/files/31/vid.mp4",
                "alice",
                None
            ),
            comment(
                "[c](https://github.com/user-attachments/files/32/collab.html)",
                "carol",
                None
            ),
            comment(
                "[b](https://github.com/user-attachments/files/33/bot.html)",
                "tehas-bot[bot]",
                None
            ),
        ]);
        let w = site_with(&[
            SHOT,
            "https://github.com/acme/widget/files/21/proto.html",
            "https://github.com/user-attachments/files/31/vid.mp4",
            "https://github.com/user-attachments/files/32/collab.html",
            "https://github.com/user-attachments/files/33/bot.html",
        ]);
        let got = refs(
            &issue(&body, "alice", None, comments),
            &alice,
            false,
            &asked(&w),
        );
        assert_eq!(
            got.fetch,
            [
                SHOT,
                "https://github.com/acme/widget/files/21/proto.html",
                "https://github.com/user-attachments/files/31/vid.mp4",
            ]
        );
        // A collaborator off the list and the bot are both outside.
        assert_eq!(got.outside, 2);
    }

    #[test]
    fn a_text_someone_else_edited_last_gives_nothing_to_fetch() {
        let link = "https://github.com/user-attachments/files/40/theirs.html";
        let comments = serde_json::json!([
            comment(&format!("one {link}"), "alice", Some("tehas-bot[bot]")),
            comment(
                "https://github.com/user-attachments/files/9/mine.html",
                "alice",
                Some("alice")
            ),
        ]);
        let w = site_with(&[
            SHOT,
            link,
            "https://github.com/user-attachments/files/9/mine.html",
        ]);
        let got = refs(
            &issue(SHOT, "alice", Some("mallory"), comments),
            &alice,
            false,
            &asked(&w),
        );
        assert_eq!(
            got.fetch,
            ["https://github.com/user-attachments/files/9/mine.html"]
        );
        assert_eq!(got.outside, 2);
        // An editor with no login is nobody on the list.
        let ghost = serde_json::json!({"body": SHOT, "author": {"login": "alice"}, "editor": {}});
        assert!(refs(&ghost, &alice, false, &asked(&w)).fetch.is_empty());
    }

    #[test]
    fn a_link_on_a_quoted_line_is_someone_elses() {
        let theirs = "https://github.com/user-attachments/files/41/theirs.html";
        let body = format!("> {theirs}\n  >> [x]({theirs})\nmine: {SHOT}");
        let w = site_with(&[theirs, SHOT]);
        let got = refs(
            &issue(&body, "alice", None, serde_json::json!([])),
            &alice,
            false,
            &asked(&w),
        );
        assert_eq!(got.fetch, [SHOT]);
        assert_eq!(got.outside, 1);
    }

    #[test]
    fn a_text_with_no_author_or_no_comments_is_read_as_far_as_it_goes() {
        let w = site_with(&[SHOT]);
        let got = refs(
            &serde_json::json!({"body": SHOT, "author": null}),
            &alice,
            false,
            &asked(&w),
        );
        assert!(got.fetch.is_empty());
        assert_eq!(got.outside, 1);
        let got = refs(
            &serde_json::json!({"body": SHOT, "author": {"login": "alice"}}),
            &alice,
            false,
            &asked(&w),
        );
        assert_eq!(got.fetch, [SHOT]);
    }

    #[test]
    fn the_key_of_the_refs_follows_the_title_the_links_and_the_rest() {
        let a = Refs {
            fetch: vec![SHOT.to_string()],
            zips: Vec::new(),
            outside: 0,
        };
        let b = Refs {
            fetch: vec![SHOT.to_string()],
            zips: Vec::new(),
            outside: 1,
        };
        assert_eq!(a.key("Map"), a.key("Map"));
        assert_ne!(a.key("Map"), a.key("Maps"));
        assert_ne!(a.key("Map"), b.key("Map"));
        assert!(!a.key("Map").contains(' '));
        let zipped = |sha256: &str| Refs {
            fetch: vec![SHOT.to_string()],
            zips: vec![Ok(Zip {
                link: ZIP.to_string(),
                sha256: sha256.to_string(),
            })],
            outside: 0,
        };
        assert_ne!(zipped(&SUM).key("Map"), a.key("Map"));
        assert_ne!(zipped(&SUM).key("Map"), zipped(&"b".repeat(64)).key("Map"));
    }

    const ZIP: &str = "https://files.example.org/p/proto.zip";
    static SUM: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| "a".repeat(64));

    #[test]
    fn a_zip_line_names_its_link_and_sha256() {
        let zip = Zip {
            link: ZIP.to_string(),
            sha256: SUM.clone(),
        };
        assert_eq!(
            zip_mark(&format!("Zip: {ZIP} sha256:{}", *SUM)),
            Some(Ok(zip.clone()))
        );
        assert_eq!(
            zip_mark(&format!("  Zip:\t{ZIP}   sha256:{}  \r", *SUM)),
            Some(Ok(zip))
        );
        for line in [
            "",
            "zip: x sha256:y",
            "A Zip: mid-line",
            "- Zip: a list item",
        ] {
            assert_eq!(zip_mark(line), None, "{line:?}");
        }
        for (line, word) in [
            ("Zip:".to_string(), ""),
            (format!("Zip: {ZIP}"), ZIP),
            (format!("Zip: {ZIP} {}", *SUM), ZIP),
            (format!("Zip: {ZIP} sha256:{}", SUM.to_uppercase()), ZIP),
            (format!("Zip: {ZIP} sha256:{}", &SUM[1..]), ZIP),
            (format!("Zip: {ZIP} x sha256:{}", *SUM), ZIP),
        ] {
            assert_eq!(zip_mark(&line), Some(Err(word.to_string())), "{line:?}");
        }
    }

    #[test]
    fn a_zip_line_is_read_only_with_zips_on_and_on_the_sites_word() {
        let line = format!("Zip: {ZIP} sha256:{}", *SUM);
        let github = format!(
            "Zip: https://github.com/user-attachments/files/5/p.zip sha256:{}",
            *SUM
        );
        let body = format!("{line}\n{line}\n> {line}\n{github}\nZip: nonsense");
        let comments = serde_json::json!([comment(
            &format!("Zip: https://files.example.org/theirs.zip sha256:{}", *SUM),
            "mallory",
            None
        )]);
        let ticket = issue(&body, "alice", None, comments);
        let w = site_with(&["https://github.com/user-attachments/files/5/p.zip"]);
        let off = refs(&ticket, &alice, false, &asked(&w));
        assert!(off.zips.is_empty());
        // Off, a Zip: line is text as before: its GitHub link is a file the
        // site lists.
        assert_eq!(
            off.fetch,
            ["https://github.com/user-attachments/files/5/p.zip"]
        );
        assert_eq!(off.outside, 0);
        let on = refs(&ticket, &alice, true, &asked(&w));
        assert!(on.fetch.is_empty());
        assert_eq!(
            on.zips,
            [
                Ok(Zip {
                    link: ZIP.to_string(),
                    sha256: SUM.clone()
                }),
                Ok(Zip {
                    link: "https://github.com/user-attachments/files/5/p.zip".to_string(),
                    sha256: SUM.clone()
                }),
                Err("nonsense".to_string()),
            ]
        );
        // The quoted line and mallory's line.
        assert_eq!(on.outside, 2);
    }

    /// The site's answer decides what is fetched, not the shape of the
    /// line: a link of the site's storage that the site does not list is
    /// fetched by no one, and one it lists is fetched on an allowed
    /// account's word.
    #[test]
    fn the_sites_answer_not_the_shape_of_a_line_decides_what_is_fetched() {
        let listed = "https://github.com/user-attachments/files/77/listed.html";
        let unlisted = "https://github.com/user-attachments/files/78/unlisted.html";
        let body = format!("see [a]({listed}) and [b]({unlisted})");
        let w = site_with(&[listed]);
        let got = refs(
            &issue(&body, "alice", None, serde_json::json!([])),
            &alice,
            false,
            &asked(&w),
        );
        assert_eq!(got.fetch, [listed]);
        // The unlisted link is no file of the site: neither fetched nor a
        // file of someone else either.
        assert_eq!(got.outside, 0);
    }
}
