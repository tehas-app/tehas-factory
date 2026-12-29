//! A factory's four folders for the tests of this interface, with keys.

use super::respond::Factory;
use crate::snapshot::FILE;
use crate::tools::{no_links, Dirs};
use serde_json::json;
use std::path::Path;
use std::time::Duration;
use tehas_core::home::Home;
use tehas_core::read_folder::ReadFolder;
use tehas_core::read_keys::{self, Right};
use tehas_core::snapshot::SESSIONS_SHAPE;
use tehas_core::testdir::TestDir;
use tehas_core::time::{iso, now};

pub(super) struct World {
    pub(super) root: TestDir,
    pub(super) factory: Factory,
}

/// Issue 7 has a stopped run, and no other issue has one.
impl World {
    pub(super) fn new(name: &str) -> World {
        let root = TestDir::new(&format!("read-{name}"));
        let home = Home::new(root.path());
        let dirs = Dirs {
            live: home.live_dir(),
            sessions: root.join("mcp"),
            logs: root.join("logs"),
            links: no_links,
        };
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        for (from, to) in [("live", &dirs.live), ("logs", &dirs.logs)] {
            std::fs::create_dir_all(to).unwrap();
            for file in std::fs::read_dir(fixtures.join(from)).unwrap() {
                let file = file.unwrap();
                std::fs::copy(file.path(), to.join(file.file_name())).unwrap();
            }
        }
        std::fs::create_dir(&dirs.sessions).unwrap();
        let head =
            json!({"api": 1, "days": 30, "generatedAt": iso(now()), "sessions": SESSIONS_SHAPE});
        let run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7,
            "started": iso(now() - 600), "outcome": "parked", "lastStep": "develop"});
        std::fs::write(dirs.sessions.join(FILE), format!("{head}\n{run}\n")).unwrap();
        let keys = ReadFolder::of(&home);
        World {
            root,
            factory: Factory { dirs, keys },
        }
    }

    /// A new key with these rights that ends at `ends`. Its id is of `n`.
    pub(super) fn key_until(&self, n: u8, rights: &[Right], ends: i64) -> String {
        let (item, key) = read_keys::make([n; 4], [n; 32], "reader", rights, (0, ends)).unwrap();
        let locked = self.factory.keys.lock(Duration::from_secs(5)).unwrap();
        let mut store = read_keys::load(&self.factory.keys)
            .unwrap()
            .unwrap_or_default();
        store.items.push(item);
        read_keys::save(&locked, &mut store).unwrap();
        key
    }

    pub(super) fn key(&self, n: u8, rights: &[Right]) -> String {
        self.key_until(n, rights, now() + 86_400)
    }

    /// The key whose id is of `n` is taken out.
    pub(super) fn remove(&self, n: u8) {
        let locked = self.factory.keys.lock(Duration::from_secs(5)).unwrap();
        let mut store = read_keys::load(&self.factory.keys).unwrap().unwrap();
        let id = format!("{n:02x}").repeat(4);
        store.items.retain(|i| i.key().is_none_or(|k| k.id != id));
        read_keys::save(&locked, &mut store).unwrap();
    }
}

/// The head of a request for `address` with `key`.
pub(super) fn get(address: &str, key: &str) -> String {
    format!("GET {address} HTTP/1.1\r\nHost: tehas-read\r\nAuthorization: Bearer {key}")
}
