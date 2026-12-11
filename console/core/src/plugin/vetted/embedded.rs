//! The embedded annex plugin's standing (plugin standard std4 §3a and §11,
//! decision 424; tehas-app/tehas-factory#4479): the reader of an annex
//! package's plugin roots, the package path, and the one answer of whether
//! a plugin it delivered stands embedded.
//!
//! The trust root is industry's vouched set, fed into the [`Blessing`]
//! source, never the annex and never a manifest. A plugin stands embedded
//! only when both hold: it was read here, from its own root `plugin/<name>/`
//! of the annex package it was delivered in, and the vouched entry of that
//! annex names the same release tag, the same release key and a record
//! whose name, repository id, commit and package digest all equal what this
//! reader found. The package digest is recomputed here from the delivered
//! bytes, never taken from the package or the manifest. A [`Package`] is
//! made by [`Package::read`] alone, so a plugin installed on its own, from
//! a release, from the vetted list or sideloaded, has no package to show
//! and no standing to ask for, whatever its manifest says.
//!
//! The standing is blessed with full access (decision 424): every grant
//! its manifest asks is given, the families an admin grants by hand
//! included, and an adapter is allowed with no named blessing. It holds
//! only while the plugin feature is on (guarantees 1 and 5) and only while
//! industry's latest answer still vouches for that release under that key.
//! Nothing here reaches the network, the disk or the clock: the delivery
//! edge hands over the package's files, its release key and industry's
//! answer.

use super::{Blessing, Vouched};
use crate::plugin::manifest::{self, Manifest};
use crate::plugin::{grant, is_name, quoted, shown, Keep};
use crate::sum::sha256_hex;
use crate::text::hidden;
use std::collections::{BTreeMap, BTreeSet};

/// The top level folder of an annex package that holds its embedded
/// plugins, one root per plugin.
const FOLDER: &str = "plugin/";
/// A root's manifest.
const MANIFEST: &str = "tehas-plugin.json";
/// A root's package index (std4 §3a).
const INDEX: &str = "tehas-package.sha256";
/// The folders a root holds beside its manifest and index (std4 §3a).
const DIST: &str = "dist/";
const SKILLS: &str = "skills/";
/// A UI plugin's prototype and its oracle: in the root of the repository,
/// never part of a package, so never read and never in the digest.
const PROTOTYPE: &str = "prototype/";
/// A minisign public key decoded: 2 bytes of algorithm, 8 of key id and
/// 32 of key.
const KEY_BYTES: usize = 42;
/// The most files under `plugin/` read, and their most bytes in all.
const FILES_MAX: usize = 1024;
const BYTES_MAX: usize = 64 << 20;

/// One plugin root read from the package.
struct Root {
    name: String,
    manifest: Manifest,
    repo_id: String,
    commit: String,
    /// The sha256 of the root's own index, as this reader computed it.
    package_sha256: String,
    /// The root's files by their path within the root, prototype excluded.
    files: Vec<(String, Vec<u8>)>,
}

/// One annex package as the delivery path handed it over, its plugin roots
/// read and checked (std4 §3a, §11): the annex, the release tag, the
/// sha256 of the release key the package came with, and each root. The
/// only way to make one is [`Package::read`].
pub struct Package {
    annex: String,
    tag: String,
    /// The release version the manifests were read under.
    release: String,
    key_sha256: String,
    roots: Vec<Root>,
}

/// What an embedded plugin holds while it stands (decision 424): its
/// manifest and files as they sit in its root, covered by the package
/// digest the vouch names, and every grant the manifest asks. Only
/// [`Blessing::standing`] makes one: its fields are private and read
/// through its accessors, so no other code builds a standing that claims
/// grants. It borrows the package and not the blessing, so it answers for
/// the blessing it was asked of alone: after each
/// [`Blessing::with_vouched`] it must be asked again of the new blessing.
pub struct Standing<'a> {
    /// The manifest, byte for byte as the root holds it: an embedded
    /// adapter's origins and its adapter block come from here, never from
    /// a vetted entry.
    manifest: &'a Manifest,
    /// The root's files by their path within the root, the manifest and
    /// the index included: an adapter's `dist/routes.json` is read from
    /// here.
    files: &'a [(String, Vec<u8>)],
    /// Every grant the manifest asks, given with no admin grant: the
    /// families held for an admin on any other plugin included.
    grants: Vec<String>,
}

