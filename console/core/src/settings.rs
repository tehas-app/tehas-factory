//! The settings a program needs of the instance, read from the environment
//! `tehas_load` leaves. The load has checked each value it holds, so all that
//! is left of `tehas_require` is whether the name is set: a command that needs
//! a setting stops with 78 before it does anything else.

use crate::exit;
use crate::home::{Home, State};
use std::env;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

pub mod load;
pub mod renamed;
pub mod rules;
pub mod unruled;
#[cfg(test)]
mod upstream_tests;

/// The settings an instance has to set itself, because nothing here can give
/// them a default. Every command that checks the settings before it calls
/// GitHub, Docker or git or writes a file checks this one list: `tehas_load`
/// hands it to a shell as `_tehas_required`, so lib/config.sh, install.sh,
/// `console run` and tehas setup hold no copy of it.
pub const INSTANCE_SETTINGS: [&str; 4] = [
    "TEHAS_REPO",
    "TEHAS_ALLOWED_LABELERS",
    "PI_ENSEMBLE_SUBAGENT_MODEL",
    "PI_ENSEMBLE_SUBAGENT_PROVIDER",
];

/// What tehas-dispatch checks on top of [`INSTANCE_SETTINGS`]. A poll reads its
/// settings from the environment with no shell before it that loaded them, so
/// these three are named here rather than in the poll: without TEHAS_HOME it
/// has no libexec/store and no state directory to read, TEHAS_INSTANCE_DIR is
/// the file every refusal names, and TEHAS_MAX_CYCLES is a load's
/// derivation from the host, not a count a poll may guess.
pub const DISPATCHER_ALSO: [&str; 3] = ["TEHAS_HOME", "TEHAS_INSTANCE_DIR", "TEHAS_MAX_CYCLES"];

/// The line that refuses the value of a setting: the one place that makes it. A reason
/// never quotes a word that failed its rule, and it goes through the mask all the same,
/// whole or not at all: a secret can stand in the wrong setting, and what a service says
/// stays in the journal.
pub fn invalid(name: &str, why: &str) -> String {
    format!("{name} is not valid: {}", crate::text::masked_seen(why))
}

/// A word of a setting that failed its rule, as a reason names it: the word, where it is
/// a plain one and shorter than any secret that the mask holds, and else `place`. The
/// mask is no help here, as it does not know every secret by its look.
pub fn failed_word(word: &str, place: &str) -> String {
    if is_short(word) { word } else { place }.to_string()
}

/// A setting whose value cannot be used, as a line names it: with the value where that is
/// one that [`failed_word`] says, and else by its name alone.
pub fn named(name: &str, value: &str) -> String {
    if is_short(value) {
        format!("{name}={value}")
    } else {
        name.to_string()
    }
}

/// The folder of a setting as a line names it: its path, which a person has to go to, or
/// the setting where the value is no path.
pub fn folder(name: &str, value: &str) -> String {
    if value.starts_with('/') {
        value.to_string()
    } else {
        named(name, value)
    }
}

/// The file that a line sends a person to, from the folder of the instance: its path, or
/// the name of the setting where that holds no path.
pub fn instance_file(dir: &str) -> String {
    match dir {
        "" => "?/instance.env".to_string(),
        path if path.starts_with('/') => format!("{path}/instance.env"),
        _ => "the instance.env of TEHAS_INSTANCE_DIR".to_string(),
    }
}

fn is_short(word: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
    !word.is_empty() && word.len() < crate::secret::SHORTEST_SECRET && word.bytes().all(plain)
}

/// A name set to nothing, or to spaces only, as `tehas_require` counts it.
fn first_unset<'a>(names: &[&'a str], get: impl Fn(&str) -> String) -> Option<&'a str> {
    names
        .iter()
        .copied()
        .find(|name| get(name).trim_matches(' ').is_empty())
}

/// Every name set, or the status to exit with, 78, the name said on standard
/// error in the words of `tehas_require`.
pub fn require(names: &[&str]) -> Result<(), u8> {
    let get = |name: &str| env::var_os(name).map_or(String::new(), |v| v.to_string_lossy().into());
    match first_unset(names, get) {
        Some(name) => {
            let file = instance_file(&get("TEHAS_INSTANCE_DIR"));
            eprintln!("tehas: {name} is not set (see {file})");
            Err(exit::SETTINGS)
        }
        None => Ok(()),
    }
}

