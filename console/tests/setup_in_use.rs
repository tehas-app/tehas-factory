//! What a run of setup or of install.sh leaves in use on a host, with this
//! repository's real install.sh: `tehas setup --force` run as the installed
//! command, and the word on the tools of versions.env.

#[path = "update/mod.rs"]
mod common;

use common::*;
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tehas_core::home::{Home, State};

const SPKI: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100";

/// `console setup run` as `<tree>/libexec/setup` execs it.
fn setup(h: &Host, tree: &Path, words: &str) -> Run {
    h.sh(&format!(
        "'{}' setup run '{}' \"$(id -u)\" \"$BASH\" --no-build {words}",
        h.console().display(),
        tree.join("libexec").display()
    ))
}

/// A host set up from its checkout, at the endpoint old.example with the
/// model first-model.
fn set_up(name: &str) -> Host {
    let mut h = Host::new(name);
    let th = s(&h.home);
    h.instance_with(&[
        "TEHAS_REPO=acme/widget",
        "TEHAS_ALLOWED_LABELERS=alice",
        &format!("TEHAS_WORK_REPO={th}/work"),
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        &format!("TEHAS_ADAPTER_UPSTREAM_SPKI=\"{SPKI}\""),
        "TEHAS_ADAPTER_UPSTREAM_CERT=/etc/tehas/upstream/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/etc/tehas/upstream/adapter.key",
    ]);
    h.real_platform();
    fs::create_dir_all(h.home.join("work/.git")).unwrap();
    h.stub(
        "curl",
        "cat >/dev/null\necho '{\"data\":[{\"id\":\"first-model\"},{\"id\":\"second-model\"}]}'",
    );
    let r = setup(
        &h,
        &h.checkout,
        "--endpoint http://old.example/v1 --model first-model",
    );
    assert_eq!(r.rc, 0, "{}", r.out);
    assert!(
        !h.home.join("install.sh").exists(),
        "the installed command has no install.sh beside it"
    );
    // No adapter host answers in this world, which only a first install goes
    // on without: the next run finds that one owed still.
    append(&Home::new(&h.home).state(State::FirstInstall), "");
    h
}

/// What a file Pi reads has at this pointer, as it is in use.
fn in_use(h: &Host, name: &str, at: &str) -> String {
    let file = h.join("home/.pi/agent").join(name);
    let all: Value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    all.pointer(at).map(Value::to_string).unwrap_or_default()
}

#[test]
fn setup_run_as_the_installed_command_puts_a_new_endpoint_in_use() {
    let h = set_up("setup-endpoint");
    let url = |h: &Host| in_use(h, "models.json", "/providers/main/baseUrl");
    assert_eq!(url(&h), "\"http://old.example/v1\"");
    let r = setup(&h, &h.home, "--force --endpoint http://new.example/v1");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "tehas setup: done.");
    assert_eq!(url(&h), "\"http://new.example/v1\"", "{}", r.out);
}

#[test]
fn setup_run_as_the_installed_command_puts_a_new_model_in_use() {
    let h = set_up("setup-model");
    let model = |h: &Host| in_use(h, "settings.json", "/defaultModel");
    assert_eq!(model(&h), "\"first-model\"");
    let r = setup(&h, &h.home, "--force --model second-model");
    assert_eq!(r.rc, 0, "{}", r.out);
    let listed = in_use(&h, "models.json", "/providers/main/models");
    has(&listed, "\"id\":\"second-model\"");
    assert_eq!(model(&h), "\"second-model\"", "{}", r.out);
}

/// A folder with the settings of the host, and the file that names a folder to
/// the units.
fn another_folder(h: &Host) -> (PathBuf, PathBuf) {
    let other = h.join("home/other");
    fs::create_dir_all(&other).unwrap();
    fs::set_permissions(&other, fs::Permissions::from_mode(0o700)).unwrap();
    for file in ["instance.env", "models.json"] {
        fs::copy(h.instance_dir().join(file), other.join(file)).unwrap();
    }
    let pointer = h.join("home/.config/tehas/instance-dir");
    fs::create_dir_all(pointer.parent().unwrap()).unwrap();
    (other, pointer)
}

#[test]
fn setup_changes_nothing_in_a_shell_that_names_another_folder_than_the_units_read() {
    let h = set_up("setup-folder");
    let (units, pointer) = another_folder(&h);
    fs::write(&pointer, format!("{}\n", s(&units))).unwrap();
    let lists = [
        h.instance_dir().join("models.json"),
        units.join("models.json"),
        h.join("home/.pi/agent/models.json"),
    ];
    let texts = || lists.each_ref().map(|f| fs::read_to_string(f).unwrap());
    let before = texts();
    let r = setup(&h, &h.home, "--force --endpoint http://new.example/v1");
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, &s(h.instance_dir()));
    has(&r.out, &s(&units));
    has(&r.out, "unset TEHAS_INSTANCE_DIR");
    lacks(&r.out, "tehas setup: done.");
    assert_eq!(texts(), before);
}

/// One folder by two paths is one folder. The other runs of this file have the
/// variable and no file that names a folder yet, as a first setup has.
#[test]
fn setup_goes_on_where_the_units_read_the_same_folder_by_another_path() {
    let h = set_up("setup-same-folder");
    let link = h.join("home/link");
    std::os::unix::fs::symlink(h.instance_dir(), &link).unwrap();
    let pointer = h.join("home/.config/tehas/instance-dir");
    fs::write(&pointer, format!("{}/\n", s(&link))).unwrap();
    let r = setup(&h, &h.home, "--force --endpoint http://new.example/v1");
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&r.out, "tehas setup: done.");
}

