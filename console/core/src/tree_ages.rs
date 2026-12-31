//! How long each tree of an issue has stood on this host, as time that the host was
//! seen running. A tree goes by its age, and no person is asked then, so no wall clock
//! makes one old: a clock that jumps ahead would take every tree at once.
//!
//! The poll alone writes the count, under its own lock. Each poll adds the uptime since
//! the one before it, within one boot, and `most` seconds at the most: a host that was
//! off, a timer that was stopped and a version that knows no count add next to nothing.
//! A folder is counted by its name and its change time, which a rename and a new clone
//! move, so no tree has the count of another. One whose issue is in use begins anew. A
//! count that is lost or cannot be read begins at nothing: each fault keeps a tree
//! longer.

use crate::file::{write_atomic, Temp};
use crate::home::{Home, State};
use crate::issue_folders;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

const DAY: u64 = 86_400;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Count {
    changed: String,
    seconds: u64,
}

/// The counts, by the names of the folders.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ages {
    boot: String,
    uptime: u64,
    trees: BTreeMap<String, Count>,
}

fn changed(path: &Path) -> Option<String> {
    let m = fs::symlink_metadata(path).ok()?;
    Some(format!("{}.{}", m.ctime(), m.ctime_nsec()))
}

fn name(path: &Path) -> Option<String> {
    Some(path.file_name()?.to_str()?.to_string())
}

/// The id of this boot, and the whole seconds since.
fn clock() -> Option<(String, u64)> {
    let boot = fs::read_to_string("/proc/sys/kernel/random/boot_id").ok()?;
    let uptime = fs::read_to_string("/proc/uptime").ok()?;
    let uptime = uptime.split('.').next()?.parse().ok()?;
    Some((boot.trim().to_string(), uptime))
}

