//! Supervision of the operator's crash loop (docs/specs/
//! 2026-11-25-plugins-operator-floating.md, part 1.2: a crash loop alerts
//! the factory's owners and leaves core running). The detection is the
//! core's `plugin::supervise`: it reads what systemd reports of the unit
//! the instance's bootstrap made from `host/plugins/tehas-op.service`.
//! This module raises the alert: the text is the gate module's own
//! [`tehas_core::plugin::gate::crash_loop`], the message goes through the
//! machinery of [`crate::host_message`] as one item of level `alert`
//! under a standing id, replaced on each raise and taken away when
//! systemd reports the unit no longer in the loop. `tehasbot health` runs
//! the step: an alert is the factory's word to keep, not a fault of the
//! report, and core runs on whatever the read answers.
//!
//! The same step reads the running processes of the adapter host and of the
//! operator ([`tehas_core::plugin::fences`]) and keeps a second standing
//! alert while a protection of their units is not in force on one.

use std::env;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use tehas_core::features;
use tehas_core::plugin::fences::{self, Cure, Look, Seen};
use tehas_core::plugin::gate::{self, Held};
use tehas_core::plugin::supervise as detection;
use tehas_core::settings::load;

use crate::host_message::{self, Asked, Message};

/// The id the crash loop alert stands under, one item replaced on each
/// raise and gone when the loop is over.
pub const CRASH_LOOP_ID: &str = "plugin-operator-crash-loop";
/// The id of the alert over the plugin units, and its one line, by who mends
/// it: root's step, or a person at the host. The messages of a home are
/// served, so neither says which unit it is or what was seen: `tehas
/// adapter check` does, on the host. Behind an upstream that check ends 78
/// also when all is well, so there both send to the units' state and journal.
pub const UNITS_ID: &str = "plugin-units";
const UNITS_TEXT: &str = "The plugin units of this host need root's step again: \
    sudo ./bootstrap.sh plugins <user>. `tehas adapter check` says why.";
const HOST_TEXT: &str = "The plugin units of this host need a person to look at the host: \
    `tehas adapter check` says why.";
const UNITS_TEXT_UPSTREAM: &str = "The plugin units of this host need root's step again: \
    sudo ./bootstrap.sh plugins <user>. The state and the journal of the \
    units tehas-* say why.";
const HOST_TEXT_UPSTREAM: &str =
    "The plugin units of this host need a person to look at the host: \
    the state and the journal of the units tehas-* say why.";
/// The setting naming the instance directory, the one `lib/config.sh`
/// loads: the record of that path names the unit to ask systemd about.
const INSTANCE_DIR_ENV: &str = "TEHAS_INSTANCE_DIR";
pub(crate) use tehas_core::plugin::supervise::RECORDS;

/// The step against given places: where the instance records stand, which
/// reader of systemd to ask, the issues gates hold for want of an answer,
/// and the time the message is stamped with. True when the alert was
/// written. It touches nothing but the host messages, and no answer stops
/// a run: with no record of the instance, or no answer from systemd,
/// nothing is raised and what stands stands on.
pub fn supervise(
    home: &Path,
    instance: &Path,
    records: &Path,
    systemd: &Path,
    held: &Held,
    now: i64,
) -> bool {
    let Some(unit) = tehas_core::plugin::unit::op_unit(records, instance) else {
        return false;
    };
    let Some(report) = detection::unit_status(systemd, &unit) else {
        return false;
    };
    if !detection::crash_loop_at(&report) {
        // Out of the loop: the standing alert is taken away, and no
        // other message of the factory is touched.
        let _ = host_message::run(home, Asked::Clear(CRASH_LOOP_ID.to_string()), now);
        return false;
    }
    // The text goes through the machinery's own reading of a text before
    // it is asked for: what a home cannot keep is never written, so no
    // text raises nothing and what stands stands on, and no text of any
    // shape poisons the book every raise and clear of this home reads.
    let Some(text) = host_message::text_of(&gate::crash_loop(held.issues())) else {
        return false;
    };
    let message = Message {
        id: CRASH_LOOP_ID.to_string(),
        level: "alert".to_string(),
        text,
        link: None,
        at: String::new(),
    };
    host_message::run(home, Asked::Set(message), now) == 0
}

