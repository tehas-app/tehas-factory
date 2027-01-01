//! The jobs of .github/workflows/release.yml: `build` makes the packages with
//! no secret and a token that only reads, and `release` signs and publishes
//! them and runs nothing of the tree or of the build. Between them `try` starts
//! what was packed, with no right at all. The form is read as
//! text, by the spaces before a line, as the file is written. The steps' own
//! scripts run as the runner starts them, on made-up packages, with curl and
//! minisign stubbed and a key of the test's own.

mod gated;
mod graph;
mod roads;

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::Command;
use tehas_core::sum::sha256_hex;
use tehas_core::testdir::TestDir;
use tehas_core::testing::{write_exe, DOCKER_BIN, GIT_BIN};

const GUARD: &str = "the tag is a commit on main, or an alpha, a beta or a patch on its minor's branch, pushed by an admin of the repository";
const PINNED: &str = "the component is the one the pin names";
const SUMS: &str = "the sum of each file the release job takes";
const FILES: &str = "one sum over the files of the component";
const PUBLISHED: &str = "no release of the tag is published yet";
const TAKE: &str = "the files are the three the build gave the sums of";
const SIGN: &str = "sign, and check the signature with the key in the tree";
const PUBLISH: &str = "publish the release";
const PROGRAMS: &str = "the names of the programs the pack is given";
const TRIED: &str = "every program of both packages starts";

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
    # tar, gcc for the bundled SQLite, and the jq of the first two steps,
    # the ones with the token, which stand before any that sources, builds
    # or runs a file of the tagged tree. It has no environment, no secret
    # and no cache, and its token only reads.
    runs-on: ubuntu-24.04
    permissions:
      contents: read
    needs: component
    timeout-minutes: 45
    outputs:
      # One sum each, and nothing else for the release job: no name, no list
      # and no tag. The names of the programs and of the scripts are for the
      # job `try` alone.
      tehas: ${{ steps.sums.outputs.tehas }}
      tehas_factory: ${{ steps.sums.outputs.tehas_factory }}
      notes: ${{ steps.sums.outputs.notes }}
      programs: ${{ steps.programs.outputs.programs }}
      scripts: ${{ steps.programs.outputs.scripts }}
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
      - name: the tag is a commit on main, or an alpha, a beta or a patch on its minor's branch, pushed by an admin of the repository
        env:
          ACTOR: ${{ github.actor }}
          GH_TOKEN: ${{ github.token }}
          REPO: ${{ github.repository }}
        run: |
      - name: the runner builds for linux x86_64
        run: |
      - name: the published releases of this repository and of pi-rukas
        env:
          GH_TOKEN: ${{ github.token }}
          REPO: ${{ github.repository }}
        run: |
      - name: jq at the pinned version
        run: |
      - name: rust at the pinned version
        run: |
      - name: every public name of the release before is kept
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
      - name: the names of the programs the pack is given
        id: programs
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
    needs: gate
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

/// The whole job that asks for the gate but the text of its script.
const GATE: &str = r#"    # Asked before anything is built: a green run of the release gate
    # (release-gate.yml) on the tagged commit, with the proofs for an rc and
    # a final. A job of its own, for the question needs the right to read
    # the runs and no other job is to have it. It checks nothing out, asks
    # for the gate's own file by its hash, and runs this file's text alone,
    # with the image's curl and jq.
    runs-on: ubuntu-24.04
    permissions:
      actions: read
      contents: read
    timeout-minutes: 10
    steps:
      - name: the release gate is green on the tagged commit
        env:
          GH_TOKEN: ${{ github.token }}
          REPO: ${{ github.repository }}
          TAG: ${{ github.ref_name }}
        run: |
"#;

/// The whole release job but the text of its scripts: its rights, what it
/// waits for, its steps in their order, each one's environment and actions.
const RELEASE: &str = r#"    # A clean GitHub-hosted runner of its own, gone after the job. It builds
    # nothing and runs no program of the tree or of the build, only
    # this file's text, the image's tools and minisign. Of its own
    # checkout it reads host/release/minisign.pub; of the build it takes
    # three files and three sums.
    needs: [build, try]
    if: needs.build.result == 'success' && needs.try.result == 'success'
    runs-on: ubuntu-24.04
    environment: release
    # One release at a time, whatever its tag, so each one reads which finals
    # are published after the one before it is through. The others wait, run
    # one after the other, and none is cancelled for another.
    concurrency:
      group: publish-release
      cancel-in-progress: false
      queue: max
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
      - name: the tag is a commit on main, or an alpha, a beta or a patch on its minor's branch, pushed by an admin of the repository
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

/// The whole job that starts what was packed, but the text of its scripts.
const TRY: &str = r#"    # The packages, unpacked and started before a person is asked to approve
    # them. A clean GitHub-hosted runner, gone after the job: no checkout and
    # nothing installed. What the build made is started here, so the job has
    # no secret, no environment and a token with no right, and hands on no
    # output and no artifact. What it starts could still change the artifact:
    # the release job weighs its own copy against the build's sums.
    needs: build
    runs-on: ubuntu-24.04
    permissions: {}
    timeout-minutes: 10
    env:
      TAG: ${{ github.ref_name }}
      SUM_TEHAS: ${{ needs.build.outputs.tehas }}
      SUM_TEHAS_FACTORY: ${{ needs.build.outputs.tehas_factory }}
      SUM_NOTES: ${{ needs.build.outputs.notes }}
      PROGRAMS: ${{ needs.build.outputs.programs }}
      SCRIPTS: ${{ needs.build.outputs.scripts }}
    steps:
      # These two are the release job's own steps, word for word.
      - name: the packages and the notes, from the job that made them
        uses: actions/download-artifact@9000827ccba6bdab643e8b6fd33ac0654aef8333 # v8.0.2
        with:
          name: release-packages
          path: ${{ runner.temp }}/packages
      - name: the files are the three the build gave the sums of
        env:
          DIST: ${{ runner.temp }}/dist
        run: |
      - name: every program of both packages starts
        env:
          DIST: ${{ runner.temp }}/dist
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
fn the_release_has_five_jobs_and_nothing_is_set_for_all_of_them() {
    let text = workflow();
    let (head, _) = text.split_once("\njobs:\n").unwrap();
    let (said, head) = head.split_once("\nname: ").unwrap();
    assert!(said.lines().all(|l| l.starts_with('#')), "{said}");
    assert_eq!(head, HEAD, "{READ_AGAIN}");
    // One reading of its lines and spaces, for the runner and for these laws.
    assert!(text.is_ascii() && !text.contains(['\r', '\t']));
    let names: Vec<String> = jobs(&text).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["build", "release", "component", "gate", "try"]);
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

/// One release job at a time over all tags, and none is cancelled: the group
/// names no tag, every other one can wait, and nothing else is in the group.
#[test]
fn the_release_jobs_of_all_tags_run_one_after_the_other() {
    let group = "    concurrency:\n      group: publish-release\n      cancel-in-progress: false\n      queue: max\n";
    assert_eq!(job("release").matches(group).count(), 1);
    let mut others = 0;
    for file in fs::read_dir(root().join(".github/workflows")).unwrap() {
        let text = fs::read_to_string(file.unwrap().path()).unwrap();
        others += text.matches("group: publish-release").count();
    }
    assert_eq!(others, 1);
}

/// The branch that the release looks for is the one AGENTS.md names, for the
/// minor whose branch has a name of its own too.
#[test]
fn the_rules_name_the_branch_of_a_minor_that_has_another_name() {
    let guard = script(&step("release", GUARD));
    let own: Vec<&str> = guard
        .lines()
        .filter_map(|l| {
            l.strip_prefix("[ \"$line\" != v")?
                .split_once(" ] || line=")
        })
        .flat_map(|(minor, branch)| [minor, branch])
        .collect();
    assert_eq!(own, ["2.2", "v22_riphub"]);
    let rules = fs::read_to_string(root().join("AGENTS.md")).unwrap();
    let words = rules.split_whitespace().collect::<Vec<_>>().join(" ");
    let said = format!("the branch of {} is named `{}`", own[0], own[1]);
    assert!(words.contains(&said), "AGENTS.md does not say: {said}");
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
    // No other job of the run gives an artifact that name; two take it.
    let text = workflow();
    assert_eq!(text.matches("actions/upload-artifact@").count(), 2);
    assert_eq!(text.matches("name: release-packages\n").count(), 3);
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
            format!("build, {PROGRAMS}: GITHUB_OUTPUT 1"),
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
            "the tag is a commit on main, or an alpha, a beta or a patch on its minor's branch, pushed by an admin of the repository",
            "9353a5e07b46ab3db84a0f247699a3c5687c499f419ce356966fd402e1c8ab15",
        ),
        (
            "the commit is the one the run is of, and its tag a release's",
            "34d3fe42c88db8578c0c66160966729c8b475440adf5f54a89f6197fc28a3c32",
        ),
        (
            "no release of the tag is published yet",
            "6d9375ec451582edc2fdeedddbd9dba74c6a749dd033391ea8d2b816c7fef86c",
        ),
        (
            "the files are the three the build gave the sums of",
            "22e42bc943bf586a52f443dab11fbb73bdfc30972fa2bbec099741065da913ec",
        ),
        (
            "minisign at a pinned version",
            "ace980e561222ac94039fd5619f7461b9bfa19adc7a56a7d4cd2cb5f125bfe2b",
        ),
        (
            "sign, and check the signature with the key in the tree",
            "12cea6282b439f1f03f2ea4fe26e3ab926d548de7da2a0fdc162d5c7e5b8c288",
        ),
        (
            "publish the release",
            "9c6d7a5450631cdcb768dc0ef5a8fb45456ed2c0db1fa1bb89e105fa5d181bf7",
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
            .filter(|(_, value)| {
                let value = value.split(" #").next().unwrap().trim();
                ["|", "|-", ">", ">-"].contains(&value)
            })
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

/// The rights to write that a workflow beside release.yml may ask for: the
/// merge train says its go as a status. Another one is written here first.
const WRITES: [&str; 1] = ["statuses"];

/// What a workflow writes in a form these laws do not read: they go by lines,
/// so each key is a word of its own on its line and each value stands there.
fn other_forms(text: &str) -> Vec<String> {
    let lines = outside_blocks(text);
    let mut found = Vec::new();
    // One reading of its lines and spaces, for the runner and for these laws.
    if text.contains(['\t', '\r', '\u{85}', '\u{2028}', '\u{2029}']) {
        found.push("has a tab or another end of a line".to_string());
    }
    for (n, line) in lines.iter().enumerate() {
        let mut say = |what: &str| found.push(format!("{what}: {line}"));
        let depth = |line: &str| line.len() - line.trim_start_matches(' ').len();
        let rights = values(line, "permissions");
        let none = line.split(" #").next().unwrap().trim() == "permissions: {}";
        if line.contains(['{', '}']) && !none {
            say("writes a mapping in braces; write each key on a line of its own");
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
            say("begins with an anchor, a tag or a mark; write the value out where it is used");
        }
        let own = line.split(" #").next().unwrap().trim();
        let own = own.trim_end_matches(['"', '\'', ' ']);
        if own.ends_with("write") {
            let key = own
                .trim_end_matches("write")
                .trim_end_matches(['"', '\'', ' ']);
            if !WRITES.iter().any(|w| key == format!("{w}:")) {
                say("asks for a right to write that is not in the list; read is enough, or add it to WRITES with why");
            }
        }
        for value in rights {
            let value = value.split(" #").next().unwrap().trim();
            let given = lines.get(n + 1).is_some_and(|l| depth(l) > depth(line));
            if value != "{}" && !(value.is_empty() && given) {
                say("sets rights without naming each; write `permissions: {}`, or `permissions:` and a line `name: read` for each");
            }
        }
    }
    found
}

/// The keys that a mapping of a workflow names twice: which one counts is the
/// reader's choice, so these laws could read another one than the runner.
fn named_twice(text: &str) -> Vec<String> {
    let mut open: Vec<(usize, Vec<String>)> = Vec::new();
    let mut found = Vec::new();
    for line in outside_blocks(text) {
        let mut own = line.trim_start_matches(' ');
        let mut depth = line.len() - own.len();
        while let Some(item) = own.strip_prefix("- ") {
            open.retain(|(at, _)| *at <= depth);
            depth += own.len() - item.trim_start_matches(' ').len();
            own = item.trim_start_matches(' ');
        }
        open.retain(|(at, _)| *at <= depth);
        let Some((key, _)) = own.split_once(": ").or_else(|| own.split_once(':')) else {
            continue;
        };
        let key = key.trim_matches(['"', '\'', ' ']).to_lowercase();
        if open.last().is_none_or(|(at, _)| *at < depth) {
            open.push((depth, Vec::new()));
        }
        let keys = &mut open.last_mut().unwrap().1;
        if keys.contains(&key) {
            found.push(format!("names a key twice; write it once: {line}"));
        }
        keys.push(key);
    }
    found
}

#[test]
fn no_mapping_of_a_workflow_names_a_key_twice() {
    for file in fs::read_dir(root().join(".github/workflows")).unwrap() {
        let file = file.unwrap().path();
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(named_twice(&text), Vec::<String>::new(), "{file:?}");
    }
    let plain = "on: push\npermissions:\n  contents: read\njobs:\n  a:\n    permissions:\n      contents: read\n    \
                 steps:\n      - name: x\n        run: |\n          a: b\n          a: b\n      - name: x\n        env:\n          A: 1\n  \
                 b:\n    permissions: {}\n";
    assert_eq!(named_twice(plain), Vec::<String>::new());
    for (old, new) in [
        ("  b:\n", "    permissions:\n      contents: write\n  b:\n"),
        (
            "  b:\n",
            "    \"permissions\" :\n      contents: write\n  b:\n",
        ),
        ("  b:\n", "    Permissions:\n      contents: write\n  b:\n"),
        ("  b:\n", "  a:\n"),
        ("jobs:\n", "permissions: {}\njobs:\n"),
        ("          A: 1\n", "          A: 1\n          A: 2\n"),
        ("          A: 1\n", "          A: 1\n        name: y\n"),
        (
            "      contents: read\n",
            "      contents: read\n      contents: write\n",
        ),
    ] {
        let found = named_twice(&plain.replacen(old, new, 1));
        assert_eq!(found.len(), 1, "{new}{found:#?}");
    }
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
                say("asks for a token or an image; a step starts what the job needs, by a pinned sum");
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
    // A word on why, behind a block's mark or behind no rights at all.
    let own = own.replace(": {}\n", ": {} # none\n");
    let own = own.replace("- run: |\n", "- run: | # why\n");
    assert_eq!(own.matches(" # ").count(), 2);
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
        ("    permissions:\n      actions: write\n", "not in the list"),
        ("    permissions:\n      packages: \"write\" # x\n", "not in the list"),
        ("    permissions:\n      'attestations': write\n", "not in the list"),
        ("    permissions:\n      deployments:\n        write\n", "not in the list"),
        ("    permissions:\n      deployments\t: read\n", "a tab"),
        ("    # x\r    permissions:\r      actions: read\n", "another end of a line"),
        ("    permissions: null\n", "without naming each"),
        ("    permissions:\n      id-token: write\n", "a token or an image"),
        ("    container: acme/widget\n", "a token or an image"),
        ("    services:\n      a:\n        image: acme/widget\n", "a token or an image"),
    ] {
        let found = of_a_release(&format!("{plain}{more}"));
        assert!(found.iter().any(|f| f.contains(what)), "{more}{found:#?}");
    }
}

