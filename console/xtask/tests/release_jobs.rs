//! The jobs of .github/workflows/release.yml: `build` makes the packages with
//! no secret and a token that only reads, and `release` signs and publishes
//! them and runs nothing of the tree or of the build. The form is read as
//! text, by the spaces before a line, as the file is written. The steps' own
//! scripts run as the runner starts them, on made-up packages, with curl and
//! minisign stubbed and a key of the test's own.

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use tehas_core::sum::sha256_hex;
use tehas_core::testdir::TestDir;
use tehas_core::testing::{write_exe, DOCKER_BIN, GIT_BIN};

const GUARD: &str = "the tag is a commit on main, or an alpha or a beta on its minor's branch, pushed by an admin of the repository";
const PINNED: &str = "the component is the one the pin names";
const SUMS: &str = "the sum of each file the release job takes";
const FILES: &str = "one sum over the files of the component";
const PUBLISHED: &str = "no release of the tag is published yet";
const TAKE: &str = "the files are the three the build gave the sums of";
const SIGN: &str = "sign, and check the signature with the key in the tree";
const PUBLISH: &str = "publish the release";

/// The file from its name to its jobs.
const HEAD: &str = "\
release
on:
  push:
    tags:
      - 'v[0-9]+.[0-9]+.[0-9]+'
      - 'v[0-9]+.[0-9]+.[0-9]+-alpha.[0-9]+'
      - 'v[0-9]+.[0-9]+.[0-9]+-beta.[0-9]+'
      - 'v[0-9]+.[0-9]+.[0-9]+-rc.[0-9]+'
permissions: {}
defaults:
  run:
    shell: bash
concurrency:
  group: release-${{ github.ref_name }}
  cancel-in-progress: false";

/// The whole build job but the text of its scripts, comments too.
const BUILD: &str = r#"    # A clean GitHub-hosted runner, gone after the job: not the runners pull
    # requests run on. The job installs its own jq and Rust at pinned
    # versions, and musl-tools with apt; the image gives bash, git, curl,
    # tar, gcc for the bundled SQLite, and the jq of the first step, which
    # runs before anything of the tagged tree is read. It has no
    # environment, no secret and no cache, and its token only reads.
    runs-on: ubuntu-24.04
    permissions:
      contents: read
    needs: component
    timeout-minutes: 45
    outputs:
      # One sum each, and nothing else: no name, no list and no tag.
      tehas: ${{ steps.sums.outputs.tehas }}
      tehas_factory: ${{ steps.sums.outputs.tehas_factory }}
      notes: ${{ steps.sums.outputs.notes }}
    env:
      TAG: ${{ github.ref_name }}
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
          # The whole history and every tag, so origin/main is here for the
          # next step, and the tag before a prerelease for its notes.
          fetch-depth: 0
      # First, before any step runs code of the tagged tree.
      - name: the tag is a commit on main, or an alpha or a beta on its minor's branch, pushed by an admin of the repository
        env:
          ACTOR: ${{ github.actor }}
          GH_TOKEN: ${{ github.token }}
          REPO: ${{ github.repository }}
        run: |
      - name: the runner builds for linux x86_64
        run: |
      - name: jq at the pinned version
        run: |
      - name: rust at the pinned version
        run: |
      - name: every public name of the release before is kept
        env:
          GH_TOKEN: ${{ github.token }}
          REPO: ${{ github.repository }}
        run: |
      - name: musl's C compiler
        run: |
      - name: build the programs
        env:
          # The cc crate's compiler for the musl target, which it would
          # otherwise look for as x86_64-linux-musl-gcc.
          CC_x86_64_unknown_linux_musl: musl-gcc
        run: |
      - name: the component, from the job that fetched it
        uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2
        with:
          name: adapter-component
          path: ${{ runner.temp }}/component/libexec/adapter
      - name: the component is the one the pin names
        env:
          FILES: ${{ needs.component.outputs.files }}
        run: |
      - name: the plugin engine, as the release the pin names carries it
        run: |
      - name: vipune and oo, built once for the sandbox and the hosts
        run: |
      - name: pack
        run: |
      - name: the notes of the release
        run: |
      - name: the packages and the notes go to the release job as an artifact
        # Each by its name. Kept for a week: the release job waits for a
        # person. The step after this one fails when one of them is missing.
        uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: release-packages
          path: |
            ${{ runner.temp }}/dist/tehas-factory-${{ github.ref_name }}-linux-x86_64.tar.gz
            ${{ runner.temp }}/dist/tehas-${{ github.ref_name }}-linux-x86_64.tar.gz
            ${{ runner.temp }}/dist/release-notes.md
          retention-days: 7
          if-no-files-found: error
          compression-level: 0
          overwrite: true
      - name: the sum of each file the release job takes
        # The last step, after everything else has run.
        id: sums
        run: |
"#;

/// The whole component job but the text of its scripts, comments too.
const COMPONENT: &str = r#"    # The job that touches the github plugin's released asset, kept apart
    # from the release job: its own clean hosted runner, read-only access to
    # this repository's contents, no approval queue, and none of the signing.
    # The asset is public, so nothing here needs a credential. The build
    # job waits for this one and takes the component from its artifact.
    runs-on: ubuntu-24.04
    outputs:
      files: ${{ steps.files.outputs.files }}
    # The fetch is a program of this workspace: the job builds its own tree
    # from nothing first, which a cold runner does in more than ten minutes.
    timeout-minutes: 30
    permissions:
      contents: read
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
      - name: the commit is the one the run is of
        run: |
      - name: rust at a pinned version, so the fetch command builds
        run: |
      - name: the adapter's component, as the github plugin released it
        run: |
      - name: the component goes to the build job as an artifact
        uses: actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9 # v7.0.2
        with:
          name: adapter-component
          path: |
            libexec/adapter/adapter.wasm
            libexec/adapter/dist/routes.json
            libexec/adapter/dist/operations.json
            libexec/adapter/kit
          retention-days: 7
          if-no-files-found: error
          overwrite: true
      - name: one sum over the files of the component
        # Over the sum and the path of every file, in the order of their
        # paths. The build job takes it from here and not from the artifact.
        id: files
        run: |
"#;

/// The whole release job but the text of its scripts: its rights, what it
/// waits for, its steps in their order, each one's environment and actions.
const RELEASE: &str = r#"    # A clean GitHub-hosted runner of its own, gone after the job. It builds
    # nothing and runs no program of the tree or of the build, only
    # this file's text, the image's tools and minisign. Of its own
    # checkout it reads host/release/minisign.pub; of the build it takes
    # three files and three sums.
    needs: build
    if: needs.build.result == 'success'
    runs-on: ubuntu-24.04
    environment: release
    permissions:
      contents: write
    timeout-minutes: 30
    env:
      TAG: ${{ github.ref_name }}
      SUM_TEHAS: ${{ needs.build.outputs.tehas }}
      SUM_TEHAS_FACTORY: ${{ needs.build.outputs.tehas_factory }}
      SUM_NOTES: ${{ needs.build.outputs.notes }}
    steps:
      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1
        with:
          persist-credentials: false
          # The whole history, so origin/main is here for the next step.
          fetch-depth: 0
      # The build job's first step, asked again.
      - name: the tag is a commit on main, or an alpha or a beta on its minor's branch, pushed by an admin of the repository
        env:
          ACTOR: ${{ github.actor }}
          GH_TOKEN: ${{ github.token }}
          REPO: ${{ github.repository }}
        run: |
      - name: the commit is the one the run is of, and its tag a release's
        run: |
      - name: no release of the tag is published yet
        env:
          GH_TOKEN: ${{ github.token }}
          REPO: ${{ github.repository }}
        run: |
      - name: the packages and the notes, from the job that made them
        uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2
        with:
          name: release-packages
          path: ${{ runner.temp }}/packages
      - name: the files are the three the build gave the sums of
        env:
          DIST: ${{ runner.temp }}/dist
        run: |
      - name: minisign at a pinned version
        run: |
      - name: sign, and check the signature with the key in the tree
        env:
          DIST: ${{ runner.temp }}/dist
          MINISIGN_SECRET_KEY: ${{ secrets.MINISIGN_SECRET_KEY }}
          MINISIGN_PASSWORD: ${{ secrets.MINISIGN_PASSWORD }}
        run: |
      - name: publish the release
        env:
          DIST: ${{ runner.temp }}/dist
          GH_TOKEN: ${{ github.token }}
          REPO: ${{ github.repository }}
        run: |
"#;

