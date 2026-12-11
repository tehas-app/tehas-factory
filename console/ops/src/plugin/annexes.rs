//! The annex folders industry pushes (2.2, "The embedded standing";
//! tehas-app/tehas-factory#4479): `<instance>/annexes/<annex>/`, beside
//! `vouched.json`, holding the annex release's `key.pub` and each embedded
//! plugin root `plugin/<name>/` as the signed package holds it. Industry
//! pushes them with the push it writes the instance's other files with,
//! as the factory's user and group, folders mode 700 and files mode 600.
//!
//! The tree is read as untrusted input and fails closed. No link is ever
//! followed: every entry is opened relative to its folder's open handle,
//! never by a path looked up again, and with no link followed, so what is
//! judged is what is read. Owner, group, mode, type and link count are
//! judged on that handle: an entry another account or another group owns
//! or that group or others can write, a link, a hard linked file, and
//! anything that is no regular file or folder (a device, fifo or socket,
//! never opened for reading) refuse the annex. So do an entry whose name
//! is not UTF-8 or holds a control or hidden character, never copied
//! into the reason, a missing key, an entry the layout does not name, a
//! plugin root the vouched entry has no record of, and over 1024 files or
//! 64 MiB under one annex's `plugin/`. What is read goes whole to the
//! package reader of core, under the vouched tag's release, and each
//! record then to the blessing source's standing: the index against the
//! files, the manifest's claim against the tag, and the key, repository,
//! commit and package digest against the vouch are judged there.
//!
//! Every refusal is a line of the update with its reason, and leaves the
//! plugin, or the whole annex, standing none; it refuses no other plugin,
//! so the update's exit does not change. A folder no vouched entry names
//! is said and never read. A folder caught half pushed fails its digests
//! and stands none until an update finds it whole.

use rustix::fs::{fstat, open, openat, Dir, FileType, Mode, OFlags, Stat};
use rustix::io::Errno;
use std::collections::BTreeSet;
use std::fs::File;
use std::io::Read;
use std::os::fd::OwnedFd;
use std::path::Path;
use tehas_core::plugin::vetted::embedded::Package;
use tehas_core::plugin::vetted::{Blessing, VouchedAnnex};
use tehas_core::sum::sha256_hex;
use tehas_core::text::hidden;

/// The folder of the instance industry pushes the annexes into.
const FOLDER: &str = "annexes";
/// An annex folder's release public key.
const KEY: &str = "key.pub";
/// An annex folder's folder of plugin roots.
const PLUGINS: &str = "plugin";
/// A root's manifest and its index, the two files a root holds.
const MANIFEST: &str = "tehas-plugin.json";
const INDEX: &str = "tehas-package.sha256";
/// The two folders a root holds beside them.
const DIST: &str = "dist";
const SKILLS: &str = "skills";
/// The most files under one annex's `plugin/`, and their most bytes: the
/// package reader's caps, held here before a byte is read.
const FILES_MAX: usize = 1024;
const BYTES_MAX: u64 = 64 << 20;
/// The most folders under one annex's `plugin/`, and how deep they go: a
/// tree of empty folders is bounded too.
const FOLDERS_MAX: usize = 1024;
const DEPTH_MAX: usize = 16;
/// The most bytes of `key.pub`: a comment line and a base64 line.
const KEY_MAX: u64 = 4096;

/// What a delivered plugin holds while it stands, as the listing shows it.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Held {
    /// The sha256 of its root's manifest bytes.
    pub manifest_sha256: String,
    /// The sha256 of its root's index, the package digest the vouch names.
    pub package_sha256: String,
}

/// One plugin record of a vouched annex, and its standing: Ok when it
/// stands embedded, Err why not.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Delivery {
    pub annex: String,
    pub tag: String,
    pub name: String,
    /// The commit the vouch names.
    pub commit: String,
    pub standing: Result<Held, String>,
}

/// Every plugin the vouched set names, with its standing, and the lines
/// the update says: each refusal with its reason, and each standing.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Delivered {
    pub plugins: Vec<Delivery>,
    pub lines: Vec<String>,
}

