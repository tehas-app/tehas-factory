//! xtask: the development tasks of this repository, behind the scripts in
//! scripts/ that exec it.
//!
//! Usage:
//!   xtask select-tests --root <dir> <path>...
//!   xtask collect-changelog --script <path> <argument>...
//!   xtask release-notes --script <path> <argument>...
//!   xtask pack-release --script <path> <argument>...
//!   xtask tag-release --script <path> <argument>...
//!   xtask tag-deploy --script <path> <argument>...
//!   xtask polyfills --script <path> <argument>...
//!   xtask pins check --root <dir>
//!   xtask pins move --root <dir> [--release vX.Y.Z[-beta.N]]
//!   xtask test --root <dir> [path...]
//!   xtask kani-shard <kani-list.json> <index> <count>
//!   xtask lean-test --root <dir> <file>
//!   xtask lean-roster --root <dir> --report <file>
//!   xtask plugin-types --root <dir>
//!   xtask plugin-shapes --root <dir>
//!   xtask adapter-shapes --root <dir>
//!   xtask adapter-wit [--check] --root <dir>
//!   xtask adapter-component --root <dir> --component <file>
//!   xtask adapter-fetch [--root <dir>]
//!   xtask gen-text-fixtures --out <fixtures dir>
//!   xtask engine-check --wit <dir> --listing <file> --engine <file>
//!
//! select-tests is scripts/select-tests.sh: src/select.rs says what it prints.
//! pack-release is scripts/pack-release.sh, whose header (the --script) is its
//! usage: src/pack.rs. tag-release is scripts/tag-release.sh, the same way:
//! src/tag.rs; it works in the checkout two levels above the --script.
//! tag-deploy is scripts/tag-deploy.sh, the same way: src/deploy.rs.
//! collect-changelog is scripts/collect-changelog.sh, the same way:
//! src/changelog.rs; its default changelog is the CHANGELOG.md two levels
//! above the --script. polyfills is scripts/polyfills.sh, the same way:
//! src/polyfills.rs; its default tree is the checkout two levels above the
//! --script. pins is the release's move of the pinned tools to the newest
//! release of the major each has: src/pins/; its anonymous code host reads
//! come from the wiring in this file, the budget kept in the home's ledger
//! where a home is set and in a place of its own under the system's temp
//! directory where none is. test
//! is scripts/test.sh: src/run.rs. Each check of its pool runs as
//! `xtask test-task`, a process of this program's own. kani-shard is the
//! release gate's proofs job: src/kani.rs. lean-test and lean-roster are the
//! test commands of .pi/work.json: src/lean.rs. plugin-types writes
//! api/tehas.d.ts from api/wit: src/plugin_types.rs. plugin-shapes writes
//! api/wit/shapes-2.0.0.txt from api/wit, and adapter-shapes writes
//! api/adapter/shapes-3.0.0.txt from api/adapter: src/shapes.rs. adapter-wit
//! writes api/adapter/adapter.wit from console/ports, or with --check holds
//! the file against it: src/adapter_wit.rs. adapter-component holds a built
//! component to the adapter's world: src/adapter_component.rs.
//! adapter-fetch brings the pinned adapter's files into a checkout:
//! src/adapter_fetch.rs; the release workflow's fetch step calls it.
//! gen-text-fixtures renders
//! the dispatcher's text fixtures from tests/fixtures/text-spec.json:
//! src/gen.rs. engine-check is the check
//! .github/workflows/engine.yml runs on the plugin engine it built:
//! src/engine.rs.
//!
//! Exit: what the task says; 64 a task or an argument it does not know;
//! kani-shard 65 a list or a shard it refuses.

use std::path::PathBuf;
use std::process::ExitCode;

mod adapter_component;
mod adapter_fetch;
mod adapter_wit;
mod changelog;
mod deploy;
mod engine;
mod gen;
mod kani;
mod lean;
mod notes;
mod pack;
mod pins;
mod plugin_types;
mod polyfills;
mod run;
mod select;
mod shapes;
mod tag;