/// What to do when a job is not the one that is held here.
const READ_AGAIN: &str = "release.yml has another line outside its scripts than the text held \
     here: before that text is changed, read the whole job for its rights, its environment and its \
     secrets, what it waits for, its steps and their order, the hash of each action, and what it \
     hands over or takes; then write the new line in both places";

/// Words by which a step would build, run a program of the tree or of the
/// build, or leave something for the steps after it.
const NOT_IN_THE_RELEASE_JOB: [&str; 23] = [
    "cargo",
    "rustup",
    "rustc",
    "xtask",
    "zig",
    "gcc",
    DOCKER_BIN,
    "scripts/",
    "host/versions",
    "libexec",
    "python",
    "node ",
    "npm",
    "bash",
    " sh ",
    "source ",
    "eval",
    "exec",
    "chmod",
    "sudo",
    "GITHUB_ENV",
    "GITHUB_PATH",
    "GITHUB_OUTPUT",
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn workflow() -> String {
    fs::read_to_string(root().join(".github/workflows/release.yml")).unwrap()
}

/// The jobs of the file, each name with its lines, in their order.
fn jobs(text: &str) -> Vec<(String, String)> {
    let (_, body) = text.split_once("\njobs:\n").expect("the file has jobs");
    let mut out: Vec<(String, String)> = Vec::new();
    for line in body.lines() {
        if line.starts_with("  ") && !line.starts_with("   ") && !line.starts_with("  #") {
            let name = line.trim().strip_suffix(':').expect("a job's name");
            out.push((name.to_string(), String::new()));
        } else {
            let (_, job) = out.last_mut().expect("a job before its lines");
            *job += line;
            job.push('\n');
        }
    }
    out
}

fn job(name: &str) -> String {
    let mut all = jobs(&workflow()).into_iter();
    all.find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("release.yml has no job {name}"))
        .1
}

/// The steps of a job, each whole, from its dash to the next one.
fn steps(job: &str) -> Vec<String> {
    let (_, body) = job.split_once("    steps:\n").expect("the job has steps");
    let mut out: Vec<String> = Vec::new();
    for line in body.lines() {
        if line.starts_with("      - ") {
            out.push(String::new());
        }
        if let Some(step) = out.last_mut() {
            *step += line;
            step.push('\n');
        }
    }
    out
}

/// The step of the job that has this name.
fn step(job_name: &str, name: &str) -> String {
    let start = format!("      - name: {name}\n");
    let mut found = steps(&job(job_name))
        .into_iter()
        .filter(|s| s.starts_with(&start));
    let step = found
        .next()
        .unwrap_or_else(|| panic!("{job_name} has no step {name}"));
    assert!(found.next().is_none(), "{job_name} has two steps {name}");
    step
}

/// What a step runs, as the runner gets it.
fn script(step: &str) -> String {
    step.lines()
        .skip_while(|l| *l != "        run: |")
        .skip(1)
        .take_while(|l| l.is_empty() || l.starts_with("          "))
        .map(|l| format!("{}\n", l.get(10..).unwrap_or("")))
        .collect()
}

/// A job without what its steps run, and else whole, with its comments: what
/// is a comment to one reader can be a line to another.
fn frame(job: &str) -> String {
    let mut out = String::new();
    let mut runs = false;
    for line in job.lines() {
        runs = runs && (line.is_empty() || line.starts_with("          "));
        if !runs {
            out += line;
            out.push('\n');
        }
        runs = runs || line.trim_start().starts_with("run:");
    }
    out
}

fn uses(job: &str) -> Vec<String> {
    job.lines()
        .filter_map(|l| {
            l.trim_start()
                .trim_start_matches("- ")
                .strip_prefix("uses: ")
        })
        .map(|l| l.split('@').next().unwrap().to_string())
        .collect()
}

#[test]
fn the_release_has_three_jobs_and_nothing_is_set_for_all_of_them() {
    let text = workflow();
    let (head, _) = text.split_once("\njobs:\n").unwrap();
    let (said, head) = head.split_once("\nname: ").unwrap();
    assert!(said.lines().all(|l| l.starts_with('#')), "{said}");
    assert_eq!(head, HEAD, "{READ_AGAIN}");
    // One reading of its lines and spaces, for the runner and for these laws.
    assert!(text.is_ascii() && !text.contains(['\r', '\t']));
    let names: Vec<String> = jobs(&text).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["build", "release", "component"]);
    // No step or job goes on past a failure, and no step is left out.
    assert!(!text.contains("continue-on-error"));
    assert!(!text.lines().any(|l| l.starts_with("        if:")));
    // What a run gives never stands inside a script: it comes by env.
    for (name, job) in jobs(&text) {
        for step in steps(&job) {
            assert!(!script(&step).contains("${{"), "{name}: {step}");
            let short = step.lines().find(|l| l.contains(" run: "));
            assert!(!short.is_some_and(|l| l.contains("${{")), "{name}: {step}");
        }
    }
}

#[test]
fn the_jobs_that_build_have_no_secret_no_environment_and_a_token_that_reads() {
    for (name, whole) in [("build", BUILD), ("component", COMPONENT)] {
        let job = job(name);
        assert_eq!(frame(&job), whole, "{name}: {READ_AGAIN}");
        for word in [
            "secrets",
            "environment:",
            ": write",
            "write-all",
            "id-token",
            "cache:",
            "actions/cache",
            "MINISIGN",
        ] {
            assert!(!job.contains(word), "{name} names {word}");
        }
        let checkout = &steps(&job)[0];
        assert!(checkout.contains("uses: actions/checkout@"), "{checkout}");
        assert!(
            checkout.contains("persist-credentials: false\n"),
            "{checkout}"
        );
    }
    assert_eq!(
        uses(&job("build")),
        [
            "actions/checkout",
            "actions/download-artifact",
            "actions/upload-artifact"
        ]
    );
    assert_eq!(
        uses(&job("component")),
        ["actions/checkout", "actions/upload-artifact"]
    );
}

#[test]
fn the_release_job_has_these_steps_and_waits_for_the_build() {
    assert_eq!(frame(&job("release")), RELEASE, "{READ_AGAIN}");
}

#[test]
fn the_release_job_builds_nothing_and_runs_no_program_of_the_tree() {
    let job = job("release");
    assert_eq!(
        uses(&job),
        ["actions/checkout", "actions/download-artifact"]
    );
    for step in steps(&job) {
        let runs = script(&step);
        for word in NOT_IN_THE_RELEASE_JOB {
            assert!(!runs.contains(word), "a step names {word}:\n{runs}");
        }
        let reads = |l: &str| l.trim_start().starts_with(". ") || l.contains("; . ");
        assert!(
            !runs.lines().any(reads),
            "a step reads a file as its own:\n{runs}"
        );
        // The one archive it opens is minisign's, after its sum.
        if let Some(open) = runs.find("tar -x") {
            assert!(step.contains("- name: minisign at a pinned version\n"));
            let sum = runs.find("| sha256sum -c -\n").expect("a sum");
            assert!(sum < open, "{runs}");
        }
    }
}

#[test]
fn the_key_is_in_the_one_step_that_signs() {
    let text = workflow();
    let secrets: Vec<&str> = text.lines().filter(|l| l.contains("secrets")).collect();
    assert_eq!(
        secrets,
        [
            "          MINISIGN_SECRET_KEY: ${{ secrets.MINISIGN_SECRET_KEY }}",
            "          MINISIGN_PASSWORD: ${{ secrets.MINISIGN_PASSWORD }}"
        ]
    );
    let sign = step("release", SIGN);
    for line in secrets {
        assert!(sign.contains(line), "{sign}");
    }
}

#[test]
fn the_build_hands_over_three_files_by_name_and_then_their_sums() {
    let all = steps(&job("build"));
    let [.., upload, sums] = all.as_slice() else {
        panic!("the build job has steps");
    };
    assert!(
        upload.contains("          name: release-packages\n"),
        "{upload}"
    );
    assert!(
        sums.starts_with(&format!("      - name: {SUMS}\n")),
        "{sums}"
    );
    assert!(sums.contains("        id: sums\n"), "{sums}");
    // No other job of the run gives an artifact that name.
    let text = workflow();
    assert_eq!(text.matches("actions/upload-artifact@").count(), 2);
    assert_eq!(text.matches("name: release-packages\n").count(), 2);
    assert_eq!(text.matches("name: adapter-component\n").count(), 2);
}

