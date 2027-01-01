//! `tehas init-product`: the missing contract files, proposed as a pull
//! request. The command as a host has it: bin/tehas of a tree beside the
//! console, which does the work (console/src/product.rs), and the tests of
//! its parts are beside its source. The host is served: the open of the
//! change is asked of the ports' fake over the real sockets, which holds
//! the branches an open runs between, and no gh stands. The built-in open
//! of a host without a site is tested beside its source. Moved from
//! test/init_product_test.sh.

use crate::common;

use common::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tehas_core::testing::{copy_exe, write_exe, GIT_BIN};

/// The bare origin: a scratch path that ends in the repository's name, so
/// the settings' origin check accepts it without a network.
fn origin(w: &World) -> PathBuf {
    w.t().join("acme/widget.git")
}

/// The checkout the settings expect.
fn widget(w: &World) -> PathBuf {
    w.home.join("repos/widget")
}

/// git with the test's identity, in `dir` when it names one.
fn g(dir: Option<&Path>, args: &[&str]) -> Run {
    let mut c = tehas_core::testing::git();
    c.args([
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "-c",
        "init.defaultBranch=main",
    ]);
    if let Some(d) = dir {
        c.arg("-C").arg(d);
    }
    c.args(args);
    run(c)
}

#[track_caller]
fn g_ok(dir: Option<&Path>, args: &[&str]) {
    let r = g(dir, args);
    assert_eq!(r.rc, 0, "git {args:?}: {}", r.out);
}

/// git with these arguments in `dir`, its standard output without the last
/// newlines: what `$(git ... 2>/dev/null)` reads.
fn git_stdout(dir: &Path, args: &[&str]) -> String {
    let mut c = tehas_core::testing::git();
    c.args([
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.invalid",
        "-c",
        "init.defaultBranch=main",
    ]);
    c.arg("-C").arg(dir);
    c.args(args);
    c.stdin(Stdio::null()).stderr(Stdio::null());
    let out = c.output().unwrap();
    String::from_utf8_lossy(&out.stdout)
        .trim_end_matches('\n')
        .to_string()
}

/// A file on the branch the run pushed.
fn pushed(w: &World, path: &str) -> String {
    git_stdout(&origin(w), &["show", &format!("tehas/init-product:{path}")])
}

/// `text` without its last line.
fn last_line(text: &str) -> String {
    text.lines().last().unwrap_or_default().to_string()
}

/// A host: bin/tehas of a tree beside the console, and no gh: the denied
/// recorder of the PATH records any run of it. The law stands a site of
/// the ports' fake with `open_site` after its last `product`, which
/// rebuilds the home.
fn world() -> World {
    let w = World::new("init-product");
    let tehas = w.t().join("tree/bin/tehas");
    if !tehas.exists() {
        copy_exe(root().join("bin/tehas"), &tehas).unwrap();
    }
    w
}

/// The open the law reads back: the code host's one change write, its
/// words beside it.
fn opened(world: &tehas_ports::fake::World) -> tehas_ports::NewChange {
    let mut opens = world.wrote().into_iter().filter_map(|x| match x.what {
        tehas_ports::Write::OpenChange(new) => Some(new),
        _ => None,
    });
    let new = opens.next().expect("the run opened a change");
    assert!(opens.next().is_none(), "the run opened more than one");
    new
}

/// The golden body of the proposed pull request, of these files and stack.
fn proposal_body(files: &str, stack: &str) -> String {
    format!(
        "The files of the tehas contract that the default branch does not have yet: {files}.\n\n\
         The gate and the install step are guessed from the repository's files (stack: {stack}). \
         Check them, and fill in AGENTS.md, before you merge. \
         `tehas check-product` says what is still missing."
    )
}

