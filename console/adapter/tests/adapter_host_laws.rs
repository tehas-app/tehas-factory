//! The laws of the adapter host (plugin spec 10.5, tehas-factory #3339):
//! the peer check of a served connection (#4346), the fail-closed load of
//! what the host must be, the accept loop against the served side of the
//! api, the bound of what one host may hold at once, and the fetch-only
//! one-shot of 10.8. The ports' laws over the socket itself, the quiet
//! limits and the handle bound are in the api's `tests/served_laws.rs`;
//! the frame past the profile's bound is refused unsent in the api's
//! `tests/caller_laws.rs`.

pub mod common;

use std::fs;
use std::io::Read;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tehas_adapter::config::{self, Config, COMPONENT, INSTANCE_RECORD, LOGIN_UID, RUN, SOCK_DIR};
use tehas_adapter::fetch;
use tehas_adapter::host::{self, MAX_LIVE};
use tehas_adapter::peer::{self, Cred, Peer};
use tehas_adapter_api::credential::{Args, CredentialHost, Method};
use tehas_adapter_api::lend::{Book, Desk};
use tehas_adapter_api::operator;
use tehas_adapter_api::site::{AdapterSite, LinkBook};
use tehas_adapter_api::sockets::Socket;
use tehas_ports::fake::{FakeSite, World};
use tehas_ports::{self as p, Actor, Caller, Depth, Outcome, Scope, Site};

const C: Caller = Caller::new("test.adapter");