/// The steps that leave something for the steps after them, and where.
#[test]
fn few_steps_leave_something_for_the_ones_after_them() {
    let mut left = Vec::new();
    for (name, job) in jobs(&workflow()) {
        for step in steps(&job) {
            let first = step.lines().next().unwrap();
            let runs = script(&step);
            for file in ["GITHUB_ENV", "GITHUB_PATH", "GITHUB_OUTPUT", "GITHUB_STATE"] {
                if runs.contains(file) {
                    let step = first.trim_start().trim_start_matches("- name: ");
                    left.push(format!(
                        "{name}, {step}: {file} {}",
                        runs.matches(file).count()
                    ));
                }
            }
        }
    }
    assert_eq!(
        left,
        [
            "build, the runner builds for linux x86_64: GITHUB_ENV 1".to_string(),
            "build, jq at the pinned version: GITHUB_PATH 1".to_string(),
            "build, rust at the pinned version: GITHUB_ENV 1".to_string(),
            "build, rust at the pinned version: GITHUB_PATH 1".to_string(),
            format!("build, {SUMS}: GITHUB_OUTPUT 1"),
            "component, rust at a pinned version, so the fetch command builds: GITHUB_ENV 1"
                .to_string(),
            "component, rust at a pinned version, so the fetch command builds: GITHUB_PATH 1"
                .to_string(),
            format!("component, {FILES}: GITHUB_OUTPUT 1"),
        ]
    );
}

/// The text of each step of the release job, as it was read last, by its sum.
/// The sum is over the script whole, comments too: bash does not take every
/// line for a comment that looks like one. The laws below run most of it and
/// say what is wrong. A sum says only that a text is another one: read the
/// step again as a whole, for what it prints, leaves behind, signs and
/// publishes, and then write the new sum here.
#[test]
fn a_step_of_the_release_job_is_the_one_that_was_read() {
    let read = [
        (
            "the tag is a commit on main, or an alpha or a beta on its minor's branch, pushed by an admin of the repository",
            "a13d93a3e49edbe8f3bbe4a84b685b3cd4f0e7f6175fc54724e5fba56adda7e1",
        ),
        (
            "the commit is the one the run is of, and its tag a release's",
            "34d3fe42c88db8578c0c66160966729c8b475440adf5f54a89f6197fc28a3c32",
        ),
        (
            "no release of the tag is published yet",
            "7b60cb623753110013a781bb584057daf6b1474865ebc7cbf50c9c66b757f075",
        ),
        (
            "the files are the three the build gave the sums of",
            "22e42bc943bf586a52f443dab11fbb73bdfc30972fa2bbec099741065da913ec",
        ),
        (
            "minisign at a pinned version",
            "34e1c7f4f8ba39de70739bc428507f1afc8e38d52c42d5d73732aca3dee5855e",
        ),
        (
            "sign, and check the signature with the key in the tree",
            "12cea6282b439f1f03f2ea4fe26e3ab926d548de7da2a0fdc162d5c7e5b8c288",
        ),
        (
            "publish the release",
            "0fe308e7b37dc2779fb2d6be27e987bb69f5383e772292a7c58bf90d98f523b0",
        ),
    ];
    let now: Vec<(String, String)> = steps(&job("release"))
        .iter()
        .filter(|s| s.contains("        run: |\n"))
        .map(|s| {
            let name = s
                .lines()
                .next()
                .unwrap()
                .trim_start_matches("      - name: ");
            (name.to_string(), sha256_hex(script(s).as_bytes()))
        })
        .collect();
    let now: Vec<(&str, &str)> = now.iter().map(|(n, s)| (n.as_str(), s.as_str())).collect();
    assert_eq!(
        now, read,
        "a script of the release job is another one: before its sum is changed here, read the \
         whole step for what it prints or sends, what it runs beside the key, what it leaves \
         behind, and which files it signs and publishes"
    );
}

/// What stands after each `key` and its colon in a line, quoted or not.
fn values<'a>(line: &'a str, key: &str) -> Vec<&'a str> {
    line.match_indices(key)
        .filter(|(at, _)| !line[..*at].ends_with(|c: char| c.is_ascii_alphanumeric()))
        .filter_map(|(at, _)| {
            line[at + key.len()..]
                .trim_start_matches(['"', '\'', ' '])
                .strip_prefix(':')
        })
        .collect()
}