/// The step as `tehasbot health` runs it: the instance directory is the
/// setting of that name, the records are where the instance's bootstrap
/// wrote them, and the reader of systemd is the one the health report
/// itself asks. The tracker it quotes is the gate's kept book, written by
/// the poll: what the polls held for want of an answer stands there, and
/// a book that does not read names no issue.
pub fn from_env(home: &Path, systemd: &Path, records: &Path, now: i64) {
    step(home, systemd, records, &|name| env::var_os(name), now);
}

/// [`from_env`] over the variables `get` gives.
fn step(
    home: &Path,
    systemd: &Path,
    records: &Path,
    get: &dyn Fn(&str) -> Option<OsString>,
    now: i64,
) {
    let text = |name: &str| {
        get(name)
            .and_then(|v| v.into_string().ok())
            .unwrap_or_default()
    };
    let Some(instance) = get(INSTANCE_DIR_ENV) else {
        return;
    };
    let instance = PathBuf::from(instance);
    from_book(home, &instance, records, systemd, now);
    let looks = fences::looks(records, &instance, systemd, Path::new(fences::PROC));
    let place = Place {
        container: fences::in_container_in(get),
        upstream: load::names_upstream(&text("TEHAS_ADAPTER_UPSTREAM")),
    };
    keep_units(home, &looks, features::on_in("plugins", &text), place, now);
}

/// What the alert over the plugin units asks of the host: whether it is a
/// container, and whether the instance goes through an upstream.
#[derive(Clone, Copy)]
struct Place {
    container: bool,
    upstream: bool,
}

/// The standing alert over the protections of the plugin units: written
/// while one is seen missing, and taken away once none is and every unit
/// answered, a unit with no process among them, since it has nothing to
/// protect. Where one did not answer, what stands stands on. True when the
/// alert was written.
fn keep_units(home: &Path, looks: &[Look], plugins: bool, place: Place, now: i64) -> bool {
    let cures: Vec<Cure> = looks
        .iter()
        .filter_map(|l| l.seen.cure(plugins, place.container))
        .collect();
    if cures.is_empty() {
        if !looks.is_empty() && looks.iter().all(|l| l.seen != Seen::NoAnswer) {
            let _ = host_message::run(home, Asked::Clear(UNITS_ID.to_string()), now);
        }
        return false;
    }
    let message = Message {
        id: UNITS_ID.to_string(),
        level: "alert".to_string(),
        text: match (cures.contains(&Cure::RootsStep), place.upstream) {
            (true, false) => UNITS_TEXT,
            (false, false) => HOST_TEXT,
            (true, true) => UNITS_TEXT_UPSTREAM,
            (false, true) => HOST_TEXT_UPSTREAM,
        }
        .to_string(),
        link: None,
        at: String::new(),
    };
    host_message::run(home, Asked::Set(message), now) == 0
}