fn main() -> ExitCode {
    // A task's arguments are paths, taken as bytes.
    let os: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if os.first().is_some_and(|a| a == "test-task") {
        return ExitCode::from(run::task(&os[1..]));
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("select-tests") => select_tests(&args[1..]),
        Some("pack-release") => pack_release(&args[1..]),
        Some("tag-release") => tag_release(&args[1..]),
        Some("tag-deploy") => tag_deploy(&args[1..]),
        Some("collect-changelog") => collect_changelog(&args[1..]),
        Some("release-notes") => release_notes(&args[1..]),
        Some("polyfills") => polyfills(&args[1..]),
        Some("pins") => pins_task(&args[1..]),
        Some("test") => test(&args[1..]),
        Some("kani-shard") => kani_shard(&args[1..]),
        Some("lean-test") => lean_test(&args[1..]),
        Some("lean-roster") => lean_roster(&args[1..]),
        Some("config-check") => config_check(&args[1..]),
        Some("plugin-types") => plugin_types(&args[1..]),
        Some("plugin-shapes") => shapes_task("plugin-shapes", &shapes::PLUGIN, &args[1..]),
        Some("adapter-shapes") => shapes_task("adapter-shapes", &shapes::ADAPTER, &args[1..]),
        Some("adapter-wit") => adapter_wit(&args[1..]),
        Some("adapter-component") => adapter_component::run(&args[1..]),
        Some("adapter-fetch") => adapter_fetch::run(&args[1..]),
        Some("gen-text-fixtures") => gen::run(&args[1..]),
        Some("engine-check") => engine_check(&args[1..]),
        _ => {
            eprintln!("xtask: usage: xtask select-tests --root <dir> <path>...");
            eprintln!("       xtask pack-release --script <path> <argument>...");
            eprintln!("       xtask tag-release --script <path> <argument>...");
            eprintln!("       xtask tag-deploy --script <path> <argument>...");
            eprintln!("       xtask collect-changelog --script <path> <argument>...");
            eprintln!("       xtask release-notes --script <path> <argument>...");
            eprintln!("       xtask polyfills --script <path> <argument>...");
            eprintln!("       xtask pins check --root <dir>");
            eprintln!("       xtask pins move --root <dir> [--release vX.Y.Z[-beta.N]]");
            eprintln!("       xtask test --root <dir> [path...]");
            eprintln!("       xtask kani-shard <kani-list.json> <index> <count>");
            eprintln!("       xtask lean-test --root <dir> <file>");
            eprintln!("       xtask lean-roster --root <dir> --report <file>");
            eprintln!("       xtask config-check --settings <instance dir> [--env <file>]");
            eprintln!("       xtask plugin-types --root <dir>");
            eprintln!("       xtask plugin-shapes --root <dir>");
            eprintln!("       xtask adapter-shapes --root <dir>");
            eprintln!("       xtask adapter-wit [--check] --root <dir>");
            eprintln!("       xtask adapter-component --root <dir> --component <file>");
            eprintln!("       xtask adapter-fetch [--root <dir>]");
            eprintln!("       xtask gen-text-fixtures --out <fixtures dir>");
            eprintln!("       xtask engine-check --wit <dir> --listing <file> --engine <file>");
            ExitCode::from(64)
        }
    }
}

fn workspace(root: &std::path::Path) -> Option<Vec<lean::Target>> {
    let all = select::test_targets(&select::cargo_metadata(root)?)?;
    Some(
        all.into_iter()
            .map(|(package, target, file)| lean::Target {
                package,
                target,
                file,
            })
            .collect(),
    )
}

/// `config-check --settings <dir> [--env <file>]`: an instance's settings
/// held against this version's load (tehas_ops::settings::config_check),
/// with `<file>` standing for the host's ~/.config/tehas/env. 78 before
/// anything is read when the directory is not given or is not there, or the
/// file is given and is not there; then 0 on a pass and 78 on a fail.
fn config_check(args: &[String]) -> ExitCode {
    const USAGE: &str = "xtask: usage: xtask config-check --settings <instance dir> [--env <file>]";
    let (mut dir, mut env) = (None, None);
    for pair in args.chunks(2) {
        let slot = match pair {
            [flag, _] if flag == "--settings" => &mut dir,
            [flag, _] if flag == "--env" => &mut env,
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(78);
            }
        };
        if slot.replace(pair[1].as_str()).is_some() {
            eprintln!("{USAGE}");
            return ExitCode::from(78);
        }
    }
    let Some(dir) = dir else {
        eprintln!("{USAGE}");
        return ExitCode::from(78);
    };
    if !std::path::Path::new(dir).is_dir() {
        eprintln!("xtask: config-check: no instance directory at {dir}");
        return ExitCode::from(78);
    }
    if let Some(file) = env.filter(|f| !std::path::Path::new(f).is_file()) {
        eprintln!("xtask: config-check: no env file at {file}");
        return ExitCode::from(78);
    }
    let (lines, pass) = tehas_ops::settings::config_check(dir, env, "bash");
    for line in lines {
        tehas_core::outln!("{line}");
    }
    ExitCode::from(if pass { 0 } else { 78 })
}