/// The operator's site standing, asked after the law's last `product`: the
/// fake holds the default branch and the branch the run pushes, so the
/// open of the change is asked of it and answered. The evidence of the
/// installed adapter host and the App's token program are written with it,
/// so they must follow the home `product` rebuilds.
fn open_site(w: &World) -> tehas_ports::fake::World {
    let world = served_world();
    world.push("main", "one", "bot");
    world.push("tehas/init-product", "contract files", "bot");
    w.serve_keeping_gh(world.clone());
    world
}

/// The same site, holding neither branch: an open of a head it does not
/// have is refused, as a site refuses one.
fn closed_site(w: &World) -> tehas_ports::fake::World {
    let world = served_world();
    w.serve_keeping_gh(world.clone());
    world
}

/// A law that asks the site nothing: it wrote no change, and the harness's
/// Drop checks the record of denied runs.
#[track_caller]
fn asked_nothing(world: &tehas_ports::fake::World) {
    assert!(
        world.wrote().is_empty(),
        "the run wrote: {:?}",
        world.wrote()
    );
}

/// `tehas init-product <words>` as the file ran it: bin/tehas of the tree,
/// no TEHAS_CONSOLE, so the command finds the console as an installed one does.
fn init(w: &World, words: &[&str]) -> Run {
    let mut snippet = format!(
        "unset TEHAS_CONSOLE; {} init-product",
        w.t().join("tree/bin/tehas").display()
    );
    for word in words {
        snippet.push(' ');
        snippet.push_str(word);
    }
    w.sh(&snippet)
}

/// The token command of the home answers the pair the road asks it, bare
/// as the gh shim asks it: the command keeps the App's folder, so the
/// folder is planted with a fresh expiry, as `keep` leaves it, and the
/// command of the law answers from it offline. The laws of the one host
/// function (#5560, #5237) are tested in ops.
fn plant_road(w: &World) {
    let dir = tehas_core::home::Home::new(&w.home).token_dir(tehas_core::home::TokenDir::App);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("user"), "x-access-token\n").unwrap();
    fs::write(dir.join("token"), "ghs_factory\n").unwrap();
    fs::write(
        dir.join("token.expires"),
        format!("{}\n", tehas_core::time::now() + 3600),
    )
    .unwrap();
    // The token command of the home, answering from the kept folder as
    // the row does: a token past its time answers nothing.
    fs::create_dir_all(w.home.join("bin")).unwrap();
    write_exe(
        w.home.join("bin/tehasbot"),
        format!(
            "#!/bin/sh\nd={}\nif [ \"$(cat \"$d/token.expires\")\" -le \"$(date +%s)\" ]; then echo 'the kept token has reached its time' >&2; exit 1; fi\ncat \"$d/token\"\n",
            dir.display()
        ),
    )
    .unwrap();
    // The helper the road asks for before it lends a token.
    let helper = w.home.join("sandbox/tehas-git-credential");
    fs::create_dir_all(helper.parent().unwrap()).unwrap();
    write_exe(helper, "#!/bin/sh\necho helper\n").unwrap();
}

