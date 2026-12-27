//! The push probe: while a push fault stands no cycle and no refresh starts, so
//! the poll starts a check of the push that belongs to no issue
//! (`tehasbot push-probe`, console/cycle/src/push_probe.rs) and says how the
//! last one ended. The poll never holds the cycle token
//! and reads no answer but its exit status: the probe itself takes the fault
//! off or writes it fresh.

use super::Writer;
use crate::read::host::held;
use tehas_core::exit;
use tehas_core::home::{Home, State};
use tehas_core::sandbox::PUSH_PROBE;

/// The script the unit runs: the probe's exit status kept, and a poll asked for
/// when the push works. After any other end the timer's poll goes on, or a host
/// that cannot ask would poll without end.
const SCRIPT: &str = r#"log=$1 rc=$2 again=$3; shift 3; "$@" >"$log" 2>&1; r=$?; echo "$r" >"$rc.new" && mv "$rc.new" "$rc"; [ "$r" != 0 ] || : >"$again""#;

/// The most a probe may take: the token, a clone of one commit and the push
/// check of TEHAS_PREFLIGHT_WAIT, 300 s by default.
const BOUND: &str = "RuntimeMaxSec=1800";

impl Writer {
    /// How the last push probe ended, said once.
    pub fn push_probe_said(&self) -> Option<String> {
        let home = Home::new(&self.home);
        let rc = home.state(State::PushProbeRc);
        let text = std::fs::read_to_string(&rc).ok()?;
        let _ = std::fs::remove_file(&rc);
        let log = self.probe_log();
        Some(match text.trim().parse::<u8>() {
            Ok(exit::OK) => "push probe: the sandbox can push".into(),
            Ok(exit::NO) => format!("push probe: the sandbox cannot push, see {log}"),
            _ => format!(
                "WARN: the sandbox could not be asked whether it can push, see {log}: the push fault stays and the next poll asks again"
            ),
        })
    }

    fn probe_log(&self) -> String {
        self.home
            .join("logs/dispatch-push-probe.log")
            .to_string_lossy()
            .into_owned()
    }

    /// Start a push probe, unless one runs.
    pub fn push_probe(&self) -> String {
        let home = Home::new(&self.home);
        if held(&home.state(State::PushProbeLock))
            || self.unit_runs(&format!("{PUSH_PROBE}.service"))
        {
            return "push probe: one runs".into();
        }
        let s = |x: State| home.state(x).to_string_lossy().into_owned();
        let bot = self
            .home
            .join("bin/tehasbot")
            .to_string_lossy()
            .into_owned();
        let cmd = vec![
            "/bin/bash".into(),
            "-c".into(),
            SCRIPT.into(),
            "push-probe".into(),
            self.probe_log(),
            s(State::PushProbeRc),
            s(State::DispatchAgain),
            bot.clone(),
            "push-probe".into(),
        ];
        // A probe that is killed outright cannot remove its container and tree.
        let after = format!("ExecStopPost=-\"{bot}\" push-probe --clean");
        if self.transient(PUSH_PROBE, &[BOUND, &after], cmd) {
            format!("push probe: asking the sandbox whether it can push, as {PUSH_PROBE}.service")
        } else {
            format!("WARN: the sandbox could not be asked whether it can push: {PUSH_PROBE}.service did not start")
        }
    }
}