/// The annex folders of `instance` read against `blessing`'s vouched set,
/// as the account `uid` of the group `gid` (with either not known nothing
/// is this account's). Only the folders the set names are read; each other
/// is named and left. The caller reads nothing with the plugin feature off.
pub(super) fn read(
    instance: &Path,
    blessing: &Blessing,
    uid: Option<u32>,
    gid: Option<u32>,
) -> Delivered {
    let who = Account { uid, gid };
    let mut out = Delivered::default();
    let vouched = blessing.vouched_annexes();
    let top = annexes(instance, who);
    let present: BTreeSet<&str> = match &top {
        Ok(Some((_, names))) => names.iter().map(String::as_str).collect(),
        _ => BTreeSet::new(),
    };
    let listed: BTreeSet<&str> = vouched.iter().map(|v| v.annex).collect();
    for name in present.difference(&listed) {
        out.lines.push(format!(
            "plugins: {} has no vouched entry, and is not read",
            under(FOLDER, name)
        ));
    }
    for v in &vouched {
        let read = match &top {
            Err(why) => Err(why.clone()),
            Ok(Some((dir, _))) if present.contains(v.annex) => annex(dir, v, who),
            // An annex package with no plugins may come with no folder.
            _ if v.plugins.is_empty() => continue,
            _ => Err(format!("it has no folder {FOLDER}/{}", named(v.annex))),
        };
        match read {
            Ok((package, files)) => stand(&mut out, blessing, v, &package, &files),
            Err(why) => {
                out.lines.push(format!(
                    "plugins: the annex {} is refused, so none of its plugins stands \
                     embedded: {why}",
                    named(v.annex)
                ));
                for (name, commit) in &v.plugins {
                    out.plugins
                        .push(delivery(v, name, commit, Err(why.clone())));
                }
            }
        }
    }
    out
}

/// Each record of the vouched annex `v` against the package read from its
/// folder, and the files that package was read from, each by its path in
/// the package.
fn stand(
    out: &mut Delivered,
    blessing: &Blessing,
    v: &VouchedAnnex,
    package: &Package,
    files: &[(String, Vec<u8>)],
) {
    for (name, commit) in &v.plugins {
        // The plugin feature is on: the caller reads nothing with it off.
        let standing = blessing.standing(true, package, name).map(|_| {
            // The package was read from these bytes, so a standing root's
            // manifest and index are these.
            let of = |want: &str| {
                let path = format!("{PLUGINS}/{name}/{want}");
                files
                    .iter()
                    .find(|(p, _)| *p == path)
                    .map(|(_, b)| sha256_hex(b))
                    .unwrap_or_default()
            };
            Held {
                manifest_sha256: of(MANIFEST),
                package_sha256: of(INDEX),
            }
        });
        let annex = named(v.annex);
        out.lines.push(match &standing {
            Ok(_) => format!("plugin {name} of the annex {annex}: stands embedded"),
            Err(why) => format!("plugin {name} of the annex {annex}: stands none: {why}"),
        });
        out.plugins.push(delivery(v, name, commit, standing));
    }
}

fn delivery(
    v: &VouchedAnnex,
    name: &str,
    commit: &str,
    standing: Result<Held, String>,
) -> Delivery {
    Delivery {
        annex: v.annex.to_string(),
        tag: v.tag.to_string(),
        name: name.to_string(),
        commit: commit.to_string(),
        standing,
    }
}

/// The account the tree must be owned by: its user and its group, each
/// None when it is not known (and then nothing is this account's).
#[derive(Clone, Copy)]
struct Account {
    uid: Option<u32>,
    gid: Option<u32>,
}

/// The folder of annexes, open and judged, with the names it holds; None
/// when there is none.
type Top = Option<(OwnedFd, Vec<String>)>;

fn annexes(instance: &Path, who: Account) -> Result<Top, String> {
    // The instance folder is where the settings put it; below it nothing
    // is followed.
    let base = open(
        instance,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|e| format!("the instance folder cannot be read: {e}"))?;
    let dir = match folder(&base, FOLDER, FOLDER, who) {
        Ok(d) => d,
        Err(Fault::Absent) => return Ok(None),
        Err(f) => return Err(f.why(FOLDER)),
    };
    let names = entries(&dir, FOLDER)?;
    Ok(Some((dir, names)))
}

/// Why an entry is not read.
enum Fault {
    /// It is not there.
    Absent,
    /// A file over the bytes it may hold.
    Over,
    /// Refused, with the reason.
    Refused(String),
}

impl Fault {
    /// The reason, the entry shown as `shown`.
    fn why(self, shown: &str) -> String {
        match self {
            Fault::Absent => format!("{shown} went away while it was read"),
            Fault::Over => format!("{shown} is over the bytes it may hold"),
            Fault::Refused(why) => why,
        }
    }
}

/// What one entry is, judged on its own handle.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Folder,
    File,
}

