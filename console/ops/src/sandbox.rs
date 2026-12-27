//! The recipe of the sandbox image, for host/sandbox/build.sh, which keeps
//! the docker calls. What the two stages are for and why docker is handed a
//! copy: host/docs/host.md, What two instance users of one host share.
//!
//!   console sandbox recipe <dir> <build|if-moved|check>
//!     <dir>/Dockerfile and <dir>/base.Dockerfile are there, and the Dockerfile
//!     holds one line that reads exactly `FROM shared`, one that reads exactly
//!     `ARG TEHAS_UID=` and no other `ARG TEHAS_UID` line. A staged copy that
//!     is not a plain file is refused, a plain one is said with the time it was
//!     written, and the temporaries of earlier runs are taken back.
//!   console sandbox stage <dir>
//!     The copy docker is handed, written owner-only to a temporary beside it,
//!     checked by the same rule and renamed to <dir>/sandbox-uid.Dockerfile.
//!     On a refusal nothing is left at the temporary.
//!   console sandbox current <image> <label> <commit> <what> [<layer> <want>]
//!     Says which commit <image> is on, from its tehas.rukas <label>. Exit 0
//!     when that is <commit> and its tehas.layer label <layer> is <want>, 1
//!     when not.
//!   console sandbox layer <file>
//!     The sum of the instance's layer: sha256: and the hex digest of <file>
//!     and the files of its directory that its COPY and ADD lines name.
//!     Nothing when there is no <file>.
//!   console sandbox kit-hash
//!     The sha256 the release's own vetted entry names for its kit, one line
//!     and nothing when the entry names no kit: the sandbox build holds the
//!     folder it hands the image to this (host/sandbox/build.sh), so the image
//!     answers to the release and not to a file it is about to check.
//!
//! Exit 0 done; 1 refused, with the reason on stderr; 64 any other words.

use sha2::{Digest, Sha256};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tehas_core::time;

const USAGE: &str = "usage: console sandbox recipe <dir> <build|if-moved|check>
       console sandbox stage <dir>
       console sandbox current <image> <label> <commit> <what> [<layer> <want>]
       console sandbox layer <file>
       console sandbox kit-hash";

pub const STAGED: &str = "sandbox-uid.Dockerfile";
const BOUNDARY: &[u8] = b"FROM shared";
const UID_ARG: &[u8] = b"ARG TEHAS_UID=";
const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

pub fn main(given: &[String]) -> u8 {
    let done = match given {
        [verb, dir, mode]
            if verb == "recipe" && ["build", "if-moved", "check"].contains(&mode.as_str()) =>
        {
            recipe(Path::new(dir), mode == "build")
        }
        [verb, dir] if verb == "stage" => stage(Path::new(dir)),
        [verb, image, label, commit, what] if verb == "current" => {
            let (line, same) = current(image, label, commit, what);
            tehas_core::outln!("{line}");
            return if same { 0 } else { 1 };
        }
        [verb, image, label, commit, what, layer, want] if verb == "current" => {
            let (line, same) = current(image, label, commit, what);
            let (also, layered) = layer_current(layer, want);
            tehas_core::outln!("{line}{also}");
            return if same && layered { 0 } else { 1 };
        }
        [verb, file] if verb == "layer" => {
            let file = Path::new(file);
            if !file.exists() {
                return 0;
            }
            layer_sum(file).map(|sum| tehas_core::outln!("{sum}"))
        }
        [verb] if verb == "kit-hash" => kit_hash().map(|hash| tehas_core::outln!("{hash}")),
        _ => {
            eprintln!("{USAGE}");
            return 64;
        }
    };
    match done {
        Ok(()) => 0,
        Err(why) => {
            eprintln!("sandbox: {why}");
            1
        }
    }
}

/// The line `build.sh --check` prints, and whether the image is on `commit`.
pub fn current(image: &str, label: &str, commit: &str, what: &str) -> (String, bool) {
    if !commit.is_empty() && label == commit {
        return (format!("pi-rukas: {image} is on {commit}, {what}"), true);
    }
    let on = if label.is_empty() {
        "no known commit"
    } else {
        label
    };
    (
        format!("pi-rukas: {image} is on {on}, {what} is {commit}"),
        false,
    )
}

/// What `current` adds when the image's tehas.layer label `have` is not the
/// sum of the instance's layer `want`, and whether the two agree. An empty
/// one is no layer.
pub fn layer_current(have: &str, want: &str) -> (String, bool) {
    if have == want {
        return (String::new(), true);
    }
    let or_none = |s: &str| {
        if s.is_empty() {
            "none".to_string()
        } else {
            s.to_string()
        }
    };
    (
        format!(
            "; its instance layer is {}, sandbox.Dockerfile is {}",
            or_none(have),
            or_none(want)
        ),
        false,
    )
}