/// `engine-check`: src/engine.rs. Prints the name the engine is published
/// under; 1 with each refusal on stderr; 64 usage.
fn engine_check(args: &[String]) -> ExitCode {
    match engine::check(args) {
        Ok(name) => {
            tehas_core::outln!("{name}");
            ExitCode::SUCCESS
        }
        Err((code, why)) => {
            eprintln!("{why}");
            ExitCode::from(code)
        }
    }
}

/// `plugin-types --root <dir>`: api/tehas.d.ts from api/wit, under `<dir>`.
fn plugin_types(args: &[String]) -> ExitCode {
    let [flag, root] = args else {
        eprintln!("xtask: usage: xtask plugin-types --root <dir>");
        return ExitCode::from(64);
    };
    if flag != "--root" {
        eprintln!("xtask: usage: xtask plugin-types --root <dir>");
        return ExitCode::from(64);
    }
    match plugin_types::write(std::path::Path::new(root)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: plugin-types: {e}");
            ExitCode::from(1)
        }
    }
}

/// `plugin-shapes --root <dir>`: api/wit/shapes-2.0.0.txt from api/wit;
/// `adapter-shapes --root <dir>`: api/adapter/shapes-3.0.0.txt from
/// api/adapter; each under `<dir>`.
fn shapes_task(task: &str, package: &shapes::Package, args: &[String]) -> ExitCode {
    let [flag, root] = args else {
        eprintln!("xtask: usage: xtask {task} --root <dir>");
        return ExitCode::from(64);
    };
    if flag != "--root" {
        eprintln!("xtask: usage: xtask {task} --root <dir>");
        return ExitCode::from(64);
    }
    match shapes::write(package, std::path::Path::new(root)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {task}: {e}");
            ExitCode::from(1)
        }
    }
}

/// `adapter-wit [--check] --root <dir>`: api/adapter/adapter.wit from
/// console/ports, under `<dir>`; with `--check` it writes nothing and holds
/// the file against what the tree renders.
fn adapter_wit(args: &[String]) -> ExitCode {
    let (check, rest) = match args {
        [flag, rest @ ..] if flag == "--check" => (true, rest),
        rest => (false, rest),
    };
    let [flag, root] = rest else {
        eprintln!("xtask: usage: xtask adapter-wit [--check] --root <dir>");
        return ExitCode::from(64);
    };
    if flag != "--root" {
        eprintln!("xtask: usage: xtask adapter-wit [--check] --root <dir>");
        return ExitCode::from(64);
    }
    let root = std::path::Path::new(root);
    let done = if check {
        adapter_wit::check(root)
    } else {
        adapter_wit::write(root)
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: adapter-wit: {e}");
            ExitCode::from(1)
        }
    }
}

fn lean_test(args: &[String]) -> ExitCode {
    let [flag, root, file] = args else {
        eprintln!("xtask: usage: xtask lean-test --root <dir> <file>");
        return ExitCode::from(64);
    };
    if flag != "--root" {
        eprintln!("xtask: usage: xtask lean-test --root <dir> <file>");
        return ExitCode::from(64);
    }
    let root = PathBuf::from(root);
    let Some(all) = workspace(&root) else {
        eprintln!(
            "xtask: lean-test: cargo metadata failed in {}",
            root.display()
        );
        return ExitCode::from(1);
    };
    let prefix = format!("{}/", root.display());
    let file = file.strip_prefix(&prefix).unwrap_or(file);
    ExitCode::from(lean::run_test(&root, &all, file))
}

