//! A checkout's fetch of the pinned adapter's files: `cargo xtask
//! adapter-fetch` brings the component the github plugin released, with
//! its route table, its operations document and its kit, under the
//! checkout root, held to the hashes `api/adapter/component.pin` names.
//! It is the release workflow's own fetch step written once: the workflow
//! calls this command, and a checkout runs it to gain the folder a
//! release carries.
//!
//! Usage:
//!   xtask adapter-fetch [--root <dir>]
//!
//! The package comes from the pin's tag of the plugin's releases as a
//! plain transfer of the public asset by its release download URL, the
//! same address the release workflow's inline step read. The transfer
//! carries no credential of any kind, so it works where the environment
//! holds none. The asset's hash is checked before it is unpacked, and
//! the component's own hash after the unpack, both against the pin. The
//! folder under the root is replaced whole, so a stale file never
//! survives a fetch.
//!
//! Exit: 0 with one summary line; 1 a read, a download, a check or a
//! write failed, the reason on stderr; 64 usage; 78 a pin that is
//! missing or is not a pin, before anything is fetched.

use crate::adapter_vet::asset::KIT;
use sha2::{Digest, Sha256};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use tehas_core::features::{AdapterPin, ADAPTER_COMPONENT, ADAPTER_OPERATIONS, ADAPTER_ROUTES};
use tehas_core::outln;
use tehas_ops::update::entry;

/// The plugin whose released package carries the component, and the
/// project that publishes it: the place the release workflow's step
/// named on its download address. The pin stays the only read of truth.
const PLUGIN: &str = "github";
const PLUGIN_REPO: &str = "tehas-app/tehas-plugin-github";

/// The pin, under the root.
const PIN: &str = "api/adapter/component.pin";

/// Where the fetched folder lands, beside the other programs.
const LIBEXEC: &str = "libexec";

/// The folder the kit takes beside the component, taken when the package
/// carries one: the place the host reads it back from. The package side
/// is the one constant [`KIT`] the vet reads too
/// (tehas-app/tehas-factory#5586).
const KIT_LANDED: &str = "kit";

/// What lands: each member of the checked package, the place it takes
/// under `libexec/` where the host reads it (the places owned by
/// [`tehas_core::features`]), and the name the summary gives it.
const FILES: [(&str, &str, &str); 3] = [
    ("dist/wasm/adapter.wasm", ADAPTER_COMPONENT, "adapter.wasm"),
    ("dist/routes.json", ADAPTER_ROUTES, "dist/routes.json"),
    (
        "dist/operations.json",
        ADAPTER_OPERATIONS,
        "dist/operations.json",
    ),
];

/// The member the component's own hash is taken from after the unpack.
const COMPONENT_MEMBER: &str = "dist/wasm/adapter.wasm";

pub fn run(args: &[String]) -> ExitCode {
    let root = match args {
        [] => std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")),
        [flag, dir] if flag == "--root" => PathBuf::from(dir),
        _ => {
            eprintln!("xtask: usage: xtask adapter-fetch [--root <dir>]");
            return ExitCode::from(64);
        }
    };
    match go(&root) {
        Ok(summary) => {
            outln!("{summary}");
            ExitCode::SUCCESS
        }
        Err((code, why)) => {
            eprintln!("adapter-fetch: {why}");
            ExitCode::from(code)
        }
    }
}

fn go(root: &Path) -> Result<String, (u8, String)> {
    let pin = read_pin(root)?;
    let asset = entry::package_of(PLUGIN, pin.tag.trim_start_matches('v')).1;
    let work = work_dir();
    let done = fetch(root, &pin, &asset, &work);
    let _ = fs::remove_dir_all(&work);
    done
}

fn fetch(root: &Path, pin: &AdapterPin, asset: &str, work: &Path) -> Result<String, (u8, String)> {
    fs::create_dir_all(work).map_err(|e| (1, format!("cannot make {}: {e}", work.display())))?;
    download(&pin.tag, asset, work)?;
    // The asset's hash decides before anything of it is unpacked.
    let tgz = work.join(asset);
    let bytes = fs::read(&tgz).map_err(|e| {
        (
            1,
            format!("the transfer left no {asset} in {}: {e}", work.display()),
        )
    })?;
    if !holds(&bytes, &pin.asset) {
        return Err((
            1,
            format!(
                "{asset} is {}, not the pin's {}",
                sha256_hex(&bytes),
                pin.asset
            ),
        ));
    }
    let staging = work.join("staged");
    fs::create_dir_all(&staging)
        .map_err(|e| (1, format!("cannot make {}: {e}", staging.display())))?;
    unpack(&tgz, &staging)?;
    // The component, once out of the checked asset, to the pin's own hash.
    let component = fs::read(staging.join(COMPONENT_MEMBER))
        .map_err(|e| (1, format!("the package has no {COMPONENT_MEMBER}: {e}")))?;
    if !holds(&component, &pin.component) {
        return Err((
            1,
            format!(
                "the component is {}, not the pin's {}",
                sha256_hex(&component),
                pin.component
            ),
        ));
    }
    // Every member is in hand before the tree is touched: a package that
    // carries less than the host reads never empties the folder.
    let mut copies = Vec::new();
    for (member, place, shown) in FILES {
        let from = staging.join(member);
        if !from.is_file() {
            return Err((1, format!("the package has no {member}")));
        }
        copies.push((from, root.join(LIBEXEC).join(place), shown));
    }
    let folder = root.join(LIBEXEC).join(
        Path::new(ADAPTER_COMPONENT)
            .parent()
            .unwrap_or(Path::new("")),
    );
    if folder.exists() {
        fs::remove_dir_all(&folder)
            .map_err(|e| (1, format!("cannot take {} away: {e}", folder.display())))?;
    }
    let mut landed: Vec<&str> = Vec::new();
    for (from, to, shown) in copies {
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)
                .map_err(|e| (1, format!("cannot make {}: {e}", dir.display())))?;
        }
        fs::copy(&from, &to).map_err(|e| (1, format!("cannot write {}: {e}", to.display())))?;
        landed.push(shown);
    }
    if land_kit(&staging, &folder)? {
        landed.push(KIT_LANDED);
    }
    Ok(format!(
        "fetched {asset} into {LIBEXEC}/{}: {}",
        folder.file_name().unwrap_or_default().to_string_lossy(),
        landed.join(", ")
    ))
}