/// One of GitHub's own actions at a whole commit, as `actions/name@<hash>`.
fn own_action(value: &str) -> bool {
    let value = value.split(" #").next().unwrap().trim();
    let Some((name, hash)) = value.split_once('@') else {
        return false;
    };
    let word = |w: &str| {
        !w.is_empty()
            && w.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    name.strip_prefix("actions/").is_some_and(word)
        && hash.len() == 40
        && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The lines of a workflow that are not the text of a block (`run: |`), each
/// without its `${{ }}`: where a brace, an anchor or a tag is YAML's own.
fn outside_blocks(text: &str) -> Vec<String> {
    let depth = |line: &str| line.len() - line.trim_start_matches(' ').len();
    let (mut lines, mut block) = (Vec::new(), None);
    for line in text.lines() {
        let own = line.trim_start_matches(' ');
        if own.is_empty() || block.is_some_and(|at| depth(line) > at) {
            continue;
        }
        let key = own.strip_prefix("- ").unwrap_or(own);
        block = key
            .split_once(": ")
            .filter(|(name, _)| name.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'))
            .filter(|(_, value)| ["|", "|-", ">", ">-"].contains(value))
            .map(|_| line.len() - key.len());
        if own.starts_with('#') {
            continue;
        }
        let mut shown = line.to_string();
        while let Some(from) = shown.find("${{") {
            let Some(to) = shown[from..].find("}}") else {
                break;
            };
            shown.replace_range(from..from + to + 2, "");
        }
        lines.push(shown);
    }
    lines
}

/// What a workflow writes in a form these laws do not read: they go by lines,
/// so each key is a word of its own on its line and each value stands there.
fn other_forms(text: &str) -> Vec<String> {
    let lines = outside_blocks(text);
    let mut found = Vec::new();
    for (n, line) in lines.iter().enumerate() {
        let mut say = |what: &str| found.push(format!("{what}: {line}"));
        let depth = |line: &str| line.len() - line.trim_start_matches(' ').len();
        let rights = values(line, "permissions");
        let none = rights.iter().any(|v| v.trim() == "{}") && line.trim() == "permissions: {}";
        if line.contains(['{', '}']) && !none {
            say("writes a mapping in braces");
        }
        // Where a key or a value begins, one of these is not its first letter.
        let begins = |at: usize| {
            let before = line[..at].trim_end();
            let apart = before.len() < at || before.ends_with(['[', ',', ':']);
            before.is_empty() || (apart && before.ends_with(['-', ':', '[', ',', '?']))
        };
        if line
            .match_indices(['&', '*', '!', '?'])
            .any(|(at, _)| begins(at))
        {
            say("begins with an anchor, a tag or a mark");
        }
        for value in rights {
            let value = value.split(" #").next().unwrap().trim();
            let given = lines.get(n + 1).is_some_and(|l| depth(l) > depth(line));
            if value != "{}" && !(value.is_empty() && given) {
                say("sets rights without naming each");
            }
        }
    }
    found
}

/// What a workflow beside release.yml has that belongs to a release alone, or
/// that hides what it says from these laws.
fn of_a_release(text: &str) -> Vec<String> {
    let mut found = other_forms(text);
    let text = text.to_lowercase();
    // A line that goes on after a backslash is one word with the next.
    let mut joined = String::new();
    for line in text.lines() {
        let start = if joined.ends_with('\\') {
            joined.pop();
            line.trim_start()
        } else {
            joined.push('\n');
            line
        };
        joined += start;
    }
    let joined = joined
        .replace("${{ secrets.github_token }}", "")
        .replace("${{ secrets.generic_names }}", "");
    for word in ["secrets", "environment", "minisign", "write-all"] {
        if joined.contains(word) {
            found.push(format!("names {word}"));
        }
    }
    if !text.contains("\npermissions:") {
        found.push("sets no rights for the whole file".to_string());
    }
    for line in text.lines() {
        let mut say = |what: &str| found.push(format!("{what}: {line}"));
        if ["\\x", "\\u"].iter().any(|escape| line.contains(escape)) {
            say("writes a letter as an escape");
        }
        let words = || line.split([' ', '[', '{', ',']);
        let name = |w: &str| w.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        if words().any(|w| w.strip_prefix(['&', '*']).is_some_and(name)) {
            say("gives a value by another name");
        }
        if line.contains("!!") || line.trim_start().starts_with("? ") {
            say("writes a key or a value in another form");
        }
        if values(line, "uses").iter().any(|v| !own_action(v)) {
            say("calls other than an action of GitHub's");
        }
        let reads = |v: &&str| {
            let value = v.split(" #").next().unwrap();
            ["read", "none"].contains(&value.trim())
        };
        if !values(line, "contents").iter().all(reads) {
            say("does more than read the contents");
        }
        for key in ["id-token", "container", "services"] {
            if !values(line, key).is_empty() {
                say("asks for a token or an image");
            }
        }
    }
    found
}

/// The environment, its two secrets and the right to write the repository's
/// contents are in release.yml alone. The other workflows take the run's own
/// token and the private list of names, and call no workflow.
#[test]
fn no_other_workflow_names_the_key_or_an_environment() {
    let folder = root().join(".github/workflows");
    let mut read = 0;
    for file in fs::read_dir(folder).unwrap() {
        let file = file.unwrap().path();
        if file.ends_with("release.yml") {
            continue;
        }
        read += 1;
        let found = of_a_release(&fs::read_to_string(&file).unwrap());
        assert!(found.is_empty(), "{}: {found:#?}", file.display());
    }
    assert!(read > 5, "{read} workflows read");
}

#[test]
fn a_workflow_with_a_part_of_a_release_is_seen() {
    let plain = "name: x\non: push\npermissions:\n  contents: read # the tree\njobs:\n  a:\n    \
                 runs-on: ubuntu-24.04\n    steps:\n      \
                 - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n      \
                 - run: |\n          echo \"a\\n\" && b \\\n            --c\n";
    assert_eq!(of_a_release(plain), Vec::<String>::new());
    assert_eq!(of_a_release(&plain.replace("permissions:\n", "")).len(), 1);
    // The text of a block and a value of GitHub's are no mapping.
    let own = "    permissions: {}\n    if: >-\n      ${{ !cancelled() && (\n      github.ref == 'x') }}\n    \
               env:\n      A: ${{ github.ref }}\n    steps:\n      - run: |\n          { a && b; } &\n          \
               *) c ;;\n        name: a & b\n";
    assert_eq!(of_a_release(&format!("{plain}{own}")), Vec::<String>::new());
    for (more, what) in [
        ("    environment: release\n", "names environment"),
        ("    \"\\x65nvironment\": release\n", "as an escape"),
        ("    \"\\u0065nvironment\": release\n", "as an escape"),
        ("    env: {A: \"${{ s\\x65crets.A }}\"}\n", "as an escape"),
        ("    env: {A: \"${{ secr\\\n      ets.A }}\"}\n", "names secrets"),
        ("    secrets: inherit\n", "names secrets"),
        ("    !!binary eA==: release\n", "in another form"),
        ("    ? x\n", "in another form"),
        ("    *a : release\n", "by another name"),
        ("    env: &a release\n", "by another name"),
        (
            "    uses: acme/widget/.github/workflows/x.yml@3d3c42e5aac5ba805825da76410c181273ba90b1\n",
            "calls other than",
        ),
        ("    uses: ./.github/workflows/x.yml\n", "calls other than"),
        ("    \"uses\" : acme/widget@v1\n", "calls other than"),
        ("    {uses: acme/widget@v1}\n", "calls other than"),
        ("    uses:\n      acme/widget@v1\n", "calls other than"),
        ("      - uses: actions/checkout@v7\n", "calls other than"),
        ("    permissions:\n      contents: write\n", "more than read"),
        ("    permissions: {\"contents\": \"write\"}\n", "more than read"),
        ("    permissions:\n      contents:\n        write\n", "more than read"),
        ("    permissions: write-all\n", "names write-all"),
        ("    env:\n      A: &-c contents\n    permissions:\n      *-c : write\n", "an anchor"),
        ("    permissions:\n      *-c : write\n", "an anchor"),
        ("    needs: [&-c a]\n", "an anchor"),
        ("    permissions: {\"con\\\n      tents\": write}\n", "in braces"),
        ("    permissions:\n      {\"con\\\n      tents\": write}\n", "in braces"),
        ("    env: {A: \"${{ github.ref }}\"}\n", "in braces"),
        ("    permissions:\n      !<tag:yaml.org,2002:str> contents: read\n", "a tag"),
        ("    name: !<tag:yaml.org,2002:str> x\n", "a tag"),
        ("    ?\n      x\n", "a mark"),
        ("    permissions:\n", "without naming each"),
        ("    permissions: # none\n    name: x\n", "without naming each"),
        ("    permissions: read-all\n", "without naming each"),
        ("    permissions: null\n", "without naming each"),
        ("    permissions:\n      id-token: write\n", "a token or an image"),
        ("    container: acme/widget\n", "a token or an image"),
        ("    services:\n      a:\n        image: acme/widget\n", "a token or an image"),
    ] {
        let found = of_a_release(&format!("{plain}{more}"));
        assert!(found.iter().any(|f| f.contains(what)), "{more}{found:#?}");
    }
}

#[test]
fn both_jobs_ask_the_same_of_the_tag_first() {
    let first = script(&step("build", GUARD));
    assert_eq!(first, script(&step("release", GUARD)));
    for name in ["build", "release"] {
        assert!(steps(&job(name))[1].starts_with(&format!("      - name: {GUARD}\n")));
    }
}

#[test]
fn the_notes_are_written_in_the_build_and_are_data_where_they_are_published() {
    let notes = script(&step("build", "the notes of the release"));
    assert!(notes.contains("scripts/release-notes.sh \"$TAG\""));
    let publish = script(&step("release", PUBLISH));
    assert!(publish.contains("--rawfile notes \"$RUNNER_TEMP/release-notes.md\""));
    assert_eq!(publish.matches("release-notes").count(), 1, "{publish}");
}

const TAG: &str = "v9.8.7";
const OLD: &str = "tehas-v9.8.7-linux-x86_64.tar.gz";
const NEW: &str = "tehas-factory-v9.8.7-linux-x86_64.tar.gz";
const NOTES: &str = "release-notes.md";
const THREE: [&str; 3] = [OLD, NEW, NOTES];
/// A key for the test alone: what the stub signs with it, it checks with it.
const KEY: &str = "a throwaway key";

/// A stand-in for minisign: the signature is the sums of the key and of the
/// file with the comment, and the check holds all three.
const MINISIGN: &str = r#"#!/usr/bin/env bash
echo "$*" >>"$RUNNER_TEMP/signed"
while [ $# -gt 0 ]; do
  case $1 in -S | -V) mode=$1 ;; -s | -p) key=$2 ;; -m) m=$2 ;; -t) t=$2 ;; esac
  shift
done
if [ "$mode" = -S ]; then
  cat >/dev/null
  { echo untrusted; sha256sum <"$key"; echo "trusted comment: $t"; sha256sum <"$m"; } >"$m.minisig"
  [ ! -e "$RUNNER_TEMP/leave-one" ] || echo x >"$m.more"
else
  [ "$(sed -n 2p "$m.minisig")" = "$(sha256sum <"$key")" ] && [ "$(sed -n 4p "$m.minisig")" = "$(sha256sum <"$m")" ]
fi
"#;

/// The machine of the release job, with what the build handed over.
struct Machine {
    dir: TestDir,
    env: BTreeMap<String, String>,
}