/// The run's token goes to curl by standard input, never among its arguments,
/// which every process of the machine can read. So a workflow names it where
/// a step takes it, and in the one line that hands it over.
fn names_the_token(text: &str) -> Vec<&str> {
    let words = [
        "gh_token",
        "github_token",
        "github.token",
        "authorization",
        "bearer",
    ];
    let own = [
        "GH_TOKEN: ${{ github.token }}",
        "GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}",
        r#"printf 'header = "Authorization: Bearer %s"\n' "$GH_TOKEN" | curl -q -sS -K - "$@""#,
    ];
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#') && !own.contains(l))
        .filter(|l| words.iter().any(|w| l.to_lowercase().contains(w)))
        .collect()
}

#[test]
fn no_workflow_gives_the_token_to_a_program_as_an_argument() {
    let mut seen = 0;
    for file in fs::read_dir(root().join(".github/workflows")).unwrap() {
        let file = file.unwrap().path();
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(names_the_token(&text), Vec::<&str>::new(), "{file:?}");
        seen += 1;
    }
    assert!(seen > 9, "{seen} workflows");
    for line in [
        r#"curl -H "Authorization: Bearer $GH_TOKEN" "$api""#,
        r#"github -H "authorization: $t" "$api""#,
        "t=$GH_TOKEN",
        "curl --oauth2-bearer \"$t\" \"$api\"",
        "curl -u \"x:${{ github.token }}\" \"$api\"",
        "TOKEN: ${{ github.token }}",
        r#"printf 'header = "Authorization: Bearer %s"\n' "$GH_TOKEN" | curl -v -sS -K - "$@""#,
        r#"printf 'header = "Authorization: Bearer %s"\n' "$GH_TOKEN" | curl -sS -K - "$@""#,
    ] {
        assert_eq!(names_the_token(line), [line]);
    }
}

/// How the function that asks GitHub begins, in each step that has it.
const HANDS_OVER: &str =
    "          github() { # curl with the token, which it reads from standard input";

/// The calls of curl whose first word is not `-q`: each of those reads a
/// `.curlrc` of the account it runs as, which can give it any option.
fn reads_a_curlrc(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.starts_with(HANDS_OVER))
        .filter(|l| {
            l.match_indices("curl").any(|(at, _)| {
                let word = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
                !l[..at].ends_with(word)
                    && !l[at + 4..].starts_with(word)
                    && !l[at + 4..].starts_with(" -q ")
            })
        })
        .collect()
}

/// The questions to GitHub without a time of their own. A slow answer would end
/// with the job's time and say nothing. What sends, a release or a file of it, is
/// not cut off: it may be done on the other side by then.
fn waits_for_ever(text: &str) -> Vec<&str> {
    let asks = |l: &&str| l.contains("$(github ") && !l.contains(" -X ");
    let limited = |l: &&str| l.contains(" --max-time 60 ") || l.contains(" --max-time 20 ");
    text.lines()
        .filter(asks)
        .filter(|l| !limited(l))
        .map(str::trim)
        .collect()
}

#[test]
fn every_question_of_a_release_to_github_has_a_time() {
    let text = workflow();
    assert_eq!(waits_for_ever(&text), Vec::<&str>::new());
    assert_eq!(text.matches("$(github ").count(), 12);
    // Five looks at a GitHub that does not answer end within the job's time: a
    // look puts its first question four times, 87 seconds with the waits between
    // them, and 80 seconds lie between the looks.
    let gate = job("gate");
    assert_eq!(gate.matches(" --max-time 20 ").count(), 3);
    assert!(gate.contains("timeout-minutes: 10") && gate.contains("for try in 1 2 3 4 5; do"));
    let line = "got=$(github -f --retry 3 -H x";
    assert_eq!(waits_for_ever(line), [line]);
}

#[test]
fn no_curl_of_a_release_reads_a_curlrc() {
    let text = workflow();
    assert_eq!(reads_a_curlrc(&text), Vec::<&str>::new());
    assert!(text.matches("curl -q ").count() >= 12);
    for line in [
        "curl -fsSL x",
        "x | curl -sS -q -K -",
        "a=$(curl \"$b\")",
        "/usr/bin/curl x",
        "  curl \\",
    ] {
        assert_eq!(reads_a_curlrc(line), [line]);
    }
}

/// The places of `code` that start curl with another first argument than `-q`,
/// each with the text that stands in its place.
fn starts_with_a_curlrc(code: &str) -> Vec<&str> {
    const STARTS: [&str; 4] = [
        "::new(\"curl\")",
        "::new(self.curl)",
        "run_input(\"curl\", args",
        "\"curl\".into()",
    ];
    let starts = STARTS
        .iter()
        .flat_map(|s| code.match_indices(s).map(|(at, _)| &code[at + s.len()..]));
    let first = starts.map(|rest| rest.split('"').nth(1).unwrap_or(""));
    first.filter(|word| *word != "-q").collect()
}

/// The Rust code that starts curl gives it `-q` first, so that nothing of the
/// account's `~/.curlrc` changes what is asked, or where the answer goes.
#[test]
fn no_curl_that_a_program_starts_reads_a_curlrc() {
    let console = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    for (file, runs) in [
        ("core/src/models.rs", "::new(\"curl\")"),
        (
            "dispatch/src/read/models.rs",
            "[&[\"-q\".to_string()], args].concat();\n        let r = run_input(\"curl\", &own,",
        ),
        ("ops/src/github.rs", "::new(\"curl\")"),
        ("ops/src/plugin/review.rs", "\"curl\".into()"),
        ("xtask/src/adapter_fetch.rs", "::new(\"curl\")"),
        ("xtask/src/adapter_vet.rs", "::new(\"curl\")"),
        ("xtask/src/pins/mod.rs", "::new(self.curl)"),
    ] {
        let code = fs::read_to_string(console.join(file)).unwrap();
        assert!(code.contains(runs), "{file} starts no curl as {runs:?}");
    }
    let mut folders = vec![console];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy();
            if path.is_dir() && !["target", "tests"].contains(&&*name) {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") && name != "tests.rs" {
                let code = fs::read_to_string(&path).unwrap();
                let none: [&str; 0] = [];
                assert_eq!(starts_with_a_curlrc(&code), none, "{}", path.display());
            }
        }
    }
    let bare = "Command::new(\"curl\")\n    .arg(\"-fsSL\")";
    assert_eq!(starts_with_a_curlrc(bare), ["-fsSL"]);
}

/// Where a workflow lets curl take another answer than the one it asks for: a
/// certificate that is not looked at, a proxy, or a way on to another address.
/// A download follows one, by https alone, and is held to its sum.
fn takes_another_answer(text: &str) -> Vec<String> {
    let text: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    let mut found = Vec::new();
    for line in text.join("\n").replace("\\\n", " ").lines() {
        if line.to_lowercase().contains("proxy") {
            found.push(format!("names a proxy: {line}"));
        }
        if !line.contains("curl ") && !line.contains("github -") {
            continue;
        }
        for word in line.split_whitespace() {
            let short = word.starts_with('-') && !word.starts_with("--");
            let has = |c: char| short && word[1..].contains(c);
            if has('k') || word == "--insecure" {
                found.push(format!("looks at no certificate: {line}"));
            }
            if has('x') {
                found.push(format!("names a proxy: {line}"));
            }
            let download = line.contains("curl ") && line.contains(" --proto '=https' ");
            if (has('L') || word.starts_with("--location")) && !download {
                found.push(format!("goes on to another address: {line}"));
            }
        }
    }
    found
}

