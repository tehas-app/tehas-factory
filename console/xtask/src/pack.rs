//! pack-release: the release tarball of a tag, from a tree and the programs a
//! build made. scripts/pack-release.sh execs it; its header is the usage, the
//! list of what is packed and the exit statuses, and `--help` prints it.
//!
//! The checks run in the order the script has always made them, so a bad
//! argument and a broken tree are named as before. Nothing is written until
//! every check has passed, and the packages and their .sha256 reach the out
//! dir last, the .sha256 first.
//!
//! A tag at or past [`FIRST_NEW`] is packed twice from the one staged tree:
//! as `tehas-factory-<tag>/...`, whose name an outside reader of the release
//! takes as its own, and under the older `tehas-<tag>/`, so that hosts of
//! 2.0 and 2.1 keep finding the file they ask for. The two written files are
//! read back and compared member by member before either leaves the stage,
//! so a release never signs two packages that disagree.
//!
//! A relative --console, program or out dir is read from the working
//! directory while the arguments are checked and from the tree after that, as
//! the script read it once it had changed into the tree.

#[cfg(test)]
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use tehas_core::features::AdapterPin;

/// A refusal: the exit status and what is said after "pack-release: ".
#[derive(Debug, PartialEq)]
pub struct Fail {
    pub code: u8,
    pub msg: String,
}

fn fail<T>(code: u8, msg: impl Into<String>) -> Result<T, Fail> {
    Err(Fail {
        code,
        msg: msg.into(),
    })
}

/// The programs besides the console: the option, and the name in libexec/.
pub const PROGRAMS: &[(&str, &str)] = &[
    ("--analytics", "analytics"),
    ("--mcp", "tehas-mcp"),
    ("--store", "store"),
    ("--attach", "attach"),
    ("--dispatch", "tehas-dispatch"),
    ("--cycle", "tehas-cycle"),
    ("--plugin-gate", "tehas-plugin-gate"),
    ("--adapter", "tehas-adapter"),
];

#[derive(Debug, Default, PartialEq)]
pub struct Args {
    pub tag: String,
    pub out_dir: String,
    pub console: String,
    /// The path of each of PROGRAMS, empty when it was not given.
    pub programs: [String; 10],
    /// The adapter's component, empty when it was not given.
    pub component: String,
    /// The adapter's route table, beside the component, empty when it was
    /// not given.
    pub routes: String,
    /// The adapter's persisted operations, beside its table, empty when it
    /// was not given.
    pub operations: String,
    /// The kit folder the entry names, empty when not given.
    pub kit: String,
    /// The front, empty when it was not given.
    front: String,
    /// The plugin engine and its WIT listing, empty when not given.
    engine: String,
    engine_wit: String,
    /// vipune and oo, built once for the sandbox image and the host (the
    /// base.Dockerfile stage cargo-tools-out), empty when not given.
    vipune: String,
    oo: String,
    pub arch: String,
    pub commit: String,
    pub rukas_commit: String,
    pub rukas_digest: String,
}

#[derive(Debug, PartialEq)]
pub enum Parsed {
    Help,
    Run(Box<Args>),
}

/// The arguments, as the script's loop read them: the first error in their
/// order, or --help wherever it comes before one.
pub fn parse(args: &[String]) -> Result<Parsed, Fail> {
    let mut a = Args {
        arch: "x86_64".into(),
        ..Args::default()
    };
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let arg = arg.as_str();
        let mut value = |what: &str| match it.next() {
            Some(v) => Ok(v.clone()),
            None => fail(64, format!("{arg} needs {what}")),
        };
        match arg {
            "--console" => a.console = value("a path")?,
            "--component" => a.component = value("a path")?,
            "--routes" => a.routes = value("a path")?,
            "--operations" => a.operations = value("a path")?,
            "--kit" => a.kit = value("a path")?,
            "--front" => a.front = value("a path")?,
            "--engine" => a.engine = value("a path")?,
            "--engine-wit" => a.engine_wit = value("a path")?,
            "--vipune" => a.vipune = value("a path")?,
            "--oo" => a.oo = value("a path")?,
            "--arch" => a.arch = value("x86_64 or aarch64")?,
            "--commit" => a.commit = value("a commit")?,
            "--rukas-commit" => a.rukas_commit = value("a commit")?,
            "--rukas-digest" => a.rukas_digest = value("a digest")?,
            "-h" | "--help" => return Ok(Parsed::Help),
            _ => {
                if let Some(i) = PROGRAMS.iter().position(|(o, _)| *o == arg) {
                    a.programs[i] = value("a path")?;
                } else if arg.starts_with('-') {
                    return fail(64, format!("unknown argument: {arg}"));
                } else if a.tag.is_empty() {
                    a.tag = arg.into();
                } else if a.out_dir.is_empty() {
                    a.out_dir = arg.into();
                } else {
                    return fail(64, format!("too many arguments: {arg}"));
                }
            }
        }
    }
    Ok(Parsed::Run(Box::new(a)))
}

/// The help: the script's header, as `sed -n '2,/^[^#]/s/^# \{0,1\}//p'` gave it.
pub fn help(script: &str) -> String {
    let mut out = String::new();
    for line in script.lines().skip(1) {
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            out.push_str(rest.strip_prefix(' ').unwrap_or(rest));
            out.push('\n');
        } else {
            break;
        }
    }
    out
}

/// vX.Y.Z, or a prerelease of one: vX.Y.Z-alpha.N, -beta.N or -rc.N.
pub fn is_tag(tag: &str) -> bool {
    tehas_core::version::is_tag(tag)
}

/// The first tag packed under both names. A tag at or past it gets the new
/// `tehas-factory-<tag>-linux-<arch>.tar.gz` beside the older name; an older
/// tag keeps the older file alone. It names the next tag to be cut when the
/// rule lands and moves only on the release manager's word, to the next
/// alpha no one has cut yet.
pub const FIRST_NEW: &str = "v2.2.0-alpha.7";