/// A product on a scratch origin whose path ends in the repository's name,
/// with these files committed (path=content), and the checkout the settings
/// expect.
fn product(w: &World, files: &[&str]) {
    let t = w.t();
    for rel in ["src", "acme"] {
        let _ = fs::remove_dir_all(t.join(rel));
    }
    let _ = fs::remove_dir_all(&w.home);
    w.clear_calls();
    let src = t.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::create_dir_all(t.join("acme")).unwrap();
    g_ok(Some(&src), &["init", "-q"]);
    for spec in files {
        let (path, content) = spec.split_once('=').expect("path=content");
        let file = src.join(path);
        if let Some(d) = file.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(file, format!("{content}\n")).unwrap();
    }
    g_ok(Some(&src), &["add", "-A"]);
    g_ok(Some(&src), &["commit", "-q", "--allow-empty", "-m", "one"]);
    g_ok(
        None,
        &[
            "clone",
            "-q",
            "--bare",
            &src.display().to_string(),
            &origin(w).display().to_string(),
        ],
    );
    fs::create_dir_all(w.home.join("repos")).unwrap();
    g_ok(
        None,
        &[
            "clone",
            "-q",
            &origin(w).display().to_string(),
            &widget(w).display().to_string(),
        ],
    );
    // The commit of the branch the run pushes is the bot's, as the bot opens
    // the pull request too.
    w.set_env(&[
        "GIT_AUTHOR_NAME=bot",
        "GIT_AUTHOR_EMAIL=bot@example.invalid",
        "GIT_COMMITTER_NAME=bot",
        "GIT_COMMITTER_EMAIL=bot@example.invalid",
    ]);
    // The road's git: the host's own git, with `origin` rewritten to the
    // scratch origin on the read and the push, the only two such asks.
    w.stub(
        GIT_BIN,
        "a=(\"$@\")\ncase \" $* \" in\n  *\" ls-remote \"*|*\" push \"*)\n    for i in \"${!a[@]}\"; do\n      [ \"${a[$i]}\" = origin ] && a[$i]=\"$SCRATCH_ORIGIN\"\n    done ;;\nesac\nexec \"$REAL_GIT\" \"${a[@]}\"\n",
    );
    w.env("SCRATCH_ORIGIN", &origin(w).display().to_string());
    w.env("REAL_GIT", &real_git());
    w.minimal(&[]);
    plant_road(w);
}

/// The lines of a dry run between `header` and the next section.
fn section(out: &str, header: &str) -> Vec<String> {
    let lines: Vec<&str> = out.lines().collect();
    let at = lines
        .iter()
        .position(|l| *l == header)
        .unwrap_or_else(|| panic!("no {header} in:\n{out}"));
    lines[at + 1..]
        .iter()
        .take_while(|l| !l.starts_with("==="))
        .map(|l| l.to_string())
        .collect()
}

/// The gate guessed for a product with these files, from a dry run: the
/// first line of the gate file that is not a comment or empty.
fn gate_for(w: &World, files: &[&str]) -> String {
    product(w, files);
    let r = init(w, &["--dry-run"]);
    section(&r.out, "=== .pi/verify-cmd")
        .into_iter()
        .find(|l| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('#')
        })
        .unwrap_or_default()
}

/// The install step guessed the same way: the last line of the setup file.
fn setup_for(w: &World, files: &[&str]) -> String {
    product(w, files);
    let r = init(w, &["--dry-run"]);
    section(&r.out, "=== .pi/worktree-setup")
        .into_iter()
        .rfind(|l| !l.starts_with("tehas init-product:"))
        .unwrap_or_default()
}

/// What lives under the product's directory of the home's tmp, which is the
/// namespace of the check's runs and stays: `find ... -mindepth 2 | wc -l`.
fn tmp_count(w: &World) -> usize {
    let d = w.home.join("tmp/widget");
    if !d.exists() {
        return 0;
    }
    tree(&d).len()
}

/// A file under `$T`, as `$(cat ...)` reads one: its text without the last
/// newlines.
fn cat(w: &World, rel: &str) -> String {
    read(&w.t().join(rel)).trim_end_matches('\n').to_string()
}

/// The real git of this host, by its path: what the stub of case "the push
/// asks gh for the credential" execs.
fn real_git() -> String {
    std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| d.join(GIT_BIN))
        .find(|p| p.is_file())
        .unwrap_or_else(|| panic!("no git on PATH"))
        .to_string_lossy()
        .into_owned()
}

/// chmod -R a-w, and u+w back again, over `dir` and all under it.
fn chmod_tree(dir: &Path, writable: bool) {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if let Ok(rd) = fs::read_dir(&d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() && !p.is_symlink() {
                    stack.push(p);
                }
            }
        }
        let mode = fs::metadata(&d).unwrap().permissions().mode();
        let mode = if writable {
            mode | 0o200
        } else {
            mode & !0o222
        };
        fs::set_permissions(&d, fs::Permissions::from_mode(mode)).unwrap();
    }
}