impl Ages {
    pub fn read(home: &Path) -> Ages {
        let text = fs::read_to_string(Home::new(home).state(State::TreeAges)).ok();
        text.and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    /// The counts at `uptime` of `boot`. `seen` is each folder there is, with its
    /// change time and whether its issue is in use.
    fn next(&self, boot: &str, uptime: u64, most: u64, seen: &[(String, String, bool)]) -> Ages {
        let since = match self.boot == boot {
            true => uptime.saturating_sub(self.uptime).min(most),
            false => 0,
        };
        let count = |(name, changed, used): &(String, String, bool)| {
            let before = self.trees.get(name).filter(|c| c.changed == *changed);
            let seconds = before.filter(|_| !used).map_or(0, |c| c.seconds + since);
            let changed = changed.clone();
            (name.clone(), Count { changed, seconds })
        };
        Ages {
            boot: boot.to_string(),
            uptime,
            trees: seen.iter().map(count).collect(),
        }
    }

    /// Whether the folder `path` has stood for `days`, by the count and by the wall
    /// clock at `now` as well, which can only make it younger. `at` is the second in its
    /// name.
    pub fn is_old(&self, path: &Path, at: Option<u64>, days: u64, now: i64) -> bool {
        let count = name(path).and_then(|n| self.trees.get(&n));
        let counted = count
            .is_some_and(|c| c.seconds >= days * DAY && changed(path).as_ref() == Some(&c.changed));
        let written = fs::symlink_metadata(path).map(|m| m.mtime()).ok();
        let before = now - (days * DAY) as i64;
        let at = at.map_or(Some(0), |t| i64::try_from(t).ok());
        counted && written.is_some_and(|t| t <= before) && at.is_some_and(|t| t <= before)
    }
}

/// Counts the trees in `works` anew, for the poll, which holds its lock.
pub fn count(home: &Path, works: &Path, most: u64) -> io::Result<()> {
    let (boot, uptime) = clock().ok_or_else(|| io::Error::other("the uptime cannot be read"))?;
    let mut seen = Vec::new();
    for (issue, trees) in issue_folders::trees_in(works)? {
        let lock = Home::new(home).cycle_note(issue, crate::cycle_notes::Note::Lock);
        let probe = crate::lock::probe(&lock);
        let used = !matches!(probe, crate::lock::Probe::Free | crate::lock::Probe::Absent);
        for tree in &trees {
            // A cycle uses the workspace, and no tree that was set aside.
            let used = used && !issue_folders::is_aside(tree);
            let named = name(tree).zip(changed(tree));
            seen.extend(named.map(|(name, changed)| (name, changed, used)));
        }
    }
    write(home, &Ages::read(home).next(&boot, uptime, most, &seen))
}

fn write(home: &Path, ages: &Ages) -> io::Result<()> {
    let text = serde_json::to_vec(ages)?;
    let file = Home::new(home).state(State::TreeAges);
    write_atomic(&file, &text, 0o600, &Temp::Predictable)
}

/// For tests: every tree in `works` has stood for `seconds` as it is now.
pub fn stood_for(home: &Path, works: &Path, seconds: u64) {
    let all = issue_folders::trees_in(works).expect("the trees are listed");
    let trees = all.iter().flat_map(|(_, trees)| trees);
    let count = |t: &std::path::PathBuf| {
        let changed = changed(t)?;
        Some((name(t)?, Count { changed, seconds }))
    };
    let (boot, uptime) = clock().expect("this host has an uptime");
    let trees = trees.filter_map(count).collect();
    let ages = Ages {
        boot,
        uptime,
        trees,
    };
    write(home, &ages).expect("the count is written");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;

    fn seen(all: &[(&str, &str, bool)]) -> Vec<(String, String, bool)> {
        let own = |(n, c, u): &(&str, &str, bool)| (n.to_string(), c.to_string(), *u);
        all.iter().map(own).collect()
    }

    fn seconds(ages: &Ages, name: &str) -> u64 {
        ages.trees[name].seconds
    }

    #[test]
    fn only_time_that_the_host_was_seen_running_counts() {
        let w = seen(&[("w-7", "a", false), ("w-7.before-retry.5", "b", false)]);
        let first = Ages::default().next("one", 1000, 240, &w);
        assert_eq!(seconds(&first, "w-7"), 0);
        let then = first.next("one", 1100, 240, &w);
        assert_eq!(seconds(&then, "w-7"), 100);
        // A week without a poll is no week that anybody saw.
        let gap = then.next("one", 700_000, 240, &w);
        assert_eq!(seconds(&gap, "w-7"), 340);
        let boot = gap.next("two", 800_000, 240, &w);
        assert_eq!(seconds(&boot, "w-7"), 340);
        assert_eq!(seconds(&boot.next("two", 800_050, 240, &w), "w-7"), 390);
        // The uptime of one boot does not go back; one that does adds nothing.
        assert_eq!(seconds(&boot.next("two", 5, 240, &w), "w-7"), 340);
    }

    #[test]
    fn the_clock_is_the_boot_and_the_uptime_of_this_host() {
        let uptime = || {
            let text = fs::read_to_string("/proc/uptime").unwrap();
            text.split('.').next().unwrap().parse::<u64>().unwrap()
        };
        let before = uptime();
        let (boot, now) = clock().unwrap();
        assert!(before <= now && now <= uptime());
        let id = fs::read_to_string("/proc/sys/kernel/random/boot_id").unwrap();
        assert_eq!(boot, id.trim());
    }

    #[test]
    fn a_tree_in_use_or_of_another_change_time_begins_anew_and_one_gone_is_forgotten() {
        let of = |a, b| seen(&[("w-7", a, b), ("w-7.before-retry.5", "b", false)]);
        let first = Ages::default().next("one", 0, 240, &of("a", false));
        let then = first.next("one", 200, 240, &of("a", false));
        let used = then.next("one", 300, 240, &of("a", true));
        assert_eq!(seconds(&used, "w-7"), 0);
        assert_eq!(seconds(&used, "w-7.before-retry.5"), 300);
        let other = then.next("one", 300, 240, &of("c", false));
        assert_eq!(seconds(&other, "w-7"), 0);
        assert!(then.next("one", 300, 240, &[]).trees.is_empty());
    }

    #[test]
    fn a_folder_is_old_by_the_count_and_by_the_wall_clock_and_as_itself() {
        let d = TestDir::new("tree-ages");
        fs::create_dir_all(Home::new(d.path()).state_dir()).unwrap();
        let works = d.join("work");
        let tree = works.join("w-7.before-retry.5");
        fs::create_dir_all(&tree).unwrap();
        let now = crate::time::now();
        let later = now + 8 * DAY as i64;
        let old = |now| Ages::read(d.path()).is_old(&tree, Some(5), 7, now);
        // The clock alone, a year ahead, makes nothing old.
        assert!(!old(now + 365 * DAY as i64));
        stood_for(d.path(), &works, 7 * DAY - 1);
        assert!(!old(later));
        stood_for(d.path(), &works, 7 * DAY);
        assert!(old(later));
        assert!(!old(now), "the wall clock says that it is of today");
        let written = fs::symlink_metadata(&tree).unwrap().mtime();
        assert!(!old(written + 7 * DAY as i64 - 1));
        assert!(old(written + 7 * DAY as i64));
        let ages = Ages::read(d.path());
        assert!(!ages.is_old(&tree, Some(later as u64 + 9), 7, later));
        assert!(!ages.is_old(&tree, Some(u64::MAX), 7, later));
        // Another folder under the same name.
        fs::remove_dir(&tree).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        fs::create_dir(&tree).unwrap();
        assert!(!old(later));
        fs::write(Home::new(d.path()).state(State::TreeAges), "no count").unwrap();
        assert_eq!(Ages::read(d.path()), Ages::default());
    }

    #[test]
    fn the_poll_counts_and_a_held_lock_begins_the_workspace_anew() {
        let d = TestDir::new("tree-ages-poll");
        let works = d.join("work");
        for name in ["w-7", "w-7.before-retry.5"] {
            fs::create_dir_all(works.join(name)).unwrap();
        }
        fs::create_dir_all(Home::new(d.path()).cycles_dir()).unwrap();
        stood_for(d.path(), &works, 500);
        count(d.path(), &works, 0).unwrap();
        assert_eq!(seconds(&Ages::read(d.path()), "w-7"), 500);
        let lock = Home::new(d.path()).cycle_note(7, crate::cycle_notes::Note::Lock);
        let _held = crate::lock::try_lock(&lock).unwrap().unwrap();
        count(d.path(), &works, 0).unwrap();
        let ages = Ages::read(d.path());
        assert_eq!(seconds(&ages, "w-7"), 0);
        assert_eq!(seconds(&ages, "w-7.before-retry.5"), 500);
    }
}