fn lean_roster(args: &[String]) -> ExitCode {
    let [f1, root, f2, report] = args else {
        eprintln!("xtask: usage: xtask lean-roster --root <dir> --report <file>");
        return ExitCode::from(64);
    };
    if f1 != "--root" || f2 != "--report" {
        eprintln!("xtask: usage: xtask lean-roster --root <dir> --report <file>");
        return ExitCode::from(64);
    }
    let root = PathBuf::from(root);
    let Some(all) = workspace(&root) else {
        eprintln!(
            "xtask: lean-roster: cargo metadata failed in {}",
            root.display()
        );
        return ExitCode::from(2);
    };
    ExitCode::from(lean::run_roster(&root, &all, std::path::Path::new(report)))
}

fn select_tests(args: &[String]) -> ExitCode {
    let (root, paths) = match args {
        [flag, root, paths @ ..] if flag == "--root" => (PathBuf::from(root), paths),
        _ => {
            eprintln!("xtask: select-tests needs --root <dir>");
            return ExitCode::from(64);
        }
    };
    if paths.is_empty() {
        eprintln!("usage: scripts/select-tests.sh <path>...");
        return ExitCode::from(64);
    }
    let metadata = || select::cargo_metadata(&root);
    for line in select::select(&root, paths, metadata) {
        tehas_core::outln!("{line}");
    }
    ExitCode::SUCCESS
}

fn pack_release(args: &[String]) -> ExitCode {
    let (script, rest) = match args {
        [flag, script, rest @ ..] if flag == "--script" => (script, rest),
        _ => {
            eprintln!("xtask: pack-release needs --script <path>");
            return ExitCode::from(64);
        }
    };
    let parsed = match pack::parse(rest) {
        Ok(p) => p,
        Err(f) => return refuse(f),
    };
    let a = match parsed {
        pack::Parsed::Help => {
            let text = std::fs::read_to_string(script).unwrap_or_default();
            tehas_core::out!("{}", pack::help(&text));
            return ExitCode::SUCCESS;
        }
        pack::Parsed::Run(a) => a,
    };
    let root = std::env::var("TEHAS_PACK_ROOT").ok();
    match pack::pack(&a, root.as_deref(), &pwd()) {
        Ok(p) => {
            tehas_core::outln!("{}", p.tarball);
            tehas_core::outln!("{}", p.sha_line);
            ExitCode::SUCCESS
        }
        Err(f) => refuse(f),
    }
}

fn tag_release(args: &[String]) -> ExitCode {
    let (script, rest) = match args {
        [flag, script, rest @ ..] if flag == "--script" => (PathBuf::from(script), rest),
        _ => {
            eprintln!("xtask: tag-release needs --script <path>");
            return ExitCode::from(64);
        }
    };
    let a = match tag::parse(rest, &pwd()) {
        Ok(tag::Parsed::Run(a)) => a,
        Ok(tag::Parsed::Help) => {
            let text = std::fs::read_to_string(&script).unwrap_or_default();
            tehas_core::out!("{}", pack::help(&text));
            return ExitCode::SUCCESS;
        }
        Err(msg) => {
            eprintln!("tag-release: {msg}");
            return ExitCode::from(64);
        }
    };
    let root = pack::logical(&pwd(), &script.join("../.."));
    let hosts = tag::Operator::new();
    let programs = tag::Programs {
        console: std::env::var_os("TEHAS_CONSOLE"),
        path: None,
    };
    ExitCode::from(tag::run(&a, &root, &hosts, &programs))
}

fn tag_deploy(args: &[String]) -> ExitCode {
    let (script, rest) = match args {
        [flag, script, rest @ ..] if flag == "--script" => (PathBuf::from(script), rest),
        _ => {
            eprintln!("xtask: tag-deploy needs --script <path>");
            return ExitCode::from(64);
        }
    };
    let a = match deploy::parse(rest) {
        Ok(deploy::Parsed::Run(a)) => a,
        Ok(deploy::Parsed::Help) => {
            let text = std::fs::read_to_string(&script).unwrap_or_default();
            tehas_core::out!("{}", pack::help(&text));
            return ExitCode::SUCCESS;
        }
        Err(msg) => {
            eprintln!("tag-deploy: {msg}");
            return ExitCode::from(64);
        }
    };
    let root = pack::logical(&pwd(), &script.join("../.."));
    let ssh = deploy::ssh_command(std::env::var("TEHAS_SSH").ok().as_deref());
    ExitCode::from(deploy::run(&a, &mut deploy::Real::new(&root, ssh)))
}