// --- the cases of the file ----------------------------------------------------

#[test]
fn the_missing_files_go_on_a_branch_and_the_bot_opens_a_pull_request() {
    let w = world();
    product(
        &w,
        &[
            "package.json={\"scripts\": {\"test\": \"jest\"}}",
            "package-lock.json={}",
        ],
    );
    let world = open_site(&w);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 0);
    has(
        &r.out,
        "stack package.json; proposing AGENTS.md .pi/verify-cmd .pi/worktree-setup",
    );
    has(&r.out, "https://fake.test/acme/widget/c/1");
    has(&pushed(&w, ".pi/verify-cmd"), "A person should");
    assert_eq!(last_line(&pushed(&w, ".pi/verify-cmd")), "npm test");
    assert_eq!(last_line(&pushed(&w, ".pi/worktree-setup")), "npm ci");
    let mode = git_stdout(
        &origin(&w),
        &["ls-tree", "tehas/init-product", ".pi/worktree-setup"],
    );
    assert_eq!(mode.split_whitespace().next().unwrap_or(""), "100755");
    has(&pushed(&w, "AGENTS.md"), "## Verify");
    assert_eq!(
        git_stdout(&origin(&w), &["log", "--format=%s", "-1", "main"]),
        "one"
    );
    // The open is the code host port's one change write, of this head onto
    // the default branch.
    let new = opened(&world);
    assert_eq!(new.head.as_str(), "tehas/init-product");
    assert_eq!(new.base.as_str(), "main");
    // The product's directory under tmp is the namespace of the check's
    // runs and stays; nothing may live under it.
    assert_eq!(tmp_count(&w), 0);
}

#[test]
fn a_file_the_product_has_is_kept_with_every_file_there_nothing_is_pushed() {
    let w = world();
    product(&w, &["AGENTS.md=ours", "Cargo.toml=[package]"]);
    let world = open_site(&w);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 0);
    assert_eq!(pushed(&w, "AGENTS.md"), "ours");
    // The kept file stays: the open is of the two proposed files.
    assert_eq!(
        opened(&world).body,
        tehas_ports::Body::Text(proposal_body(
            ".pi/verify-cmd .pi/worktree-setup",
            "Cargo.toml",
        ))
    );
    let listed = git_stdout(
        &origin(&w),
        &["ls-tree", "--name-only", "-r", "tehas/init-product"],
    );
    let mut names: Vec<&str> = listed.lines().collect();
    names.sort();
    let joined = if names.is_empty() {
        String::new()
    } else {
        names.join(" ") + " "
    };
    assert_eq!(
        joined,
        ".pi/verify-cmd .pi/worktree-setup AGENTS.md Cargo.toml "
    );
    product(
        &w,
        &[
            "AGENTS.md=ours",
            ".pi/verify-cmd=make",
            ".pi/worktree-setup=true",
            "Makefile=test:",
        ],
    );
    let world = closed_site(&w);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 0);
    has(&r.out, "has every file this proposes");
    assert_eq!(
        git_stdout(&origin(&w), &["branch", "--list", "tehas/init-product"]),
        ""
    );
    asked_nothing(&world);
}

#[test]
fn dry_run_prints_the_files_and_changes_nothing() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    let world = closed_site(&w);
    let r = init(&w, &["--dry-run"]);
    assert_eq!(r.rc, 0);
    has(&r.out, "=== .pi/verify-cmd");
    assert_eq!(
        git_stdout(&origin(&w), &["branch", "--list", "tehas/init-product"]),
        ""
    );
    asked_nothing(&world);
}

