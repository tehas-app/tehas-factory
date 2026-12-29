//! The keys of the read interface (docs/specs/2026-12-24-read-interface.md,
//! "Keys"): the store `~/tehas/read/keys.json`, and [`check`], the one answer
//! to whether a request's key is good and what it may read.
//!
//! A key is `tehasr_<id>_<secret>`. The store holds the SHA-256 of the secret
//! and never the key, and nothing here prints either: a key's `Debug` leaves
//! the hash out, and an error of the store says that it cannot be read and not
//! what stands in it.
//!
//! What this release does not know closes a key. An entry with a field or a
//! right that is not known here is kept as the bytes it was found in, is
//! refused, and goes only with `remove`. A field at the top of the store that
//! is not known could be a limit on every key, so the store then counts as one
//! that cannot be read, and that opens nothing.

use std::collections::BTreeSet;
use std::fmt;
use std::hint::black_box;
use std::io;

use serde::de::IgnoredAny;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::value::RawValue;
use sha2::{Digest, Sha256};

use crate::grammar::is_hex;
use crate::read_folder::{sum_of, Before, Locked, ReadFile, ReadFolder};
pub use crate::secret::READ_KEY_PREFIX as PREFIX;
use crate::time::{from_iso, iso};

/// The most keys the store has, ended ones among them.
pub const MOST: usize = 64;
/// The most bytes of the store.
const BOUND: u64 = 1 << 20;
/// The form of the store that this release writes and reads.
const VERSION: u32 = 1;
/// The digits of an id.
const ID_LEN: usize = 8;
/// The characters of a secret: 32 bytes in base64url.
const SECRET_LEN: usize = 43;

/// What a key may read. No right includes another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Right {
    Status,
    Events,
    Runs,
    Logs,
}

impl Right {
    pub const ALL: [Right; 4] = [Right::Status, Right::Events, Right::Runs, Right::Logs];

    pub const fn word(self) -> &'static str {
        match self {
            Right::Status => "status",
            Right::Events => "events",
            Right::Runs => "runs",
            Right::Logs => "logs",
        }
    }

    pub fn of(word: &str) -> Option<Right> {
        Right::ALL.into_iter().find(|r| r.word() == word)
    }
}

/// Whether `name` can be a key's: it goes to a terminal, a list and a log.
pub fn is_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"._-".contains(&b))
}

/// Whether `id` has the form of a key's id.
pub fn is_id(id: &str) -> bool {
    is_hex(id, ID_LEN, ID_LEN)
}

/// An entry of the store as it is written. Every field but `ended` must be
/// there, and no other may.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    name: String,
    rights: Vec<String>,
    made: String,
    ends: String,
    sha256: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ended: bool,
}

/// A key that this release knows whole.
#[derive(Clone, PartialEq, Eq)]
pub struct Key {
    pub id: String,
    pub name: String,
    /// In the order of [`Right::ALL`], each once.
    pub rights: Vec<Right>,
    /// Seconds since 1970.
    pub made: i64,
    pub ends: i64,
    /// Written down as ended: it stays so whatever the clock says.
    pub ended: bool,
    hash: [u8; 32],
}

// Never the hash, not even in a test's failure message.
impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Key({} {})", self.id, self.name)
    }
}

impl Key {
    /// Whether it has ended at `now`, by the clock or as it was written down.
    pub fn has_ended(&self, now: i64) -> bool {
        self.ended || now >= self.ends
    }

    fn read(raw: &str) -> Option<Key> {
        let e: Entry = serde_json::from_str(raw).ok()?;
        let mut rights: Vec<Right> = e
            .rights
            .iter()
            .map(|w| Right::of(w))
            .collect::<Option<_>>()?;
        rights.sort_unstable();
        let count = rights.len();
        rights.dedup();
        if !is_id(&e.id) || !is_name(&e.name) || rights.is_empty() || rights.len() != count {
            return None;
        }
        Some(Key {
            hash: hash_of_hex(&e.sha256)?,
            made: from_iso(&e.made)?,
            ends: from_iso(&e.ends)?,
            ended: e.ended,
            id: e.id,
            name: e.name,
            rights,
        })
    }

    fn written(&self) -> io::Result<Box<RawValue>> {
        let entry = Entry {
            id: self.id.clone(),
            name: self.name.clone(),
            rights: self.rights.iter().map(|r| r.word().to_string()).collect(),
            made: iso(self.made),
            ends: iso(self.ends),
            sha256: hex(&self.hash),
            ended: self.ended,
        };
        Ok(serde_json::value::to_raw_value(&entry)?)
    }
}

/// An entry of the store: what it says as it was found, and the key when this
/// release knows it whole.
pub struct Item {
    raw: Box<RawValue>,
    key: Option<Key>,
    label: Label,
}

