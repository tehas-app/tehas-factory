//! Industry's vouched set as it reaches this factory (2.2, "The embedded
//! standing"; tehas-app/tehas-factory#4479): `vouched.json` in the
//! instance folder, which industry writes with the push it writes the
//! instance's other files with, as the factory's account, mode 600. That
//! push is the whole trust: nothing in the file is trusted beyond its
//! owner and its mode, and its shape is held to the format by the
//! blessing source, which refuses it whole on any fault.
//!
//! The file is refused unless it is a regular file this account owns,
//! held by one link and writable by neither its group nor others, so no
//! other account can write it. A link in its place is refused, never
//! followed, and a hard link to another file of the account is refused,
//! so the file cannot be swapped for one another account writes. No file,
//! or a refused one, leaves nothing vouched: no plugin stands embedded.

use std::fs;
use std::io::{ErrorKind, Read};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use tehas_core::kept;
use tehas_core::plugin::state::Refusal;
use tehas_core::plugin::vetted::Blessing;

/// The most bytes read; the blessing source refuses a set over its own
/// bound, so one byte past it is enough to be refused.
const READ_MAX: u64 = (1 << 20) + 1;

/// The bytes of `<instance>/vouched.json`, None when there is none, or why
/// the file is refused. `uid` is this account's; with no uid known no
/// file is ours.
fn read(instance: &Path, uid: Option<u32>) -> Result<Option<Vec<u8>>, String> {
    let path = kept::VOUCHED.within(instance);
    let shown = path.display();
    // No link is followed, and a pipe in the file's place does not hold
    // the read open: what is judged is what is read.
    let file = match fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(&path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) if e.raw_os_error() == Some(libc::ELOOP) => {
            return Err(format!("{shown} is a link, and only a file is read"))
        }
        Err(e) => return Err(format!("{shown} cannot be read: {e}")),
    };
    let meta = file
        .metadata()
        .map_err(|e| format!("{shown} cannot be read: {e}"))?;
    if !meta.is_file() {
        return Err(format!("{shown} is not a regular file"));
    }
    let mode = meta.mode() & 0o7777;
    if uid != Some(meta.uid()) {
        return Err(format!("{shown} is not owned by this account"));
    }
    if mode & 0o002 != 0 {
        return Err(format!("{shown} is writable by everyone (chmod o-w)"));
    }
    if mode & 0o020 != 0 {
        return Err(format!("{shown} is writable by its group (chmod g-w)"));
    }
    if !super::one_link(meta.nlink()) {
        return Err(format!(
            "{shown} is hard linked ({} links), and only a file of one link is read",
            meta.nlink()
        ));
    }
    let mut bytes = Vec::new();
    file.take(READ_MAX)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{shown} cannot be read: {e}"))?;
    Ok(Some(bytes))
}

/// The blessing source `named`, the release's named list, with industry's
/// vouched set as the instance folder holds it, and the finding `tehas
/// update` says when the file is refused. No file vouches for nothing and
/// says nothing; a refused file vouches for nothing and says why. The
/// named list is kept either way.
pub(super) fn held(
    instance: &Path,
    named: &Blessing,
    uid: Option<u32>,
) -> (Blessing, Option<String>) {
    let refused = |why: String| {
        (
            named.clone(),
            Some(format!(
                "plugins: the vouched set is refused, so no plugin stands embedded: {}",
                Refusal::of(why)
            )),
        )
    };
    match read(instance, uid) {
        Ok(None) => (named.clone(), None),
        Ok(Some(bytes)) => match named.with_vouched(&bytes) {
            Ok(b) => (b, None),
            Err(why) => refused(why),
        },
        Err(why) => refused(why),
    }
}

#[cfg(test)]
mod tests;