impl<'a> Standing<'a> {
    /// The manifest, byte for byte as the root holds it.
    pub fn manifest(&self) -> &'a Manifest {
        self.manifest
    }

    /// The root's files by their path within the root.
    pub fn files(&self) -> &'a [(String, Vec<u8>)] {
        self.files
    }

    /// Every grant the manifest asks, given with no admin grant.
    pub fn grants(&self) -> &[String] {
        &self.grants
    }
}

impl Package {
    /// Read the plugin roots of the annex package `annex` at the release
    /// tag `tag`, whose manifests name the release version `release`, the
    /// tag's `<major>.<minor>` (a tag of another shape or another release
    /// refuses the package), from the package's `files` (each a path in the
    /// package and its bytes), with `key` the text of the release public
    /// key the package was checked against. Files outside `plugin/` are
    /// the annex's own and are not read. Any fault refuses the package
    /// whole, every reason said: a path that is not plain (relative and
    /// printable), is given twice or equals another once case folded, a
    /// file directly under `plugin/`, a root whose name is no
    /// plugin name, a root holding anything but its manifest, its index,
    /// `dist/` and `skills/`, an index that does not match the root's
    /// files, a manifest the embedded read refuses or that carries no
    /// `repo_id` or `commit`, skill files the manifest does not match, two
    /// roots naming two repositories or two commits, and a key that is no
    /// minisign public key. A root's `prototype/` is never read.
    pub fn read(
        annex: &str,
        tag: &str,
        release: &str,
        key: &str,
        files: &[(String, Vec<u8>)],
    ) -> Result<Package, Vec<String>> {
        let mut why = Vec::new();
        let key_sha256 = key_sha256(key).map_err(|e| why.push(e)).ok();
        if super::release_of(tag).as_deref() != Some(release) {
            let numbers =
                !release.is_empty() && release.bytes().all(|b| b.is_ascii_digit() || b == b'.');
            why.push(format!(
                "the tag {} is not a release tag of the release {}",
                shown(tag, super::release_of(tag).is_some()),
                shown(release, numbers)
            ));
        }
        let held = match folders(files) {
            Ok(h) => h,
            Err(e) => {
                why.push(e);
                return Err(why);
            }
        };
        let mut roots = Vec::new();
        for (name, files) in held {
            match root(name, files, annex, release) {
                Ok(r) => roots.push(r),
                Err(mut e) => why.append(&mut e),
            }
        }
        if let Some(first) = roots.first() {
            if roots
                .iter()
                .any(|r| r.repo_id != first.repo_id || r.commit != first.commit)
            {
                why.push(
                    "the roots name two repositories or two commits, and one package is \
                     built from one"
                        .to_string(),
                );
            }
        }
        match key_sha256 {
            Some(key_sha256) if why.is_empty() => Ok(Package {
                annex: annex.to_string(),
                tag: tag.to_string(),
                release: release.to_string(),
                key_sha256,
                roots,
            }),
            _ => Err(why),
        }
    }

    /// The names of the plugins the package delivered, sorted.
    pub fn names(&self) -> Vec<&str> {
        self.roots.iter().map(|r| r.name.as_str()).collect()
    }
}

impl Blessing {
    /// Whether the plugin `plugin` of the delivered `package` stands
    /// embedded, and what it then holds; Err names why it does not.
    /// `plugins_on` is the plugin feature's switch: with plugins off
    /// nothing embedded stands, an adapter included (guarantees 1 and
    /// 5). Then the source must hold a vouched entry for the package's
    /// annex, with the package's tag, its release version and its release
    /// key digest, and a
    /// record equal to the root in name, repository id, commit and
    /// package digest; never a name or a digest alone. An annex industry
    /// no longer vouches for, a release it has not vouched yet and a key
    /// that changed each end the standing.
    pub fn standing<'a>(
        &self,
        plugins_on: bool,
        package: &'a Package,
        plugin: &str,
    ) -> Result<Standing<'a>, String> {
        if !plugins_on {
            return Err("plugins are off, and nothing embedded runs with them off".to_string());
        }
        let Some(root) = package.roots.iter().find(|r| r.name == plugin) else {
            return Err(format!(
                "the annex package of {} delivered no plugin {}",
                shown(&package.annex, true),
                shown(plugin, true)
            ));
        };
        let Some(entry) = self.vouched.get(&package.annex) else {
            return Err(format!(
                "industry vouches for no release of the annex {}",
                shown(&package.annex, true)
            ));
        };
        vouches(entry, package, root)?;
        Ok(Standing {
            manifest: &root.manifest,
            files: &root.files,
            grants: root
                .manifest
                .asks
                .iter()
                .filter(|a| grant::check(a).is_ok())
                .cloned()
                .collect(),
        })
    }
}