/// Whether one run of digits is below, equal to or over another, as a number:
/// more significant digits wins, and level digits compare as text.
fn cmp_digits(a: &str, b: &str) -> std::cmp::Ordering {
    let a = a.trim_start_matches('0');
    let b = b.trim_start_matches('0');
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// The parts of a tag that say where it stands: its three base numbers, and
/// for a prerelease its stage and its number. A tag that [`is_tag`] took
/// parses here; the rest of the pack refuses the others.
fn tag_key(tag: &str) -> ([&str; 3], Option<(u8, &str)>) {
    let (base, pre) = match tehas_core::version::prerelease(tag) {
        Some((base, stage, n)) => (base, Some((stage as u8, n))),
        None => (tag, None),
    };
    let mut parts = base.trim_start_matches('v').split('.');
    (
        [
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
        ],
        pre,
    )
}

/// Whether `tag` is `first` or comes after it. Versions compare as tags do:
/// the base numbers part by part, and within one release an alpha before a
/// beta before a release candidate before the release itself.
fn at_least(tag: &str, first: &str) -> bool {
    let (a_base, a_pre) = tag_key(tag);
    let (b_base, b_pre) = tag_key(first);
    for (a, b) in a_base.iter().zip(&b_base) {
        match cmp_digits(a, b) {
            std::cmp::Ordering::Equal => continue,
            o => return o == std::cmp::Ordering::Greater,
        }
    }
    match (a_pre, b_pre) {
        (_, None) => true,
        (None, Some(_)) => true,
        (Some((sa, na)), Some((sb, nb))) => {
            sa.cmp(&sb).then_with(|| cmp_digits(na, nb)) != std::cmp::Ordering::Less
        }
    }
}

/// Whether a tag is packed under both names.
pub fn packs_both(tag: &str) -> bool {
    at_least(tag, FIRST_NEW)
}

/// The two bytes of e_machine, at offset 18 of an ELF header, little endian.
pub fn want_machine(arch: &str) -> Option<&'static str> {
    match arch {
        "x86_64" => Some("3e00"),
        "aarch64" => Some("b700"),
        _ => None,
    }
}

/// The bytes at offsets 18 and 19 as od -tx1 gives them, fewer when the file
/// stops before.
pub fn machine_of(path: &Path) -> io::Result<String> {
    let mut head = Vec::with_capacity(20);
    fs::File::open(path)?.take(20).read_to_end(&mut head)?;
    Ok(head.iter().skip(18).map(|b| format!("{b:02x}")).collect())
}

/// The entries of one [section] of lib/release.list, `#` lines and blank ones
/// skipped. An entry is the whole line, as awk printed it.
pub fn release_list(text: &str, section: &str) -> Vec<String> {
    let want = format!("[{section}]");
    let mut on = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.starts_with('#') || line.split_whitespace().next().is_none() {
            continue;
        }
        if line.starts_with('[') {
            on = line == want;
            continue;
        }
        if on {
            out.push(line.to_string());
        }
    }
    out
}

/// versions.env with every `<key>=` line taken out and `<key>=<value>` at the
/// end. None when no line is left, which grep -v took as a failure.
pub fn pin_env(text: &str, key: &str, value: &str) -> Option<String> {
    let prefix = format!("{key}=");
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let bare = line.strip_suffix('\n').unwrap_or(line);
        if bare.starts_with(&prefix) {
            continue;
        }
        out.push_str(bare);
        out.push('\n');
    }
    if out.is_empty() {
        return None;
    }
    out.push_str(&format!("{key}={value}\n"));
    Some(out)
}

/// Where the front and the plugin engine go, under libexec/. The engine's
/// sha256 is in api/engine/pin alone, so its names are fixed.
const FRONT: &str = "front/tehas-front";
const ENGINE: &str = "engine/engine.wasm";
const ENGINE_WIT: &str = "engine/engine.wasm.wit";
/// Where vipune and oo go, under libexec/: host/sandbox/build.sh and
/// bootstrap.sh look for them there.
const TOOLS_VIPUNE: &str = "tools/vipune";
const TOOLS_OO: &str = "tools/oo";
/// Where the kit goes beside its component; build.sh hands it to the image build.
const ADAPTER_KIT: &str = "adapter/kit";

/// The most bytes a kit member's path may take below the top folder: the room
/// the 100 byte name field of a tar header leaves for the kit's own path
/// under the higher of the two tops, which a strict reader reads alone.
const KIT_PATH_MAX: usize = 69;

/// The pin of the adapter's component, in the tree.
const PIN: &str = "api/adapter/component.pin";

/// The release's default entries, in the tree: its entry of the adapter's
/// plugin names the route table the host reads beside the component.
const DEFAULTS: &str = "api/plugins-default";

/// The pin of the plugin engine, in the tree.
const ENGINE_PIN: &str = "api/engine/pin";

/// The engine pin's keys, each once, in this order.
const ENGINE_PIN_KEYS: [&str; 4] = ["tag", "commit", "sha256", "wit_sha256"];

/// What the engine pin names: the release of tehas that carries the engine,
/// and the sha256 of the engine and of its WIT listing.
#[derive(Debug, PartialEq)]
struct EnginePin<'a> {
    tag: &'a str,
    sha256: &'a str,
    wit_sha256: &'a str,
}