/// The entry `name` of the open folder `dir`, shown as `shown`, opened
/// without following a link and without opening it for reading, and
/// judged on that handle.
fn judge(dir: &OwnedFd, name: &str, shown: &str, who: Account) -> Result<(Kind, Stat), Fault> {
    let flags = OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    let fd = match openat(dir, name, flags, Mode::empty()) {
        Ok(fd) => fd,
        Err(Errno::NOENT) => return Err(Fault::Absent),
        Err(e) => return Err(Fault::Refused(format!("{shown} cannot be read: {e}"))),
    };
    let st = fstat(&fd).map_err(|e| Fault::Refused(format!("{shown} cannot be read: {e}")))?;
    let kind = held(&st, shown, who).map_err(Fault::Refused)?;
    Ok((kind, st))
}

/// The rules of the instance files on one handle's stat: a link, anything
/// but a regular file or a folder, another owner, another group, a mode
/// group or others can write, and a file whose link count is not 1 are
/// refused.
fn held(st: &Stat, shown: &str, who: Account) -> Result<Kind, String> {
    let kind = match FileType::from_raw_mode(st.st_mode) {
        FileType::Symlink => {
            return Err(format!(
                "{shown} is a symbolic link, and no link is followed"
            ))
        }
        FileType::Directory => Kind::Folder,
        FileType::RegularFile => Kind::File,
        _ => {
            return Err(format!(
                "{shown} is not a regular file or folder (a device, fifo or socket)"
            ))
        }
    };
    if who.uid != Some(st.st_uid) {
        return Err(format!("{shown} is not owned by this account"));
    }
    if who.gid != Some(st.st_gid) {
        return Err(format!("{shown} is not of this account's group"));
    }
    if st.st_mode & 0o022 != 0 {
        return Err(format!("{shown} is writable by group or others"));
    }
    if kind == Kind::File && !super::one_link(st.st_nlink) {
        return Err(format!("{shown} is hard linked ({} links)", st.st_nlink));
    }
    Ok(kind)
}

/// The entry `name` of `dir` opened with `flags` and no link followed,
/// judged again on the handle that is used, and the same entry as the one
/// judged before: a swap between the two opens is refused.
fn reopen(
    dir: &OwnedFd,
    name: &str,
    shown: &str,
    who: Account,
    judged: &Stat,
    flags: OFlags,
) -> Result<(OwnedFd, Stat), Fault> {
    let cannot = |e: Errno| Fault::Refused(format!("{shown} cannot be read: {e}"));
    let fd = openat(
        dir,
        name,
        flags | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(cannot)?;
    let st = fstat(&fd).map_err(cannot)?;
    held(&st, shown, who).map_err(Fault::Refused)?;
    if (st.st_dev, st.st_ino) != (judged.st_dev, judged.st_ino) {
        return Err(Fault::Refused(format!("{shown} changed while it was read")));
    }
    Ok((fd, st))
}

/// The folder `name` of `dir`, judged, then opened for listing.
fn folder(dir: &OwnedFd, name: &str, shown: &str, who: Account) -> Result<OwnedFd, Fault> {
    let (kind, st) = judge(dir, name, shown, who)?;
    if kind != Kind::Folder {
        return Err(Fault::Refused(format!(
            "{shown} is a file, where a folder belongs"
        )));
    }
    let flags = OFlags::RDONLY | OFlags::DIRECTORY;
    Ok(reopen(dir, name, shown, who, &st, flags)?.0)
}

/// The regular file `name` of `dir`, judged, then opened and read whole
/// when it holds at most `max` bytes; `Fault::Over` when it holds more,
/// known by its size before a byte is read.
fn regular(
    dir: &OwnedFd,
    name: &str,
    shown: &str,
    who: Account,
    max: u64,
) -> Result<Vec<u8>, Fault> {
    let (kind, st) = judge(dir, name, shown, who)?;
    if kind != Kind::File {
        return Err(Fault::Refused(format!(
            "{shown} is a folder, where a file belongs"
        )));
    }
    let flags = OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOCTTY;
    let (fd, st) = reopen(dir, name, shown, who, &st, flags)?;
    if u64::try_from(st.st_size).map_or(true, |n| n > max) {
        return Err(Fault::Over);
    }
    let mut bytes = Vec::new();
    File::from(fd)
        .take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| Fault::Refused(format!("{shown} cannot be read: {e}")))?;
    if bytes.len() as u64 > max {
        return Err(Fault::Over);
    }
    Ok(bytes)
}

