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
//!   xtask kani-ran <kani-list.json> <index> <count> <output of cargo kani>...
//!   xtask lean-test --root <dir> <file>
//!   xtask lean-roster --root <dir> --report <file>
//!   xtask lean-format <file>
//!   xtask plugin-types --root <dir>
//!   xtask plugin-shapes --root <dir>
//!   xtask adapter-shapes --root <dir>
//!   xtask adapter-wit [--check] --root <dir>
//!   xtask adapter-component --root <dir> --component <file>
//!   xtask adapter-fetch [--root <dir>]
//!   xtask adapter-vet --package <tgz> [--write] [--base <ref>] [--root <dir>]
//!   xtask vetted-lists --lists <dir> (--last <dir> | --first)
//!   xtask api-changes <tag> [--published <file>]
//!   xtask gh-lines --root <dir> --source <clone> --commit <sha> --face <file>
//!         --unknown stop|name
//!   xtask gen-text-fixtures --out <fixtures dir>
//!   xtask engine-check --wit <dir> --listing <file> --engine <file>
//!   xtask resolver-check [nextest argument...]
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
//! are plain anonymous `curl` calls of src/pins/curl.rs, one page each,
//! the person's curl file never read and no credential carried, the budget
//! of one releases read and one tags read per named project kept in the
//! run. test
//! is scripts/test.sh: src/run.rs. Each check of its pool runs as
//! `xtask test-task`, a process of this program's own. kani-shard is
//! the release gate's proofs job, and kani-ran holds what its runs wrote to
//! its list: src/kani.rs. lean-test and lean-roster are the
//! test commands of .pi/work.json: src/lean.rs. plugin-types writes
//! api/tehas.d.ts from api/wit: src/plugin_types.rs. plugin-shapes writes
//! api/wit/shapes-2.0.0.txt from api/wit, and adapter-shapes writes
//! api/adapter/shapes-3.1.0.txt from api/adapter: src/shapes.rs. adapter-wit
//! writes api/adapter/adapter.wit from console/ports, or with --check holds
//! the file against it: src/adapter_wit.rs. adapter-component holds a built
//! component to the adapter's world: src/adapter_component.rs.
//! adapter-fetch brings the pinned adapter's files into a checkout:
//! src/adapter_fetch.rs; the release workflow's fetch step calls it.
//! adapter-vet recomputes the adapter's vetted entry from the released
//! asset and answers `same` or `wider`: src/adapter_vet.rs; the verify
//! workflow's pin job calls it.
//! vetted-lists holds the two files of a release of the signed plugin list
//! to each other before they are signed: src/vetted_lists.rs; the signing
//! job of the plugins' repository calls it.
//! api-changes compares the public names of a tag with the release before:
//! src/api_changes.rs; the release workflow calls it.
//! gh-lines holds the `gh` lines of a pi-rukas to api/forge/subset.toml:
//! src/gh_lines.rs; the release gate calls it. gen-text-fixtures renders
//! the dispatcher's text fixtures from tests/fixtures/text-spec.json:
//! src/gen.rs. engine-check is the check
//! .github/workflows/engine.yml runs on the plugin engine it built:
//! src/engine.rs. resolver-check runs the workspace's tests under strace
//! and names each test that asked the machine's resolver or reached a host
//! off the machine: src/resolver.rs.
//!
//! Exit: what the task says; 64 a task or an argument it does not know;
//! kani-shard 65 a list or a shard it refuses, kani-ran 65 those and a run that
//! did not check the shard.

use std::path::PathBuf;
use std::process::ExitCode;

mod adapter_component;
mod adapter_fetch;
mod adapter_vet;
mod adapter_wit;
mod api_changes;
mod changelog;
mod deploy;
mod engine;
mod gen;
mod gh_lines;
mod kani;
mod lean;
mod notes;
mod pack;
mod pins;
mod plugin_types;
mod polyfills;
mod resolver;
mod run;
mod select;
mod shapes;
mod tag;
mod vetted_lists;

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
        Some("kani-ran") => kani_ran(&args[1..]),
        Some("lean-test") => lean_test(&args[1..]),
        Some("lean-roster") => lean_roster(&args[1..]),
        Some("config-check") => config_check(&args[1..]),
        Some("lean-format") => lean_format(&args[1..]),
        Some("plugin-types") => plugin_types(&args[1..]),
        Some("plugin-shapes") => shapes_task("plugin-shapes", &shapes::PLUGIN, &args[1..]),
        Some("adapter-shapes") => shapes_task("adapter-shapes", &shapes::ADAPTER, &args[1..]),
        Some("adapter-wit") => adapter_wit(&args[1..]),
        Some("adapter-component") => adapter_component::run(&args[1..]),
        Some("adapter-fetch") => adapter_fetch::run(&args[1..]),
        Some("adapter-vet") => adapter_vet::run(&args[1..]),
        Some("vetted-lists") => vetted_lists::run(&args[1..]),
        Some("api-changes") => api_changes::run(&args[1..]),
        Some("gh-lines") => gh_lines::run(&args[1..]),
        Some("gen-text-fixtures") => gen::run(&args[1..]),
        Some("engine-check") => engine_check(&args[1..]),
        Some("resolver-check") => resolver::run(&args[1..]),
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
            eprintln!(
                "       xtask kani-ran <kani-list.json> <index> <count> <output of cargo kani>..."
            );
            eprintln!("       xtask lean-test --root <dir> <file>");
            eprintln!("       xtask lean-roster --root <dir> --report <file>");
            eprintln!("       xtask config-check --settings <instance dir> [--env <file>]");
            eprintln!("       xtask lean-format <file>");
            eprintln!("       xtask plugin-types --root <dir>");
            eprintln!("       xtask plugin-shapes --root <dir>");
            eprintln!("       xtask adapter-shapes --root <dir>");
            eprintln!("       xtask adapter-wit [--check] --root <dir>");
            eprintln!("       xtask adapter-component --root <dir> --component <file>");
            eprintln!("       xtask adapter-fetch [--root <dir>]");
            eprintln!(
                "       xtask adapter-vet --package <tgz> [--write] [--base <ref>] [--root <dir>]"
            );
            eprintln!("       xtask vetted-lists --lists <dir> (--last <dir> | --first)");
            eprintln!("       xtask api-changes <tag> [--published <file>]");
            eprintln!(
                "       xtask gh-lines --root <dir> --source <clone> --commit <sha> --face <file> --unknown stop|name"
            );
            eprintln!("       xtask gen-text-fixtures --out <fixtures dir>");
            eprintln!("       xtask engine-check --wit <dir> --listing <file> --engine <file>");
            eprintln!("       xtask resolver-check [nextest argument...]");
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
/// `adapter-shapes --root <dir>`: api/adapter/shapes-3.1.0.txt from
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
    // Lean's probe too: it asks whether tests can run here at all.
    if !select::fetched(&root) {
        // Not the file's name: lean reads a status but 0 that names it as a red
        // test, and any other as unclear.
        eprintln!("xtask: lean-test: could not run: cargo fetch failed");
        return ExitCode::from(2);
    }
    if let Err(e) = lean::clear(&root, &all) {
        eprintln!("xtask: lean-test: could not run: {e}");
        return ExitCode::from(2);
    }
    let prefix = format!("{}/", root.display());
    let file = file.strip_prefix(&prefix).unwrap_or(file);
    ExitCode::from(lean::run_test(&root, &all, file))
}

