//! The workspace a cycle left: the sentence on it and what is tidied.

use super::Action;
use crate::facts::Facts;

/// Where the workspace is kept, as a sentence with no full stop.
pub(super) fn kept(f: &Facts) -> String {
    let mut kept_at = if f.workdir_dir {
        f.workdir.clone()
    } else if f.before_retry_dir {
        format!("{}.before-retry", f.workdir)
    } else {
        String::new()
    };
    if !f.home.is_empty() {
        if let Some(rest) = kept_at.strip_prefix(&format!("{}/", f.home)) {
            kept_at = format!("~/{rest}");
        }
    }
    if kept_at.is_empty() {
        "This cycle left no workspace on this host".to_string()
    } else {
        format!("The workspace is kept at `{kept_at}`")
    }
}

/// The workspace removed, or the warning where its directory is not one tehas
/// work marked.
pub(super) fn tidy(f: &Facts) -> Action {
    let parent = f
        .workdir
        .rsplit_once('/')
        .map(|(p, _)| p.to_string())
        .unwrap_or_default();
    // A cycle that ran elsewhere has no workspace here to remove or warn of.
    Action::Tidy {
        remove: if f.workspaces_marked {
            vec![f.workdir.clone(), format!("{}.before-retry", f.workdir)]
        } else {
            vec![]
        },
        warn: if f.workspaces_marked || f.workdir.is_empty() {
            String::new()
        } else {
            format!(
                "WARN: {parent} is not marked by tehas work, leaving the workspace {}",
                f.workdir
            )
        },
    }
}