/// The names the open folder `dir` holds, `.` and `..` left out, sorted.
/// A name that is not UTF-8, or holds a control character or one
/// [`hidden`] names, refuses the folder.
fn entries(dir: &OwnedFd, shown: &str) -> Result<Vec<String>, String> {
    let cannot = |e: Errno| format!("{shown} cannot be listed: {e}");
    let mut list = Dir::read_from(dir).map_err(cannot)?;
    let mut names = Vec::new();
    while let Some(entry) = list.read() {
        let entry = entry.map_err(cannot)?;
        let raw = entry.file_name().to_bytes();
        if raw == b"." || raw == b".." {
            continue;
        }
        let Ok(name) = std::str::from_utf8(raw) else {
            return Err(format!("{shown} holds a name that is not UTF-8"));
        };
        // Not copied into this reason. Every other reason that names an
        // entry shows it quoted, escaped and cut.
        if name.chars().any(|c| c.is_control() || hidden(c)) {
            return Err(format!("{shown} holds a name that is not printable"));
        }
        if names.len() >= FILES_MAX + FOLDERS_MAX {
            return Err(format!(
                "{shown} holds over {} entries",
                FILES_MAX + FOLDERS_MAX
            ));
        }
        names.push(name.to_string());
    }
    names.sort();
    Ok(names)
}

/// The most characters a name read from the folder prints as between its
/// quotes, its escapes and the mark of a cut counted: the package reader's
/// bound in tehas-core.
const SHOWN_MAX: usize = 48;

/// A name read from the folder as a reason shows it, by the rule the
/// package reader shows the text it copies with: quoted, every character
/// that does not print escaped, the zero width space and joiners
/// [`hidden`] lets through among them, and cut so that at most
/// [`SHOWN_MAX`] characters print, the last of them `…` when it is cut. A
/// name on disk is up to 255 bytes.
fn quoted(text: &str) -> String {
    let (pieces, over) = fit(text.chars(), SHOWN_MAX);
    format!("\"{}{}\"", pieces.concat(), if over { "…" } else { "" })
}

/// A vouched annex's name as a reason shows it, as the package reader
/// shows a checked name: bare while it fits the cut, else quoted and cut.
fn named(annex: &str) -> String {
    if annex.chars().count() <= SHOWN_MAX {
        annex.to_string()
    } else {
        quoted(annex)
    }
}

/// `path` read from the folder, under the fixed `prefix` of the reader's
/// own words, as a reason shows it: quoted whole, the prefix as it is and
/// the path by the rule of [`quoted`], but cut to keep its end, where the
/// entry at fault is, with the `…` at its start. A path is up to 16
/// folders deep.
fn under(prefix: &str, path: &str) -> String {
    let (mut pieces, over) = fit(path.chars().rev(), SHOWN_MAX);
    pieces.reverse();
    format!(
        "\"{prefix}/{}{}\"",
        if over { "…" } else { "" },
        pieces.concat()
    )
}

/// The printed form of each of `chars` while they fit in `room`, and
/// whether any is left out; when one is, they fit in `room - 1`, which
/// leaves a place for the mark.
fn fit(chars: impl Iterator<Item = char>, room: usize) -> (Vec<String>, bool) {
    let mut pieces = Vec::new();
    let mut n = 0;
    for c in chars {
        let p = printed(c);
        n += p.chars().count();
        pieces.push(p);
        if n > room {
            while n >= room {
                n -= pieces.pop().map_or(0, |p| p.chars().count());
            }
            return (pieces, true);
        }
    }
    (pieces, false)
}

/// One character as a reason prints it: escaped when it does not print,
/// else as it is.
fn printed(c: char) -> String {
    if !c.is_ascii() && (hidden(c) || blank(c)) {
        c.escape_unicode().to_string()
    } else {
        c.escape_debug().to_string()
    }
}

/// A character std may take for printable that prints blank: a space
/// other than U+0020, the zero width space and joiners, the Hangul
/// fillers, the Mongolian vowel separator and the braille blank.
fn blank(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '\u{200b}'
                ..='\u{200d}'
                    | '\u{115f}'
                    | '\u{1160}'
                    | '\u{3164}'
                    | '\u{ffa0}'
                    | '\u{180e}'
                    | '\u{2800}'
        )
}