fn lean_format(args: &[String]) -> ExitCode {
    let [file] = args else {
        eprintln!("xtask: usage: xtask lean-format <file>");
        return ExitCode::from(64);
    };
    ExitCode::from(lean::run_format(std::path::Path::new(file)))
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
    // No report of a run before: without one lean reads that nothing ran.
    let _ = std::fs::remove_file(report);
    if !select::fetched(&root) {
        eprintln!("xtask: lean-roster: could not run: cargo fetch failed");
        return ExitCode::from(2);
    }
    if let Err(e) = lean::clear(&root, &all) {
        eprintln!("xtask: lean-roster: could not run: {e}");
        return ExitCode::from(2);
    }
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
    let hosts = tag::Operator;
    let programs = tag::Programs {
        console: std::env::var_os("TEHAS_CONSOLE"),
        path: None,
    };
    let curl = pins::AnonCurl::on_path();
    let pages = curl.pages();
    let pins_world = pins::real_world(&pages);
    ExitCode::from(tag::run(&a, &root, &hosts, &programs, &pins_world))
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
/// anonymous code host reads are plain anonymous `curl` calls of this
/// program's own (src/pins/curl.rs), one page each run with no
/// credential, the pins taking each page with its full flag, with the
/// run's budget of one releases read and one tags read per named
/// project.
fn pins_task(args: &[String]) -> ExitCode {
    let curl = pins::AnonCurl::on_path();
    let pages = curl.pages();
    ExitCode::from(pins::main(args, &pages))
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
    let names = read(list)
        .and_then(|list| Ok((list, kani_sources()?)))
        .and_then(|(list, tree)| kani::shard(&list, &tree, index, count));
    match names {
        Ok(names) => {
            let free = read("/proc/meminfo").ok().and_then(|m| kani::free(&m));
            let plan = kani::plan(names, free.unwrap_or(0));
            let free = free.map_or("an unknown amount of".to_string(), |f| {
                format!("{f} GiB of")
            });
            let jobs: Vec<String> = plan.iter().map(|r| r.jobs.to_string()).collect();
            eprintln!(
                "xtask: kani-shard: {free} memory free: proofs at once: {}",
                jobs.join(" and ")
            );
            for run in plan {
                tehas_core::outln!("{} {}", run.jobs, run.names.join(" "));
            }
            ExitCode::SUCCESS
        }
        Err(why) => refused("kani-shard", &why),
    }
}

fn kani_ran(args: &[String]) -> ExitCode {
    let usage = || {
        eprintln!(
            "xtask: usage: xtask kani-ran <kani-list.json> <index> <count> <output of cargo kani>..."
        );
        ExitCode::from(64)
    };
    let [list, index, count, outs @ ..] = args else {
        return usage();
    };
    let (Ok(index), Ok(count)) = (index.parse(), count.parse()) else {
        return usage();
    };
    let ran = || {
        let outs = outs
            .iter()
            .map(|o| read(o))
            .collect::<Result<Vec<_>, _>>()?;
        kani::ran(&read(list)?, &kani_sources()?, index, count, &outs)
    };
    match ran() {
        Ok(n) => {
            tehas_core::outln!("shard {index} of {count}: {n} proofs ran, each SUCCESSFUL");
            ExitCode::SUCCESS
        }
        Err(why) => refused("kani-ran", &why),
    }
}

/// The proofs of the checkout this program was built from.
fn kani_sources() -> Result<Vec<kani::Proof>, String> {
    kani::sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))
}

fn refused(task: &str, why: &str) -> ExitCode {
    for line in why.lines() {
        eprintln!("{task}: {line}");
    }
    ExitCode::from(65)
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