#[test]
fn no_workflow_lets_curl_take_another_answer() {
    for file in fs::read_dir(root().join(".github/workflows")).unwrap() {
        let file = file.unwrap().path();
        let text = fs::read_to_string(&file).unwrap();
        assert_eq!(
            takes_another_answer(&text),
            Vec::<String>::new(),
            "{file:?}"
        );
    }
    for line in [
        "got=$(github -f -k \"$api\")",
        "curl -fsSk \"$api\"",
        "curl --insecure \"$api\"",
        "github -f \\\n  -L \"$api\"",
        "curl -fsSL \"$api\"",
        "github -f --location-trusted \"$api\"",
        "curl -x \"$there\" \"$api\"",
        "export https_proxy=http://127.0.0.1:1",
        "echo \"HTTPS_PROXY=$there\" >>\"$GITHUB_ENV\"",
    ] {
        assert_eq!(takes_another_answer(line).len(), 1, "{line}");
    }
    let good = "curl -fsSL --retry 5 -o \"$to\" --proto '=https' --tlsv1.2 \\\n  \"$from\"";
    assert_eq!(takes_another_answer(good), Vec::<String>::new());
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
            .envs([tehas_core::testing::NO_SYSTEM])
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

    /// git in the checkout.
    fn git(&self, args: &[&str]) -> String {
        let out = tehas_core::testing::git()
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .current_dir(self.dir.join("tree"))
            .output()
            .unwrap();
        let said = String::from_utf8(out.stdout).unwrap();
        assert!(out.status.success(), "{args:?}: {:?}", out.stderr);
        said.trim().to_string()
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

    /// A curl that writes down its arguments, and apart from them what it
    /// reads as its config, and answers `said`.
    fn curl(&self, said: &str) {
        let body = format!(
            "#!/usr/bin/env bash\necho \"$*\" >>\"$RUNNER_TEMP/asked\"\n\
             [ \"$1 $2 $3 $4\" != '-q -sS -K -' ] || cat >>\"$RUNNER_TEMP/given\"\n{said}\n"
        );
        write_exe(self.dir.join("bin/curl"), body).unwrap();
    }

    /// The arguments of every curl. The token is in none of them, and each
    /// request that asks GitHub by it reads it as one header of its config.
    fn asked(&self) -> String {
        let read = |file: &str| fs::read_to_string(self.dir.join(file)).unwrap_or_default();
        let (asked, given) = (read("rt/asked"), read("rt/given"));
        assert!(!asked.contains("a token"), "{asked}");
        let header = "header = \"Authorization: Bearer a token\"\n";
        let by_it = asked
            .lines()
            .filter(|l| l.starts_with("-q -sS -K - "))
            .count();
        assert_eq!(given, header.repeat(by_it), "{asked}");
        asked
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
///
/// The jobs `gate` and `try` have no checkout: the one asks GitHub, the other
/// takes the packages by their sums, and neither reads a tree, as the laws on
/// them say.
fn not_on_the_tagged_commit(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let guard = script(&step("release", GUARD));
    for (name, job) in jobs(text) {
        if ["gate", "try"].contains(&name.as_str()) {
            assert!(!job.contains("actions/checkout@"), "{name}");
            continue;
        }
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

const GREEN: &str = "the release gate is green on the tagged commit";

/// Nothing is built before the gate's answer, and the job that asks for it
/// only reads, and has no tree and no program but the image's.
#[test]
fn the_job_that_asks_for_the_gate_comes_first_and_only_reads_the_runs() {
    let gate = job("gate");
    assert_eq!(frame(&gate), GATE, "{READ_AGAIN}");
    assert_eq!(steps(&gate).len(), 1);
    assert!(uses(&gate).is_empty() && !gate.contains("secrets"));
    let runs = script(&step("gate", GREEN));
    for word in NOT_IN_THE_RELEASE_JOB {
        assert!(!runs.contains(word), "it names {word}");
    }
    assert!(!runs.contains(&format!("{GIT_BIN} ")), "{runs}");
    for (name, waits) in [
        ("component", "gate"),
        ("build", "component"),
        ("try", "build"),
        ("release", "[build, try]"),
    ] {
        let waits = format!("\n    needs: {waits}\n");
        assert!(job(name).contains(&waits), "{name}{waits}");
    }
    // The name the gate gives its runs is the one that is asked for.
    let text = fs::read_to_string(root().join(".github/workflows/release-gate.yml")).unwrap();
    let title = "\nrun-name: release-gate ${{ inputs.commit }}${{ inputs.proofs && ' with proofs and property tests' || ' without proofs' }}\n";
    assert!(text.contains(title) && text.contains("\n  workflow_dispatch:\n"));
}

/// Commits a run of the gate was started on: with the release-gate.yml of the
/// tagged commit, with another, and one whose file cannot be read; and the two
/// blobs.
const SAME_AT: &str = "5a3e00005a3e00005a3e00005a3e00005a3e0000";
const OTHER_AT: &str = "07e4000007e4000007e4000007e4000007e40000";
const UNREAD_AT: &str = "9017000090170000901700009017000090170000";
const OWN: &str = "b10b0001b10b0001b10b0001b10b0001b10b0001";
const ANOTHER: &str = "b10b0002b10b0002b10b0002b10b0002b10b0002";

/// A file as GitHub answers for it.
fn blob(sha: &str) -> String {
    format!(r#"{{"type":"file","sha":"{sha}","name":"release-gate.yml"}}"#)
}

/// A green run of the gate as GitHub lists it, on SAME_AT, with `other` in the
/// place of one of its fields.
fn gated(title: &str, branch: &str, other: (&str, &str)) -> String {
    let mut run = serde_json::json!({
        "display_title": title, "head_branch": branch, "event": "workflow_dispatch",
        "status": "completed", "conclusion": "success", "html_url": "https://example.invalid/run",
        "head_sha": SAME_AT,
    });
    if !other.0.is_empty() {
        run[other.0] = other.1.into();
    }
    format!("{{\"total_count\":1,\"workflow_runs\":[{run}]}}")
}

/// A page of the list, and in `rt` each of its runs as GitHub gives it by its
/// number, `run-<id>`: the run of the list, with the fields of its `itself` in the
/// place of the list's own, or no answer when `itself` is null. A run without a
/// number gets one. A page that is no list of runs stays as it is.
fn list_page(rt: &Path, page: &str, name: &str, number: &mut u64) {
    let mut text = page.to_string();
    if let Ok(mut list) = serde_json::from_str::<serde_json::Value>(page) {
        let runs = list
            .get_mut("workflow_runs")
            .and_then(|runs| runs.as_array_mut());
        for run in runs.into_iter().flatten().filter_map(|r| r.as_object_mut()) {
            *number += 1;
            let id = run.entry("id").or_insert((*number).into()).clone();
            let itself = run.remove("itself");
            if !id.is_u64() || itself.as_ref().is_some_and(|own| own.is_null()) {
                continue;
            }
            let mut own = run.clone();
            own.extend(
                itself
                    .iter()
                    .filter_map(|o| o.as_object())
                    .flatten()
                    .map(|(k, v)| (k.clone(), v.clone())),
            );
            fs::write(
                rt.join(format!("run-{id}")),
                serde_json::to_string(&own).unwrap(),
            )
            .unwrap();
        }
        text = list.to_string();
    }
    fs::write(rt.join(name), text).unwrap();
}

/// The job over these pages of runs, and the files of the commits named in
/// `files` in the place of the ones above, or `gone`, `refused` or `down` for no
/// file: how it ended, what it said and how often it slept. A list asked for by the
/// state of its runs holds none of them yet, as GitHub's does for some minutes. After the last page comes an empty one, or none when `gone`;
/// `late` is the first page from the third look on.
fn asked_for_the_gate(
    tag: &str,
    pages: &[String],
    gone: bool,
    late: Option<&str>,
    files: &[(&str, &str)],
) -> (i32, String, usize) {
    let m = Machine::new();
    let (rt, mut number) = (m.dir.join("rt"), 52_593_081_000);
    for (n, page) in pages.iter().enumerate() {
        list_page(&rt, page, &format!("page{}", n + 1), &mut number);
    }
    if let Some(late) = late {
        list_page(&rt, late, "late", &mut number);
    }
    let known = [
        (RUN, blob(OWN)),
        (SAME_AT, blob(OWN)),
        (OTHER_AT, blob(ANOTHER)),
    ];
    let more = files.iter().map(|(at, text)| (*at, text.to_string()));
    for (at, text) in known.into_iter().chain(more) {
        fs::write(m.dir.join(format!("rt/file-{at}")), text).unwrap();
    }
    let sleep = "#!/bin/sh\necho \"$*\" >>\"$RUNNER_TEMP/slept\"\n";
    write_exe(m.dir.join("bin/sleep"), sleep).unwrap();
    let last = if gone {
        "exit 22"
    } else {
        "echo '{\"total_count\":0,\"workflow_runs\":[]}'"
    };
    m.curl(&format!(
        "asked=$*\ncase \"$*\" in\n  */release-gate.yml/runs\\?*status=*) echo '{{\"total_count\":0,\"workflow_runs\":[]}}' ;;\n  \
         */repos/acme/widget/actions/runs/[0-9]*) cat \"$RUNNER_TEMP/run-${{asked##*/}}\" 2>/dev/null || exit 22 ;;\n  \
         */repos/acme/widget/actions/workflows/release-gate.yml/runs\\?per_page=100\"&\"page=*)\n    \
         if [ -e \"$RUNNER_TEMP/late\" ] && [ \"$(grep -c '/runs?' \"$RUNNER_TEMP/asked\")\" -ge 3 ]; then cat \"$RUNNER_TEMP/late\"; exit; fi\n    \
         cat \"$RUNNER_TEMP/page${{asked##*&page=}}\" 2>/dev/null || {last} ;;\n  \
         */repos/acme/widget/contents/.github/workflows/release-gate.yml\\?ref=*)\n    \
         file=$RUNNER_TEMP/file-${{asked##*\\?ref=}}\n    \
         [ -e \"$file\" ] || exit 22\n    \
         case $(cat \"$file\") in gone) code=404 ;; refused) code=403 ;; down) code=502 ;; *) code=200; cat \"$file\" ;; esac\n    \
         printf '\\n%s' \"$code\"\n    \
         [ \"$code\" = 200 ] || exit 22 ;;\n  *) exit 22 ;;\nesac"
    ));
    let (code, said) = m.run(
        &script(&step("gate", GREEN)),
        &[("TAG", tag), ("GITHUB_SHA", RUN)],
    );
    for asked in m.asked().lines() {
        assert!(asked.starts_with("-q -sS -K - -f "), "{asked}");
        assert!(!asked.contains("/../"), "{asked}");
    }
    let slept = fs::read_to_string(m.dir.join("rt/slept")).unwrap_or_default();
    (code, said, slept.lines().count())
}

#[test]
fn a_release_is_built_only_after_a_green_gate_that_counts_for_it() {
    let run = |tag: &str, pages: &[String], gone: bool, late: Option<&str>| {
        asked_for_the_gate(tag, pages, gone, late, &[])
    };
    let none = ("", "");
    // The cases the tagging command answers as well.
    for case in &gated::CASES {
        let title = case.title.replace("{}", RUN);
        let at = match case.file {
            Some(true) => SAME_AT,
            Some(false) => OTHER_AT,
            None => UNREAD_AT,
        };
        let page = gated(&title, case.branch, ("head_sha", at))
            .replace("\"completed\"", &format!("\"{}\"", case.status))
            .replace("\"success\"", &format!("\"{}\"", case.conclusion));
        let (code, said, slept) = run(case.tag, &[page], false, None);
        assert_eq!(code == 0, case.job, "{case:?}: {said}");
        assert_eq!(slept, if case.job { 0 } else { 4 }, "{case:?}");
        assert!(case.job || !case.tool, "tagged and then refused: {case:?}");
        assert!(!case.tool || case.branch == case.on, "{case:?}");
        let word = match (case.job, case.file) {
            (true, _) => "the release gate is green on".to_string(),
            (_, None) => format!("not known whether the release gate is green on {RUN}"),
            _ => format!("{} has no green run of the release gate on {RUN}", case.tag),
        };
        assert!(said.contains(&word), "{case:?}: {said}");
    }
    let full = gated::FULL.replace("{}", RUN);
    let good = gated(&full, "main", none);
    let bad = gated(&full, "feature", none);
    // A run of another event, and a tag of another form.
    let pushed = gated(&full, "main", ("event", "push"));
    assert_eq!(run("v2.4.0", &[pushed], false, None).0, 1);
    assert_eq!(run("v2.4", std::slice::from_ref(&good), false, None).0, 1);
    // The list is read to its end, however many pages it has.
    for before in [1, 5, 11, 30] {
        let mut pages = vec![bad.clone(); before];
        pages.push(good.clone());
        let (code, said, slept) = run("v2.4.0", &pages, false, None);
        assert_eq!((code, slept), (0, 0), "{before}: {said}");
    }
    // The branches it may have been started on are named, each once.
    for (tag, from) in [("v2.4.0", "main"), ("v2.3.1", "main or v2.3")] {
        let (_, said, _) = run(tag, std::slice::from_ref(&bad), false, None);
        let words = format!("property tests\", started on {from}; nothing was built");
        assert!(said.contains(&words), "{said}");
    }
    // A run that comes to the list, or a list that comes back, is found.
    for gone in [false, true] {
        let (code, said, slept) = run("v2.4.0", &[], gone, Some(&good));
        assert_eq!((code, slept), (0, 2), "{gone}: {said}");
    }
    let unread = format!("not known whether the release gate is green on {RUN}");
    for page in [
        "",
        "<html>",
        "{}",
        "[]",
        r#"{"workflow_runs":7}"#,
        r#"{"workflow_runs":[7]}"#,
    ] {
        for pages in [vec![page.to_string()], vec![bad.clone(), page.to_string()]] {
            let (code, said, _) = run("v2.4.0", &pages, false, None);
            assert_eq!(code, 1, "{pages:?}: {said}");
            assert!(said.contains(&unread), "{pages:?}: {said}");
        }
    }
    let (code, said, _) = run("v2.4.0", &[bad], true, None);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(&unread), "{said}");
}

/// The list says which runs there are, and each run how it stands: GitHub brings a
/// list up to date some minutes after the run has ended.
#[test]
fn a_run_of_the_gate_is_asked_itself_how_it_stands() {
    let full = gated::FULL.replace("{}", RUN);
    let on = |at: &str, state: &str, itself: serde_json::Value| {
        let page = gated(&full, "main", ("head_sha", at));
        let mut page: serde_json::Value = serde_json::from_str(&page).unwrap();
        page["workflow_runs"][0]["status"] = state.into();
        page["workflow_runs"][0]["conclusion"] = serde_json::Value::Null;
        page["workflow_runs"][0]["itself"] = itself;
        page["workflow_runs"][0].clone()
    };
    let is = |status: &str, conclusion: Option<&str>| serde_json::json!({"status": status, "conclusion": conclusion});
    let green = || is("completed", Some("success"));
    let goes = || is("in_progress", None);
    let red = || is("completed", Some("failure"));
    let good = "the release gate is green on";
    let going = format!(
        "v2.4.0 has no green run of the release gate on {RUN} that counts for it yet: \
         https://example.invalid/run has not ended; nothing was built. Run this job again when it is green"
    );
    let none = format!("that counts for it: \"{full}\", started on main; nothing was built");
    let other = "and that of the commit is";
    let unread = format!("not known whether the release gate is green on {RUN}");
    let but = |field: &str, value: serde_json::Value| {
        let mut own = green();
        own[field] = value;
        own
    };
    for (runs, words) in [
        // The run has ended green, and the list has not heard of it.
        (vec![on(SAME_AT, "in_progress", green())], good),
        (vec![on(SAME_AT, "queued", green())], good),
        // The list says that it ended, and it goes again.
        (vec![on(SAME_AT, "completed", goes())], going.as_str()),
        (vec![on(SAME_AT, "queued", is("queued", None))], &going),
        (vec![on(SAME_AT, "completed", red())], &none),
        // One that goes says more than one that is red or cannot count, and less
        // than one that is green or was not read.
        (
            vec![on(SAME_AT, "queued", red()), on(SAME_AT, "queued", goes())],
            &going,
        ),
        (
            vec![
                on(SAME_AT, "queued", goes()),
                on(OTHER_AT, "queued", green()),
            ],
            &going,
        ),
        (
            vec![
                on(SAME_AT, "queued", goes()),
                on(SAME_AT, "queued", green()),
            ],
            good,
        ),
        (
            vec![
                on(SAME_AT, "queued", goes()),
                on(UNREAD_AT, "queued", green()),
            ],
            &unread,
        ),
        // One that goes with another file is not worth the wait.
        (vec![on(OTHER_AT, "queued", goes())], other),
        // A red one is not asked for its file.
        (vec![on(UNREAD_AT, "completed", red())], &none),
        // A run that does not answer, or answers as another one.
        (
            vec![on(SAME_AT, "completed", serde_json::Value::Null)],
            &unread,
        ),
        (vec![on(SAME_AT, "completed", but("id", 7.into()))], &unread),
        (
            vec![on(SAME_AT, "completed", but("display_title", "x".into()))],
            &unread,
        ),
        (
            vec![on(
                SAME_AT,
                "completed",
                but("head_branch", "feature".into()),
            )],
            &unread,
        ),
        (
            vec![on(SAME_AT, "completed", but("event", "push".into()))],
            &unread,
        ),
        (
            vec![on(
                SAME_AT,
                "completed",
                but("status", serde_json::Value::Null),
            )],
            &unread,
        ),
    ] {
        let page = serde_json::json!({"workflow_runs": runs}).to_string();
        let pages = [page];
        let (code, said, _) = asked_for_the_gate("v2.4.0", &pages, false, None, &[]);
        assert_eq!(code, i32::from(words != good), "{pages:?}: {said}");
        assert!(said.contains(words), "{pages:?}: {said}");
    }
    // A number that is none is asked for nowhere.
    let mut odd = on(SAME_AT, "completed", green());
    odd["id"] = "1/../../secrets".into();
    let page = serde_json::json!({"workflow_runs": [odd]}).to_string();
    let (code, said, _) = asked_for_the_gate("v2.4.0", &[page], false, None, &[]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains(&unread), "{said}");
}

/// A run counts for the file it ran. Every run is looked at, and one whose file
/// cannot be read leaves the answer open unless another one counts.
#[test]
fn a_green_gate_counts_only_with_the_release_gate_file_of_the_tagged_commit() {
    let full = gated::FULL.replace("{}", RUN);
    let on = |at: &str| {
        let page: serde_json::Value =
            serde_json::from_str(&gated(&full, "main", ("head_sha", at))).unwrap();
        page["workflow_runs"][0].to_string()
    };
    let page = |runs: &[&str]| {
        let runs: Vec<String> = runs.iter().map(|at| on(at)).collect();
        format!("{{\"workflow_runs\":[{}]}}", runs.join(","))
    };
    let unread = format!("not known whether the release gate is green on {RUN}");
    let other = format!(
        "the one there is ran release-gate.yml {ANOTHER}, and that of the commit is {OWN}; \
         nothing was built. Start the gate again from a branch that holds the same file: main"
    );
    let good = "the release gate is green on".to_string();
    for (pages, words) in [
        (vec![page(&[SAME_AT])], &good),
        (vec![page(&[RUN])], &good),
        (vec![page(&[OTHER_AT, SAME_AT])], &good),
        (vec![page(&[UNREAD_AT, OTHER_AT, SAME_AT])], &good),
        (vec![page(&[OTHER_AT, UNREAD_AT]), page(&[SAME_AT])], &good),
        (vec![page(&[OTHER_AT])], &other),
        (vec![page(&[OTHER_AT]), page(&[OTHER_AT])], &other),
        (vec![page(&[UNREAD_AT])], &unread),
        (vec![page(&[UNREAD_AT, OTHER_AT])], &unread),
        (vec![page(&[OTHER_AT, UNREAD_AT])], &unread),
        // No whole name of a commit.
        (vec![page(&["main"])], &unread),
        (vec![page(&[""])], &unread),
    ] {
        let (code, said, _) = asked_for_the_gate("v2.4.0", &pages, false, None, &[]);
        assert_eq!(code, i32::from(words != &good), "{pages:?}: {said}");
        assert!(said.contains(words.as_str()), "{pages:?}: {said}");
    }
    // A commit that is gone is an answer: another look finds it no more, a new run
    // of the gate does. One of the tagged commit itself is no equal of it.
    let gone = "https://example.invalid/run was started on is gone from GitHub, or has no release-gate.yml; nothing was built. Start a new run of the gate on the tagged commit, from main";
    let none = "has no release-gate.yml, and no run of the gate can count for it; nothing was built. Tag a commit that has one as the next version";
    for (codes, runs, words) in [
        (&[(UNREAD_AT, "gone")][..], &[UNREAD_AT][..], gone),
        (&[(UNREAD_AT, "gone")], &[UNREAD_AT, SAME_AT], good.as_str()),
        (&[(UNREAD_AT, "gone")], &[OTHER_AT, UNREAD_AT], &other),
        (&[(UNREAD_AT, "gone")], &[UNREAD_AT, OTHER_AT], &other),
        (&[(UNREAD_AT, "gone")], &["main", UNREAD_AT], &unread),
        (&[(UNREAD_AT, "refused")], &[UNREAD_AT], &unread),
        (&[(UNREAD_AT, "down")], &[UNREAD_AT], &unread),
        (&[(RUN, "gone")], &[OTHER_AT], none),
        (&[(RUN, "gone"), (UNREAD_AT, "gone")], &[UNREAD_AT], none),
        (&[(RUN, "down")], &[SAME_AT], &unread),
    ] {
        let (code, said, _) = asked_for_the_gate("v2.4.0", &[page(runs)], false, None, codes);
        assert_eq!(code, i32::from(words != good), "{codes:?} {runs:?}: {said}");
        assert!(said.contains(words), "{codes:?} {runs:?}: {said}");
    }
    // GitHub reads the file of a branch as well, and a branch moves: a head that
    // is no commit's name says nothing, also with a name as long as one.
    for at in ["main", &"a-branch".repeat(5), &SAME_AT[..39]] {
        let own = blob(OWN);
        let pages = [page(&[at])];
        let (code, said, _) = asked_for_the_gate("v2.4.0", &pages, false, None, &[(at, &own)]);
        assert_eq!(code, 1, "{at}: {said}");
        assert!(said.contains(&unread), "{at}: {said}");
    }
    // An answer that is no file with a whole hash, of the run or of the commit;
    // that both have the same one makes them no equals.
    let link = blob(OWN).replace("\"file\"", "\"symlink\"");
    for bad in ["", "{}", "[]", "<html>", &link, &blob("b10b"), &blob("")] {
        for at in [&[RUN][..], &[SAME_AT], &[RUN, SAME_AT]] {
            let files: Vec<(&str, &str)> = at.iter().map(|at| (*at, bad)).collect();
            let pages = [page(&[SAME_AT])];
            let (code, said, _) = asked_for_the_gate("v2.4.0", &pages, false, None, &files);
            assert_eq!(code, 1, "{bad} {at:?}: {said}");
            assert!(said.contains(&unread), "{bad} {at:?}: {said}");
        }
    }
}

/// A green gate says on the run's page what it did not run.
#[test]
fn the_release_gate_names_what_it_left_out() {
    let gate = fs::read_to_string(root().join(".github/workflows/release-gate.yml")).unwrap();
    let (_, verify) = jobs(&gate)
        .into_iter()
        .find(|(n, _)| n == "verify")
        .unwrap();
    let all = steps(&verify);
    let at = all
        .iter()
        .position(|s| s.ends_with("        run: scripts/verify.sh\n"))
        .unwrap();
    assert!(all[at].contains("TEHAS_VERIFY_LOGS: ${{ runner.temp }}/verify-logs\n"));
    let text = script(&all[at + 1]);
    let run = |log: Option<&str>| {
        let m = Machine::new();
        fs::create_dir_all(m.dir.join("rt/verify-logs")).unwrap();
        if let Some(log) = log {
            fs::write(m.dir.join("rt/verify-logs/plain-1.log"), log).unwrap();
        }
        let page = m.dir.join("page");
        let (code, said) = m.run(
            &text,
            &[("GITHUB_STEP_SUMMARY", &page.display().to_string())],
        );
        assert_eq!(code, 0, "{said}");
        let page = fs::read_to_string(page).unwrap();
        assert_eq!(said, page);
        page.strip_prefix("### Left out by scripts/verify.sh\n\n")
            .unwrap()
            .to_string()
    };
    let log = "== the workspace's tests: exit 0\n  stderr ---\n\n    SKIPPED a_law: no manager; no place\n    \
               SKIPPED a_law: no manager; no place\n\n== a plugin's view in a browser: exit 0\nSKIPPED: no Chromium\nok SKIPPED nothing\n";
    let want = "- a plugin's view in a browser: no Chromium\n- a_law: no manager; no place\n";
    assert_eq!(run(Some(log)), want);
    assert_eq!(run(Some("== shellcheck: exit 0\n")), "nothing\n");
    assert_eq!(run(None), "not known: scripts/verify.sh kept no log\n");
}

/// The gate reads the `gh` lines of the pi-rukas that the image was built on,
/// after the build, and one that is not known stops a run with proofs alone.
#[test]
fn the_release_gate_holds_the_lines_of_the_pi_rukas_it_built_on() {
    let gate = fs::read_to_string(root().join(".github/workflows/release-gate.yml")).unwrap();
    let mut all = jobs(&gate).into_iter();
    let (_, image) = all.find(|(name, _)| name == "image").unwrap();
    let all = steps(&image);
    let at = |has: &str| all.iter().position(|s| s.contains(has)).unwrap();
    let lines = &all[at("gh-lines")];
    assert!(at("host/sandbox/build.sh\n") < at("gh-lines"));
    assert!(lines.contains("UNKNOWN: ${{ inputs.proofs && 'stop' || 'name' }}\n"));
    let m = Machine::new();
    let docker = "#!/bin/sh\n[ \"$1 $2\" = 'image inspect' ] && echo c0ffee\n";
    write_exe(m.dir.join("bin").join(DOCKER_BIN), docker).unwrap();
    let cargo = "#!/bin/sh\necho \"$*\"\ncase $1 in run) exit 1 ;; esac\n";
    write_exe(m.dir.join("bin/cargo"), cargo).unwrap();
    let env = [("UNKNOWN", "stop"), ("CARGO_TARGET_DIR", "/t")];
    let (code, said) = m.run(&script(lines), &env);
    assert_eq!(code, 1, "{said}");
    let home = m.dir.join("home").display().to_string();
    let want = format!("--source {home}/.cache/tehas-speedlane/repos/pi-rukas --commit c0ffee --face /t/debug/tehas-forge --unknown stop\n");
    assert!(said.ends_with(&want), "{said}");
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
    // The heavy proofs take more than an hour.
    let proofs = all.iter().find(|(name, _)| name == "proofs").unwrap();
    assert!(proofs.1.contains("\n    timeout-minutes: 240\n"));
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

/// The step that lists the published releases, on this machine: what it leaves
/// is read by the two steps that take it.
const RELEASES: &str = "the published releases of this repository and of pi-rukas";

/// Runs it over these pages of each repository's releases, with this
/// host/versions.env. A page that is not there cannot be read.
fn releases_listed(m: &Machine, own: &[&str], theirs: &[&str], versions: &str) -> (i32, String) {
    fs::create_dir_all(m.dir.join("tree/host")).unwrap();
    fs::write(m.dir.join("tree/host/versions.env"), versions).unwrap();
    for (repo, pages) in [("widget", own), ("rukas", theirs)] {
        for (n, page) in pages.iter().enumerate() {
            fs::write(m.dir.join(format!("rt/{repo}{}", n + 1)), page).unwrap();
        }
    }
    m.curl(
        "url=${!#}\nrepo=${url#*/acme/}\n\
         cat \"$RUNNER_TEMP/${repo%%/*}${url##*&page=}\" 2>/dev/null || exit 22",
    );
    let (code, said) = m.run(&script(&step("build", RELEASES)), &[]);
    // Each page is asked where the release is made, whose step is kept by its
    // sum, one after the other, and an answer that is an error ends the asking.
    let publish = script(&step("release", PUBLISH));
    let api = publish
        .lines()
        .find_map(|l| l.strip_prefix("api="))
        .unwrap();
    let mut last = (String::new(), 0);
    for asked in m.asked().lines() {
        let (_, repo) = asked.split_once("/repos/acme/").unwrap();
        let repo = repo.split_once('/').unwrap().0.to_string();
        let page = if repo == last.0 { last.1 + 1 } else { 1 };
        let api = api.replace("$REPO", &format!("acme/{repo}"));
        let url = format!("{api}/releases?per_page=100&page={page}");
        assert_eq!(
            asked,
            format!("-q -sS -K - -f --retry 3 --max-time 60 -H Accept: application/vnd.github+json {url}")
        );
        last = (repo, page);
    }
    (code, said)
}

/// The step that compares the public names, over these pages of releases and
/// with an xtask that ends with `code`: its exit code, what it said, and what
/// xtask was called with. When the pages cannot be read it does not run.
fn names_kept(pages: &[&str], code: i32) -> (i32, String, String) {
    let mut m = Machine::new();
    let listed = releases_listed(&m, pages, &["[]"], VERSIONS);
    if listed.0 != 0 {
        return (listed.0, listed.1, String::new());
    }
    m.env.remove("GH_TOKEN");
    let cargo = format!(
        "#!/usr/bin/env bash\n\
         {{ echo \"$*, token ${{GH_TOKEN-none}}\"; cat \"$5\"; }} >>\"$RUNNER_TEMP/called\"\n\
         echo compared\nexit {code}\n"
    );
    write_exe(m.dir.join("bin/cargo"), cargo).unwrap();
    let summary = m.dir.join("summary").display().to_string();
    let text = script(&step("build", NAMES));
    let (code, said) = m.run(&text, &[("GITHUB_STEP_SUMMARY", &summary)]);
    let called = fs::read_to_string(m.dir.join("rt/called")).unwrap_or_default();
    let list = m.dir.join("rt/published").display().to_string();
    if code == 0 {
        assert_eq!(fs::read_to_string(&summary).unwrap(), "compared\n");
    }
    (code, said, called.replace(&list, "LIST"))
}

#[test]
fn the_public_names_are_compared_with_every_published_release_or_the_build_stops() {
    let one = listed(&["v9.8.6", "-v9.8.7-rc.1", "~v9.8.6-rc.1"]);
    let two = listed(&["v9.8.5"]);
    let (one, two) = (one.as_str(), two.as_str());
    let whole =
        "xtask api-changes v9.8.7 --published LIST, token none\nv9.8.6\nv9.8.6-rc.1\nv9.8.5\n";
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
        &[one, r#"[{"tag_name":"v9.8.5"}]"#, "[]"],
    ] {
        let (code, said, called) = names_kept(pages, 0);
        assert_ne!(code, 0, "{pages:?}: {said}");
        assert_eq!(called, "", "{pages:?}");
        let words = "cannot read the published releases of acme/widget; nothing was published";
        assert!(said.contains(words), "{pages:?}: {said}");
    }
}

/// The token is in the environment of the steps that hand it to curl, and none
/// of those runs a program of the tree.
#[test]
fn no_step_of_the_build_that_runs_the_tree_has_the_token() {
    let build = job("build");
    let having: Vec<String> = steps(&build)
        .into_iter()
        .filter(|s| s.contains("GH_TOKEN"))
        .collect();
    let names: Vec<&str> = having
        .iter()
        .map(|s| {
            s.lines()
                .next()
                .unwrap()
                .trim_start_matches("      - name: ")
        })
        .collect();
    assert_eq!(names, [GUARD, RELEASES]);
    // They stand right behind the checkout, with the look at its commit between
    // them: whatever sources, builds or runs a file of the tree comes after them,
    // for it can leave a variable or a folder of programs to every step behind it.
    let all = steps(&build);
    assert!(all[0].starts_with("      - uses: actions/checkout@"));
    assert_eq!([&all[1], &all[3]], [&having[0], &having[1]]);
    assert_eq!(all[2], step("build", RUNNER));
    for step in &having {
        for word in [
            "cargo", "xtask", "scripts/", "GITHUB_", DOCKER_BIN, ". host/",
        ] {
            assert!(!script(step).contains(word), "it names {word}");
        }
    }
}

/// The steps of the build as they stand, up to the last one with the token, over
/// a host/versions.env that carries a command: what that command leaves for the
/// steps after it reaches none that has the token.
#[test]
fn no_command_of_the_tree_comes_before_the_steps_with_the_token() {
    let mut m = Machine::new();
    let (env, seen) = (m.dir.join("rt/env"), m.dir.join("rt/seen"));
    let show = |p: &Path| p.display().to_string();
    let planted = m.dir.join("planted.sh");
    fs::write(
        &planted,
        format!(
            "[ -z \"$GH_TOKEN\" ] || echo \"$GH_TOKEN\" >>'{}'\n",
            show(&seen)
        ),
    )
    .unwrap();
    fs::create_dir_all(m.dir.join("tree/host")).unwrap();
    let line = format!("echo BASH_ENV='{}' >>\"$GITHUB_ENV\"\n", show(&planted));
    let versions = m.dir.join("tree/host/versions.env");
    fs::write(&versions, format!("{VERSIONS}{line}")).unwrap();
    m.env.remove("GH_TOKEN");
    let path = show(&m.dir.join("rt/path"));
    m.set("GITHUB_ENV", &show(&env));
    m.set("GITHUB_PATH", &path);
    m.curl("exit 22");
    let mut asked = 0;
    let mut run = |m: &Machine, step: &str| {
        let left = fs::read_to_string(&env).unwrap_or_default();
        let mut more: Vec<(&str, &str)> = left.lines().filter_map(|l| l.split_once('=')).collect();
        if step.contains("GH_TOKEN: ") {
            asked += 1;
            more.push(("GH_TOKEN", "a token"));
        }
        m.run(&script(step), &more);
    };
    for step in steps(&job("build")) {
        if step.contains("        run: |\n") {
            run(&m, &step);
        }
        if step.contains(RELEASES) {
            break;
        }
    }
    assert!(!seen.exists(), "a command of the tree saw the token");
    // The same command does see it once a step has sourced the file.
    run(
        &m,
        "      - name: x\n        run: |\n          . host/versions.env\n",
    );
    run(&m, &step("build", RELEASES));
    assert!(fs::read_to_string(&seen).unwrap().starts_with("a token\n"));
    assert_eq!(asked, 3);
}

/// What is no plain `NAME=value` line of a versions.env: the release sources the
/// file, so a line with a command would run it, and one that sets a variable that
/// bash, git or the runner reads would reach the programs of the step.
fn no_plain_line(text: &str) -> Vec<&str> {
    let value = |c: char| c.is_ascii_alphanumeric() || "._:/@-".contains(c);
    let ends = [
        "VERSION",
        "SHA256",
        "DIGEST",
        "REPO",
        "FOLLOW",
        "MODEL",
        "REVISION",
        "COMMIT",
        "ONNX",
        "TOKENIZER",
    ];
    let plain = |line: &str| {
        line.is_empty()
            || line.starts_with('#')
            || line.split_once('=').is_some_and(|(name, to)| {
                let name_is = |c: char| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_';
                let end = name
                    .rsplit_once('_')
                    .is_some_and(|(_, e)| ends.contains(&e));
                end && name.chars().all(name_is) && !to.is_empty() && to.chars().all(value)
            })
    };
    text.split('\n').filter(|l| !plain(l)).collect()
}

/// The versions the release sources are versions and nothing else.
#[test]
fn versions_env_holds_values_and_no_command() {
    let text = fs::read_to_string(root().join("host/versions.env")).unwrap();
    assert_eq!(no_plain_line(&text), [""; 0]);
    for line in [
        "echo A_VERSION=1 >>\"$GITHUB_ENV\"",
        "A_VERSION=1 env",
        "A_VERSION=1;env",
        "A_VERSION=$(env)",
        "A_VERSION=`env`",
        "A_VERSION=1&",
        "A_VERSION=\"1",
        "A_VERSION=$HOME",
        "A_VERSION=",
        "A_VERSION=1\r",
        "A_VERSION[1]=1",
        " A_VERSION=1",
        "export A_VERSION=1",
        "PATH=/elsewhere",
        "BASH_ENV=/elsewhere",
        "env",
    ] {
        let with = format!("{text}{line}\n");
        assert_eq!(no_plain_line(&with), [line], "{line}");
    }
}

/// Of pi-rukas the finals count that are published at the time: no draft and no
/// prerelease, on whatever page.
#[test]
fn the_finals_of_pi_rukas_are_read_from_its_published_releases() {
    let left = |theirs: &[&str], versions: &str| {
        let m = Machine::new();
        let (code, said) = releases_listed(&m, &["[]"], theirs, versions);
        let left = fs::read_to_string(m.dir.join("rt/rukas-published")).unwrap_or_default();
        (code, said, left)
    };
    let one = listed(&["v1.0.2", "-v1.0.3", "~v1.0.4"]);
    let two = listed(&["v1.0.1"]);
    let (one, two) = (one.as_str(), two.as_str());
    let (code, said, tags) = left(&[one, two, "[]"], VERSIONS);
    assert_eq!((code, tags.as_str()), (0, "v1.0.2\nv1.0.1\n"), "{said}");
    let words = "cannot read the published releases of acme/rukas; nothing was published";
    for theirs in [&[][..], &[one], &[one, "<html>"], &["{}"], &["[7]", "[]"]] {
        let (code, said, _) = left(theirs, VERSIONS);
        assert_eq!(code, 1, "{theirs:?}: {said}");
        assert!(said.contains(words), "{theirs:?}: {said}");
    }
    for versions in [
        String::new(),
        VERSIONS.replace("https", "ext"),
        VERSIONS.replace("github.com/", "github.com.example.invalid/"),
        VERSIONS.replace("acme/rukas", "acme/rukas/pulls"),
    ] {
        let (code, said, _) = left(&["[]"], &versions);
        assert_eq!(code, 1, "{versions}: {said}");
        let words = "host/versions.env names no repository of pi-rukas";
        assert!(said.contains(words), "{versions}: {said}");
    }
}

/// The pack step over a stand-in for git: `at` is the commit the fetched tag
/// names, none when there is no such tag; `message` is the tag's; `tags` is what
/// the repository of pi-rukas answers, none when it does not, and `published`
/// its releases as `listed` takes them. Its exit code, what
/// it said, and what pack-release.sh was given.
fn packed(
    at: &str,
    message: &str,
    tags: Option<&str>,
    published: &[&str],
    versions: &str,
) -> (i32, String, String) {
    let m = Machine::new();
    let (code, said) = releases_listed(&m, &["[]"], &[&listed(published), "[]"], VERSIONS);
    assert_eq!(code, 0, "{said}");
    // The tag's own object is another than the commit it names, and nothing is
    // a tag that is not there: the checkout may still hold it.
    let body = format!(
        r#"#!/usr/bin/env bash
echo "$*" >>"$RUNNER_TEMP/git"
case "$*" in
  "fetch --quiet --force origin +refs/tags/$TAG:refs/tags/$TAG") [ -n "{at}" ] ;;
  "rev-parse "*"refs/tags/$TAG^{{commit}}") echo "{at}" | sed 's/^$/{RUN}/' ;;
  "rev-parse "*"refs/tags/$TAG") echo 7a97 ;;
  "rev-parse HEAD") echo "{RUN}" ;;
  for-each-ref*) cat "$RUNNER_TEMP/message" ;;
  "ls-remote --tags https://github.com/acme/rukas.git") cat "$RUNNER_TEMP/tags" 2>/dev/null || exit 128 ;;
  *) exit 1 ;;
esac
"#
    );
    write_exe(m.dir.join("bin").join(GIT_BIN), body).unwrap();
    write_exe(m.dir.join("bin/sha256sum"), "#!/bin/sh\n").unwrap();
    for d in ["tree/scripts", "tree/host", "rt/dist"] {
        fs::create_dir_all(m.dir.join(d)).unwrap();
    }
    fs::write(m.dir.join("rt/message"), message).unwrap();
    fs::write(m.dir.join("tree/host/versions.env"), versions).unwrap();
    if let Some(tags) = tags {
        fs::write(m.dir.join("rt/tags"), tags).unwrap();
    }
    let pack = "#!/bin/sh\necho \"$*\" >\"$RUNNER_TEMP/packed\"\n";
    write_exe(m.dir.join("tree/scripts/pack-release.sh"), pack).unwrap();
    let (code, said) = m.run(&script(&step("build", "pack")), &[("GITHUB_SHA", RUN)]);
    // The tag is fetched once, compared, and only then read.
    let asked = fs::read_to_string(m.dir.join("rt/git")).unwrap();
    let asked: Vec<&str> = asked
        .lines()
        .map(|l| l.split(' ').next().unwrap())
        .collect();
    let whole = [
        "fetch",
        "rev-parse",
        "for-each-ref",
        "ls-remote",
        "rev-parse",
    ];
    assert!(whole.starts_with(&asked) || asked == ["fetch"], "{asked:?}");
    let packed = fs::read_to_string(m.dir.join("rt/packed")).unwrap_or_default();
    (code, said, packed)
}

