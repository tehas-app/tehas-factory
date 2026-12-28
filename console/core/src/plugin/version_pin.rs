//! A plugin pinned by its release's version (tehas-app/tehas-factory#5803).
//! The commit it runs at is the one its grants line names; what the tag
//! `v<version>` names is asked of the repository, and an answer always
//! decides. What an answer said is kept in
//! `~/tehas/plugins/<name>/versions.json`, so a plugin goes on when the
//! repository cannot be asked. Nothing here reaches the network.

use crate::grammar::commit_id;
use crate::time::iso;
use serde::{Deserialize, Serialize};
use tehas_plugin_manifest::face::{version_fits, Fit};
use tehas_plugin_manifest::shown::{quoted, Keep};

/// What the tag of a version is, as its repository answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tag {
    /// The commit it names.
    At(String),
    /// The repository answered and has no such tag.
    Gone,
    /// No answer, with why.
    Silent(String),
}

impl Tag {
    /// No answer, for what git said on standard error: the end of it, as
    /// its first words are the address and its reason comes last.
    pub fn unanswered(err: &str) -> Tag {
        Tag::Silent(quoted(err, Keep::Tail))
    }
}

/// The arguments of `git ls-remote` for the tag: the ref, the commit behind
/// an annotated one, and HEAD, so that a repository without the tag has
/// something to list.
pub fn refs(tag: &str) -> [String; 3] {
    [
        format!("refs/tags/{tag}"),
        format!("refs/tags/{tag}^{{}}"),
        "HEAD".to_string(),
    ]
}

/// What `git ls-remote` printed for [`refs`], when it ended well. A ref is
/// taken by its whole name, as git also lists one that only ends like it.
/// A line that is no ref's is no answer, and neither is an empty list: git
/// ends well with one when the address gives an empty page, as a host under
/// repair may.
pub fn answer(out: &str, tag: &str) -> Tag {
    let [plain, behind, _] = refs(tag);
    let mut at = (None, None);
    for line in out.lines() {
        let Some((commit, name)) = line.split_once('\t').filter(|(c, _)| commit_id(c)) else {
            return Tag::Silent("its answer is no list of refs".to_string());
        };
        if name == behind {
            at.0 = Some(commit);
        } else if name == plain {
            at.1 = Some(commit);
        }
    }
    match at.0.or(at.1) {
        Some(commit) => Tag::At(commit.to_string()),
        None if out.is_empty() => Tag::Silent("its answer lists nothing".to_string()),
        None => Tag::Gone,
    }
}

/// The newest final release in what `git ls-remote --tags` printed: its tag
/// and the commit, the one behind an annotated tag. Final is `v` and three
/// numbers alone; the numbers decide, not the order of the list. Ok(None):
/// the list has no such tag. Err: the answer is no list of refs.
pub fn newest(out: &str) -> Result<Option<(String, String)>, String> {
    let mut best: Option<([u64; 3], String, String)> = None;
    for line in out.lines() {
        let (commit, name) = line
            .split_once('\t')
            .filter(|(c, _)| commit_id(c))
            .ok_or("its answer is no list of refs")?;
        let Some(tag) = name.strip_prefix("refs/tags/") else {
            continue;
        };
        let (tag, behind) = match tag.strip_suffix("^{}") {
            Some(tag) => (tag, true),
            None => (tag, false),
        };
        let Some(numbers) = numbers(tag) else {
            continue;
        };
        let newer = best.as_ref().is_none_or(|(was, _, _)| numbers > *was);
        let same = best.as_ref().is_some_and(|(was, _, _)| numbers == *was);
        if newer || (same && behind) {
            best = Some((numbers, tag.to_string(), commit.to_string()));
        }
    }
    Ok(best.map(|(_, tag, commit)| (tag, commit)))
}

/// Whether the final release `tag` comes after the version `than`: by the
/// numbers, and a final one after a pre-release of the same numbers.
pub fn newer(tag: &str, than: &str) -> bool {
    let of = |t: &str| numbers(t.split(['-', '+']).next().unwrap_or_default());
    match (numbers(tag), of(than)) {
        (Some(new), Some(old)) => new > old || (new == old && than.contains('-')),
        _ => false,
    }
}