impl fmt::Debug for Item {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Item({:?}, known: {})", self.label, self.key.is_some())
    }
}

/// What can be said of an entry, known or not: its id and its name, where
/// they have their form. Nothing else of an unknown entry is shown.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Label {
    #[serde(
        default,
        deserialize_with = "id_if",
        skip_serializing_if = "Option::is_none"
    )]
    pub id: Option<String>,
    #[serde(
        default,
        deserialize_with = "name_if",
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Option<String>,
}

/// A text, or anything else, which is passed over.
#[derive(Deserialize)]
#[serde(untagged)]
enum Lenient {
    Text(String),
    Other(IgnoredAny),
}

fn text_if<'de, D: Deserializer<'de>>(
    d: D,
    fits: fn(&str) -> bool,
) -> Result<Option<String>, D::Error> {
    Ok(match Lenient::deserialize(d)? {
        Lenient::Text(t) if fits(&t) => Some(t),
        Lenient::Text(_) | Lenient::Other(IgnoredAny) => None,
    })
}

fn id_if<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    text_if(d, is_id)
}

fn name_if<'de, D: Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    text_if(d, is_name)
}

impl Item {
    fn found(raw: Box<RawValue>) -> Item {
        let key = Some(raw.get())
            .filter(|raw| is_object(raw.as_bytes()))
            .and_then(Key::read);
        let label = serde_json::from_str(raw.get()).unwrap_or_default();
        Item { raw, key, label }
    }

    fn of(key: Key) -> io::Result<Item> {
        Ok(Item::found(key.written()?))
    }

    /// The key, or None for an entry this release does not know whole.
    pub fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    pub fn label(&self) -> &Label {
        &self.label
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    closed: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    removed: BTreeSet<String>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    owed: BTreeSet<String>,
    keys: Vec<Box<RawValue>>,
}

/// Whether a JSON text is an object. A list would be read by its order, and
/// its id would not be found where every other entry has it.
fn is_object(text: &[u8]) -> bool {
    text.trim_ascii_start().starts_with(b"{")
}

/// The keys, as the store has them.
#[derive(Debug, Default)]
pub struct Store {
    /// In the order they were made.
    pub items: Vec<Item>,
    /// No key is good, whatever it says of itself: the host found that its log
    /// of the keys cannot vouch for this list. It stands in the store, because
    /// [`check`] runs where that log is not. A release that does not know the
    /// field cannot read the store, which opens nothing either.
    pub closed: bool,
    /// The id of each key that the log called taken out. A log that lacks one
    /// has lost a line, also when it was cut between two, and a log that is
    /// begun anew learns from here which ids are used up.
    pub removed: BTreeSet<String>,
    /// The id of each key taken out whose line could not be written yet.
    pub owed: BTreeSet<String>,
    /// The list that this one was read from or last written as: [`save`] puts
    /// it in the place of no other.
    pub before: Before,
}

/// The store is there and cannot be read: not a plain file, too long, or not
/// the list this release knows. It says no more, as an error's own words may
/// hold a part of the file.
#[derive(Debug, PartialEq, Eq)]
pub struct Unreadable;

/// The store; None when there is none.
pub fn load(folder: &ReadFolder) -> Result<Option<Store>, Unreadable> {
    let Some(bytes) = folder.read(ReadFile::Keys, BOUND).map_err(|_| Unreadable)? else {
        return Ok(None);
    };
    if !is_object(&bytes) {
        return Err(Unreadable);
    }
    let file: File = serde_json::from_slice(&bytes).map_err(|_| Unreadable)?;
    let mut ids = file.removed.iter().chain(&file.owed);
    if file.version != VERSION || !ids.all(|id| is_id(id)) {
        return Err(Unreadable);
    }
    Ok(Some(Store {
        items: file.keys.into_iter().map(Item::found).collect(),
        closed: file.closed,
        removed: file.removed,
        owed: file.owed,
        before: Before::Bytes(sum_of(&bytes)),
    }))
}

/// Write the store whole, over the list that it was read from alone. An entry
/// that is not known goes back as it was.
pub fn save(locked: &Locked, store: &mut Store) -> io::Result<()> {
    let file = File {
        version: VERSION,
        closed: store.closed,
        removed: store.removed.clone(),
        owed: store.owed.clone(),
        keys: store.items.iter().map(|i| i.raw.clone()).collect(),
    };
    let mut text = serde_json::to_string_pretty(&file)?;
    text.push('\n');
    if text.len() as u64 > BOUND {
        return Err(io::Error::new(
            io::ErrorKind::FileTooLarge,
            "the list of keys is too long",
        ));
    }
    locked.replace_keys(text.as_bytes(), &store.before)?;
    store.before = Before::Bytes(sum_of(text.as_bytes()));
    Ok(())
}

/// Write down as ended every key of `items` whose end has passed at `now`.
/// Whether any was. The caller has asked whether the clock can be trusted.
pub fn note_ended(items: &mut [Item], now: i64) -> io::Result<bool> {
    let mut noted = false;
    for item in items {
        if let Some(key) = item.key.as_ref().filter(|k| !k.ended && k.has_ended(now)) {
            *item = Item::of(Key {
                ended: true,
                ..key.clone()
            })?;
            noted = true;
        }
    }
    Ok(noted)
}

/// A new key: its entry for the store, and the text that is shown once.
/// `id` and `secret` are random bytes.
pub fn make(
    id: [u8; 4],
    secret: [u8; 32],
    name: &str,
    rights: &[Right],
    (made, ends): (i64, i64),
) -> io::Result<(Item, String)> {
    let id = hex(&id);
    let secret = crate::file::base64url(&secret);
    let key = format!("{PREFIX}{id}_{secret}");
    let item = Item::of(Key {
        hash: Sha256::digest(secret.as_bytes()).into(),
        id,
        name: name.to_string(),
        rights: rights.to_vec(),
        made,
        ends,
        ended: false,
    })?;
    // What was written is what this release reads: a key that it would refuse
    // is never given out.
    match item.key() {
        Some(_) => Ok((item, key)),
        None => Err(io::Error::other("the new key does not read back")),
    }
}

/// Why a request is refused for its key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The store cannot be read or is closed. Nothing is open, whatever was
    /// sent.
    NoSource,
    /// No key, none of its form, a wrong one, a removed one, or one with a
    /// field or a right that this release does not know: all alike.
    NoKey,
    /// The key `id` is right and has passed its end. The id is the store's, so
    /// a log needs nothing of what the client sent.
    Ended { id: String, ends: i64 },
    /// The key is good and has not this right.
    NoRight(Right),
}