/// The context paths a COPY or ADD line of `text` names: every word but the
/// last, flags left out, in either form. A COPY --from takes another
/// stage's files, not the context's, and a URL or a pattern names no one
/// path, so those add nothing.
fn copied(text: &str) -> Vec<String> {
    let joined = text.replace("\\\n", " ");
    let mut out = Vec::new();
    for line in joined.lines() {
        let mut words = line.split_whitespace();
        let Some(op) = words.next() else { continue };
        if !op.eq_ignore_ascii_case("COPY") && !op.eq_ignore_ascii_case("ADD") {
            continue;
        }
        let rest: Vec<&str> = words.collect();
        if rest.iter().any(|w| w.starts_with("--from")) {
            continue;
        }
        let args: Vec<&str> = rest
            .iter()
            .copied()
            .filter(|w| !w.starts_with("--"))
            .collect();
        let tail = args.join(" ");
        let mut paths: Vec<String> = if tail.starts_with('[') {
            serde_json::from_str(&tail).unwrap_or_default()
        } else {
            args.iter().map(|w| w.to_string()).collect()
        };
        paths.pop();
        out.extend(
            paths
                .into_iter()
                .filter(|p| !p.contains("://") && !p.contains(['*', '?', '['])),
        );
    }
    out
}

/// Feed `path`, named `name` in the context, to `hash`: a file's bytes, a
/// directory's entries in order, and a name that is not there as such. A
/// link inside a directory is its target, as docker copies it, so a loop is
/// read once.
fn feed(hash: &mut Sha256, path: &Path, name: &str, follow: bool) -> Result<(), String> {
    let unread = |e: io::Error| format!("could not read {}: {e}", path.display());
    if !follow && path.is_symlink() {
        let to = fs::read_link(path).map_err(unread)?;
        hash.update(format!("link\0{name}\0{}\0", to.display()));
    } else if path.is_dir() {
        let mut names: Vec<String> = fs::read_dir(path)
            .map_err(unread)?
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        hash.update(format!("dir\0{name}\0"));
        for n in names {
            feed(hash, &path.join(&n), &format!("{name}/{n}"), false)?;
        }
    } else if path.exists() {
        let bytes = fs::read(path).map_err(unread)?;
        hash.update(format!("file\0{name}\0{}\0", bytes.len()));
        hash.update(&bytes);
    } else {
        hash.update(format!("none\0{name}\0"));
    }
    Ok(())
}

/// The sum the instance's layer is labelled with: the file, then each path
/// of its directory its COPY and ADD lines name, so a change to either
/// makes the image cycles run another one.
pub fn layer_sum(file: &Path) -> Result<String, String> {
    let bytes = fs::read(file).map_err(|e| format!("could not read {}: {e}", file.display()))?;
    let dir = file.parent().unwrap_or(Path::new("."));
    let mut hash = Sha256::new();
    hash.update(&bytes);
    for name in copied(&String::from_utf8_lossy(&bytes)) {
        let rel = name.trim_start_matches('/');
        feed(&mut hash, &dir.join(rel), rel, true)?;
    }
    let hex: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!("sha256:{hex}"))
}

/// Whether the recipe can be cut: one boundary, one bare uid argument, and
/// no other declaration of it. Whole lines only, so an indented step or a
/// default after the `=` is refused rather than read one way here and
/// another by docker.
pub fn cuttable(text: &[u8]) -> bool {
    let lines = || text.split(|&b| b == b'\n');
    let count = |f: &dyn Fn(&[u8]) -> bool| lines().filter(|l| f(l)).count();
    count(&|l| l == BOUNDARY) == 1
        && count(&|l| l == UID_ARG) == 1
        && count(&|l| l.starts_with(b"ARG TEHAS_UID")) == 1
}

/// The copy docker is handed: the lines up to the boundary, the boundary
/// that opens the second stage, and the lines below it, each ending in a
/// newline. None when the recipe cannot be cut.
pub fn cut(text: &[u8]) -> Option<Vec<u8>> {
    if !cuttable(text) {
        return None;
    }
    let mut lines: Vec<&[u8]> = text.split(|&b| b == b'\n').collect();
    if lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    let at = lines.iter().position(|l| *l == BOUNDARY)?;
    let mut out = Vec::with_capacity(text.len() + 1);
    for l in lines[..at]
        .iter()
        .chain([&BOUNDARY])
        .chain(&lines[at + 1..])
    {
        out.extend_from_slice(l);
        out.push(b'\n');
    }
    Some(out)
}

