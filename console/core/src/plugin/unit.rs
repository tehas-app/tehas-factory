//! The units the instance's bootstrap makes, and where they stand. The
//! record under `<etc>/tehas/instances` whose first line is the
//! instance directory's path carries the instance's id in its name: the
//! eight lower case hex digits of the sha256 of that path, as the
//! bootstrap cut them. Each unit of the instance stands beside them,
//! under `<etc>/systemd/system`, by one of these names: the adapter
//! host's `tehas-ad-<id>.service` and the operator's
//! `tehas-op-<id>.service`. `BOOTSTRAP_ETC` names the `etc`, as
//! install.sh and bootstrap.sh read it; unset or empty is `/etc`. The
//! decision of what the account still owes of the part a plugins run
//! writes lives here, in [`adapter_unit_owed`], beside the names.

use std::path::{Path, PathBuf};

/// The prefix of the adapter host's unit name, as the instance's
/// bootstrap installs it: `tehas-ad-<id>.service`.
const AD_PREFIX: &str = "tehas-ad-";
/// The prefix of the operator's unit name, as the same run installs it:
/// `tehas-op-<id>.service`.
const OP_PREFIX: &str = "tehas-op-";
/// The prefix of the unit of the adapter host's fetch-only run, as the same
/// run installs it: `tehas-af-<id>.service`.
const AF_PREFIX: &str = "tehas-af-";
/// The drop in the same run writes beside each of the three services, in
/// the folder `<unit>.d`.
const DROP_IN: &str = "zzzz-tehas.conf";
/// How the second line begins of a drop in that bootstrap.sh wrote with
/// fewer of the unit's lines, for a container that refused the mounts of the
/// others (`plugin_less` there).
const FEWER: &str = "# This container refused the mounts of the unit's other lines";

/// Whether a record's name is an instance id: the eight lower case hex
/// digits of the sha256 of the instance directory's path, as the
/// instance's bootstrap cut them.
fn is_id(name: &str) -> bool {
    name.len() == 8
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The id of the instance directory: the name of the record under
/// `records` whose first line is that path. None where no record names
/// the directory, or where a name is none of the ids the bootstrap makes:
/// a name read wrong would speak of another instance. A record that does
/// not read is passed over, not fatal.
pub fn instance_id(records: &Path, instance: &Path) -> Option<String> {
    for entry in std::fs::read_dir(records).ok()? {
        let Ok(entry) = entry else { continue };
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !is_id(name) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(entry.path()) else {
            continue;
        };
        let path = text.lines().next().unwrap_or("").trim();
        if Path::new(path) == instance {
            return Some(name.to_string());
        }
    }
    None
}

/// The unit `{prefix}<id>.service` of the instance directory, by
/// [`instance_id`].
fn named_unit(records: &Path, instance: &Path, prefix: &str) -> Option<String> {
    Some(format!(
        "{prefix}{}.service",
        instance_id(records, instance)?
    ))
}

/// The adapter host's unit of the instance directory, or None where no
/// record names it.
pub fn ad_unit(records: &Path, instance: &Path) -> Option<String> {
    named_unit(records, instance, AD_PREFIX)
}

/// The operator's unit of the instance directory, or None where no
/// record names it.
pub fn op_unit(records: &Path, instance: &Path) -> Option<String> {
    named_unit(records, instance, OP_PREFIX)
}

/// The host's `etc` as bootstrap.sh and install.sh read it:
/// `BOOTSTRAP_ETC`, or `/etc` where the name is unset or empty.
pub fn bootstrap_etc() -> PathBuf {
    match std::env::var_os("BOOTSTRAP_ETC") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from("/etc"),
    }
}

/// Where the records of the instances stand under a host's `etc`.
pub fn records_dir(etc: &Path) -> PathBuf {
    etc.join("tehas/instances")
}

/// Where the unit `unit` of a host's `etc` stands.
pub fn unit_file(etc: &Path, unit: &str) -> PathBuf {
    etc.join("systemd/system").join(unit)
}

/// The drop ins that do not stand beside the services of the instance `id`
/// that do, in the folder `units` of the host's units: a plugins run writes
/// one beside each. One that cannot be looked at is not told as missing.
pub fn missing_drop_ins(units: &Path, id: &str) -> Vec<PathBuf> {
    [AD_PREFIX, OP_PREFIX, AF_PREFIX]
        .iter()
        .map(|prefix| units.join(format!("{prefix}{id}.service")))
        .filter(|unit| unit.is_file())
        .map(drop_in_of)
        .filter(|drop_in| matches!(drop_in.try_exists(), Ok(false)))
        .collect()
}