fn collect_changelog(args: &[String]) -> ExitCode {
    let (script, rest) = match args {
        [flag, script, rest @ ..] if flag == "--script" => (PathBuf::from(script), rest),
        _ => {
            eprintln!("xtask: collect-changelog needs --script <path>");
            return ExitCode::from(64);
        }
    };
    let a = match changelog::parse(rest) {
        Ok(changelog::Parsed::Run(a)) => a,
        Ok(changelog::Parsed::Help) => {
            let text = std::fs::read_to_string(&script).unwrap_or_default();
            tehas_core::out!("{}", pack::help(&text));
            return ExitCode::SUCCESS;
        }
        Err(msg) => {
            eprintln!("collect-changelog: {msg}");
            return ExitCode::from(64);
        }
    };
    let default = pack::logical(&pwd(), &script.join("../../CHANGELOG.md"));
    ExitCode::from(changelog::run(&a, &default))
}

fn release_notes(args: &[String]) -> ExitCode {
    let (script, rest) = match args {
        [flag, script, rest @ ..] if flag == "--script" => (PathBuf::from(script), rest),
        _ => {
            eprintln!("xtask: release-notes needs --script <path>");
            return ExitCode::from(64);
        }
    };
    let a = match notes::parse(rest) {
        Ok(notes::Parsed::Run(a)) => a,
        Ok(notes::Parsed::Help) => {
            let text = std::fs::read_to_string(&script).unwrap_or_default();
            tehas_core::out!("{}", pack::help(&text));
            return ExitCode::SUCCESS;
        }
        Err(msg) => {
            eprintln!("release-notes: {msg}");
            return ExitCode::from(64);
        }
    };
    let default = pack::logical(&pwd(), &script.join("../../CHANGELOG.md"));
    ExitCode::from(notes::run(&a, &default))
}

fn polyfills(args: &[String]) -> ExitCode {
    let (script, rest) = match args {
        [flag, script, rest @ ..] if flag == "--script" => (PathBuf::from(script), rest),
        _ => {
            eprintln!("xtask: polyfills needs --script <path>");
            return ExitCode::from(64);
        }
    };
    let usage = || pack::help(&std::fs::read_to_string(&script).unwrap_or_default());
    let a = match polyfills::parse(rest) {
        Ok(polyfills::Parsed::Run(a)) => a,
        Ok(polyfills::Parsed::Help) => {
            tehas_core::out!("{}", usage());
            return ExitCode::SUCCESS;
        }
        Err(polyfills::Bad::Usage) => {
            eprint!("{}", usage());
            return ExitCode::from(64);
        }
        Err(polyfills::Bad::Say(msg)) => {
            eprintln!("polyfills: {msg}");
            return ExitCode::from(64);
        }
    };
    let root = match &a.root {
        Some(r) => pack::logical(&pwd(), r),
        None => pack::logical(&pwd(), &script.join("../..")),
    };
    ExitCode::from(polyfills::run(&a, &root))
}

/// `pins check|move --root <dir> [--release <tag>]`: src/pins/. Its
/// anonymous code host reads come from [`anon_code_host`], the wiring of
/// this program's own.
fn pins_task(args: &[String]) -> ExitCode {
    ExitCode::from(pins::main(args, &anon_code_host))
}

/// The code host handle of the pins move for the public project `repo`
/// (`owner/name`), for its releases and tags: no credential and no gh to
/// run. Its budget is kept in the home's ledger when a home is set, and,
/// when none is, in a fresh private place of its own under the system's
/// temp directory that the run removes when it ends, so a release run
/// needs no home to move the pins. The runner source refuses, since an
/// anonymous handle runs no gh.
fn anon_code_host(repo: &str) -> tehas_ports::Got<Box<dyn tehas_ports::CodeHost + Send>> {
    use std::sync::Arc;
    use tehas_ports::{Actor, Caller, Outcome, Refusal, Site};
    let make: tehas_github::MakeRunner = Arc::new(|_| Err(Outcome::Refused(Refusal::Unsupported)));
    let site = tehas_github::GitHubSite::new(repo, "", None, make);
    let ledger: Arc<dyn tehas_ports::Ledger> = match tehas_core::home::Home::from_env() {
        Some(home) => Arc::new(tehas_core::ledger::FileLedger::new(&home)),
        None => {
            Arc::new(ScratchLedger::fresh().map_err(|_| Outcome::Refused(Refusal::Unsupported))?)
        }
    };
    let curl = curl_on_path().map_or_else(tehas_github::Curl::new, tehas_github::Curl::at);
    site.with_anonymous_curl(curl, ledger, Arc::new(StderrNotices))
        .code_host(&Actor::Anonymous, Caller::new("pins"))
}

