//! The run's files, in memory: a map from run path to bytes, where a
//! directory is any path a file sits under and every root is one. The
//! narrow view holds under `/product` too: a left-out path is refused.

use std::collections::BTreeSet;

use super::{missing, Fake};
use crate::bindings::tehas::plugin::fs::{Entry, FileStat, Kind};
use crate::bindings::tehas::plugin::types::Error;
use crate::grant::{refused, Root, RunPath};
use crate::port::Fs;

impl Fake {
    /// Refuses a `/product` path the narrow view leaves out.
    fn in_view(&self, path: &RunPath) -> Result<(), Error> {
        match path.root() {
            Root::Product(rel) if self.history.left_out(rel.parts()) => {
                Err(refused(format!("{path} is left out")))
            }
            _ => Ok(()),
        }
    }

    fn is_dir(&self, path: &RunPath) -> bool {
        let root = match path.root() {
            Root::Product(rel) | Root::Out(rel) | Root::Work(rel) | Root::State(rel) => {
                rel.parts().is_empty()
            }
            Root::Feed(name) => name.is_none(),
            Root::Live(live) => live.is_none(),
            Root::Given(given) => given.is_none(),
        };
        let below = format!("{path}/");
        root || self.files.keys().any(|f| f.starts_with(&below))
    }

    /// The kind of a path that is there.
    fn kind(&self, path: &str) -> Kind {
        if self.links.contains(path) {
            Kind::Other
        } else if self.files.contains_key(path) {
            Kind::File
        } else {
            Kind::Dir
        }
    }

    /// Whether a path under `/product` is in the narrow view, by its text.
    fn shown(&self, path: &str) -> bool {
        RunPath::parse(path).is_ok_and(|p| self.in_view(&p).is_ok())
    }
}

impl Fs for Fake {
    fn read(&mut self, path: &RunPath) -> Result<Vec<u8>, Error> {
        self.failing("fs.read")?;
        self.in_view(path)?;
        match self.files.get(path.as_str()) {
            Some(data) => Ok(data.clone()),
            None if self.is_dir(path) => Err(refused(format!("{path} is a directory"))),
            None => Err(missing(format!("no file {path}"))),
        }
    }

    fn list(&mut self, path: &RunPath, recursive: bool) -> Result<Vec<Entry>, Error> {
        self.failing("fs.list")?;
        self.in_view(path)?;
        if self.files.contains_key(path.as_str()) {
            return Err(refused(format!("{path} is not a directory")));
        }
        if !self.is_dir(path) {
            return Err(missing(format!("no directory {path}")));
        }
        let below = format!("{path}/");
        let mut found = BTreeSet::new();
        for under in self.files.keys().chain(&self.links) {
            let Some(rest) = under.strip_prefix(&below) else {
                continue;
            };
            let parts: Vec<&str> = rest.split('/').collect();
            let depth = if recursive { parts.len() } else { 1 };
            for n in 1..=depth {
                let entry = format!("{below}{}", parts[..n].join("/"));
                // A link is listed, never what is behind it.
                let link = self.links.contains(&entry);
                found.insert(entry);
                if link {
                    break;
                }
            }
        }
        Ok(found
            .into_iter()
            .filter(|p| self.shown(p))
            .map(|p| Entry {
                kind: self.kind(&p),
                path: p,
            })
            .collect())
    }

    fn stat(&mut self, path: &RunPath) -> Result<FileStat, Error> {
        self.failing("fs.stat")?;
        self.in_view(path)?;
        let stat = |kind, size: usize| FileStat {
            kind,
            size: size as f64,
            mtime_ms: 0.0,
        };
        match self.files.get(path.as_str()) {
            Some(data) => Ok(stat(Kind::File, data.len())),
            None if self.is_dir(path) => Ok(stat(Kind::Dir, 0)),
            None => Err(missing(format!("no file {path}"))),
        }
    }

    fn write(&mut self, path: &RunPath, data: Vec<u8>) -> Result<(), Error> {
        self.failing("fs.write")?;
        if data.len() > self.write_cap {
            return Err(Error::TooLarge(format!(
                "{path}: {} bytes is over the cap of {}",
                data.len(),
                self.write_cap
            )));
        }
        if self.is_dir(path) {
            return Err(refused(format!("{path} is a directory")));
        }
        self.files.insert(path.as_str().to_string(), data);
        self.writes.push(path.as_str().to_string());
        Ok(())
    }

    fn remove(&mut self, path: &RunPath) -> Result<(), Error> {
        self.failing("fs.remove")?;
        if self.files.remove(path.as_str()).is_some() {
            self.writes.push(path.as_str().to_string());
            Ok(())
        } else if self.is_dir(path) {
            Err(refused(format!("{path} is a directory")))
        } else {
            Err(missing(format!("no file {path}")))
        }
    }

    fn is_link(&mut self, path: &RunPath) -> Result<bool, Error> {
        Ok(self.links.contains(path.as_str()))
    }
}
