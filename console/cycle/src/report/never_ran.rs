//! What a park says of a start tehas work refused before its runner ran.

use super::{iso, re};
use crate::facts::{Facts, File};
use crate::prepare::Refused;
use tehas_core::driver::Driver;

/// The words of the park of such a start.
pub(super) struct NeverRan {
    pub(super) text: String,
    /// Tehas's own word for the refusal, empty for none.
    pub(super) reason: &'static str,
    /// The line above the choices of the question, empty for the usual one.
    pub(super) lead: String,
}

/// Whether the start was refused because the files a plugin filed changed.
pub(super) fn files_changed(f: &Facts) -> bool {
    f.rc == 4 && matches!(f.file(crate::gives::FILES_CHANGED), File::Text(_))
}

/// The words for `f`, whose start `refused` says why tehas work's check
/// stopped, where it left word. A refresh rests on the approval of its pull
/// request: `rests_on` is who gave that and when.
pub(super) fn words(
    f: &Facts,
    refused: Option<&Refused>,
    rests_on: (&str, &str),
    runner_rc: i64,
    log_where: &str,
) -> NeverRan {
    let (base_by, base_at) = rests_on;
    let (mut by, mut epoch) = (f.start_by.clone(), f.approval_at.clone());
    match f.start_how.as_str() {
        "refresh" => {
            by = base_by.to_string();
            epoch = base_at.to_string();
        }
        "outage-retry" => epoch.clear(),
        _ => {}
    }
    if !re(r"^[A-Za-z0-9-]{1,39}$", &by) {
        by.clear();
    }
    let at = epoch.parse::<i64>().ok().map(iso).unwrap_or_default();
    let said = if !by.is_empty() && !at.is_empty() {
        format!(" @{by} approved this start at {at}; tehas keeps no record of an approval that started nothing, so a fresh `tehas:ready` asks for another start.")
    } else if !by.is_empty() {
        format!(" @{by} approved this start; tehas keeps no record of an approval that started nothing, so a fresh `tehas:ready` asks for another start.")
    } else {
        " No approval of this start is recorded on this host: a fresh `tehas:ready` is needed."
            .to_string()
    };
    let mut text = format!("Tehas started no cycle: tehas work refused the start before its runner ran (runner exit {runner_rc}). It refuses one, for example, when the issue changed after its approval, when the approval or the issue cannot be read, or when an image or file the issue links cannot be given to the cycle. Nothing of it ran: no workspace, no container, no step, no usage.{said} The comment before this one names it; {log_where}.");
    let (mut reason, mut lead) = ("", String::new());
    if f.rc != 4 && refused.is_some_and(|r| r.fault) {
        // Tehas passed what work-lean never takes: no image and no
        // label fixes that, so the park asks for neither. Its reason is
        // no lean refusal, so a Retry is not held for the label.
        let said = refused.map_or("", |r| r.said.as_str());
        let verb = Driver::Lean.verb();
        text = format!("Tehas started no cycle: this start's driver is `lean`, and tehas gave `{verb}` what it never takes (runner exit {runner_rc}). This is a fault in tehas, not in the issue or the sandbox image. It does not run classic in its place, and nothing of it ran. {said} Update tehas to a release that fixes it, then retry; {log_where}.");
    } else if f.rc != 4 {
        let lacks = refused.map_or("The log names what the image lacks.", |r| r.said.as_str());
        // Under a lean default taking `tehas:lean` off changes nothing:
        // `tehas:classic` is what runs classic.
        let (how, step) = if f.driver_default == Driver::Lean {
            let classic = Driver::Classic.label();
            (
                format!("apply `{classic}`"),
                format!("apply `{classic}` to"),
            )
        } else {
            let lean = Driver::Lean.label();
            (format!("take `{lean}` off"), format!("take `{lean}` off"))
        };
        text = format!("Tehas started no cycle: this start's driver is `lean`, and the sandbox image cannot run it as this start asks (runner exit {runner_rc}). It does not run classic in its place, and nothing of it ran. {lacks} To keep it on lean, rebuild the sandbox image on a pi-rukas that supports this, then apply `tehas:ready` again. To run it on classic instead, which changes its driver, {how}, then retry; {log_where}.");
        reason = tehas_core::question::LEAN_REFUSED;
        lead = format!(
            "To run it on classic instead, {step} this issue, then reply with one of the choices."
        );
    } else if files_changed(f) {
        reason = crate::gives::FILES_CHANGED;
    }
    NeverRan { text, reason, lead }
}