impl Machine {
    /// The three files as the build made them, and their sums.
    fn new() -> Machine {
        let dir = TestDir::new("release-jobs");
        for d in ["tree/host/release", "rt/packages", "bin", "home"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        fs::create_dir_all(dir.join("rt/minisign-linux/x86_64")).unwrap();
        write_exe(dir.join("rt/minisign-linux/x86_64/minisign"), MINISIGN).unwrap();
        fs::write(
            dir.join("tree/host/release/minisign.pub"),
            format!("{KEY}\n"),
        )
        .unwrap();
        let mut m = Machine {
            dir,
            env: BTreeMap::new(),
        };
        for (var, file) in [
            ("SUM_TEHAS", OLD),
            ("SUM_TEHAS_FACTORY", NEW),
            ("SUM_NOTES", NOTES),
        ] {
            let bytes = format!("{file} as it was built\n");
            fs::write(m.handed(file), &bytes).unwrap();
            m.set(var, &sha256_hex(bytes.as_bytes()));
        }
        m.set("TAG", TAG);
        m.set("REPO", "acme/widget");
        m.set("GH_TOKEN", "a token");
        m
    }

    fn handed(&self, file: &str) -> PathBuf {
        self.dir.join("rt/packages").join(file)
    }

    fn dist(&self, file: &str) -> PathBuf {
        self.dir.join("rt/dist").join(file)
    }

    fn set(&mut self, name: &str, value: &str) {
        self.env.insert(name.to_string(), value.to_string());
    }

    /// Runs a script as the runner starts it, with this environment alone.
    fn run(&self, script: &str, more: &[(&str, &str)]) -> (i32, String) {
        let file = self.dir.join("step.sh");
        fs::write(&file, script).unwrap();
        let rt = self.dir.join("rt");
        let path = std::env::var("PATH").unwrap();
        let out = Command::new("bash")
            .args(["--noprofile", "--norc", "-eo", "pipefail"])
            .arg(&file)
            .current_dir(self.dir.join("tree"))
            .env_clear()
            .env("PATH", format!("{}:{path}", self.dir.join("bin").display()))
            .env("HOME", self.dir.join("home"))
            .env("RUNNER_TEMP", &rt)
            .env("DIST", rt.join("dist"))
            .envs(&self.env)
            .envs(more.iter().copied())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).to_string()
            + &String::from_utf8_lossy(&out.stderr);
        (out.status.code().unwrap_or(-1), said)
    }

    fn take(&self) -> (i32, String) {
        self.run(&script(&step("release", TAKE)), &[])
    }

    fn sign(&self, more: &[(&str, &str)]) -> (i32, String) {
        let mut env = vec![("MINISIGN_SECRET_KEY", KEY), ("MINISIGN_PASSWORD", "")];
        env.extend(more);
        self.run(&script(&step("release", SIGN)), &env)
    }

    fn taken() -> Machine {
        let m = Machine::new();
        let (code, said) = m.take();
        assert_eq!(code, 0, "{said}");
        m
    }

    fn signed(&self) -> String {
        fs::read_to_string(self.dir.join("rt/signed")).unwrap_or_default()
    }

    /// Whether a file with the key is left on the disk.
    fn key_left(&self) -> bool {
        fs::read_dir(self.dir.join("rt"))
            .unwrap()
            .any(|f| f.unwrap().file_name().to_string_lossy().starts_with("key."))
    }

    fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.dir.join("rt/dist"))
            .unwrap()
            .map(|f| f.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    /// A curl that writes its arguments down and answers `said`.
    fn curl(&self, said: &str) {
        let body = format!("#!/usr/bin/env bash\necho \"$*\" >>\"$RUNNER_TEMP/asked\"\n{said}\n");
        write_exe(self.dir.join("bin/curl"), body).unwrap();
    }

    fn asked(&self) -> String {
        fs::read_to_string(self.dir.join("rt/asked")).unwrap_or_default()
    }
}

/// What each job of release.yml asks of its checkout, in one line.
fn of_the_run() -> String {
    let head = format!("$({GIT_BIN} rev-parse HEAD)");
    format!("[ \"{head}\" = \"$GITHUB_SHA\" ] || {{ echo \"the checkout is {head}, the run is of $GITHUB_SHA\" >&2; exit 1; }}")
}

/// Why the jobs of a text do not all work on the commit of their run: each job
/// that checks out asks it in the step right after the checkout, or after the
/// look at the tag, which runs git, curl and jq alone.
fn not_on_the_tagged_commit(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let guard = script(&step("release", GUARD));
    for (name, job) in jobs(text) {
        let mut say = |what: &str| found.push(format!("{name}: {what}"));
        let all = steps(&job);
        if job.matches("actions/checkout@").count() != 1
            || !all[0].starts_with("      - uses: actions/checkout@")
        {
            say("its first step is not its one checkout");
            continue;
        }
        let behind = all.get(1).is_some_and(|s| {
            s.starts_with(&format!("      - name: {GUARD}\n")) && script(s) == guard
        });
        let asks = all.get(if behind { 2 } else { 1 });
        let runs = asks.map(|s| script(s)).unwrap_or_default();
        let Some((before, _)) = runs.split_once(&format!("{}\n", of_the_run())) else {
            say("it does not compare its checkout with the run's commit first");
            continue;
        };
        if !before
            .lines()
            .all(|l| l.starts_with("[ ") || l.starts_with("[[ "))
        {
            say("it runs something before it compares its checkout");
        }
        let key = |l: &str| l.starts_with("        ") && !l.starts_with("         ");
        let keys = asks.unwrap().lines().filter(|l| key(l));
        if keys.collect::<Vec<_>>() != ["        run: |"] {
            say("the step that compares has another key than its script");
        }
        let m = Machine::new();
        let git = "#!/bin/sh\n[ \"$*\" = 'rev-parse HEAD' ] && echo decaf\n";
        write_exe(m.dir.join("bin").join(GIT_BIN), git).unwrap();
        let env = m.dir.join("env").display().to_string();
        for (of, want) in [("decaf", 0), ("c0ffee", 1)] {
            let (code, said) = m.run(&runs, &[("GITHUB_SHA", of), ("GITHUB_ENV", &env)]);
            if code != want {
                say(&format!("a run of {of} on decaf ends with {code}: {said}"));
            }
        }
    }
    found
}

#[test]
fn each_job_of_a_release_works_on_the_tagged_commit() {
    let text = workflow();
    assert_eq!(not_on_the_tagged_commit(&text), Vec::<String>::new());
    // A job of its own is held without a word here.
    let checkout =
        "      - uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1\n";
    let more = format!("  later:\n    runs-on: ubuntu-24.04\n    steps:\n{checkout}");
    let run = |line: &str| format!("      - name: x\n        run: |\n          {line}\n");
    let first = "later: it does not compare its checkout with the run's commit first";
    for (steps, want) in [
        (String::new(), Some(first)),
        (run("cargo xtask adapter-fetch"), Some(first)),
        (run("cargo --version") + &run(&of_the_run()), Some(first)),
        (run(&of_the_run()), None),
    ] {
        let found = not_on_the_tagged_commit(&format!("{text}{more}{steps}"));
        assert_eq!(found, want.into_iter().collect::<Vec<_>>(), "{steps}");
    }
}

/// The gate works on the commit it is asked for, and each of its jobs says so
/// right after its checkout.
#[test]
fn each_job_of_the_release_gate_works_on_the_commit_it_gates() {
    let gate = fs::read_to_string(root().join(".github/workflows/release-gate.yml")).unwrap();
    assert!(!gate.contains("continue-on-error"));
    let whole = "      - name: the commit is a full commit id\n        run: |\n          \
                 [[ $COMMIT =~ ^[0-9a-f]{40}$ ]] || { echo \"not a full commit id: $COMMIT\" >&2; exit 1; }\n";
    let same = format!("      - name: the checkout is the commit\n        run: test \"$({GIT_BIN} rev-parse HEAD)\" = \"$COMMIT\"\n");
    let all = jobs(&gate);
    assert!(all.len() >= 7, "{} jobs", all.len());
    for (name, job) in all {
        assert!(
            job.contains("      COMMIT: ${{ inputs.commit }}\n"),
            "{name}"
        );
        assert_eq!(job.matches("actions/checkout@").count(), 1, "{name}");
        let steps = steps(&job);
        assert_eq!(steps[0], whole, "{name}");
        assert!(
            steps[1].starts_with("      - uses: actions/checkout@"),
            "{name}"
        );
        assert!(
            steps[1].contains("          ref: ${{ inputs.commit }}\n"),
            "{name}"
        );
        assert_eq!(steps[2], same, "{name}: right after its checkout");
    }
}

const COMMIT: &str = "the commit is the one the run is of, and its tag a release's";
const RUNNER: &str = "the runner builds for linux x86_64";