/// Whether `name` is a temporary of the copy: the six characters of the
/// alphabet `mktemp XXXXXX` uses after the copy's name, the shape the
/// cleaner and .gitignore read too.
pub fn temp_shaped(name: &str) -> bool {
    name.strip_prefix(STAGED)
        .and_then(|s| s.strip_prefix('.'))
        .is_some_and(|s| s.len() == 6 && s.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn shape_refused(file: &Path) -> String {
    format!(
        "{} does not hold one 'FROM shared' stage and one 'ARG TEHAS_UID=' line, so the shared layers cannot be cut",
        file.display()
    )
}

fn recipe(dir: &Path, build: bool) -> Result<(), String> {
    let shown = dir.display();
    let dockerfile = dir.join("Dockerfile");
    if !dockerfile.is_file() {
        return Err(format!(
            "no Dockerfile beside {shown}, so the image cannot be built"
        ));
    }
    if !dir.join("base.Dockerfile").is_file() {
        return Err(format!(
            "no base.Dockerfile beside {shown}, so the base cannot be built"
        ));
    }
    let text = fs::read(&dockerfile)
        .map_err(|e| format!("could not read {}: {e}", dockerfile.display()))?;
    if !cuttable(&text) {
        return Err(shape_refused(&dockerfile));
    }
    // A link under the copy's name is written through and a directory stops
    // docker; a plain file is the copy of a run killed past its cleanup.
    let staged = dir.join(STAGED);
    match fs::symlink_metadata(&staged) {
        Ok(m) if !m.is_file() => {
            return Err(format!(
                "refusing to build, {} is already there and is not a plain file",
                staged.display()
            ))
        }
        Ok(m) => {
            let said = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| time::iso(d.as_secs() as i64))
                .unwrap_or_else(|| "unknown (stat failed)".into());
            let who = if build {
                "this build"
            } else {
                "the next build"
            };
            eprintln!(
                "sandbox: {} is the copy an earlier build left, written {said}; {who} replaces it",
                staged.display()
            );
        }
        Err(_) => {}
    }
    sweep(dir)
}

/// The temporaries of earlier runs have no owner but the run that made them.
/// One that is not a plain file is refused with the run, not removed: a name
/// does not prove who wrote it.
fn sweep(dir: &Path) -> Result<(), String> {
    let entries =
        fs::read_dir(dir).map_err(|e| format!("could not list {}: {e}", dir.display()))?;
    let mut left: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_str().is_some_and(temp_shaped))
        .map(|e| e.path())
        .collect();
    left.sort();
    if let Some(odd) = left
        .iter()
        .find(|p| !fs::symlink_metadata(p).is_ok_and(|m| m.is_file()))
    {
        return Err(format!(
            "refusing to build, {} is named like a build's temporary and is not a plain file",
            odd.display()
        ));
    }
    let kept = left.iter().filter(|p| fs::remove_file(p).is_err()).count();
    if kept > 0 {
        let names: Vec<String> = left.iter().map(|p| p.display().to_string()).collect();
        return Err(format!(
            "could not take back {}, the temporary an earlier build left",
            names.join(" ")
        ));
    }
    Ok(())
}

/// A new temporary beside the copy, made owner-only, in the shape the sweep
/// and the cleaner take back.
fn new_temp(dir: &Path) -> io::Result<(PathBuf, fs::File)> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let mut seed = nanos ^ (u64::from(std::process::id()) << 32);
    for _ in 0..100 {
        // splitmix64: enough to tell two tries apart, nothing secret rides on it.
        seed = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = seed;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        let suffix: String = (0..6)
            .map(|i| ALPHABET[((z >> (i * 8)) % ALPHABET.len() as u64) as usize] as char)
            .collect();
        let path = dir.join(format!("{STAGED}.{suffix}"));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&path)
        {
            Ok(f) => return Ok((path, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "no free temporary name",
    ))
}

