//! The released package as the vet reads it: the plugin's `.tgz` taken in
//! whole, checked to the pin's `asset-sha256` before any of it is read,
//! and unpacked only into a place of its own under the system's temp
//! directory, never over the tree. The members come back by name, the
//! way `tar` lists them, so the derivation sees the package and nothing
//! of the checkout.

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

/// The manifest's member, the one the derivation reads the most from.
pub const MANIFEST: &str = "tehas-plugin.json";

/// Where the package holds its route table.
pub const ROUTES: &str = "dist/routes.json";

/// Where the package holds its persisted documents.
pub const OPERATIONS: &str = "dist/operations.json";

/// The folder of the kit, when the package carries one: the plugin's
/// pack lays the kit under `dist/`, beside the table and the component,
/// so the vet and the fetch read this one constant for it
/// (tehas-app/tehas-factory#5586).
pub const KIT: &str = "dist/kit/";

/// Where the package holds its components.
pub const WASM: &str = "dist/wasm/";

/// The package as read: each regular file by its member name, in byte
/// order of the names. A member that is not a plain file, or whose name
/// walks out of the package, refuses the whole read.
#[derive(Debug)]
pub struct Asset {
    /// The raw bytes, kept so the pin's `asset-sha256` can be named and
    /// the hash told twice: the file's and the pin's.
    pub bytes: Vec<u8>,
    /// The members, by name.
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Asset {
    /// One member, if the package carries it.
    pub fn get(&self, name: &str) -> Option<&[u8]> {
        self.files.get(name).map(Vec::as_slice)
    }

    /// Each member under a folder, by name.
    pub fn under(&self, folder: &str) -> Vec<(&String, &Vec<u8>)> {
        self.files
            .iter()
            .filter(|(name, _)| name.starts_with(folder))
            .collect()
    }

    /// The `dist/` files, as [`tehas_core::plugin::dist::sha256`] takes
    /// them: by path and bytes, the paths the plugin's release wrote.
    pub fn dist_files(&self) -> Vec<(String, Vec<u8>)> {
        self.files
            .iter()
            .filter(|(name, _)| name.starts_with("dist/"))
            .map(|(name, bytes)| (name.clone(), bytes.clone()))
            .collect()
    }

    /// The kit files with the kit folder taken off their names, empty
    /// when the package carries no kit.
    pub fn kit_files(&self) -> Vec<(String, Vec<u8>)> {
        self.files
            .iter()
            .filter(|(name, _)| name.starts_with(KIT))
            .map(|(name, bytes)| (name[KIT.len()..].to_string(), bytes.clone()))
            .collect()
    }
}

/// The base package, from fetched bytes, checked to its pin's asset
/// hash before any member is taken out. The base of a comparison arrives
/// by the fetch, not by the tree.
pub fn from_bytes(bytes: &[u8], want: &str) -> Result<Asset, (u8, String)> {
    if sha256_hex(bytes) != want {
        return Err((
            2,
            format!(
                "the fetched package is {}, not its pin's {}",
                sha256_hex(bytes),
                want
            ),
        ));
    }
    let work = work_dir();
    let done = unpack_and_read(bytes, &work);
    let _ = fs::remove_dir_all(&work);
    Ok(Asset {
        bytes: bytes.to_vec(),
        files: done?,
    })
}

/// Read the package at `path` and check it to the pin's asset hash before
/// any member is taken out. The first refusal is the why: a missing file
/// or a package that is no `.tar.gz` says so; a package that is not the
/// pin's own names both hashes.
pub fn read(path: &Path, want: &str) -> Result<Asset, (u8, String)> {
    let bytes =
        fs::read(path).map_err(|e| (78, format!("{} cannot be read: {e}", path.display())))?;
    if sha256_hex(&bytes) != want {
        return Err((
            2,
            format!(
                "{} is {}, not the pin's {}",
                path.file_name().unwrap_or_default().to_string_lossy(),
                sha256_hex(&bytes),
                want
            ),
        ));
    }
    let work = work_dir();
    let done = unpack_and_read(&bytes, &work);
    let _ = fs::remove_dir_all(&work);
    Ok(Asset {
        bytes,
        files: done?,
    })
}

/// The whole package out to a place of its own, every plain file read
/// back by its member name. Nothing of it lands over the tree.
fn unpack_and_read(bytes: &[u8], work: &Path) -> Result<BTreeMap<String, Vec<u8>>, (u8, String)> {
    fs::create_dir_all(work).map_err(|e| (78, format!("cannot make {}: {e}", work.display())))?;
    let tgz = work.join("package.tgz");
    fs::write(&tgz, bytes).map_err(|e| (78, format!("cannot write the package: {e}")))?;
    let staged = work.join("staged");
    fs::create_dir_all(&staged)
        .map_err(|e| (78, format!("cannot make {}: {e}", staged.display())))?;
    let status = std::process::Command::new("tar")
        .arg("-xzf")
        .arg(&tgz)
        .arg("-C")
        .arg(&staged)
        .arg("--no-same-owner")
        .stdout(Stdio::null())
        .status()
        .map_err(|e| (78, format!("cannot run tar: {e}")))?;
    if !status.success() {
        return Err((2, "the package is no .tar.gz".to_string()));
    }
    let mut files = BTreeMap::new();
    walk(&staged, Path::new(""), &mut files)
        .map_err(|(code, why)| (code, format!("the package: {why}")))?;
    if files.is_empty() {
        return Err((2, "the package carries no files".to_string()));
    }
    Ok(files)
}

/// One directory taken whole; links and anything else that is neither a
/// file nor a directory refuse the package.
fn walk(dir: &Path, rel: &Path, files: &mut BTreeMap<String, Vec<u8>>) -> Result<(), (u8, String)> {
    for entry in
        fs::read_dir(dir).map_err(|e| (78, format!("cannot read {}: {e}", dir.display())))?
    {
        let entry = entry.map_err(|e| (78, format!("cannot read {}: {e}", dir.display())))?;
        let kind = entry
            .file_type()
            .map_err(|e| (78, format!("cannot read {}: {e}", entry.path().display())))?;
        let at = rel.join(entry.file_name());
        if kind.is_dir() {
            walk(&entry.path(), &at, files)?;
        } else if kind.is_file() {
            let name = at.to_string_lossy().to_string();
            if name
                .split('/')
                .any(|s| s.is_empty() || s == "." || s == "..")
            {
                return Err((2, format!("{name} walks out of the package")));
            }
            let bytes =
                fs::read(entry.path()).map_err(|e| (78, format!("cannot read {name}: {e}")))?;
            files.insert(name, bytes);
        } else {
            return Err((
                2,
                format!(
                    "{} is neither a file nor a directory",
                    entry.path().display()
                ),
            ));
        }
    }
    Ok(())
}

/// The private place of one run, gone when the read ends.
fn work_dir() -> PathBuf {
    std::env::temp_dir().join(format!("tehas-adapter-vet-{}", std::process::id()))
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