/// One vouched annex's folder read, its package read under the tag's
/// release, and the files it was read from; Err the first reason it is
/// refused.
fn annex(top: &OwnedFd, v: &VouchedAnnex, who: Account) -> Result<(Package, Files), String> {
    let shown = format!("{FOLDER}/{}", named(v.annex));
    let dir = match folder(top, v.annex, &shown, who) {
        Ok(d) => d,
        Err(Fault::Absent) => return Err(format!("it has no folder {shown}")),
        Err(f) => return Err(f.why(&shown)),
    };
    for name in entries(&dir, &shown)? {
        if name != KEY && name != PLUGINS {
            return Err(format!(
                "{shown} holds {}, and an annex folder holds only {KEY} and {PLUGINS}/",
                quoted(&name)
            ));
        }
    }
    let key_shown = format!("{shown}/{KEY}");
    let key = match regular(&dir, KEY, &key_shown, who, KEY_MAX) {
        Ok(k) => k,
        Err(Fault::Absent) => return Err(format!("{shown} holds no {KEY}")),
        Err(Fault::Over) => return Err(format!("{key_shown} is over {KEY_MAX} bytes")),
        Err(f) => return Err(f.why(&key_shown)),
    };
    let key = String::from_utf8(key).map_err(|_| format!("{key_shown} is not UTF-8"))?;
    let mut walk = Walk {
        who,
        shown: format!("{shown}/{PLUGINS}"),
        // Inside the quotes of a path the name needs none of its own.
        inside: format!("{FOLDER}/{}/{PLUGINS}", named(v.annex).trim_matches('"')),
        files: 0,
        folders: 0,
        bytes: 0,
        read: Vec::new(),
    };
    match folder(&dir, PLUGINS, &walk.shown.clone(), who) {
        Ok(plugins) => {
            let records: BTreeSet<&str> = v.plugins.iter().map(|(n, _)| *n).collect();
            walk.plugins(&plugins, &records)?;
        }
        // No plugins delivered: every record stands none, as the package
        // reader then holds no root.
        Err(Fault::Absent) => {}
        Err(f) => return Err(f.why(&walk.shown)),
    }
    let package = Package::read(v.annex, v.tag, &v.release, &key, &walk.read)
        .map_err(|why| why.join("; "))?;
    Ok((package, walk.read))
}

/// The files of an annex's `plugin/`, each by its path in the package.
type Files = Vec<(String, Vec<u8>)>;

/// The walk of one annex's `plugin/`: what it has counted, and the files
/// it has read, each by its path in the package.
struct Walk {
    who: Account,
    /// `annexes/<annex>/plugin`, as the reasons show it.
    shown: String,
    /// The same as the start of a path [`under`] quotes.
    inside: String,
    files: usize,
    folders: usize,
    bytes: u64,
    read: Vec<(String, Vec<u8>)>,
}

impl Walk {
    /// Each plugin root of `plugin/`: a folder, of a name the vouched
    /// entry has a record of.
    fn plugins(&mut self, dir: &OwnedFd, records: &BTreeSet<&str>) -> Result<(), String> {
        for name in entries(dir, &self.shown)? {
            let at = under(&self.inside, &name);
            match judge(dir, &name, &at, self.who) {
                Ok((Kind::Folder, _)) => {}
                Ok((Kind::File, _)) => {
                    return Err(format!(
                        "{at} is a file directly under {PLUGINS}/, where only plugin roots sit"
                    ))
                }
                Err(f) => return Err(f.why(&at)),
            }
            if !records.contains(name.as_str()) {
                return Err(format!("{at} has no record in the vouched entry"));
            }
            let root = folder(dir, &name, &at, self.who).map_err(|f| f.why(&at))?;
            self.root(&root, &name)?;
        }
        Ok(())
    }

    /// One plugin root: only its manifest, its index, `dist/` and
    /// `skills/`, the two folders walked whole.
    fn root(&mut self, dir: &OwnedFd, name: &str) -> Result<(), String> {
        let shown = under(&self.inside, name);
        for entry in entries(dir, &shown)? {
            let path = format!("{name}/{entry}");
            match entry.as_str() {
                MANIFEST | INDEX => self.file(dir, &entry, &path)?,
                DIST | SKILLS => self.folder(dir, &entry, &path, 1)?,
                _ => {
                    return Err(format!(
                        "{shown} holds {}, and a plugin root holds only {MANIFEST}, \
                         {INDEX}, {DIST}/ and {SKILLS}/",
                        quoted(&entry)
                    ))
                }
            }
        }
        Ok(())
    }