impl Refusal {
    /// Its kind, the last word of the `type` of the answer.
    pub const fn kind(&self) -> &'static str {
        match self {
            Refusal::NoSource => "no-source",
            Refusal::NoKey => "no-key",
            Refusal::Ended { .. } => "key-ended",
            Refusal::NoRight(_) => "no-right",
        }
    }
}

/// Who asks, with a good key. Made by [`check`] alone, so its rights are those
/// that the store gave the key.
///
/// It lives no longer than the header it was made from, so it cannot be kept
/// for the next request, when the key may be removed:
///
/// ```compile_fail
/// use tehas_core::{read_folder::ReadFolder, read_keys::check};
/// fn next(folder: &ReadFolder, headers: [String; 2]) {
///     let mut kept = None;
///     for header in headers {
///         kept = kept.or(check(folder, Some(&header), 0).ok());
///     }
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Reader<'r> {
    id: &'r str,
    name: String,
    rights: Vec<Right>,
}

/// That a good key opens what needs one right. [`Reader::may`] alone makes it,
/// so a function that gives a route's data and takes a `Grant` cannot be
/// reached by a route that forgot to ask:
///
/// ```compile_fail
/// use tehas_core::read_keys::{Grant, Reader, Right};
/// fn forged<'a>(reader: &'a Reader<'a>) -> Grant<'a> {
///     Grant { reader, right: Right::Logs }
/// }
/// ```
#[derive(Debug, PartialEq, Eq)]
pub struct Grant<'r> {
    reader: &'r Reader<'r>,
    right: Right,
}

impl<'r> Grant<'r> {
    pub fn reader(&self) -> &'r Reader<'r> {
        self.reader
    }

    pub fn right(&self) -> Right {
        self.right
    }
}

impl Reader<'_> {
    /// The key's id, for the log and the counts. It is no secret.
    pub fn id(&self) -> &str {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The leave to read what needs `right`, when the key has it.
    pub fn may(&self, right: Right) -> Result<Grant<'_>, Refusal> {
        if self.rights.contains(&right) {
            Ok(Grant {
                reader: self,
                right,
            })
        } else {
            Err(Refusal::NoRight(right))
        }
    }
}