/// An industry pushes the file that names the folder and starts setup with no
/// TEHAS_INSTANCE_DIR.
#[test]
fn setup_started_without_the_variable_takes_the_folder_the_units_read() {
    let h = set_up("setup-no-variable");
    let (units, pointer) = another_folder(&h);
    fs::write(&pointer, format!("{}\n", s(&units))).unwrap();
    let r = h.sh(&format!(
        "unset TEHAS_INSTANCE_DIR; '{}' setup run '{}' \"$(id -u)\" \"$BASH\" --no-build --force --endpoint http://new.example/v1",
        h.console().display(),
        h.home.join("libexec").display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    has(
        &fs::read_to_string(units.join("models.json")).unwrap(),
        "http://new.example/v1",
    );
    let used = in_use(&h, "models.json", "/providers/main/baseUrl");
    assert_eq!(used, "\"http://new.example/v1\"", "{}", r.out);
}

#[test]
fn an_install_that_fails_ends_setup_and_the_line_says_what_puts_the_settings_in_force() {
    let h = set_up("setup-install-fails");
    fs::remove_file(h.checkout.join("install.sh")).unwrap();
    h.write_install("echo 'tehas: no' >&2; exit 78", None);
    let r = setup(&h, &h.home, "--force --endpoint http://new.example/v1");
    assert_eq!(r.rc, 78, "{}", r.out);
    lacks(&r.out, "tehas setup: done.");
    has(&r.out, "are written and are not in force yet");
    let install = h.checkout.join("install.sh");
    has(&r.out, &format!("in force: '{}'", install.display()));
}

/// The tools of the host follow versions.env by bootstrap.sh user, so an
/// install asks for it when a pin moved and not when a comment did.
#[test]
fn an_install_asks_for_the_tools_when_a_pin_moved_and_not_for_a_comment() {
    let mut h = Host::new("pins-moved");
    h.instance_models();
    h.real_platform();
    let install = |h: &Host| {
        let r = h.sh(&format!("'{}'", h.checkout.join("install.sh").display()));
        assert_eq!(r.rc, 0, "{}", r.out);
        r.out
    };
    lacks(&install(&h), "bootstrap.sh user");
    let copy = h.home.join("versions.env");
    let said = format!("installed: {}", copy.display());
    append(&copy, "# a word of an older release\n");
    let out = install(&h);
    has(&out, &said);
    lacks(&out, "bootstrap.sh user");
    let text = fs::read_to_string(&copy).unwrap();
    let pin = text.lines().find(|l| l.starts_with("JQ_VERSION=")).unwrap();
    fs::write(&copy, text.replace(pin, "JQ_VERSION=0.0.1")).unwrap();
    let out = install(&h);
    has(&out, &said);
    has(&out, "bootstrap.sh user   (versions.env changed");
}

/// A model list with one endpoint, given the main key.
fn keyed(url: &str) -> String {
    format!(
        "{{\"providers\": {{\"test-provider\": {{\"baseUrl\": \"{url}\", \"apiKey\": \"$TEHAS_MODEL_KEY_MAIN\", \"models\": [{{\"id\": \"test-model\"}}]}}}}}}\n"
    )
}

/// The instance's list is changed on the host before `tehas update` runs, as
/// by a pull of its folder: the update reaches its install, which puts it in use.
/// What the follow-ups of this world answer is no part of it.
#[test]
fn an_update_goes_through_with_a_model_list_changed_before_it() {
    let mut h = Host::new("update-list");
    h.instance_models();
    h.env("TEHAS_MODEL_KEY_MAIN", "made-up");
    h.real_platform();
    let list = h.instance_dir().join("models.json");
    fs::write(&list, keyed("http://old.example/v1")).unwrap();
    let r = h.sh(&format!("'{}'", h.checkout.join("install.sh").display()));
    assert_eq!(r.rc, 0, "{}", r.out);
    let url = |h: &Host| in_use(h, "models.json", "/providers/test-provider/baseUrl");
    assert_eq!(url(&h), "\"http://old.example/v1\"");
    fs::write(&list, keyed("http://new.example/v1")).unwrap();
    let r = h.update(&[]);
    assert_eq!(url(&h), "\"http://new.example/v1\"", "{}", r.out);
}

/// The same before `tehas setup`, which has the install to run itself.
#[test]
fn setup_goes_through_with_a_model_list_changed_before_it() {
    let mut h = set_up("setup-list");
    h.env("TEHAS_MODEL_KEY_MAIN", "made-up");
    let list = h.instance_dir().join("models.json");
    let text = |url: &str| {
        keyed(url)
            .replace("test-provider", "main")
            .replace("test-model", "first-model")
    };
    fs::write(&list, text("http://old.example/v1")).unwrap();
    let r = setup(&h, &h.home, "");
    assert_eq!(r.rc, 0, "{}", r.out);
    append(&Home::new(&h.home).state(State::FirstInstall), "");
    fs::write(&list, text("http://new.example/v1")).unwrap();
    let r = setup(&h, &h.home, "");
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        in_use(&h, "models.json", "/providers/main/baseUrl"),
        "\"http://new.example/v1\"",
        "{}",
        r.out
    );
}