/// The three numbers of a final release's tag.
fn numbers(tag: &str) -> Option<[u64; 3]> {
    if !is_tag(tag) {
        return None;
    }
    let parts: Vec<u64> = tag
        .strip_prefix('v')?
        .split('.')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// One version as its repository last answered for it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Seen {
    url: String,
    tag: String,
    commit: String,
    /// When the answer came, in Unix seconds.
    at: i64,
    /// Since when the repository has not answered. None: it did, last time.
    silent_since: Option<i64>,
}

/// `versions.json`: one commit to a version of a repository.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    api: u8,
    versions: Vec<Seen>,
}

impl Default for Record {
    fn default() -> Record {
        Record {
            api: 1,
            versions: Vec::new(),
        }
    }
}

impl Record {
    /// The file's text as a record. One that does not read confirms nothing.
    pub fn read(text: &str) -> Record {
        serde_json::from_str(text)
            .ok()
            .filter(|r: &Record| r.api == 1 && r.versions.iter().all(|s| commit_id(&s.commit)))
            .unwrap_or_default()
    }

    /// The file's text.
    pub fn json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    /// Keep what `tag` answered at `now`. A moved tag takes the place of the
    /// commit kept and a gone one drops it, so a later silence does not
    /// bring back what an answer refused.
    pub fn keep(&mut self, url: &str, version: &str, tag: &Tag, now: i64) {
        let of = |s: &Seen| s.url == url && s.tag == version;
        match tag {
            Tag::Silent(_) => {
                for s in self.versions.iter_mut().filter(|s| of(s)) {
                    s.silent_since.get_or_insert(now);
                }
            }
            Tag::Gone => self.versions.retain(|s| !of(s)),
            Tag::At(commit) => {
                self.versions.retain(|s| !of(s));
                self.versions.push(Seen {
                    url: url.to_string(),
                    tag: version.to_string(),
                    commit: commit.clone(),
                    at: now,
                    silent_since: None,
                });
            }
        }
    }

    /// Whether the version of `url` may run at `commit`, by what is kept:
    /// Ok with a note while its repository does not answer. Err is why not.
    pub fn stands(&self, url: &str, version: &str, commit: &str) -> Result<Option<String>, String> {
        let kept = self
            .versions
            .iter()
            .find(|s| s.url == url && s.tag == version);
        match kept {
            Some(s) if s.commit != commit => Err(moved(version, commit, &s.commit)),
            Some(s) => Ok(s.silent_since.map(|since| {
                format!(
                    "the tag {version} has not been checked since {}: its repository does not answer; it was at the granted commit on {}",
                    iso(since),
                    iso(s.at)
                )
            })),
            None => Err(format!(
                "the tag {version} is not known on this host to be at the granted commit {commit}"
            )),
        }
    }
}

/// The refusal of a tag that names another commit than the grants line.
fn moved(version: &str, granted: &str, now: &str) -> String {
    format!(
        "the tag {version} is at the commit {now} and the grants are for {granted}: nothing of {now} is used"
    )
}

/// Whether the version pin of the plugin `name` may run at `commit`, the one
/// its grants line names, once its repository was asked: `record` keeps the
/// answer. Ok has what a person is told, None when there is nothing to say.
pub fn decide(
    record: &mut Record,
    (name, url, version): (&str, &str, &str),
    commit: &str,
    tag: &Tag,
    now: i64,
) -> Result<Option<String>, String> {
    record.keep(url, version, tag, now);
    match tag {
        Tag::At(at) if at == commit => Ok(None),
        Tag::At(at) => Err(format!(
            "{}; run tehas plugin review {name}",
            moved(version, commit, at)
        )),
        Tag::Gone => Err(format!(
            "its repository has no tag {version}: pin a version it has, or the commit"
        )),
        Tag::Silent(why) => record.stands(url, version, commit).map_err(|not| {
            format!(
                "{not}, and its repository does not answer now: {why}; run tehas plugin review {name} once it does"
            )
        }),
    }
}

/// Whether `at` is a version's tag: `v`, three numbers and an optional
/// pre-release part. A branch, a short version or another shape is none.
pub fn is_tag(at: &str) -> bool {
    version_fits(at, None).is_ok()
}