/// What follows a name's first label on the edge: `.<domain>`, or with
/// `one_level` (TEHAS_EDGE_ONE_LEVEL) `-<domain>` with the domain's first dot
/// as the dash, so that a domain that is itself a subdomain keeps its names
/// one level under its parent: `demo.example.org` gives `uat-12-demo.example.org`,
/// which a certificate for `*.example.org` covers (host/docs/edge.md, "Why the
/// names are one level deep"). Empty with no domain.
pub fn edge_suffix(domain: &str, one_level: bool) -> String {
    if domain.is_empty() {
        String::new()
    } else if one_level {
        format!("-{domain}")
    } else {
        format!(".{domain}")
    }
}

/// The public name of an edge label (`uat-12`, `uat-main`, `item-7`, `lab`).
pub fn edge_name(label: &str, domain: &str, one_level: bool) -> String {
    format!("{label}{}", edge_suffix(domain, one_level))
}

/// Whether a program manages this host, by the settings `word` answers: it
/// names itself, or the upstream it is.
pub fn managed(word: impl Fn(&str) -> String) -> bool {
    load::names_upstream(&word("TEHAS_ADAPTER_UPSTREAM"))
        || ["TEHAS_MANAGER_NAME", "TEHAS_MANAGER_VERSION"]
            .iter()
            .any(|k| !word(k).is_empty())
}

/// The login in the text of state/github/login: one line, `<slug>[bot]`.
pub fn login_of(text: &[u8]) -> Option<String> {
    let line = String::from_utf8_lossy(text);
    let line = line.lines().next()?.trim();
    (line.ends_with("[bot]") && line.len() > "[bot]".len() && !line.contains(char::is_whitespace))
        .then(|| line.to_string())
}

/// The login of the app the factory acts as. Without an upstream the file
/// under `home` answers, as the lookup of the app's installation wrote it;
/// None before it has. With an upstream named the environment answers as
/// [`crate::accounts`] does: the line the load exported, when it is of the
/// App's shape, and nothing when no such line answers. A reader of this
/// file and a reader of the accounts therefore never part on who the bot
/// is.
pub fn bot_login(home: &Path) -> Option<String> {
    if load::names_upstream(&env::var("TEHAS_ADAPTER_UPSTREAM").unwrap_or_default()) {
        let login = env::var("TEHAS_BOT_LOGIN").unwrap_or_default();
        return load::bot_login_shape(&login).then_some(login);
    }
    login_of(&std::fs::read(Home::new(home).state(State::BotLogin)).ok()?)
}

/// The login a poll adopts as its bot when its settings name none: with an
/// upstream named, the environment's line when it answers, and with no line
/// at all the file a mint of this poll wrote after the load answered. Both
/// answers are kept to the shape of an App, so the poll adopts no login the
/// load would have refused: a line of no shape adopts nothing, file or not,
/// and a file of no shape answers none. Without an upstream the file
/// answers as ever and the environment's line stands aside.
pub fn adoptable_login(home: &Path) -> Option<String> {
    if load::names_upstream(&env::var("TEHAS_ADAPTER_UPSTREAM").unwrap_or_default()) {
        let line = env::var("TEHAS_BOT_LOGIN").unwrap_or_default();
        if !line.is_empty() {
            return load::bot_login_shape(&line).then_some(line);
        }
        let login = login_of(&std::fs::read(Home::new(home).state(State::BotLogin)).ok()?)?;
        return load::bot_login_shape(&login).then_some(login);
    }
    login_of(&std::fs::read(Home::new(home).state(State::BotLogin)).ok()?)
}

/// tehas_checkout: the product checkout is a clone of TEHAS_REPO. Err is the
/// line for standard error.
pub fn checkout() -> Result<(), String> {
    let (dir, repo, instance) = (
        var("TEHAS_WORK_REPO"),
        var("TEHAS_REPO"),
        var("TEHAS_INSTANCE_DIR"),
    );
    checkout_at(&dir, &repo, &instance)
}