fn drop_in_of(unit: PathBuf) -> PathBuf {
    let mut folder = unit.into_os_string();
    folder.push(".d");
    PathBuf::from(folder).join(DROP_IN)
}

/// The adapter host and its fetch of the instance directory that run with
/// fewer of their unit's lines, each with its drop in under `units`.
pub fn fewer_lines(units: &Path, records: &Path, instance: &Path) -> Vec<(String, PathBuf)> {
    [AD_PREFIX, AF_PREFIX]
        .iter()
        .filter_map(|prefix| named_unit(records, instance, prefix))
        .map(|unit| (drop_in_of(units.join(&unit)), unit))
        .filter(|(drop_in, _)| {
            std::fs::read_to_string(drop_in)
                .is_ok_and(|text| text.lines().nth(1).is_some_and(|l| l.starts_with(FEWER)))
        })
        .map(|(drop_in, unit)| (unit, drop_in))
        .collect()
}

/// What the instance owes of the adapter host's part beyond the files a
/// plugins run has already written for its own account, or None when it
/// owes nothing of it. See [`adapter_unit_owed`].
#[derive(Debug, PartialEq, Eq)]
pub enum AdapterOwed {
    /// The unit file that is missing, named by the record's id.
    Unit(PathBuf),
    /// The place of the records: none of them names this instance, so
    /// there is no id to name the unit by. install.sh's `plugin_rid`
    /// finds no id in the same case, and owes the run too.
    NoRecord(PathBuf),
}

/// The places the decision about the adapter host's unit reads, as
/// install.sh's `plugin_units` reads them: the account's `HOME`, whose
/// `tehas/libexec` is the one folder root binds into the plugin units;
/// the instance's `TEHAS_HOME`, whose `libexec` the install filled; and
/// the `etc` under which the instance's bootstrap wrote its records and
/// units (`BOOTSTRAP_ETC`, see [`bootstrap_etc`]). They come to a caller
/// together, as one.
pub struct Bootstrap<'a> {
    pub home: &'a Path,
    pub tehas_home: &'a Path,
    pub etc: &'a Path,
}

/// The adapter host's program, as install.sh names it in libexec.
const ADAPTER: &str = "tehas-adapter";

/// Whether the instance still owes the adapter host's unit, decided as
/// install.sh's `plugin_units` decides it, and nowhere else: setup and
/// `tehas adapter check` both ask here.
///
/// The plugin units run the programs in `~/tehas/libexec` (`HOME`'s).
/// Where `TEHAS_HOME`'s libexec is another folder and holds the adapter
/// host's program, the instance is not the one the units serve:
/// install.sh says its later line about the default `TEHAS_HOME` and owes
/// nothing, so nothing is owed here. Otherwise an adapter host belongs to
/// the instance only where the program stands in `~/tehas/libexec`; where
/// it does not (a checkout without the program, a lab build,
/// `TEHAS_ADAPTER` as its rules have it) nothing is owed. Where it stands,
/// the unit the record names must stand under the `etc`; and where no
/// record makes the id to name the unit by, that is owed too, as in
/// install.sh.
pub fn adapter_unit_owed(boot: &Bootstrap<'_>, instance: &Path) -> Option<AdapterOwed> {
    let lib = boot.home.join("tehas/libexec");
    let own = boot.tehas_home.join("libexec");
    if !same_folder(&own, &lib) && program_stands(&own.join(ADAPTER)) {
        return None;
    }
    if !program_stands(&lib.join(ADAPTER)) {
        return None;
    }
    match ad_unit(&records_dir(boot.etc), instance) {
        Some(unit) => {
            let path = unit_file(boot.etc, &unit);
            (!path.is_file()).then_some(AdapterOwed::Unit(path))
        }
        None => Some(AdapterOwed::NoRecord(records_dir(boot.etc))),
    }
}

/// Whether two paths are one folder, as the shell's `-ef` asks: both
/// stand, on the same device by the same inode.
fn same_folder(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
        _ => false,
    }
}

