//! The shapes of gh's command line that a port answers (#4860): the
//! wrapper's table. gh's command line is the wrapper's API; a call that is
//! exactly one of these shapes can go to the blueprints port, and every
//! other call goes to the real gh, as it always has.
//!
//! The table is narrow on purpose. A shape is taken only when every word of
//! the call is read: a flag the table does not know, a flag given twice, a
//! second number, `--jq` or `--template` on a view, or a `--json` field
//! outside [`Field`] makes the call no shape, and the real gh answers it.
//! A label is not here: the ports write tehas's own markers, not a free
//! label, so `--add-label` and `--remove-label` stay gh's.
//!
//! What gh prints for a shape is the port's to give in gh's form: the
//! issue's URL for a create, an edit or a comment, and the JSON object of
//! the fields asked for a view.

use std::num::NonZeroU64;
use std::path::PathBuf;

/// A body, as gh takes it: the text itself, a file, or standard input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Body {
    /// `--body <text>`, `-b <text>`.
    Text(String),
    /// `--body-file <path>`, `-F <path>`.
    File(PathBuf),
    /// `--body-file -`, `-F -`.
    Stdin,
}

/// A field `gh issue view --json` may ask that the port answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Number,
    Title,
    Body,
    State,
    Url,
}

impl Field {
    fn of(word: &str) -> Option<Field> {
        Some(match word {
            "number" => Field::Number,
            "title" => Field::Title,
            "body" => Field::Body,
            "state" => Field::State,
            "url" => Field::Url,
            _ => return None,
        })
    }

    /// The field's name in gh's JSON.
    pub fn name(self) -> &'static str {
        match self {
            Field::Number => "number",
            Field::Title => "title",
            Field::Body => "body",
            Field::State => "state",
            Field::Url => "url",
        }
    }
}

/// One call of gh that a port answers. `repo` is the `--repo` given, if
/// any; without one gh asks the checkout's remote, and so does the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// `gh issue view <n> --json <fields>`.
    View {
        repo: Option<String>,
        no: NonZeroU64,
        fields: Vec<Field>,
    },
    /// `gh issue comment <n> --body ...`.
    Comment {
        repo: Option<String>,
        no: NonZeroU64,
        body: Body,
    },
    /// `gh issue create --title ... --body ...`.
    Open {
        repo: Option<String>,
        title: String,
        body: Body,
    },
    /// `gh issue edit <n>` with a title, a body or both.
    Edit {
        repo: Option<String>,
        no: NonZeroU64,
        title: Option<String>,
        body: Option<Body>,
    },
}

impl Shape {
    /// The `--repo` the call gave, if any.
    pub fn repo(&self) -> Option<&str> {
        match self {
            Shape::View { repo, .. }
            | Shape::Comment { repo, .. }
            | Shape::Open { repo, .. }
            | Shape::Edit { repo, .. } => repo.as_deref(),
        }
    }
}

/// A flag the table reads, by its long name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Flag {
    Repo,
    Title,
    Body,
    BodyFile,
    Json,
}

fn flag(word: &str) -> Option<Flag> {
    Some(match word {
        "-R" | "--repo" => Flag::Repo,
        "-t" | "--title" => Flag::Title,
        "-b" | "--body" => Flag::Body,
        "-F" | "--body-file" => Flag::BodyFile,
        "--json" => Flag::Json,
        _ => return None,
    })
}

/// A flag and its value as one word, as gh takes them: `--repo=o/r`, and a
/// short flag with its value attached, `-Ro/r` or `-R=o/r`.
fn attached(word: &str) -> Option<(Flag, &str)> {
    if let Some((name, value)) = word.split_once('=').filter(|_| word.starts_with("--")) {
        return Some((flag(name)?, value));
    }
    let rest = word.strip_prefix('-').filter(|r| !r.starts_with('-'))?;
    let mut chars = rest.chars();
    let f = flag(&format!("-{}", chars.next()?))?;
    let value = chars.as_str();
    if value.is_empty() {
        return None;
    }
    Some((f, value.strip_prefix('=').unwrap_or(value)))
}