/// The reader whose key the `Authorization` header holds, at `now`. The store
/// is read anew each time, so a key that was removed is refused at once.
///
/// The key and its right are asked in two steps, because a server answers two
/// other questions between them: [`Reader::may`] is the second, and only a
/// [`Reader`] has it.
pub fn check<'r>(
    folder: &ReadFolder,
    authorization: Option<&'r str>,
    now: i64,
) -> Result<Reader<'r>, Refusal> {
    let store = load(folder)
        .map_err(|Unreadable| Refusal::NoSource)?
        .unwrap_or_default();
    if store.closed {
        return Err(Refusal::NoSource);
    }
    let (id, secret) = authorization.and_then(parts).ok_or(Refusal::NoKey)?;
    let hash: [u8; 32] = Sha256::digest(secret.as_bytes()).into();
    // Every entry is compared whole, its id and its hash, so the time taken
    // does not say which ids exist or how much of a hash matched.
    let mut found: Option<&Key> = None;
    let mut count = 0usize;
    for key in store.items.iter().filter_map(Item::key) {
        let fits = same(&key.hash, &hash) & same(key.id.as_bytes(), id.as_bytes());
        if fits {
            found = Some(key);
            count += 1;
        }
    }
    // Two entries of one key say two things of it, so neither is believed.
    let key = found.filter(|_| count == 1).ok_or(Refusal::NoKey)?;
    if key.has_ended(now) {
        return Err(Refusal::Ended {
            id: key.id.clone(),
            ends: key.ends,
        });
    }
    Ok(Reader {
        id,
        name: key.name.clone(),
        rights: key.rights.clone(),
    })
}

/// The id and the secret of an `Authorization: Bearer <key>` header.
fn parts(header: &str) -> Option<(&str, &str)> {
    let (scheme, key) = header.split_at_checked(7)?;
    if !scheme.eq_ignore_ascii_case("bearer ") {
        return None;
    }
    let (id, secret) = key.strip_prefix(PREFIX)?.split_at_checked(ID_LEN)?;
    let secret = secret.strip_prefix('_')?;
    let formed = secret.len() == SECRET_LEN
        && secret
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    (is_id(id) && formed).then_some((id, secret))
}