fn stage(dir: &Path) -> Result<(), String> {
    let shown = dir.display();
    let dockerfile = dir.join("Dockerfile");
    let text = fs::read(&dockerfile)
        .map_err(|e| format!("could not read {}: {e}", dockerfile.display()))?;
    let copy = cut(&text).ok_or_else(|| shape_refused(&dockerfile))?;
    let (tmp, mut f) =
        new_temp(dir).map_err(|_| format!("could not stage a recipe beside {shown}"))?;
    let done = (|| {
        f.write_all(&copy)
            .and_then(|()| f.flush())
            .map_err(|_| format!("could not write the staged recipe beside {shown}"))?;
        drop(f);
        // The copy is asked what the tracked file was, before docker is
        // asked anything of it.
        let written = fs::read(&tmp)
            .map_err(|_| format!("could not write the staged recipe beside {shown}"))?;
        if !cuttable(&written) {
            return Err(
                "the staged recipe does not hold one 'FROM shared' line and one 'ARG TEHAS_UID=' line".to_string(),
            );
        }
        let staged = dir.join(STAGED);
        fs::rename(&tmp, &staged)
            .map_err(|_| format!("could not put the staged recipe at {}", staged.display()))
    })();
    if done.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    done
}

/// The kit hash the release's vetted entry names, read from the entry the
/// release itself was built with (the compiled bytes, as in
/// [`crate::plugin`]): the sandbox build holds the kit folder it hands the
/// image to this and never to the folder's own kit.json, so the check proves
/// the folder against the release and not against itself. Nothing when the
/// entry names no kit; a refusal when the release answers for none or for a
/// hash it cannot hold.
pub fn kit_hash() -> Result<String, String> {
    kit_hash_of(crate::plugin::RELEASE_DEFAULTS, crate::plugin::RELEASE_PIN)
}

/// The kit the release's vetted entry names: its hash and its names, nothing
/// when it names none. Read of these entry bytes and this pin the way the
/// pack and the install read them: the one adapter entry at the pin's
/// commit, answered mechanically.
pub(crate) fn entry_kit(
    defaults: &str,
    pin: &str,
) -> Result<Option<(String, Vec<String>)>, String> {
    let pinned = tehas_core::features::AdapterPin::parse(pin)
        .map_err(|why| format!("the release's adapter pin does not read: {why}"))?;
    let read = tehas_core::plugin::vetted::parse_defaults(defaults.as_bytes())
        .map_err(|why| format!("the release's default entries do not read: {why}"))?;
    // The entry is taken at the pin's commit, as the packer took the kit it
    // laid; the word holds of the shown entry (label, reach) are the host's
    // take path's to make, not this mechanical read's.
    let found: Vec<_> = read
        .entries
        .iter()
        .filter(|d| {
            tehas_core::plugin::vetted::policy_is_adapter(&d.entry.policy)
                && d.entry.commit == pinned.commit
        })
        .collect();
    let e = match found.len() {
        1 => &found[0].entry,
        0 => {
            return Err("the default entries name no adapter entry at the pin's commit".to_string())
        }
        n => {
            return Err(format!(
                "the default entries name {n} adapter entries at the pin's commit"
            ))
        }
    };
    if e.kit_sha256.is_some() != e.kit_names.is_some() {
        return Err("the release's entry names its kit hash and its kit names apart".to_string());
    }
    Ok(e.kit_sha256
        .clone()
        .map(|hash| (hash, e.kit_names.clone().unwrap_or_default())))
}