/// The kit, when the package carries one: read from the one folder
/// [`KIT`] as the plugin's pack lays it, and laid beside the component
/// under [`KIT_LANDED`] whole. Whether anything landed is the answer,
/// the word the summary gives
/// (tehas-app/tehas-factory#5586).
fn land_kit(staging: &Path, folder: &Path) -> Result<bool, (u8, String)> {
    let kit = staging.join(KIT);
    if !kit.is_dir() {
        return Ok(false);
    }
    copy_tree(&kit, &folder.join(KIT_LANDED))?;
    Ok(true)
}

/// The pin as the release keeps it: read whole, parsed by the one owner
/// of its layout. A pin that is missing or is not a pin stops the fetch
/// before anything is downloaded.
fn read_pin(root: &Path) -> Result<AdapterPin, (u8, String)> {
    let path = root.join(PIN);
    let text = fs::read_to_string(&path)
        .map_err(|e| (78, format!("{} cannot be read: {e}", path.display())))?;
    parse_pin(&text).map_err(|why| (78, format!("{}: {why}", path.display())))
}

fn parse_pin(text: &str) -> Result<AdapterPin, String> {
    AdapterPin::parse(text)
}

/// The release's download of the one asset: a plain transfer of the
/// public asset by its release download URL, the address the workflow's
/// inline step read before this command held the fetch. The three places
/// of that address are the plugin's repository, the pin's tag and the
/// asset name, all three derived as before. `-f` fails the call on an
/// error answer and the retries ride the transfer; the transfer names no
/// credential of any kind, so it works where the environment holds none.
fn download(tag: &str, asset: &str, dir: &Path) -> Result<(), (u8, String)> {
    let url = format!("https://github.com/{PLUGIN_REPO}/releases/download/{tag}/{asset}");
    let status = std::process::Command::new("curl")
        .arg("-fsSL")
        .arg("--retry")
        .arg("5")
        .arg("--retry-all-errors")
        .arg("--retry-delay")
        .arg("5")
        .arg("-o")
        .arg(dir.join(asset))
        .arg(&url)
        .stdout(Stdio::null())
        .status()
        .map_err(|e| (1, format!("cannot run curl: {e}")))?;
    if !status.success() {
        return Err((
            1,
            format!("the transfer brought no {asset} from the release {tag} of {PLUGIN_REPO}"),
        ));
    }
    Ok(())
}

/// The whole package out to `staging`; a file that is not a .tar.gz is
/// refused before any of it is placed.
fn unpack(tgz: &Path, staging: &Path) -> Result<(), (u8, String)> {
    let status = std::process::Command::new("tar")
        .arg("-xzf")
        .arg(tgz)
        .arg("-C")
        .arg(staging)
        .stdout(Stdio::null())
        .status()
        .map_err(|e| (1, format!("cannot run tar: {e}")))?;
    if !status.success() {
        return Err((1, format!("{} is not a .tar.gz", tgz.display())));
    }
    Ok(())
}

/// One directory taken whole. A link or anything else that is neither a
/// file nor a directory is refused: the folder a checkout lands holds
/// plain files.
fn copy_tree(from: &Path, to: &Path) -> Result<(), (u8, String)> {
    fs::create_dir_all(to).map_err(|e| (1, format!("cannot make {}: {e}", to.display())))?;
    let entries =
        fs::read_dir(from).map_err(|e| (1, format!("cannot read {}: {e}", from.display())))?;
    for entry in entries {
        let entry = entry.map_err(|e| (1, format!("cannot read {}: {e}", from.display())))?;
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        let kind = entry
            .file_type()
            .map_err(|e| (1, format!("cannot read {}: {e}", src.display())))?;
        if kind.is_dir() {
            copy_tree(&src, &dst)?;
        } else if kind.is_file() {
            fs::copy(&src, &dst)
                .map_err(|e| (1, format!("cannot write {}: {e}", dst.display())))?;
        } else {
            return Err((
                1,
                format!("{} is neither a file nor a directory", src.display()),
            ));
        }
    }
    Ok(())
}