#[test]
fn read_only_the_files_are_named_nothing_is_pushed_and_no_pull_request_is_opened() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    w.minimal(&["TEHAS_READ_ONLY=1"]);
    let world = closed_site(&w);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 0);
    has(&r.out, "proposing AGENTS.md .pi/verify-cmd");
    has(
        &r.out,
        "read-only: would push tehas/init-product to acme/widget and open its pull request",
    );
    assert_eq!(
        git_stdout(&origin(&w), &["branch", "--list", "tehas/init-product"]),
        ""
    );
    asked_nothing(&world);
}

#[test]
fn the_gate_is_guessed_for_each_stack() {
    let w = world();
    assert_eq!(
        gate_for(&w, &["Makefile=check:", "package.json={}"]),
        "make check"
    );
    assert_eq!(
        gate_for(
            &w,
            &[
                "package.json={\"scripts\": {\"build\": \"tsc\"}}",
                "pnpm-lock.yaml=x",
            ]
        ),
        "pnpm run build"
    );
    assert_eq!(
        setup_for(&w, &["package.json={}", "pnpm-lock.yaml=x"]),
        "pnpm install --frozen-lockfile"
    );
    assert_eq!(
        gate_for(
            &w,
            &[
                "package.json={\"scripts\": {\"test\": \"x\"}}",
                "yarn.lock=x",
            ]
        ),
        "yarn test"
    );
    assert_eq!(gate_for(&w, &["Cargo.toml=[package]"]), "cargo test");
    assert_eq!(gate_for(&w, &["go.mod=module x"]), "go test ./...");
    assert_eq!(setup_for(&w, &["go.mod=module x"]), "go mod download");
    assert_eq!(
        gate_for(&w, &["pyproject.toml=[project]"]),
        "python -m pytest"
    );
    assert_eq!(
        gate_for(&w, &["pyproject.toml=[project]", "uv.lock=x"]),
        "uv run pytest"
    );
    assert_eq!(
        gate_for(
            &w,
            &[(
                ".github/workflows/ci.yml=jobs:\n  t:\n    steps:\n      - run: ./configure\n      - run: ./run-tests.sh --all"
            )]
        ),
        "./run-tests.sh --all"
    );
}

#[test]
fn no_guess_the_gate_file_holds_only_a_comment_and_no_setup_is_written() {
    let w = world();
    product(&w, &["README=x"]);
    let r = init(&w, &["--dry-run"]);
    has(&r.out, "could not guess a gate");
    lacks(&r.out, "worktree-setup");
}

#[test]
fn the_branch_already_on_origin_is_not_pushed_over() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    g_ok(Some(&origin(&w)), &["branch", "tehas/init-product", "main"]);
    let world = closed_site(&w);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 1);
    has(&r.out, "already on origin");
    asked_nothing(&world);
}

#[test]
fn settings_missing_or_a_checkout_of_another_repository_78_nothing_pushed() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    let world = closed_site(&w);
    w.instance(&["PI_ENSEMBLE_SUBAGENT_MODEL=x"]);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 78);
    g_ok(
        Some(&widget(&w)),
        &[
            "config",
            "remote.origin.url",
            "https://github.com/acme/other.git",
        ],
    );
    w.minimal(&[]);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 78);
    has(&r.out, "not of acme/widget");
    assert_eq!(
        git_stdout(&origin(&w), &["branch", "--list", "tehas/init-product"]),
        ""
    );
    asked_nothing(&world);
}

#[test]
fn golden_every_byte_of_a_dry_run_with_a_guess() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    let r = init(&w, &["--dry-run"]);
    assert_eq!(r.rc, 0);
    assert_eq!(
        r.out,
        r#"=== AGENTS.md
# AGENTS.md

Rules for agents working in this repository.

## What this is

<What the product is and how the repository is laid out.>

## Rules

- <What never to touch, architecture rules, anything agents get wrong.>
- Open a pull request and stop. Never push to the default branch.

## Verify

`.pi/verify-cmd` is the fast gate. Run it before you say a change is done.

## Commits

<Commit style.>
=== .pi/verify-cmd
# Guessed by tehas init-product from the repository's files. A person should
# check it: the first line that is not empty or a comment is run.
# Stack: go.mod.
go test ./...
=== .pi/worktree-setup
#!/bin/sh
# Guessed by tehas init-product from the repository's files. A person should
# check it: the first line that is not empty or a comment is run.
# Stack: go.mod.
set -e
go mod download
tehas init-product: stack go.mod; proposing AGENTS.md .pi/verify-cmd .pi/worktree-setup"#
    );
}