    /// A folder of a root, `path` in `plugin/`, and all it holds.
    fn folder(
        &mut self,
        dir: &OwnedFd,
        name: &str,
        path: &str,
        depth: usize,
    ) -> Result<(), String> {
        let shown = under(&self.inside, path);
        self.folders += 1;
        if self.folders > FOLDERS_MAX || depth > DEPTH_MAX {
            return Err(format!(
                "{} holds over {FOLDERS_MAX} folders, or folders over {DEPTH_MAX} deep",
                self.shown
            ));
        }
        let fd = folder(dir, name, &shown, self.who).map_err(|f| f.why(&shown))?;
        for entry in entries(&fd, &shown)? {
            let inner = format!("{path}/{entry}");
            let at = under(&self.inside, &inner);
            match judge(&fd, &entry, &at, self.who) {
                Ok((Kind::Folder, _)) => self.folder(&fd, &entry, &inner, depth + 1)?,
                Ok((Kind::File, _)) => self.file(&fd, &entry, &inner)?,
                Err(f) => return Err(f.why(&at)),
            }
        }
        Ok(())
    }

    /// A file of a root, `path` in `plugin/`, counted against the caps
    /// before it is read.
    fn file(&mut self, dir: &OwnedFd, name: &str, path: &str) -> Result<(), String> {
        let shown = under(&self.inside, path);
        self.files += 1;
        if self.files > FILES_MAX {
            return Err(format!("{} holds over {FILES_MAX} files", self.shown));
        }
        let bytes = match regular(dir, name, &shown, self.who, BYTES_MAX - self.bytes) {
            Ok(b) => b,
            Err(Fault::Over) => return Err(format!("{} holds over 64 MiB", self.shown)),
            Err(f) => return Err(f.why(&shown)),
        };
        self.bytes += bytes.len() as u64;
        self.read.push((format!("{PLUGINS}/{path}"), bytes));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hostile texts and how a refusal prints each between its quotes:
    /// the same table the package reader in tehas-core holds against its
    /// copy of the rule, so the two copies cannot drift unseen.
    fn printed_cases() -> Vec<(String, String)> {
        let n = |s: &str, k: usize| s.repeat(k);
        vec![
            ("dist/a.js".into(), "dist/a.js".into()),
            ("x;actions[y]:ok".into(), "x;actions[y]:ok".into()),
            ("a\u{1b}[2J\u{202e}b".into(), r"a\u{1b}[2J\u{202e}b".into()),
            ("a\"b\\c".into(), r#"a\"b\\c"#.into()),
            (n("a", 48), n("a", 48)),
            (n("a", 49), format!("{}…", n("a", 47))),
            (n("\u{1b}", 10), format!("{}…", n(r"\u{1b}", 7))),
            (n("\u{202e}", 60), format!("{}…", n(r"\u{202e}", 5))),
            (n("\u{10ffff}", 200), format!("{}…", n(r"\u{10ffff}", 4))),
            (n("\u{200b}", 64), format!("{}…", n(r"\u{200b}", 5))),
            (
                "a\u{2800}\u{3164}\u{a0}\u{2003}b".into(),
                r"a\u{2800}\u{3164}\u{a0}\u{2003}b".into(),
            ),
        ]
    }

    #[test]
    fn a_copied_name_prints_as_the_package_reader_prints_it() {
        let got: Vec<String> = printed_cases()
            .into_iter()
            .filter(|(t, want)| quoted(t) != format!("\"{want}\""))
            .map(|(t, want)| format!("{} gives {}, not \"{want}\"", t.escape_debug(), quoted(&t)))
            .collect();
        assert!(got.is_empty(), "{got:#?}");
    }

    /// Paths cut to keep their end, and how each prints between its
    /// quotes: the same table the package reader holds against its copy.
    fn tail_cases() -> Vec<(String, String)> {
        let n = |s: &str, k: usize| s.repeat(k);
        vec![
            ("dist/a.js".into(), "dist/a.js".into()),
            (
                format!("{}/x.js", n("a", 60)),
                format!("…{}/x.js", n("a", 42)),
            ),
            (
                format!("{}x.js", n("\u{202e}", 60)),
                format!("…{}x.js", n(r"\u{202e}", 5)),
            ),
        ]
    }

    #[test]
    fn a_copied_path_keeps_its_end_as_the_package_reader_keeps_it() {
        let got: Vec<String> = tail_cases()
            .into_iter()
            .map(|(t, want)| (under("p", &t), format!("\"p/{want}\"")))
            .filter(|(got, want)| got != want)
            .map(|(got, want)| format!("{got}, not {want}"))
            .collect();
        assert!(got.is_empty(), "{got:#?}");
    }
}