#[test]
fn a_moved_tag_or_one_that_is_no_releases_stops_both_jobs() {
    for (job, name) in [("build", RUNNER), ("release", COMMIT)] {
        let text = script(&step(job, name));
        let run = |tag: &str, head: &str| {
            let m = Machine::new();
            let body = format!("#!/bin/sh\n[ \"$*\" = 'rev-parse HEAD' ] && echo {head}\n");
            write_exe(m.dir.join("bin").join(GIT_BIN), body).unwrap();
            let env = m.dir.join("env").display().to_string();
            m.run(
                &text,
                &[("TAG", tag), ("GITHUB_SHA", "c0ffee"), ("GITHUB_ENV", &env)],
            )
        };
        for tag in ["v1.2.3", "v1.2.3-alpha.1", "v1.2.3-beta.12", "v1.2.3-rc.1"] {
            let (code, said) = run(tag, "c0ffee");
            assert_eq!(code, 0, "{job} {tag}: {said}");
        }
        for tag in [
            "",
            "v1.2",
            "v1.2.3-gamma.1",
            "v1.2.3/x",
            "v1.2.3 x",
            "xv1.2.3",
            "v1.2.3\n",
        ] {
            let (code, said) = run(tag, "c0ffee");
            assert_eq!(code, 1, "{job} {tag:?}: {said}");
            assert!(said.contains("not a release tag"), "{job} {tag:?}: {said}");
        }
        let (code, said) = run("v1.2.3", "decaf");
        assert_eq!(code, 1, "{job}: {said}");
        assert!(said.contains("the run is of c0ffee"), "{job}: {said}");
    }
}

const NAMES: &str = "every public name of the release before is kept";

/// The step that compares the public names, over these pages of releases and
/// with an xtask that ends with `code`: its exit code, what it said, and what
/// xtask was called with.
fn names_kept(pages: &[&str], code: i32) -> (i32, String, String) {
    let m = Machine::new();
    for (n, page) in pages.iter().enumerate() {
        fs::write(m.dir.join(format!("rt/page{}", n + 1)), page).unwrap();
    }
    // A page that is not there is one that curl cannot read.
    m.curl("url=${!#}\ncat \"$RUNNER_TEMP/page${url##*&page=}\" 2>/dev/null || exit 22");
    let cargo = format!(
        "#!/usr/bin/env bash\n\
         {{ echo \"$*, token ${{GH_TOKEN-none}}\"; cat \"$5\"; }} >>\"$RUNNER_TEMP/called\"\n\
         echo compared\nexit {code}\n"
    );
    write_exe(m.dir.join("bin/cargo"), cargo).unwrap();
    let summary = m.dir.join("summary").display().to_string();
    let text = script(&step("build", NAMES));
    let (code, said) = m.run(&text, &[("GITHUB_STEP_SUMMARY", &summary)]);
    // Each page is asked where the release is made, whose step is kept by its
    // sum, and an answer that is an error ends the asking.
    let publish = script(&step("release", PUBLISH));
    let api = publish
        .lines()
        .find_map(|l| l.strip_prefix("api="))
        .unwrap();
    let api = api.replace("$REPO", "acme/widget");
    for (n, asked) in m.asked().lines().enumerate() {
        let page = format!(" {api}/releases?per_page=100&page={}", n + 1);
        assert!(asked.starts_with("-fsS "), "{asked}");
        assert!(asked.ends_with(&page), "{asked}");
    }
    let called = fs::read_to_string(m.dir.join("rt/called")).unwrap_or_default();
    let list = m.dir.join("rt/published").display().to_string();
    if code == 0 {
        assert_eq!(fs::read_to_string(&summary).unwrap(), "compared\n");
    }
    (code, said, called.replace(&list, "LIST"))
}

#[test]
fn the_public_names_are_compared_with_every_published_release_or_the_build_stops() {
    let one = r#"[{"tag_name":"v9.8.6","draft":false},{"tag_name":"v9.8.7-rc.1","draft":true}]"#;
    let two = r#"[{"tag_name":"v9.8.5","draft":false}]"#;
    let whole = "xtask api-changes v9.8.7 --published LIST, token none\nv9.8.6\nv9.8.5\n";
    let (code, said, called) = names_kept(&[one, two, "[]"], 0);
    assert_eq!((code, called.as_str()), (0, whole), "{said}");
    for ends in [1, 2] {
        let (code, said, called) = names_kept(&[one, two, "[]"], ends);
        assert_eq!((code, called.as_str()), (ends, whole), "{said}");
    }
    // The second page cannot be read, is no list, or is nothing at all.
    for pages in [
        &[one][..],
        &[one, r#"{"message":"later"}"#, "[]"],
        &[one, "<html>", "[]"],
        &[one, "", "[]"],
    ] {
        let (code, said, called) = names_kept(pages, 0);
        assert_ne!(code, 0, "{pages:?}: {said}");
        assert_eq!(called, "", "{pages:?}");
    }
}

/// The tag is fetched again for its message: it is packed only while it names
/// the commit of the run, as an annotated tag or a plain one.
#[test]
fn the_pack_takes_the_tag_only_while_it_names_the_commit_of_the_run() {
    let other = "decaf000decaf000decaf000decaf000decaf000";
    // Nothing is a tag that is not there: the checkout may still hold it.
    for (at, code) in [(RUN, 0), (other, 1), ("", 1)] {
        let m = Machine::new();
        // The tag's own object is another than the commit it names.
        let body = format!(
            r#"#!/usr/bin/env bash
case "$*" in
  "fetch --quiet --force origin +refs/tags/$TAG:refs/tags/$TAG") [ -n "{at}" ] ;;
  "rev-parse "*"refs/tags/$TAG^{{commit}}") echo "{at}" | sed 's/^$/{RUN}/' ;;
  "rev-parse "*"refs/tags/$TAG") echo 7a97 ;;
  "rev-parse HEAD") echo "{RUN}" ;;
  for-each-ref*) echo "pi-rukas {RUN} release v0.1.0" ;;
esac
"#
        );
        write_exe(m.dir.join("bin").join(GIT_BIN), body).unwrap();
        write_exe(m.dir.join("bin/sha256sum"), "#!/bin/sh\n").unwrap();
        for d in ["tree/scripts", "rt/dist"] {
            fs::create_dir_all(m.dir.join(d)).unwrap();
        }
        let pack = "#!/bin/sh\n: >\"$RUNNER_TEMP/packed\"\n";
        write_exe(m.dir.join("tree/scripts/pack-release.sh"), pack).unwrap();
        let (ends, said) = m.run(&script(&step("build", "pack")), &[("GITHUB_SHA", RUN)]);
        assert_eq!(ends, code, "{at:?}: {said}");
        assert_eq!(m.dir.join("rt/packed").exists(), code == 0, "{at:?}");
        let shown = if at.is_empty() { "unknown" } else { at };
        let why =
            format!("the commit of {TAG} is {shown}, the run is of {RUN}; nothing was published");
        assert_eq!(said.contains(&why), code == 1, "{at:?}: {said}");
    }
}

/// Another archive than the pinned one leaves no program behind.
#[test]
fn minisign_comes_from_the_archive_of_the_pinned_sum() {
    let text = script(&step("release", "minisign at a pinned version"));
    let m = Machine::new();
    let program = m.dir.join("rt/minisign-linux/x86_64/minisign");
    fs::remove_file(&program).unwrap();
    let made = m.dir.join("made/minisign-linux/x86_64");
    fs::create_dir_all(&made).unwrap();
    fs::write(made.join("minisign"), "another\n").unwrap();
    let packed = Command::new("tar")
        .arg("-czf")
        .arg(m.dir.join("rt/other.tar.gz"))
        .arg("-C")
        .arg(m.dir.join("made"))
        .arg("minisign-linux")
        .status()
        .unwrap();
    assert!(packed.success());
    m.curl("while [ $# -gt 0 ]; do [ \"$1\" != -o ] || cp \"$RUNNER_TEMP/other.tar.gz\" \"$2\"; shift; done");
    let (code, said) = m.run(&text, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("FAILED"), "{said}");
    assert!(!program.exists());
}

#[test]
fn the_files_of_the_build_are_taken_weighed_and_signed_and_are_six() {
    let m = Machine::taken();
    let sums = [format!("{OLD}.sha256"), format!("{NEW}.sha256")];
    let mut four = vec![OLD.to_string(), NEW.to_string()];
    four.extend(sums);
    four.sort();
    assert_eq!(m.names(), four);
    for (file, var) in [(OLD, "SUM_TEHAS"), (NEW, "SUM_TEHAS_FACTORY")] {
        let sum = fs::read_to_string(m.dist(&format!("{file}.sha256"))).unwrap();
        assert_eq!(sum, format!("{}  {file}\n", m.env[var]));
    }
    let (code, said) = m.sign(&[("MINISIGN_PASSWORD", "a throwaway password")]);
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains("throwaway"), "{said}");
    for file in fs::read_dir(m.dir.join("rt")).unwrap() {
        let file = file.unwrap().path();
        let text = fs::read(&file).unwrap_or_default();
        let text = String::from_utf8_lossy(&text).into_owned();
        assert!(!text.contains("throwaway"), "{}", file.display());
    }
    four.extend([format!("{OLD}.minisig"), format!("{NEW}.minisig")]);
    four.sort();
    assert_eq!(m.names(), four);
    for (file, word) in [(OLD, "tehas"), (NEW, "tehas-factory")] {
        let sig = fs::read_to_string(m.dist(&format!("{file}.minisig"))).unwrap();
        let comment = format!("\ntrusted comment: {word} {TAG} {file}\n");
        assert!(sig.contains(&comment), "{sig}");
    }
    assert!(!m.key_left());
}