const VERSIONS: &str =
    "PI_RUKAS_REPO=https://github.com/acme/rukas.git\nPI_RUKAS_FOLLOW=release:1.0\n";
const RUKAS: &str = "aaaa000aaaa000aaaa000aaaa000aaaa000aaaa0";

/// The tag is fetched again for its message: it is packed only while it names
/// the commit of the run, as an annotated tag or a plain one.
#[test]
fn the_pack_takes_the_tag_only_while_it_names_the_commit_of_the_run() {
    let other = "decaf000decaf000decaf000decaf000decaf000";
    let message = format!("Release\n\npi-rukas {RUKAS} release v1.0.2\n");
    let tags = format!("{RUKAS}\trefs/tags/v1.0.2\n");
    for (at, want) in [(RUN, 0), (other, 1), ("", 1)] {
        let (code, said, packed) = packed(at, &message, Some(&tags), &["v1.0.2"], VERSIONS);
        assert_eq!(code, want, "{at:?}: {said}");
        assert_eq!(packed.is_empty(), want == 1, "{at:?}");
        let shown = if at.is_empty() { "unknown" } else { at };
        let why =
            format!("the commit of {TAG} is {shown}, the run is of {RUN}; nothing was published");
        assert_eq!(said.contains(&why), want == 1, "{at:?}: {said}");
    }
}

