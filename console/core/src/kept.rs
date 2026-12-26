//! The files the factory keeps under `~/.config/tehas`, each with what it
//! holds. One table: who writes a file there takes its name from here, and
//! the mask (mask.rs) hides the values of the files that hold a secret.
//!
//! The folder is also the instance directory of a host that names no other,
//! so `instance.env`, `models.json` and `sandbox.Dockerfile` can stand in
//! it. An instance directory elsewhere, one the file `instance-dir` or
//! TEHAS_INSTANCE_DIR names, is not looked in from here.
//!
//! A path of the folder is had from a [`Folder`] and a row, and from nothing
//! else: the folder's name is private to this module, and a `Folder` joins no
//! name. [`Folder::bare_path`] gives the folder itself, to make it or to judge its
//! owner, and the law of the table (kept/tests.rs) counts who asks for it.
//!
//! No row stands for a copy in progress, and the mask reads none. A writer
//! makes one beside its file and renames it into place, the file's name with
//! `.new` behind it, or `env.new`, `instance.new`, `models.new`,
//! `adapter-app.pem.new`, `instance.env.<hex>.new` and
//! `.instance.env.<pid>.<n>.check`. A write that was killed leaves its copy
//! behind.

use std::path::{Path, PathBuf};

/// The folder under a home. Not public: a path in it is a `Folder`'s to give.
const DIR: &str = ".config/tehas";

/// What a file holds, as the mask is to know it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// One secret, the whole text of the file.
    Value,
    /// Lines of `NAME=value` a shell sources. Those whose names say they are
    /// secret are, by the rule of the environment
    /// (`crate::secret::secret_name`); the others are ordinary settings.
    Lines,
    /// The providers of models.json, some with a key written out.
    Models,
    /// A private key, known by the shape of its block, not by its value.
    Block,
    /// No secret, and why not.
    Nothing(&'static str),
}

/// One file of the folder. Made in this module alone, so a file with no row
/// has no `Kept` to be named by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    name: &'static str,
    holds: Holds,
}

impl Kept {
    const fn new(name: &'static str, holds: Holds) -> Kept {
        Kept { name, holds }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn holds(&self) -> Holds {
        self.holds
    }

    /// The file in `dir`: the folder, or an instance directory.
    pub fn within(&self, dir: &Path) -> PathBuf {
        dir.join(self.name)
    }

    /// The file in the folder of a home.
    pub fn of_home(&self, home: &Path) -> PathBuf {
        Folder::of_home(home).file(*self)
    }
}

/// A folder the files of the table stand in: the factory's own, or the one an
/// instance's settings are in, which can be the same. It gives the path of a
/// row's file and joins no other name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder(PathBuf);

impl Folder {
    /// The factory's own, under a home. No home is the root, never the
    /// directory the program happens to run in.
    pub fn of_home(home: &Path) -> Folder {
        if home.as_os_str().is_empty() {
            return Folder(Path::new("/").join(DIR));
        }
        Folder(home.join(DIR))
    }

    /// The directory of an instance, by its path.
    pub fn instance(dir: impl Into<PathBuf>) -> Folder {
        Folder(dir.into())
    }

    /// The path of a row's file.
    pub fn file(&self, file: Kept) -> PathBuf {
        file.within(&self.0)
    }

    /// The folder itself: to make it, to judge who owns it, to say where it
    /// is. A name joined onto it has no row, so each source that asks for it
    /// is written down in the law of the table.
    pub fn bare_path(&self) -> &Path {
        &self.0
    }
}

pub const ENV: Kept = Kept::new("env", Holds::Lines);
pub const PRIVATE_ENV: Kept = Kept::new("private.env", Holds::Lines);
pub const INSTANCE_ENV: Kept = Kept::new("instance.env", Holds::Lines);
pub const MODELS: Kept = Kept::new("models.json", Holds::Models);
pub const CLIENT_SECRET: Kept = Kept::new("adapter-app.client-secret", Holds::Value);
pub const APP_KEY: Kept = Kept::new("adapter-app.pem", Holds::Block);
pub const DEPLOY_KEY: Kept = Kept::new("deploy_key", Holds::Block);
pub const CLIENT_ID: Kept = Kept::new(
    "adapter-app.client-id",
    Holds::Nothing("the public name of the app's client, in the address of every sign-in"),
);
pub const ADAPTER_SOCK: Kept = Kept::new(
    "adapter-sock.env",
    Holds::Nothing("bootstrap.sh writes one line, the path of a folder"),
);
pub const INSTANCE_DIR: Kept = Kept::new(
    "instance-dir",
    Holds::Nothing("one line, the path of a folder"),
);
pub const NEW_APP_PAGE: Kept = Kept::new(
    "new-app.html",
    Holds::Nothing("the app's manifest and the state of one run, worth nothing after it"),
);
pub const SANDBOX: Kept = Kept::new(
    "sandbox.Dockerfile",
    Holds::Nothing("a person's build file, copied into the image as it is"),
);
pub const DEPLOY_KEY_PUBLIC: Kept = Kept::new(
    "deploy_key.pub",
    Holds::Nothing("the public half of the deploy key"),
);

pub const PI_SETTINGS: Kept = Kept::new(
    "settings.json",
    Holds::Nothing("the instance's settings of Pi, copied to the host's Pi as they are"),
);
pub const VOUCHED: Kept = Kept::new(
    "vouched.json",
    Holds::Nothing("the names and sums of the plugins an industry vouches for"),
);
pub const ANNEXES: Kept = Kept::new(
    "annexes",
    Holds::Nothing("a folder of plugins and the public keys they are signed with"),
);

/// The names of 2.1. They are written out here and not read from the carry
/// table: a file of an old name can hold a secret that is still valid after
/// the factory has stopped reading it.
pub const OLD_CLIENT_SECRET: Kept = Kept::new("github-app.client-secret", Holds::Value);
pub const OLD_APP_KEY: Kept = Kept::new("github-app.pem", Holds::Block);
pub const OLD_CLIENT_ID: Kept = Kept::new("github-app.client-id", CLIENT_ID.holds);

/// Every file of the folder.
pub const FILES: [Kept; 19] = [
    ENV,
    PRIVATE_ENV,
    INSTANCE_ENV,
    MODELS,
    CLIENT_SECRET,
    OLD_CLIENT_SECRET,
    APP_KEY,
    OLD_APP_KEY,
    DEPLOY_KEY,
    CLIENT_ID,
    OLD_CLIENT_ID,
    ADAPTER_SOCK,
    INSTANCE_DIR,
    NEW_APP_PAGE,
    SANDBOX,
    DEPLOY_KEY_PUBLIC,
    PI_SETTINGS,
    VOUCHED,
    ANNEXES,
];

/// The row of a file by its name.
pub fn known(name: &str) -> Option<Kept> {
    FILES.into_iter().find(|file| file.name == name)
}

#[cfg(test)]
mod tests;
