//! The program in the sandbox image: host/sandbox/forge-install puts it there
//! and asks it, and host/sandbox/forge-switch is the `gh` of the image. Both
//! are run here on the built program and a stand-in for the kit's gh, their
//! folders moved under the test's own.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tehas_core::testdir::TestDir;

use crate::common::read;

const KIT_GH: &str = "#!/bin/sh\necho \"the kit's gh: $*\"\n";

struct Image(TestDir);

impl Image {
    /// An image of a build that was handed the program with `release`, or
    /// nothing, and whose kit has a gh or not. Not placed yet.
    fn new(name: &str, release: Option<&str>, kit: bool) -> Image {
        let image = Image(TestDir::new(name));
        for dir in ["forge", "kit/bin", "bin"] {
            fs::create_dir_all(image.at(dir)).unwrap();
        }
        // The switch names its two programs in full: here they are the test's.
        let switch = read("host/sandbox/forge-switch");
        let here = image.0.path().display().to_string();
        assert_eq!(switch.matches(" exec /opt/tehas/").count(), 1);
        image.put("forge/switch", &switch.replace("/opt/tehas", &here));
        if let Some(release) = release {
            fs::copy(
                env!("CARGO_BIN_EXE_tehas-forge"),
                image.at("forge/tehas-forge"),
            )
            .unwrap();
            fs::write(image.at("forge/version.txt"), release).unwrap();
        }
        if kit {
            image.put("kit/bin/gh", KIT_GH);
            symlink(image.at("kit/bin/gh"), image.at("bin/gh")).unwrap();
        }
        image
    }

    fn at(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    fn put(&self, path: &str, text: &str) {
        fs::write(self.at(path), text).unwrap();
        fs::set_permissions(self.at(path), fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn command(&self, program: &str) -> Command {
        let path = format!("{}:/usr/bin:/bin", self.at("bin").display());
        let mut command = Command::new(program);
        command.env_clear().env("PATH", path);
        command
    }

    fn install(&self, words: &[&str]) -> (i32, String) {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../host/sandbox/forge-install");
        let out = self
            .command("/bin/sh")
            .arg(script)
            .args(words)
            .env("FORGE_ROOT", self.at("forge"))
            .env("KIT_ROOT", self.at("kit"))
            .env("KIT_BIN", self.at("bin"))
            .output()
            .unwrap();
        ended(&out)
    }

    /// `gh <words>` with TEHAS_GH as given.
    fn gh(&self, word: Option<&str>, words: &[&str]) -> (i32, String) {
        let mut command = self.command("/usr/bin/env");
        if let Some(word) = word {
            command.env("TEHAS_GH", word);
        }
        ended(&command.arg("gh").args(words).output().unwrap())
    }
}

fn ended(out: &Output) -> (i32, String) {
    let all = [&out.stdout[..], &out.stderr[..]].concat();
    (out.status.code().unwrap(), String::from_utf8(all).unwrap())
}

/// The built program reads its release at the image's own place, which is not
/// here: what it says on this machine.
const HERE: &str = "release not known";

#[test]
fn gh_is_the_kits_unless_the_variable_says_forge() {
    let image = Image::new("forge-image", Some(HERE), true);
    assert_eq!(image.install(&["place"]), (0, String::new()));
    let (status, said) = image.install(&["check"]);
    assert_eq!(status, 0, "{said}");
    assert!(said.contains("sandbox: tehas-forge release not known is in the image\n"));
    assert!(said.contains("gh is the kit's, and tehas-forge with TEHAS_GH=forge\n"));
    // Any word but the one, and none, is the kit's, its arguments as given.
    for word in [None, Some(""), Some("other"), Some("Forge"), Some("forge ")] {
        let ran = image.gh(word, &["issue", "view", "a b"]);
        assert_eq!(
            ran,
            (0, "the kit's gh: issue view a b\n".into()),
            "{word:?}"
        );
    }
    let (status, said) = image.gh(Some("forge"), &["--version"]);
    assert_eq!(status, 0);
    assert!(said.starts_with("gh version 2.107.0 "), "{said}");
    // A program that is gone is an error, never the other in its place.
    fs::remove_file(image.at("forge/tehas-forge")).unwrap();
    assert_eq!(image.gh(Some("forge"), &["--version"]).0, 127);
}

#[test]
fn an_image_without_the_program_or_without_a_kit_has_no_switch() {
    let image = Image::new("forge-image-none", None, true);
    assert_eq!(image.install(&["place"]), (0, String::new()));
    let said = "sandbox: this image has no tehas-forge\n";
    assert_eq!(image.install(&["check"]), (0, said.into()));
    assert!(!image.at("forge/switch").exists());
    assert_eq!(
        image.gh(Some("forge"), &["x"]),
        (0, "the kit's gh: x\n".into())
    );

    let image = Image::new("forge-image-no-kit", Some(HERE), false);
    assert_eq!(image.install(&["place"]), (0, String::new()));
    let (status, said) = image.install(&["check"]);
    assert_eq!(status, 0);
    assert!(said.contains("there is no gh of a kit"), "{said}");
    assert!(!image.at("forge/switch").exists() && !image.at("bin/gh").exists());
}

#[test]
fn the_check_refuses_another_release_and_a_gh_that_is_the_wrong_one() {
    let image = Image::new("forge-image-release", Some("v9.9.9\n"), true);
    assert_eq!(image.install(&["place"]).0, 0);
    let said = "sandbox: tehas-forge release not known is not the release of version.txt\n";
    assert_eq!(image.install(&["check"]), (1, said.into()));

    // A switch that always runs one of the two, and a gh that passes it by.
    for (gh, said) in [
        ("forge/bin/gh", "gh is not the kit's where nothing asks"),
        ("kit/bin/gh", "gh is not tehas-forge with TEHAS_GH=forge"),
    ] {
        let image = Image::new("forge-image-wrong", Some(HERE), true);
        assert_eq!(image.install(&["place"]).0, 0);
        let to = image.at(gh).display().to_string();
        image.put("forge/switch", &format!("#!/bin/sh\nexec {to} \"$@\"\n"));
        let (status, all) = image.install(&["check"]);
        assert_eq!(status, 1, "{gh}");
        assert!(all.contains(said), "{all}");
    }
    assert_eq!(image.install(&["put"]).0, 64);
}

/// The Dockerfile runs both halves, and the places are the ones the host asks.
#[test]
fn the_image_is_built_with_both_halves_at_the_places_the_host_knows() {
    let recipe = read("host/sandbox/Dockerfile");
    let at = |line: &str| {
        recipe
            .find(line)
            .unwrap_or_else(|| panic!("the Dockerfile has no {line}"))
    };
    let kit = at("sh /opt/pin/kit-install");
    let place = at("sh /tmp/forge-install place\n");
    let check = at("USER vscode\nRUN --mount=type=bind,source=forge-install,target=/tmp/forge-install sh /tmp/forge-install check\n");
    assert!(kit < place && place < check);
    at("COPY --from=forge . /opt/tehas/forge/\n");
    at(&format!(
        "COPY forge-switch {}\n",
        tehas_core::sandbox::GH_SWITCH
    ));
    assert_eq!(
        tehas_core::sandbox::FORGE_RELEASE,
        "/opt/tehas/forge/version.txt"
    );
    let switch = read("host/sandbox/forge-switch");
    assert!(switch.contains("exec /opt/tehas/forge/bin/gh \"$@\""));
    assert!(switch.contains("exec /opt/tehas/kit/bin/gh \"$@\""));
}