fn number(word: &str) -> Option<NonZeroU64> {
    if word.is_empty() || !word.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    word.parse().ok()
}

/// What the words after the verb gave: each flag once, at most one number.
#[derive(Default)]
struct Read {
    repo: Option<String>,
    title: Option<String>,
    body: Option<String>,
    body_file: Option<String>,
    json: Option<String>,
    no: Option<NonZeroU64>,
}

impl Read {
    fn set(&mut self, f: Flag, value: &str) -> Option<()> {
        let slot = match f {
            Flag::Repo => &mut self.repo,
            Flag::Title => &mut self.title,
            Flag::Body => &mut self.body,
            Flag::BodyFile => &mut self.body_file,
            Flag::Json => &mut self.json,
        };
        if slot.is_some() {
            return None;
        }
        *slot = Some(value.to_string());
        Some(())
    }

    fn of(words: &[String]) -> Option<Read> {
        let mut r = Read::default();
        let mut k = 0;
        while k < words.len() {
            let w = words[k].as_str();
            if let Some(f) = flag(w) {
                r.set(f, words.get(k + 1)?)?;
                k += 2;
                continue;
            }
            if let Some((f, value)) = attached(w) {
                r.set(f, value)?;
            } else {
                // A word that is neither a flag the table reads nor the one
                // number makes the call no shape.
                let n = number(w)?;
                if r.no.replace(n).is_some() {
                    return None;
                }
            }
            k += 1;
        }
        if r.repo.as_deref().is_some_and(|repo| !repo_shaped(repo)) {
            return None;
        }
        Some(r)
    }

    /// The body given, by text or by file; never both.
    fn body(&mut self) -> Option<Option<Body>> {
        match (self.body.take(), self.body_file.take()) {
            (Some(_), Some(_)) => None,
            (Some(text), None) => Some(Some(Body::Text(text))),
            (None, Some(path)) if path == "-" => Some(Some(Body::Stdin)),
            (None, Some(path)) if !path.is_empty() => Some(Some(Body::File(path.into()))),
            (None, Some(_)) => None,
            (None, None) => Some(None),
        }
    }
}

/// `<owner>/<name>`, each a word of letters, digits, `-`, `_` and `.`.
pub fn repo_shaped(repo: &str) -> bool {
    let ok = |w: &str| {
        !w.is_empty()
            && w.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    };
    matches!(repo.split_once('/'), Some((o, n)) if ok(o) && ok(n))
}

/// The shape of a call, from gh's first word on; `None` when it is none of
/// the table's, and the real gh answers it.
pub fn shape(args: &[String]) -> Option<Shape> {
    let (cmd, verb) = (args.first()?.as_str(), args.get(1)?.as_str());
    if cmd != "issue" {
        return None;
    }
    let mut r = Read::of(&args[2..])?;
    let repo = r.repo.take();
    match verb {
        "view" => {
            if r.title.is_some() || r.body.is_some() || r.body_file.is_some() {
                return None;
            }
            let json = r.json.take()?;
            let fields = json.split(',').map(Field::of).collect::<Option<Vec<_>>>()?;
            if fields.is_empty() {
                return None;
            }
            Some(Shape::View {
                repo,
                no: r.no?,
                fields,
            })
        }
        "comment" => {
            if r.title.is_some() || r.json.is_some() {
                return None;
            }
            Some(Shape::Comment {
                repo,
                no: r.no?,
                body: r.body()??,
            })
        }
        "create" => {
            if r.no.is_some() || r.json.is_some() {
                return None;
            }
            let title = r.title.take().filter(|t| !t.is_empty())?;
            Some(Shape::Open {
                repo,
                title,
                body: r.body()??,
            })
        }
        "edit" => {
            if r.json.is_some() {
                return None;
            }
            let no = r.no?;
            let title = r.title.take();
            let body = r.body()?;
            if title.is_none() && body.is_none() {
                return None;
            }
            Some(Shape::Edit {
                repo,
                no,
                title,
                body,
            })
        }
        _ => None,
    }
}