type Fault = (&'static str, &'static str, fn(&mut Machine));

#[test]
fn files_other_than_the_builds_are_not_taken() {
    let others = "the build handed over other files than its three";
    let no_sum = "the build gave no whole sum";
    let faults: [Fault; 20] = [
        ("a changed package", "FAILED", |m| {
            fs::write(m.handed(OLD), "changed\n").unwrap()
        }),
        ("an older package", "FAILED", |m| {
            fs::write(m.handed(NEW), "as it was built before\n").unwrap()
        }),
        ("changed notes", "FAILED", |m| {
            fs::write(m.handed(NOTES), "changed\n").unwrap()
        }),
        ("a file more", others, |m| {
            fs::write(m.handed("tehas-v9.9.9-linux-x86_64.tar.gz"), "x").unwrap()
        }),
        ("a hidden file more", others, |m| {
            fs::write(m.handed(".bashrc"), "x").unwrap()
        }),
        ("a folder more", others, |m| {
            fs::create_dir(m.handed("more")).unwrap()
        }),
        ("no old package", others, |m| {
            fs::remove_file(m.handed(OLD)).unwrap()
        }),
        ("no new package", others, |m| {
            fs::remove_file(m.handed(NEW)).unwrap()
        }),
        ("no notes", others, |m| {
            fs::remove_file(m.handed(NOTES)).unwrap()
        }),
        ("a link to the right bytes", others, |m| {
            let away = m.dir.join("away");
            fs::rename(m.handed(OLD), &away).unwrap();
            symlink(&away, m.handed(OLD)).unwrap();
        }),
        ("an empty sum", no_sum, |m| m.set("SUM_TEHAS", "")),
        ("an empty sum of the new package", no_sum, |m| {
            m.set("SUM_TEHAS_FACTORY", "")
        }),
        ("an empty sum of the notes", no_sum, |m| {
            m.set("SUM_NOTES", "")
        }),
        ("a sum of two lines", no_sum, |m| {
            let two = format!("{0}\n{0}", m.env["SUM_TEHAS"]);
            m.set("SUM_TEHAS", &two);
        }),
        ("a sum with a name", no_sum, |m| {
            let named = format!("{}  {OLD}", m.env["SUM_TEHAS"]);
            m.set("SUM_TEHAS", &named);
        }),
        ("swapped sums", "FAILED", |m| {
            let (old, new) = (
                m.env["SUM_TEHAS"].clone(),
                m.env["SUM_TEHAS_FACTORY"].clone(),
            );
            m.set("SUM_TEHAS", &new);
            m.set("SUM_TEHAS_FACTORY", &old);
        }),
        ("swapped packages", "FAILED", |m| {
            let away = m.dir.join("away");
            fs::rename(m.handed(OLD), &away).unwrap();
            fs::rename(m.handed(NEW), m.handed(OLD)).unwrap();
            fs::rename(&away, m.handed(NEW)).unwrap();
        }),
        ("notes too large for a page", "not 1 to 125000", |m| {
            let text = "x".repeat(125_001);
            fs::write(m.handed(NOTES), &text).unwrap();
            m.set("SUM_NOTES", &sha256_hex(text.as_bytes()));
        }),
        ("notes too large as they are sent", "not 1 to 125000", |m| {
            let notes = "\"".repeat(62_500);
            fs::write(m.handed(NOTES), &notes).unwrap();
            m.set("SUM_NOTES", &sha256_hex(notes.as_bytes()));
        }),
        ("notes of nothing", "not 1 to 125000", |m| {
            fs::write(m.handed(NOTES), "").unwrap();
            m.set("SUM_NOTES", &sha256_hex(b""));
        }),
    ];
    for (fault, words, plant) in faults {
        let mut m = Machine::new();
        plant(&mut m);
        let (code, said) = m.take();
        assert_eq!(code, 1, "{fault}: {said}");
        assert!(said.contains(words), "{fault}: {said}");
        assert_eq!(m.signed(), "", "{fault}");
    }
}

#[test]
fn a_folder_that_is_not_the_four_files_reaches_no_key() {
    let alone = "the release has not its 4 files alone";
    let not_built = "the packages are not the ones the build gave the sums of";
    let faults: [Fault; 9] = [
        ("a package more", alone, |m| {
            fs::write(m.dist("tehas-v9.9.9-linux-x86_64.tar.gz"), "x").unwrap()
        }),
        ("a signature already", alone, |m| {
            fs::write(m.dist(&format!("{OLD}.minisig")), "x").unwrap()
        }),
        ("no package", alone, |m| {
            fs::remove_file(m.dist(NEW)).unwrap()
        }),
        ("no sum", alone, |m| {
            fs::remove_file(m.dist(&format!("{OLD}.sha256"))).unwrap()
        }),
        ("a link", alone, |m| {
            let away = m.dir.join("away");
            fs::rename(m.dist(OLD), &away).unwrap();
            symlink(&away, m.dist(OLD)).unwrap();
        }),
        ("a changed package", not_built, |m| {
            fs::write(m.dist(OLD), "changed\n").unwrap()
        }),
        ("a changed package with its own sum", not_built, |m| {
            fs::write(m.dist(OLD), "changed\n").unwrap();
            let sum = format!("{}  {OLD}\n", sha256_hex(b"changed\n"));
            fs::write(m.dist(&format!("{OLD}.sha256")), sum).unwrap();
        }),
        ("a changed sum", not_built, |m| {
            fs::write(m.dist(&format!("{NEW}.sha256")), "x\n").unwrap()
        }),
        ("an empty sum of the build", not_built, |m| {
            m.set("SUM_TEHAS_FACTORY", "")
        }),
    ];
    for (fault, words, plant) in faults {
        let mut m = Machine::taken();
        plant(&mut m);
        let (code, said) = m.sign(&[]);
        assert_eq!(code, 1, "{fault}: {said}");
        assert!(said.contains(words), "{fault}: {said}");
        assert_eq!(m.signed(), "", "{fault}");
        assert!(!m.key_left(), "{fault}");
    }
}

#[test]
fn a_signature_of_another_key_or_a_file_beside_the_six_stops_the_release() {
    let m = Machine::taken();
    let (code, said) = m.sign(&[("MINISIGN_SECRET_KEY", "another key")]);
    assert_ne!(code, 0, "{said}");
    assert!(!m.key_left());

    let m = Machine::taken();
    let (code, said) = m.sign(&[("MINISIGN_SECRET_KEY", "")]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("MINISIGN_SECRET_KEY is not set"), "{said}");
    assert_eq!(m.signed(), "");

    let m = Machine::taken();
    fs::write(m.dir.join("rt/leave-one"), "").unwrap();
    let (code, said) = m.sign(&[]);
    assert_eq!(code, 1, "{said}");
    assert!(
        said.contains("the release has not its 6 files alone"),
        "{said}"
    );
    assert!(!m.key_left());
}

#[test]
fn the_build_gives_three_whole_sums_or_fails() {
    let sums = script(&step("build", SUMS));
    let run = |without: Option<&str>| {
        let m = Machine::new();
        if let Some(file) = without {
            fs::remove_file(m.handed(file)).unwrap();
        }
        fs::rename(m.dir.join("rt/packages"), m.dir.join("rt/dist")).unwrap();
        let output = m.dir.join("output").display().to_string();
        let (code, _) = m.run(&sums, &[("GITHUB_OUTPUT", &output)]);
        let given = fs::read_to_string(&output).unwrap_or_default();
        (code, given, m)
    };
    let (code, given, m) = run(None);
    assert_eq!(code, 0);
    let want = format!(
        "tehas={}\ntehas_factory={}\nnotes={}\n",
        m.env["SUM_TEHAS"], m.env["SUM_TEHAS_FACTORY"], m.env["SUM_NOTES"]
    );
    assert_eq!(given, want);
    for file in THREE {
        let (code, given, _m) = run(Some(file));
        assert_ne!(code, 0, "without {file}");
        assert_eq!(given, "", "without {file}");
    }
}