#[test]
fn golden_every_byte_of_a_dry_run_with_no_guess_and_of_a_package_json_with_no_script() {
    let w = world();
    product(&w, &["README=x", "AGENTS.md=ours"]);
    let r = init(&w, &["--dry-run"]);
    assert_eq!(r.rc, 0);
    assert_eq!(
        r.out,
        r"=== .pi/verify-cmd
# tehas init-product could not guess a gate from the repository's files.
# Write the command that tests the product on the first line that is not a comment.
tehas init-product: stack nothing; proposing .pi/verify-cmd"
    );
    product(
        &w,
        &[
            "AGENTS.md=ours",
            "package.json={\"scripts\": {\"test\": false, \"check\": null}}",
            "bun.lock=x",
            ".pi/verify-cmd=x",
        ],
    );
    let r = init(&w, &["--dry-run"]);
    assert_eq!(r.rc, 0);
    has(&r.out, "=== .pi/worktree-setup");
    has(&r.out, "# Stack: package.json.");
    has(&r.out, "bun install --frozen-lockfile");
    assert_eq!(
        last_line(&r.out),
        "tehas init-product: stack package.json; proposing .pi/worktree-setup"
    );
}

#[test]
fn golden_the_pull_requests_words_and_the_commit() {
    let w = world();
    product(&w, &["AGENTS.md=ours", "go.mod=module x"]);
    let world = open_site(&w);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 0);
    assert_eq!(
        r.out,
        "tehas init-product: stack go.mod; proposing .pi/verify-cmd .pi/worktree-setup\n\
         https://fake.test/acme/widget/c/1"
    );
    // The open is the port's one change write, carrying the words the gh
    // line used to carry.
    let new = opened(&world);
    assert_eq!(new.head.as_str(), "tehas/init-product");
    assert_eq!(new.base.as_str(), "main");
    assert_eq!(new.title, "The tehas contract files");
    assert_eq!(
        new.body,
        tehas_ports::Body::Text(proposal_body(".pi/verify-cmd .pi/worktree-setup", "go.mod"))
    );
    assert!(!new.draft);
    assert_eq!(
        git_stdout(
            &origin(&w),
            &["log", "--format=%s|%an", "-1", "tehas/init-product"]
        ),
        "The tehas contract files|bot"
    );
    // The product's directory under tmp is the namespace of the check's
    // runs and stays; nothing may live under it.
    assert_eq!(tmp_count(&w), 0);
}

#[test]
fn the_push_carries_the_factory_s_own_helper_and_no_token_is_on_a_command_line() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    open_site(&w);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 0);
    // The road's git records every call, the push among them.
    let said = cat(&w, "calls/git");
    has(
        &said,
        &format!(
            "-c credential.helper= -c credential.helper=!{}/sandbox/tehas-git-credential https://github.com push -q origin tehas/init-product",
            w.home.display()
        ),
    );
    lacks(&said, "ghs_factory");
}

/// With no upstream named the direct road mints the factory's git from
/// the App: without its name the run stops at 78 before making anything.
#[test]
fn the_direct_run_without_the_app_s_name_is_78_naming_the_setting() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    let keep = |l: &&str| !l.starts_with("TEHAS_ADAPTER_APP_ID");
    w.instance(&MINIMAL.iter().copied().filter(keep).collect::<Vec<_>>());
    let r = init(&w, &[]);
    assert_eq!(r.rc, 78);
    has(&r.out, "TEHAS_ADAPTER_APP_ID is not set");
}

