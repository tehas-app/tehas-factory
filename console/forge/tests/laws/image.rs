//! The program in the sandbox image: host/sandbox/forge-install puts it there
//! and asks it, and host/sandbox/forge-switch is the `gh` of the image. Both
//! are run here on the built program and a stand-in for the kit's gh, their
//! folders moved under the test's own.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use tehas_core::testdir::TestDir;

use crate::common::{read, release_said};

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
        assert_eq!(switch.matches("=/opt/tehas/").count(), 2);
        let switch = switch.replace("=/opt/tehas", &format!("={here}"));
        let switch = switch.replace("-d /run/tehas/relay ", &format!("-d {here}/relay "));
        assert_eq!(switch.matches(" /proc/1/environ").count(), 1);
        let switch = switch.replace(" /proc/1/environ", &format!(" {here}/first"));
        image.put("forge/cli-switch", &switch);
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

#[test]
fn gh_is_the_kits_unless_the_variable_says_forge() {
    let image = Image::new("forge-image", Some(&release_said()), true);
    assert_eq!(image.install(&["place"]), (0, String::new()));
    let (status, said) = image.install(&["check"]);
    assert_eq!(status, 0, "{said}");
    let named = format!("sandbox: tehas-forge {} is in the image\n", release_said());
    assert!(said.contains(&named), "{said}");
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

/// The driver names the branch a pull request goes into in its head, as
/// `BASE...HEAD`. tehas-forge reads that; the kit's gh wants two flags.
#[test]
fn the_kits_gh_is_given_a_base_of_its_own() {
    let image = Image::new("forge-image-base", Some(&release_said()), true);
    assert_eq!(image.install(&["place"]), (0, String::new()));
    let create = ["pr", "create", "--title", "a b...c", "--head"];
    for (head, want) in [
        ("v2.4...lean/issue-7", "--base v2.4 --head lean/issue-7"),
        ("lean/issue-7", "--head lean/issue-7"),
        ("...lean/issue-7", "--head ...lean/issue-7"),
        ("v2.4...", "--head v2.4..."),
    ] {
        let words = [&create[..], &[head, "--draft"]].concat();
        let want = format!("the kit's gh: pr create --title a b...c {want} --draft\n");
        assert_eq!(image.gh(None, &words), (0, want), "{head}");
    }
    // Another line is as it was given.
    let words = ["pr", "list", "--head", "a...b"];
    let want = "the kit's gh: pr list --head a...b\n";
    assert_eq!(image.gh(None, &words), (0, want.into()));
}

#[test]
fn an_image_without_the_program_or_without_a_kit_has_no_switch() {
    let image = Image::new("forge-image-none", None, true);
    assert_eq!(image.install(&["place"]), (0, String::new()));
    let said = "sandbox: this image has no tehas-forge\n";
    assert_eq!(image.install(&["check"]), (0, said.into()));
    assert!(!image.at("forge/cli-switch").exists());
    assert_eq!(
        image.gh(Some("forge"), &["x"]),
        (0, "the kit's gh: x\n".into())
    );

    let image = Image::new("forge-image-no-kit", Some(&release_said()), false);
    assert_eq!(image.install(&["place"]), (0, String::new()));
    let (status, said) = image.install(&["check"]);
    assert_eq!(status, 0);
    assert!(said.contains("there is no gh of a kit"), "{said}");
    assert!(!image.at("forge/cli-switch").exists() && !image.at("bin/gh").exists());
}

#[test]
fn the_check_refuses_another_release_and_a_gh_that_is_the_wrong_one() {
    let image = Image::new("forge-image-release", Some("v9.9.9\n"), true);
    assert_eq!(image.install(&["place"]).0, 0);
    let said = format!(
        "sandbox: tehas-forge {} is not the release of version.txt\n",
        release_said()
    );
    assert_eq!(image.install(&["check"]), (1, said));

    // A switch that always runs one of the two, and a gh that passes it by.
    for (gh, said) in [
        ("forge/bin/gh", "gh is not the kit's where nothing asks"),
        ("kit/bin/gh", "gh is not tehas-forge with TEHAS_GH=forge"),
    ] {
        let image = Image::new("forge-image-wrong", Some(&release_said()), true);
        assert_eq!(image.install(&["place"]).0, 0);
        let to = image.at(gh).display().to_string();
        image.put(
            "forge/cli-switch",
            &format!("#!/bin/sh\nexec {to} \"$@\"\n"),
        );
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
    assert!(switch.contains("\nforge=/opt/tehas/forge/bin/gh\n"));
    assert!(switch.contains("\nkit=/opt/tehas/kit/bin/gh\n"));
}

/// The kit's gh as the one line meets it: what it is given, and all it has of
/// the environment.
const KIT_TELLS: &str = "#!/bin/sh\necho \"the kit's gh: $*\"\n/usr/bin/env | sort\nexit 7\n";

/// tehas-forge where forge.sock says the project, and what it does with any
/// other line: `OWNER/NAME` is put in by the test.
const FORGE: &str = "#!/bin/sh\n[ \"$*\" != 'repo view --json nameWithOwner' ] || { printf '%s\\n' 'ANSWER'; exit 0; }\necho \"tehas-forge: $*\"\nexit 8\n";

/// A container of a cycle, or of a planning turn, whose project is `answer`.
fn container(name: &str, cycle: bool, answer: &str) -> Image {
    let image = Image::new(name, Some(&release_said()), true);
    assert_eq!(image.install(&["place"]).0, 0);
    image.put("kit/bin/gh", KIT_TELLS);
    fs::remove_file(image.at("forge/bin/gh")).unwrap();
    image.put("forge/bin/gh", &FORGE.replace("ANSWER", answer));
    if cycle {
        fs::create_dir_all(image.at("relay")).unwrap();
    }
    image
}

const ACME: &str = r#"{"nameWithOwner":"acme/widget"}"#;

/// `pr ready N` and `pr ready N --undo` of a cycle run the kit's gh on the
/// cycle's own project, which has nothing of the line but the number and
/// nothing of the environment.
#[test]
fn a_cycles_pr_ready_goes_to_the_kits_gh_and_carries_nothing_else() {
    let image = container("forge-image-ready", true, ACME);
    for (words, args) in [
        (&["pr", "ready", "12"][..], "pr ready 12"),
        (&["pr", "ready", "12", "--undo"], "pr ready 12 --undo"),
    ] {
        let mut command = image.command("/usr/bin/env");
        command.arg("gh").args(words).env("TEHAS_GH", "forge");
        for (name, value) in [
            ("GH_TOKEN", "x"),
            ("GH_REPO", "evil/widget"),
            ("GH_HOST", "evil.example.com"),
            ("GH_CONFIG_DIR", "/evil"),
            ("TEHAS_GH_BIN", "/evil"),
            ("HOME", "/evil"),
        ] {
            command.env(name, value);
        }
        let (status, said) = ended(&command.output().unwrap());
        assert_eq!(status, 7, "{said}");
        let mut lines = said.lines();
        assert_eq!(lines.next(), Some(&*format!("the kit's gh: {args}")));
        let (mut names, mut home) = (Vec::new(), "");
        for line in lines {
            let (name, value) = line.split_once('=').unwrap();
            match name {
                "GH_REPO" => assert_eq!(value, "acme/widget"),
                "PATH" => assert_eq!(value, "/usr/local/bin:/usr/bin:/bin"),
                "HOME" => home = value,
                _ => assert!(["PWD", "OLDPWD", "SHLVL", "_"].contains(&name), "{line}"),
            }
            names.push(name);
        }
        assert!(names.contains(&"GH_REPO") && names.contains(&"PATH"));
        assert!(home.starts_with("/tmp/pr-ready."), "{home}");
        assert!(!Path::new(home).exists(), "its home is gone after it");
    }
}

/// Where the host limits what a container reaches, both lines have its proxy,
/// at the factory's own address whatever the caller's variables say. Where it
/// does not, they have none.
#[test]
fn a_cycles_pr_ready_has_the_hosts_proxy_and_never_the_callers() {
    use tehas_core::egress;
    let image = container("forge-image-proxy", true, ACME);
    let given = egress::options();
    let limited: Vec<&str> = given.iter().map(String::as_str).collect();
    let ours = format!("HTTPS_PROXY=http://{}:{}", egress::NAME, egress::PORT);
    assert!(limited.contains(&&*ours), "{limited:?}");
    let other = ["HTTPS_PROXY=http://other.example.com:3128"];
    let near = ["X=HTTPS_PROXY=http://tehas-egress:3128/evil"];
    let cases: [(Option<&[&str]>, Option<&str>); 5] = [
        (Some(&limited), Some(&ours)),
        (Some(&["PATH=/bin"]), None),
        (Some(&other), None),
        (Some(&near), None),
        (None, None),
    ];
    let evil = "http://evil.example.com:1";
    for (first, want) in cases {
        let _ = fs::remove_file(image.at("first"));
        if let Some(words) = first {
            fs::write(image.at("first"), words.join("\0") + "\0").unwrap();
        }
        for undo in [&[][..], &["--undo"]] {
            for value in [None, Some(evil), Some(""), Some("*")] {
                let mut command = image.command("/usr/bin/env");
                command.args(["gh", "pr", "ready", "12"]).args(undo);
                command.env("TEHAS_GH", "forge");
                for name in ["HTTPS_PROXY", "HTTP_PROXY", "ALL_PROXY", "NO_PROXY"] {
                    if let Some(value) = value {
                        command.env(name, value);
                        command.env(name.to_lowercase(), value);
                    }
                }
                let (status, said) = ended(&command.output().unwrap());
                assert_eq!(status, 7, "{said}");
                let has: Vec<&str> = said
                    .lines()
                    .filter(|l| l.to_lowercase().contains("proxy"))
                    .collect();
                assert_eq!(has, Vec::from_iter(want), "{first:?} {undo:?} {value:?}");
            }
        }
    }
}

/// Any other form of the line, and any other line, stays with tehas-forge
/// whatever that says, and so does the line itself in a planning turn.
#[test]
fn every_other_line_stays_with_tehas_forge_and_a_refusal_never_falls_through() {
    let image = container("forge-image-stays", true, ACME);
    let long = "1".repeat(19);
    for words in [
        &["pr", "ready"][..],
        &["pr", "ready", ""],
        &["pr", "ready", "0"],
        &["pr", "ready", "012"],
        &["pr", "ready", "-1"],
        &["pr", "ready", "#12"],
        &["pr", "ready", "12 "],
        &["pr", "ready", "12\n13"],
        &["pr", "ready", "work"],
        &["pr", "ready", "https://github.com/evil/widget/pull/12"],
        &["pr", "ready", &long],
        &["pr", "ready", "--undo"],
        &["pr", "ready", "--undo", "12"],
        &["pr", "ready", "12", "--undo", "--undo"],
        &["pr", "ready", "12", "--help"],
        &["pr", "ready", "12", "--repo"],
        &["pr", "ready", "12", "--repo=evil/widget"],
        &["pr", "ready", "12", "-R", "evil/widget"],
        &["pr", "ready", "-R", "evil/widget", "12"],
        &["-R", "evil/widget", "pr", "ready", "12"],
        &["pr", "Ready", "12"],
        &["pr ready", "12"],
        &["pr", "merge", "12"],
        &["api", "user"],
        &[],
    ] {
        let want = format!("tehas-forge: {}\n", words.join(" "));
        assert_eq!(image.gh(Some("forge"), words), (8, want), "{words:?}");
    }
    let turn = container("forge-image-turn", false, ACME);
    let said = "tehas-forge: pr ready 12\n".to_string();
    assert_eq!(turn.gh(Some("forge"), &["pr", "ready", "12"]), (8, said));
}

/// Where the project is not said, or does not read as a name, the kit's gh is
/// not run.
#[test]
fn a_cycles_pr_ready_sends_nothing_where_its_project_is_not_known() {
    for answer in [
        "",
        "{}",
        "acme/widget",
        r#"{"nameWithOwner":"acme"}"#,
        r#"{"nameWithOwner":"/widget"}"#,
        r#"{"nameWithOwner":"acme/"}"#,
        r#"{"nameWithOwner":"acme/widget/x"}"#,
        r#"{"nameWithOwner":"evil.example.com/acme/widget"}"#,
        r#"{"nameWithOwner":"acme/wid get"}"#,
        r#"{"nameWithOwner":"acme/widget","x":"y"}"#,
    ] {
        let image = container("forge-image-project", true, answer);
        let (status, said) = image.gh(Some("forge"), &["pr", "ready", "12"]);
        assert_eq!(status, 1, "{answer}: {said}");
        assert!(said.ends_with("; nothing was sent\n"), "{answer}: {said}");
        assert!(!said.contains("the kit's gh"), "{answer}: {said}");
    }
    // The program itself, on a machine with no forge.sock.
    let image = container("forge-image-no-sock", true, ACME);
    fs::remove_file(image.at("forge/bin/gh")).unwrap();
    symlink("../tehas-forge", image.at("forge/bin/gh")).unwrap();
    let (status, said) = image.gh(Some("forge"), &["pr", "ready", "12"]);
    assert_eq!(status, 1, "{said}");
    assert!(said.contains("no socket at"), "{said}");
    assert!(said.ends_with("; nothing was sent\n"), "{said}");
}

/// On a read-only instance neither program is run for the line, and it ends as
/// the kit's gh ends it there.
#[test]
fn a_cycles_pr_ready_on_a_read_only_instance_runs_nothing() {
    let image = container("forge-image-read-only", true, "{}");
    let mut command = image.command("/usr/bin/env");
    command.env("TEHAS_GH", "forge").env("TEHAS_READ_ONLY", "1");
    let out = command.args(["gh", "pr", "ready", "12", "--undo"]).output();
    let said = "read-only: would gh pr ready\n".to_string();
    assert_eq!(ended(&out.unwrap()), (0, said));
}