static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// A temporary directory of a case, removed when the case lets go of it:
/// the gate runs the workspace's tests in a TMPDIR that must be left empty.
/// The name stays as short as the counter and the pid allow: a case that
/// binds sockets puts them directly in it, and the kernel gives a socket
/// path at most 107 bytes, however long the gate's TMPDIR is.
struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl std::ops::Deref for Temp {
    type Target = std::path::Path;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// The root a socket directory may sit under: the kernel gives a socket
/// path at most 107 bytes, and the name of the directory and of the
/// longest socket (fifteen bytes) leave room only under a short root. The
/// gate's TMPDIR can be longer than that, so where it is, the cases bind
/// under `/tmp`: a short fixed name, removed by the case as ever.
fn socket_root() -> PathBuf {
    let dir = std::env::temp_dir();
    if dir.as_os_str().len() + 40 < 107 {
        dir
    } else {
        PathBuf::from("/tmp")
    }
}

fn temp() -> Temp {
    let dir = socket_root().join(format!(
        "ah-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&dir)
        .expect("a temporary directory");
    Temp(dir)
}

fn full() -> Actor {
    Actor::Ours(Scope::Full)
}

fn own_uid() -> u32 {
    rustix::process::getuid().as_raw()
}

fn passwd() -> String {
    fs::read_to_string("/etc/passwd").expect("the system's passwd reads")
}

/// The config of a host serving in `sock_dir`, with this very process
/// standing for the login user and the socket directory's own group
/// standing for the instance's.
fn test_config(id: &str, sock_dir: &Path, component: PathBuf) -> Config {
    Config {
        id: id.to_string(),
        sock_dir: sock_dir.to_path_buf(),
        component,
        run: sock_dir.to_path_buf(),
        peer: Peer::Login {
            login_uid: own_uid(),
            login_name: "tehas-user".to_string(),
            group: format!("tehas-{id}"),
            group_gid: fs::metadata(sock_dir)
                .expect("the socket directory answers")
                .gid(),
        },
        group_text: String::new(),
        repo: None,
        upstream: None,
        settings_row: false,
        agent: None,
    }
}

// The peer check of 10.5 and #4346.

#[test]
fn a_group_row_holds_only_its_named_members() {
    let text = "root:x:0:\ntehas-0a1b2c3d:x:4200:tehas-user,other\n";
    assert!(peer::holds(text, "tehas-0a1b2c3d", 4200, "tehas-user"));
    assert!(peer::holds(text, "tehas-0a1b2c3d", 4200, "other"));
    assert!(
        !peer::holds(text, "tehas-0a1b2c3d", 4200, "alice"),
        "a name outside the row's members holds nothing"
    );
    assert!(
        !peer::holds(text, "tehas-0a1b2c3d", 4201, "tehas-user"),
        "a row of another id holds nobody for this instance"
    );
    assert!(!peer::holds(text, "tehas-deadbe", 4200, "tehas-user"));
    let doubled = "tehas-0a1b2c3d:x:4200:tehas-user\ntehas-0a1b2c3d:x:4200:tehas-user\n";
    assert!(
        !peer::holds(doubled, "tehas-0a1b2c3d", 4200, "tehas-user"),
        "two rows of one name read as nothing, not as either"
    );
    let gids = "tehas-0a1b2c3d:x:not-a-number:tehas-user\n";
    assert!(!peer::holds(gids, "tehas-0a1b2c3d", 4200, "tehas-user"));
}

fn want() -> Peer {
    Peer::Login {
        login_uid: 1000,
        login_name: "tehas-user".to_string(),
        group: "tehas-0a1b2c3d".to_string(),
        group_gid: 4200,
    }
}

#[test]
fn the_login_user_of_the_group_is_accepted() {
    let text = "tehas-0a1b2c3d:x:4200:tehas-user\n";
    let as_group = Cred {
        uid: 1000,
        gid: 4200,
    };
    assert_eq!(peer::accepts(&as_group, &want(), ""), Ok(()));
    let as_member = Cred {
        uid: 1000,
        gid: 1000,
    };
    assert_eq!(peer::accepts(&as_member, &want(), text), Ok(()));
}

#[test]
fn another_user_or_a_peer_outside_the_group_is_refused() {
    let text = "tehas-0a1b2c3d:x:4200:tehas-user\n";
    let other = Cred {
        uid: 1001,
        gid: 4200,
    };
    assert!(peer::accepts(&other, &want(), text).is_err());
    let outsider = Cred {
        uid: 1000,
        gid: 1000,
    };
    assert!(peer::accepts(&outsider, &want(), "").is_err());
    // Nothing about a peer the kernel will not name is ever read as allow.
    let cred = UnixStream::pair().expect("a pair");
    let wrong_login = {
        let mut w = want_for_self();
        if let Peer::Login { login_uid, .. } = &mut w {
            *login_uid = own_uid() + 1;
        }
        w
    };
    assert!(peer::check(&cred.0, &wrong_login, "").is_err());
}

fn want_for_self() -> Peer {
    Peer::Login {
        login_uid: own_uid(),
        login_name: config::user_of(&passwd(), own_uid()).expect("the test user is an account"),
        group: format!("tehas-{}", own_uid()),
        group_gid: rustix::process::getgid().as_raw(),
    }
}

#[test]
fn the_kernel_names_the_peer_of_a_real_connection() {
    let (a, b) = UnixStream::pair().expect("a pair");
    let want = want_for_self();
    let cred = peer::cred_of(&a).expect("the peer reads");
    assert_eq!(cred.uid, own_uid());
    assert_eq!(peer::check(&a, &want, ""), Ok(()));
    drop(b);
}

// The load of what the host must be: fail closed, and never under the
// login user's home.

fn system(id: &str) -> String {
    format!(
        "{id}:x:{}:{}::/nowhere:/usr/sbin/nologin\n",
        own_uid(),
        own_uid()
    )
}

/// The four internal names standing in for the bootstrap layout, and the
/// login uid the unit renders: the record names the instance directory,
/// the socket directory answers, the process is the adapter host's user,
/// and this very process stands for the login user.
fn happy(run: &Path, id: &str) -> impl Fn(&str) -> Option<String> + 'static {
    let sock = run.join(id).join("sock");
    fs::create_dir(run.join(id)).expect("the instance run directory");
    fs::DirBuilder::new()
        .mode(0o700)
        .create(&sock)
        .expect("the socket directory");
    let instance = run.join("instance");
    fs::create_dir(&instance).expect("the instance directory");
    let record = run.join("record");
    fs::write(&record, format!(" {} \n", instance.display())).expect("the record");
    let (sock, record, run_dir, component, login) = (
        sock.display().to_string(),
        record.display().to_string(),
        run.join(id).display().to_string(),
        run.join("adapter.wasm").display().to_string(),
        own_uid().to_string(),
    );
    move |name| match name {
        SOCK_DIR => Some(sock.clone()),
        INSTANCE_RECORD => Some(record.clone()),
        RUN => Some(run_dir.clone()),
        COMPONENT => Some(component.clone()),
        LOGIN_UID => Some(login.clone()),
        _ => None,
    }
}

#[test]
fn the_load_takes_the_layout_the_bootstrap_makes() {
    let run = temp();
    let lookup = happy(&run, "0a1b2c3d");
    let login = format!(
        "tehas-user:x:{}:{}::/nowhere:/bin/sh\n",
        own_uid(),
        own_uid()
    );
    let passwd = format!("{}{}", login, system("tehas-ad-0a1b2c3d"));
    let cfg = config::load(&lookup, own_uid(), &passwd, "group:x:1:").expect("the host loads");
    assert_eq!(cfg.id, "0a1b2c3d");
    assert_eq!(cfg.sock_dir, run.join("0a1b2c3d").join("sock"));
    assert_eq!(cfg.run, run.join("0a1b2c3d"));
    assert_eq!(cfg.component, run.join("adapter.wasm"));
    let Peer::Login {
        login_uid,
        login_name,
        group,
        group_gid,
    } = &cfg.peer
    else {
        panic!("the service's peer names the login user");
    };
    assert_eq!(*login_uid, own_uid());
    assert_eq!(login_name, "tehas-user");
    assert_eq!(group, "tehas-0a1b2c3d");
    assert_eq!(
        *group_gid,
        fs::metadata(cfg.sock_dir)
            .expect("the socket directory")
            .gid()
    );
}

/// The instance's repository is the existing setting `TEHAS_REPO`, as
/// the host's environment gives it, trimmed: none where it is not given.
#[test]
fn the_load_takes_the_instances_repository_from_tehas_repo() {
    let passwd = system("tehas-ad-0a1b2c3d");
    let run = temp();
    let cfg =
        config::load(&happy(&run, "0a1b2c3d"), own_uid(), &passwd, "").expect("the host loads");
    assert_eq!(cfg.repo, None);
    let run = temp();
    let inner = happy(&run, "0a1b2c3d");
    let lookup = |name: &str| match name {
        "TEHAS_REPO" => Some(" acme/widgets ".to_string()),
        _ => inner(name),
    };
    let cfg = config::load(&lookup, own_uid(), &passwd, "").expect("the host loads");
    assert_eq!(cfg.repo.as_deref(), Some("acme/widgets"));
}

#[test]
fn the_load_never_reads_the_login_users_home() {
    let run = temp();
    let asked: std::cell::RefCell<Vec<String>> = std::cell::RefCell::new(Vec::new());
    let inner = happy(&run, "0a1b2c3d");
    let lookup = |name: &str| {
        asked.borrow_mut().push(name.to_string());
        inner(name)
    };
    let passwd = system("tehas-ad-0a1b2c3d");
    config::load(&lookup, own_uid(), &passwd, "").expect("the host loads");
    // `TEHAS_REPO` is the instance's repository, and the upstream and its
    // pinned keys are the instance's settings of the upstream path, each
    // from the environment its unit gives it; the credentials' directory
    // is where systemd puts the client certificate and its key.
    // `TEHAS_ADAPTER_FOR` names the project this host is the settings
    // row's for, the one word its credential calls take (tehas-app/
    // tehas-factory#5179); `TEHAS_ADAPTER_AGENT_UID` names the agent of
    // the rows that have one, the uid its socket of its own admits; no
    // other host unit sets either, and a host asked for another word
    // stops at the load.
    let allowed = [
        "TEHAS_ADAPTER_FOR",
        SOCK_DIR,
        INSTANCE_RECORD,
        RUN,
        COMPONENT,
        LOGIN_UID,
        "TEHAS_REPO",
        "TEHAS_ADAPTER_UPSTREAM",
        "TEHAS_ADAPTER_UPSTREAM_SPKI",
        "TEHAS_ADAPTER_AGENT_UID",
        "CREDENTIALS_DIRECTORY",
    ];
    let asked = asked.borrow();
    for name in asked.iter() {
        assert!(
            allowed.contains(&name.as_str()),
            "the load asked for {name}, which no host unit sets"
        );
    }
    assert!(
        !asked.iter().any(|n| n == "HOME"),
        "the load asked for the home, which the unit hides"
    );
    drop(asked);
    // And no file the host is made of names the settings' place, the
    // store's file, or the environment's home paths. Every file under
    // `src`, however deep, since a folder would else hide one.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![root.join("src")];
    let mut texts: Vec<(std::path::PathBuf, String)> = Vec::new();
    while let Some(path) = files.pop() {
        if path.is_dir() {
            for entry in fs::read_dir(&path).expect("the sources read") {
                files.push(entry.expect("an entry").path());
            }
        } else {
            let text = fs::read_to_string(&path).expect("a source reads");
            texts.push((path, text));
        }
    }
    // The one `#[path]` the host holds: its test module takes the runtime
    // laws' fixture. That attribute alone is let through, and the file it
    // names is read with the rest.
    let fixture = "#[path = \"../../tests/common/mod.rs\"]";
    for (path, text) in &mut texts {
        if path.ends_with("src/host/sent_tests.rs") && text.contains(fixture) {
            *text = text.replacen(fixture, "", 1);
        }
    }
    let common = root.join("tests/common/mod.rs");
    let text = fs::read_to_string(&common).expect("the fixture reads");
    texts.push((common, text));
    // The state word is put together here so that this file, too,
    // holds no place of the home layout (R1, the home-layout count).
    let state = ["sta", "te/"].concat();
    // The same rule against the other ways in: no read of the home
    // from the environment at all (the whole of it, or one named by a
    // constant), and no use of the core module that knows
    // the home's layout or of the state store's module (10.5).
    let home_var = ["env::var(\"HO", "ME\")"].concat();
    let home_var_os = ["env::var_os(\"HO", "ME\")"].concat();
    let home_vars = ["env::var", "s"].concat();
    let home_word = ["\"", "HOME", "\""].concat();
    let home_dir = ["home_", "dir"].concat();
    let store_mod = ["::sto", "re::"].concat();
    for (path, text) in &texts {
        for forbidden in [
            ".config",
            "tehas.db",
            "/home/",
            "TEHAS_HOME",
            state.as_str(),
            home_var.as_str(),
            home_var_os.as_str(),
            home_vars.as_str(),
            home_word.as_str(),
            home_dir.as_str(),
            store_mod.as_str(),
        ] {
            assert!(
                !text.contains(forbidden),
                "{} names {forbidden}, which belongs to the login user's home",
                path.display()
            );
        }
        if let Err(why) = home_modules(text) {
            panic!("{} {why}", path.display());
        }
    }
}

/// Whether a source reaches the two core modules that know the login
/// user's home, read as written and through every `use` of the crate:
/// each item of a grouped `use`, nested groups too, so
/// `tehas_core::{mark, home}` hides nothing, a comment or a raw name
/// inside a path hides nothing, no glob of the crate, and no alias of it,
/// which would let a later path name them unseen (10.5). A name a macro
/// fills in after `tehas_core::` and a `#[path]` attribute, which reads a
/// module from any file, are refused whatever they name.
fn home_modules(text: &str) -> Result<(), String> {
    let settings = ["tehas_core::set", "tings"].concat();
    let home_mod = ["tehas_core::ho", "me"].concat();
    if path_attribute(&use_tokens(text)) {
        return Err("reads a module through a path attribute, which the scan cannot follow".into());
    }
    let (uses, aliased) = core_uses(text);
    if aliased {
        return Err("names tehas_core by another name, which would hide its modules".into());
    }
    if uses.iter().any(|p| p.contains('$')) {
        return Err(
            "names a module of tehas_core a macro fills in, which the scan cannot read".into(),
        );
    }
    for forbidden in [settings.as_str(), home_mod.as_str()] {
        // A glob of the crate brings both modules in by their own
        // names, so it reaches them too.
        let reached = uses.iter().any(|p| {
            *p == forbidden || p.starts_with(&format!("{forbidden}::")) || *p == "tehas_core::*"
        });
        if text.contains(forbidden) || reached {
            return Err(format!(
                "reaches {forbidden}, which belongs to the login user's home"
            ));
        }
    }
    Ok(())
}

#[test]
fn the_scan_of_the_home_modules_refuses_each_form_planted_here() {
    // Each form compiles, and each reaches a home module: the scan that
    // keeps them out of the host must see every one.
    let (home, settings) = (["ho", "me"].concat(), ["set", "tings"].concat());
    let reaching = [
        format!("use tehas_core::{{mark, {home}}};"),
        format!("use tehas_core::{{mark, {settings}::Thing}};"),
        format!("use tehas_core::{{mark, {{x, {home}::Y}}}};"),
        format!("use tehas_core::{{mark, r#{settings}::Thing}};"),
        "use tehas_core::*;".to_string(),
        "use tehas_core::{*};".to_string(),
        "use tehas_core as c;".to_string(),
        "extern crate tehas_core as c;".to_string(),
        "use tehas_core::{self as c};".to_string(),
        "use {tehas_core as c};".to_string(),
        format!("use tehas_core::r#{home};"),
        format!("use tehas_core::/* gap */{settings};"),
        format!("use tehas_core:: // gap\n    {home} as h2;"),
        format!("use tehas_core::/* a /* nested */ gap */{home};"),
        format!("use r#tehas_core::{home};"),
        format!("let s = \"//\"; use tehas_core::r#{home};"),
        format!("let c = '\"'; use tehas_core::r#{home};"),
        format!("let s = r#\"//\"#; use tehas_core::r#{home};"),
        format!("fn f<'a>(x: &'a str) {{}} use tehas_core::r#{home};"),
        format!("macro_rules! m {{ ($x:ident) => {{ use tehas_core::$x; }} }} m!({home});"),
        format!(
            "macro_rules! m {{ ($x:ident) => {{ use tehas_core::{{mark, $x}}; }} }} m!({home});"
        ),
        format!("#[path = \"../../core/src/{home}.rs\"] mod h;"),
        format!("#![path = \"../../core/src/{home}.rs\"]"),
        format!("#[cfg_attr(all(), path = \"../../core/src/{home}.rs\")] mod h;"),
    ];
    for text in &reaching {
        assert!(home_modules(text).is_err(), "the scan missed: {text}");
    }
    for text in [
        "use tehas_core::mark;",
        "use tehas_core::{mark, grant::Origin};",
        "let s = \"tehas_core::{mark}\"; // tehas_core as c",
        "#[derive(Debug)] struct S { path: u8 }",
        "macro_rules! m { ($x:ident) => { let $x = 1; } }",
    ] {
        assert!(home_modules(text).is_ok(), "the scan refused: {text}");
    }
}

/// The words of a source that a `use` tree or an attribute is made of:
/// names, `::`, the braces, brackets, commas, `*`, `#`, `!` and `$`. Comments are dropped, a raw name `r#x` is read
/// as `x`, and a string or a character is one token that ends a tree, as
/// is everything else.
fn use_tokens(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let at = |i: usize| chars.get(i).copied();
    let word_char = |c: char| c.is_alphanumeric() || c == '_';
    let mut tokens = Vec::new();
    let mut i = 0;
    while let Some(c) = at(i) {
        if c == '/' && at(i + 1) == Some('/') {
            while at(i).is_some_and(|c| c != '\n') {
                i += 1;
            }
        } else if c == '/' && at(i + 1) == Some('*') {
            // Block comments nest.
            let mut depth = 0;
            while i < chars.len() {
                if at(i) == Some('/') && at(i + 1) == Some('*') {
                    depth += 1;
                    i += 2;
                } else if at(i) == Some('*') && at(i + 1) == Some('/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if c == '"' {
            i += 1;
            while let Some(c) = at(i) {
                i += if c == '\\' { 2 } else { 1 };
                if c == '"' {
                    break;
                }
            }
            tokens.push(String::new());
        } else if c == '\'' {
            // A character, or else a lifetime or a label, whose name
            // reads on as a word.
            if at(i + 1) == Some('\\') {
                i += 3;
                while at(i).is_some_and(|c| c != '\'') {
                    i += 1;
                }
                i += 1;
            } else if at(i + 2) == Some('\'') {
                i += 3;
            } else {
                i += 1;
            }
            tokens.push(String::new());
        } else if word_char(c) {
            let start = i;
            while at(i).is_some_and(word_char) {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            let raw = matches!(word.as_str(), "r" | "br" | "cr");
            let hashes = chars[i..].iter().take_while(|&&c| c == '#').count();
            if raw && at(i + hashes) == Some('"') {
                // A raw string: it ends at a quote and as many hashes.
                let close: Vec<char> = std::iter::once('"')
                    .chain(std::iter::repeat_n('#', hashes))
                    .collect();
                i += hashes + 1;
                while i < chars.len() && !chars[i..].starts_with(&close) {
                    i += 1;
                }
                i += close.len();
                tokens.push(String::new());
            } else if word == "r" && hashes == 1 && at(i + 1).is_some_and(word_char) {
                // A raw name: the name alone.
                i += 1;
                let start = i;
                while at(i).is_some_and(word_char) {
                    i += 1;
                }
                tokens.push(chars[start..i].iter().collect());
            } else {
                tokens.push(word);
            }
        } else if c == ':' && at(i + 1) == Some(':') {
            i += 2;
            tokens.push("::".to_string());
        } else {
            if matches!(c, '{' | '}' | ',' | '*' | ';' | '#' | '!' | '[' | ']' | '$') {
                tokens.push(c.to_string());
            } else if !c.is_whitespace() {
                tokens.push(String::new());
            }
            i += 1;
        }
    }
    tokens
}

/// Whether an attribute, outer or inner, names `path` anywhere in it, as
/// `#[path = ..]` and `#[cfg_attr(.., path = ..)]` do.
fn path_attribute(tokens: &[String]) -> bool {
    let mut depth = 0usize;
    for (i, t) in tokens.iter().enumerate() {
        let opens = t == "["
            && match i.checked_sub(1).map(|j| tokens[j].as_str()) {
                Some("#") => true,
                Some("!") => i >= 2 && tokens[i - 2] == "#",
                _ => false,
            };
        match t.as_str() {
            "[" if opens || depth > 0 => depth += 1,
            "]" if depth > 0 => depth -= 1,
            "path" if depth > 0 => return true,
            _ => {}
        }
    }
    false
}

/// Every path a source reaches through `tehas_core`, each item of a
/// grouped `use` (nested groups too) spelled out whole, and whether the
/// crate is ever named by an alias (`use tehas_core as c`, `extern crate
/// tehas_core as c`, `use tehas_core::{self as c}`).
fn core_uses(text: &str) -> (Vec<String>, bool) {
    let tokens = use_tokens(text);
    let mut uses = Vec::new();
    let mut aliased = false;
    for (i, t) in tokens.iter().enumerate() {
        if t != "tehas_core" {
            continue;
        }
        match tokens.get(i + 1).map(String::as_str) {
            Some("as") => aliased = true,
            Some("::") => {
                use_tree(&tokens, i + 2, "tehas_core", &mut uses, &mut aliased);
            }
            _ => {}
        }
    }
    (uses, aliased)
}

/// Reads the `use` tree at `tokens[at]` under `prefix`, adding each path
/// it names to `uses`; answers where the tree ends.
fn use_tree(
    tokens: &[String],
    at: usize,
    prefix: &str,
    uses: &mut Vec<String>,
    aliased: &mut bool,
) -> usize {
    match tokens.get(at).map(String::as_str) {
        Some("{") => {
            let mut at = at + 1;
            loop {
                match tokens.get(at).map(String::as_str) {
                    Some("}") => return at + 1,
                    Some(",") => at += 1,
                    None => return at,
                    Some(_) => {
                        let next = use_tree(tokens, at, prefix, uses, aliased);
                        // A tree that read nothing would loop: step past it.
                        at = next.max(at + 1);
                    }
                }
            }
        }
        Some(word) if !word.is_empty() && word != "::" && word != "}" && word != "," => {
            let path = if word == "self" {
                prefix.to_string()
            } else {
                format!("{prefix}::{word}")
            };
            match tokens.get(at + 1).map(String::as_str) {
                Some("::") => use_tree(tokens, at + 2, &path, uses, aliased),
                Some("as") => {
                    if path == "tehas_core" {
                        *aliased = true;
                    }
                    uses.push(path);
                    at + 3
                }
                _ => {
                    uses.push(path);
                    at + 1
                }
            }
        }
        _ => at + 1,
    }
}

/// The real program over the happy layout and `upstream`, the settings
/// of the upstream path: its exit status and what it told stderr, with
/// the socket directory, which must stay empty. A program still running
/// after twenty seconds is killed and answers None.
fn run_host(upstream: &[(&str, &std::ffi::OsStr)]) -> (Option<i32>, String, Vec<PathBuf>) {
    use std::process::{Command, Stdio};
    let run = temp();
    let layout = happy(&run, "id-one");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_tehas-adapter"));
    cmd.env_clear()
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    for name in [SOCK_DIR, INSTANCE_RECORD, RUN, COMPONENT, LOGIN_UID] {
        cmd.env(name, layout(name).expect("the layout names it"));
    }
    for (name, value) in upstream {
        cmd.env(name, value);
    }
    let mut child = cmd.spawn().expect("the host starts");
    let until = std::time::Instant::now() + Duration::from_secs(20);
    let status = loop {
        if let Some(status) = child.try_wait().expect("the host is asked") {
            break status.code();
        }
        if std::time::Instant::now() > until {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut told = String::new();
    if let Some(mut err) = child.stderr.take() {
        let _ = err.read_to_string(&mut told);
    }
    let sock = PathBuf::from(layout(SOCK_DIR).expect("the layout names it"));
    let bound = fs::read_dir(&sock)
        .expect("the socket directory reads")
        .map(|e| e.expect("an entry").path())
        .collect();
    (status, told, bound)
}

/// The adapter host carries the code host's own plugin, without which a
/// factory does no work: it starts and serves on a host that gives it none
/// of its unit's protections, as this process has none. Neither its unit
/// nor the fetch's asks for one before the program starts.
#[test]
fn the_host_starts_without_a_protection_in_force() {
    assert!(
        tehas_core::plugin::fences::own(Path::new("/proc/self")).is_err(),
        "the tests run with every protection in force, so this law sees nothing"
    );
    let (status, told, bound) = run_host(&[]);
    assert_eq!(status, None, "the host ended: {told}");
    assert!(!bound.is_empty(), "the host serves: {told}");
    for unit in [
        include_str!("../../../host/plugins/tehas-ad.service"),
        include_str!("../../../host/plugins/tehas-af.service"),
    ] {
        for ask in ["ExecStartPre", "ExecCondition", "Assert"] {
            assert!(!unit.lines().any(|l| l.starts_with(ask)), "{ask}");
        }
    }
}

/// 5.3: a host told to send through an upstream whose client key the unit
/// did not load stops with 78 before it binds a socket, and names the
/// credential it lacks.
#[test]
fn the_host_with_an_upstream_and_no_client_key_stops_78() {
    let creds = temp();
    let pin = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    let (status, told, bound) = run_host(&[
        ("TEHAS_ADAPTER_UPSTREAM", "https://upstream.test".as_ref()),
        ("TEHAS_ADAPTER_UPSTREAM_SPKI", pin.as_ref()),
        ("CREDENTIALS_DIRECTORY", creds.as_os_str()),
    ]);
    assert_eq!(status, Some(78), "{told}");
    assert!(told.contains("upstream-key"), "{told}");
    assert!(bound.is_empty(), "no socket is bound: {bound:?}");
}

/// An upstream setting that is no UTF-8 stops the host with 78: it is
/// never read as unset, which would be the direct path.
#[test]
fn an_upstream_setting_that_is_no_utf8_stops_78() {
    use std::os::unix::ffi::OsStrExt;
    for name in ["TEHAS_ADAPTER_UPSTREAM", "TEHAS_ADAPTER_UPSTREAM_SPKI"] {
        let value = std::ffi::OsStr::from_bytes(b"https://up\xffstream.test");
        let (status, told, bound) = run_host(&[(name, value)]);
        assert_eq!(status, Some(78), "{name}: {told}");
        assert!(told.contains(name), "{name}: {told}");
        assert!(bound.is_empty(), "{name}: no socket is bound: {bound:?}");
    }
}

/// The credentials' directory is read on the upstream path alone: one
/// that is no UTF-8 leaves a direct host to start and serve as before,
/// and stops a host with an upstream with 78, naming it.
#[test]
fn a_credentials_directory_that_is_no_utf8_stops_only_the_upstream_path() {
    use std::os::unix::ffi::OsStrExt;
    let dir = std::ffi::OsStr::from_bytes(b"/run/credentials/up\xffstream");
    let (status, told, bound) = run_host(&[("CREDENTIALS_DIRECTORY", dir)]);
    assert!(!told.contains("CREDENTIALS_DIRECTORY"), "{told}");
    assert_eq!(status, None, "the direct host still serves: {told}");
    assert!(
        !bound.is_empty(),
        "the direct host bound its sockets: {told}"
    );
    let pin = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    let (status, told, bound) = run_host(&[
        ("TEHAS_ADAPTER_UPSTREAM", "https://upstream.test".as_ref()),
        ("TEHAS_ADAPTER_UPSTREAM_SPKI", pin.as_ref()),
        ("CREDENTIALS_DIRECTORY", dir),
    ]);
    assert_eq!(status, Some(78), "{told}");
    assert!(told.contains("CREDENTIALS_DIRECTORY"), "{told}");
    assert!(bound.is_empty(), "no socket is bound: {bound:?}");
}

#[test]
fn a_host_without_a_rendered_login_uid_stops() {
    let run = temp();
    let lookup = happy(&run, "0a1b2c3d");
    let passwd = system("tehas-ad-0a1b2c3d");
    let no_uid = |n: &str| (n != LOGIN_UID).then(|| lookup(n)).flatten();
    let why = config::load(&no_uid, own_uid(), &passwd, "")
        .expect_err("the unit renders the login uid; without it the host has no callers");
    assert!(why.contains(LOGIN_UID), "the word names the way in: {why}");
    let not_a_uid = |n: &str| {
        if n == LOGIN_UID {
            Some("tehas-user".to_string())
        } else {
            lookup(n)
        }
    };
    let why = config::load(&not_a_uid, own_uid(), &passwd, "")
        .expect_err("a name where the unit renders a uid stops the host");
    assert!(why.contains(LOGIN_UID), "the word names the way in: {why}");
    assert!(
        why.contains("tehas-user"),
        "the word quotes what came: {why}"
    );
}

#[test]
fn the_host_never_asks_the_instance_directory() {
    // The host's own unit hides the instance directory (ProtectHome and
    // InaccessiblePaths), and the rendered login uid stands where a stat
    // of it stood: the host loads whole with the directory gone, so the
    // record is read and its directory is not.
    let run = temp();
    let lookup = happy(&run, "0a1b2c3d");
    fs::remove_dir_all(run.join("instance")).expect("the instance goes");
    let passwd = system("tehas-ad-0a1b2c3d");
    let cfg = config::load(&lookup, own_uid(), &passwd, "")
        .expect("the host loads with the instance hidden");
    let Peer::Login {
        login_uid,
        login_name,
        ..
    } = &cfg.peer
    else {
        panic!("the service's peer names the login user");
    };
    assert_eq!(*login_uid, own_uid());
    assert_eq!(login_name, "tehas-ad-0a1b2c3d");
}

#[test]
fn an_account_that_is_no_adapter_host_without_a_socket_directory_stops() {
    let lookup: fn(&str) -> Option<String> = |_| None;
    let passwd = system("alice");
    let why = config::load(&lookup, own_uid(), &passwd, "").expect_err("alice is no adapter host");
    assert!(why.contains("tehas-ad-"), "the word names the rule: {why}");
    assert!(why.contains(SOCK_DIR), "the word names the way in: {why}");
}

#[test]
fn a_missing_or_malformed_record_or_socket_directory_stops_the_load() {
    let run = temp();
    let inner = happy(&run, "0a1b2c3d");
    let passwd = system("tehas-ad-0a1b2c3d");
    let no_record = |n: &str| (n != INSTANCE_RECORD).then(|| inner(n)).flatten();
    let no_sock = |n: &str| (n != SOCK_DIR).then(|| inner(n)).flatten();
    assert!(config::load(&no_record, own_uid(), &passwd, "").is_err());
    assert!(config::load(&no_sock, own_uid(), &passwd, "").is_err());
    let relative = run.join("relative-record");
    fs::write(&relative, "work/instance\n").expect("the record");
    let lookup = |n: &str| {
        if n == INSTANCE_RECORD {
            Some(relative.display().to_string())
        } else {
            inner(n)
        }
    };
    assert!(config::load(&lookup, own_uid(), &passwd, "").is_err());
    assert_eq!(
        config::instance_dir("  /srv/i \n").as_deref(),
        Some("/srv/i")
    );
    assert!(config::instance_dir("work/i").is_none());
    assert!(config::instance_dir("").is_none());
    assert!(config::instance_dir("/srv/i/").is_none());
    assert!(config::instance_dir("/srv//i").is_none());
}

/// Root renders this release's unit only after the update, so a host that
/// crosses runs the new program under the unit 2.1 left. The fixture is what
/// the bootstrap.sh of v2.1.0 renders; a setting it does not give is absent
/// here too, and only the places of the layout stand in for the host's own.
#[test]
fn the_2_1_unit_text_starts_the_host() {
    let run = temp();
    let layout = happy(&run, "0a1b2c3d");
    let pem = Path::new("tests/fixtures/upstream");
    fs::copy(pem.join("client-long.pem"), run.join("upstream-cert")).expect("the cert");
    fs::copy(pem.join("client-long-key.pem"), run.join("upstream-key")).expect("the key");
    let wasm = common::component(common::Kind::LeftBoard);
    fs::write(run.join("adapter.wasm"), wasm).expect("the component");
    let unit = include_str!("fixtures/v2.1.0-ad.service")
        .replace("LOGIN_UID=1000", &format!("LOGIN_UID={}", own_uid()));
    let lookup = |n: &str| match n {
        SOCK_DIR | INSTANCE_RECORD | RUN | COMPONENT => layout(n),
        "CREDENTIALS_DIRECTORY" => Some(run.display().to_string()),
        _ => unit.lines().find_map(|l| {
            let given = l.strip_prefix("Environment=")?.trim_matches('"');
            Some(given.strip_prefix(n)?.strip_prefix('=')?.to_string())
        }),
    };
    let cfg = config::load(&lookup, own_uid(), &system("tehas-ad-0a1b2c3d"), "")
        .expect("the 2.1 unit starts the host");
    assert_eq!(cfg.repo.as_deref(), Some("acme/widgets"));
    assert!(cfg.upstream.is_some() && cfg.agent.is_none());
    let _threads = host::bind_and_serve(&cfg, runtime(&cfg)).expect("the sockets bind");
    AdapterSite::connect(&cfg.sock_dir, Socket::Console, Ok(None)).expect("the host answers");
}

// The accept loop: the peer before a frame, the bound of what one host
// holds, and the served side answering whole.

#[test]
fn a_connection_whose_peer_is_not_the_login_user_is_closed_unread() {
    let sock = temp();
    let mut cfg = test_config("0a1b2c3d", &sock, sock.join("absent.wasm"));
    if let Peer::Login { login_uid, .. } = &mut cfg.peer {
        *login_uid = own_uid() + 1;
    }
    let _threads = host::bind_and_serve(&cfg, runtime(&cfg)).expect("the sockets bind");
    let stream = UnixStream::connect(sock.join(tehas_adapter_api::sockets::NAMES[0]))
        .expect("the connect goes through the file's group");
    closed(&stream);
}

/// The host's peer check refuses a caller it does not admit, such as a
/// user missing the instance's group, with the same close as a refusal
/// past a bound: the connection is closed unread before any count is
/// taken. The caller cannot tell the two apart, so the preflight's stop
/// says both in the words a status run retries on, and the run's one
/// more ask is refused the same way, promptly, with nothing answered and
/// nothing of its work sent; the host's own log names the peer.
#[test]
fn a_caller_the_host_does_not_admit_reads_as_closed_unread_and_its_one_more_ask_sends_nothing() {
    use std::time::Instant;
    use tehas_adapter_api::caller::{closed_unread, CLOSED_UNREAD};
    let sock = temp();
    let mut cfg = test_config("0a1b2c3d", &sock, sock.join("absent.wasm"));
    if let Peer::Login { login_uid, .. } = &mut cfg.peer {
        *login_uid = own_uid() + 1;
    }
    let _threads = host::bind_and_serve(&cfg, runtime(&cfg)).expect("the sockets bind");
    assert!(
        CLOSED_UNREAD.contains("past a bound") && CLOSED_UNREAD.contains("does not admit"),
        "the words say what the caller saw, not which refusal it was: {CLOSED_UNREAD}"
    );
    for ask in ["the run's first ask", "its one more ask"] {
        let asked = Instant::now();
        let Err(down) = AdapterSite::connect(&sock, Socket::Console, Ok(None)) else {
            panic!("{ask}: a host that does not admit the caller is no site");
        };
        assert!(closed_unread(&down.why), "{ask}: {}", down.why);
        assert!(
            down.why
                .starts_with("the adapter host refused the realm question: "),
            "{ask}: {}",
            down.why
        );
        assert!(
            down.why.contains(Socket::Console.name()),
            "{ask}: {}",
            down.why
        );
        assert!(
            asked.elapsed() < Duration::from_secs(4),
            "{ask}: the refusal is no wait: {:?}",
            asked.elapsed()
        );
    }
    let stream = UnixStream::connect(sock.join(Socket::Console.name()))
        .expect("the connect goes through the file's group");
    closed(&stream);
}

fn runtime(cfg: &Config) -> Arc<host::Runtime> {
    common::runtime(cfg)
}

/// The host closed this end without an answer: nothing was read, and a
/// caller reads the close as a host that is not there, never as an answer.
fn closed(mut stream: &UnixStream) {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .expect("a read timeout");
    let mut byte = [0u8; 1];
    let got = stream.read(&mut byte);
    assert!(
        matches!(got, Ok(0)),
        "the host closed the connection unread: {got:?}"
    );
}

#[test]
fn a_host_without_a_component_answers_as_one_that_cannot_be_reached() {
    let sock = temp();
    let cfg = test_config("0a1b2c3d", &sock, sock.join("absent.wasm"));
    let rt = runtime(&cfg);
    assert!(rt.held().is_some(), "a missing component holds the adapter");
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Mcp, Ok(None));
    for got in [
        site.tickets(&full(), C).err(),
        site.identity(&full(), C).err(),
        site.board(&full(), C).err(),
    ]
    .into_iter()
    .flatten()
    {
        assert_eq!(
            got,
            Outcome::Unavailable {
                why: tehas_ports::Passing::Unreachable,
                sent: tehas_ports::Sent::No,
            },
            "no handle of a held adapter answers, and nothing is sent"
        );
    }
    assert!(site.realms().is_empty() && site.meter().is_empty());
}

/// A book that gives the same links at every call.
struct Gives(Book);

impl LinkBook for Gives {
    fn book(&self) -> Result<Book, String> {
        Ok(self.0.clone())
    }
}

/// The host makes the adapter of each connection with the links the
/// connection's calls carry, not a stand in of its own
/// (tehas-app/tehas-factory#4494). The component leaves the board to the
/// host and answers ticket #7; a blueprint read of it traps. The caller's
/// rows link blueprint 7 to no ticket, so the join reads none, where a
/// join by number would read blueprint 7 and fail.
#[test]
fn the_host_builds_the_adapter_with_the_connections_links() {
    let sock = temp();
    fs::write(
        sock.join("adapter.wasm"),
        common::component(common::Kind::LeftBoard),
    )
    .expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("adapter.wasm"));
    let _threads = host::bind_and_serve(&cfg, runtime(&cfg)).expect("the sockets bind");
    let other = p::TicketKey::Key(p::KeyText::new("PROJ-1").expect("a key"));
    let rows = Book::Rows(vec![(other, p::BlueprintNo::new(9).expect("a number"))]);
    let site = AdapterSite::connect_linked(
        &sock,
        Socket::Dispatch,
        Ok(None),
        None,
        Arc::new(Gives(rows)),
    )
    .expect("the host answers");
    let mut board = site
        .board(&full(), C)
        .expect("the board is left to the host");
    let seven = p::TicketKey::Number(std::num::NonZeroU64::new(7).expect("a number"));
    let item = board
        .work_item(&seven, &p::BoardAsk::new(Depth::Cut { notes: 0 }))
        .expect("the join reads the ticket and, by the links, no blueprint");
    assert_eq!(item.ticket.digest.key, seven);
    assert_eq!(item.ticket.digest.link.as_str(), common::LEFT_LINK);
    assert!(item.blueprints.is_empty(), "{:?}", item.blueprints);
}

#[test]
fn a_component_that_will_not_compile_holds_the_adapter() {
    let sock = temp();
    fs::write(sock.join("absent.wasm"), b"not a component").expect("the bytes go");
    let cfg = test_config("0a1b2c3d", &sock, sock.join("absent.wasm"));
    let rt = runtime(&cfg);
    assert!(rt.held().expect("the why is kept").contains("does not"));
    let _threads = host::bind_and_serve(&cfg, rt).expect("the sockets bind");
    let site = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    assert_eq!(
        site.tickets(&full(), C).err(),
        Some(Outcome::Unavailable {
            why: tehas_ports::Passing::Unreachable,
            sent: tehas_ports::Sent::No,
        })
    );
}

#[test]
fn the_served_side_answers_the_ports_whole_through_the_host_loop() {
    let sock = temp();
    let world = World::same_item().ticket(1, |t| t.title("a ticket"));
    let fake = Arc::new(FakeSite::new(&world));
    let cfg = test_config("0a1b2c3d", &sock, sock.join("absent.wasm"));
    let make = {
        let fake = fake.clone();
        move |_: &_| fake.clone() as Arc<dyn p::Site>
    };
    let _threads = host::bind_and_serve_with(&cfg, make).expect("the sockets bind");
    let caller = operator::site_at(&sock, Socket::Dispatch, Ok(None));
    assert_eq!(caller.realms(), fake.realms());
    let want = fake
        .tickets(&full(), C)
        .expect("the fake opens")
        .ticket(&world.key(1), Depth::Cut { notes: 0 }, None)
        .expect("the fake answers");
    let got = caller
        .tickets(&full(), C)
        .expect("the socket opens")
        .ticket(&world.key(1), Depth::Cut { notes: 0 }, None)
        .expect("the socket answers");
    assert_eq!(got.digest.key, want.digest.key);
    assert_eq!(
        got.digest.title, want.digest.title,
        "the title crossed whole"
    );
    // The socket decides the port set, never the frame: mcp is reads only.
    let mcp = operator::site_at(&sock, Socket::Mcp, Ok(None));
    assert_eq!(
        mcp.ticket_writes(&full(), C).err(),
        Some(Outcome::Forbidden)
    );
    assert_eq!(mcp.realms(), fake.realms());
}

/// The host's loop served by the fake's world, with the caller's view of
/// one of its sockets: the handles are the host's own, never a stand-in
/// (tehas-app/tehas-factory#5603).
fn gate_serving(world: &World) -> (Temp, Vec<std::thread::JoinHandle<()>>, Arc<FakeSite>) {
    let sock = temp();
    let fake = Arc::new(FakeSite::new(world));
    let cfg = test_config("0a1b2c3d", &sock, sock.join("absent.wasm"));
    let make = {
        let fake = fake.clone();
        move |_: &_| fake.clone() as Arc<dyn p::Site>
    };
    let threads = host::bind_and_serve_with(&cfg, make).expect("the sockets bind");
    (sock, threads, fake)
}

/// A private project lets the account with the access in and no other:
/// the gate asks its one question of the identity handle, the answer is
/// false, and the account's own standing opens the door. The gate's own
/// socket serves no code host, so it may not ask the facts itself
/// (tehas-app/tehas-factory#5603).
#[test]
fn a_private_project_lets_the_account_with_the_access_in() {
    let world = World::new()
        .private()
        .with_account("alice", p::AccountKind::Person, p::Standing::Read)
        .with_account("bob", p::AccountKind::Person, p::Standing::None);
    let alice = world
        .account("alice", p::Realm::CodeHost)
        .id
        .clone()
        .unwrap();
    let bob = world.account("bob", p::Realm::CodeHost).id.clone().unwrap();
    let (sock, _threads, _fake) = gate_serving(&world);
    let gate = operator::site_at(&sock, Socket::PluginGate, Ok(None));
    let by = Actor::Ours(Scope::Read);
    let mut h = gate
        .identity(&by, C)
        .expect("the gate's socket serves the identity");
    assert_eq!(
        h.public(),
        Ok(false),
        "the private word: access decides, and it is the account's own"
    );
    assert_eq!(
        h.standing(&alice),
        Ok(p::Standing::Read),
        "the account with the access enters through the same handle"
    );
    assert_eq!(
        h.standing(&bob),
        Ok(p::Standing::None),
        "the account without it has nothing to be let in by"
    );
    assert_eq!(
        gate.code_host(&by, C).err(),
        Some(Outcome::Forbidden),
        "the facts stay forbidden to the gate's own socket"
    );
}

/// A public project admits everyone the access levels cover before any
/// account is asked, and the person's handle and the stranger's get no
/// more by the new word than the project's own fact: the person stays
/// signed out on this socket and no other port opens for it
/// (tehas-app/tehas-factory#5603).
#[test]
fn a_public_project_admits_before_any_account_is_asked() {
    let world = World::new().person("p1", "carol");
    let (sock, _threads, _fake) = gate_serving(&world);
    let gate = operator::site_at(&sock, Socket::PluginGate, Ok(None));
    let mut h = gate
        .identity(&Actor::Ours(Scope::Read), C)
        .expect("the gate's socket serves the identity");
    assert_eq!(
        h.public(),
        Ok(true),
        "the public word: everyone holds the read already"
    );
    assert_eq!(
        gate.identity(&Actor::Person(p::PersonKey::new("p1")), C)
            .map(|_| ()),
        Err(Outcome::SignedOut),
        "the person's handle stays signed out on the gate's socket, as today"
    );
    assert_eq!(
        gate.tickets(&Actor::Ours(Scope::Read), C).err(),
        Some(Outcome::Forbidden),
        "the stranger's socket stays shut to every port the word does not open"
    );
}

#[test]
fn past_its_bound_the_host_closes_a_further_connection_unread() {
    let sock = temp();
    let world = World::same_item();
    let fake = Arc::new(FakeSite::new(&world));
    let cfg = test_config("0a1b2c3d", &sock, sock.join("absent.wasm"));
    let make = {
        let fake = fake.clone();
        move |_: &_| fake.clone() as Arc<dyn p::Site>
    };
    let _threads = host::bind_and_serve_with(&cfg, make).expect("the sockets bind");
    // The dispatcher's socket takes its kept place and every shared one,
    // the console's and MCP's their kept places: the whole host. Each
    // socket keeps its own share (agent_laws.rs).
    use tehas_adapter_api::sockets::{Socket, KEPT_EACH, MAX_SHARED};
    let path = sock.join(Socket::Dispatch.name());
    let mut held = Vec::new();
    let fill = [
        (Socket::Dispatch, KEPT_EACH + MAX_SHARED),
        (Socket::Console, KEPT_EACH),
        (Socket::Mcp, KEPT_EACH),
    ];
    for (socket, n) in fill {
        for _ in 0..n {
            let stream = UnixStream::connect(sock.join(socket.name())).expect("a caller connects");
            held.push(stream);
            // The accept loop registers a connection before the next connect
            // arrives: the delay is the loop's own work, generously timed.
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    assert_eq!(held.len(), MAX_LIVE);
    for name in tehas_adapter_api::sockets::NAMES {
        let extra = UnixStream::connect(sock.join(name)).expect("the file admits the connect");
        closed(&extra);
    }
    // Freeing a place lets the next caller through.
    drop(held);
    std::thread::sleep(Duration::from_millis(200));
    let mut next = UnixStream::connect(&path).expect("a caller connects");
    let mut byte = [0u8; 1];
    next.set_read_timeout(Some(Duration::from_secs(1)))
        .expect("a read timeout");
    assert!(
        next.read(&mut byte).is_err(),
        "a freed place holds an open connection, not a closed one"
    );
}

// The fetch-only one-shot of 10.8.

fn run_config(run: &Path) -> Config {
    Config {
        id: "0a1b2c3d".to_string(),
        sock_dir: run.join("sock"),
        component: run.join("adapter.wasm"),
        run: run.to_path_buf(),
        peer: want(),
        group_text: String::new(),
        repo: None,
        upstream: None,
        settings_row: false,
        agent: None,
    }
}

#[test]
fn an_empty_spool_is_the_run_going_well() {
    let run = temp();
    fs::create_dir(run.join("fetch")).expect("the spool");
    assert_eq!(fetch::run(&run_config(&run)), Ok(()));
}

#[test]
fn a_job_of_no_known_format_is_refused_not_fetched() {
    let run = temp();
    fs::create_dir(run.join("fetch")).expect("the spool");
    fs::write(run.join("fetch").join("zebra.job"), "x").expect("a job");
    fs::write(run.join("fetch").join("alpha.job"), "x").expect("another job");
    let why = fetch::run(&run_config(&run)).expect_err("no format is known yet");
    assert!(
        why.contains("alpha.job") && why.contains("zebra.job"),
        "{why}"
    );
    assert!(
        why.contains("refused"),
        "the word says nothing was fetched: {why}"
    );
}

#[test]
fn a_spool_that_will_not_open_stops_the_run() {
    let run = temp();
    let why = fetch::run(&run_config(&run)).expect_err("with no spool nothing is fetched");
    assert!(why.contains("fetch"), "the word names the spool: {why}");
}

// The entry laws of the carried figure: the vetted entry holds the
// carrier as a field of its chosen row, and the installed table must
// carry a figure only under the route, the variable, the read and the
// pair that very row names. A table that carries elsewhere, or not at
// all where none is named, is refused when the host opens, with the
// reason the row gives.

/// The carrier's table: the read of one item by its number, and the
/// remove of one waiting list that carries the figure the read answered,
/// under the entry's one writing port.
const CARRIER_TABLE: &str = concat!(
    r#"{"mapping": 1, "origins": [{"id": "api", "host": "api.example.com", "credential": "none"}], "#,
    r#""routes": ["#,
    r#"{"operation": "issues.get", "kind": "rest", "method": "GET", "#,
    r#""path": "/repos/{owner}/{repo}/items/{number}", "origin": "api", "keys": [], "#,
    r#""pools": ["calls"], "credential": "none", "variables": ["#,
    r#"{"name": "owner", "ty": "text(100)", "source": "instance"}, "#,
    r#"{"name": "repo", "ty": "text(100)", "source": "instance"}, "#,
    r#"{"name": "number", "ty": "number", "source": "adapter"}]}, "#,
    r#"{"operation": "issues.unwait", "kind": "rest", "method": "DELETE", "#,
    r#""path": "/repos/{owner}/{repo}/items/{no}/dependencies/blocked_by/{issue_id}", "#,
    r#""origin": "api", "keys": [], "pools": ["writes"], "credential": "none", "variables": ["#,
    r#"{"name": "owner", "ty": "text(100)", "source": "instance"}, "#,
    r#"{"name": "repo", "ty": "text(100)", "source": "instance"}, "#,
    r#"{"name": "no", "ty": "number", "source": "intent"}, "#,
    r#"{"name": "issue_id", "ty": "number", "source": "carried"}]}], "#,
    r#""methods": {"ticket-writes.unwait": {"credential": "none", "writes": 1, "#,
    r#""operations": ["issues.get", "issues.unwait"]}}}"#,
);

/// The reach that names the carrier whole.
const CARRIER_REACH: &str = concat!(
    r#"{"roots": [{"origin": "api", "path": "/repos/{owner}/{repo}", "barred": []}], "#,
    r#""chosen": [{"method": "DELETE", "#,
    r#""path": "/repos/{owner}/{repo}/items/{no}/dependencies/blocked_by/{issue_id}", "#,
    r#""carried": {"variable": "issue_id", "read": "issues.get", "field": "id", "#,
    r#""read_arg": "number", "write_arg": "no"}}]}"#,
);

/// The same reach with the row holding no carrier: the write still
/// stands, but no figure of the table is the row's.
const CARRIER_REACH_UNNAMED: &str = concat!(
    r#"{"roots": [{"origin": "api", "path": "/repos/{owner}/{repo}", "barred": []}], "#,
    r#""chosen": [{"method": "DELETE", "#,
    r#""path": "/repos/{owner}/{repo}/items/{no}/dependencies/blocked_by/{issue_id}"}]}"#,
);

/// The vetted entry holds the carrier row whole: the host opens on the
/// installed table whose figure the row names, route, variable, read
/// and pair, and a table whose carrier the reach does not name is
/// refused at the open, whole, with the row's own reason.
#[test]
fn the_entry_holds_the_carrier_row_and_refuses_a_carrier_it_does_not_name() {
    let dir = temp();
    let cfg = test_config("carry", &dir.0, dir.0.join("adapter.wasm"));
    fs::write(&cfg.component, common::component(common::Kind::Ask)).expect("the component goes");
    let open = |reach: &str| common::runtime_words(&cfg, CARRIER_TABLE, reach);
    let rt = open(CARRIER_REACH).expect("the engine starts");
    assert_eq!(rt.held(), None, "the named carrier is held whole");
    let why = open(CARRIER_REACH_UNNAMED)
        .expect("the engine starts")
        .held()
        .expect("a carrier of no named row holds the adapter")
        .to_string();
    assert!(
        why.contains("a carried figure of no route and variable the entry's reach names"),
        "{why}"
    );
    // A row that names the write but not the figure's variable names no
    // carrier either: the host holds the send to words the row gives,
    // and a figure the row does not name has none to hold it to.
    let misspelt = CARRIER_REACH.replace("\"variable\": \"issue_id\"", "\"variable\": \"figure\"");
    let why = open(&misspelt)
        .expect("the engine starts")
        .held()
        .expect("the figure of no named variable holds the adapter")
        .to_string();
    assert!(
        why.contains("a carried figure of no route and variable the entry's reach names"),
        "{why}"
    );
}

// The credential desk of the host's side of the port (#5179): the
// gate's socket serves no credential call, and `for` rides the frame
// of the settings row's host alone, on the methods that take it. The
// laws' table routes no credential method, so a call that stands the
// host's own rules ends at the host that cannot route it.

fn cred_args() -> Args {
    Args {
        scope: None,
        name: Some("tehas-group".to_string()),
        code: None,
        back: None,
    }
}

/// The desk of a host that serves the laws' component, with the `for`
/// rule of the settings row's host or of every other, and the temporary
/// directory that holds the component and its table.
fn cred_desk(settings_row: bool) -> (host::CredentialDesk, Temp) {
    let dir = temp();
    fs::write(
        dir.0.join("adapter.wasm"),
        common::component(common::Kind::Ask),
    )
    .expect("the component goes");
    let cfg = test_config("0a1b2c3d", &dir.0, dir.0.join("adapter.wasm"));
    let desk = host::CredentialDesk::new(runtime(&cfg), None, settings_row);
    (desk, dir)
}

#[test]
fn the_gate_sockets_desk_serves_no_credential_call() {
    let (desk, _dir) = cred_desk(true);
    let lending = Desk::new(Duration::from_secs(60));
    assert_eq!(
        desk.credential(
            Socket::PluginGate,
            Method::App,
            &cred_args(),
            None,
            None,
            &lending,
        ),
        Err(Outcome::Forbidden),
        "the plugin gate's plugin carries no credential export, and the sign-in answer is the host's own"
    );
}

#[test]
fn for_rides_the_frame_of_the_settings_rows_host_alone() {
    let (plain, _dir) = cred_desk(false);
    let lending = Desk::new(Duration::from_secs(60));
    assert_eq!(
        plain.credential(
            Socket::Cycle,
            Method::App,
            &cred_args(),
            Some("acme/widgets"),
            None,
            &lending,
        ),
        Err(Outcome::Refused(p::Refusal::Invalid)),
        "a host that is not the settings row's takes no for"
    );
}

#[test]
fn a_method_that_takes_no_for_refuses_it() {
    let (desk, _dir) = cred_desk(true);
    let lending = Desk::new(Duration::from_secs(60));
    assert_eq!(
        desk.credential(
            Socket::Cycle,
            Method::IsGroup,
            &cred_args(),
            Some("acme/widgets"),
            None,
            &lending,
        ),
        Err(Outcome::Refused(p::Refusal::Invalid)),
        "is-group names its account, never a second project"
    );
    let mint = Args {
        scope: Some(Scope::Read),
        name: None,
        code: None,
        back: None,
    };
    assert_eq!(
        desk.credential(
            Socket::Cycle,
            Method::Mint,
            &mint,
            Some("acme/widgets"),
            None,
            &lending,
        ),
        Err(Outcome::Refused(p::Refusal::Invalid)),
        "a mint takes for under the files scope alone"
    );
}

#[test]
fn a_for_must_read_as_a_repository() {
    let (desk, _dir) = cred_desk(true);
    let lending = Desk::new(Duration::from_secs(60));
    assert_eq!(
        desk.credential(
            Socket::Cycle,
            Method::App,
            &cred_args(),
            Some("not a repository"),
            None,
            &lending,
        ),
        Err(Outcome::Refused(p::Refusal::Invalid)),
        "the for of a frame reads as the instance's own word, or the call is refused"
    );
}

#[test]
fn the_settings_rows_host_lets_a_frame_it_rules_through() {
    let (desk, _dir) = cred_desk(true);
    let lending = Desk::new(Duration::from_secs(60));
    let mint = Args {
        scope: Some(Scope::Files),
        name: None,
        code: None,
        back: None,
    };
    for (method, args, for_project) in [
        (Method::App, cred_args(), Some("acme/widgets")),
        (Method::Mint, mint.clone(), Some("acme/widgets")),
        (Method::App, cred_args(), None),
    ] {
        assert_eq!(
            desk.credential(Socket::Cycle, method, &args, for_project, None, &lending),
            Err(Outcome::Refused(p::Refusal::Unsupported)),
            "the call stands the host's own rules and ends at the table that routes no credential method: {:?}",
            method.word()
        );
    }
}