/// The engine pin's text, or why it is no pin. Comment lines (`#`) and empty
/// lines may come anywhere; the keys come once each, in their order.
fn engine_pin(text: &str) -> Result<EnginePin<'_>, String> {
    // lines() hides a CR before an LF, so a CR has to be refused whole:
    // the pin on disk holds LF endings and no CR anywhere.
    if text.contains('\r') {
        return Err("a carriage return in the pin".to_string());
    }
    let mut values = Vec::new();
    for line in text.lines() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or(format!("not a key line: {line:?}"))?;
        let want = ENGINE_PIN_KEYS
            .get(values.len())
            .ok_or(format!("a line after the keys: {line:?}"))?;
        if key != *want {
            return Err(format!("{key:?} where {want:?} goes"));
        }
        let good = match key {
            "tag" => is_tag(value),
            "commit" => tehas_core::grammar::commit_id(value),
            _ => tehas_core::grammar::is_hex(value, 64, 64),
        };
        if !good {
            return Err(format!("{key} is malformed: {value:?}"));
        }
        values.push(value);
    }
    let [tag, _commit, sha256, wit_sha256] = values[..] else {
        return Err(format!("{} is missing", ENGINE_PIN_KEYS[values.len()]));
    };
    Ok(EnginePin {
        tag,
        sha256,
        wit_sha256,
    })
}

/// `[ -f ]`: a regular file, after links.
fn is_file(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| m.is_file())
}

/// `[ -d ]`: a directory, after links.
fn is_dir(p: &Path) -> bool {
    fs::metadata(p).is_ok_and(|m| m.is_dir())
}

/// `[ -x ]`: this process may run it.
pub(crate) fn is_exec(p: &Path) -> bool {
    use rustix::fs::{accessat, Access, AtFlags, CWD};
    accessat(CWD, p, Access::EXEC_OK, AtFlags::EACCESS).is_ok()
}

/// `[ a -ef b ]`: the same file, after links.
fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::metadata(a), fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
        _ => false,
    }
}