/// The step of one instance, with the issues the gate's kept book holds.
fn from_book(home: &Path, instance: &Path, records: &Path, systemd: &Path, now: i64) {
    let (held, _) = gate::read_book_file(home);
    supervise(home, instance, records, systemd, &held, now);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use tehas_core::home::{Home, State};
    use tehas_core::testdir::TestDir;
    use tehas_core::testing::SYSTEMCTL_BIN;

    /// The time every message of a law is stamped with.
    const NOW: i64 = 1_789_000_000;

    /// An executable that echoes its report, the way systemd answers a
    /// `show` of the unit.
    fn stub(dir: &Path, name: &str, body: &str) -> PathBuf {
        let file = dir.join(name);
        fs::write(&file, format!("#!/bin/sh\n{body}\n")).expect("the stub stands");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).expect("the stub runs");
        file
    }

    /// A container whose instance names no upstream.
    const DIRECT: Place = Place {
        container: true,
        upstream: false,
    };

    /// What systemd says of a unit in the loop, at the unit's own limit.
    const IN_LOOP: &str = "ActiveState=failed\nResult=exit-code\nNRestarts=5\nStartLimitBurst=5\n";
    /// What systemd says of a unit that is simply not there.
    const NOT_LOOP: &str = "ActiveState=active\nResult=success\nNRestarts=0\nStartLimitBurst=5\n";

    struct World {
        home: TestDir,
        // The scratch place the instance directory and the records stand
        // in: its drop takes them, so it is held until the law ends.
        _keep: TestDir,
        records: PathBuf,
        instance: PathBuf,
    }

    fn world() -> World {
        let home = TestDir::new("supervise");
        let keep = TestDir::new("supervise-instance");
        let instance = keep.path().join("srv/a");
        fs::create_dir_all(&instance).expect("the instance directory");
        let records = keep.path().join("instances");
        fs::create_dir_all(&records).expect("the records directory");
        fs::write(
            records.join("0a1b2c3d"),
            format!("{}\n", instance.display()),
        )
        .expect("the record of the instance");
        World {
            home,
            _keep: keep,
            records,
            instance,
        }
    }

    /// The variables of one law, given to the step alone: the environment
    /// is the whole process's, and the laws beside this one change it.
    fn given<'a>(set: &'a [(&str, &OsStr)]) -> impl Fn(&str) -> Option<OsString> + 'a {
        |name| {
            let (_, value) = set.iter().find(|(n, _)| *n == name)?;
            Some(value.to_os_string())
        }
    }

    /// The messages standing in the home, read with the machinery's own
    /// reader.
    fn messages(home: &Path) -> Vec<Message> {
        let file = Home::new(home).state(State::HostMessages);
        match fs::read_to_string(&file) {
            Ok(text) => host_message::parse(&text).expect("a list of messages"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => panic!("the messages do not read: {e}"),
        }
    }

    fn held(issues: &[u64]) -> Held {
        let mut held = Held::default();
        for issue in issues {
            held.hold(*issue);
        }
        held
    }

    /// The alert over the plugin units: it stands while a protection is
    /// seen missing, and goes when all are seen again or the unit has no
    /// process. No answer changes nothing.
    #[test]
    fn a_missing_protection_keeps_the_alert_until_it_is_mended_or_nothing_runs() {
        let w = world();
        let home = w.home.path();
        let looks = |ad: Seen, op: Seen| {
            [("tehas-ad", ad), ("tehas-op", op)].map(|(name, seen)| Look {
                unit: format!("{name}-0a1b2c3d.service"),
                seen,
                mounts: None,
            })
        };
        let missing = |named| Seen::Missing {
            names: vec!["NoNewPrivileges", "PrivateNetwork"],
            named,
        };
        let keep_units =
            |home: &Path, looks: &[Look], now| keep_units(home, looks, true, DIRECT, now);
        // Nothing runs: nothing is said.
        let none = looks(Seen::NotRunning, Seen::NotRunning);
        assert!(!keep_units(home, &none, NOW));
        assert!(messages(home).is_empty());
        for after in [Seen::Held, Seen::NotRunning] {
            // Missing, beside a unit that holds or gave no answer.
            for ad in [Seen::Held, Seen::NoAnswer] {
                assert!(keep_units(home, &looks(ad, missing(false)), NOW));
            }
            let list = messages(home);
            assert_eq!(list.len(), 1, "one message: {list:?}");
            assert_eq!(
                (
                    list[0].id.as_str(),
                    list[0].level.as_str(),
                    list[0].text.as_str()
                ),
                (UNITS_ID, "alert", UNITS_TEXT)
            );
            // No answer lowers nothing; mended, or not running, it goes.
            assert!(!keep_units(home, &looks(Seen::Held, Seen::NoAnswer), NOW));
            assert!(!keep_units(home, &[], NOW));
            assert_eq!(messages(home), list, "what stands stands on");
            assert!(!keep_units(home, &looks(Seen::Held, after), NOW));
            assert!(messages(home).is_empty(), "the alert is gone");
        }
        // What root's step cannot mend asks for no step of root's.
        for seen in [missing(true), Seen::Stopped { named: true }] {
            assert!(keep_units(home, &looks(Seen::Held, seen), NOW));
            assert_eq!(messages(home)[0].text, HOST_TEXT);
        }
        // An adapter host that is down is one, with plugins off too.
        let refused = looks(Seen::Refused, Seen::NotRunning);
        assert!(super::keep_units(home, &refused, false, DIRECT, NOW));
        assert_eq!(messages(home)[0].text, UNITS_TEXT);
        // An operator that did not start is no alert where plugins are off.
        let stopped = looks(Seen::Held, Seen::Stopped { named: true });
        assert!(!super::keep_units(home, &stopped, false, DIRECT, NOW));
        assert!(messages(home).is_empty());
    }

    /// `tehasbot health` keeps the alert through the call it makes: an
    /// operator that ended at its start raises it.
    #[test]
    fn the_health_step_itself_keeps_the_alert_over_the_plugin_units() {
        let w = world();
        let ask = stub(
            w.home.path(),
            SYSTEMCTL_BIN,
            "case \"$*\" in *MainPID*) echo MainPID=0; echo ExecMainStatus=77 ;; *) exit 1 ;; esac",
        );
        let set = [
            (INSTANCE_DIR_ENV, w.instance.as_os_str()),
            ("TEHAS_PLUGIN", OsStr::new("on")),
        ];
        step(w.home.path(), &ask, &w.records, &given(&set), NOW);
        let list = messages(w.home.path());
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(
            (list[0].id.as_str(), list[0].level.as_str()),
            (UNITS_ID, "alert")
        );
    }

    /// The step asks whether this host is a container: root's step is asked
    /// for an adapter host whose mounts were refused in one alone.
    #[test]
    fn the_health_step_asks_for_roots_step_after_refused_mounts_in_a_container_alone() {
        let w = world();
        let ask = stub(
            w.home.path(),
            SYSTEMCTL_BIN,
            "case \"$*\" in *tehas-ad-*) echo MainPID=0; echo ExecMainStatus=226 ;; *) exit 1 ;; esac",
        );
        let run = w.home.path().join("boot");
        fs::create_dir_all(run.join("systemd")).expect("the run folder");
        let set = [
            (INSTANCE_DIR_ENV, w.instance.as_os_str()),
            ("BOOTSTRAP_RUN", run.as_os_str()),
        ];
        for text in [HOST_TEXT, UNITS_TEXT] {
            step(w.home.path(), &ask, &w.records, &given(&set), NOW);
            assert_eq!(messages(w.home.path())[0].text, text);
            fs::write(run.join("systemd/container"), "lxc\n").expect("the mark");
        }
        // Behind an upstream the check's status says nothing, so neither
        // text sends there.
        for (value, text) in [
            ("https://adapter.example.org", UNITS_TEXT_UPSTREAM),
            ("direct", UNITS_TEXT),
        ] {
            let set = [
                set[0],
                set[1],
                ("TEHAS_ADAPTER_UPSTREAM", OsStr::new(value)),
            ];
            step(w.home.path(), &ask, &w.records, &given(&set), NOW);
            assert_eq!(messages(w.home.path())[0].text, text, "{value}");
        }
    }

    /// The step takes its settings from the environment of its process: a
    /// second run of this program has one of its own, so no other law sees it.
    #[test]
    fn the_health_step_reads_the_environment_of_its_process() {
        const CHILD: &str = "SUPERVISE_TEST_CHILD";
        const LAW: &str = "supervise::tests::the_health_step_reads_the_environment_of_its_process";
        if let Some(home) = env::var_os(CHILD) {
            let home = PathBuf::from(home);
            let records = env::current_dir().expect("the records directory");
            from_env(&home, &home.join(SYSTEMCTL_BIN), &records, NOW);
            return;
        }
        let w = world();
        stub(
            w.home.path(),
            SYSTEMCTL_BIN,
            "case \"$*\" in *MainPID*) echo MainPID=0; echo ExecMainStatus=226 ;; *) exit 1 ;; esac",
        );
        let run = w.home.path().join("boot");
        fs::create_dir_all(run.join("systemd")).expect("the run folder");
        fs::write(run.join("systemd/container"), "lxc\n").expect("the mark");
        let done = std::process::Command::new(env::current_exe().expect("this program"))
            .args([LAW, "--exact"])
            .current_dir(&w.records)
            .env(CHILD, w.home.path())
            .env(INSTANCE_DIR_ENV, &w.instance)
            .env("BOOTSTRAP_RUN", &run)
            .env("TEHAS_ADAPTER_UPSTREAM", "https://adapter.example.org")
            .output()
            .expect("the second run");
        assert!(done.status.success(), "{done:?}");
        assert_eq!(messages(w.home.path())[0].text, UNITS_TEXT_UPSTREAM);
    }

    /// The messages of a home are served, in the health file among others.
    /// What the alert puts there asks for root's step and names neither a
    /// unit, its program nor a protection: `tehas adapter check` says
    /// that, on the host.
    #[test]
    fn the_served_words_of_the_alert_name_no_program_and_no_protection() {
        let w = world();
        let home = w.home.path();
        let all = [(false, false), (true, false), (false, true), (true, true)];
        let served = all.map(|(named, upstream)| {
            let look = Look {
                unit: "tehas-op-0a1b2c3d.service".to_string(),
                seen: Seen::Missing {
                    names: vec!["NoNewPrivileges", "PrivateNetwork"],
                    named,
                },
                mounts: Some(vec!["ProtectProc"]),
            };
            let place = Place {
                container: true,
                upstream,
            };
            assert!(keep_units(home, &[look], true, place, NOW));
            host_message::json(&messages(home)).to_lowercase()
        });
        assert!(served[0].contains("root's step"), "{}", served[0]);
        assert!(!served[1].contains("root's step"), "{}", served[1]);
        assert!(served[2].contains("root's step"), "{}", served[2]);
        assert!(!served[3].contains("root's step"), "{}", served[3]);
        for (at, words) in served.iter().enumerate() {
            assert_eq!(words.contains("adapter check"), at < 2, "{words}");
            assert_eq!(words.contains("journal"), at >= 2, "{words}");
        }
        let served = served.concat();
        for word in [
            "tehas-ad",
            "tehas-op",
            "tehas-af",
            "operator",
            "adapter host",
            "privilege",
            "network",
            "protect",
            "fence",
            "force",
            "container",
            "nesting",
            "missing",
            "without",
            "0a1b2c3d",
        ] {
            assert!(!served.contains(word), "{word}: {served}");
        }
    }

    /// The law of part 1.2: on a detected crash loop the step writes a
    /// host message of level alert that names each held issue once, in
    /// order, and says core runs on.
    #[test]
    fn a_detected_crash_loop_raises_the_alert_naming_each_held_issue() {
        let w = world();
        let ask = stub(
            w.home.path(),
            SYSTEMCTL_BIN,
            &format!("printf '%s' '{IN_LOOP}'"),
        );
        let raised = supervise(
            w.home.path(),
            &w.instance,
            &w.records,
            &ask,
            &held(&[40, 12, 40, 3]),
            NOW,
        );
        assert!(raised, "the loop was detected and the alert raised");
        let list = messages(w.home.path());
        assert_eq!(list.len(), 1, "one message: {list:?}");
        let m = &list[0];
        assert_eq!(m.id, CRASH_LOOP_ID);
        assert_eq!(m.level, "alert", "the owners are alerted, not warned");
        assert_eq!(m.at, tehas_core::time::iso(NOW));
        assert_eq!(m.text, gate::crash_loop(&[40, 12, 40, 3]));
        assert!(
            m.text.contains("Gates hold #40, #12, #3 until"),
            "each issue named once, in the order first held: {}",
            m.text
        );
        assert!(m.text.contains("core runs on"), "core runs on: {}", m.text);
    }

    /// The alert goes through the host message machinery's own reading of
    /// a text: what the home cannot keep is never written, so no text of
    /// any length can poison the book every other raise and clear of this
    /// home reads. Nothing stands in its place: the step raised nothing.
    #[test]
    fn an_alert_too_long_for_a_kept_text_raises_nothing() {
        let w = world();
        let ask = stub(
            w.home.path(),
            SYSTEMCTL_BIN,
            &format!("printf '%s' '{IN_LOOP}'"),
        );
        // Seven-digit issues, enough of them that the text of the alert
        // passes the two hundred characters a kept text holds.
        let many: Vec<u64> = (1_000_000..1_000_030).collect();
        assert!(
            gate::crash_loop(&many).chars().count() > 200,
            "the law tests a text the home cannot keep"
        );
        let raised = supervise(
            w.home.path(),
            &w.instance,
            &w.records,
            &ask,
            &held(&many),
            NOW,
        );
        assert!(!raised, "a text too long for the home raises nothing");
        assert!(
            messages(w.home.path()).is_empty(),
            "the book of the home was not written: {:?}",
            messages(w.home.path())
        );
    }

    /// Raising again replaces the one item where it stands; the list
    /// never grows past it.
    #[test]
    fn a_second_raise_replaces_the_one_message() {
        let w = world();
        let ask = stub(
            w.home.path(),
            SYSTEMCTL_BIN,
            &format!("printf '%s' '{IN_LOOP}'"),
        );
        assert!(supervise(
            w.home.path(),
            &w.instance,
            &w.records,
            &ask,
            &held(&[7]),
            NOW
        ));
        assert!(supervise(
            w.home.path(),
            &w.instance,
            &w.records,
            &ask,
            &held(&[8, 9]),
            NOW + 60
        ));
        let list = messages(w.home.path());
        assert_eq!(list.len(), 1, "still one message: {list:?}");
        assert_eq!(list[0].text, gate::crash_loop(&[8, 9]));
        assert_eq!(list[0].at, tehas_core::time::iso(NOW + 60));
    }

    /// When systemd reports the unit out of the loop, the alert goes.
    #[test]
    fn a_unit_out_of_the_loop_takes_the_alert_away() {
        let w = world();
        let looped = stub(
            w.home.path(),
            &format!("{SYSTEMCTL_BIN}-loop"),
            &format!("printf '%s' '{IN_LOOP}'"),
        );
        assert!(supervise(
            w.home.path(),
            &w.instance,
            &w.records,
            &looped,
            &held(&[]),
            NOW
        ));
        let well = stub(
            w.home.path(),
            &format!("{SYSTEMCTL_BIN}-well"),
            &format!("printf '%s' '{NOT_LOOP}'"),
        );
        assert!(!supervise(
            w.home.path(),
            &w.instance,
            &w.records,
            &well,
            &held(&[]),
            NOW + 60
        ));
        assert!(messages(w.home.path()).is_empty(), "the alert is gone");
    }

    /// No answer from systemd raises nothing and lowers nothing: the
    /// alert stands until systemd says otherwise, as no answer is never
    /// an allow.
    #[test]
    fn no_answer_from_systemd_raises_nothing_and_keeps_what_stands() {
        let w = world();
        let looped = stub(
            w.home.path(),
            &format!("{SYSTEMCTL_BIN}-loop"),
            &format!("printf '%s' '{IN_LOOP}'"),
        );
        supervise(
            w.home.path(),
            &w.instance,
            &w.records,
            &looped,
            &held(&[3]),
            NOW,
        );
        let silent = stub(w.home.path(), &format!("{SYSTEMCTL_BIN}-silent"), "exit 1");
        assert!(
            !supervise(
                w.home.path(),
                &w.instance,
                &w.records,
                &silent,
                &held(&[3]),
                NOW + 60
            ),
            "no answer raises nothing"
        );
        let list = messages(w.home.path());
        assert_eq!(list.len(), 1, "the alert of the loop stands: {list:?}");
    }

    /// Nothing is supervised without a record of the instance: an
    /// instance without the plugin part has no unit to ask about.
    #[test]
    fn no_record_of_the_instance_raises_nothing() {
        let w = world();
        fs::remove_file(w.records.join("0a1b2c3d")).expect("the record goes");
        let ask = stub(
            w.home.path(),
            SYSTEMCTL_BIN,
            &format!("printf '%s' '{IN_LOOP}'"),
        );
        assert!(
            !supervise(
                w.home.path(),
                &w.instance,
                &w.records,
                &ask,
                &held(&[3]),
                NOW
            ),
            "no unit, no loop to raise"
        );
        assert!(messages(w.home.path()).is_empty(), "nothing was written");
    }

    /// The health step reads the gate's kept book: the alert of a detected
    /// crash loop names the issues the kept book holds, once, in the
    /// order the book keeps them.
    #[test]
    fn the_health_step_names_the_kept_held_issues_in_the_crash_loop_alert() {
        let w = world();
        let ask = stub(
            w.home.path(),
            SYSTEMCTL_BIN,
            &format!("printf '%s' '{IN_LOOP}'"),
        );
        let entries = vec![
            gate::HeldEntry {
                issue: 40,
                plugin: "guard".to_string(),
                text: "plugin guard unavailable: the plugin operator is not running".to_string(),
                lifted: false,
            },
            gate::HeldEntry {
                issue: 12,
                plugin: "other".to_string(),
                text: "plugin other unavailable: no answer in the gate's time".to_string(),
                lifted: false,
            },
            gate::HeldEntry {
                issue: 3,
                plugin: "guard".to_string(),
                text: "plugin guard unavailable: the plugin operator is not running".to_string(),
                lifted: false,
            },
        ];
        gate::write_book(w.home.path(), &entries).expect("the kept book is there");
        let set = [(INSTANCE_DIR_ENV, w.instance.as_os_str())];
        step(w.home.path(), &ask, &w.records, &given(&set), NOW);
        let list = messages(w.home.path());
        assert_eq!(list.len(), 1, "the loop raised one alert: {list:?}");
        assert!(
            list[0].text.contains("Gates hold #40, #12, #3 until"),
            "the kept issues are named, in the book's order: {}",
            list[0].text
        );
    }

    /// An unreadable book raises the empty alert only: the loop is said,
    /// and no issue is named of a book that does not read.
    #[test]
    fn an_unreadable_book_raises_the_empty_alert_only() {
        let w = world();
        let ask = stub(
            w.home.path(),
            SYSTEMCTL_BIN,
            &format!("printf '%s' '{IN_LOOP}'"),
        );
        let book = Home::new(w.home.path()).state(State::GateHeld);
        fs::create_dir_all(book.parent().expect("the state directory"))
            .expect("the state directory");
        fs::write(&book, b"{\"held\": [{\"issue\": 40").expect("a torn book stands");
        from_book(w.home.path(), &w.instance, &w.records, &ask, NOW);
        let list = messages(w.home.path());
        assert_eq!(list.len(), 1, "the loop is raised: {list:?}");
        assert!(
            list[0].text.ends_with("No gate holds an issue."),
            "no issue is named of a book that does not read: {}",
            list[0].text
        );
    }

    /// A tracker nothing holds raises the empty alert: the loop is said,
    /// and no issue is named.
    #[test]
    fn the_empty_tracker_names_no_issue() {
        let w = world();
        let ask = stub(
            w.home.path(),
            SYSTEMCTL_BIN,
            &format!("printf '%s' '{IN_LOOP}'"),
        );
        assert!(supervise(
            w.home.path(),
            &w.instance,
            &w.records,
            &ask,
            &held(&[]),
            NOW
        ));
        let list = messages(w.home.path());
        assert_eq!(list.len(), 1, "the loop is raised: {list:?}");
        assert!(
            list[0].text.ends_with("No gate holds an issue."),
            "{}",
            list[0].text
        );
    }
}