/// The private place of one run, gone when the fetch ends.
fn work_dir() -> PathBuf {
    std::env::temp_dir().join(format!("tehas-adapter-fetch-{}", std::process::id()))
}

fn holds(bytes: &[u8], want: &str) -> bool {
    sha256_hex(bytes) == want
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = concat!(
        "tag=v2.0.0-alpha.4\n",
        "commit=2c3dfe1023776fcfcb957366cdcebf7828c043cf\n",
        "asset-sha256=89f0a1b3b3f95535a06eb750d93e3e7f92b134c163d2624f870708527b4497b7\n",
        "component-sha256=d7eac87f2aa3290331d33c47d68f648399f22f2fb3b647ee89f62a7cd16979f6\n",
    );

    #[test]
    fn the_pin_gives_the_tag_the_commit_and_the_two_hashes() {
        let pin = parse_pin(GOOD).unwrap();
        assert_eq!(pin.tag, "v2.0.0-alpha.4");
        assert_eq!(pin.commit, "2c3dfe1023776fcfcb957366cdcebf7828c043cf");
        assert_eq!(
            pin.asset,
            "89f0a1b3b3f95535a06eb750d93e3e7f92b134c163d2624f870708527b4497b7"
        );
        assert_eq!(
            pin.component,
            "d7eac87f2aa3290331d33c47d68f648399f22f2fb3b647ee89f62a7cd16979f6"
        );
    }

    #[test]
    fn a_pin_that_is_not_a_pin_is_refused() {
        for bad in [
            "",
            "tag=v2.0.0-alpha.4\n",
            &GOOD[..GOOD.len() - 1],
            &GOOD.replace("tag=v2.0.0-alpha.4", "tag=v2.0"),
            &GOOD.replace("commit=2c", "commit=zz"),
            &GOOD.replace("asset-sha256=8", "asset-sha256=X"),
            &GOOD.replace("component-sha256=d", "component-sha256=D"),
            &format!("{GOOD}extra=1\n"),
        ] {
            assert!(parse_pin(bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn the_package_bears_the_plugin_name_and_the_pinned_tag() {
        let pin = parse_pin(GOOD).unwrap();
        let asset = entry::package_of(PLUGIN, pin.tag.trim_start_matches('v')).1;
        assert_eq!(asset, "github-v2.0.0-alpha.4.plugin.tgz");
    }

    #[test]
    fn the_sum_is_the_hex_of_the_bytes_and_is_held_to_the_pin() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert!(holds(b"abc", &sha256_hex(b"abc")));
        assert!(!holds(b"abd", &sha256_hex(b"abc")));
        assert!(!holds(b"abc", &sha256_hex(b"abc").to_uppercase()));
    }

    #[test]
    fn what_lands_is_the_component_with_its_table_documents_and_kit() {
        let members: Vec<&str> = FILES.iter().map(|(member, _, _)| *member).collect();
        assert_eq!(
            members,
            [COMPONENT_MEMBER, "dist/routes.json", "dist/operations.json"]
        );
        let places: Vec<&str> = FILES.iter().map(|(_, place, _)| *place).collect();
        assert_eq!(
            places,
            [ADAPTER_COMPONENT, ADAPTER_ROUTES, ADAPTER_OPERATIONS]
        );
        for (_, place, shown) in FILES {
            assert!(place.ends_with(shown), "{place} is not shown as {shown}");
        }
        assert_eq!(KIT, "dist/kit/");
        assert_eq!(KIT_LANDED, "kit");
    }

    #[test]
    fn the_kit_of_the_package_lands_beside_the_component_whole() {
        // The staging as the plugin's pack lays the kit: its file and a
        // program under `bin/`, both under the one kit folder of the
        // package (tehas-app/tehas-factory#5586).
        let work = std::env::temp_dir().join(format!("xtask-fetch-kit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&work);
        let staging = work.join("staged");
        fs::create_dir_all(staging.join(KIT).join("bin")).expect("staged");
        fs::write(
            staging.join(KIT).join("kit.json"),
            br#"{"kit":1,"env_prefixes":[]}"#,
        )
        .expect("the kit file");
        fs::write(staging.join(KIT).join("bin").join("forge"), b"#!/bin/sh\n")
            .expect("the program");
        let folder = work.join("libexec").join("adapter");
        assert!(
            land_kit(&staging, &folder).expect("the kit lands"),
            "a kit says so"
        );
        assert!(
            folder.join(KIT_LANDED).join("kit.json").is_file(),
            "the kit file lands"
        );
        assert!(
            folder.join(KIT_LANDED).join("bin").join("forge").is_file(),
            "the program lands under bin"
        );
        // A package without a kit lands nothing and says so.
        let bare = work.join("bare");
        fs::create_dir_all(&bare).expect("bare");
        assert!(
            !land_kit(&bare, &folder).expect("no kit, nothing to land"),
            "no kit, no word"
        );
        let _ = fs::remove_dir_all(&work);
    }
}