/// Whether two texts are the same, in a time that depends on their lengths
/// alone.
fn same(a: &[u8], b: &[u8]) -> bool {
    let differ = a.iter().zip(b).fold(0u8, |d, (x, y)| d | black_box(x ^ y));
    black_box(differ) == 0 && a.len() == b.len()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hash_of_hex(text: &str) -> Option<[u8; 32]> {
    if !is_hex(text, 64, 64) {
        return None;
    }
    let mut out = [0u8; 32];
    for (byte, pair) in out.iter_mut().zip(text.as_bytes().chunks(2)) {
        *byte = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::Home;
    use crate::testdir::TestDir;
    use std::time::Duration;

    const T: i64 = 1_800_000_000;
    const DAY: i64 = 86_400;

    fn folder(d: &TestDir) -> ReadFolder {
        ReadFolder::of(&Home::new(d.path()))
    }

    /// A key whose random bytes are all `n`, with its header.
    fn key(n: u8, rights: &[Right]) -> (Item, String) {
        let (item, key) = make([n; 4], [n; 32], "reader", rights, (T, T + 90 * DAY)).unwrap();
        (item, format!("Bearer {key}"))
    }

    fn store(f: &ReadFolder, items: impl Into<Vec<Item>>) {
        let mut store = Store {
            items: items.into(),
            before: Before::Any,
            ..Store::default()
        };
        save(&f.lock(Duration::ZERO).unwrap(), &mut store).unwrap();
    }

    fn write(f: &ReadFolder, text: &str) {
        let locked = f.lock(Duration::ZERO).unwrap();
        locked.replace_keys(text.as_bytes(), &Before::Any).unwrap();
    }

    fn text(f: &ReadFolder) -> String {
        String::from_utf8(f.read(ReadFile::Keys, BOUND).unwrap().unwrap()).unwrap()
    }

    #[test]
    fn a_key_opens_each_right_it_has_and_no_other() {
        let d = TestDir::new("keys-rights");
        let f = folder(&d);
        for set in 1u8..16 {
            let has = |r: &Right| set & (1 << *r as u8) != 0;
            let rights: Vec<Right> = Right::ALL.into_iter().filter(has).collect();
            let (item, header) = key(set, &rights);
            store(&f, [item]);
            let reader = check(&f, Some(&header), T).unwrap();
            for right in Right::ALL {
                let want = if rights.contains(&right) {
                    Ok(right)
                } else {
                    Err(Refusal::NoRight(right))
                };
                let may = reader.may(right).map(|grant| grant.right());
                assert_eq!(may, want, "{rights:?}");
            }
        }
    }

    #[test]
    fn a_removed_and_an_ended_key_are_refused_at_the_next_check() {
        let d = TestDir::new("keys-next");
        let f = folder(&d);
        let (one, header) = key(1, &[Right::Status]);
        let (two, other) = key(2, &[Right::Status]);
        store(&f, [one, two]);
        assert!(check(&f, Some(&header), T).is_ok());
        let ends = T + 90 * DAY;
        assert!(check(&f, Some(&header), ends - 1).is_ok());
        // The refusal names the key, for the log.
        let ended = Refusal::Ended {
            id: "01010101".into(),
            ends,
        };
        assert_eq!(check(&f, Some(&header), ends), Err(ended));
        let mut items = load(&f).unwrap().unwrap().items;
        items.remove(0);
        store(&f, items);
        assert_eq!(check(&f, Some(&header), T), Err(Refusal::NoKey));
        assert_eq!(check(&f, Some(&other), T).unwrap().id(), "02020202");
    }

    /// The secret of an ended key must be right before its end is told.
    #[test]
    fn a_missing_a_wrong_and_a_removed_key_are_refused_alike() {
        let d = TestDir::new("keys-alike");
        let f = folder(&d);
        let (item, header) = key(1, &Right::ALL);
        let (_, gone) = key(2, &Right::ALL);
        store(&f, [item]);
        let secret = header.rsplit_once("01_").unwrap().1;
        let other = gone.rsplit_once("02_").unwrap().1;
        let wrong = [
            // The id of a key that is there, with another's secret.
            format!("Bearer {PREFIX}01010101_{other}"),
            // The secret of a key that is there, under another id.
            format!("Bearer {PREFIX}02020202_{secret}"),
            gone.clone(),
            header.replace("Bearer", "Basic"),
            header.replace("Bearer ", "Bearer  "),
            format!("{header} "),
            format!("{header}A"),
            header[..header.len() - 1].to_string(),
            header.to_uppercase(),
            header.replace(PREFIX, ""),
            format!("Bearer {secret}"),
            "Bearer ".into(),
            "Bearer é".into(),
            String::new(),
        ];
        for now in [T, T + 1000 * DAY] {
            assert_eq!(check(&f, None, now), Err(Refusal::NoKey));
            for header in &wrong {
                assert_eq!(check(&f, Some(header), now), Err(Refusal::NoKey));
            }
        }
        assert!(check(&f, Some(&header.replace("Bearer", "bEARER")), T).is_ok());
    }

    /// An entry this release does not know whole is refused, is kept as it
    /// was found when the list is written again, and says its id and name.
    #[test]
    fn a_key_with_an_unknown_field_or_right_is_refused_and_kept() {
        let d = TestDir::new("keys-unknown");
        let f = folder(&d);
        let (item, header) = key(1, &[Right::Status]);
        let good = item.raw.get().to_string();
        let bent = |from: &str, to: &str| {
            assert!(good.contains(from), "{from}");
            good.replacen(from, to, 1)
        };
        // The same values in their order and without their names.
        let v: serde_json::Value = serde_json::from_str(&good).unwrap();
        let of = |name: &str| v[name].clone();
        let as_list = serde_json::json!([
            of("id"),
            of("name"),
            of("rights"),
            of("made"),
            of("ends"),
            of("sha256"),
            false
        ]);
        let as_list = as_list.to_string();
        for bad in [
            bent("{", r#"{"from":"192.0.2.7", "limit" : 1.50,"#),
            bent(r#"["status"]"#, r#"["status","tickets"]"#),
            bent(r#"["status"]"#, "[]"),
            bent(r#"["status"]"#, r#"["status","status"]"#),
            bent(r#""reader""#, "\"a\\u001bb\""),
            bent("Z\"", "\""),
            bent("}", r#","ended":null}"#),
            bent("}", r#","id":"01010101"}"#),
            bent(r#""sha256":""#, r#""sha256":"0"#),
            as_list,
        ] {
            write(&f, &format!(r#"{{"version":1,"keys":[{bad}]}}"#));
            assert_eq!(check(&f, Some(&header), T), Err(Refusal::NoKey), "{bad}");
            let mut items = load(&f).unwrap().unwrap().items;
            assert!(items[0].key().is_none());
            note_ended(&mut items, T + 1000 * DAY).unwrap();
            items.push(key(2, &Right::ALL).0);
            store(&f, items);
            assert!(text(&f).contains(&bad), "kept as it was found");
        }
        write(
            &f,
            &format!(r#"{{"version":1,"keys":[{}]}}"#, bent("{", r#"{"x":1,"#)),
        );
        let label = load(&f).unwrap().unwrap().items[0].label().clone();
        assert_eq!(label.id.as_deref(), Some("01010101"));
        assert_eq!(label.name.as_deref(), Some("reader"));
    }

    /// A key that this release would refuse is not given out by it.
    #[test]
    fn a_new_key_that_does_not_read_back_is_not_given_out() {
        for (name, rights) in [
            ("Not A Name", &[Right::Status][..]),
            ("reader", &[]),
            ("reader", &[Right::Status, Right::Status]),
        ] {
            assert!(make([1; 4], [1; 32], name, rights, (T, T + DAY)).is_err());
        }
    }

    /// A store that others could have written opens nothing, as the commands
    /// refuse it.
    #[test]
    fn a_store_that_is_open_to_others_or_behind_a_link_opens_nothing() {
        use std::fs::{rename, set_permissions, Permissions};
        use std::os::unix::fs::{symlink, PermissionsExt};
        let d = TestDir::new("keys-open");
        let f = folder(&d);
        let (item, header) = key(1, &Right::ALL);
        store(&f, [item]);
        let ask = || check(&f, Some(&header), T).map(|r| r.id().to_string());
        let keys = f.path(ReadFile::Keys);
        for (path, wide, narrow) in [(keys.as_path(), 0o666, 0o600), (f.dir(), 0o777, 0o700)] {
            set_permissions(path, Permissions::from_mode(wide)).unwrap();
            assert_eq!(ask(), Err(Refusal::NoSource), "{}", path.display());
            set_permissions(path, Permissions::from_mode(narrow)).unwrap();
            assert!(ask().is_ok());
        }
        rename(f.dir(), d.join("away")).unwrap();
        symlink(d.join("away"), f.dir()).unwrap();
        assert_eq!(ask(), Err(Refusal::NoSource));
    }

    #[test]
    fn two_entries_of_one_key_are_neither_believed() {
        let d = TestDir::new("keys-twice");
        let f = folder(&d);
        let (small, header) = key(1, &[Right::Status]);
        let (large, _) = key(1, &Right::ALL);
        store(&f, [small, large]);
        assert_eq!(check(&f, Some(&header), T), Err(Refusal::NoKey));
    }

    #[test]
    fn a_key_written_down_as_ended_stays_so_when_the_clock_goes_back() {
        let d = TestDir::new("keys-back");
        let f = folder(&d);
        let (item, header) = key(1, &Right::ALL);
        let ends = T + 90 * DAY;
        let mut items = vec![item];
        assert!(!note_ended(&mut items, ends - 1).unwrap());
        assert!(note_ended(&mut items, ends).unwrap());
        assert!(!note_ended(&mut items, ends).unwrap(), "once");
        store(&f, items);
        assert_eq!(check(&f, Some(&header), T).unwrap_err().kind(), "key-ended");
    }

    /// Whatever is wrong with the store, no key is good and none is told why.
    #[test]
    fn a_store_that_cannot_be_read_opens_nothing() {
        let d = TestDir::new("keys-broken");
        let f = folder(&d);
        let (item, header) = key(1, &Right::ALL);
        let entry = item.raw.get().to_string();
        assert_eq!(check(&f, Some(&header), T), Err(Refusal::NoKey), "no store");
        store(&f, [item]);
        let whole = text(&f);
        for broken in [
            String::new(),
            "null".into(),
            "[]".into(),
            whole[..whole.len() - 4].to_string(),
            format!("{whole}{whole}"),
            whole.replace("\"version\": 1", "\"version\": 2"),
            format!(r#"{{"keys":[{entry}]}}"#),
            format!(r#"{{"version":1,"only":"192.0.2.7","keys":[{entry}]}}"#),
            format!(r#"{{"version":1,"keys":[],"keys":[{entry}]}}"#),
            format!("{}{whole}", " ".repeat(BOUND as usize)),
        ] {
            write(&f, &broken);
            assert_eq!(check(&f, Some(&header), T), Err(Refusal::NoSource));
            assert_eq!(check(&f, None, T), Err(Refusal::NoSource));
        }
        std::fs::remove_file(f.path(ReadFile::Keys)).unwrap();
        std::fs::create_dir(f.path(ReadFile::Keys)).unwrap();
        assert_eq!(check(&f, Some(&header), T), Err(Refusal::NoSource));
    }

    /// What the host found out reaches the server in the one file that it reads.
    #[test]
    fn a_closed_store_opens_nothing_until_it_is_open_again() {
        let d = TestDir::new("keys-closed");
        let f = folder(&d);
        let (item, header) = key(1, &Right::ALL);
        store(&f, [item]);
        assert!(!text(&f).contains("closed"));
        for closed in [true, false] {
            let mut kept = load(&f).unwrap().unwrap();
            kept.closed = closed;
            save(&f.lock(Duration::ZERO).unwrap(), &mut kept).unwrap();
            assert_eq!(load(&f).unwrap().unwrap().closed, closed);
            let refused = check(&f, Some(&header), T).err();
            assert_eq!(refused, closed.then_some(Refusal::NoSource));
        }
    }

    /// The store has the hash of the secret and nothing of the key, and no
    /// text for a person has either.
    #[test]
    fn neither_a_key_nor_a_hash_is_shown() {
        let d = TestDir::new("keys-shown");
        let f = folder(&d);
        let (item, header) = key(1, &Right::ALL);
        let hash = hex(&item.key().unwrap().hash);
        let secret = &header[header.len() - SECRET_LEN..];
        store(&f, [item]);
        let kept = text(&f);
        assert!(kept.contains(&hash) && !kept.contains(secret));
        let items = load(&f).unwrap();
        let reader = check(&f, Some(&header), T);
        let shown = format!(
            "{items:?} {:?} {reader:?}",
            items.as_ref().unwrap().items[0].key()
        );
        assert!(!shown.contains(&hash) && !shown.contains(secret), "{shown}");
        write(&f, &kept.replace(&hash, &format!("{hash}{hash}")));
        let shown = format!("{:?}", load(&f));
        assert!(!shown.contains(&hash), "{shown}");
    }

    #[test]
    fn the_same_is_the_same_length_and_bytes() {
        assert!(same(b"ab", b"ab") && same(b"", b""));
        for (a, b) in [("ab", "aB"), ("ab", "a"), ("a", "ab"), ("", "a")] {
            assert!(!same(a.as_bytes(), b.as_bytes()));
        }
    }

    /// The harm: a command that had read the list, and was stopped, wrote it
    /// back with its old keys after every key was taken away. At each moment of
    /// its write: before its new file is there, once it is, and between its last
    /// look at the list and the rename.
    #[test]
    fn no_command_brings_a_list_back_that_was_taken_away() {
        use std::cell::Cell;
        for moment in 0..=2 {
            for has_old in [true, false] {
                let d = TestDir::new("keys-back");
                let f = ReadFolder::of(&Home::new(d.path()));
                let locked = f.lock(Duration::ZERO).unwrap();
                let one = |n: u8| make([n; 4], [n; 32], "north", &[Right::Logs], (0, 99)).unwrap();
                if has_old {
                    let mut store = Store::default();
                    store.items.push(one(1).0);
                    save(&locked, &mut store).unwrap();
                }
                let mut store = load(&f).unwrap().unwrap_or_default();
                store.items.push(one(2).0);
                if moment == 0 {
                    f.remove_keys().unwrap();
                } else {
                    let (remover, looks) = (f.clone(), Cell::new(0));
                    crate::file::in_progress::watch(move |_| {
                        looks.set(looks.get() + 1);
                        if looks.get() == moment {
                            remover.remove_keys().unwrap();
                        }
                    });
                }
                let saved = save(&locked, &mut store);
                crate::file::in_progress::watch(|_| {});
                let opens = |n: u8| {
                    let header = format!("Bearer {}", one(n).1);
                    check(&f, Some(&header), 1).is_ok()
                };
                assert!(!opens(1), "moment {moment}: the old key opens");
                // One that found no list is taken as one that came after the
                // removal: its own new key is good, and no other is in it.
                let is_first = moment == 0 && !has_old;
                assert_eq!(saved.is_ok(), is_first, "moment {moment}, {has_old}");
                assert_eq!(opens(2), is_first, "moment {moment}, {has_old}");
            }
        }
    }

    /// The harm: the rename of a stopped command comes between the first removal
    /// of the list and the sweep.
    #[test]
    fn a_list_that_comes_while_all_are_taken_away_goes_too() {
        let d = TestDir::new("keys-between");
        let f = ReadFolder::of(&Home::new(d.path()));
        let (item, header) = key(1, &Right::ALL);
        store(&f, [item]);
        let new = f.dir().join("keys.json.5.new");
        std::fs::copy(f.path(ReadFile::Keys), &new).unwrap();
        crate::file::in_progress::watch(move |list| drop(std::fs::rename(&new, list)));
        f.remove_keys().unwrap();
        assert_eq!(check(&f, Some(&header), T).err(), Some(Refusal::NoKey));
        assert!(!f.path(ReadFile::Keys).exists());
    }

    /// The harm: the list that came back in between was read by one more command,
    /// which makes its new file after the sweep and renames it at the end.
    #[test]
    fn a_removal_goes_on_until_a_whole_round_finds_nothing() {
        use std::cell::Cell;
        use std::rc::Rc;
        let d = TestDir::new("keys-rounds");
        let f = ReadFolder::of(&Home::new(d.path()));
        let (item, header) = key(1, &Right::ALL);
        store(&f, [item]);
        let list = f.path(ReadFile::Keys);
        let old = std::fs::read(&list).unwrap();
        let (first, second) = (
            f.dir().join("keys.json.5.new"),
            f.dir().join("keys.json.6.new"),
        );
        std::fs::write(&first, &old).unwrap();
        let rounds = Rc::new(Cell::new(0));
        let (seen, late) = (Rc::clone(&rounds), second.clone());
        crate::file::in_progress::watch(move |list| {
            seen.set(seen.get() + 1);
            match seen.get() {
                1 => std::fs::rename(&first, list).unwrap(),
                2 => std::fs::write(&late, &old).unwrap(),
                _ => {}
            }
        });
        f.remove_keys().unwrap();
        assert_eq!(rounds.get(), 3);
        assert!(
            std::fs::rename(&second, &list).is_err(),
            "it can be renamed"
        );
        assert_eq!(check(&f, Some(&header), T).err(), Some(Refusal::NoKey));
    }

    /// The harm: a list that comes back each time is called taken away.
    #[test]
    fn a_removal_that_finds_a_list_each_time_ends_with_an_error() {
        let d = TestDir::new("keys-again");
        let f = ReadFolder::of(&Home::new(d.path()));
        let (item, header) = key(1, &Right::ALL);
        store(&f, [item]);
        let old = std::fs::read(f.path(ReadFile::Keys)).unwrap();
        crate::file::in_progress::watch(move |list| std::fs::write(list, &old).unwrap());
        assert!(f.remove_keys().is_err());
        assert_eq!(check(&f, Some(&header), T).err(), Some(Refusal::NoKey));
    }

    /// The harm: a command with an old lock, which had looked at the list before
    /// this one changed it, put its own over it after this one had said that it
    /// was done. Its new file is there before the rename here, and its rename
    /// comes before the last look or after it.
    #[test]
    fn a_list_that_was_written_is_not_undone_by_one_made_ready_before() {
        use std::fs::Permissions;
        use std::os::unix::fs::PermissionsExt;
        for is_early in [false, true] {
            let d = TestDir::new("keys-undone");
            let f = ReadFolder::of(&Home::new(d.path()));
            let (item, header) = key(1, &Right::ALL);
            store(&f, [item]);
            let list = f.path(ReadFile::Keys);
            let old = std::fs::read(&list).unwrap();
            let ready = f.dir().join("keys.json.5.new");
            let (late, at) = (ready.clone(), list.clone());
            crate::file::in_progress::watch(move |path| {
                if path != at {
                    std::fs::write(&late, &old).unwrap();
                    std::fs::set_permissions(&late, Permissions::from_mode(0o600)).unwrap();
                } else if is_early {
                    std::fs::rename(&late, path).unwrap();
                }
            });
            let locked = f.lock(Duration::ZERO).unwrap();
            let mut store = load(&f).unwrap().unwrap();
            store.items.clear();
            let saved = save(&locked, &mut store);
            crate::file::in_progress::watch(|_| {});
            assert_eq!(saved.is_err(), is_early);
            assert!(std::fs::rename(&ready, &list).is_err());
            assert_eq!(check(&f, Some(&header), T).is_ok(), is_early);
        }
    }

    /// The harm: a command looked at the list before its new file was there, so a
    /// removal in between neither saw that file nor was seen, and the old keys
    /// came back.
    #[test]
    fn a_command_looks_at_the_list_after_its_new_file_is_there() {
        let d = TestDir::new("keys-order");
        let f = ReadFolder::of(&Home::new(d.path()));
        let (item, header) = key(1, &Right::ALL);
        store(&f, [item]);
        let locked = f.lock(Duration::ZERO).unwrap();
        let mut store = load(&f).unwrap().unwrap();
        let list = f.path(ReadFile::Keys);
        // The new file is there, and has no byte yet.
        crate::file::in_progress::watch(move |new| {
            if std::fs::metadata(new).is_ok_and(|m| m.len() == 0) {
                std::fs::remove_file(&list).unwrap();
            }
        });
        let saved = save(&locked, &mut store);
        crate::file::in_progress::watch(|_| {});
        assert!(saved.is_err());
        assert_eq!(check(&f, Some(&header), T).err(), Some(Refusal::NoKey));
    }

    /// Two commands that both think that they have the lock, as one can whose
    /// folder was swapped: the later one writes nothing over the other's list.
    #[test]
    fn a_list_goes_over_the_one_that_was_read_alone() {
        let d = TestDir::new("keys-two");
        let f = ReadFolder::of(&Home::new(d.path()));
        let locked = f.lock(Duration::ZERO).unwrap();
        let key = |n: u8| make([n; 4], [n; 32], "north", &[Right::Logs], (0, 99)).unwrap();
        let mut late = load(&f).unwrap().unwrap_or_default();
        let mut store = Store::default();
        store.items.push(key(1).0);
        save(&locked, &mut store).unwrap();
        // One command may write twice.
        store.items.push(key(2).0);
        save(&locked, &mut store).unwrap();
        late.items.push(key(3).0);
        assert!(save(&locked, &mut late).is_err());
        assert_eq!(load(&f).unwrap().unwrap().items.len(), 2);
        let left = std::fs::read_dir(f.dir()).unwrap().count();
        assert_eq!(left, 1, "no file in progress is left");
    }
}