/// The match of std4 §11: the entry is of the package's release tag and
/// release version (the one its manifests' claims were read under), under
/// the package's key, and its record of the root's name equals the root on
/// every field; never a name or a digest alone. A name is given once in an
/// entry, so the record of that name is the only one that could match.
/// Err names the first part that differs, so a refusal says its reason.
fn vouches(entry: &Vouched, package: &Package, root: &Root) -> Result<(), String> {
    let annex = shown(&package.annex, true);
    if entry.annex != package.annex {
        return Err(format!(
            "industry's vouch names the annex {} and not {annex}",
            shown(&entry.annex, true)
        ));
    }
    if entry.tag != package.tag
        || super::release_of(&entry.tag).as_deref() != Some(package.release.as_str())
    {
        return Err(format!(
            "industry vouches for the annex {annex} at the tag {}, and the package is of \
             the tag {}",
            shown(&entry.tag, true),
            shown(&package.tag, true)
        ));
    }
    if entry.key_sha256 != package.key_sha256 {
        return Err(format!(
            "industry vouches for the annex {annex} under another release key than the \
             one the package came with"
        ));
    }
    let Some(record) = entry.plugins.iter().find(|p| p.name == root.name) else {
        return Err(format!(
            "industry's vouch for the annex {annex} has no record of the plugin {}",
            shown(&root.name, true)
        ));
    };
    for (field, vouched, found) in [
        ("repo_id", &record.repo_id, &root.repo_id),
        ("commit", &record.commit, &root.commit),
        (
            "package_sha256",
            &record.package_sha256,
            &root.package_sha256,
        ),
    ] {
        if vouched != found {
            return Err(format!(
                "the plugin {}'s {field} differs from industry's vouch for the annex {annex}",
                shown(&root.name, true)
            ));
        }
    }
    Ok(())
}

/// The `key_sha256` of a release public key as its file holds it: the
/// sha256 of the 42 bytes its base64 line decodes to, so the untrusted
/// comment and the line endings never change it (pm ruling of
/// tehas-app/tehas-factory#4479). The file is a comment line beginning
/// `untrusted comment:` and the base64 line; anything else refuses it.
fn key_sha256(key: &str) -> Result<String, String> {
    let mut lines = key.lines();
    if !lines
        .next()
        .is_some_and(|l| l.starts_with("untrusted comment:"))
    {
        return Err("the release key does not begin with its untrusted comment".to_string());
    }
    let line = lines
        .next()
        .map(|l| l.trim_matches(|c: char| c.is_ascii_whitespace()))
        .unwrap_or("");
    if lines.any(|l| !l.trim_matches(|c: char| c.is_ascii_whitespace()).is_empty()) {
        return Err("the release key holds more than its comment and its key".to_string());
    }
    match base64(line) {
        Some(bytes) if bytes.len() == KEY_BYTES => Ok(sha256_hex(&bytes)),
        _ => Err(format!(
            "the release key's line is not the base64 of {KEY_BYTES} bytes"
        )),
    }
}