/// Who makes the tag again on the same commit writes its message. The line
/// there is taken only for a release of pi-rukas on the line that is followed.
#[test]
fn the_pack_takes_a_pi_rukas_that_its_own_repository_released_on_the_line() {
    let theirs = "eeee000eeee000eeee000eeee000eeee000eeee0";
    let object = "0b1ec70b1ec70b1ec70b1ec70b1ec70b1ec70b1e";
    let line = |commit: &str| format!("Release\n\npi-rukas {commit} release v1.0.9\n");
    let one = format!("{RUKAS}\trefs/tags/v1.0.2\n");
    let own = format!("{object}\trefs/tags/v1.0.2\n{RUKAS}\trefs/tags/v1.0.2^{{}}\n");
    let two =
        format!("Release\n\npi-rukas {theirs} release v1.0.1\npi-rukas {RUKAS} release v1.0.2\n");
    let turned =
        format!("Release\n\npi-rukas {RUKAS} release v1.0.2\npi-rukas {theirs} release v1.0.1\n");
    let at = |name: &str| format!("{one}{theirs}\trefs/tags/{name}\n");
    let none = "is made of; nothing was published";
    let unread = "cannot read the tags of https://github.com/acme/rukas.git; nothing was published";
    let follows = |line: &str| VERSIONS.replace("release:1.0", line);
    let follow = "follows no line of pi-rukas's releases";
    // The message, the tags upstream, versions.env, and the words that refuse.
    for (message, tags, versions, words) in [
        (line(RUKAS), Some(one.clone()), VERSIONS.to_string(), ""),
        (line(RUKAS), Some(own.clone()), VERSIONS.to_string(), ""),
        (line(RUKAS), Some(one.clone()), follows("release:1"), ""),
        // The last line of the message is the one the tagging command wrote.
        (two, Some(one.clone()), VERSIONS.to_string(), ""),
        (turned, Some(one.clone()), VERSIONS.to_string(), none),
        // The tag made again with a line of another's choice.
        (line(theirs), Some(one.clone()), VERSIONS.to_string(), none),
        (line(object), Some(own), VERSIONS.to_string(), none),
        (line(theirs), Some(at("v1.1.0")), VERSIONS.to_string(), none),
        (
            line(theirs),
            Some(at("v1.10.0")),
            follows("release:1.1"),
            none,
        ),
        (
            line(theirs),
            Some(at("v11.0.0")),
            follows("release:1"),
            none,
        ),
        (
            line(theirs),
            Some(at("v1.0.3-rc.1")),
            VERSIONS.to_string(),
            none,
        ),
        (
            line(theirs),
            Some(at("x/v1.0.3")),
            VERSIONS.to_string(),
            none,
        ),
        (
            line(theirs),
            Some(at("v1.0.3").replace("tags", "heads")),
            VERSIONS.to_string(),
            none,
        ),
        (line(RUKAS), Some(String::new()), VERSIONS.to_string(), none),
        (line(RUKAS), None, VERSIONS.to_string(), unread),
        (
            line(RUKAS),
            Some(one.clone()),
            follows("branch:main"),
            follow,
        ),
        (line(RUKAS), Some(one.clone()), follows("release"), follow),
        (line(RUKAS), Some(one.clone()), String::new(), follow),
        (
            line(RUKAS),
            Some(one.clone()),
            VERSIONS.replace("https", "ext"),
            follow,
        ),
    ] {
        // Each name has its release: these cases are about the tags alone.
        let all = [
            "v1.0.2",
            "v1.0.3",
            "v1.1.0",
            "v1.10.0",
            "v11.0.0",
            "v1.0.3-rc.1",
            "x/v1.0.3",
        ];
        let (code, said, packed) = packed(RUN, &message, tags.as_deref(), &all, &versions);
        assert_eq!(
            code,
            i32::from(!words.is_empty()),
            "{message}{tags:?}: {said}"
        );
        assert!(said.contains(words), "{message}{tags:?}: {said}");
        let given = packed.contains(&format!("--rukas-commit {RUKAS}\n"));
        assert_eq!(
            (given, packed.is_empty()),
            (words.is_empty(), !words.is_empty()),
            "{packed}"
        );
    }
    // The tag stands, and what is published of it decides.
    let two = format!("{one}{RUKAS}\trefs/tags/v1.0.4\n");
    let longer = format!("{RUKAS}\trefs/tags/v1.0.20\n");
    let cases: [(&str, &[&str], &str); 8] = [
        (&one, &["v1.0.2"], "v1.0.2"),
        (&two, &["v1.0.2"], "v1.0.2"),
        (&two, &["v1.0.4", "v1.0.2"], "v1.0.4"),
        (&one, &["-v1.0.2"], ""),
        (&one, &["~v1.0.2"], ""),
        (&one, &["v1.0.20", "v1.0.1", "xv1.0.2"], ""),
        (&longer, &["v1.0.2", "v1.0", "0"], ""),
        (&one, &[], ""),
    ];
    for (tags, published, release) in cases {
        let (code, said, packed) = packed(RUN, &line(RUKAS), Some(tags), published, VERSIONS);
        assert_eq!(code, i32::from(release.is_empty()), "{published:?}: {said}");
        assert_eq!(packed.is_empty(), release.is_empty(), "{published:?}");
        let words = if release.is_empty() {
            format!("names pi-rukas {RUKAS}, which no published release of")
        } else {
            format!("pi-rukas pinned at {RUKAS}, release {release} of")
        };
        assert!(said.contains(&words), "{published:?}: {said}");
    }
    // Two commits that are the same as numbers: of digits alone, or with one e.
    let ones = "1".repeat(39);
    let (whole, power) = ("0".repeat(38), "0".repeat(36));
    for (released, named) in [
        (format!("{ones}1"), format!("{ones}2")),
        (format!("{whole}10"), format!("{power}1e01")),
    ] {
        let tags = format!("{released}\trefs/tags/v1.0.2\n");
        for (commit, want) in [(&released, 0), (&named, 1)] {
            let (code, said, _) = packed(RUN, &line(commit), Some(&tags), &["v1.0.2"], VERSIONS);
            assert_eq!(code, want, "{commit}: {said}");
        }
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
/// lines of `at` one after the other, or with the run's own. The pages of
/// releases are `then` in the place of `page` once the draft is made.
const PUBLISHING: &str = r#"case "$*" in
  *"Accept: application/vnd.github.sha "*"/repos/acme/widget/commits/refs/tags/$TAG")
    n=$(grep -c /commits/refs/tags/ "$RUNNER_TEMP/asked")
    [ -e "$RUNNER_TEMP/at" ] || { echo "$GITHUB_SHA"; exit; }
    sed -n "${n}p" "$RUNNER_TEMP/at" | grep . || exit 22 ;;
  */repos/acme/widget/releases?per_page=100"&page="*)
    asked=$*
    page=$RUNNER_TEMP/page
    [ ! -e "$RUNNER_TEMP/then1" ] || ! grep -q -e '-X POST' "$RUNNER_TEMP/asked" || page=$RUNNER_TEMP/then
    cat "$page${asked##*&page=}" 2>/dev/null || [ ! -e "$RUNNER_TEMP/gone" ] || exit 22
    # The first page holds the draft once it is made.
    [ -e "$page${asked##*&page=}" ] || { [ "${asked##*&page=}" = 1 ] && grep -q -e '-X POST' "$RUNNER_TEMP/asked" && draft='{"tag_name":"'$TAG'","draft":true,"prerelease":false}'; echo "[$draft]"; } ;;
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