/// curl as the operator's PATH finds it, so the pins read uses the same
/// curl the run's other steps do; `Curl::new` stands where PATH has none.
fn curl_on_path() -> Option<std::path::PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .map(|d| d.join("curl"))
        .find(|p| tehas_core::file::runnable(p))
}

/// The file ledger of a place of its own that goes away with it: the pins
/// budget place when no home is set. Its directory is made afresh for every
/// handle, so no name exists for another account to plant anything at, and
/// its `state/` is made too, so the ledger is up from the first read. The
/// whole directory is removed when the handle drops, so a run leaves nothing
/// behind.
struct ScratchLedger {
    ledger: tehas_core::ledger::FileLedger,
    dir: std::path::PathBuf,
}

impl ScratchLedger {
    /// A fresh private directory under the system's temp dir with its
    /// `state/` made inside, mode 700. Making it fails when anything already
    /// holds the name, which is what O_EXCL does for a file: a name won here
    /// belongs to this run alone, so nothing could have been planted in it.
    /// A name already held is dropped rather than cleared, since it is not
    /// this run's to touch. The mode is only ever narrowed by the umask,
    /// never widened, so another account can never enter the place.
    fn fresh() -> std::io::Result<ScratchLedger> {
        use std::fs;
        use std::os::unix::fs::DirBuilderExt;
        use std::sync::atomic::{AtomicU32, Ordering};
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let base = std::env::temp_dir();
        let me = std::process::id();
        // The name is not a secret, it does not need to be: making the
        // directory fails when anything already holds the name, so a held
        // name is passed over and the next one tried. A place is never
        // opened where this run did not make it.
        for _ in 0..32u32 {
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let dir = base.join(format!("tehas-pins-ledger-{me}-{number}"));
            match fs::DirBuilder::new().mode(0o700).create(&dir) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
            let home = tehas_core::home::Home::new(&dir);
            let state = home.state_dir();
            if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&state) {
                let _ = fs::remove_dir_all(&dir);
                return Err(e);
            }
            return Ok(ScratchLedger {
                ledger: tehas_core::ledger::FileLedger::new(&home),
                dir,
            });
        }
        Err(std::io::Error::other(
            "no private place is free for the pins budget",
        ))
    }
}

impl Drop for ScratchLedger {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl tehas_ports::Ledger for ScratchLedger {
    fn budget(
        &self,
        host: &tehas_ports::HostId,
        holder: &tehas_ports::Holder,
        pool: tehas_ports::Pool,
    ) -> Result<Option<tehas_ports::Budget>, tehas_ports::LedgerDown> {
        self.ledger.budget(host, holder, pool)
    }

    fn put_budget(
        &self,
        host: &tehas_ports::HostId,
        holder: &tehas_ports::Holder,
        pool: tehas_ports::Pool,
        b: tehas_ports::Budget,
    ) -> Result<(), tehas_ports::LedgerDown> {
        self.ledger.put_budget(host, holder, pool, b)
    }

    fn health(
        &self,
        host: &tehas_ports::HostId,
        whose: &tehas_ports::Whose,
    ) -> Result<tehas_ports::HealthState, tehas_ports::LedgerDown> {
        self.ledger.health(host, whose)
    }

    fn swap_health(
        &self,
        host: &tehas_ports::HostId,
        whose: &tehas_ports::Whose,
        expect: &tehas_ports::HealthState,
        new: &tehas_ports::HealthState,
    ) -> Result<bool, tehas_ports::LedgerDown> {
        self.ledger.swap_health(host, whose, expect, new)
    }

    fn failed(
        &self,
        host: &tehas_ports::HostId,
        f: tehas_ports::Failure,
        keep: u32,
    ) -> Result<(), tehas_ports::LedgerDown> {
        self.ledger.failed(host, f, keep)
    }