/// Standard base64 with its padding, strictly: None for any other byte,
/// a length that is not a multiple of four, or padding anywhere but the
/// end.
fn base64(s: &str) -> Option<Vec<u8>> {
    let value = |b: u8| -> Option<u32> {
        Some(match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let bytes = s.as_bytes();
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let pad = bytes.iter().rev().take_while(|b| **b == b'=').count();
    if pad > 2 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() / 4 * 3);
    let last = bytes.len() / 4 - 1;
    for (i, quad) in bytes.chunks(4).enumerate() {
        let pads = if i == last { pad } else { 0 };
        let mut n = 0u32;
        for (j, b) in quad.iter().enumerate() {
            let v = if j >= 4 - pads { 0 } else { value(*b)? };
            n = n << 6 | v;
        }
        let three = [(n >> 16) as u8, (n >> 8) as u8, n as u8];
        out.extend_from_slice(&three[..3 - pads]);
    }
    Some(out)
}

/// A path that stays where it is put and prints as it is: relative, `/`
/// between parts, no empty, `.` or `..` part, no backslash. The printable
/// set: no control character (C0, DEL and C1, NUL among them) and none
/// that [`hidden`] names; a space and the letters of any script are in it.
fn is_plain(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.chars().any(|c| c.is_control() || hidden(c))
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

/// The byte offset of the first fault of a malformed index line: a digest
/// that is not 64 lowercase hex, other than two spaces after it, a
/// character [`is_plain`] refuses or a backslash, an empty, `.` or `..`
/// part, or the index naming itself.
fn fault_at(line: &str) -> usize {
    let hex = line
        .bytes()
        .take(64)
        .take_while(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b))
        .count();
    if hex < 64 {
        return hex;
    }
    if !line[64..].starts_with("  ") {
        return 64;
    }
    let path = &line[66..];
    let char_at = path
        .char_indices()
        .find(|(_, c)| c.is_control() || hidden(*c) || *c == '\\')
        .map(|(i, _)| i);
    let mut part_at = None;
    let mut i = 0;
    for part in path.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            part_at = Some(i);
            break;
        }
        i += part.len() + 1;
    }
    66 + match (char_at, part_at) {
        (Some(a), Some(b)) => a.min(b),
        (a, b) => a.or(b).unwrap_or(0),
    }
}

/// The first two paths of `paths`, or of the folders that hold them, that
/// differ and are equal once case folded (`to_lowercase` of the whole
/// path): on a disk that folds case one would take the other's place.
fn folded_twice<'a>(paths: impl Iterator<Item = &'a str>) -> Option<(&'a str, &'a str)> {
    let mut seen: BTreeMap<String, &str> = BTreeMap::new();
    for path in paths {
        let folders = path.match_indices('/').map(|(i, _)| &path[..i]);
        for p in folders.chain([path]) {
            match seen.insert(p.to_lowercase(), p) {
                Some(other) if other != p => return Some((other, p)),
                _ => {}
            }
        }
    }
    None
}

/// The files of each root by the root's name, each by its path within the
/// root.
type Roots<'a> = BTreeMap<&'a str, Vec<(&'a str, &'a [u8])>>;

/// The package's files under `plugin/`, by root, each by its path within
/// the root, a root's `prototype/` left out unread. A root seen only
/// through its prototype is still a root, and is refused for holding no
/// manifest.
fn folders(files: &[(String, Vec<u8>)]) -> Result<Roots<'_>, String> {
    let mut seen = BTreeSet::new();
    let mut held: Roots = BTreeMap::new();
    let (mut count, mut bytes) = (0usize, 0usize);
    for (path, body) in files {
        let Some(rest) = path.strip_prefix(FOLDER) else {
            continue;
        };
        if !is_plain(path) {
            return Err(format!(
                "{}: not a plain path in the package",
                shown(path, false)
            ));
        }
        if !seen.insert(path.as_str()) {
            return Err(format!("{}: given twice", shown(path, false)));
        }
        let Some((name, inner)) = rest.split_once('/') else {
            return Err(format!(
                "{}: a file directly under {FOLDER}, where only plugin roots sit",
                shown(path, false)
            ));
        };
        let at = held.entry(name).or_default();
        if inner.starts_with(PROTOTYPE) {
            continue;
        }
        count += 1;
        bytes = bytes.saturating_add(body.len());
        if count > FILES_MAX || bytes > BYTES_MAX {
            return Err(format!(
                "{FOLDER} holds over {FILES_MAX} files or {BYTES_MAX} bytes"
            ));
        }
        at.push((inner, body.as_slice()));
    }
    if let Some((one, two)) = folded_twice(seen.iter().copied()) {
        return Err(format!(
            "{} and {}: two paths equal once case folded",
            shown(one, false),
            shown(two, false)
        ));
    }
    Ok(held)
}

