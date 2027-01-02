//! A factory's four folders for the tests of this interface, with keys.

use super::log_places::LogPlaces;
use super::respond::Factory;
use super::told::AccessLog;
use crate::snapshot::FILE;
use crate::tools::{no_links, Dirs};
use serde_json::json;
use std::fmt::Display;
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

/// The file of the one log of issue 7's run.
pub(super) const ERR: &str = "work-7-261021-100000.jsonl.err";

/// Issue 7 has a stopped run with an empty log, and no other issue has one.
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
        let run = json!({"id": "work-7-1792485967", "kind": "work", "issue": 7,
            "started": iso(now() - 600), "outcome": "parked", "lastStep": "develop",
            "logs": [{"word": "err", "name": ERR, "bytes": 0}]});
        std::fs::write(dirs.logs.join(ERR), "").unwrap();
        let keys = ReadFolder::of(&home);
        let world = World {
            root,
            factory: Factory {
                dirs,
                keys,
                logs: LogPlaces::default(),
                access: AccessLog::of(|_, _, _| true),
            },
        };
        world.put_runs(30, &iso(now()), &[run]);
        world
    }

    /// The snapshot of the runs of these days, written `at`, has these lines.
    pub(super) fn put_runs(&self, days: u32, at: &str, runs: &[impl Display]) {
        let head = json!({"api": 1, "days": days, "generatedAt": at, "sessions": SESSIONS_SHAPE});
        let lines: String = runs.iter().map(|run| format!("{run}\n")).collect();
        let file = self.factory.dirs.sessions.join(FILE);
        std::fs::write(file, format!("{head}\n{lines}")).unwrap();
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