/// A failed git read is not an absence: the run names the exit and pushes nothing.
#[test]
fn a_failed_read_of_origin_names_the_exit_and_pushes_nothing() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    let world = closed_site(&w);
    fs::remove_dir_all(origin(&w)).unwrap();
    let r = init(&w, &[]);
    assert_eq!(r.rc, 1);
    has(&r.out, "the read of origin failed, git exit 128");
    asked_nothing(&world);
}

#[test]
fn a_push_that_fails_is_exit_1_named_and_no_pull_request_is_opened() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    let world = closed_site(&w);
    let origin = origin(&w);
    chmod_tree(&origin, false);
    let r = init(&w, &[]);
    chmod_tree(&origin, true);
    assert_eq!(r.rc, 1);
    has(
        &r.out,
        "tehas init-product: could not commit and push tehas/init-product",
    );
    asked_nothing(&world);
}

#[test]
fn a_pull_request_the_site_refuses_is_exit_1() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    // The site holds neither branch: an open of a head it does not have is
    // refused, and the command takes the refusal as its exit.
    closed_site(&w);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 1);
}

#[test]
fn the_default_branch_cannot_be_the_branch_it_pushes_78() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    w.minimal(&["TEHAS_BRANCH=tehas/init-product"]);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 78);
    has(
        &r.out,
        "tehas init-product: the default branch is tehas/init-product",
    );
}

#[test]
fn a_default_branch_origin_does_not_have_is_exit_1_named() {
    let w = world();
    product(&w, &["go.mod=module x"]);
    w.minimal(&["TEHAS_BRANCH=trunk"]);
    let r = init(&w, &[]);
    assert_eq!(r.rc, 1);
    has(&r.out, "/repos/widget has no origin/trunk to start from");
    // The product's directory under tmp is the namespace of the check's
    // runs and stays; nothing may live under it.
    assert_eq!(tmp_count(&w), 0);
}

#[test]
fn a_host_with_no_console_beside_the_command_starts_nothing_78_and_says_to_install() {
    let w = world();
    let console = w.t().join("tree/libexec/console");
    fs::remove_file(&console).unwrap();
    let r = init(&w, &[]);
    assert_eq!(r.rc, 78);
    has(
        &r.out,
        &format!("tehas: no console at {}: run install.sh", console.display()),
    );
    copy_exe(w.console(), &console).unwrap();
}

#[test]
fn a_wrong_argument_is_64() {
    let w = world();
    let r = init(&w, &["--force"]);
    assert_eq!(r.rc, 64);
    assert_eq!(r.out, "usage: tehas init-product [--dry-run]");
}

/// The files go into the checkout of the command alone: where the branch has
/// `.pi` as a link, nothing is proposed and it says why.
#[test]
fn a_pi_that_is_a_link_gets_no_file_through_it() {
    let w = world();
    product(&w, &["Cargo.toml=[package]"]);
    let beside = w.t().join("beside");
    fs::create_dir_all(&beside).unwrap();
    let src = w.t().join("src");
    std::os::unix::fs::symlink(&beside, src.join(".pi")).unwrap();
    g_ok(Some(&src), &["add", "-A"]);
    g_ok(Some(&src), &["commit", "-q", "-m", "link"]);
    let to = origin(&w).display().to_string();
    g_ok(Some(&src), &["push", "-q", &to, "HEAD:main"]);
    g_ok(Some(&widget(&w)), &["fetch", "-q"]);
    let r = init(&w, &[]);
    assert_eq!(fs::read_dir(&beside).unwrap().count(), 0, "{}", r.out);
    assert_eq!(r.rc, 1, "{}", r.out);
    // It is the last word: the command stops there.
    let last = r.out.trim_end().lines().last();
    let why = "tehas init-product: .pi/verify-cmd: .pi is a link and no folder";
    assert_eq!(last, Some(why), "{}", r.out);
}