/// Whether the host's wrapper hands a call to the port (`tehas-cycle
/// gh-port`) before gh: a shape of the table, its body not on standard
/// input (gh's alone: a fallback must find it unread), its `--repo` the
/// factory's own TEHAS_REPO, and the operator's adapter host serving this
/// home. On a read-only instance only a view: a write stays on gh's path,
/// where the read-only rule refuses it.
pub fn routed(
    args: &[String],
    lookup: &dyn Fn(&str) -> Option<String>,
    home: Option<&std::path::Path>,
    read_only: bool,
) -> bool {
    let Some(s) = shape(args) else {
        return false;
    };
    let stdin = match &s {
        Shape::Comment { body, .. } | Shape::Open { body, .. } => *body == Body::Stdin,
        Shape::Edit { body, .. } => body.as_ref() == Some(&Body::Stdin),
        Shape::View { .. } => false,
    };
    let own = lookup("TEHAS_REPO").unwrap_or_default();
    !stdin
        && !own.is_empty()
        && s.repo() == Some(own.as_str())
        && (!read_only || matches!(s, Shape::View { .. }))
        && tehas_core::features::adapter_host_in(lookup, home)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(words: &str) -> Option<Shape> {
        let args: Vec<String> = words.split(' ').map(String::from).collect();
        shape(&args)
    }

    fn n(k: u64) -> NonZeroU64 {
        NonZeroU64::new(k).unwrap()
    }

    #[test]
    fn a_view_with_known_fields_is_a_shape() {
        assert_eq!(
            s("issue view 12 --json title,body -R o/r"),
            Some(Shape::View {
                repo: Some("o/r".into()),
                no: n(12),
                fields: vec![Field::Title, Field::Body],
            })
        );
        assert_eq!(
            s("issue view --json=number,state,url 3"),
            Some(Shape::View {
                repo: None,
                no: n(3),
                fields: vec![Field::Number, Field::State, Field::Url],
            })
        );
    }

    #[test]
    fn a_view_gh_must_print_or_filter_is_no_shape() {
        for words in [
            "issue view 12",
            "issue view 12 --json labels",
            "issue view 12 --json title, ",
            "issue view 12 --json title --jq .title",
            "issue view 12 --json title --template x",
            "issue view 12 --json title --comments",
            "issue view 12 13 --json title",
            "issue view --json title",
            "issue view 0 --json title",
            "issue view 12 --json title --json body",
            "issue view 12 --json title -R not-a-repo",
        ] {
            assert_eq!(s(words), None, "{words}");
        }
    }

    #[test]
    fn a_comment_takes_one_body_by_text_file_or_stdin() {
        assert_eq!(
            s("issue comment 7 --body hi"),
            Some(Shape::Comment {
                repo: None,
                no: n(7),
                body: Body::Text("hi".into()),
            })
        );
        assert_eq!(
            s("issue comment 7 -F /tmp/b.md --repo=o/r"),
            Some(Shape::Comment {
                repo: Some("o/r".into()),
                no: n(7),
                body: Body::File("/tmp/b.md".into()),
            })
        );
        assert_eq!(
            s("issue comment 7 -F -"),
            Some(Shape::Comment {
                repo: None,
                no: n(7),
                body: Body::Stdin,
            })
        );
        assert_eq!(
            s("issue comment 7 -bhi"),
            Some(Shape::Comment {
                repo: None,
                no: n(7),
                body: Body::Text("hi".into()),
            })
        );
        for words in [
            "issue comment 7",
            "issue comment 7 --body a --body-file f",
            "issue comment 7 --body a --edit-last",
            "issue comment --body a",
            "issue comment 7 --title t --body a",
        ] {
            assert_eq!(s(words), None, "{words}");
        }
    }

    #[test]
    fn a_create_needs_a_title_and_a_body_and_nothing_else() {
        assert_eq!(
            s("issue create --title T --body-file b.md"),
            Some(Shape::Open {
                repo: None,
                title: "T".into(),
                body: Body::File("b.md".into()),
            })
        );
        for words in [
            "issue create --title T",
            "issue create --body B",
            "issue create --title T --body B --label bug",
            "issue create --title T --body B --assignee me",
            "issue create 3 --title T --body B",
            "issue create --title  --body B",
        ] {
            assert_eq!(s(words), None, "{words}");
        }
    }

    #[test]
    fn an_edit_of_title_or_body_is_a_shape_and_a_label_is_not() {
        assert_eq!(
            s("issue edit 4 -t T"),
            Some(Shape::Edit {
                repo: None,
                no: n(4),
                title: Some("T".into()),
                body: None,
            })
        );
        assert_eq!(
            s("issue edit 4 --body B --title T"),
            Some(Shape::Edit {
                repo: None,
                no: n(4),
                title: Some("T".into()),
                body: Some(Body::Text("B".into())),
            })
        );
        for words in [
            "issue edit 4",
            "issue edit 4 --add-label x",
            "issue edit 4 --title T --remove-label x",
            "issue edit --title T",
            "issue edit 4 --title T --milestone m",
        ] {
            assert_eq!(s(words), None, "{words}");
        }
    }

    #[test]
    fn only_issue_calls_are_shapes() {
        for words in [
            "pr view 1 --json title",
            "pr comment 1 --body b",
            "api repos/o/r/issues/1",
            "issue list",
            "issue close 1",
            "label create x",
        ] {
            assert_eq!(s(words), None, "{words}");
        }
    }
    #[test]
    fn only_a_shape_of_the_factory_s_repo_on_a_served_home_is_routed() {
        let home = std::env::temp_dir().join(format!("ghr-{}", std::process::id()));
        std::fs::create_dir_all(home.join("libexec")).unwrap();
        std::fs::write(home.join("libexec/tehas-adapter"), "").unwrap();
        let served = |name: &str| match name {
            "TEHAS_REPO" => Some("o/r".to_string()),
            "TEHAS_ADAPTER_SOCK_DIR" => Some("/run/x".to_string()),
            _ => None,
        };
        let w = |words: &str| words.split(' ').map(String::from).collect::<Vec<_>>();
        assert!(routed(
            &w("issue view 1 --json title -R o/r"),
            &served,
            Some(&home),
            false
        ));
        assert!(routed(
            &w("issue view 1 --json title -R o/r"),
            &served,
            Some(&home),
            true
        ));
        assert!(routed(
            &w("issue comment 1 --body b -R o/r"),
            &served,
            Some(&home),
            false
        ));
        // No adapter host: never routed, whatever the call.
        let _ = std::fs::remove_dir_all(&home);
        assert!(!routed(
            &w("issue view 1 --json title -R o/r"),
            &served,
            Some(&home),
            false
        ));
        let none = |_: &str| None;
        assert!(!routed(
            &w("issue view 1 --json title -R o/r"),
            &none,
            None,
            false
        ));
        // Another repository, no --repo, stdin, or a write when read-only:
        // never routed, before the adapter host is asked.
        std::fs::create_dir_all(home.join("libexec")).unwrap();
        std::fs::write(home.join("libexec/tehas-adapter"), "").unwrap();
        for (words, ro) in [
            ("issue view 1 --json title -R x/y", false),
            ("issue view 1 --json title", false),
            ("issue comment 1 -F - -R o/r", false),
            ("issue edit 1 -F - -R o/r", false),
            ("issue comment 1 --body b -R o/r", true),
            ("issue list -R o/r", false),
        ] {
            assert!(!routed(&w(words), &served, Some(&home), ro), "{words}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }
}