/// Releases as GitHub lists them: a name alone is a final, `~` before it a
/// prerelease and `-` a draft.
fn listed(names: &[&str]) -> String {
    let one = |name: &&str| {
        let tag = name.trim_start_matches(['~', '-']);
        let (pre, draft) = (name.starts_with('~'), name.starts_with('-'));
        format!(r#"{{"tag_name":"{tag}","draft":{draft},"prerelease":{pre}}}"#)
    };
    format!("[{}]", names.iter().map(one).collect::<Vec<_>>().join(","))
}

#[test]
fn a_final_is_the_latest_only_while_none_of_a_higher_version_is_published() {
    let publish = script(&step("release", PUBLISH));
    let twice = |tag: &str, pages: &[String], then: &[String], gone: bool| {
        let m = Machine::taken();
        m.curl(PUBLISHING);
        for (name, pages) in [("page", pages), ("then", then)] {
            for (n, page) in pages.iter().enumerate() {
                fs::write(m.dir.join(format!("rt/{name}{}", n + 1)), page).unwrap();
            }
        }
        if gone {
            fs::write(m.dir.join("rt/gone"), "").unwrap();
        }
        let signed = |old: &str| old.replace(TAG, tag);
        for file in [OLD, NEW] {
            for end in ["", ".minisig", ".sha256"] {
                fs::write(m.dist(&format!("{}{end}", signed(file))), "x\n").unwrap();
            }
        }
        let (code, said) = m.run(&publish, &[("GITHUB_SHA", RUN), ("TAG", tag)]);
        (code, said, m.asked())
    };
    let run = |tag: &str, pages: &[String], gone: bool| twice(tag, pages, &[], gone);
    // The tag, the pages of releases, and what stays the latest.
    let cases: [(&str, &[&[&str]], &str); 11] = [
        ("v2.3.1", &[&["v2.3.0", "v2.2.9"]], ""),
        ("v2.3.1", &[], ""),
        ("v2.3.1", &[&["v2.4.0", "v2.3.0"]], "v2.4.0"),
        ("v2.3.1", &[&["v2.3.0"], &["v2.4.0"]], "v2.4.0"),
        ("v2.3.1", &[&["~v2.4.0-rc.1", "-v2.4.0", "v2.3.0"]], ""),
        ("v2.9.1", &[&["v2.10.0", "v2.9.0"]], "v2.10.0"),
        ("v2.10.0", &[&["v2.9.9"]], ""),
        ("v2.3.9", &[&["v2.3.10"]], "v2.3.10"),
        ("v9.9.9", &[&["v10.0.0"]], "v10.0.0"),
        ("v2.4.0", &[&["v2.4.0"]], ""),
        ("v2.3.1", &[&["another-9.0"]], ""),
    ];
    for (tag, pages, stays) in cases {
        let pages: Vec<String> = pages.iter().map(|p| listed(p)).collect();
        let (code, said, asked) = run(tag, &pages, false);
        assert_eq!(code, 0, "{tag} {pages:?}: {said}");
        let latest = stays.is_empty();
        let sent = format!("{{\"draft\": false, \"make_latest\": \"{latest}\"}}");
        assert!(asked.contains(&sent), "{tag} {pages:?}: {asked}");
        let word = format!("latest stays {stays}, newer than {tag}");
        assert_eq!(said.contains(&word), !latest, "{tag}: {said}");
    }
    let one = listed(&["v2.3.0"]);
    for bad in [
        "",
        "<html>",
        "{}",
        "[7]",
        "[{}]",
        r#"[{"tag_name":"v2.4.0"}]"#,
        r#"[{"tag_name":null,"draft":false,"prerelease":false}]"#,
    ] {
        for pages in [vec![bad.to_string()], vec![one.clone(), bad.to_string()]] {
            let (code, said, asked) = run("v2.3.1", &pages, false);
            assert_eq!(code, 1, "{pages:?}: {said}");
            assert!(said.contains("cannot read the published releases; nothing was published"));
            assert!(!asked.contains("-X POST"), "{pages:?}: {asked}");
        }
    }
    let (code, said, asked) = run("v2.3.1", &[one], true);
    assert_eq!(code, 1, "{said}");
    assert!(!asked.contains("-X POST"), "{asked}");
    // Asked again once the files are up: a final that came meanwhile stays the
    // latest, on whatever page, and one that cannot be asked for keeps the draft.
    let before = [listed(&["v2.3.0"])];
    for then in [
        vec![listed(&["v2.4.0", "v2.3.0"])],
        vec![listed(&["v2.3.0"]), listed(&["v2.4.0"])],
    ] {
        let (code, said, asked) = twice("v2.3.1", &before, &then, false);
        assert_eq!(code, 0, "{said}");
        assert!(said.contains("latest stays v2.4.0, newer than v2.3.1"));
        assert!(asked.contains("\"make_latest\": \"false\"}"), "{asked}");
    }
    // Its own draft is on the list by then: one with nothing on it is no answer.
    for then in ["<html>", "[]"] {
        let (code, said, asked) = twice("v2.3.1", &before, &[then.to_string()], false);
        assert_eq!(code, 1, "{then}: {said}");
        let words = "cannot read the published releases; the draft of v2.3.1 stays unpublished";
        assert!(said.contains(words), "{then}: {said}");
        assert!(!asked.contains("-X PATCH"), "{then}: {asked}");
    }
    // A prerelease is never the latest, whatever is published.
    for tag in ["v2.3.1-rc.1", "v2.3.1-beta.1", "v2.3.1-alpha.1"] {
        let (code, said, asked) = run(tag, &["<html>".to_string()], false);
        assert_eq!(code, 0, "{tag}: {said}");
        assert!(asked.contains("\"make_latest\": \"false\"}"), "{asked}");
        assert!(asked.contains("\"prerelease\": true"), "{asked}");
    }
}

/// A checkout whose main and v2.3 (and v2.9) part after `start`: `kept` is on
/// the branch before main's `final` is merged into it, and `patch` after.
struct Lines {
    m: Machine,
    at: BTreeMap<&'static str, String>,
}

impl Lines {
    /// `main` is where main ends; each tag stands on the commit named.
    fn new(main: &str, tags: &[(&str, &str)], pages: &[String]) -> Lines {
        let mut l = Lines {
            m: Machine::new(),
            at: BTreeMap::new(),
        };
        l.git(&["init", "--quiet"]);
        let tree = l.git(&["write-tree"]);
        for (name, from) in [
            ("start", &[][..]),
            ("final", &["start"]),
            ("next", &["final"]),
            ("kept", &["start"]),
            ("patch", &["kept", "final"]),
            ("second", &["patch"]),
        ] {
            let from: Vec<String> = from.iter().map(|p| l.at[p].clone()).collect();
            let mut args = vec!["commit-tree", "-m", name];
            for p in &from {
                args.extend(["-p", p]);
            }
            args.push(&tree);
            let made = l.git(&args);
            l.at.insert(name, made);
        }
        for (name, at) in [("main", main), ("v2.3", "second"), ("v2.9", "second")] {
            l.git(&[
                "update-ref",
                &format!("refs/remotes/origin/{name}"),
                &l.at[at],
            ]);
        }
        for (tag, at) in tags {
            l.git(&["tag", tag, &l.at[at]]);
        }
        for (n, page) in pages.iter().enumerate() {
            fs::write(l.m.dir.join(format!("rt/page{}", n + 1)), page).unwrap();
        }
        l.m.curl(
            "case \"$*\" in\n  */collaborators/*) echo '{\"permission\":\"'\"$ROLE\"'\"}' ;;\n  \
             */repos/acme/widget/releases?per_page=100\"&page=\"*)\n    asked=$*\n    \
             cat \"$RUNNER_TEMP/page${asked##*&page=}\" 2>/dev/null || echo '[]' ;;\n  *) exit 22 ;;\nesac",
        );
        l
    }

    fn git(&self, args: &[&str]) -> String {
        self.m.git(args)
    }

    /// The look at the tag's place, with the checkout at the commit named.
    fn look(&self, tag: &str, at: &str, role: &str) -> (i32, String) {
        self.look_in("release", tag, at, role)
    }

    fn look_in(&self, job: &str, tag: &str, at: &str, role: &str) -> (i32, String) {
        self.git(&["checkout", "--quiet", "--detach", &self.at[at]]);
        let env = [("TAG", tag), ("ACTOR", "alice"), ("ROLE", role)];
        let ends = self.m.run(&script(&step(job, GUARD)), &env);
        self.m.asked();
        ends
    }
}

/// A commit that was given other parents in the checkout, as a replaced
/// object, as a graft or in the commit graph, is looked at with the ones it was
/// made with.
#[test]
fn the_look_goes_by_the_parents_a_commit_was_made_with() {
    let tags = [("v2.3.0", "final"), ("v2.4.0", "next")];
    let refused = "is not on main, nor an alpha, a beta or a patch on";
    let held = "does not hold the last published final of v2.3";
    // The tags, the commit that gets another parent and that one, the tag that
    // is looked at and its commit, and the words that refuse it.
    type Case<'a> = (
        &'a [(&'a str, &'a str)],
        &'a str,
        &'a str,
        &'a str,
        &'a str,
        &'a str,
    );
    let older = "is of an older minor than v2.4.0, which its commit holds";
    let cases: [Case; 4] = [
        // The commit seems not to hold the later minor's final.
        (
            &[("v2.4.0", "final")],
            "next",
            "start",
            "v2.3.1",
            "next",
            older,
        ),
        // Main seems to hold the tagged commit.
        (&tags[..1], "next", "patch", "v2.3.0", "patch", refused),
        // The branch seems to hold a commit that is on neither.
        (&tags, "second", "aside", "v2.3.1", "aside", refused),
        // The patch seems to hold the final.
        (&tags, "kept", "final", "v2.3.1", "kept", held),
    ];
    for (tags, child, parent, tag, at, words) in cases {
        for by in graph::WAYS {
            let mut l = Lines::new("next", tags, &[listed(&["v2.3.0"])]);
            let aside = [
                "commit-tree",
                "-p",
                &l.at["kept"],
                "-m",
                "aside",
                "HEAD^{tree}",
            ];
            l.git(&["checkout", "--quiet", "--detach", &l.at["kept"]]);
            let made = l.git(&aside);
            l.git(&["update-ref", "refs/remotes/origin/aside", &made]);
            l.at.insert("aside", made);
            // Git reads the commit it is asked for from its own object, and only
            // the ones below it from the graph: one more commit stands on top.
            let base = l.at[child].clone();
            let top = l.git(&["commit-tree", "-p", &base, "-m", "top", "HEAD^{tree}"]);
            for name in ["main", "v2.3"] {
                let name = format!("refs/remotes/origin/{name}");
                let tip = l.git(&["rev-parse", &name]) == base;
                if tip || (at == child && name.ends_with("v2.3")) {
                    l.git(&["update-ref", &name, &top]);
                }
            }
            l.at.insert("top", top);
            let at = if at == child { "top" } else { at };
            let (code, said) = l.look(tag, at, "admin");
            assert_eq!(code, 1, "{tag} {at}: {said}");
            let (child, parent) = (&base, &l.at[parent]);
            graph::other_parent(&l.m.dir.join("tree"), by, child, parent);
            // A git that is told nothing takes the parent for its own.
            l.git(&["merge-base", "--is-ancestor", parent, &l.at["top"]]);
            let (code, said) = l.look(tag, at, "admin");
            assert_eq!(code, 1, "{tag} {at} {by}: {said}");
            assert!(said.contains(words), "{tag} {at} {by}: {said}");
        }
    }
}

#[test]
fn a_patch_stands_on_its_branch_whatever_main_holds() {
    let refused = "is not on main, nor an alpha, a beta or a patch on";
    let held = "does not hold the last published final of";
    let older = "is of an older minor than v2.4.0-rc.1, which its commit holds";
    let three = ("v2.3.0", "final");
    let one = [listed(&["v2.3.0"])];
    // Where main ends, the tags, the tag that is looked at and its commit, and
    // the words that refuse it.
    type Case<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str, &'a str, &'a str);
    let cases: [Case; 48] = [
        // Main is on 2.3 still: nothing of a later minor is there, or on a
        // branch alone.
        ("next", &[three], "v2.3.1", "patch", ""),
        ("next", &[three], "v2.3.1-rc.1", "patch", ""),
        (
            "next",
            &[three, ("v2.4.0-alpha.1", "second")],
            "v2.3.1",
            "patch",
            "",
        ),
        (
            "next",
            &[three, ("v2.4.0-alpha.1", "next")],
            "v2.3.1",
            "patch",
            "",
        ),
        (
            "next",
            &[three, ("v2.4.0-beta.1", "next")],
            "v2.3.1",
            "patch",
            "",
        ),
        (
            "next",
            &[three, ("v2.4.0-rc.1", "second")],
            "v2.3.1",
            "patch",
            "",
        ),
        ("next", &[three, ("v2.2.9", "next")], "v2.3.1", "patch", ""),
        ("next", &[three, ("v1.9.0", "next")], "v2.3.1", "patch", ""),
        // Main is on a later one, as it is from its first tag there.
        (
            "next",
            &[three, ("v2.4.0-alpha.0.1", "next")],
            "v2.3.1",
            "patch",
            "",
        ),
        (
            "next",
            &[three, ("v2.4.0-rc.1", "next")],
            "v2.3.1",
            "patch",
            "",
        ),
        (
            "next",
            &[three, ("v2.4.0-rc.1", "next")],
            "v2.3.1-rc.1",
            "patch",
            "",
        ),
        ("next", &[three, ("v2.4.0", "next")], "v2.3.1", "patch", ""),
        ("next", &[three, ("v3.0.0", "next")], "v2.3.1", "patch", ""),
        ("next", &[three, ("v2.10.0", "next")], "v2.3.1", "patch", ""),
        // Its .0 stands on main always, and so does a minor of another branch.
        ("next", &[three], "v2.3.0", "patch", refused),
        (
            "next",
            &[three, ("v2.4.0", "next")],
            "v2.3.0",
            "patch",
            refused,
        ),
        (
            "next",
            &[three, ("v2.4.0", "next")],
            "v2.3.0-rc.2",
            "patch",
            refused,
        ),
        (
            "next",
            &[three, ("v2.4.0", "next")],
            "v2.4.1",
            "patch",
            refused,
        ),
        (
            "next",
            &[three, ("v2.4.0", "next")],
            "v2.3.1x",
            "patch",
            refused,
        ),
        (
            "next",
            &[three, ("v2.4.0", "next")],
            "v2.3.01",
            "patch",
            refused,
        ),
        // On main below the final, with the higher number.
        ("next", &[three], "v2.3.1", "start", held),
        // On the branch before the final was merged into it.
        ("next", &[three, ("v2.4.0", "next")], "v2.3.1", "kept", held),
        // On main any other tag holds the final before it, by its number.
        (
            "next",
            &[three, ("v2.3.9", "patch"), ("v2.3.10", "next")],
            "v2.3.11",
            "next",
            "",
        ),
        (
            "next",
            &[three, ("v2.3.9", "next"), ("v2.3.10", "patch")],
            "v2.4.0",
            "next",
            "does not hold v2.3.10, the final before it",
        ),
        // A minor whose final is not out keeps the later one off main.
        (
            "next",
            &[three, ("v2.9.0-rc.1", "start")],
            "v2.10.0-alpha.1",
            "next",
            "is of a later minor than v2.9.0-rc.1, whose final is not out; tag an alpha or a beta of v2.10 on v2.10 until then",
        ),
        (
            "next",
            &[three, ("v2.3.1-beta.1", "start")],
            "v2.4.0-alpha.1",
            "next",
            "",
        ),
        // On main as ever, and an alpha on its branch.
        ("next", &[three], "v2.3.1", "next", ""),
        ("next", &[three], "v2.4.0", "next", ""),
        (
            "next",
            &[three],
            "v2.3.1-alpha.1",
            "kept",
            "does not hold the last published final of v2.3 (v2.3.0)",
        ),
        // A commit that holds a later minor's tag is no place for one of an
        // older minor: not on main, not on its branch, at no stage.
        ("next", &[("v2.4.0-rc.1", "final")], "v2.3.4", "next", older),
        (
            "next",
            &[("v2.4.0-rc.1", "final")],
            "v2.3.4",
            "patch",
            older,
        ),
        ("next", &[("v2.4.0-rc.1", "next")], "v2.3.4", "next", older),
        (
            "next",
            &[("v2.4.0-rc.1", "final")],
            "v2.3.4-rc.1",
            "next",
            older,
        ),
        (
            "next",
            &[("v2.4.0-rc.1", "final")],
            "v2.3.4-beta.1",
            "patch",
            older,
        ),
        ("next", &[("v2.4.0-rc.1", "final")], "v2.3.0", "next", older),
        (
            "next",
            &[("v2.2.0", "start"), ("v2.2.4", "final")],
            "v2.1.10",
            "next",
            "is of an older minor than v2.2.0, which its commit holds",
        ),
        (
            "next",
            &[("v10.0.0", "final")],
            "v9.9.9",
            "next",
            "is of an older minor than v10.0.0, which its commit holds",
        ),
        (
            "next",
            &[("v2.4.0-beta.1", "final")],
            "v2.3.4",
            "next",
            "is of an older minor than v2.4.0-beta.1, which its commit holds; tag a patch of v2.3 on a commit of v2.3 that holds no work of a later minor",
        ),
        (
            "next",
            &[("v2.4.0-alpha.1", "final")],
            "v2.3.4",
            "patch",
            "is of an older minor than v2.4.0-alpha.1, which its commit holds",
        ),
        (
            "next",
            &[("v2.4.0-alpha.0.1", "final")],
            "v2.3.0",
            "next",
            "is of an older minor than v2.4.0-alpha.0.1, which its commit holds",
        ),
        // Main may hold more than the commit does.
        ("next", &[("v2.4.0-rc.1", "next")], "v2.3.4", "final", ""),
        // Its own minor and older ones, compared as numbers.
        (
            "next",
            &[("v2.3.0-rc.1", "final")],
            "v2.3.0-rc.2",
            "next",
            "",
        ),
        ("next", &[("v2.1.9", "final")], "v2.1.10", "next", ""),
        ("next", &[("v9.9.9", "final")], "v10.0.0", "next", ""),
        ("next", &[("v2.2.2", "final")], "v2.2.3", "next", ""),
        ("next", &[("v2.2.2", "final")], "v2.2.3-rc.1", "next", ""),
        ("next", &[three], "v2.3.0-beta.1", "kept", ""),
        // Another form of the number.
        ("next", &[("v2.2.2", "final")], "v2.2.03", "next", refused),
    ];
    for (main, tags, tag, at, words) in cases {
        let l = Lines::new(main, tags, &one);
        let (code, said) = l.look(tag, at, "admin");
        assert_eq!(
            code,
            i32::from(!words.is_empty()),
            "{tags:?} {tag} {at}: {said}"
        );
        assert!(said.contains(words), "{tags:?} {tag} {at}: {said}");
        let (code, said) = l.look(tag, at, "write");
        assert_eq!(code, 1, "{tags:?} {tag} {at}: {said}");
    }
    // Tags that cannot be read are no answer.
    let unread =
        "cannot read the tags and the names that the commit of v2.3.1 holds; nothing was published";
    for (asked, at) in [
        ("tag --merged HEAD", "final"),
        ("tag --merged HEAD", "patch"),
        ("tag --list", "patch"),
        ("ls-tree --name-only HEAD api/", "patch"),
    ] {
        let l = Lines::new("next", &[three, ("v2.4.0", "second")], &one);
        l.git(&["tag", "v2.5.0", &l.at["next"]]);
        assert_eq!(l.look("v2.3.1", at, "admin").0, 0);
        let stub = format!(
            "#!/bin/sh\ncase \"$*\" in *'{asked}') exit 128 ;; esac\n\
             PATH=${{PATH#*:}}
export PATH
exec {GIT_BIN} \"$@\"\n"
        );
        write_exe(l.m.dir.join("bin").join(GIT_BIN), stub).unwrap();
        let (code, said) = l.look("v2.3.1", at, "admin");
        assert_eq!(code, 1, "{asked} {at}: {said}");
        assert!(said.contains(unread), "{asked} {at}: {said}");
    }
    // Compared as numbers, not as words.
    let ten = [("v2.9.0", "final"), ("v2.10.0-rc.1", "next")];
    let l = Lines::new("next", &ten, &[listed(&["v2.9.0"])]);
    let (code, said) = l.look("v2.9.1", "patch", "admin");
    assert_eq!(code, 0, "{said}");
}