/// One root read and checked: its layout, its index and its digest, its
/// manifest under the annex, and its skill files.
fn root(
    name: &str,
    files: Vec<(&str, &[u8])>,
    annex: &str,
    release: &str,
) -> Result<Root, Vec<String>> {
    let at = shown(&format!("{FOLDER}{name}"), is_name(name));
    let said = |e: &str| format!("{at}: {e}");
    if !is_name(name) {
        return Err(vec![said("the root's name is no plugin name")]);
    }
    let mut why = Vec::new();
    for (path, _) in &files {
        let kept = *path == MANIFEST
            || *path == INDEX
            || path.starts_with(DIST)
            || path.starts_with(SKILLS);
        if !kept {
            why.push(said(&format!(
                "holds {}, and a root holds only {MANIFEST}, {INDEX}, {DIST} and {SKILLS}",
                shown(path, false)
            )));
        }
    }
    let file = |want: &str| files.iter().find(|(p, _)| *p == want).map(|(_, b)| *b);
    let package_sha256 = match file(INDEX) {
        None => {
            why.push(said(&format!("holds no {INDEX}")));
            None
        }
        Some(index) => match index_matches(index, &files) {
            Ok(()) => Some(sha256_hex(index)),
            Err(e) => {
                why.push(said(&e));
                None
            }
        },
    };
    let read = match file(MANIFEST) {
        None => {
            why.push(said(&format!("holds no {MANIFEST}")));
            None
        }
        Some(bytes) => match manifest::read_embedded(bytes, name, annex, release) {
            Ok(read) => Some(read),
            Err(e) => {
                why.extend(e.iter().map(|e| said(e)));
                None
            }
        },
    };
    if let Some((m, _)) = &read {
        let skill_files = files.iter().any(|(p, _)| p.starts_with(SKILLS));
        if skill_files != !m.skills.is_empty() {
            why.push(said(&format!(
                "holds {SKILLS} exactly when its manifest names skill files"
            )));
        }
        for s in m.skills.iter().filter(|s| file(s).is_none()) {
            why.push(said(&format!(
                "names the skill {}, which the root lacks",
                shown(s, false)
            )));
        }
    }
    let (Some(package_sha256), Some((manifest, embedded))) = (package_sha256, read) else {
        return Err(why);
    };
    let (Some(repo_id), Some(commit)) = (embedded.repo_id, embedded.commit) else {
        why.push(said("the manifest names no repo_id or no commit"));
        return Err(why);
    };
    if !why.is_empty() {
        return Err(why);
    }
    Ok(Root {
        name: name.to_string(),
        manifest,
        repo_id,
        commit,
        package_sha256,
        files: files
            .into_iter()
            .map(|(p, b)| (p.to_string(), b.to_vec()))
            .collect(),
    })
}

/// The index against the root's files (std4 §3a): one `sha256sum` line
/// per file but itself, `<64 lowercase hex>  <path>`, sorted by path as
/// bytes with each path once, ending with a newline; every file it names
/// is in the root with that digest, and every file of the root but the
/// index is named.
fn index_matches(index: &[u8], files: &[(&str, &[u8])]) -> Result<(), String> {
    let text = std::str::from_utf8(index).map_err(|_| format!("{INDEX} is not UTF-8"))?;
    let Some(body) = text.strip_suffix('\n') else {
        return Err(format!("{INDEX} does not end with a newline"));
    };
    let mut named: Vec<&str> = Vec::new();
    for line in body.split('\n') {
        let malformed = || {
            format!(
                "{INDEX} holds a line that is not sha256sum's: {}",
                quoted(line, Keep::Near(fault_at(line)))
            )
        };
        let (sum, path) = line.split_at_checked(64).ok_or_else(malformed)?;
        let path = path.strip_prefix("  ").ok_or_else(malformed)?;
        if !super::is_hex(sum, 64) || !is_plain(path) || path == INDEX {
            return Err(malformed());
        }
        if named
            .last()
            .is_some_and(|last| last.as_bytes() >= path.as_bytes())
        {
            return Err(format!(
                "{INDEX} is not sorted by path as bytes, or names {} twice",
                shown(path, false)
            ));
        }
        let Some((_, bytes)) = files.iter().find(|(p, _)| *p == path) else {
            return Err(format!(
                "{INDEX} names {}, which the root lacks",
                shown(path, false)
            ));
        };
        if sha256_hex(bytes) != sum {
            return Err(format!(
                "{} is not the digest {INDEX} names",
                shown(path, false)
            ));
        }
        named.push(path);
    }
    match files
        .iter()
        .find(|(p, _)| *p != INDEX && !named.contains(p))
    {
        Some((p, _)) => Err(format!("{} is not in {INDEX}", shown(p, false))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
