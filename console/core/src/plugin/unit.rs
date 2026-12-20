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

/// Whether a record's name is an instance id: the eight lower case hex
/// digits of the sha256 of the instance directory's path, as the
/// instance's bootstrap cut them.
fn is_id(name: &str) -> bool {
    name.len() == 8
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The unit `{prefix}<id>.service` of the instance directory: the record
/// under `records` whose first line is that path carries the instance's
/// id in its name. None where no record names the directory, or where a
/// name is none of the ids the bootstrap makes: a unit name read wrong
/// would speak of another instance's unit. A record that does not read
/// is passed over, not fatal.
fn named_unit(records: &Path, instance: &Path, prefix: &str) -> Option<String> {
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
            return Some(format!("{prefix}{name}.service"));
        }
    }
    None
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

/// The two places the decision about the adapter host's unit reads: the
/// `tehas-adapter` the install left in libexec, and the `etc` under which
/// the instance's bootstrap wrote its records and units. They come to a
/// caller together, as one: the setup's file step carries them as one
/// argument for this reason.
pub struct Bootstrap<'a> {
    pub program: &'a Path,
    pub etc: &'a Path,
}

/// Whether the instance still owes the adapter host's unit, as
/// install.sh's `plugin_units` asks for it: the program is the
/// `tehas-adapter` of libexec, and where it does not stand no host of the
/// adapter belongs to the instance (a checkout without the program, a
/// lab build, `TEHAS_ADAPTER` as its rules have it) and nothing is owed
/// of it. Where it stands, the unit the record names must stand under the
/// `etc`; and where no record makes the id to name the unit by, that is
/// owed too, as in install.sh.
pub fn adapter_unit_owed(boot: &Bootstrap<'_>, instance: &Path) -> Option<AdapterOwed> {
    if !program_stands(boot.program) {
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

/// Whether an adapter host belongs to the instance: its program of
/// libexec stands as a file with a bit to run it, what install.sh asks
/// with `[ -x ]` before it owes anything of the units.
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

    /// The world of these laws: an instance directory, and an `etc` with
    /// its records and its place of units.
    struct World {
        d: TestDir,
        instance: PathBuf,
        etc: PathBuf,
        program: PathBuf,
    }

    fn world(name: &str) -> World {
        let d = TestDir::new(name);
        let instance = d.join("inst");
        fs::create_dir_all(&instance).unwrap();
        let etc = d.join("etc");
        fs::create_dir_all(records_dir(&etc)).unwrap();
        fs::create_dir_all(unit_file(&etc, "none").parent().unwrap()).unwrap();
        let program = d.join("libexec/tehas-adapter");
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::write(&program, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        World {
            d,
            instance,
            etc,
            program,
        }
    }

    impl World {
        /// The pair the decision reads: this world's program and `etc`.
        fn boot(&self) -> Bootstrap<'_> {
            Bootstrap {
                program: &self.program,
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
        // No record and no unit either: without the program of libexec
        // nothing of the adapter host belongs to the instance.
        assert_eq!(
            adapter_unit_owed(
                &Bootstrap {
                    program: &w.d.join("libexec/no-tehas-adapter"),
                    etc: &w.etc,
                },
                &w.instance,
            ),
            None,
            "a checkout without the program, a lab build, TEHAS_ADAPTER as its rules have it"
        );
        fs::set_permissions(&w.program, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(
            adapter_unit_owed(&w.boot(), &w.instance),
            None,
            "a file with no bit to run it is not the program standing"
        );
        fs::write(&w.program, "").unwrap();
        fs::set_permissions(&w.program, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            adapter_unit_owed(&w.boot(), &w.instance).is_some(),
            "and the standing program asks for the unit again"
        );
    }

    #[test]
    fn bootstrap_etc_names_the_places() {
        let d = TestDir::new("unit-etc");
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
