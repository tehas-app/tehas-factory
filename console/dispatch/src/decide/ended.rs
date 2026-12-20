//! What a poll says of a cycle that ended and could not tell its issue: the
//! words come from the end on record alone.

use super::Action;
use crate::snapshot::Ended;
use serde_json::json;
use tehas_core::question::{park_offers, q_render, Kind};

/// The end, in one sentence, and where it was read.
pub(super) fn said(e: &Ended, host: &str) -> String {
    let word = |w: &str| if w.is_empty() { "unknown" } else { w }.to_string();
    let mut how = format!(
        "status `{}`, last step `{}`",
        word(&e.status),
        word(&e.step)
    );
    if let Some(rc) = e.rc {
        how += &format!(", exit {rc}");
    }
    if !e.cap.is_empty() {
        how += &format!(", cap `{}`", e.cap);
    }
    if e.signalled {
        how += ", stopped by a signal";
    }
    format!("Tehas cycle ended: {how}. It did not finish its report on this issue, so this is from its record on `{host}`.")
}

/// The question of a park on record that was never asked. The text is made of
/// the record alone, so the next poll makes the same one again.
pub(super) fn ask(n: u64, first: String, said: &str, comments: bool) -> Action {
    let out = json!({"text": said, "retry": true, "comments": comments});
    let offers: Vec<&str> = park_offers(true, comments)
        .iter()
        .map(|c| c.word())
        .collect();
    Action::ParkAsk {
        issue: n,
        first,
        body: q_render(Kind::Park, n, 1, &out, ""),
        offers: offers.join(","),
    }
}
