//! The files a plugin's runs left under `~/tehas/plugins/<name>/` that the
//! gate reads (docs/specs/2026-11-21-plugins.md, "Runs"), and what
//! `tehas plugin` reads of the state store's `plugin_runs`.
//!
//! - `view/`: the last good refresh's files, with `view/_tehas/commit` the
//!   plugin's commit it ran at.
//! - `hooks/<pr>.verdict.json`: a hook's end, its verdict read.

use super::prepare;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use tehas_core::grammar::commit_id;

/// `view/`: the files of the last good refresh, which the gate serves.
pub fn view(home: &Path, name: &str) -> PathBuf {
    prepare::dir(home, name).join("view")
}

/// `_tehas/commit` in a view: the plugin's commit the refresh that made it
/// ran at, put in with the view's rename. The gate serves no path of `/_`.
pub fn view_commit(view: &Path) -> PathBuf {
    view.join("_tehas").join("commit")
}

/// The commit `view/` was made at, if it says one.
pub fn view_made_at(home: &Path, name: &str) -> Option<String> {
    let text = std::fs::read_to_string(view_commit(&view(home, name))).ok()?;
    let c = text.trim();
    commit_id(c).then(|| c.to_string())
}

/// After `tehas update` read the plugin at `pin`: a view not made at the
/// pin goes. `was` is the commit of the state before.
pub fn forget_view(home: &Path, name: &str, was: Option<&str>, pin: &str) -> std::io::Result<bool> {
    let view = view(home, name);
    let there = std::fs::symlink_metadata(&view).is_ok();
    let stale = was != Some(pin) || (there && view_made_at(home, name).as_deref() != Some(pin));
    if !stale || !there {
        return Ok(false);
    }
    std::fs::remove_dir_all(&view)?;
    Ok(true)
}

/// The end of the hook on `pr`, which the gate's page of it reads.
pub fn verdict(home: &Path, name: &str, pr: u64) -> PathBuf {
    prepare::dir(home, name)
        .join("hooks")
        .join(format!("{pr}.verdict.json"))
}

/// The newest run of `runs` (the store's `plugin-runs --no-calls`, newest
/// first) and the tokens of the runs that started at or after `since`.
pub fn last_and_today(runs: &[Value], since: i64) -> (Option<Value>, u64) {
    let last = runs.first().map(|r| {
        json!({
            "kind": r["kind"],
            "trigger": r["trigger"],
            "start": r["start"],
            "end": r["end"],
            "result": r["result"],
            "tokens": r["tokens"],
        })
    });
    let today = runs
        .iter()
        .filter(|r| r["start"].as_i64().is_some_and(|s| s >= since))
        .filter_map(|r| r["tokens"].as_u64())
        .sum();
    (last, today)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_run_and_the_tokens_of_today() {
        let runs = [
            json!({"kind": "refresh", "trigger": "timer", "start": 200, "end": 260, "result": "done", "tokens": 30, "by": "timer"}),
            json!({"kind": "hook", "trigger": "cycle", "start": 150, "end": null, "result": null, "tokens": 5}),
            json!({"kind": "refresh", "trigger": "host", "start": 50, "end": 60, "result": "failed", "tokens": 100}),
        ];
        let (last, today) = last_and_today(&runs, 100);
        assert_eq!(
            last,
            Some(
                json!({"kind": "refresh", "trigger": "timer", "start": 200, "end": 260, "result": "done", "tokens": 30})
            )
        );
        assert_eq!(today, 35);
        assert_eq!(last_and_today(&[], 0), (None, 0));
    }
}