fn kit_hash_of(defaults: &str, pin: &str) -> Result<String, String> {
    Ok(entry_kit(defaults, pin)?
        .map(|(hash, _)| hash)
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tehas_core::testdir::TestDir;

    const VALID: &str = "ARG PI_RUKAS_IMAGE\nFROM ${PI_RUKAS_IMAGE} AS shared\nRUN true\nFROM shared\nARG TEHAS_UID=\nRUN usermod -u \"$TEHAS_UID\" vscode\n";

    fn host(recipe: &str) -> TestDir {
        let d = TestDir::new("sandbox-recipe");
        fs::write(d.join("Dockerfile"), recipe).unwrap();
        fs::write(d.join("base.Dockerfile"), "FROM scratch\n").unwrap();
        d
    }

    #[test]
    fn a_valid_recipe_is_cut_and_staged_owner_only() {
        assert!(cuttable(VALID.as_bytes()));
        assert_eq!(cut(VALID.as_bytes()).unwrap(), VALID.as_bytes());
        let d = host(VALID);
        recipe(d.path(), true).unwrap();
        stage(d.path()).unwrap();
        let staged = d.join(STAGED);
        assert_eq!(fs::read_to_string(&staged).unwrap(), VALID);
        assert_eq!(
            fs::metadata(&staged).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let names: Vec<_> = fs::read_dir(d.path())
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 3, "no temporary left: {names:?}");
    }

    #[test]
    fn a_recipe_without_a_trailing_newline_gets_one() {
        let text = VALID.trim_end();
        assert_eq!(cut(text.as_bytes()).unwrap(), VALID.as_bytes());
    }

    #[test]
    fn a_recipe_with_no_boundary_is_refused() {
        for text in [
            VALID.replace("FROM shared\n", ""),
            VALID.replace("FROM shared\n", "  FROM shared\n"),
            VALID.replace("FROM shared\n", "FROM shar+ed\n"),
        ] {
            assert!(cut(text.as_bytes()).is_none(), "{text}");
            let d = host(&text);
            let why = recipe(d.path(), true).unwrap_err();
            assert!(
                why.contains("does not hold one 'FROM shared' stage"),
                "{why}"
            );
            assert!(stage(d.path()).is_err());
            assert!(!d.join(STAGED).exists());
        }
    }

    #[test]
    fn a_recipe_with_two_boundaries_is_refused() {
        let text = VALID.replace("FROM shared\n", "FROM shared\nRUN true\nFROM shared\n");
        assert!(!cuttable(text.as_bytes()));
        assert!(recipe(host(&text).path(), true).is_err());
    }

    #[test]
    fn a_recipe_without_the_bare_uid_argument_is_refused() {
        for text in [
            VALID.replace("ARG TEHAS_UID=\n", ""),
            VALID.replace("ARG TEHAS_UID=\n", "ARG TEHAS_UID=1000\n"),
            VALID.replace("ARG TEHAS_UID=\n", "ARG TEHAS_UID\n"),
            VALID.replace("ARG TEHAS_UID=\n", "ARG TEHAS_UID=\nARG TEHAS_UID=\n"),
            VALID.replace("ARG TEHAS_UID=\n", "ARG TEHAS_UID=\nARG TEHAS_UIDX\n"),
        ] {
            assert!(!cuttable(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn a_staged_copy_that_is_a_link_is_refused_and_kept() {
        let d = host(VALID);
        let target = d.join("foreign");
        fs::write(&target, "kept\n").unwrap();
        std::os::unix::fs::symlink(&target, d.join(STAGED)).unwrap();
        let why = recipe(d.path(), true).unwrap_err();
        assert!(
            why.contains("is already there and is not a plain file"),
            "{why}"
        );
        assert!(fs::symlink_metadata(d.join(STAGED))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_to_string(&target).unwrap(), "kept\n");
    }

    #[test]
    fn a_staged_copy_that_is_a_directory_is_refused() {
        let d = host(VALID);
        fs::create_dir(d.join(STAGED)).unwrap();
        assert!(recipe(d.path(), false).is_err());
        assert!(d.join(STAGED).is_dir());
    }

    #[test]
    fn a_left_copy_is_replaced_and_old_temporaries_are_taken_back() {
        let d = host(VALID);
        fs::write(d.join(STAGED), "FROM whatever\n").unwrap();
        fs::write(d.join(format!("{STAGED}.123456")), "old\n").unwrap();
        recipe(d.path(), true).unwrap();
        assert!(!d.join(format!("{STAGED}.123456")).exists());
        stage(d.path()).unwrap();
        assert_eq!(fs::read_to_string(d.join(STAGED)).unwrap(), VALID);
    }

    #[test]
    fn a_link_named_like_a_temporary_is_refused_not_removed() {
        let d = host(VALID);
        let link = d.join(format!("{STAGED}.abcdef"));
        std::os::unix::fs::symlink(d.join("nowhere"), &link).unwrap();
        let why = recipe(d.path(), true).unwrap_err();
        assert!(why.contains("is named like a build's temporary"), "{why}");
        assert!(fs::symlink_metadata(&link).is_ok());
    }

    #[test]
    fn a_missing_recipe_is_refused() {
        let d = host(VALID);
        fs::remove_file(d.join("Dockerfile")).unwrap();
        assert!(recipe(d.path(), true)
            .unwrap_err()
            .contains("no Dockerfile beside"));
        let d = host(VALID);
        fs::remove_file(d.join("base.Dockerfile")).unwrap();
        assert!(recipe(d.path(), true)
            .unwrap_err()
            .contains("no base.Dockerfile beside"));
    }

    #[test]
    fn temporaries_have_the_mktemp_shape() {
        assert!(temp_shaped("sandbox-uid.Dockerfile.aB3xZ9"));
        for n in [
            "sandbox-uid.Dockerfile",
            "sandbox-uid.Dockerfile.",
            "sandbox-uid.Dockerfile.abcde",
            "sandbox-uid.Dockerfile.toolong",
            "sandbox-uid.Dockerfile.a-b_c",
            "sandbox-uid.Dockerfilex123456",
        ] {
            assert!(!temp_shaped(n), "{n}");
        }
        let d = TestDir::new("sandbox-temp");
        let (p, _) = new_temp(d.path()).unwrap();
        assert!(temp_shaped(p.file_name().unwrap().to_str().unwrap()));
    }

    #[test]
    fn the_image_is_current_only_on_the_commit_followed() {
        let c = "a".repeat(40);
        let (line, same) = current("tehas/pi-rukas:uid1000", &c, &c, "release v1");
        assert!(same);
        assert_eq!(
            line,
            format!("pi-rukas: tehas/pi-rukas:uid1000 is on {c}, release v1")
        );
        let (line, same) = current("img", &"b".repeat(40), &c, "release v1");
        assert!(!same);
        assert!(line.ends_with(&format!(", release v1 is {c}")));
        let (line, same) = current("img", "", &c, "release v1");
        assert!(!same);
        assert!(line.contains("is on no known commit"));
        assert!(!current("img", "", "", "x").1);
    }

    #[test]
    fn the_layer_agrees_only_with_the_sum_it_was_built_from() {
        assert_eq!(layer_current("", ""), (String::new(), true));
        assert_eq!(layer_current("sha256:a", "sha256:a"), (String::new(), true));
        let (line, same) = layer_current("", "sha256:a");
        assert!(!same);
        assert_eq!(
            line,
            "; its instance layer is none, sandbox.Dockerfile is sha256:a"
        );
        let (line, same) = layer_current("sha256:a", "");
        assert!(!same);
        assert!(line.ends_with("sandbox.Dockerfile is none"));
    }

    #[test]
    fn copy_and_add_name_their_sources_and_no_destination() {
        let text = "ARG TEHAS_BASE\nFROM $TEHAS_BASE\nCOPY --chmod=644 a.pin b /etc/\n\
                    add [\"c d\", \"/x\"]\nCOPY --from=tool /bin/t /bin/t\n\
                    ADD https://e.example/f /f\nCOPY *.sh /s/\nCOPY e \\\n  /e\n";
        assert_eq!(copied(text), ["a.pin", "b", "c d", "e"]);
    }

    #[test]
    fn the_layer_sum_moves_with_the_file_and_what_it_copies() {
        let d = TestDir::new("sandbox-layer");
        let file = d.join("sandbox.Dockerfile");
        fs::write(&file, "FROM x\nCOPY tools /t\n").unwrap();
        fs::write(d.join("instance.env"), "A=1\n").unwrap();
        let none = layer_sum(&file).unwrap();
        assert!(none.starts_with("sha256:") && none.len() == 7 + 64);
        fs::create_dir(d.join("tools")).unwrap();
        fs::write(d.join("tools/pin"), "1").unwrap();
        let one = layer_sum(&file).unwrap();
        assert_ne!(one, none);
        fs::write(d.join("tools/pin"), "2").unwrap();
        let two = layer_sum(&file).unwrap();
        assert_ne!(two, one);
        // A file the layer does not copy is no part of it.
        fs::write(d.join("instance.env"), "A=2\n").unwrap();
        assert_eq!(layer_sum(&file).unwrap(), two);
        fs::write(&file, "FROM y\nCOPY tools /t\n").unwrap();
        assert_ne!(layer_sum(&file).unwrap(), two);
    }

    #[test]
    fn a_link_inside_a_copied_directory_is_summed_as_a_link() {
        let d = TestDir::new("sandbox-layer-link");
        let file = d.join("sandbox.Dockerfile");
        fs::write(&file, "FROM x\nCOPY tools /t\n").unwrap();
        fs::create_dir(d.join("tools")).unwrap();
        // Followed, two links back to the directory would be read 2^40 times.
        std::os::unix::fs::symlink(".", d.join("tools/a")).unwrap();
        std::os::unix::fs::symlink(".", d.join("tools/b")).unwrap();
        let one = layer_sum(&file).unwrap();
        fs::remove_file(d.join("tools/b")).unwrap();
        std::os::unix::fs::symlink("..", d.join("tools/b")).unwrap();
        assert_ne!(layer_sum(&file).unwrap(), one);
    }

    /// pi-rukas's switch for how a child loads the extension (#4245, pi-rukas #2826).
    const CHILD_LOAD: &str = "ENV PI_ENSEMBLE_CHILD_EXTENSION_LOAD=aot";
    /// The marker of the bundles `aot` loads, written after the last build.
    const BUNDLE_CHECK: &str = "test -f ${PI_ENSEMBLE_DIR}/extension/aot/.built";
    /// Pi discovers the registered extension whatever `--extension` says, so the
    /// registration must name the bundles too, not only the argv (pi-rukas #2826).
    const REGISTRATION: &str =
        "ln -sfn ${PI_ENSEMBLE_DIR}/extension/aot \"$HOME/.pi/agent/extensions/pi-rukas\"";
    /// The steps that make pi-rukas run in the image. It has no installer of
    /// its own after 2.2.0, and its `pi install` would load it a second time.
    const STEPS: [&str; 3] = [
        "bun install --frozen-lockfile",
        "bash build.sh standard",
        "bun run build:aot",
    ];
    /// The name that stands in a package word when the recipe installs
    /// Docker under it: docker.io, docker-ce, docker-cli, podman-docker,
    /// libdocker-dev. Written capitalized so the count of places that run
    /// the docker program does not read it as one; the test compares
    /// lowercased words.
    const DOCKER: &str = "Docker";

    fn base_recipe() -> String {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        fs::read_to_string(root.join("host/sandbox/base.Dockerfile")).unwrap()
    }

    /// The argument text of each RUN instruction of a recipe, continuation
    /// lines folded into one string and whole-line comments left out. A
    /// Dockerfile carries a line on to the next with a trailing backslash,
    /// and a shell separates commands with &&, ||, ; and a newline, so a
    /// package word or a discarded status may sit on any line of the step
    /// that runs it (#4301): the step is folded before it is read.
    fn run_commands(recipe: &str) -> Vec<String> {
        let mut runs = Vec::new();
        let mut open = false;
        let mut command = String::new();
        for line in recipe.lines() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            let line = line.trim_end();
            let (text, continued) = match line.strip_suffix('\\') {
                Some(text) => (text, true),
                None => (line, false),
            };
            if open {
                command.push_str(text);
            } else if line.trim_start().to_ascii_uppercase().starts_with("RUN ") {
                open = true;
                command = text.to_string();
            } else {
                continue;
            }
            if !continued {
                runs.push(std::mem::take(&mut command));
                open = false;
            }
        }
        assert!(
            !open,
            "a recipe line ends with a backslash that folds nothing"
        );
        runs
    }

    /// The words of a folded command that could be a package name: neither
    /// an option, nor a path, nor a key=value assignment, nor a shell word
    /// left over from an operator, nor an empty shell brace. What an
    /// apt-get install would receive.
    fn package_words(command: &str) -> Vec<String> {
        command
            .split(['&', '|', ';', '\n'])
            .flat_map(|segment| segment.split_whitespace())
            .map(|word| {
                word.trim_matches(|c| {
                    c == '{' || c == '}' || c == '(' || c == ')' || c == '"' || c == '\''
                })
            })
            .filter(|word| {
                !word.is_empty()
                    && !word.starts_with('-')
                    && !word.contains('/')
                    && !word.contains('=')
            })
            .map(str::to_string)
            .collect()
    }

    /// The package words of a recipe that name Docker under any name.
    fn docker_words(recipe: &str) -> Vec<String> {
        run_commands(recipe)
            .iter()
            .flat_map(|command| package_words(command))
            .filter(|word| word.to_lowercase().contains(&DOCKER.to_lowercase()))
            .collect()
    }

    /// The ways a folded command can end with a status other than that of
    /// one of [`STEPS`], written beside it: an || or a ; or a single & after it
    /// ends the step with another command's status, and a | hands the
    /// status to whatever reads the output. A set +e before it walks an
    /// errexit-free step past a failing install. A && chain keeps the
    /// step's failure, so it names nothing. What a reading of the text
    /// cannot see, and what review holds: a wrapper of its own that exits
    /// 0 whatever the step does.
    fn status_discards(command: &str, step: &str) -> Vec<String> {
        let mut discards = Vec::new();
        let Some(at) = command.rfind(step) else {
            return discards;
        };
        if command.contains("set +e") {
            discards.push(format!("{step} after a set +e"));
        }
        let rest = &command[at + step.len()..];
        let chars: Vec<char> = rest.chars().collect();
        for (i, c) in chars.iter().enumerate() {
            match c {
                '|' | ';' => discards.push(format!("{c} after {step}")),
                '&' => {
                    let alone = (i == 0 || chars[i - 1] != '&')
                        && (i + 1 == chars.len() || chars[i + 1] != '&');
                    if alone {
                        discards.push(format!("& after {step}"));
                    }
                }
                _ => {}
            }
        }
        discards
    }

    fn install_discards(recipe: &str) -> Vec<String> {
        run_commands(recipe)
            .iter()
            .flat_map(|command| STEPS.map(|step| status_discards(command, step)))
            .flatten()
            .collect()
    }

    #[test]
    fn the_base_loads_children_from_pi_rukas_bundles_and_fails_the_build_without_them() {
        let recipe = base_recipe();
        let runs = run_commands(&recipe).join("\n");
        for step in STEPS {
            assert_eq!(runs.matches(step).count(), 1, "{step}");
        }
        for gone in ["install.sh", "pi install"] {
            assert!(!runs.contains(gone), "the base runs {gone}");
        }
        let built = recipe.find(STEPS[2]).unwrap();
        let checked = recipe
            .find(BUNDLE_CHECK)
            .expect("the build checks the bundle");
        let registered = recipe
            .find(REGISTRATION)
            .expect("the base registers pi-rukas as the bundles");
        let set = recipe.find(CHILD_LOAD).expect("the base sets the switch");
        assert!(built < checked && checked < registered);
        assert!(checked < set);
    }

    #[test]
    fn the_base_has_no_docker_and_a_failed_install_fails_the_build() {
        // The step, not the line: a folded RUN is the unit a shell runs, and
        // the unit whose exit status Docker would check (#4301).
        let recipe = base_recipe();
        assert!(
            docker_words(&recipe).is_empty(),
            "the base installs Docker: {:?}",
            docker_words(&recipe)
        );
        assert!(
            install_discards(&recipe).is_empty(),
            "the base discards the install's status: {:?}",
            install_discards(&recipe)
        );
        // The shapes that passed the line-at-a-time read, each refused now
        // that the step is folded before it is read (#4301).
        let recipes = [
            (
                "docker.io beside another package",
                "RUN apt-get install -y curl docker.io\n",
            ),
            (
                "Docker packages named on a continuation line",
                "RUN apt-get install -y \\\n  ca-certificates curl docker-ce \\\n  podman-docker\n",
            ),
            (
                "|| true on the line after the install",
                "RUN cd /opt/x && bash build.sh standard \\\n || true\n",
            ),
            (
                "|| : after the install",
                "RUN cd /opt/x && bash build.sh standard || :\n",
            ),
            (
                "; true after the install",
                "RUN cd /opt/x && bash build.sh standard; true\n",
            ),
            (
                "set +e before the install",
                "RUN set +e && cd /opt/x && bash build.sh standard\n",
            ),
            (
                "the install piped into tee",
                "RUN cd /opt/x && bash build.sh standard | tee /tmp/install.log\n",
            ),
            (
                "the install run in the background",
                "RUN cd /opt/x && bash build.sh standard &\n",
            ),
        ];
        for (what, hostile) in recipes {
            let words = docker_words(hostile);
            let discards = install_discards(hostile);
            assert!(
                !words.is_empty() || !discards.is_empty(),
                "a recipe that {what} passed: {hostile:?}"
            );
        }
        // And what must keep passing: an install that ends its step, and a
        // || true that swallows something other than the install.
        assert!(docker_words("RUN apt-get install -y tini\n").is_empty());
        assert!(install_discards("RUN cd /opt/x && bash build.sh standard\n").is_empty());
        assert!(
            install_discards("RUN cd /opt/x && bash build.sh standard && rm -rf /tmp/x\n")
                .is_empty()
        );
        assert!(install_discards("RUN timeout 300 pi -p warm || true\n").is_empty());
    }

    #[test]
    fn the_kit_hash_is_said_from_the_release_entry_and_a_broken_one_refused() {
        let hash = "a".repeat(64);
        // The two entry sides of this law state their own ground through
        // the one helper: the shipped entry names a kit of its own since
        // the fourteenth plugin alpha, so neither leg reads it for a kit
        // (tehas-app/tehas-factory#5586).
        let named = crate::update::testing::kit_told(
            crate::plugin::RELEASE_DEFAULTS,
            Some((hash.as_str(), &["forge"])),
        );
        assert_eq!(
            kit_hash_of(&named, crate::plugin::RELEASE_PIN).unwrap(),
            hash
        );
        // The entry of no kit says nothing: the release stands as it did.
        let none = crate::update::testing::kit_told(crate::plugin::RELEASE_DEFAULTS, None);
        assert_eq!(kit_hash_of(&none, crate::plugin::RELEASE_PIN).unwrap(), "");
        // A kit hash the entry cannot answer for is refused, not said as empty.
        let broken = named.replace(&hash, &"a".repeat(63));
        assert!(kit_hash_of(&broken, crate::plugin::RELEASE_PIN).is_err());
    }
}