/// Whether a program stands: a file with a bit to run it, what
/// install.sh asks with `[ -x ]`.
fn program_stands(program: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(program).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testdir::TestDir;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    const ID: &str = "0a1b2c3d";

    /// The world of these laws: an account's home whose `tehas/libexec`
    /// holds the adapter host's program, the instance's `TEHAS_HOME`
    /// (the default, `~/tehas`, until a law moves it), an instance
    /// directory, and an `etc` with its records and its place of units.
    struct World {
        d: TestDir,
        home: PathBuf,
        tehas_home: PathBuf,
        instance: PathBuf,
        etc: PathBuf,
        program: PathBuf,
    }

    /// Stand an executable program at `path`.
    fn plant(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "#!/bin/sh\n").unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn world(name: &str) -> World {
        let d = TestDir::new(name);
        let home = d.join("home");
        let tehas_home = home.join("tehas");
        let instance = d.join("inst");
        fs::create_dir_all(&instance).unwrap();
        let etc = d.join("etc");
        fs::create_dir_all(records_dir(&etc)).unwrap();
        fs::create_dir_all(unit_file(&etc, "none").parent().unwrap()).unwrap();
        let program = home.join("tehas/libexec/tehas-adapter");
        plant(&program);
        World {
            d,
            home,
            tehas_home,
            instance,
            etc,
            program,
        }
    }

    impl World {
        /// The places the decision reads: this world's homes and `etc`.
        fn boot(&self) -> Bootstrap<'_> {
            Bootstrap {
                home: &self.home,
                tehas_home: &self.tehas_home,
                etc: &self.etc,
            }
        }
    }

    /// The record that names the instance by `id`.
    fn record(w: &World, id: &str) {
        fs::write(
            records_dir(&w.etc).join(id),
            format!("{}\n", w.instance.display()),
        )
        .unwrap();
    }

    #[test]
    fn the_record_that_names_the_instance_makes_the_unit_of_its_id() {
        let w = world("unit-names");
        record(&w, ID);
        assert_eq!(
            ad_unit(&records_dir(&w.etc), &w.instance),
            Some(format!("tehas-ad-{ID}.service")),
            "the adapter host's unit carries the id the record names it by"
        );
        assert_eq!(
            op_unit(&records_dir(&w.etc), &w.instance),
            Some(format!("tehas-op-{ID}.service")),
            "the operator's unit of the same id comes the same road"
        );
    }

    #[test]
    fn no_record_and_no_shape_gives_no_unit() {
        let w = world("unit-none");
        assert_eq!(ad_unit(&records_dir(&w.etc), &w.instance), None);
        record(&w, "not-hex!");
        assert_eq!(
            ad_unit(&records_dir(&w.etc), &w.instance),
            None,
            "a name of no id names no unit: a wrong one would speak of another instance"
        );
        record(&w, ID);
        assert_eq!(
            ad_unit(&records_dir(&w.etc), &w.instance),
            Some(format!("tehas-ad-{ID}.service")),
            "the first line of the record is the path, trimmed"
        );
    }

    /// A drop in whose folder cannot be gone through, here a link to itself,
    /// may stand: it is not told as missing, and one that is not there is.
    #[test]
    fn a_drop_in_that_cannot_be_looked_at_is_not_told_as_missing() {
        let w = world("unit-drop-in-unseen");
        let units = w.etc.join("systemd/system");
        for prefix in [AD_PREFIX, AF_PREFIX] {
            fs::write(units.join(format!("{prefix}{ID}.service")), "").unwrap();
        }
        let folder = units.join(format!("{AD_PREFIX}{ID}.service.d"));
        std::os::unix::fs::symlink(&folder, &folder).unwrap();
        let af = units.join(format!("{AF_PREFIX}{ID}.service"));
        assert_eq!(missing_drop_ins(&units, ID), [drop_in_of(af)]);
    }

    #[test]
    fn the_unit_of_the_named_id_is_the_owed_when_it_does_not_stand() {
        let w = world("unit-missing");
        record(&w, ID);
        let path = unit_file(&w.etc, &format!("tehas-ad-{ID}.service"));
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            Some(AdapterOwed::Unit(path.clone())),
            "the program stands and the unit does not: the step is owed, and named"
        );
        fs::write(&path, "[Unit]\n").unwrap();
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            None,
            "the standing unit asks nothing"
        );
    }

    #[test]
    fn an_id_that_cannot_be_made_is_owed_too() {
        let w = world("unit-noid");
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            Some(AdapterOwed::NoRecord(records_dir(&w.etc))),
            "no record names the instance: install.sh's plugin_rid finds no id in the same case, and owes the run too"
        );
    }

    #[test]
    fn where_no_program_stands_nothing_of_the_unit_is_owed() {
        let w = world("unit-noprogram");
        // No record and no unit either: without the program in
        // ~/tehas/libexec nothing of the adapter host belongs to the
        // instance.
        fs::remove_file(&w.program).unwrap();
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            None,
            "a checkout without the program, a lab build, TEHAS_ADAPTER as its rules have it"
        );
        plant(&w.program);
        fs::set_permissions(&w.program, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            None,
            "a file with no bit to run it is not the program standing"
        );
        fs::set_permissions(&w.program, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            adapter_unit_owed(&w.boot(), &w.instance).is_some(),
            "and the standing program asks for the unit again"
        );
    }

    /// install.sh's later line: where `TEHAS_HOME`'s libexec is another
    /// folder than ~/tehas/libexec and holds the adapter host's program,
    /// the plugin units do not run this instance's programs, and nothing
    /// is owed: a second instance installed with its home elsewhere, on
    /// an account whose default instance had its plugins run, owes no
    /// root step for want of a record, nor for a missing unit.
    #[test]
    fn a_tehas_home_elsewhere_with_the_program_owes_nothing() {
        let mut w = world("unit-second");
        w.tehas_home = w.d.join("srv/f2/tehas");
        plant(&w.tehas_home.join("libexec/tehas-adapter"));
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            None,
            "no record names the second instance, and still nothing is owed: install.sh says its later line and returns"
        );
        record(&w, ID);
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            None,
            "a record and no unit owe nothing either there"
        );
        fs::remove_file(&w.program).unwrap();
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            None,
            "nor does it matter what ~/tehas/libexec holds"
        );
    }

    /// The reverse: `TEHAS_HOME`'s libexec lacks the program, so the
    /// program in ~/tehas/libexec decides, and the missing unit is owed,
    /// as install.sh owes it.
    #[test]
    fn a_tehas_home_elsewhere_without_the_program_asks_the_default_one() {
        let mut w = world("unit-reverse");
        w.tehas_home = w.d.join("srv/f2/tehas");
        fs::create_dir_all(w.tehas_home.join("libexec")).unwrap();
        record(&w, ID);
        let path = unit_file(&w.etc, &format!("tehas-ad-{ID}.service"));
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            Some(AdapterOwed::Unit(path.clone())),
            "~/tehas/libexec holds the program and the unit is missing: owed"
        );
        fs::write(&path, "[Unit]\n").unwrap();
        assert_eq!(adapter_unit_owed(&w.boot(), &w.instance), None);
        fs::remove_file(&w.program).unwrap();
        fs::remove_file(&path).unwrap();
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            None,
            "neither libexec holds the program: nothing is owed"
        );
    }

    /// `TEHAS_HOME` named by another path to the same folder as ~/tehas
    /// is the default home, as the shell's `-ef` finds it: its program is
    /// the one in ~/tehas/libexec, and the missing unit is owed.
    #[test]
    fn the_same_folder_by_another_path_is_the_default_home() {
        let mut w = world("unit-same");
        let link = w.d.join("link-home");
        std::os::unix::fs::symlink(w.home.join("tehas"), &link).unwrap();
        w.tehas_home = link;
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            Some(AdapterOwed::NoRecord(records_dir(&w.etc))),
            "the one folder by two names owes the step as the default home does"
        );
    }

    #[test]
    fn bootstrap_etc_names_the_places() {
        let d = TestDir::new("unit-etc");
        let old_etc = std::env::var_os("BOOTSTRAP_ETC");
        std::env::set_var("BOOTSTRAP_ETC", d.path());
        assert_eq!(bootstrap_etc(), d.path(), "BOOTSTRAP_ETC is honoured");
        std::env::set_var("BOOTSTRAP_ETC", "");
        assert_eq!(
            bootstrap_etc(),
            PathBuf::from("/etc"),
            "empty is no etc, as install.sh reads it"
        );
        std::env::remove_var("BOOTSTRAP_ETC");
        assert_eq!(bootstrap_etc(), PathBuf::from("/etc"));
        match old_etc {
            Some(v) => std::env::set_var("BOOTSTRAP_ETC", v),
            None => std::env::remove_var("BOOTSTRAP_ETC"),
        }
        assert_eq!(
            records_dir(Path::new("/e")),
            PathBuf::from("/e/tehas/instances")
        );
        assert_eq!(
            unit_file(Path::new("/e"), "tehas-ad-x.service"),
            PathBuf::from("/e/systemd/system/tehas-ad-x.service")
        );
    }
}