/// checkout with the three names it reads given, so a case needs no
/// environment of its own.
fn checkout_at(dir: &str, repo: &str, instance: &str) -> Result<(), String> {
    let wanted = if rules::is_repo(repo) {
        repo
    } else {
        "the repository of TEHAS_REPO"
    };
    if dir.is_empty() || !Path::new(dir).join(".git").is_dir() {
        let shown = if dir.is_empty() {
            "(unset)".to_string()
        } else {
            folder("TEHAS_WORK_REPO", dir)
        };
        let file = instance_file(instance);
        return Err(format!(
            "tehas: no product checkout at {shown}: clone {wanted} there, or set TEHAS_WORK_REPO in {file}"
        ));
    }
    let url = git_line(dir, &["config", "--get", "remote.origin.url"]).unwrap_or_default();
    let url = url.strip_suffix('/').unwrap_or(&url);
    let url = url.strip_suffix(".git").unwrap_or(url);
    if url.ends_with(&format!("/{repo}")) || url.ends_with(&format!(":{repo}")) {
        return Ok(());
    }
    let url = if url.is_empty() { "nothing" } else { url };
    Err(format!(
        "tehas: {} is a checkout of {}, not of {wanted}",
        folder("TEHAS_WORK_REPO", dir),
        crate::text::address(url)
    ))
}

/// tehas_branch: the branch work lands on. Read locally: the checkout's
/// origin/HEAD is set by install.sh, never looked up here. Err is the line for
/// standard error.
pub fn branch() -> Result<String, String> {
    branch_at(
        &var("TEHAS_BRANCH"),
        &var("TEHAS_WORK_REPO"),
        &var("TEHAS_INSTANCE_DIR"),
    )
}

/// branch with the three names it reads given.
fn branch_at(set: &str, dir: &str, instance: &str) -> Result<String, String> {
    if !set.is_empty() {
        return Ok(set.to_string());
    }
    let head = ["symbolic-ref", "-q", "--short", "refs/remotes/origin/HEAD"];
    let from = if dir.is_empty() { "/nonexistent" } else { dir };
    let name = git_line(from, &head).unwrap_or_default();
    let name = name.strip_prefix("origin/").unwrap_or(&name);
    if name.is_empty() {
        let shown = if dir.is_empty() {
            "the product checkout".to_string()
        } else {
            folder("TEHAS_WORK_REPO", dir)
        };
        let file = instance_file(instance);
        return Err(format!(
            "tehas: the default branch of {shown} is unknown: run install.sh, or set TEHAS_BRANCH in {file}"
        ));
    }
    Ok(name.to_string())
}

fn var(name: &str) -> String {
    env::var(name).unwrap_or_default()
}

/// The longest repository path part accepted. Its own bound and not
/// `lib/config.sh`'s rule: that checks the characters of `owner/name` and bounds
/// no length, and the label ceiling of the adapter is no rule about a
/// repository. A longer setting is a setting that cannot name one.
const REPO_PART_MAX: usize = 100;

/// Whether a repository is `owner/name`: the shape `lib/config.sh` checks the
/// setting for, under a ceiling of its own for a part. A setting that is
/// no repository is no repository to ask, which is the 78 of a run that cannot
/// reach GitHub and never a request aimed at something else.
pub fn repo_shaped(repo: &str) -> bool {
    rules::is_repo(repo) && repo.split('/').all(|p| p.len() <= REPO_PART_MAX)
}