/// `cmp -s`: the same bytes.
fn same_bytes(a: &Path, b: &Path) -> bool {
    match (fs::read(a), fs::read(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// The path as `cd` leaves it in $PWD: absolute, `.` and `..` taken lexically.
pub fn logical(base: &Path, p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in base.join(p).components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            c => out.push(c),
        }
    }
    out
}

/// The symbolic links under the paths, the paths themselves included, named
/// as `find <path>... -type l` names them.
fn links(root: &Path, paths: &[String]) -> Vec<String> {
    fn walk(root: &Path, rel: &str, out: &mut Vec<String>) {
        let Ok(m) = fs::symlink_metadata(root.join(rel)) else {
            return;
        };
        if m.file_type().is_symlink() {
            out.push(rel.to_string());
        } else if m.is_dir() {
            let Ok(entries) = fs::read_dir(root.join(rel)) else {
                return;
            };
            for e in entries.flatten() {
                let name = e.file_name();
                let child = format!("{}/{}", rel.trim_end_matches('/'), name.to_string_lossy());
                walk(root, &child, out);
            }
        }
    }
    let mut out = Vec::new();
    for p in paths {
        walk(root, p, &mut out);
    }
    out
}

/// A directory under $TMPDIR (or /tmp), removed when the value drops, its
/// name `<prefix>.` and a few random characters, as `mktemp -d` names one.
pub(crate) struct Stage(pub(crate) PathBuf);

impl Stage {
    pub(crate) fn new(prefix: &str) -> io::Result<Stage> {
        let tmp = std::env::var_os("TMPDIR")
            .filter(|t| !t.is_empty())
            .map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        let mut last = io::Error::other("no name left");
        for n in 0..100u32 {
            let p = tmp.join(format!(
                "{prefix}.{}{:06x}",
                std::process::id(),
                (seed ^ n.wrapping_mul(2_654_435_761)) & 0xff_ffff
            ));
            match fs::create_dir(&p) {
                Ok(()) => return Ok(Stage(p)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
                Err(e) => return Err(e),
            }
        }
        Err(last)
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Run a copy as cp makes it, in the tree: cp keeps the modes install.sh
/// compares and keeps a link a link (-P).
fn cp(root: &Path, args: &[&str]) -> bool {
    Command::new("cp")
        .args(args)
        .current_dir(root)
        .status()
        .is_ok_and(|s| s.success())
}

fn chmod_755(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(p, fs::Permissions::from_mode(0o755)).is_ok()
}

/// Copy the kit folder into the stage: files and directories alone, so a link
/// is refused by name and a member too deep for a tar header too. Files go in
/// as 644: a release's kit is read, not run.
fn cp_kit(from: &Path, to: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fn walk(from: &Path, to: &Path, rel: &str) -> Result<(), String> {
        for e in fs::read_dir(from).map_err(|e| format!("cannot read the kit folder: {e}"))? {
            let e = e.map_err(|e| format!("cannot read the kit folder: {e}"))?;
            let path = format!("{rel}{}", e.file_name().to_string_lossy());
            if format!("libexec/{ADAPTER_KIT}/{path}").len() > KIT_PATH_MAX {
                return Err(format!(
                    "the kit holds {path}, over the {KIT_PATH_MAX} bytes a kit path may take below the top folder"
                ));
            }
            let kind = e
                .file_type()
                .map_err(|e| format!("cannot read the kit folder: {e}"))?;
            let dst = to.join(&path);
            if kind.is_dir() {
                fs::create_dir_all(&dst)
                    .map_err(|e| format!("cannot make the kit folder {path}: {e}"))?;
                walk(&e.path(), to, &format!("{path}/"))?;
            } else if kind.is_file() {
                fs::copy(e.path(), &dst)
                    .map_err(|e| format!("cannot copy the kit file {path}: {e}"))?;
                fs::set_permissions(&dst, fs::Permissions::from_mode(0o644))
                    .map_err(|e| format!("cannot set the kit file {path}: {e}"))?;
            } else {
                return Err(format!(
                    "the kit holds {path}, which is no file and no directory, which is all a release carries"
                ));
            }
        }
        Ok(())
    }
    fs::create_dir_all(to).map_err(|e| format!("cannot make the kit folder: {e}"))?;
    walk(from, to, "")
}

/// mv: a rename, or a copy and a removal across file systems.
fn mv(from: &Path, to: &Path) -> io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to)?;
    fs::remove_file(from)
}

/// What a pack wrote: the tarball's path and the line of its .sha256. A pack
/// of a tag at or past [`FIRST_NEW`] names the newer file, as it named the
/// only file before.
#[derive(Debug, PartialEq)]
pub struct Packed {
    pub tarball: String,
    pub sha_line: String,
}

/// One member of a package, as a strict reader of the file takes it: its path
/// below the top folder, whether it is a file or a directory, its mode and
/// its size in bytes.
#[derive(Debug, PartialEq)]
struct Member {
    path: String,
    file: bool,
    mode: u32,
    bytes: u64,
}

/// An octal field of a tar header: digits, then spaces or zeros.
fn octal(field: &[u8]) -> u64 {
    let text = String::from_utf8_lossy(field);
    u64::from_str_radix(text.trim_end_matches([' ', '\0']).trim(), 8).unwrap_or(0)
}

/// The member name of a tar header: the name field, with the ustar prefix
/// glued back in front of it when the header split the two.
fn name_field(h: &[u8; 512]) -> String {
    let take = |r: std::ops::Range<usize>| {
        let f = &h[r];
        let end = f.iter().position(|b| *b == 0).unwrap_or(f.len());
        String::from_utf8_lossy(&f[..end]).into_owned()
    };
    let name = take(0..100);
    let prefix = take(345..500);
    match (prefix.is_empty(), name.is_empty()) {
        (true, _) => name,
        (false, true) => prefix,
        (false, false) => format!("{prefix}/{name}"),
    }
}

/// The members of a package, read from the file's very bytes the way a strict
/// reader outside this repository reads them. A member that is no regular
/// file and no directory stops the read: a release carries those two alone.
fn members_of(tarball: &Path, top: &str) -> Result<Vec<Member>, Fail> {
    let out = Command::new("gzip")
        .arg("-dc")
        .arg(tarball)
        .output()
        .map_err(|e| Fail {
            code: 1,
            msg: format!("cannot read the package to compare it: {e}"),
        })?;
    if !out.status.success() {
        return fail(
            1,
            format!(
                "gzip refused the package: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            ),
        );
    }
    let bytes = out.stdout;
    let mut members = Vec::new();
    let mut off = 0usize;
    while off + 512 <= bytes.len() {
        let h: &[u8; 512] = &bytes[off..off + 512].try_into().map_err(|_| Fail {
            code: 1,
            msg: "the package ends inside a header".into(),
        })?;
        if h.iter().all(|b| *b == 0) {
            break;
        }
        let typeflag = h[156];
        if !matches!(typeflag, b'0' | 0 | b'5') {
            return fail(
                1,
                format!(
                    "{}: a member is no regular file and no directory, which is all a release carries",
                    tarball.display()
                ),
            );
        }
        let full = name_field(h);
        let Some(path) = full.strip_prefix(top) else {
            return fail(
                1,
                format!("{top} holds no member {full}: the package is not one top folder deep",),
            );
        };
        let size = octal(&h[124..136]);
        members.push(Member {
            path: path.to_string(),
            file: typeflag != b'5',
            mode: octal(&h[100..108]) as u32,
            bytes: size,
        });
        off += 512 + size.div_ceil(512) as usize * 512;
    }
    Ok(members)
}

/// Compare two packages entry by entry: the path below the top folder, the
/// kind, the mode and the bytes of each member have to agree, in order, so a
/// doubled entry shows. The count of members is the answer; a difference is
/// the refusal.
fn same_packages(old: &[Member], new: &[Member]) -> Result<usize, Fail> {
    if old.len() != new.len() {
        return fail(
            1,
            format!(
                "the two packages are not the same release: one holds {} entries, the other {}",
                old.len(),
                new.len()
            ),
        );
    }
    for (a, b) in old.iter().zip(new) {
        if a == b {
            continue;
        }
        let why = if a.path != b.path {
            format!("{:?} where the other holds {:?}", a.path, b.path)
        } else if a.file != b.file {
            format!(
                "{:?} is a {} in one package and a {} in the other",
                a.path,
                if a.file { "file" } else { "directory" },
                if b.file { "file" } else { "directory" }
            )
        } else if a.mode != b.mode {
            format!(
                "{:?} has mode {:o} in one package and {:o} in the other",
                a.path, a.mode, b.mode
            )
        } else {
            format!(
                "{:?} holds {} bytes in one package and {} in the other",
                a.path, a.bytes, b.bytes
            )
        };
        return fail(
            1,
            format!("the two packages are not the same release: {why}"),
        );
    }
    Ok(old.len())
}

/// Refuse a member of the staged tree whose name would not fit the 100 byte
/// name field of a tar header under the new top folder: the strict reader
/// outside this repository reads a name from that field alone.
fn names_fit(stage_dir: &Path, top: &str) -> Result<(), Fail> {
    fn walk(dir: &Path, rel: &str, top: &str) -> Result<(), Fail> {
        for e in fs::read_dir(dir).map_err(|e| Fail {
            code: 1,
            msg: format!("cannot read the staged tree: {e}"),
        })? {
            let e = e.map_err(|e| Fail {
                code: 1,
                msg: format!("cannot read the staged tree: {e}"),
            })?;
            let name = e.file_name();
            let name = name.to_string_lossy();
            let path = format!("{rel}{name}");
            let is_dir = e
                .file_type()
                .map_err(|e| Fail {
                    code: 1,
                    msg: format!("cannot read the staged tree: {e}"),
                })?
                .is_dir();
            let full = format!("{top}/{path}{}", if is_dir { "/" } else { "" });
            if full.len() > 100 {
                return fail(
                    1,
                    format!(
                        "{path} is too deep for {top}/: a name field of a tar header holds 100 bytes, and this member would need {}",
                        full.len()
                    ),
                );
            }
            if is_dir {
                walk(&e.path(), &format!("{path}/"), top)?;
            }
        }
        Ok(())
    }
    walk(stage_dir, "", top)
}

/// Pack a release. `pack_root` is TEHAS_PACK_ROOT and `pwd` the working
/// directory, as the shell knew it.
pub fn pack(a: &Args, pack_root: Option<&str>, pwd: &Path) -> Result<Packed, Fail> {
    if a.tag.is_empty() {
        return fail(64, "name the tag");
    }
    if !is_tag(&a.tag) {
        return fail(
            64,
            format!(
                "the tag must be vX.Y.Z or vX.Y.Z-alpha.N, -beta.N or -rc.N, got: {}",
                a.tag
            ),
        );
    }
    if a.out_dir.is_empty() {
        return fail(64, "name the output directory");
    }
    let Some(want) = want_machine(&a.arch) else {
        return fail(
            64,
            format!("--arch must be x86_64 or aarch64, got: {}", a.arch),
        );
    };
    if a.console.is_empty() {
        return fail(64, "--console names the console to pack");
    }
    let here = |p: &str| pwd.join(p);
    if !is_file(&here(&a.console)) {
        return fail(64, format!("no console at: {}", a.console));
    }
    if !is_exec(&here(&a.console)) {
        return fail(64, format!("the console is not executable: {}", a.console));
    }
    for p in a
        .programs
        .iter()
        .chain([&a.front, &a.vipune, &a.oo])
        .filter(|p| !p.is_empty())
    {
        if !is_file(&here(p)) || !is_exec(&here(p)) {
            return fail(64, format!("not a program the pack can run: {p}"));
        }
    }
    // The host reads its component beside it: neither goes without the other.
    let adapter = PROGRAMS
        .iter()
        .zip(&a.programs)
        .find_map(|((_, name), p)| (*name == "tehas-adapter").then_some(p.as_str()))
        .unwrap_or_default();
    match (adapter.is_empty(), a.component.is_empty()) {
        (false, true) => return fail(64, "--adapter needs --component"),
        (true, false) => return fail(64, "--component needs --adapter"),
        _ => {}
    }
    if !a.component.is_empty() && !is_file(&here(&a.component)) {
        return fail(64, format!("no component at: {}", a.component));
    }
    // The host reads its route table and its persisted operations beside
    // the component: a host given a component and no table serves without
    // a wire and refuses every request as off its routes, so the three go
    // together (#5102).
    match (a.component.is_empty(), a.routes.is_empty()) {
        (false, true) => return fail(64, "--component needs --routes"),
        (true, false) => return fail(64, "--routes needs --component"),
        _ => {}
    }
    match (a.component.is_empty(), a.operations.is_empty()) {
        (false, true) => return fail(64, "--component needs --operations"),
        (true, false) => return fail(64, "--operations needs --component"),
        _ => {}
    }
    if !a.routes.is_empty() && !is_file(&here(&a.routes)) {
        return fail(64, format!("no routes at: {}", a.routes));
    }
    if !a.operations.is_empty() && !is_file(&here(&a.operations)) {
        return fail(64, format!("no operations at: {}", a.operations));
    }
    // The kit travels beside the component, never on its own.
    if a.component.is_empty() && !a.kit.is_empty() {
        return fail(64, "--kit needs --component");
    }
    if !a.kit.is_empty() && !(is_dir(&here(&a.kit)) && is_file(&here(&a.kit).join("kit.json"))) {
        return fail(64, format!("no kit folder with a kit.json at: {}", a.kit));
    }
    // The engine is checked by both of its pin's sums: neither goes alone.
    match (a.engine.is_empty(), a.engine_wit.is_empty()) {
        (false, true) => return fail(64, "--engine needs --engine-wit"),
        (true, false) => return fail(64, "--engine-wit needs --engine"),
        _ => {}
    }
    if !a.engine.is_empty() && !is_file(&here(&a.engine)) {
        return fail(64, format!("no engine at: {}", a.engine));
    }
    if !a.engine_wit.is_empty() && !is_file(&here(&a.engine_wit)) {
        return fail(64, format!("no engine WIT listing at: {}", a.engine_wit));
    }
    // Git and a registry answer in either case; versions.env holds one shape.
    let commit = a.commit.to_lowercase();
    let rukas_commit = a.rukas_commit.to_lowercase();
    let rukas_digest = a.rukas_digest.to_lowercase();
    if !commit.is_empty() && !tehas_core::grammar::commit_id(&commit) {
        return fail(1, format!("--commit must be 40 hex digits: {commit}"));
    }
    if !rukas_commit.is_empty() && !tehas_core::grammar::commit_id(&rukas_commit) {
        return fail(
            1,
            format!("--rukas-commit must be 40 hex digits: {rukas_commit}"),
        );
    }
    if !rukas_digest.is_empty()
        && !rukas_digest
            .strip_prefix("sha256:")
            .is_some_and(|h| tehas_core::grammar::is_hex(h, 64, 64))
    {
        return fail(
            1,
            format!("--rukas-digest must be sha256: and 64 hex digits: {rukas_digest}"),
        );
    }
    // A digest is of a commit's image, so it names the commit too.
    if rukas_commit.is_empty() && !rukas_digest.is_empty() {
        return fail(64, "--rukas-digest needs --rukas-commit");
    }

    // The tree has to answer to tehas, not only hold an install.sh.
    let given = match pack_root {
        Some(r) if !r.is_empty() => r.to_string(),
        _ => pwd.display().to_string(),
    };
    let raw = here(&given);
    if ["install.sh", "bin/tehas", "lib/config.sh", "libexec/setup"]
        .iter()
        .any(|f| !is_file(&raw.join(f)))
    {
        return fail(64, format!("not a tehas tree to pack: {given}"));
    }
    let root = logical(pwd, Path::new(&given));
    if fs::read_dir(&root).is_err() {
        return fail(64, format!("cannot read the tree: {given}"));
    }
    let rd = root.display();
    let at = |p: &str| root.join(p);

    let Ok(list) = fs::read_to_string(at("lib/release.list")) else {
        return fail(1, format!("lib/release.list is missing from {rd}"));
    };
    let dirs = release_list(&list, "dirs");
    let plain = release_list(&list, "plain");
    let extra = release_list(&list, "extra");
    let without = release_list(&list, "without");
    // Two empty lists would pass every check below without checking anything,
    // and a missing [without] would silently pack what the list keeps out.
    if dirs.is_empty() || plain.is_empty() {
        return fail(1, format!("{rd}/lib/release.list names nothing to pack"));
    }
    if without.is_empty() {
        return fail(
            1,
            format!("{rd}/lib/release.list has no [without] section to keep out"),
        );
    }
    for (list, ok) in [
        (&dirs, is_dir as fn(&Path) -> bool),
        (&plain, is_file),
        (&extra, is_dir),
    ] {
        if let Some(missing) = list.iter().find(|e| !ok(&at(e))) {
            return fail(1, format!("{missing} is missing from {rd}"));
        }
    }
    // The component is the one the pin names, held to the adapter's world.
    if !a.component.is_empty() {
        let Ok(text) = fs::read_to_string(at(PIN)) else {
            return fail(1, format!("{PIN} is missing from {rd}"));
        };
        let pin = AdapterPin::parse(&text).or_else(|why| fail(1, format!("{rd}/{PIN}: {why}")))?;
        let Ok(bytes) = fs::read(at(&a.component)) else {
            return fail(1, format!("cannot read {}", a.component));
        };
        let hash = tehas_core::sum::sha256_hex(&bytes);
        if hash != pin.component {
            return fail(
                1,
                format!(
                    "{}: sha256 {hash} is not the component {PIN} pins, {} of the github plugin's {}",
                    a.component, pin.component, pin.tag
                ),
            );
        }
        if let Err(why) = crate::adapter_component::held(&root, &bytes) {
            return fail(
                1,
                format!("{} is not of the adapter's world: {why}", a.component),
            );
        }
        // The table the host reads beside the component is the one the
        // release's default entry names for the pinned component, held to
        // it as the host holds an installed one; the operations beside it
        // are the ones the host reads with it, through its own reader.
        let Ok(defaults) = fs::read_to_string(at(DEFAULTS)) else {
            return fail(1, format!("{DEFAULTS} is missing from {rd}"));
        };
        let (want, _) =
            tehas_core::features::release_routes_sha256(&text, defaults.as_bytes(), &hash)
                .or_else(|why| fail(1, format!("{rd}/{DEFAULTS}: {why}")))?;
        let Ok(routes) = fs::read(at(&a.routes)) else {
            return fail(1, format!("cannot read {}", a.routes));
        };
        let given = tehas_core::sum::sha256_hex(&routes);
        if given != want {
            return fail(
                1,
                format!(
                    "{}: sha256 {given} is not the route table {DEFAULTS} names for the pinned component, {want} of {}",
                    a.routes, pin.tag
                ),
            );
        }
        let Ok(operations) = fs::read(at(&a.operations)) else {
            return fail(1, format!("cannot read {}", a.operations));
        };
        if let Err(why) = tehas_core::plugin::dist::read_adapter(&routes, Some(&operations), None) {
            return fail(1, format!("{} is refused: {why}", a.operations));
        }
        // The kit the entry names is held to the entry as the component is to
        // the pin; an entry of no kit packs none, the entry being neutral.
        let kit_want = tehas_core::features::release_entry(&text, defaults.as_bytes(), &hash)
            .or_else(|why| fail(1, format!("{rd}/{DEFAULTS}: {why}")))?
            .kit_sha256;
        match (kit_want, a.kit.is_empty()) {
            (Some(want), false) => {
                let Ok(bytes) = fs::read(at(&a.kit).join("kit.json")) else {
                    return fail(1, format!("cannot read {}", a.kit));
                };
                let kit_hash = tehas_core::sum::sha256_hex(&bytes);
                if kit_hash != want {
                    let why = format!(
                        "{}: sha256 {kit_hash} is not the kit {DEFAULTS} names for the pinned component, {want} of {}",
                        a.kit, pin.tag
                    );
                    return fail(1, why);
                }
            }
            (Some(want), true) => {
                let why = format!(
                    "the entry names a kit, {want} of {}: --kit names its folder",
                    pin.tag
                );
                return fail(64, why);
            }
            (None, false) => {
                let why = format!("--kit names a kit and the entry of {} names none", pin.tag);
                return fail(64, why);
            }
            (None, true) => eprintln!(
                "{DEFAULTS}: the entry of {} names no kit: none packed",
                pin.tag
            ),
        }
    }
    // The engine and its listing are the ones the engine pin names.
    if !a.engine.is_empty() {
        let pin_path = ENGINE_PIN;
        let Ok(text) = fs::read_to_string(at(pin_path)) else {
            return fail(1, format!("{pin_path} is missing from {rd}"));
        };
        let pin = engine_pin(&text).or_else(|why| fail(1, format!("{rd}/{pin_path}: {why}")))?;
        for (file, what, want) in [
            (&a.engine, "the engine", pin.sha256),
            (&a.engine_wit, "the engine's WIT listing", pin.wit_sha256),
        ] {
            let Ok(bytes) = fs::read(at(file)) else {
                return fail(1, format!("cannot read {file}"));
            };
            let hash = tehas_core::sum::sha256_hex(&bytes);
            if hash != want {
                return fail(
                    1,
                    format!(
                        "{file}: sha256 {hash} is not {what} {pin_path} pins, {want} of {}",
                        pin.tag
                    ),
                );
            }
        }
    }
    // What is packed is the --console build, never one a run of install.sh or
    // the gate left in the tree.
    let cached = at("libexec/console");
    if cached.exists()
        && (same_file(&at(&a.console), &cached) || same_bytes(&at(&a.console), &cached))
    {
        return fail(
            64,
            format!(
                "--console is the tree's own build of it: {}",
                cached.display()
            ),
        );
    }

    let name = format!("tehas-{}", a.tag);
    let tarball = format!("{name}-linux-{}.tar.gz", a.arch);
    // The architecture the tarball's name promises is read from the programs.
    let given_programs: Vec<&String> = [&a.console, &a.front, &a.vipune, &a.oo]
        .into_iter()
        .chain(a.programs.iter())
        .filter(|p| !p.is_empty())
        .collect();
    for p in &given_programs {
        let machine = machine_of(&at(p)).map_err(|e| Fail {
            code: 1,
            msg: format!("cannot read {p}: {e}"),
        })?;
        if machine != want {
            return fail(
                1,
                format!(
                    "not a {} program: {p} (e_machine {machine}, want {want})",
                    a.arch
                ),
            );
        }
    }
    // cp keeps a link and tar writes what it points at, so a link out of the
    // tree would put a file that is not in the tree inside a release.
    let mut found: Vec<String> = links(&root, &[dirs.clone(), extra.clone()].concat());
    // A link below a kept-out path travels in no package.
    found.retain(|f| {
        !without
            .iter()
            .any(|w| f == w || f.starts_with(&format!("{w}/")))
    });
    if !found.is_empty() {
        let names: Vec<&str> = found.iter().take(10).map(String::as_str).collect();
        return fail(
            1,
            format!(
                "{rd} holds a symbolic link, which would be packed as the file it points at:\n{}",
                names.join("\n")
            ),
        );
    }
    let out_dir = at(&a.out_dir);
    // Both names are checked before a byte is staged: a repack either takes
    // the whole set or leaves the out dir as it found it.
    let both = packs_both(&a.tag);
    let new_name = format!("tehas-factory-{}", a.tag);
    let new_tarball = format!("{new_name}-linux-{}.tar.gz", a.arch);
    let mut wanted = vec![tarball.clone(), format!("{tarball}.sha256")];
    if both {
        wanted.push(new_tarball.clone());
        wanted.push(format!("{new_tarball}.sha256"));
    }
    if let Some(f) = wanted
        .iter()
        .find(|f| out_dir.join(f).symlink_metadata().is_ok())
    {
        return fail(
            1,
            format!("{}/{} already exists; remove it to repack", a.out_dir, f),
        );
    }

    let stage = Stage::new("pack-release").map_err(|_| Fail {
        code: 1,
        msg: "cannot make a staging directory".into(),
    })?;
    let stage_dir = stage.0.join(&name);
    if fs::create_dir_all(&stage_dir).is_err() || fs::create_dir_all(&out_dir).is_err() {
        return fail(64, format!("cannot make {}", a.out_dir));
    }
    let sd = stage_dir.display().to_string();
    let sd_slash = format!("{sd}/");
    let mut args: Vec<&str> = vec!["-R", "-P"];
    args.extend(dirs.iter().map(String::as_str));
    args.push(&sd_slash);
    if !cp(&root, &args) {
        return fail(1, "cannot copy the directories");
    }
    let mut args: Vec<&str> = plain.iter().map(String::as_str).collect();
    args.push(&sd_slash);
    if !cp(&root, &args) {
        return fail(1, "cannot copy the files");
    }
    if !extra.is_empty() {
        let mut args: Vec<&str> = vec!["-R", "-P", "--parents"];
        args.extend(extra.iter().map(String::as_str));
        args.push(&sd_slash);
        if !cp(&root, &args) {
            return fail(1, format!("cannot copy {}", extra.join(" ")));
        }
    }
    // What the list keeps out goes out of the stage before the programs are
    // laid in: both packages are written from what is left.
    for entry in &without {
        if entry.is_empty()
            || entry.starts_with('/')
            || entry
                .split('/')
                .any(|c| c.is_empty() || c == "." || c == "..")
        {
            return fail(
                1,
                format!("[without] names {entry}, which is not a path below the tree"),
            );
        }
        let _ = fs::remove_dir_all(stage_dir.join(entry));
    }
    let libexec = stage_dir.join("libexec");
    if fs::copy(at(&a.console), libexec.join("console")).is_err() {
        return fail(1, "cannot copy the console");
    }
    if !chmod_755(&libexec.join("console")) {
        return fail(1, "cannot make the console executable");
    }
    for (p, (_, dest)) in a.programs.iter().zip(PROGRAMS) {
        if p.is_empty() {
            continue;
        }
        let to = libexec.join(dest);
        if fs::copy(at(p), &to).is_err() || !chmod_755(&to) {
            return fail(1, format!("cannot copy {p}"));
        }
    }
    // Each a copy of its own, never a link: a tarball holds files and
    // directories alone.
    for (from, to, mode) in [
        (&a.component, tehas_core::features::ADAPTER_COMPONENT, 0o644),
        (&a.routes, tehas_core::features::ADAPTER_ROUTES, 0o644),
        (
            &a.operations,
            tehas_core::features::ADAPTER_OPERATIONS,
            0o644,
        ),
        (&a.front, FRONT, 0o755),
        (&a.engine, ENGINE, 0o644),
        (&a.engine_wit, ENGINE_WIT, 0o644),
        (&a.vipune, TOOLS_VIPUNE, 0o755),
        (&a.oo, TOOLS_OO, 0o755),
    ] {
        use std::os::unix::fs::PermissionsExt;
        if from.is_empty() {
            continue;
        }
        let to = libexec.join(to);
        let copied = to.parent().is_some_and(|d| fs::create_dir_all(d).is_ok())
            && fs::copy(at(from), &to).is_ok()
            && fs::set_permissions(&to, fs::Permissions::from_mode(mode)).is_ok();
        if !copied {
            return fail(1, format!("cannot copy {from}"));
        }
    }
    // The kit beside its component: the folder whole, files and
    // directories alone, no member whose path would not fit a tar
    // header under the higher top.
    if !a.kit.is_empty() {
        cp_kit(&at(&a.kit), &libexec.join(ADAPTER_KIT))
            .map_err(|why| Fail { code: 1, msg: why })?;
    }

    // The checkout's versions.env stays the record of every other version;
    // the pins are the last lines, and the only ones of their keys.
    let env = stage_dir.join("host/versions.env");
    let mut pins: Vec<(&str, String)> = Vec::new();
    if !rukas_commit.is_empty() {
        let source = fs::read_to_string(at("host/versions.env")).unwrap_or_default();
        if !source.lines().any(|l| l.starts_with("PI_RUKAS_FOLLOW=")) {
            return fail(1, "host/versions.env has no PI_RUKAS_FOLLOW line to pin");
        }
        pins.push(("PI_RUKAS_FOLLOW", format!("commit:{rukas_commit}")));
    }
    if !rukas_digest.is_empty() {
        pins.push(("PI_RUKAS_IMAGE_DIGEST", rukas_digest.clone()));
    }
    for (key, value) in pins {
        let next = fs::read_to_string(&env)
            .ok()
            .and_then(|t| pin_env(&t, key, &value));
        let Some(next) = next else {
            return fail(1, "cannot rewrite host/versions.env");
        };
        if fs::write(&env, next).is_err() {
            return fail(1, "cannot rewrite host/versions.env");
        }
    }
    // install.sh reads these only from a tree that has no git of its own.
    if fs::write(stage_dir.join("VERSION"), format!("{}\n", a.tag)).is_err() {
        return fail(1, "cannot write VERSION");
    }
    if !commit.is_empty() && fs::write(stage_dir.join("COMMIT"), format!("{commit}\n")).is_err() {
        return fail(1, "cannot write COMMIT");
    }

    let partial = stage.0.join(format!("{tarball}.partial"));
    let tarred = Command::new("tar")
        .arg("-czf")
        .arg(&partial)
        .arg("-C")
        .arg(&stage.0)
        .arg(&name)
        .status()
        .is_ok_and(|s| s.success());
    if !tarred {
        return fail(1, "tar failed");
    }

    // The second package is the one staged tree seen under the new top: tar
    // rewrites the top of every header on its way in, so no file is staged
    // or hashed twice.
    let mut partial_new: Option<PathBuf> = None;
    if both {
        names_fit(&stage_dir, &new_name)?;
        let p = stage.0.join(format!("{new_tarball}.partial"));
        let top = format!("s,^{name},{new_name},");
        let tarred = Command::new("tar")
            .arg("-czf")
            .arg(&p)
            .arg("-C")
            .arg(&stage.0)
            .arg(format!("--transform={top}"))
            .arg(&name)
            .status()
            .is_ok_and(|s| s.success());
        if !tarred {
            return fail(1, "tar failed");
        }
        partial_new = Some(p);
    }

    // Read the two files themselves back, the way a strict reader outside
    // this repository reads them, and compare them entry by entry before
    // either reaches the out dir: a release never signs two packages that
    // disagree, and a difference leaves neither.
    let mut packages: Vec<(&Path, &str)> = vec![(&partial, tarball.as_str())];
    if let Some(p) = &partial_new {
        let old = members_of(&partial, &format!("{name}/"))?;
        let new = members_of(p, &format!("{new_name}/"))?;
        let count = same_packages(&old, &new)?;
        eprintln!(
            "{tarball} and {new_tarball} agree entry for entry: {count} members, kinds, modes and bytes alike"
        );
        packages.push((p.as_path(), new_tarball.as_str()));
    }

    // The .sha256 lines are staged beside the tarballs they name, the .sha256
    // files move out first, and a move that fails takes back every file that
    // did move.
    let mut written: Vec<PathBuf> = Vec::new();
    let unwind = |written: &mut Vec<PathBuf>| {
        while let Some(p) = written.pop() {
            let _ = fs::remove_file(&p);
        }
    };
    let mut result: Option<Packed> = None;
    for (partial, fname) in packages {
        let Ok(bytes) = fs::read(partial) else {
            unwind(&mut written);
            return fail(1, "cannot read the tarball to hash it");
        };
        let hash = tehas_core::sum::sha256_hex(&bytes);
        // sha256sum -c reads it from the out dir: the hash, two spaces, the name.
        let sha_line = format!("{hash}  {fname}");
        let staged_sha = stage.0.join(format!("{fname}.sha256"));
        if fs::write(&staged_sha, format!("{sha_line}\n")).is_err() {
            unwind(&mut written);
            return fail(1, "cannot write the hash line");
        }
        let mut moved = false;
        for (from, to) in [
            (staged_sha.clone(), out_dir.join(format!("{fname}.sha256"))),
            (partial.to_path_buf(), out_dir.join(fname)),
        ] {
            if mv(&from, &to).is_err() {
                moved = true;
                break;
            }
            written.push(to);
        }
        if moved {
            unwind(&mut written);
            return fail(1, format!("cannot put {} in {}", fname, a.out_dir));
        }
        // The last package written is the one the caller is told about: the
        // new file when there are two, the old file when there is one.
        result = Some(Packed {
            tarball: format!("{}/{}", a.out_dir, fname),
            sha_line,
        });
    }
    let Some(packed) = result else {
        return fail(1, "the pack wrote no package");
    };
    Ok(packed)
}

#[cfg(test)]
mod tests;