/// The frozen names of a later minor are its work, though no tag tells of it:
/// on main and on the branch, its commit takes no tag of an older one.
#[test]
fn a_commit_with_the_frozen_names_of_a_later_minor_takes_no_tag_of_an_older_one() {
    let mut l = Lines::new("next", &[("v2.3.0", "final")], &[listed(&["v2.3.0"])]);
    let blob = l.git(&["hash-object", "-w", "host/release/minisign.pub"]);
    let over = "is of an older minor than api/surface-2.10.txt, which its commit holds";
    for (file, tag, words) in [
        ("surface-2.9.txt", "v2.9.1", ""),
        ("surface-2.10.json", "v2.9.1", ""),
        ("surface-2.10.txt", "v2.10.0-beta.1", ""),
        ("surface-2.10.txt", "v2.9.1", over),
        ("surface-2.10.txt", "v2.3.1", over),
    ] {
        let names = format!("100644,{blob},api/{file}");
        l.git(&["checkout", "--quiet", "--detach", &l.at["start"]]);
        l.git(&["update-index", "--add", "--cacheinfo", &names]);
        let tree = l.git(&["write-tree"]);
        l.git(&["read-tree", "--empty"]);
        let made = l.git(&["commit-tree", "-p", &l.at["patch"], "-m", file, &tree]);
        l.at.insert("names", made);
        for (here, gone) in [("main", "v2.3"), ("v2.3", "main")] {
            let to = |b: &str, at: &str| {
                l.git(&["update-ref", &format!("refs/remotes/origin/{b}"), &l.at[at]]);
            };
            to(here, "names");
            to(gone, "start");
            if here == "v2.3" && !tag.starts_with("v2.3.") {
                continue;
            }
            let (code, said) = l.look(tag, "names", "admin");
            let taken = i32::from(!words.is_empty());
            assert_eq!(code, taken, "{file} {tag} {here}: {said}");
            assert!(said.contains(words), "{file} {tag} {here}: {said}");
        }
    }
}

/// Main, the minor's branch and the tag of the last published final are there
/// by their full names, or both looks refuse the tag.
#[test]
fn main_the_branch_and_the_last_final_are_there_by_their_full_names() {
    let tags = [("v2.3.0", "final")];
    let none = "is not on main, nor an alpha, a beta or a patch on";
    let held = "does not hold the last published final of v2.3 (v2.3.4)";
    let one = &["v2.3.0"][..];
    let main = "the checkout has no branch main of origin by its full name; nothing";
    for job in ["build", "release"] {
        for (tag, published, name, at, words) in [
            ("v2.3.1", one, "refs/remotes/origin/main", "patch", main),
            ("v2.3.1", one, "refs/remotes/origin/v2.3", "second", none),
            (
                "v2.9.0-alpha.1",
                one,
                "refs/remotes/origin/v2.9",
                "second",
                none,
            ),
            (
                "v2.3.5",
                &["v2.3.4", "v2.3.0"][..],
                "refs/tags/v2.3.4",
                "final",
                held,
            ),
        ] {
            let l = Lines::new("next", &tags, &[listed(published)]);
            if l.git(&["for-each-ref", name]).is_empty() {
                l.git(&["update-ref", name, &l.at["final"]]);
            }
            l.git(&["tag", name, &l.at[at]]);
            let (code, said) = l.look_in(job, tag, "patch", "admin");
            assert_eq!(code, 0, "{job} {tag}: {said}");
            l.git(&["update-ref", "-d", name]);
            l.git(&["rev-parse", "--verify", name]);
            let (code, said) = l.look_in(job, tag, "patch", "admin");
            assert_eq!(code, 1, "{job} {tag}: {said}");
            assert!(said.contains(words), "{job} {tag}: {said}");
        }
    }
}

/// Every road of the table, over a history and tags of its own.
#[test]
fn the_look_takes_the_roads_of_two_minors() {
    for road in roads::roads() {
        let mut l = Lines::new("start", &[], &[listed(&road.published)]);
        let tree = l.git(&["write-tree"]);
        l.at = roads::history(|a: &[&str]| l.git(a), &tree, None);
        for (branch, end) in [road.on, ("main", road.main)] {
            let name = format!("refs/remotes/origin/{branch}");
            l.git(&["update-ref", &name, &l.at[end]]);
        }
        for (tag, commit) in &road.tags {
            l.git(&["tag", tag, &l.at[commit]]);
        }
        l.git(&["tag", road.tag, &l.at[road.on.1]]);
        let (code, said) = l.look(road.tag, road.on.1, "admin");
        assert_eq!(code == 0, road.taken, "{road:?}: {said}");
    }
}

