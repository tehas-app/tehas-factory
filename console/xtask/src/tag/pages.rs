//! The public list of releases, weighed before a tag adds a page to it. An
//! installed host reads that list, so the tagging command keeps a part of it
//! free.
//!
//! The size is the bytes of the answer that carries it, made here from the same types by the
//! same encoder. A page that is published by hand after the tag is not seen.

use serde_json::Value;
use tehas_adapter_api::frame::{Body, MAX_FRAME};
use tehas_adapter_api::typed;
use tehas_ports::{At, FileName, Release, ReleaseFile, ReleaseId, TagName, WebLink};

/// What the free bytes of the list are counted from.
pub const LIST_MAX: usize = MAX_FRAME;

/// The bytes of it that stay free once the tag's page is on the list.
pub const LIST_FREE: usize = 50_000;

/// More than the frame adds around the list.
const AROUND: usize = 64;

/// The arguments of gh that print each published release of `project`, one a
/// line: the drafts are the operator's own to see and on no public list.
pub fn asked(project: &str) -> Vec<String> {
    let each = ".[] | select(.draft | not) | {id, tag_name, name, prerelease, html_url, body, assets: [.assets[] | {name, size}]} | tojson";
    let from = format!("repos/{project}/releases?per_page=100");
    ["api", "--paginate", "--jq", each, &from]
        .map(str::to_string)
        .to_vec()
}

/// The releases that gh printed for [`asked`]; None when a line is none.
pub fn read(out: &str) -> Option<Vec<Release>> {
    out.lines().map(one).collect()
}

fn one(line: &str) -> Option<Release> {
    let v: Value = serde_json::from_str(line).ok()?;
    // A release may have no title and no text; a key that is not there is no
    // answer.
    let text = |k: &str| match v.get(k)? {
        Value::Null => Some(""),
        said => said.as_str(),
    };
    let mut r = Release::new(
        ReleaseId::new(v.get("id")?.as_u64()?.to_string()),
        TagName::new(text("tag_name")?).ok()?,
        WebLink::new(text("html_url")?).ok()?,
    );
    r.title = text("name")?.to_string();
    r.notes = text("body")?.to_string();
    r.prerelease = v.get("prerelease")?.as_bool()?;
    r.published = Some(now());
    for file in v.get("assets")?.as_array()? {
        let name = FileName::new(file.get("name")?.as_str()?).ok()?;
        r.files
            .push(ReleaseFile::new(name, file.get("size")?.as_u64()?));
    }
    Some(r)
}

/// A time of publication: any of these years takes the same bytes.
fn now() -> At {
    At::new(1_800_000_000)
}

/// The release that a tag of `project` adds, with the page `notes`: six files,
/// each counted as a large one.
pub fn coming(project: &str, tag: &str, notes: &str) -> Option<Release> {
    let link = format!("https://github.com/{project}/releases/tag/{tag}");
    let mut r = Release::new(
        ReleaseId::new("9999999999"),
        TagName::new(tag).ok()?,
        WebLink::new(link).ok()?,
    );
    r.title = tag.to_string();
    r.notes = notes.to_string();
    r.prerelease = tag.contains('-');
    r.published = Some(now());
    for word in ["tehas", "tehas-factory"] {
        for end in ["", ".minisig", ".sha256"] {
            let name = format!("{word}-{tag}-linux-x86_64.tar.gz{end}");
            let size = u64::from(u32::MAX);
            r.files
                .push(ReleaseFile::new(FileName::new(name).ok()?, size));
        }
    }
    Some(r)
}

/// The bytes of the answer that carries `list`.
pub fn size(list: &[Release]) -> Result<usize, String> {
    Ok(Body::item(typed::encode(list)?).encoded().len() + AROUND)
}

/// The bytes that stay free on the list once the page `notes` of `tag` is on it,
/// below 0 when it is over: Err when that cannot be told.
pub fn free(list: Vec<Release>, project: &str, tag: &str, notes: &str) -> Result<i64, String> {
    let coming = coming(project, tag, notes).ok_or(format!("{tag} makes no page of {project}"))?;
    let size = size(&[list, vec![coming]].concat())?;
    Ok(LIST_MAX as i64 - size as i64)
}

#[cfg(test)]
mod tests;