    fn failures(
        &self,
        host: &tehas_ports::HostId,
        since: tehas_ports::At,
    ) -> Result<Vec<tehas_ports::Failure>, tehas_ports::LedgerDown> {
        self.ledger.failures(host, since)
    }
}

/// The `Notices` of the pins' anonymous reads: each is written to stderr in
/// plain words, the one place a person running the task can see it; this
/// program has no journal to keep one.
struct StderrNotices;

impl tehas_ports::Notices for StderrNotices {
    fn notice(&self, n: tehas_ports::Notice) {
        use std::io::Write;
        let _ = writeln!(std::io::stderr(), "xtask: {}", notice_words(&n));
    }
}

/// One notice as one plain line, in the order its fields read: the host,
/// the realm that saw it, who it is about, what changed, and when it was
/// seen. No debug shapes: a person reads this line on the terminal.
fn notice_words(n: &tehas_ports::Notice) -> String {
    use tehas_ports::{Health, Passing, Pool, Realm, Whose};
    let realm = match n.realm {
        Realm::CodeHost => "code host",
        Realm::Issues => "issues",
        Realm::Tickets => "tickets",
    };
    let whose = match &n.whose {
        Whose::Host => "the host".to_string(),
        Whose::Holder(_) => "a holder".to_string(),
        Whose::Pool(_, pool) => format!(
            "the {} pool",
            match pool {
                Pool::Calls => "calls",
                Pool::Priced => "priced",
                Pool::Search => "search",
                Pool::Writes => "writes",
                _ => "unknown",
            }
        ),
    };
    let state = match &n.what {
        Health::Unavailable(why) => format!(
            "is out ({})",
            match why {
                Passing::Timeout => "it took too long",
                Passing::Unreachable => "it could not be reached",
                Passing::Server => "the site failed",
                Passing::Broken => "a check run failed",
            }
        ),
        Health::Spent { until, .. } => {
            format!("is spent until {}", until.secs())
        }
        Health::SignedOut => "is signed out".to_string(),
        Health::Recovered => "is healthy again".to_string(),
        Health::LedgerDown => {
            "cannot be checked: the ledger is down, so a change may be told twice".to_string()
        }
        Health::TokenNotDropped => {
            "keeps a refused token: it could not be dropped, so it may be read until it expires"
                .to_string()
        }
        _ => "reports a state this copy does not know".to_string(),
    };
    format!(
        "{} ({}): {whose} {state}, seen at {}",
        n.host.as_str(),
        realm,
        n.at.secs()
    )
}

fn test(args: &[String]) -> ExitCode {
    let (root, paths) = match args {
        [flag, root, paths @ ..] if flag == "--root" => (PathBuf::from(root), paths),
        _ => {
            eprintln!("xtask: test needs --root <dir>");
            return ExitCode::from(64);
        }
    };
    let Ok(me) = std::env::current_exe() else {
        eprintln!("test.sh: cannot name the program that runs the checks");
        return ExitCode::from(2);
    };
    ExitCode::from(run::main(&root, paths, &me))
}

fn kani_shard(args: &[String]) -> ExitCode {
    let usage = || {
        eprintln!("xtask: usage: xtask kani-shard <kani-list.json> <index> <count>");
        ExitCode::from(64)
    };
    let [list, index, count] = args else {
        return usage();
    };
    let (Ok(index), Ok(count)) = (index.parse(), count.parse()) else {
        return usage();
    };
    let text = match std::fs::read_to_string(list) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("kani-shard: {list}: {e}");
            return ExitCode::from(65);
        }
    };
    match kani::shard(&text, index, count) {
        Ok(names) => {
            for n in names {
                tehas_core::outln!("{n}");
            }
            ExitCode::SUCCESS
        }
        Err(msg) => {
            eprintln!("kani-shard: {msg}");
            ExitCode::from(65)
        }
    }
}

fn refuse(f: pack::Fail) -> ExitCode {
    eprintln!("pack-release: {}", f.msg);
    ExitCode::from(f.code)
}

/// The working directory as the shell names it: $PWD when that is this
/// directory, as `cd` left it, else the one the kernel gives.
fn pwd() -> PathBuf {
    let real = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    match std::env::var_os("PWD").map(PathBuf::from) {
        Some(p) if p.is_absolute() && same_dir(&p, &real) => p,
        _ => real,
    }
}

fn same_dir(a: &std::path::Path, b: &std::path::Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
        _ => false,
    }
}