/// Whether the `version` the manifest at `commit` names fits the tag the
/// plugin is pinned at. Ok has what a person is told. Err names both, the
/// rule and the ways out: a new release, or the commit in place of the tag.
pub fn fits(
    (name, url, version): (&str, &str, &str),
    commit: &str,
    manifest: Option<&str>,
) -> Result<Option<String>, String> {
    let fitted = version_fits(version, manifest)?;
    match fitted.fit {
        Fit::Same | Fit::Numbers | Fit::Unnamed => Ok(fitted.says),
        // A finding this copy does not know is no fit either.
        _ => Err(format!(
            "{}; to run this commit all the same, pin it by the commit: {name}={url}@{commit}",
            fitted
                .says
                .unwrap_or_else(|| format!("the manifest does not fit the tag {version}"))
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: &str = "0123456789abcdef0123456789abcdef01234567";
    const B: &str = "89abcdef0123456789abcdef0123456789abcdef";
    const URL: &str = "https://h.example/demo";
    const V: &str = "v1.2.0";
    const PIN: (&str, &str, &str) = ("demo", URL, V);

    #[test]
    fn the_newest_final_release_is_the_highest_and_not_the_last() {
        let list = |tags: &[(&str, &str)]| -> String {
            tags.iter()
                .map(|(c, t)| format!("{c}\trefs/tags/{t}\n"))
                .collect()
        };
        let got = |tags: &[(&str, &str)]| newest(&list(tags)).unwrap();
        let is = |t: &str, c: &str| Some((t.to_string(), c.to_string()));
        assert_eq!(
            got(&[(B, "v1.10.0"), (A, "v1.9.0"), (A, "v2.0.0-rc.1"), (A, "v3")]),
            is("v1.10.0", B)
        );
        // An annotated tag names the commit behind it, listed first or last.
        assert_eq!(got(&[(A, "v1.0.0"), (B, "v1.0.0^{}")]), is("v1.0.0", B));
        assert_eq!(got(&[(B, "v1.0.0^{}")]), is("v1.0.0", B));
        // The commit behind an older annotated tag, listed later, is not it.
        assert_eq!(
            got(&[(B, "v1.10.0"), (A, "v1.9.0"), (A, "v1.9.0^{}")]),
            is("v1.10.0", B)
        );
        assert_eq!(got(&[(A, "v1.0.0-beta.1"), (A, "main")]), None);
        assert_eq!(got(&[]), None);
        assert!(newer("v1.10.0", "v1.9.9") && newer("v2.0.0", "v2.0.0-rc.1"));
        for old in ["v2.0.0", "v2.0.1-beta.1", "v10.0.0", "main"] {
            assert!(!newer("v2.0.0", old), "{old}");
        }
        let branch = format!("{A}\trefs/heads/v9.0.0\n");
        assert_eq!(newest(&branch), Ok(None));
        assert!(newest("<html>\n").is_err());
    }

    fn at(c: &str) -> Tag {
        Tag::At(c.to_string())
    }

    fn silent() -> Tag {
        Tag::Silent("timed out".to_string())
    }

    #[test]
    fn a_tag_is_read_by_its_whole_name_and_to_the_commit_behind_it() {
        let head = format!("{B}\tHEAD\n");
        let plain = format!("{head}{A}\trefs/tags/{V}\n");
        assert_eq!(answer(&plain, V), at(A));
        let behind = format!("{plain}{B}\trefs/tags/{V}^{{}}\n");
        assert_eq!(answer(&behind, V), at(B), "an annotated tag");
        // A repository whose default branch is missing lists no HEAD.
        let tag = format!("{A}\trefs/tags/{V}\n");
        assert_eq!(answer(&tag, V), at(A));
        assert_eq!(answer(&head, V), Tag::Gone);
        let far = format!("{A}\trefs/remotes/x/HEAD\n");
        assert_eq!(answer(&far, V), Tag::Gone, "any ref is an answer");
        let other = format!("{head}{A}\trefs/heads/refs/tags/{V}\n");
        assert_eq!(answer(&other, V), Tag::Gone, "a ref that ends like it");
    }

    #[test]
    fn what_is_no_repositorys_list_is_no_answer() {
        let page = format!("{A}\tHEAD\n<html>");
        let short = format!("{A}\tHEAD\n0123abc\trefs/tags/{V}");
        for bad in ["", "<html>", "\n", &page, &short] {
            assert!(matches!(answer(bad, V), Tag::Silent(_)), "{bad}");
        }
    }

    #[test]
    fn a_tag_at_the_granted_commit_stands_with_nothing_to_say() {
        let mut r = Record::default();
        assert_eq!(decide(&mut r, PIN, A, &at(A), 10), Ok(None));
        assert_eq!(r.stands(URL, V, A), Ok(None));
    }

    #[test]
    fn a_tag_at_another_commit_is_refused_and_both_are_named() {
        let mut r = Record::default();
        decide(&mut r, PIN, A, &at(A), 10).unwrap();
        let why = decide(&mut r, PIN, A, &at(B), 20).unwrap_err();
        assert!(why.ends_with("; run tehas plugin review demo"), "{why}");
        assert!(why.contains(A) && why.contains(B), "{why}");
        // A silence after it does not bring the old commit back.
        assert!(decide(&mut r, PIN, A, &silent(), 30).is_err());
        assert!(r.stands(URL, V, A).is_err());
        // The tag put back does.
        assert_eq!(decide(&mut r, PIN, A, &at(A), 40), Ok(None));
    }

    #[test]
    fn a_tag_that_is_gone_is_refused_also_when_it_was_seen_before() {
        let mut r = Record::default();
        decide(&mut r, PIN, A, &at(A), 10).unwrap();
        let why = decide(&mut r, PIN, A, &Tag::Gone, 20).unwrap_err();
        assert!(
            why.contains("has no tag v1.2.0: pin a version it has"),
            "{why}"
        );
        // It was seen there once, so the reason does not say never.
        let why = decide(&mut r, PIN, A, &silent(), 30).unwrap_err();
        assert!(why.contains("is not known on this host"), "{why}");
    }

    #[test]
    fn with_no_answer_only_what_was_seen_at_this_commit_stands_and_since_when_is_said() {
        let mut r = Record::default();
        let why = decide(&mut r, PIN, A, &silent(), 5).unwrap_err();
        assert!(why.contains("tehas plugin review demo"), "{why}");
        assert!(why.contains("timed out"), "{why}");
        decide(&mut r, PIN, A, &at(A), 10).unwrap();
        for now in [20, 30] {
            let note = decide(&mut r, PIN, A, &silent(), now).unwrap().unwrap();
            assert!(note.contains(&iso(20)) && note.contains(&iso(10)), "{note}");
        }
        assert!(decide(&mut r, PIN, B, &silent(), 40).is_err());
        // An answer ends the silence.
        assert_eq!(decide(&mut r, PIN, A, &at(A), 50), Ok(None));
        assert_eq!(r.stands(URL, V, A), Ok(None));
    }

    #[test]
    fn a_version_is_kept_by_its_repository_and_apart_from_the_others() {
        let mut r = Record::default();
        decide(&mut r, PIN, A, &at(A), 10).unwrap();
        decide(&mut r, ("demo", URL, "v1.3.0"), B, &at(B), 20).unwrap();
        assert_eq!(r.stands(URL, V, A), Ok(None), "the first is not forgotten");
        assert!(r.stands("https://h.example/other", V, A).is_err());
        assert_eq!(Record::read(&r.json()), r);
    }

    #[test]
    fn a_manifest_of_another_version_is_refused_with_both_named_and_the_way_out() {
        assert_eq!(fits(PIN, A, Some("1.2.0")), Ok(None));
        let why = fits(PIN, A, Some("1.3.0")).unwrap_err();
        for part in [
            "v1.2.0",
            "1.3.0",
            "has to tag a new release",
            &format!("demo={URL}@{A}"),
        ] {
            assert!(why.contains(part), "{part}: {why}");
        }
        let said = fits(PIN, A, None).unwrap().unwrap();
        assert!(said.contains("names no version"), "{said}");
        let rc = ("demo", URL, "v1.2.0-rc.1");
        let said = fits(rc, A, Some("1.2.0")).unwrap().unwrap();
        assert!(said.contains("only the numbers were compared"), "{said}");
        assert!(fits(rc, A, Some("1.2.1")).is_err());
    }

    #[test]
    fn a_record_that_does_not_read_confirms_nothing() {
        let mut r = Record::default();
        decide(&mut r, PIN, A, &at(A), 10).unwrap();
        let good = r.json();
        for bad in [
            String::new(),
            "{".to_string(),
            good.replace("\"api\":1", "\"api\":2"),
            good.replace(A, "main"),
            good.replace("\"at\"", "\"when\""),
        ] {
            assert_eq!(Record::read(&bad), Record::default(), "{bad}");
        }
    }
}
