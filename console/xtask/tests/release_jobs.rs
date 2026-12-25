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
use tehas_core::testing::{write_exe, DOCKER_BIN};

const GUARD: &str = "the tag is a commit on main, or an alpha or a beta on its minor's branch, pushed by an admin of the repository";
const PINNED: &str = "the component is the one the pin names";
const SUMS: &str = "the sum of each file the release job takes";
const FILES: &str = "one sum over the files of the component";
const PUBLISHED: &str = "no release of the tag is published yet";
const TAKE: &str = "the files are the three the build gave the sums of";
const SIGN: &str = "sign, and check the signature with the key in the tree";
const PUBLISH: &str = "publish the release";

/// The file before its jobs, without comments.
const HEAD: &str = "\
name: release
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
  cancel-in-progress: false
";

/// The build job before its steps.
const BUILD: &str = "    runs-on: ubuntu-24.04
    permissions:
      contents: read
    needs: component
    timeout-minutes: 45
    outputs:
      tehas: ${{ steps.sums.outputs.tehas }}
      tehas_factory: ${{ steps.sums.outputs.tehas_factory }}
      notes: ${{ steps.sums.outputs.notes }}
    env:
      TAG: ${{ github.ref_name }}
";

/// The component job before its steps.
const COMPONENT: &str = "    runs-on: ubuntu-24.04
    outputs:
      files: ${{ steps.files.outputs.files }}
    timeout-minutes: 30
    permissions:
      contents: read
";

/// The whole release job but the text of its scripts: its rights, what it
/// waits for, its steps in their order, each one's environment and actions.
const RELEASE: &str = "    needs: build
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
          fetch-depth: 0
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
";

/// The step that hands the three files over, whole.
const UPLOAD: &str = "      - name: the packages and the notes go to the release job as an artifact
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
";

/// Words by which a step would build, run a program of the tree or of the
/// build, or leave something for the steps after it.
const NOT_WHERE_THE_KEY_IS: [&str; 23] = [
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

/// `text` without its comment lines and empty lines.
fn bare(text: &str) -> String {
    text.lines()
        .filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#'))
        .map(|l| format!("{l}\n"))
        .collect()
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

/// A job without its comments and without what its steps run.
fn frame(job: &str) -> String {
    let mut out = String::new();
    let mut runs = false;
    for line in bare(job).lines() {
        runs = runs && line.starts_with("          ");
        if !runs {
            out += line;
            out.push('\n');
        }
        runs = runs || line.trim_start().starts_with("run:");
    }
    out
}

fn before_steps(job: &str) -> String {
    bare(job.split_once("    steps:\n").expect("the job has steps").0)
}

fn uses(job: &str) -> Vec<String> {
    bare(job)
        .lines()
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
    assert_eq!(bare(head), HEAD);
    let names: Vec<String> = jobs(&text).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["build", "release", "component"]);
    // No step or job goes on past a failure, and no step is left out.
    let bare = bare(&text);
    assert!(!bare.contains("continue-on-error"));
    assert!(!bare.lines().any(|l| l.starts_with("        if:")));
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
    for (name, header) in [("build", BUILD), ("component", COMPONENT)] {
        let job = job(name);
        assert_eq!(before_steps(&job), header, "{name}");
        let bare = bare(&job);
        for word in [
            "secrets",
            "environment",
            ": write",
            "write-all",
            "id-token",
            "cache",
            "MINISIGN",
        ] {
            assert!(!bare.contains(word), "{name} names {word}");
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
    assert_eq!(frame(&job("release")), RELEASE);
}

#[test]
fn the_release_job_builds_nothing_and_runs_no_program_of_the_tree() {
    let job = job("release");
    assert_eq!(
        uses(&job),
        ["actions/checkout", "actions/download-artifact"]
    );
    for step in steps(&job) {
        let runs = bare(&script(&step));
        for word in NOT_WHERE_THE_KEY_IS {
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
    let text = bare(&workflow());
    let secrets: Vec<&str> = text.lines().filter(|l| l.contains("secrets")).collect();
    assert_eq!(
        secrets,
        [
            "          MINISIGN_SECRET_KEY: ${{ secrets.MINISIGN_SECRET_KEY }}",
            "          MINISIGN_PASSWORD: ${{ secrets.MINISIGN_PASSWORD }}"
        ]
    );
    let sign = bare(&step("release", SIGN));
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
    assert_eq!(bare(upload), UPLOAD);
    assert!(
        sums.starts_with(&format!("      - name: {SUMS}\n")),
        "{sums}"
    );
    assert!(sums.contains("        id: sums\n"), "{sums}");
    // No other job of the run gives an artifact that name.
    let text = bare(&workflow());
    assert_eq!(text.matches("actions/upload-artifact@").count(), 2);
    assert_eq!(text.matches("name: release-packages\n").count(), 2);
    assert_eq!(text.matches("name: adapter-component\n").count(), 2);
}

#[test]
fn both_jobs_ask_the_same_of_the_tag_first() {
    let first = step("build", GUARD);
    assert_eq!(bare(&first), bare(&step("release", GUARD)));
    for name in ["build", "release"] {
        assert!(steps(&job(name))[1].starts_with(&format!("      - name: {GUARD}\n")));
        let of_the_run = "rev-parse HEAD)\" = \"$GITHUB_SHA\" ] || {";
        assert!(script(&steps(&job(name))[2]).contains(of_the_run), "{name}");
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
    let (code, said) = m.sign(&[]);
    assert_eq!(code, 0, "{said}");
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
    let faults: [Fault; 19] = [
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

#[test]
fn the_six_files_are_published_by_name_and_the_notes_as_they_are() {
    let mut m = Machine::new();
    let notes = "### Changes\n\n- `$(touch \"$RUNNER_TEMP/ran\")` and \"quotes\" and ${{ a }}";
    fs::write(m.handed(NOTES), notes).unwrap();
    m.set("SUM_NOTES", &sha256_hex(notes.as_bytes()));
    for (code, said) in [m.take(), m.sign(&[])] {
        assert_eq!(code, 0, "{said}");
    }
    m.curl("echo '{\"id\": 7, \"html_url\": \"https://example.invalid/r\"}'");
    let (code, said) = m.run(&script(&step("release", PUBLISH)), &[]);
    assert_eq!(code, 0, "{said}");
    let asked = m.asked();
    let from = asked.find(" -d {").expect("the release's body") + 4;
    let mut body = serde_json::Deserializer::from_str(&asked[from..]).into_iter();
    let body: serde_json::Value = body.next().unwrap().unwrap();
    assert_eq!(body["body"], notes);
    assert_eq!(body["draft"], true);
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