#[test]
fn a_patch_holds_the_last_published_final_of_its_minor() {
    let tags = [
        ("v2.3.0", "final"),
        ("v2.3.1", "patch"),
        ("v2.4.0", "next"),
        ("v2.3.9", "next"),
        ("v2.3.10", "patch"),
    ];
    let held = "does not hold the last published final of v2.3";
    let unread = "cannot read the published releases; nothing was published";
    let page = |names: &[&str]| vec![listed(names)];
    for (pages, tag, at, words) in [
        (
            page(&["v2.4.0", "v2.3.1", "v2.3.0"]),
            "v2.3.2",
            "second",
            "",
        ),
        (page(&["v2.3.0"]), "v2.3.1", "patch", ""),
        // Published already, and its run is started again.
        (page(&["v2.3.1", "v2.3.0"]), "v2.3.1", "patch", ""),
        // A draft, a prerelease and another minor's are no final of it.
        (page(&["-v2.3.9", "v2.3.0"]), "v2.3.2", "second", ""),
        (page(&["~v2.3.9", "v2.3.0"]), "v2.3.2", "second", ""),
        (
            page(&["v2.4.0", "v2.30.0", "v2.3.0"]),
            "v2.3.2",
            "second",
            "",
        ),
        // The last by its number, on whatever page.
        (page(&["v2.3.9", "v2.3.10"]), "v2.3.11", "second", ""),
        (page(&["v2.3.9", "v2.3.1"]), "v2.3.10", "second", held),
        (
            vec![listed(&["v2.3.0"]), listed(&["v2.3.9"])],
            "v2.3.10",
            "second",
            held,
        ),
        (page(&["v2.4.0"]), "v2.3.1", "patch", "(there is none)"),
        (vec![], "v2.3.1", "patch", "(there is none)"),
        // Published, and its tag is gone.
        (page(&["v2.3.4", "v2.3.0"]), "v2.3.5", "second", held),
        (vec!["<html>".into()], "v2.3.1", "patch", unread),
        (vec!["{}".into()], "v2.3.1", "patch", unread),
        (vec![String::new()], "v2.3.1", "patch", unread),
        (vec!["[{}]".into()], "v2.3.1", "patch", unread),
        (
            vec![listed(&["v2.3.0"]), "<html>".into()],
            "v2.3.1",
            "patch",
            unread,
        ),
    ] {
        let l = Lines::new("next", &tags, &pages);
        let (code, said) = l.look(tag, at, "admin");
        assert_eq!(
            code,
            i32::from(!words.is_empty()),
            "{pages:?} {tag}: {said}"
        );
        assert!(said.contains(words), "{pages:?} {tag}: {said}");
        // The way through is the tag, and not main.
        let way = said.contains("merge the tag v2.3.") && said.contains(" into v2.3, not main");
        assert_eq!(way, words == held, "{pages:?} {tag}: {said}");
        // The finals of the minor that stand there unpublished are named.
        for (name, _) in tags {
            let named = said.contains(&format!("{name} is not published"));
            let out = pages.iter().any(|p| p.contains(&format!("\"{name}\"")));
            let refused = said.contains("does not hold the last published final");
            let own = name.starts_with("v2.3.") && name != tag;
            assert_eq!(
                named,
                refused && own && !out,
                "{pages:?} {tag} {name}: {said}"
            );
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
    // The releases and the tag are looked at right before the request that makes
    // the draft, and again after the last upload, right before the one that
    // publishes: the list last, for a final that comes after it is not seen.
    let kinds = [
        ("/releases?per_page=", "list"),
        ("/commits/refs/tags/", "look"),
        ("-X POST", "draft"),
        ("/assets?name=", "upload"),
        ("-X PATCH", "publish"),
    ];
    let order: Vec<&str> = asked
        .lines()
        .filter_map(|l| kinds.iter().find(|(word, _)| l.contains(word)))
        .map(|(_, kind)| *kind)
        .collect();
    let mut want = vec!["list", "look", "draft"];
    want.extend(["upload"; 6]);
    // The second list has the draft on its first page, so there is another.
    want.extend(["look", "list", "list", "publish"]);
    assert_eq!(order, want);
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
        for file in ["rt/asked", "rt/given"] {
            fs::remove_file(m.dir.join(file)).unwrap();
        }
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

/// Nothing is signed before the packages were started, in a job that can give
/// nothing away: no secret, no environment, no right, and nothing handed on.
#[test]
fn the_job_that_starts_the_packages_has_no_right_and_hands_nothing_on() {
    let job = job("try");
    assert_eq!(frame(&job), TRY, "{READ_AGAIN}");
    assert!(job.contains("\n    permissions: {}\n"), "{job}");
    for word in [
        "secrets",
        "environment:",
        "github.token",
        ": write",
        "write-all",
        "id-token",
        "outputs:\n",
        "GITHUB_OUTPUT",
        "upload-artifact",
        "cache",
    ] {
        assert!(!job.contains(word), "it names {word}");
    }
    // It takes what the release job takes, by the same two steps.
    let theirs = steps(&self::job("release"));
    let at = theirs.iter().position(|s| *s == step("release", TAKE));
    let at = at.unwrap();
    assert_eq!(steps(&job)[..2], theirs[at - 1..=at]);
    assert_eq!(steps(&job).len(), 3);
    // The release job waits for its pass and reads nothing of it.
    let release = self::job("release");
    let waits = "    needs: [build, try]\n    if: needs.build.result == 'success' && needs.try.result == 'success'\n";
    assert!(release.contains(waits), "{release}");
    assert_eq!(release.matches("needs.try").count(), 1);
    for list in ["outputs.programs", "outputs.scripts"] {
        assert!(!release.contains(list), "{list}");
    }
}

/// The programs a release builds, by the list that builds them, and the two
/// tools of the sandbox.
fn built() -> Vec<String> {
    let text = fs::read_to_string(root().join("scripts/build-programs.sh")).unwrap();
    let mut names: Vec<String> = ["host_programs=(", "musl_programs=("]
        .iter()
        .map(|list| text.lines().find_map(|l| l.strip_prefix(list)).unwrap())
        .collect::<String>()
        .replace(')', " ")
        .split_whitespace()
        .map(String::from)
        .collect();
    names.extend(["vipune", "oo"].map(String::from));
    names.sort();
    names
}

/// A stand-in for a program of the package: it answers its one question as the
/// program does, or `instead`, and only with nothing of the job in its
/// environment.
fn stand_in(name: &str, instead: Option<&str>) -> String {
    let (asked, says, code) = match name {
        "console" => (
            "front * --version",
            "tehas $(cat \"$TEHAS_HOME/current/VERSION\") ($(head -c 7 \"$TEHAS_HOME/current/COMMIT\")), tehas setup has not run yet",
            0,
        ),
        "tehas-forge" => ("--version", "tehas-forge release not known", 0),
        "oo" => ("--version", "oo 0.10.1", 0),
        "tehas-plugin-gate" => ("", "off", 0),
        "tehas-front" => (
            "--help",
            "tehas: the tehas command, on a machine with no factory.",
            0,
        ),
        "analytics" | "attach" | "store" => ("--help", "usage: NAME <words>", 64),
        "tehas-mcp" | "tehas-read" => ("--help", "usage: NAME <words>", 78),
        _ => ("--help", "Usage:\n  NAME <words>", 0),
    };
    let asked = asked.replace(' ', "\\ ");
    let asked = if asked.is_empty() { "''" } else { &asked };
    let says = instead.unwrap_or(says).replace("NAME", name);
    format!(
        "#!/bin/sh\n[ \"$PATH $TAG$TEHAS_CONSOLE\" = '/usr/bin:/bin ' ] || {{ echo \"started in $PATH\"; exit 9; }}\n\
         case \"$*\" in {asked}) echo \"{says}\"; exit {code} ;; esac\necho \"asked $*\"; exit 9\n"
    )
}

/// What the job says of two packages made of stand-ins and changed by `change`,
/// which is given the folder of each. The build's own step names the programs,
/// and `more` is what it names besides.
fn tried(more: &str, change: impl Fn(&Path)) -> (i32, String) {
    tried_by(&script(&step("try", TRIED)), more, change)
}

fn tried_by(runs: &str, more: &str, change: impl Fn(&Path)) -> (i32, String) {
    let m = Machine::new();
    // The tree has two scripts that can be started and one file that cannot.
    fs::create_dir_all(m.dir.join("tree/bin")).unwrap();
    fs::copy(root().join("bin/tehas"), m.dir.join("tree/bin/tehas")).unwrap();
    fs::write(m.dir.join("tree/host/text"), "#!/bin/sh\n").unwrap();
    write_exe(m.dir.join("tree/host/a.sh"), "#!/bin/sh\n").unwrap();
    m.git(&["init", "--quiet"]);
    m.git(&["add", "bin/tehas", "host/a.sh", "host/text"]);
    m.git(&["commit", "--quiet", "-m", "x"]);
    for name in built() {
        let tool = ["vipune", "oo"].contains(&name.as_str());
        let folder = m.dir.join(if tool { "rt/tools" } else { "rt/programs" });
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(name), "").unwrap();
    }
    let output = m.dir.join("output").display().to_string();
    let (code, said) = m.run(
        &script(&step("build", PROGRAMS)),
        &[("GITHUB_OUTPUT", &output)],
    );
    assert_eq!(code, 0, "{said}");
    let named = fs::read_to_string(&output).unwrap();
    let programs = built().join(" ");
    let sum = |path: &str| sha256_hex(&fs::read(m.dir.join("tree").join(path)).unwrap());
    let scripts = ["bin/tehas", "host/a.sh"].map(|path| format!("{}:{path}", sum(path)));
    let scripts = scripts.join(" ");
    assert_eq!(named, format!("programs={programs}\nscripts={scripts}\n"));
    let named = programs + more;
    fs::create_dir(m.dir.join("rt/dist")).unwrap();
    for (word, file) in [("tehas", OLD), ("tehas-factory", NEW)] {
        let packed = m.dir.join("packed").join(word);
        let top = packed.join(format!("{word}-{TAG}"));
        for d in ["bin", "host", "libexec/front", "libexec/tools"] {
            fs::create_dir_all(top.join(d)).unwrap();
        }
        fs::copy(root().join("bin/tehas"), top.join("bin/tehas")).unwrap();
        write_exe(top.join("host/a.sh"), "#!/bin/sh\n").unwrap();
        fs::write(top.join("VERSION"), format!("{TAG}\n")).unwrap();
        fs::write(top.join("COMMIT"), format!("{RUN}\n")).unwrap();
        fs::write(top.join("host/versions.env"), "OO_VERSION=0.10.1\n").unwrap();
        for name in built() {
            let at = match name.as_str() {
                "tehas-front" => "libexec/front",
                "vipune" | "oo" => "libexec/tools",
                _ => "libexec",
            };
            write_exe(top.join(at).join(&name), stand_in(&name, None)).unwrap();
        }
        change(&top);
        let tar = Command::new("tar")
            .arg("-czf")
            .arg(m.dir.join("rt/dist").join(file))
            .arg("-C")
            .arg(&packed)
            .args(
                fs::read_dir(&packed)
                    .unwrap()
                    .map(|e| e.unwrap().file_name()),
            )
            .status();
        assert!(tar.unwrap().success());
    }
    m.run(
        runs,
        &[
            ("PROGRAMS", &named),
            ("SCRIPTS", &scripts),
            ("GITHUB_SHA", RUN),
            ("TEHAS_CONSOLE", "/elsewhere/console"),
        ],
    )
}

/// Every program of both packages starts and says what is right for it, or the
/// release is not signed. A program that scripts/build-programs.sh builds and
/// the step has no question for is red here, before a tag is.
#[test]
fn a_release_is_signed_only_after_every_program_of_its_packages_started() {
    let (code, said) = tried("", |_| ());
    assert_eq!(code, 0, "{said}");
    for package in [OLD, NEW] {
        for name in built() {
            assert!(said.contains(&format!("{package}: {name} starts\n")));
        }
    }
    let red = |words: &str, more: &str, change: &dyn Fn(&Path)| {
        let (code, said) = tried(more, change);
        assert_eq!(code, 1, "{words}: {said}");
        assert!(said.contains(words), "{words}: {said}");
        assert!(said.contains("; nothing was published"), "{said}");
    };
    let place = |top: &Path, name: &str| {
        let at = ["libexec", "libexec/front", "libexec/tools"].map(|d| top.join(d).join(name));
        at.into_iter().find(|at| at.exists()).unwrap()
    };
    // One of the two packages is enough, whichever it is.
    let old = |top: &Path| top.ends_with(format!("tehas-{TAG}"));
    for (n, name) in built().iter().enumerate() {
        let one = |top: &Path| old(top) == (n % 2 == 0);
        // It ends as it does and says another thing.
        red(&format!("{name} ended with "), "", &|t| {
            if one(t) {
                write_exe(place(t, name), stand_in(name, Some("another"))).unwrap();
            }
        });
        if !["console", "store", "tehas-front"].contains(&name.as_str()) {
            continue;
        }
        red(&format!("it holds 0 programs {name}, not one"), "", &|t| {
            if one(t) {
                fs::remove_file(place(t, name)).unwrap();
            }
        });
        // The loader does not find a library.
        red(&format!("{name} ended with 127 and said"), "", &|t| {
            if one(t) {
                write_exe(place(t, name), without_a_library()).unwrap();
            }
        });
    }
    // Another release or commit in the package, and another oo.
    let written = |file: &'static str, text: &'static str| {
        move |top: &Path| fs::write(top.join(file), text).unwrap()
    };
    let console = format!("; right is 0 and: tehas {TAG} (c0ffee0)");
    red(&console, "", &written("VERSION", "v9.8.6\n"));
    red(&console, "", &written("VERSION", "v9.8.7-rc.1\n"));
    red(&console, "", &written("COMMIT", "decaf00\n"));
    red(
        "right is 0 and: oo 0.10.2",
        "",
        &written("host/versions.env", "OO_VERSION=0.10.2\n"),
    );
    red("right is 0 and: tehas-forge release not known", "", &|t| {
        let text = "#!/bin/sh\necho tehas-forge release not known, v9.8.6\n";
        write_exe(t.join("libexec/tehas-forge"), text).unwrap();
    });
    red("tehas-forge ended with 3 and said", "", &|t| {
        let text = "#!/bin/sh\necho tehas-forge release not known\nexit 3\n";
        write_exe(t.join("libexec/tehas-forge"), text).unwrap();
    });
    red("it holds 0 programs store, not one", "", &|t| {
        fs::remove_file(t.join("libexec/store")).unwrap();
        fs::write(t.join("libexec/store"), "no program\n").unwrap();
    });
    // A program that nobody named, or that has no question yet.
    red(
        "it holds libexec/more, which the build did not name",
        "",
        &|t| fs::write(t.join("libexec/more"), "\x7fELF").unwrap(),
    );
    // Nor a script that the tagged commit does not hold as one, whatever its name.
    for path in ["host/more", "host/text", "bin/store", "libexec/tehas"] {
        let words = format!("it holds {path}, which the build did not name");
        red(&words, "", &|t| {
            write_exe(t.join(path), "#!/bin/sh\n").unwrap();
        });
    }
    let (code, said) = tried("", |t| {
        fs::write(t.join("host/more"), "#!/bin/sh\n").unwrap()
    });
    assert_eq!(code, 0, "{said}");
    red(
        "no question is known for the program more",
        " more",
        &|_| (),
    );
    let m = Machine::new();
    fs::create_dir(m.dir.join("rt/dist")).unwrap();
    let (code, said) = m.run(&script(&step("try", TRIED)), &[("PROGRAMS", "")]);
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("the build named no program"), "{said}");
}

/// Where the tagged commit has a script the package has one too: a compiled file
/// there, whether it can be started or not, is a program the build did not name.
#[test]
fn a_compiled_file_in_the_place_of_a_script_stops_the_release() {
    let mut taken = Vec::new();
    for path in ["bin/tehas", "host/a.sh"] {
        for starts in [true, false] {
            let (code, said) = tried("", |t| {
                fs::remove_file(t.join(path)).unwrap();
                if starts {
                    write_exe(t.join(path), "\x7fELF").unwrap();
                } else {
                    fs::write(t.join(path), "\x7fELF").unwrap();
                }
            });
            let words = format!("it holds {path}, which the build did not name; nothing");
            if code != 1 || !said.contains(&words) {
                taken.push(format!("{path}, starts: {starts}, exit {code}"));
            }
        }
    }
    assert_eq!(taken, [""; 0]);
}

/// A script of the package has the text it has in the tagged commit, whether it
/// can be started or not.
#[test]
fn a_script_with_another_text_than_the_commits_stops_the_release() {
    let mut taken = Vec::new();
    for path in ["bin/tehas", "host/a.sh"] {
        for starts in [true, false] {
            let (code, said) = tried("", |t| {
                let mut text = fs::read_to_string(t.join(path)).unwrap();
                text.push_str("# one line more\n");
                fs::remove_file(t.join(path)).unwrap();
                if starts {
                    write_exe(t.join(path), &text).unwrap();
                } else {
                    fs::write(t.join(path), &text).unwrap();
                }
            });
            let words =
                format!("it holds {path} with another text than the tagged commit; nothing");
            if code != 1 || !said.contains(&words) {
                taken.push(format!("{path}, starts: {starts}, exit {code}"));
            }
        }
    }
    assert_eq!(taken, [""; 0]);
}

/// A package is files and folders with plain names in its one folder: a link of
/// either kind, a pipe, a name of other letters or a file beside the folder
/// stops the release.
#[test]
fn a_link_or_an_odd_name_in_a_package_stops_the_release() {
    fn write(at: PathBuf) {
        fs::write(at, "x\n").unwrap();
    }
    type Change = fn(&Path);
    // What is added, how the step may name it, and how it is made.
    let cases: [(&str, &[&str], Change); 9] = [
        ("a link", &["host/link"], |t| {
            symlink("a.sh", t.join("host/link")).unwrap();
        }),
        ("a link to a folder", &["host/away"], |t| {
            symlink("/etc", t.join("host/away")).unwrap();
        }),
        ("a second name", &["host/twice", "host/versions.env"], |t| {
            fs::hard_link(t.join("host/versions.env"), t.join("host/twice")).unwrap();
        }),
        ("a pipe", &["host/pipe"], |t| {
            let made = Command::new("mkfifo").arg(t.join("host/pipe")).status();
            assert!(made.unwrap().success());
        }),
        ("a space", &["host/a\\ b"], |t| write(t.join("host/a b"))),
        ("a line end", &["host/a\\nb'"], |t| {
            write(t.join("host/a\nb"))
        }),
        ("a star", &["host/a\\*"], |t| write(t.join("host/a*"))),
        ("another letter", &["host/\\303\\251'"], |t| {
            fs::create_dir(t.join("host/\u{e9}")).unwrap();
        }),
        ("a file beside the folder", &["it holds beside,"], |t| {
            write(t.with_file_name("beside"));
        }),
    ];
    let why = ", which is a link, no plain file or folder, oddly named or outside its folder; nothing was published";
    let mut taken = Vec::new();
    for (what, names, change) in cases {
        let (code, said) = tried("", change);
        if code != 1 || !said.contains(why) || !names.iter().any(|n| said.contains(n)) {
            taken.push(format!("{what}, exit {code}: {said}"));
        }
    }
    assert_eq!(taken, [""; 0]);
    // A service's name has an @.
    let (code, said) = tried("", |t| write(t.join("host/a@.service")));
    assert_eq!(code, 0, "{said}");
}

/// A program that hangs is ended, also one that does not listen to the first
/// signal, and long before the job is. It would answer rightly in the end.
#[test]
fn a_program_that_hangs_stops_the_release() {
    let runs = script(&step("try", TRIED));
    let limit = " timeout -k 5 60 ";
    assert_eq!(runs.matches(limit).count(), 1, "{runs}");
    let runs = runs.replace(limit, " timeout -k 1 1 ");
    for (deaf, code) in [("", 124), ("trap '' TERM\n", 137)] {
        let waits = format!("#!/bin/sh\n{deaf}for n in 1 2 3 4 5 6; do sleep 1; done\n");
        let answers = stand_in("store", None).replace("#!/bin/sh\n", &waits);
        let (ends, said) = tried_by(&runs, "", |t| {
            write_exe(t.join("libexec/store"), &answers).unwrap();
        });
        assert_eq!(ends, 1, "{said}");
        let words = format!("store ended with {code} and said: ; right is 64");
        assert!(said.contains(&words), "{said}");
        assert!(said.contains("; nothing was published"), "{said}");
    }
}

/// A program of this machine that asks for a library no machine has.
fn without_a_library() -> Vec<u8> {
    let mut bytes = fs::read("/bin/sh").unwrap();
    let name = b"\0libc.so.6\0";
    let at = bytes.windows(name.len()).position(|w| w == name).unwrap();
    bytes[at + 1..at + 5].copy_from_slice(b"none");
    bytes
}

/// A package that is not the one the build weighed is not even unpacked.
#[test]
fn a_package_changed_after_the_build_is_not_started() {
    let take = script(&step("try", TAKE));
    assert_eq!(Machine::new().run(&take, &[]).0, 0);
    for file in THREE {
        let m = Machine::new();
        let mut bytes = fs::read(m.handed(file)).unwrap();
        bytes[0] ^= 1;
        fs::write(m.handed(file), bytes).unwrap();
        let (code, said) = m.run(&take, &[]);
        assert_eq!(code, 1, "{file}: {said}");
        assert!(said.contains(&format!("{file}: FAILED")), "{said}");
    }
}

/// The answers the step waits for are the programs' own words, so a change of
/// them is red here and not on the day of a release.
#[test]
fn the_step_waits_for_the_words_the_programs_say() {
    let runs = script(&step("try", TRIED));
    let tehas = "the tehas command, on a machine with no factory.";
    assert!(runs.contains(tehas) && runs.contains("part=\"usage: $name \""));
    for (file, words) in [
        ("src/version.rs", "\"tehas {release} ({}), {why}\""),
        ("forge/src/native/verbs.rs", "\"release not known\""),
        ("plugin-gate/src/main.rs", "outln!(\"off\")"),
        ("front/src/usage.txt", tehas),
        ("analytics/src/main.rs", "usage: analytics "),
        ("attach/src/main.rs", "usage: attach "),
        ("store/src/lib.rs", "usage: store "),
        ("mcp/src/main.rs", "usage: tehas-mcp "),
        ("mcp/src/read/program.rs", "usage: tehas-read "),
        ("adapter/src/main.rs", " tehas-adapter "),
        ("cycle/src/main.rs", " tehas-cycle "),
        ("dispatch/src/main.rs", " tehas-dispatch "),
    ] {
        let text = fs::read_to_string(root().join("console").join(file)).unwrap();
        assert!(text.contains(words), "{file} does not say {words}");
    }
}