#[test]
fn a_published_release_or_no_plain_answer_stops_before_the_key() {
    for (answer, want, words) in [
        ("printf 404", 0, ""),
        ("printf 200", 1, "v9.8.7 is published already"),
        ("printf 403", 1, "the answer was 403"),
        ("printf 000; exit 6", 1, "the answer was none"),
    ] {
        let m = Machine::new();
        m.curl(answer);
        let (code, said) = m.run(&script(&step("release", PUBLISHED)), &[]);
        assert_eq!(code, want, "{answer}: {said}");
        assert!(said.contains(words), "{answer}: {said}");
        let asked = m.asked();
        assert!(
            asked.contains("/acme/widget/releases/tags/v9.8.7"),
            "{asked}"
        );
    }
}

/// A curl that makes a release, and answers for the tag's commit with the
/// lines of `at` one after the other, or with the run's own.
const PUBLISHING: &str = r#"case "$*" in
  *"Accept: application/vnd.github.sha "*"/repos/acme/widget/commits/refs/tags/$TAG")
    n=$(grep -c /commits/refs/tags/ "$RUNNER_TEMP/asked")
    [ -e "$RUNNER_TEMP/at" ] || { echo "$GITHUB_SHA"; exit; }
    sed -n "${n}p" "$RUNNER_TEMP/at" | grep . || exit 22 ;;
  *) echo '{"id": 7, "html_url": "https://example.invalid/r"}' ;;
esac"#;
const RUN: &str = "c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00";

#[test]
fn a_release_is_published_only_while_its_tag_names_the_commit_of_the_run() {
    let other = "decaf000decaf000decaf000decaf000decaf000";
    let (short, long) = (&RUN[..12], format!("{RUN}00"));
    // What GitHub says of the tag; nothing is a tag that is gone, or no answer.
    for said in [RUN, other, "", short, &long, "{}"] {
        let shown = if said == other { other } else { "unknown" };
        for look in [1, 2] {
            let m = Machine::taken();
            m.curl(PUBLISHING);
            let at = [[said, RUN], [RUN, said]][look - 1].join("\n") + "\n";
            fs::write(m.dir.join("rt/at"), at).unwrap();
            let publish = script(&step("release", PUBLISH));
            for file in [OLD, NEW] {
                fs::write(m.dist(&format!("{file}.minisig")), "signed\n").unwrap();
            }
            let (code, heard) = m.run(&publish, &[("GITHUB_SHA", RUN)]);
            let asked = m.asked();
            let same = said == RUN;
            assert_eq!(code, i32::from(!same), "{look} {said:?}: {heard}");
            let made = usize::from(same || look == 2);
            assert_eq!(asked.matches("-X POST").count(), made, "{look} {said:?}");
            let published = asked.matches("-X PATCH").count();
            assert_eq!(published, usize::from(same), "{look} {said:?}");
            if !same {
                let why = format!("the commit of {TAG} is {shown}, the run is of {RUN}; ");
                let then = [
                    "nothing was published",
                    "the draft of v9.8.7 stays unpublished: delete it on the page of releases",
                ][look - 1];
                assert!(heard.contains(&format!("{why}{then}")), "{heard}");
            }
        }
    }
}

#[test]
fn the_six_files_are_published_by_name_and_the_notes_as_they_are() {
    let mut m = Machine::new();
    let notes = "### Changes\n\n- `$(touch \"$RUNNER_TEMP/ran\")` and \"quotes\" and ${{ a }}";
    fs::write(m.handed(NOTES), notes).unwrap();
    m.set("SUM_NOTES", &sha256_hex(notes.as_bytes()));
    for (code, said) in [m.take(), m.sign(&[])] {
        assert_eq!(code, 0, "{said}");
    }
    m.curl(PUBLISHING);
    m.set("GITHUB_SHA", RUN);
    let (code, said) = m.run(&script(&step("release", PUBLISH)), &[]);
    assert_eq!(code, 0, "{said}");
    let asked = m.asked();
    let from = asked.find(" -d {").expect("the release's body") + 4;
    let mut body = serde_json::Deserializer::from_str(&asked[from..]).into_iter();
    let body: serde_json::Value = body.next().unwrap().unwrap();
    assert_eq!(body["body"], notes);
    // With target_commitish GitHub refuses a commit whose workflows are not the
    // default branch's to the token of a run, and with a tag there it is unused.
    assert_eq!(asked.matches("target_commitish").count(), 0, "{asked}");
    assert_eq!(body["draft"], true);
    assert_eq!(body["prerelease"], false);
    assert!(
        asked.contains("{\"draft\": false, \"make_latest\": \"true\"}"),
        "{asked}"
    );
    for tag in ["v9.8.7-alpha.1", "v9.8.7-beta.1", "v9.8.7-rc.1"] {
        fs::remove_file(m.dir.join("rt/asked")).unwrap();
        let (code, said) = m.run(&script(&step("release", PUBLISH)), &[("TAG", tag)]);
        assert_eq!(code, 0, "{said}");
        let asked = m.asked();
        assert!(asked.contains("\"prerelease\": true"), "{asked}");
        assert!(asked.contains("\"make_latest\": \"false\"}"), "{asked}");
    }
    assert!(!m.dir.join("rt/ran").exists());
    let sent: Vec<&str> = asked
        .lines()
        .filter_map(|l| l.split_once("/assets?name=").map(|(_, n)| n))
        .collect();
    let mut want = Vec::new();
    for file in [OLD, NEW] {
        for end in ["", ".minisig", ".sha256"] {
            want.push(format!("{file}{end}"));
        }
    }
    assert_eq!(sent, want);
}

/// The component's folder, as its job lands it and as the build is handed it.
fn component(m: &Machine, at: &str) -> PathBuf {
    let folder = m.dir.join(at).join("libexec/adapter");
    fs::create_dir_all(folder.join("dist")).unwrap();
    fs::create_dir_all(folder.join("kit/bin")).unwrap();
    for file in [
        "adapter.wasm",
        "dist/routes.json",
        "dist/operations.json",
        "kit/kit.json",
        "kit/bin/forge",
    ] {
        fs::write(folder.join(file), format!("{file}\n")).unwrap();
    }
    folder
}

#[test]
fn every_file_of_the_component_is_held_to_the_sum_its_job_gave() {
    let sum = script(&step("component", FILES));
    let check = script(&step("build", PINNED));
    let run = |plant: fn(&Path), files: Option<&str>| {
        let m = Machine::new();
        component(&m, "tree");
        fs::create_dir_all(m.dir.join("tree/api/adapter")).unwrap();
        let pin = format!("component-sha256={}\n", sha256_hex(b"adapter.wasm\n"));
        fs::write(m.dir.join("tree/api/adapter/component.pin"), pin).unwrap();
        let output = m.dir.join("output").display().to_string();
        let (code, said) = m.run(&sum, &[("GITHUB_OUTPUT", &output)]);
        assert_eq!(code, 0, "{said}");
        let given = fs::read_to_string(&output).unwrap();
        let given = given.trim_end().strip_prefix("files=").unwrap().to_string();
        plant(&component(&m, "rt/component"));
        m.run(&check, &[("FILES", files.unwrap_or(&given))])
    };
    let (code, said) = run(|_| (), None);
    assert_eq!(code, 0, "{said}");
    let words = "the component's files are not the ones its job gave the sum of";
    type InFolder = (&'static str, fn(&Path));
    let faults: [InFolder; 6] = [
        ("changed operations", |f| {
            fs::write(f.join("dist/operations.json"), "{}").unwrap()
        }),
        ("a changed route table", |f| {
            fs::write(f.join("dist/routes.json"), "{}").unwrap()
        }),
        ("a changed program of the kit", |f| {
            fs::write(f.join("kit/bin/forge"), "x").unwrap()
        }),
        ("a program more", |f| {
            fs::write(f.join("kit/bin/more"), "x").unwrap()
        }),
        ("a file less", |f| {
            fs::remove_file(f.join("dist/operations.json")).unwrap()
        }),
        ("a file by another name", |f| {
            fs::rename(f.join("kit/bin/forge"), f.join("kit/bin/other")).unwrap()
        }),
    ];
    for (fault, plant) in faults {
        let (code, said) = run(plant, None);
        assert_eq!(code, 1, "{fault}: {said}");
        assert!(said.contains(words), "{fault}: {said}");
    }
    let (code, said) = run(|_| (), Some(""));
    assert_eq!(code, 1, "an empty sum: {said}");
    assert!(said.contains(words), "{said}");
}