/// `TEHAS_REPO`, trimmed: the repository of the instance, or None when the name
/// is unset, empty, or nothing but space. Nothing here asks GitHub, runs a
/// program or writes a file.
pub fn repo() -> Option<String> {
    let v = var("TEHAS_REPO");
    let v = v.trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// The bound of one read of the checkout's own git configuration. A poll and a
/// cycle both ask it before they act, and a git that hangs must not hang
/// either: tehas-dispatch bounded its own read at 30 seconds, and that bound
/// is here now.
pub const GIT_WAIT: Duration = Duration::from_secs(30);

/// What one call of git printed, under `timeout -k 5` of its own bound: None
/// when it failed, printed nothing or ran out of time. As `timeout` does it,
/// because a read of a checkout is never worth waiting for.
fn git_line(dir: &str, args: &[&str]) -> Option<String> {
    let mut all = vec!["-C", dir];
    all.extend_from_slice(args);
    line("git", &all, GIT_WAIT)
}

/// What `program` printed under `timeout -k 5 <bound>`, None when it failed or
/// outlived the bound.
fn line(program: &str, args: &[&str], bound: Duration) -> Option<String> {
    let out = Command::new("timeout")
        .arg("-k")
        .arg("5")
        .arg(bound.as_secs().to_string())
        .arg(program)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| {
        String::from_utf8_lossy(&out.stdout)
            .trim_end_matches('\n')
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::Instant;

    /// The rules quote nothing. Where one does, the mask stands behind it.
    #[cfg(feature = "mask")]
    #[test]
    fn a_reason_with_a_token_in_it_is_masked_whole() {
        let looks = ["ghp", "_kV7qm2Zr9tLw4xB8nC3dF6gH1jK5pQ0sT7uY"].concat();
        assert_eq!(
            invalid("TEHAS_X", &format!("not {looks}")),
            "TEHAS_X is not valid: ***"
        );
        assert_eq!(
            invalid("TEHAS_X", "expected on or off"),
            "TEHAS_X is not valid: expected on or off"
        );
    }

    #[test]
    fn a_failed_word_is_said_below_the_length_of_a_secret() {
        for word in ["Abcdefg", "10s", "8x", "-1", "2.5g"] {
            assert_eq!(failed_word(word, "word 2"), word);
            assert_eq!(named("TEHAS_X", word), format!("TEHAS_X={word}"));
        }
        assert_eq!(folder("TEHAS_X", "/srv/a-long-name"), "/srv/a-long-name");
        for word in ["Abcdefgh", "Abcdefghi", "", "a:b", "a b", "\u{e9}t\u{e9}"] {
            assert_eq!(failed_word(word, "word 2"), "word 2", "{word}");
            assert_eq!(named("TEHAS_X", word), "TEHAS_X", "{word}");
            assert_eq!(folder("TEHAS_X", word), "TEHAS_X", "{word}");
        }
    }

    #[test]
    fn a_repository_is_owner_and_name_under_the_ceiling() {
        let wide = format!("acme/{}", "w".repeat(REPO_PART_MAX));
        let wider = format!("acme/{}", "w".repeat(REPO_PART_MAX + 1));
        for (given, ok) in [
            ("acme/widget", true),
            ("acme-widget/example.product", true),
            ("acme/widget/extra", false),
            ("acme/", false),
            ("/widget", false),
            ("widget", false),
            ("acme/wid get", false),
            ("acme/..%2fetc", false),
            ("", false),
            (wide.as_str(), true),
            (wider.as_str(), false),
        ] {
            assert_eq!(repo_shaped(given), ok, "{given:?}");
        }
    }

    #[test]
    fn edge_names_stay_one_level_deep_when_asked() {
        assert_eq!(
            edge_name("uat-12", "example.org", false),
            "uat-12.example.org"
        );
        assert_eq!(
            edge_name("uat-12", "demo.example.org", true),
            "uat-12-demo.example.org"
        );
        assert_eq!(
            edge_name("item-7", "demo.example.org", true),
            "item-7-demo.example.org"
        );
        assert_eq!(
            edge_name("uat-main", "demo.example.org", false),
            "uat-main.demo.example.org"
        );
        assert_eq!(edge_suffix("", true), "");
    }

    fn given(name: &str) -> String {
        match name {
            "TEHAS_REPO" => "acme/widget".to_string(),
            "SPACES" => "   ".to_string(),
            _ => String::new(),
        }
    }

    #[test]
    fn every_name_set_is_no_refusal() {
        assert_eq!(first_unset(&["TEHAS_REPO"], given), None);
        assert_eq!(first_unset(&[], given), None);
    }

    #[test]
    fn the_first_name_empty_or_only_spaces_is_the_one_said() {
        assert_eq!(
            first_unset(&["TEHAS_REPO", "EMPTY", "SPACES"], given),
            Some("EMPTY")
        );
        assert_eq!(
            first_unset(&["SPACES", "TEHAS_REPO"], given),
            Some("SPACES")
        );
    }

    #[test]
    fn a_name_not_set_is_78() {
        assert_eq!(
            require(&["TEHAS_SETTINGS_TEST_NO_SUCH_NAME"]),
            Err(78),
            "exit 78, no fallback"
        );
    }

    /// A directory git holds as a clone of `url`, with nothing fetched.
    fn checkout_of(url: &str) -> crate::testdir::TestDir {
        let at = crate::testdir::TestDir::new("checkout");
        let git = |args: &[&str]| {
            let done = Command::new("git")
                .arg("-C")
                .arg(at.path())
                .args(args)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
                .unwrap();
            assert!(
                done.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&done.stderr)
            );
        };
        git(&["init", "-q", "-b", "main"]);
        git(&["remote", "add", "origin", url]);
        at
    }

    fn said(dir: &str) -> String {
        dir.to_string()
    }

    #[test]
    fn a_checkout_that_is_not_there_is_refused_by_name() {
        let at = crate::testdir::TestDir::new("no-checkout");
        let gone = at.join("absent").display().to_string();
        assert_eq!(
            checkout_at(&gone, "acme/widget", "/i"),
            Err(format!(
                "tehas: no product checkout at {gone}: clone acme/widget there, or set TEHAS_WORK_REPO in /i/instance.env"
            ))
        );
        assert_eq!(
            checkout_at("", "acme/widget", ""),
            Err("tehas: no product checkout at (unset): clone acme/widget there, or set TEHAS_WORK_REPO in ?/instance.env".to_string())
        );
    }

    #[test]
    fn the_checkout_is_accepted_only_for_the_repository_the_instance_names() {
        for (url, want) in [
            ("https://github.com/acme/widget.git", Ok::<(), String>(())),
            ("https://github.com/acme/widget", Ok::<(), String>(())),
            ("git@github.com:acme/widget.git", Ok::<(), String>(())),
            ("ssh://git@github.com/acme/widget/", Ok::<(), String>(())),
        ] {
            let at = checkout_of(url);
            let dir = said(&at.path().display().to_string());
            assert_eq!(checkout_at(&dir, "acme/widget", "/i"), want, "{url}");
        }
        for (url, seen) in [
            (
                "https://github.com/acme/other.git",
                "https://github.com/acme/other",
            ),
            (
                "git@github.com:notacme/widget.git",
                "git@github.com:notacme/widget",
            ),
            // The account and the password in it are not said.
            (
                "https://bot:kV7-qm2Zr9_tLw4x@h.example/acme/other.git",
                "https://***@h.example/acme/other",
            ),
            (
                "https://kV7-qm2Zr9@tLw4x@h.example:8443/acme/other",
                "https://***@h.example:8443/acme/other",
            ),
        ] {
            let at = checkout_of(url);
            let dir = said(&at.path().display().to_string());
            assert_eq!(
                checkout_at(&dir, "acme/widget", "/i"),
                Err(format!(
                    "tehas: {dir} is a checkout of {seen}, not of acme/widget"
                )),
                "{url}"
            );
        }
        let at = crate::testdir::TestDir::new("bare");
        fs::create_dir(at.join(".git")).unwrap();
        let dir = said(&at.path().display().to_string());
        assert_eq!(
            checkout_at(&dir, "acme/widget", "/i"),
            Err(format!(
                "tehas: {dir} is a checkout of nothing, not of acme/widget"
            ))
        );
    }

    #[test]
    fn the_branch_is_the_setting_or_the_checkouts_origin_head() {
        // The product's git runs in this process: it takes git's mail
        // address from here and never asks the machine for the host's name.
        std::env::set_var("EMAIL", crate::testing::EMAIL);
        assert_eq!(branch_at("release", "", ""), Ok("release".to_string()));
        let upstream = crate::testdir::TestDir::new("upstream");
        let at = crate::testdir::TestDir::new("branch");
        let done = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "init",
                "-q",
                "-b",
                "main",
            ])
            .arg(upstream.path())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .unwrap();
        assert!(done.status.success());
        // The identity is named for the commit too: a runner with no git
        // config of its own has nothing to commit with otherwise.
        let done = Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "first",
            ])
            .current_dir(upstream.path())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .unwrap();
        assert!(done.status.success());
        let done = Command::new("git")
            .args(["clone", "-q"])
            .arg(upstream.path())
            .arg(at.path())
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .unwrap();
        assert!(done.status.success());
        let dir = said(&at.path().display().to_string());
        assert_eq!(branch_at("", &dir, "/i"), Ok("main".to_string()));
        assert_eq!(branch_at("release", &dir, "/i"), Ok("release".to_string()));
    }

    /// Harm: a secret in one of these settings stood in the line, and so in a log.
    #[test]
    fn a_line_names_the_setting_of_a_folder_or_repository_that_cannot_be_used() {
        assert_eq!(instance_file(""), "?/instance.env");
        assert_eq!(instance_file("/i"), "/i/instance.env");
        let bad = "hunter2hunter";
        let file = "the instance.env of TEHAS_INSTANCE_DIR";
        assert_eq!(instance_file(bad), file);
        assert_eq!(
            branch_at("", bad, bad),
            Err(format!("tehas: the default branch of TEHAS_WORK_REPO is unknown: run install.sh, or set TEHAS_BRANCH in {file}"))
        );
        assert_eq!(
            checkout_at(bad, bad, bad),
            Err(format!("tehas: no product checkout at TEHAS_WORK_REPO: clone the repository of TEHAS_REPO there, or set TEHAS_WORK_REPO in {file}"))
        );
    }

    #[test]
    fn a_default_branch_that_is_unknown_names_the_checkout_and_the_file() {
        assert_eq!(
            branch_at("", "/nonexistent", "/i"),
            Err(
                "tehas: the default branch of /nonexistent is unknown: run install.sh, or set TEHAS_BRANCH in /i/instance.env".to_string()
            )
        );
        assert_eq!(
            branch_at("", "", ""),
            Err(
                "tehas: the default branch of the product checkout is unknown: run install.sh, or set TEHAS_BRANCH in ?/instance.env".to_string()
            )
        );
    }

    #[test]
    fn a_read_that_outlives_its_bound_answers_nothing_and_does_not_wait_for_it() {
        let began = Instant::now();
        assert_eq!(line("sleep", &["9"], Duration::from_secs(1)), None);
        assert!(began.elapsed() < Duration::from_secs(5));
        assert_eq!(GIT_WAIT, Duration::from_secs(30));
    }

    /// The two environment names the bot answer reads, held against the
    /// other tests of this binary while a case sets them.
    struct BotEnv {
        _lock: std::sync::MutexGuard<'static, ()>,
        kept: Vec<(&'static str, Option<std::ffi::OsString>)>,
    }

    static BOT_ENV: std::sync::Mutex<()> = std::sync::Mutex::new(());

    impl BotEnv {
        fn set(upstream: Option<&str>, bot: Option<&str>) -> BotEnv {
            let lock = BOT_ENV.lock().unwrap_or_else(|e| e.into_inner());
            let names = ["TEHAS_ADAPTER_UPSTREAM", "TEHAS_BOT_LOGIN"];
            let kept = names
                .iter()
                .map(|n| (*n, env::var_os(n)))
                .collect::<Vec<_>>();
            for (name, value) in names.into_iter().zip([upstream, bot]) {
                match value {
                    Some(v) => env::set_var(name, v),
                    None => env::remove_var(name),
                }
            }
            BotEnv { _lock: lock, kept }
        }
    }

    impl Drop for BotEnv {
        fn drop(&mut self) {
            for (name, value) in &self.kept {
                match value {
                    Some(v) => env::set_var(name, v),
                    None => env::remove_var(name),
                }
            }
        }
    }

    /// The home's `state/github/login`, one line.
    fn write_file_login(home: &Path, login: &str) {
        let p = Home::new(home).state(State::BotLogin);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, format!("{login}\n")).unwrap();
    }

    /// With an upstream named the load is the one answer for who the bot
    /// is, and the load takes the environment's line in place of the file:
    /// a reader of this file sees the line the manager wrote, never the
    /// file's login of its own accord.
    #[test]
    fn with_an_upstream_named_the_environments_line_is_the_bot() {
        let _env = BotEnv::set(
            Some("https://adapter.example.org"),
            Some("acme-gateway[bot]"),
        );
        let d = crate::testdir::TestDir::new("bot-login-line");
        write_file_login(d.path(), "old-app[bot]");
        assert_eq!(bot_login(d.path()).as_deref(), Some("acme-gateway[bot]"));
    }

    /// With an upstream named and no line, none answers: neither the
    /// absent file nor a file of the App's shape stands in for the line,
    /// as accounts answers none to such a run. A line no App owns answers
    /// none too.
    #[test]
    fn with_an_upstream_named_and_no_line_no_login_answers() {
        let _env = BotEnv::set(Some("https://adapter.example.org"), None);
        let d = crate::testdir::TestDir::new("bot-login-none");
        assert_eq!(bot_login(d.path()), None, "no file and no line");
        write_file_login(d.path(), "old-app[bot]");
        assert_eq!(
            bot_login(d.path()),
            None,
            "the file answers no bot of its own"
        );
        env::set_var("TEHAS_BOT_LOGIN", "not-a-bot");
        assert_eq!(bot_login(d.path()), None, "a line of no App's shape");
    }

    /// Without an upstream the file answers as ever: the App-shaped login
    /// it holds, whether or not the environment happens to carry a line.
    #[test]
    fn without_an_upstream_the_file_still_answers() {
        let _env = BotEnv::set(None, None);
        let d = crate::testdir::TestDir::new("bot-login-file");
        assert_eq!(bot_login(d.path()), None, "no file answers none");
        write_file_login(d.path(), "old-app[bot]");
        assert_eq!(bot_login(d.path()).as_deref(), Some("old-app[bot]"));
    }

    /// With an upstream named and a line in the environment, the line is
    /// the adoption answer too, and of the App's shape only: a line the
    /// load would refuse by shape adopts nothing, file or not.
    #[test]
    fn the_adoption_answers_the_line_and_refuses_a_line_of_no_shape() {
        let _env = BotEnv::set(
            Some("https://adapter.example.org"),
            Some("acme-gateway[bot]"),
        );
        let d = crate::testdir::TestDir::new("adopt-line");
        write_file_login(d.path(), "old-app[bot]");
        assert_eq!(
            adoptable_login(d.path()).as_deref(),
            Some("acme-gateway[bot]"),
            "the line the load carries is the adoption answer"
        );
        env::set_var("TEHAS_BOT_LOGIN", "a--b[bot]");
        assert_eq!(
            adoptable_login(d.path()),
            None,
            "a line of no App's shape adopts nothing, file or not"
        );
    }

    /// With an upstream named and no line at all, the file a mint of this
    /// poll wrote after the load answers, kept to the shape of an App: no
    /// poll adopts a login the load would have refused by shape.
    #[test]
    fn the_adoption_takes_a_shaped_file_when_no_line_answers() {
        let _env = BotEnv::set(Some("https://adapter.example.org"), None);
        let d = crate::testdir::TestDir::new("adopt-file");
        assert_eq!(adoptable_login(d.path()), None, "no file and no line");
        write_file_login(d.path(), "a--b[bot]");
        assert_eq!(
            adoptable_login(d.path()),
            None,
            "a file the load would refuse by shape is not adopted"
        );
        write_file_login(d.path(), "acme-app[bot]");
        assert_eq!(
            adoptable_login(d.path()).as_deref(),
            Some("acme-app[bot]"),
            "the login of a mint that wrote the file after the load is adopted"
        );
    }

    /// Without an upstream the file answers the adoption as ever, and the
    /// environment's line stands aside, as it does for the shared answer.
    #[test]
    fn the_adoption_without_an_upstream_keeps_to_the_file() {
        let _env = BotEnv::set(None, Some("other[bot]"));
        let d = crate::testdir::TestDir::new("adopt-no-upstream");
        assert_eq!(adoptable_login(d.path()), None, "no file answers none");
        write_file_login(d.path(), "old-app[bot]");
        assert_eq!(
            adoptable_login(d.path()).as_deref(),
            Some("old-app[bot]"),
            "without an upstream the file answers, line aside"
        );
    }
}
