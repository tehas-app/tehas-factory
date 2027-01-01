//! `tehas plan`: one turn of a planning session. A first turn writes the
//! session and its question, its container is a cycle's container of its own,
//! the issue's images come in with it, and a reply's attachments go into the
//! session it resumes. A stub docker records its arguments, one per line, and
//! answers the runner's document, so no model runs. Where a case reaches no
//! GitHub, gh is not a stub, so a call to it fails the case; the cases of the
//! issue's images read the issue and its label events from the ports' fake
//! over the operator's socket, fetch images over the adapter host's socket,
//! and run the real attachment checker of console/attach. What the container is given is pinned here as strictly as
//! the shell pinned it (AGENTS.md rule 4): every mount, every variable and
//! every option, against the literal of console/cycle/tests/docker_args/.
//! Moved from test/plan_test.sh, which is gone with this port.

mod common;
#[path = "../cycle/tests/docker_args/mod.rs"]
mod docker_args;
#[path = "plan/mod.rs"]
mod plan_world;

use common::*;
use docker_args::*;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use tehas_core::home::State;
use tehas_core::testing::PIRUKAS_JSON;

/// The runner the turn starts in its container.
const RUNNER: &str = plan_world::RUNNER;

/// The variables a work cycle's container gets, by name: a turn is given
/// exactly these, [`PROBE`], and its own two more where it has images or an
/// issue.
const CYCLE_VARS: &[&str] = &[
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_KEY_0",
    "GIT_CONFIG_KEY_1",
    "GIT_CONFIG_KEY_2",
    "GIT_CONFIG_KEY_3",
    "GIT_CONFIG_VALUE_0",
    "GIT_CONFIG_VALUE_1",
    "GIT_CONFIG_VALUE_2",
    "GIT_CONFIG_VALUE_3",
    "GIT_TERMINAL_PROMPT",
    "CBM_CACHE_DIR",
    "PI_ENSEMBLE_INTEGRATION_VERIFY_TIMEOUT_MS",
    "PI_ENSEMBLE_MAX_WORKSTREAMS",
    "PI_ENSEMBLE_SANDBOX_MODE",
    "PI_ENSEMBLE_SUBAGENT_MODEL",
    "PI_ENSEMBLE_SUBAGENT_PROVIDER",
    "PI_ENSEMBLE_VERIFY_SUITE_TIMEOUT_MS",
    "PI_ENSEMBLE_VERIFY_TIMEOUT_MS",
    "PI_ENSEMBLE_WORKSPACE_ROOT",
];

/// What a turn is told and a cycle is not: pi-rukas's planner alone reads it.
const PROBE: &str = "PI_ENSEMBLE_PLAN_BASE_PROBE";

fn write(p: impl AsRef<Path>, text: &str) {
    let p = p.as_ref();
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

/// What the image says about its own pi-rukas, as host/sandbox/build.sh
/// writes it: a 40-byte commit and whether it reads images.
fn image_label(reads: &str) -> String {
    format!("{}|{reads}\n", "c".repeat(40))
}

/// The address prefix of an issue's images.
const ASSETS: &str = "https://github.com/user-attachments/assets";

/// The bytes of an image the sniffer accepts.
const PNG: &[u8] = &[
    0x89, b'P', b'N', b'G', b'\r', b'\n', 0x1a, b'\n', b'P', b'N', b'G', b'D', b'A', b'T', b'A',
];

/// The bytes of a reply's image, the JPEG magic and a name, as the cases
/// wrote them.
const JPG: &[u8] = &[
    0xff, 0xd8, 0xff, 0xe0, b'J', b'P', b'G', b'D', b'A', b'T', b'A',
];

/// What a turn whose runner takes every plan flag answers, `--issue` among
/// them: a turn that keeps its record, as the issue cases need it.
const CAPS_ISSUE: &str =
    "{\"contract\":\"0.14.0\",\"features\":{\"planTurns\":true},\"verbs\":{\"plan\":{\"flags\":[\"--start\",\"--context\",\"--resume\",\"--answer\",\"--confirm\",\"--issue\"]}}}\n";

const CAPS_TYPE: &str =
    "{\"contract\":\"0.14.0\",\"features\":{\"planTurns\":true},\"verbs\":{\"plan\":{\"flags\":[\"--start\",\"--context\",\"--resume\",\"--answer\",\"--confirm\",\"--type\"]}}}\n";

/// What a turn whose runner takes no planning feature answers. The four
/// shapes of a caps answer that all refuse a turn.
const NO_TURNS: [&str; 4] = [
    "{\"contract\":\"0.12.80\",\"features\":{\"handoffChannel\":true}}",
    "{\"features\":{\"planTurns\":false}}",
    "not json",
    "",
];

/// The caps of `tehas work`: every input the container is given. The
/// pi-rukas runner's own flag is the harness's one `PIRUKAS_JSON`.
fn work_caps() -> String {
    let json_flag = PIRUKAS_JSON;
    let inputs = [
        "SANDBOX_MODE",
        "WORKSPACE_ROOT",
        "MAX_WORKSTREAMS",
        "VERIFY_TIMEOUT_MS",
        "INTEGRATION_VERIFY_TIMEOUT_MS",
        "VERIFY_SUITE_TIMEOUT_MS",
        "SUBAGENT_MODEL",
        "SUBAGENT_PROVIDER",
        "HANDOFF_CHANNEL",
        "HANDOFF_TIMEOUT_MS",
        "CYCLE_DEADLINE",
        "VERIFY_CONCURRENCY",
        "SPAWN_TIMEOUT_MS",
        "LEAN_DIRECT_LAND",
        "LEAN_MERGE",
    ]
    .iter()
    .map(|n| json!({"name": format!("PI_ENSEMBLE_{n}"), "scope": "cycle"}))
    .collect::<Vec<_>>();
    json!({
        "contracts": {"exitCodes": {"version": 2}, "resultSchema": {"version": 5},
                      "ndjson": {"stable": {"version": 1}}},
        "verbs": {"work-classic": {"flags": ["--restart", json_flag, "--timeout"]},
                  "work-lean": {"flags": [json_flag, "--timeout", "--base"]}},
        "inputs": inputs,
        "version": "2.2.0",
        "features": {"handoffChannel": true, "cycleDeadline": true,
                     "leanHandoffHost": true, "leanDeadline": true,
                     "workLeanResultSchema": 5},
    })
    .to_string()
}

use plan_world::{image, names, quote, sorted};

fn id(flag: &str) -> String {
    let out = Command::new("id").arg(flag).output().unwrap();
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

/// An executable placed at `dst` by symlink, its directories made first.
fn link_exe(src: PathBuf, dst: PathBuf) -> std::io::Result<()> {
    fs::create_dir_all(dst.parent().unwrap())?;
    std::os::unix::fs::symlink(&src, &dst)
}

/// A program on the PATH, as the tests would name it for a stub to exec:
/// the first file of that name, or the one in /usr/bin.
fn on_path(name: &str) -> PathBuf {
    std::env::var("PATH")
        .unwrap_or_default()
        .split(':')
        .map(|d| Path::new(d).join(name))
        .find(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from(format!("/usr/bin/{name}")))
}

/// The words from the image of a docker call to its end, each word with its
/// newlines read as spaces and a space after it, as the shell read them.
fn tail_words(args: &[String], img: &str) -> String {
    let at = args.iter().position(|a| a == img).expect("no image");
    args[at..]
        .iter()
        .map(|a| format!("{} ", a.replace('\n', " ")))
        .collect()
}

/// The words before the image: `--cidfile` and its value are left out, and
/// the value of `--name` stands as `<name>`, as the shell's options read them.
fn option_words(args: &[String], img: &str) -> Vec<String> {
    let mut out = vec![];
    let mut skip = false;
    let mut prev = "";
    for a in args {
        if a == img {
            break;
        }
        if skip {
            skip = false;
            prev = "";
            continue;
        }
        if a == "--cidfile" {
            skip = true;
            prev = a;
            continue;
        }
        let line = if prev == "--name" {
            "<name>".to_string()
        } else {
            a.clone()
        };
        out.push(line);
        prev = a;
    }
    out
}

/// A `PI_ENSEMBLE_` word with no value, as the shell's comparison sorted the
/// runs of them in place of the run.
fn is_bare_pi_name(line: &str) -> bool {
    line.strip_prefix("PI_ENSEMBLE_").is_some_and(|r| {
        !r.is_empty()
            && r.chars()
                .all(|c| c.is_ascii_uppercase() || c == '_' || c.is_ascii_digit())
    })
}

/// The lines with each run of `-e` and a bare `PI_ENSEMBLE_` name sorted in
/// place of the run: a shell and the console keep the environment in
/// different orders, so the names of such a run are compared as a set.
fn env_names_sorted(lines: &[String]) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut run: Vec<String> = vec![];
    let mut want = false;
    let flush = |out: &mut Vec<String>, run: &mut Vec<String>| {
        if !run.is_empty() {
            run.sort();
            out.append(run);
        }
    };
    for l in lines {
        if want {
            want = false;
            if is_bare_pi_name(l) {
                run.push(format!("-e {l}"));
                continue;
            }
            flush(&mut out, &mut run);
            out.push("-e".to_string());
            out.push(l.clone());
            continue;
        }
        if l == "-e" {
            want = true;
            continue;
        }
        flush(&mut out, &mut run);
        out.push(l.clone());
    }
    if want {
        out.push("-e".to_string());
    }
    flush(&mut out, &mut run);
    out
}

/// The words of a cycle's own container that a turn has not: its six
/// inputs and its issue relay, each with the `-e` or `-v` that names it.
fn without_cycle_only(lines: &[String]) -> Vec<String> {
    let mut out = vec![];
    let mut held = "";
    for l in lines {
        if !held.is_empty() {
            let own = (held == "-e"
                && [
                    "HANDOFF_CHANNEL",
                    "HANDOFF_TIMEOUT_MS",
                    "CYCLE_DEADLINE",
                    "VERIFY_CONCURRENCY",
                    "SPAWN_TIMEOUT_MS",
                    "LEAN_DIRECT_LAND",
                    "LEAN_MERGE",
                ]
                .iter()
                .any(|w| l.starts_with(&format!("PI_ENSEMBLE_{w}="))))
                || (held == "-v" && l.ends_with(":/run/tehas/relay"));
            if own {
                held = "";
                continue;
            }
            out.push(held.to_string());
            held = "";
        }
        if l == "-e" || l == "-v" {
            held = l;
            continue;
        }
        if held.is_empty() {
            out.push(l.clone());
        }
    }
    if !held.is_empty() {
        out.push(held.to_string());
    }
    out
}

/// The host a turn runs on: a product checkout of acme/widget, Pi's settings
/// and a git identity, the slice loaded from its file with 8 GiB (a 2048m
/// container ceiling), Docker on systemd and cgroup v2, and the CPU quota of
/// a host with 16 CPUs. The command beside the console shapes what a turn
/// says (console/src/plan.rs), its rules pinned there.
struct Plan {
    w: World,
    /// The host's checkout of the product repository.
    checkout: PathBuf,
    /// Where the workspaces of the turns are.
    work: PathBuf,
    /// The workspace of the turn of issue 7, and its own state beside it.
    tree: PathBuf,
    state: PathBuf,
}

impl Plan {
    fn new(name: &str) -> Plan {
        static CYCLE: Once = Once::new();
        let w = World::new(&format!("plan-{name}"));
        let t = w.t().to_path_buf();
        // The product, the stubs and the container: one host world shared
        // with the turns suite (console/tests/plan/mod.rs).
        let (_upstream, checkout) = plan_world::host_git(&w);
        plan_world::host_stubs(&w);
        w.stub(DOCKER_BIN, &plan_world::docker_script());
        // The command beside the console, as a host has it: the turn is the
        // console's (console/src/plan.rs), with tehas-cycle beside it.
        std::os::unix::fs::symlink(root().join("bin/tehas"), t.join("tree/bin/tehas")).unwrap();
        link_exe(
            built("tehas-cycle", &CYCLE),
            t.join("tree/libexec/tehas-cycle"),
        )
        .unwrap();
        // The command looks at the container once a second. Here it looks
        // every 0.05s: a sleep that returned at once would spin until the
        // stubbed run ends.
        let sleep = on_path("sleep");
        w.stub("sleep", &format!("exec '{}' 0.05", sleep.display()));
        // Each host call goes through `timeout` as `[-k <secs>] <wait>
        // <program> <words>`, the wait counted on the real clock. Here the
        // words run with no bound of their own: a starved runner cannot lose
        // an answer that was only late (#3399).
        w.stub(
            "timeout",
            r#"if [ "$1" = -k ]; then shift 2; fi
shift
"$@"
exit $?"#,
        );
        let work = w.home.join("work");
        let p = Plan {
            checkout,
            state: work.join("widget-plan-7.state"),
            tree: work.join("widget-plan-7"),
            work,
            w,
        };
        p.plan_reset();
        p
    }

    fn t(&self) -> &Path {
        self.w.t()
    }

    /// The world as reset() made it: nothing of an earlier turn, the runner
    /// answering one question, the plain caps, the minimal instance, a host
    /// with the slice loaded, and the brief of the cases.
    fn plan_reset(&self) {
        self.w.reset();
        let root = self.t().join("cgroup");
        let console = self.t().join("tree/libexec/console");
        self.w.set_env(&["GH_TOKEN=test-token"]);
        self.w.env("TEHAS_CGROUP_ROOT", &root.to_string_lossy());
        // The console beside the tree, as the shell's world has it: an
        // env_always, so it wins over the console-bin that the World pins,
        // and a case that moves the tree's copy sees bin/tehas say so.
        self.w
            .env_always("TEHAS_CONSOLE", &console.to_string_lossy());
        for f in [
            "out.json",
            "docker.n",
            "fx/doc.json",
            "fx/doc.rc",
            "fx/live",
            "fx/keeps",
            "fx/left",
            "fx/left.of",
            "fx/left.mute",
            "fx/left.stays",
        ] {
            let p = self.t().join(f);
            let _ = fs::remove_dir_all(&p);
            let _ = fs::remove_file(&p);
        }
        let _ = fs::remove_dir_all(self.t().join("keep"));
        self.asked();
        plan_world::caps_plan(&self.w);
        self.slice_good();
        self.brief("# Faster search\n\nMake it fast.\n");
    }

    /// The brief a first turn is given.
    fn brief(&self, text: &str) {
        self.w.fx("brief.md", text);
    }

    /// The approved text as a turn is given it: the brief, then the issue
    /// brief of the checkout.
    fn with_brief(&self) -> String {
        plan_world::brief_and_issue(&fs::read_to_string(self.t().join("brief.md")).unwrap())
    }

    /// The runner answers one question, and exits 11.
    fn asked(&self) {
        plan_world::asked(&self.w);
    }

    /// What the runner keeps of the session in the clone's git directory, as
    /// it would leave it.
    fn runner_keeps(&self, record: &str) {
        plan_world::runner_keeps(&self.w, record);
    }

    /// A host with the root step done: an 8 GiB slice (a 2048m container
    /// ceiling), Docker on systemd and cgroup v2, and nothing in the slice.
    fn slice_good(&self) {
        plan_world::slice_good(&self.w);
    }

    /// tehas plan with these words, as a host runs it. No program the gate
    /// denies is reached.
    fn plan<S: AsRef<str>>(&self, words: &[S]) -> Run {
        let words: Vec<String> = words.iter().map(|w| quote(w.as_ref())).collect();
        let cmd = self.t().join("tree/bin/tehas");
        let r = self
            .w
            .sh(&format!("{} plan {}", cmd.display(), words.join(" ")));
        // The denied file comes to exist only when a denied program runs,
        // so an absent one is the good case, as the other suites read it.
        assert_eq!(
            fs::read_to_string(self.t().join("denied")).unwrap_or_default(),
            "",
            "{}",
            r.out
        );
        r
    }

    /// The words of a first turn of issue 7.
    fn turn(&self) -> Vec<String> {
        let t = self.t();
        vec![
            "7".to_string(),
            "--out".to_string(),
            t.join("out.json").to_string_lossy().into_owned(),
            "--keep".to_string(),
            t.join("keep").to_string_lossy().into_owned(),
            "--brief".to_string(),
            t.join("brief.md").to_string_lossy().into_owned(),
        ]
    }

    /// The words of a later turn of the session, answering `answer` (a file
    /// of `$T`) and, when the reply is one, named by its comment.
    fn resume(&self, answer: &str, comment: Option<&str>) -> Vec<String> {
        let t = self.t();
        let mut words = vec![
            "7".to_string(),
            "--out".to_string(),
            t.join("out.json").to_string_lossy().into_owned(),
            "--keep".to_string(),
            t.join("keep").to_string_lossy().into_owned(),
            "--session".to_string(),
            "abc-123".to_string(),
            "--answer".to_string(),
            t.join(answer).to_string_lossy().into_owned(),
        ];
        if let Some(c) = comment {
            words.push("--comment".to_string());
            words.push(c.to_string());
        }
        words
    }

    /// The calls are forgotten, and the counter of the docker stub with them.
    fn again(&self) {
        self.w.clear_calls();
        let _ = fs::remove_file(self.t().join("docker.n"));
    }

    /// The arguments of the first recorded docker call that started a
    /// runner, in order: the turn's own line, or the work container's once
    /// the calls of the turn are forgotten.
    fn turn_args(&self) -> Vec<String> {
        plan_world::turn_args(&self.w)
    }

    /// How many containers were recorded.
    fn containers(&self) -> usize {
        plan_world::containers(&self.w)
    }

    /// The values that follow a flag, e.g. every -v or every -e.
    fn after(&self, flag: &str) -> Vec<String> {
        plan_world::after(&self.w, flag)
    }

    /// The words of the runner's line, from the image on, each word with its
    /// newlines read as spaces and a space after it: what a trailing-newline
    /// command substitution read back.
    fn tail(&self) -> String {
        tail_words(&self.turn_args(), &image())
    }

    /// The value of one variable passed as NAME=value.
    fn passed(&self, name: &str) -> String {
        let pre = format!("{name}=");
        self.after("-e")
            .iter()
            .filter_map(|e| e.strip_prefix(&pre).map(String::from))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// How many `-e` words name this variable.
    fn passed_count(&self, name: &str) -> usize {
        let pre = format!("{name}=");
        self.after("-e")
            .iter()
            .filter(|e| e.starts_with(&pre))
            .count()
    }

    /// The turn's container has these `-e` names and nothing else, `more`
    /// beside the ones a cycle's container has.
    #[track_caller]
    fn env_names_are(&self, more: &[&str]) {
        let mut want: Vec<String> = CYCLE_VARS.iter().map(|s| s.to_string()).collect();
        want.push(PROBE.into());
        want.extend(more.iter().map(|s| s.to_string()));
        let got: Vec<String> = self
            .after("-e")
            .iter()
            .map(|e| e.split('=').next().unwrap().to_string())
            .collect();
        assert_eq!(sorted(got), sorted(want));
    }

    /// How many times this exact word stands in the turn's arguments.
    fn exactly(&self, word: &str) -> usize {
        plan_world::exactly(&self.w, word)
    }

    /// The documented options of a turn's container, as every suite of a
    /// container pins them.
    #[track_caller]
    fn only_documented_options(&self) {
        let args = self.turn_args();
        let valued = format!("--name {DOCKER_OPTS} --user -w -v -e");
        assert_eq!(
            unknown_options(&args, &image(), &valued, "--rm --init"),
            Vec::<String>::new()
        );
    }

    /// What the image says about its own pi-rukas: `reads` is 1 or 0, and
    /// nothing when the image carries no label.
    fn reads_image(&self, reads: &str) {
        let p = self.t().join("image.label");
        let _ = fs::remove_file(&p);
        if reads != "none" {
            self.w.fx("image.label", &image_label(reads));
        }
    }

    /// The image at `link`: the site's store is taught to hold it under the
    /// link for the served fetch that crosses the sockets.
    fn net(&self, link: &str, bytes: &[u8]) {
        self.w.site_net(link, bytes);
    }

    /// The fetch of `link` ends with the host's word: the store cannot
    /// hand that file out, and the start that asked for it is held.
    fn net_gone(&self, link: &str) {
        self.w.site_net_gone(link);
    }

    /// Issue 7's text, and who wrote it: as the site holds it, the read the
    /// checker and the vouch make of it.
    fn issue_is(&self, body: &str, who: &str) {
        let relation = match who {
            "OWNER" => tehas_ports::Relation::Owner,
            "MEMBER" => tehas_ports::Relation::Member,
            "COLLABORATOR" => tehas_ports::Relation::Collaborator,
            _ => tehas_ports::Relation::Outside,
        };
        self.w.site_issue(body, "author", relation);
    }

    /// The label `word` on issue 7 was applied by `who`: the judged read of
    /// the drained console asks the site's history, so the application is
    /// seeded there, the event and the label named by the site's own ids and
    /// the actor's databaseId the login's test id.
    fn labelled_by(&self, word: &str, who: &str) {
        let (act, site_id) = match word {
            "Act::Plan" => (tehas_ports::Act::Plan, "LA_act:plan"),
            _ => panic!("no judged label event for {word}"),
        };
        let mark = tehas_ports::Mark::Act(act);
        let mut by = tehas_ports::Account::new(
            tehas_ports::Realm::CodeHost,
            tehas_ports::Login::new(who),
            tehas_ports::AccountKind::Person,
        );
        by.id = Some(tehas_ports::AccountId::new(uid(who).to_string()));
        let mut e = tehas_ports::TicketEvent::new(tehas_ports::Happened::Marked(mark.clone()));
        e.by = Some(by);
        e.at = Some(tehas_ports::At::new(1_791_676_800)); // 2026-10-11T00:00:00Z
        e.mark_id = Some(tehas_ports::MarkId::new(site_id));
        e.event_id = Some(tehas_ports::EventId::new(format!("LE_{who}")));
        self.w.site_world().ticket(7, |t| t.mark(mark).seeded(e));
    }

    /// The host of the image cases: reset, no images of an earlier case, the
    /// image that reads them, the pin of the label the cases
    /// apply, and the instance that asks for images and names a directory of
    /// its own. The judged reads answer empty until `labelled_by` seeds the
    /// site's history of the case.
    fn images_on(&self) {
        self.plan_reset();
        write(
            self.w.at().state(State::LabelPins),
            &format!("{}\tLA_act:plan\n", label_of("Act::Plan")),
        );
        self.ids(&[]);
        self.reads_image("1");
        self.w.minimal(&[
            "TEHAS_WORK_IMAGES=1",
            "PI_ENSEMBLE_EXTRA_IMAGE_DIRS=/elsewhere",
        ]);
    }

    /// What `state/account-ids` records, as `tehas update` leaves it: one
    /// `<login> <id>` line per login. An outsider whose login is not there
    /// has no recorded id, as in the judged vouch of the dev tests.
    fn ids(&self, extra: &[&str]) {
        let mut v: Vec<String> = LOGINS.iter().map(|l| format!("{l} {}\n", uid(l))).collect();
        v.extend(extra.iter().map(|l| format!("{l} {}\n", uid(l))));
        write(self.w.at().state(State::AccountIds), &v.concat());
    }

    /// The manifest of the turn's images, on the host where the turn kept it.
    fn manifest(&self) -> String {
        read(self.t().join("keep/images/manifest.json"))
    }

    /// The mount of the turn's images: the staging directory of the host,
    /// read-only in the container.
    fn images_mount(&self) -> String {
        format!(
            "{}:{}.images:ro",
            self.tree.with_extension("images").display(),
            self.work.join("widget").display()
        )
    }

    /// What the attachment checker is told of a reply, as the cases wrote it.
    fn reply_is(&self, text: &str) {
        self.w.fx(
            "answer.md",
            &format!("The operator replied on the issue:\n\n{text}\n"),
        );
    }

    /// A session whose first turn ran and kept its record: the calls of the
    /// first turn are forgotten, the case reads only its own.
    fn first_turn_ran(&self) {
        self.plan_reset();
        self.runner_keeps("{\"turn\":1}");
        let r = self.plan(&self.turn());
        assert_eq!(r.rc, 0, "{}", r.out);
        let _ = fs::remove_file(self.t().join("fx/keeps"));
        self.again();
    }

    /// A session whose first turn took one image from the issue.
    fn first_turn(&self) {
        self.images_on();
        self.net(&format!("{ASSETS}/1111"), PNG);
        self.issue_is(&format!("Look ![shot]({ASSETS}/1111)"), "OWNER");
        self.runner_keeps("{\"turn\":1}");
        let r = self.plan(&self.turn());
        assert_eq!(r.rc, 0, "{}", r.out);
        self.again();
    }
}

/// The notes the runs left on the issue through the site: the drained
/// comment writes, holding the very text the command posted.
fn posted(w: &World) -> String {
    w.site_world()
        .wrote()
        .into_iter()
        .filter_map(|x| match x.what {
            tehas_ports::Write::TicketNote {
                body: tehas_ports::Body::Text(t),
                ..
            } => Some(t),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A file's text, with its path in the message when it cannot be read.
fn read(p: PathBuf) -> String {
    fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

// --- A call that is not a turn ----------------------------------------------

#[test]
fn a_call_that_is_not_a_turn_is_refused_before_anything_runs() {
    let p = Plan::new("not-a-turn");
    refused_calls(
        &RefusedCalls {
            calls: p.t().join("calls"),
            work: p.w.home.join("work"),
            logs: p.w.home.join("logs"),
            out_json: p.t().join("out.json"),
        },
        |words| {
            p.plan_reset();
            p.plan(words)
        },
    );
}

// --- Refusals before a turn starts ------------------------------------------

#[test]
fn without_pis_settings_no_turn_starts_and_nothing_is_written() {
    let p = Plan::new("no-settings");
    let settings = p.t().join("home/.pi/agent/settings.json");
    fs::remove_file(&settings).unwrap();
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        &format!("no {}: run install.sh", settings.display()),
    );
    assert_eq!(p.w.calls(DOCKER_BIN), "");
    assert_eq!(p.containers(), 0);
    for f in ["out.json", "keep"] {
        assert!(!p.t().join(f).exists(), "{f} was written");
    }
}

/// An image of an older release carries no credential helper: the turn is
/// refused before the agent begins, the line names the command that builds
/// the image, and no runner container starts (tehas-app/tehas-factory#5087).
#[test]
fn a_turn_is_refused_when_the_image_lacks_the_helper_and_the_agent_never_begins() {
    let p = Plan::new("old-image");
    p.w.fx("fx/helper.absent", "");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 78, "{}", r.out);
    has(&r.out, "is older than this host");
    has(&r.out, "/usr/local/bin/tehas-git-credential");
    has(&r.out, "sandbox/build.sh");
    has(&r.out, "not starting a turn");
    assert!(
        p.turn_args().is_empty(),
        "the agent container never started"
    );
}

/// The host's own token stands in no docker client of a turn: neither the
/// image's helper question nor the turn's client is given a GH_TOKEN
/// (tehas-app/tehas-factory#5087). The world sets one as the host's own.
#[test]
fn no_docker_client_of_a_turn_is_given_the_hosts_token() {
    let p = Plan::new("no-host-token");
    p.runner_keeps("{\"turn\":1}");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    let env = std::fs::read_to_string(p.t().join("calls/docker.env")).unwrap_or_default();
    assert!(!env.is_empty(), "the clients recorded their environment");
    for line in env.lines() {
        assert_eq!(line, "GH_TOKEN=none", "a client was given the host token");
    }
}

#[test]
fn without_the_console_beside_it_no_turn_starts_and_it_is_named() {
    let p = Plan::new("no-console");
    let console = p.t().join("tree/libexec/console");
    fs::rename(&console, p.t().join("console.kept")).unwrap();
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 78, "{}", r.out);
    has(
        &r.out,
        &format!("tehas: no console at {}: run install.sh", console.display()),
    );
    assert_eq!(p.containers(), 0);
}

#[test]
fn an_image_whose_runner_takes_no_planning_turns_starts_nothing_before_any_clone() {
    let p = Plan::new("no-plan-turns");
    for caps in NO_TURNS {
        p.plan_reset();
        p.w.fx("caps.json", &format!("{caps}\n"));
        let _ = fs::remove_dir_all(p.w.home.join("work"));
        let r = p.plan(&p.turn());
        assert_eq!(r.rc, 78, "{caps}: {}", r.out);
        has(
            &r.out,
            "runs no planning turns (its --capabilities has no features.planTurns)",
        );
        assert_eq!(p.containers(), 0, "{caps}");
        for f in [
            p.w.home.join("work"),
            p.t().join("out.json"),
            p.t().join("keep"),
        ] {
            assert!(!f.exists(), "{caps}: {} was written", f.display());
        }
    }
}

// --- A first turn, and what its container is given --------------------------

#[test]
fn a_first_turn_writes_the_session_the_turns_text_and_the_planners_question() {
    let p = Plan::new("first-turn");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    let out = read(p.t().join("out.json"));
    assert_eq!(raw(".session", &out), "abc-123");
    assert_eq!(
        raw(".text", &out),
        "The plan needs answers before it can be drafted (1 question)."
    );
    assert_eq!(
        raw(".question.question", &out),
        "Which store, SQLite or files?\n   Proposed: SQLite"
    );
    assert_eq!(jq(".question.options", &out), "[]");
    assert_eq!(raw("has(\"filed\")", &out), "false");

    // The approved text is in the workspace as a file git ignores, followed
    // by the issue brief; only the brief and the answer are hidden from git,
    // and the rest of .tehas stays visible.
    assert_eq!(read(p.t().join("calls/brief.seen")), p.with_brief());
    has(
        &read(p.t().join("calls/brief.seen")),
        "## How to write the plan: tehas",
    );
    assert_eq!(read(p.t().join("calls/tree.status")), "");
    let exclude = read(p.t().join("calls/exclude.seen"));
    has(&exclude, "/.tehas/brief.md");
    has(&exclude, "/.tehas/answer.md");
    let own: Vec<&str> = exclude.lines().filter(|l| *l == "/.tehas/").collect();
    assert_eq!(own, Vec::<&str>::new());
    has(
        &read(p.t().join("calls/tree.status.definition")),
        ".tehas/definition/",
    );

    // The workspace is the turn's own, and it is gone when the turn is over.
    assert!(!p.tree.exists());
    assert!(!p.work.join("widget").exists());
    assert!(!p.state.exists());

    // A first turn starts a session: the title is what to plan, the approved
    // text is the context.
    let args = p.turn_args();
    assert_eq!(
        args.iter()
            .position(|a| a == RUNNER)
            .map(|i| args[i + 1].clone())
            .unwrap_or_default(),
        "plan"
    );
    assert_eq!(
        p.tail(),
        format!(
            "{} {} plan Faster search (issue #7) --start --context {}",
            image(),
            RUNNER,
            p.with_brief().replace('\n', " ")
        )
    );
}

#[test]
fn a_first_turn_asks_the_console_for_the_descriptor_and_a_long_title_goes_over_whole() {
    let p = Plan::new("long-title");
    let long = "A planned issue title names the work in full: no cut-off suffix";
    p.brief(&format!("# {long}\n\nMake it fast.\n"));
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.tail(),
        format!(
            "{} {} plan {long} --start --context {}",
            image(),
            RUNNER,
            p.with_brief().replace('\n', " ")
        )
    );
    lacks(&p.tail(), "(issue #7)");
}

#[test]
fn a_first_turn_plans_the_title_line_of_a_brief_so_a_half_of_a_split_is_named_for_its_own_work() {
    let p = Plan::new("title-line");
    p.brief("Title: A Rust renderer of the review issue\n\n# The parent\n\nBody.\n");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    // The context is the approved text, which holds the parent's heading;
    // what names the half is the descriptor, before --start.
    assert_eq!(
        p.tail(),
        format!(
            "{} {} plan A Rust renderer of the review issue --start --context {}",
            image(),
            RUNNER,
            p.with_brief().replace('\n', " ")
        )
    );
}

/// The case of a brief with no title runs its turn, keeps the runners exit,
/// and pins the container of that turn as strictly as the shell pinned it:
/// every mount, the narrowed token, the turn's own directories, and the
/// variables, no more than a cycle's.
#[test]
fn a_brief_with_no_title_is_planned_as_the_work_in_the_briefs_file_and_its_turn_is_pinned() {
    let p = Plan::new("no-title");
    p.brief("\nMake it fast.\n");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.tail(),
        format!(
            "{} {} plan the work in .tehas/brief.md (issue #7) --start --context {}",
            image(),
            RUNNER,
            p.with_brief().replace('\n', " ")
        )
    );

    // The runner's exit status is kept for the next turn.
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(read(p.t().join("keep/exit")).trim_end(), "11");

    // The mounts of a work cycle, no more, but its relay.
    let pi = p.t().join("home/.pi/agent").display().to_string();
    let want = sorted(vec![
        format!("{}:{}", p.tree.display(), p.work.join("widget").display()),
        format!("{pi}/ensemble-runs/plan-7:/home/vscode/.pi/agent/ensemble-runs"),
        format!("{}/cache:/home/vscode/.tehas-cache", p.state.display()),
        format!("{}/memory:/home/vscode/.vipune", p.state.display()),
        format!(
            "{}/sessions:/home/vscode/.pi/agent/sessions",
            p.state.display()
        ),
        format!("{pi}/mcp.json:/home/vscode/.pi/agent/mcp.json:ro"),
        format!(
            "{}/models.json:/home/vscode/.pi/agent/models.json:ro",
            p.state.display()
        ),
        format!("{pi}/settings.json:/home/vscode/.pi/agent/settings.json:ro"),
        format!(
            "{}/adapter-session:/run/tehas/adapter:ro",
            p.w.at().state_dir().display()
        ),
        format!("{}/forge:/run/tehas/forge:ro", p.state.display()),
    ]);
    assert_eq!(sorted(p.after("-v")), want);
    assert_eq!(count_of(&p.turn_args(), "-v"), want.len());

    // No token by name: the name that once carried one stands in no -e
    // option of the turn, and no token value is in its arguments. The
    // container signs from the session's credential folder, mounted above.
    let turn = p.turn_args().join("\n");
    for (i, w) in p.turn_args().iter().enumerate() {
        if w == "-e" {
            let name = p.turn_args()[i + 1].split('=').next().unwrap().to_string();
            assert_ne!(name, "GH_TOKEN", "{turn}");
            // The image has no switch here, so its own gh stays.
            assert_ne!(name, "TEHAS_GH", "{turn}");
        }
    }
    lacks(&turn, "ghs_session");
    lacks(&turn, "ghs_app");

    // Its own cache, memory and sessions, and no shared one.
    let mounts = p.after("-v").join("\n");
    let home = p.t().join("home");
    lacks(&mounts, "pi-ensemble");
    lacks(&mounts, &home.join(".pi/agent/sessions").to_string_lossy());
    lacks(&mounts, &home.join(".vipune").to_string_lossy());
    assert_eq!(
        p.after("-e")
            .iter()
            .filter(|e| e.starts_with("CBM_CACHE_DIR="))
            .count(),
        1
    );
    has(
        &p.after("-e").join("\n"),
        "CBM_CACHE_DIR=/home/vscode/.tehas-cache",
    );

    // The variables of a work cycle, no more.
    p.env_names_are(&[]);
}

/// The instance places no session and sets no plan cache, the turn is given
/// no option beyond the documented ones, nothing that controls the host is
/// reachable, and a container that the turn before left goes before it.
#[test]
fn the_turn_is_given_no_more_than_the_documented_options_and_reaches_nothing_that_controls_the_host(
) {
    let p = Plan::new("options");
    p.w.minimal(&[
        "PI_ENSEMBLE_PLAN_SESSION_DIR=/elsewhere",
        "PI_ENSEMBLE_PLAN_CACHE_TTL_MS=60000",
        "PI_ENSEMBLE_PLAN_BASE_PROBE=1",
    ]);
    p.w.fx("fx/left", "tehas-plan-7\n");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.after("-e")
            .iter()
            .filter(|e| e.starts_with("PI_ENSEMBLE_PLAN_SESSION_DIR=")
                || e.starts_with("PI_ENSEMBLE_PLAN_CACHE_TTL_MS="))
            .count(),
        0
    );
    lacks(&p.turn_args().join("\n"), "/elsewhere");
    // Off whatever the instance says: on, a draft can name folders of the host.
    assert_eq!(p.passed(PROBE), "0");

    p.only_documented_options();
    let args = p.turn_args();
    assert_eq!(count_of(&args, "--tmpfs"), 1);
    assert_eq!(p.exactly("--init"), 1);
    assert_eq!(p.exactly("-i"), 0);
    assert_eq!(p.after("--name"), ["tehas-plan-7".to_string()]);
    assert_eq!(
        p.after("-w"),
        [p.work.join("widget").to_string_lossy().into_owned()]
    );

    let all = args.join("\n");
    let checkout = p.checkout.to_string_lossy().into_owned();
    for word in [
        "docker.sock",
        ".ssh",
        ".config/tehas",
        "--privileged",
        "test-token",
        checkout.as_str(),
    ] {
        lacks(&all, word);
    }
    // Exactly one recorded call ran the planner.
    let planned = (1..)
        .map(|n| p.t().join(format!("calls/docker.args.{n}")))
        .take_while(|f| f.exists())
        .filter(|f| read(f.clone()).lines().any(|l| l == "plan"))
        .count();
    assert_eq!(planned, 1);

    // One turn container ran, after the capabilities were asked and after a
    // container of the turn before was removed.
    let docker_calls = p.w.calls(DOCKER_BIN);
    let calls: Vec<&str> = docker_calls.lines().collect();
    let caps_at = calls
        .iter()
        .position(|l| {
            l.contains(&format!(
                "run --pull=never --rm --init {} {} --capabilities",
                image(),
                RUNNER
            ))
        })
        .expect("no capabilities question");
    let run_at = calls
        .iter()
        .position(|l| l.contains(&format!(" {RUNNER} plan ")))
        .expect("no turn ran");
    let rm_at = calls
        .iter()
        .position(|l| *l == "rm -f id-of-tehas-plan-7")
        .expect("no leftover removed");
    assert!(caps_at < run_at);
    assert!(rm_at < run_at);
}

/// What the turn before left may still work in its tree: it is ended by its id first, and
/// the tree goes only when docker says that it is gone. One that is another factory's is
/// not touched. Each doubt starts nothing and leaves the tree.
#[test]
fn a_turn_takes_no_tree_that_a_container_of_the_turn_before_may_work_in() {
    let p = Plan::new("left");
    let at_work = p.tree.join("at-work");
    let other = "/other/work/widget-plan-7\n";
    let not_ours = "tehas plan: the container tehas-plan-7 is not this factory's, since its folder is /other/work/widget-plan-7, and is left alone, not starting a turn";
    let stays = "tehas plan: its container tehas-plan-7 is still there, not starting a turn";
    let mute = "tehas plan: docker did not say whether its container is gone, not starting a turn";
    let cases = [
        ("", "", None, true),
        ("fx/left.of", other, Some(not_ours), false),
        ("fx/left.stays", "", Some(stays), true),
        ("fx/left.mute", "", Some(mute), false),
    ];
    for (file, text, refused, ended) in cases {
        p.plan_reset();
        fs::create_dir_all(&p.tree).unwrap();
        write(&at_work, "");
        write(p.work.join(".tehas-workspaces"), "");
        // Another issue's is nothing to this one.
        p.w.fx("fx/left", "tehas-plan-70\ntehas-work-7\ntehas-plan-7\n");
        if !file.is_empty() {
            p.w.fx(file, text);
        }
        let r = p.plan(&p.turn());
        let calls = p.w.calls(DOCKER_BIN);
        let rms: Vec<&str> = calls.lines().filter(|l| l.starts_with("rm ")).collect();
        let by_id = ["rm -f id-of-tehas-plan-7"];
        assert_eq!(rms, by_id[..usize::from(ended)], "{file}: {}", r.out);
        assert_eq!(p.t().join("calls/tree.at-rm").exists(), ended, "{file}");
        assert_eq!(at_work.exists(), refused.is_some(), "{file}: {}", r.out);
        // A docker that does not answer passes by itself, and the poll tries again.
        let status = match refused {
            None => 0,
            Some(why) if why == mute => 75,
            Some(_) => 78,
        };
        assert_eq!(r.rc, status, "{}", r.out);
        has(&r.out, refused.unwrap_or(""));
        assert_eq!(p.turn_args().is_empty(), refused.is_some(), "{file}");
    }
}

/// A container can outlive its client: the end of the turn ends it by its id before the
/// tree goes, and one that stays keeps the tree for the next turn.
#[test]
fn the_end_of_a_turn_takes_no_tree_that_its_container_may_work_in() {
    for stays in [false, true] {
        let p = Plan::new("left-end");
        let left = "echo tehas-plan-7 >\"$T/fx/left\"\n: >\"$ws/at-work\"\n";
        p.w.fx("fx/live", left);
        if stays {
            p.w.fx("fx/left.stays", "");
        }
        let r = p.plan(&p.turn());
        assert_eq!(r.rc, 0, "{}", r.out);
        has(&p.w.calls(DOCKER_BIN), "rm -f id-of-tehas-plan-7");
        assert!(p.t().join("calls/tree.at-rm").exists());
        let kept = [&p.tree, &p.state].map(|dir| dir.exists());
        assert_eq!(kept, [stays; 2], "{}", r.out);
        let said = "could not remove the workspace";
        assert_eq!(r.out.contains(said), stays, "{}", r.out);
    }
}

/// The turn gets the slice, a cycle's limits and no privileges, the host
/// aliases from the settings, and the slice is read once. The last block
/// runs `tehas work` beside it: what docker is given differs only by the
/// name, the two directories of the turn's own, the cycle's cid file, the
/// cycle's five inputs and its relay, and what is run.
#[test]
fn the_turn_gets_the_slice_and_docker_is_given_what_a_cycle_is_given() {
    let p = Plan::new("slice");
    p.w.minimal(&[
        "TEHAS_CYCLE_RESERVE=1g",
        "PI_ENSEMBLE_HOST_ALIASES=models:192.0.2.9",
    ]);
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    let one = |flag: &str| p.after(flag).join("\n");
    assert_eq!(one("--cgroup-parent"), "tehas.slice");
    assert_eq!(one("--memory"), "2048m");
    assert_eq!(one("--memory-swap"), "2048m");
    assert_eq!(one("--memory-reservation"), "1g");
    assert_eq!(one("--pids-limit"), "4096");
    assert_eq!(one("--cpu-shares"), "1024");
    assert_eq!(one("--cpus"), "15.00");
    let args = p.turn_args();
    assert_eq!(security_line(&args), format!("{SECURITY_OPTS} "));
    assert_eq!(sorted(security_of(&args, "--cap-add")), ["CHOWN", "FOWNER"]);
    assert_eq!(
        security_of(&args, "--security-opt"),
        ["no-new-privileges:true"]
    );
    // One bounded /tmp, as a cycle's container has. The whole line is counted
    // beside security_line, so a second mount outside the block it matches
    // fails, and the equals form docker also accepts counts as a mount too.
    assert_eq!(security_of(&args, "--tmpfs"), [security_tmpfs()]);
    assert_eq!(count_of(&args, "--tmpfs"), 1);
    // The image's entrypoint drops from root with setpriv, which the dropped
    // SETUID and SETGID refuse: the container starts as the host's user.
    assert_eq!(one("--user"), format!("{}:{}", id("-u"), id("-g")));
    lacks(&args.join("\n"), "--cidfile");
    has(&args.join("\n"), "--add-host=models:192.0.2.9");
    p.only_documented_options();

    // The slice is read once: one systemctl call, one docker info.
    assert_eq!(
        p.w.calls(SYSTEMCTL_BIN).trim_end(),
        "show tehas.slice -p FragmentPath -p ActiveState -p MemoryMax"
    );
    assert_eq!(count_lines(&p.w.calls(DOCKER_BIN), "info "), 1);

    // What the image says it supports: every input the container is given.
    let plan_options: Vec<String> = option_words(&p.turn_args(), &image())
        .into_iter()
        .map(|l| {
            l.replace("/ensemble-runs/plan-7:", "/ensemble-runs/issue-7:")
                .replace("widget-plan-7.state", "widget-7.state")
                .replace("widget-plan-7:", "widget-7:")
                .replace(
                    "/state/adapter-session:/run/tehas/adapter",
                    "/state/adapter-cycle:/run/tehas/adapter",
                )
        })
        .collect();
    p.w.fx("caps.json", &work_caps());
    p.w.store_home();
    // The verb the case runs: `console run` with the directory of the verb as
    // its libexec, as bin/ holds them on a host.
    let work_verb = p.t().join("tree/libexec/work");
    let bash = on_path("bash");
    fs::write(
        &work_verb,
        format!(
            "#!{}\nexec \"{}\" run \"$(cd \"${{0%/*}}\" && pwd)\" \"$EUID\" \"{}\" tehas work \"$@\"\n",
            bash.display(),
            p.w.console().display(),
            bash.display()
        ),
    )
    .unwrap();
    fs::set_permissions(
        &work_verb,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    // A stand-in for the token renewer tehas work starts before its
    // container, so no token call is made.
    let renewer = p.w.home.join("libexec/tehas-cycle");
    if !renewer.exists() {
        fs::write(
            &renewer,
            format!(
                "#!{}\necho \"$*\" >>'{}'\n",
                bash.display(),
                p.t().join("renew.calls").display()
            ),
        )
        .unwrap();
        fs::set_permissions(
            &renewer,
            std::os::unix::fs::PermissionsExt::from_mode(0o755),
        )
        .unwrap();
    }
    p.again();
    p.w.env("GH_CYCLE_TOKEN", "cycle-token");
    // The shell case runs the verb with a bare t_run and reads the recorded
    // container line, not the exit: the stubbed store holds no cycle record
    // for #7, so the run ends at 2 after its container ran. The asserts on
    // the arguments the container was given are the contract.
    p.w.sh(&format!("'{}' 7", work_verb.display()));
    let work_options = without_cycle_only(&option_words(&p.turn_args(), &image()));
    assert!(
        !work_options.is_empty(),
        "the work container recorded nothing"
    );
    let work_args = p.turn_args();
    let handoff: Vec<&String> = work_args
        .iter()
        .filter(|a| {
            *a == "PI_ENSEMBLE_HANDOFF_CHANNEL=host"
                || *a == "PI_ENSEMBLE_HANDOFF_TIMEOUT_MS=480000"
                || a.starts_with("PI_ENSEMBLE_CYCLE_DEADLINE=")
                || a.starts_with("PI_ENSEMBLE_VERIFY_CONCURRENCY=")
        })
        .collect();
    assert_eq!(handoff.len(), 4);
    has(&work_args.join("\n"), "--cidfile");
    // The planner's own switch, with its `-e`, is all a turn has more.
    let mut planned = env_names_sorted(&plan_options);
    let own = format!("{PROBE}=0");
    let at = planned.iter().position(|word| *word == own).unwrap();
    planned.drain(at - 1..=at);
    assert_eq!(planned, env_names_sorted(&work_options));
    assert_eq!(
        p.tail(),
        format!(
            "{} {} work-lean 7 --timeout 360 --{} --base main ",
            image(),
            RUNNER,
            "json"
        )
    );
}

// --- The runner's flags -------------------------------------------------------

#[test]
fn a_first_turn_names_its_issue_with_issue_when_the_runner_takes_it() {
    let p = Plan::new("issue-flag");
    p.w.fx("caps.json", CAPS_ISSUE);
    p.runner_keeps("{\"turn\":1}");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.tail(),
        format!(
            "{} {} plan Faster search (issue #7) --start --context {}--issue 7 ",
            image(),
            RUNNER,
            p.with_brief().replace('\n', " ")
        )
    );
}

/// A runner that takes tehas's layout and the approved request: pi-rukas
/// 3.2.0 and later.
const CAPS_LAYOUT: &str =
    "{\"contract\":\"0.14.0\",\"features\":{\"planTurns\":true},\"verbs\":{\"plan\":{\"flags\":[\"--start\",\"--context\",\"--resume\",\"--answer\",\"--confirm\",\"--issue\",\"--template\",\"--original\"]}}}\n";

#[test]
fn a_first_turn_hands_tehas_layout_and_the_approved_request_when_the_runner_takes_both() {
    let p = Plan::new("layout-flags");
    p.w.fx("caps.json", CAPS_LAYOUT);
    p.runner_keeps("{\"turn\":1}");
    // The product tracks files of the names the layout is handed over in:
    // they stay as the product has them.
    let upstream = p.t().join("git/acme/widget");
    fs::create_dir_all(upstream.join(".tehas")).unwrap();
    fs::write(
        upstream.join(".tehas/plan-template.md"),
        "the product's own\n",
    )
    .unwrap();
    fs::write(upstream.join(".tehas/original.md"), "the product's other\n").unwrap();
    git(&upstream, &["add", "-f", "--", ".tehas"]);
    git(
        &upstream,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "commit",
            "-q",
            "-m",
            "own",
        ],
    );
    git(&p.checkout, &["fetch", "-q", "origin"]);
    git(&p.checkout, &["reset", "-q", "--hard", "origin/main"]);
    let body = "Make it fast.  \r\n\r\n```pi-spec v1\n{\"problem\":\"pasted\"}\n```\n\n";
    p.brief(&format!("# Faster search\n\n{body}\n"));
    // The request as the dispatcher writes it beside the brief.
    p.w.fx("brief.md.original", body);
    let words = p.turn();
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    let ws = p.work.join("widget");
    let tail = p.tail();
    let flags = format!(
        "--issue 7 --template {ws}.layout/plan-template.md --original {ws}.layout/original.md ",
        ws = ws.display()
    );
    assert!(tail.ends_with(&flags), "{tail}");
    // Given read-only, from a folder beside the workspace and not in it.
    let given = format!("{}.layout:{}.layout:ro", p.tree.display(), ws.display());
    assert_eq!(
        p.after("-v").iter().filter(|v| **v == given).count(),
        1,
        "{:?}",
        p.after("-v")
    );
    // The planner read the layout this tehas ships and the request byte for
    // byte as it was approved.
    assert_eq!(
        read(p.t().join("calls/template.seen")),
        fs::read_to_string(root().join("lib/plan-template.md")).unwrap()
    );
    assert_eq!(read(p.t().join("calls/original.seen")), body);
    // The product's own files are as it has them, and git sees no change.
    assert_eq!(
        read(p.t().join("calls/tracked-template.seen")),
        "the product's own\n"
    );
    assert_eq!(
        read(p.t().join("calls/tracked-original.seen")),
        "the product's other\n"
    );
    assert_eq!(read(p.t().join("calls/tree.status")), "");
    // The folder goes with the turn.
    assert!(!p.work.join("widget-plan-7.layout").exists());

    // A runner that takes only one of the two gets neither, and no folder.
    p.plan_reset();
    p.w.fx("caps.json", &CAPS_LAYOUT.replace(",\"--original\"", ""));
    p.runner_keeps("{\"turn\":1}");
    let r = p.plan(&words);
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&p.tail(), "--template");
    lacks(&p.tail(), "--original");
    assert!(!p.after("-v").iter().any(|v| v.contains(".layout:")));
    assert_eq!(read(p.t().join("calls/template.seen")), "");
}

#[test]
fn a_first_turn_gives_the_titles_own_type_with_type_when_the_runner_takes_it() {
    let p = Plan::new("type-flag");
    p.w.fx("caps.json", CAPS_TYPE);
    p.runner_keeps("{\"turn\":1}");
    p.brief("# chore: Give the sync captured_logs a bound of its own\n\nBody.\n");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.tail(),
        format!(
            "{} {} plan Give the sync captured_logs a bound of its own --start --context {}--type chore ",
            image(),
            RUNNER,
            p.with_brief().replace('\n', " ")
        )
    );
    // A runner that takes no --type finds chore in the words: the type stays
    // there.
    p.plan_reset();
    p.brief("# chore: Give the sync captured_logs a bound of its own\n\nBody.\n");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.tail(),
        format!(
            "{} {} plan chore: Give the sync captured_logs a bound of its own --start --context {}",
            image(),
            RUNNER,
            p.with_brief().replace('\n', " ")
        )
    );
}

#[test]
fn a_resumed_turn_never_passes_issue_the_session_keeps_it() {
    let p = Plan::new("resume");
    p.first_turn_ran();
    p.w.fx("caps.json", CAPS_ISSUE);
    p.w.fx("answer.md", "yes\n");
    let r = p.plan(&p.resume("answer.md", None));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.tail(),
        format!(
            "{} {} plan --resume abc-123 --answer {}/.tehas/answer.md ",
            image(),
            RUNNER,
            p.work.join("widget").display()
        )
    );
}

// --- The issue's images -------------------------------------------------------

#[test]
fn with_images_on_a_first_turn_fetches_them_into_the_session_and_mounts_a_copy() {
    let p = Plan::new("images-on");
    p.images_on();
    p.net(&format!("{ASSETS}/1111"), PNG);
    p.issue_is(&format!("Look ![shot]({ASSETS}/1111)"), "OWNER");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        jq("[.issue, (.images | map(.file))]", &p.manifest()),
        "[7,[\"image-1.png\"]]"
    );
    assert_eq!(
        p.after("-v")
            .iter()
            .filter(|m| **m == p.images_mount())
            .count(),
        1
    );
    assert_eq!(
        p.passed("PI_ENSEMBLE_EXTRA_IMAGE_DIRS"),
        format!("{}.images", p.work.join("widget").display())
    );
    p.only_documented_options();
    has(
        &posted(&p.w),
        "Tehas gave this planning session 1 image from the issue text.",
    );
    assert!(!p.tree.with_extension("images").exists());

    // A later turn mounts the same images and fetches nothing.
    p.runner_keeps("{\"turn\":1}");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    let _ = fs::remove_file(p.t().join("fx/keeps"));
    p.again();
    let r = p.plan(&p.resume("brief.md", None));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.w.site_calls(tehas_ports::fake::Op::Blueprints(
            tehas_ports::fake::BlueprintsOp::Fetch
        )),
        0,
        "the kept session asks the store for no image again"
    );
    assert_eq!(
        p.after("-v")
            .iter()
            .filter(|m| **m == p.images_mount())
            .count(),
        1
    );
}

#[test]
fn an_image_that_cannot_be_fetched_starts_no_session_and_is_said_on_the_issue() {
    let p = Plan::new("image-gone");
    p.images_on();
    p.issue_is(&format!("Look ![shot]({ASSETS}/9999)"), "OWNER");
    p.net_gone(&format!("{ASSETS}/9999"));
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 4, "{}", r.out);
    assert_eq!(p.containers(), 0);
    has(
        &posted(&p.w),
        &format!(
            "Tehas started no planning session: {ASSETS}/9999 could not be fetched: \
             the site could not be reached."
        ),
    );
    assert!(!p.t().join("keep/images").exists());
    assert!(!p.t().join("out.json").exists());
}

#[test]
fn a_turn_that_stops_before_its_workspace_marks_a_home_with_no_work_directory_as_tehass() {
    let p = Plan::new("work-marked");
    p.images_on();
    p.net_gone(&format!("{ASSETS}/9999"));
    p.issue_is(&format!("Look ![shot]({ASSETS}/9999)"), "OWNER");
    let _ = fs::remove_dir_all(p.w.home.join("work"));
    let keep = format!("{}.keep", p.tree.display());
    let t = p.t();
    let words = vec![
        "7".to_string(),
        "--out".into(),
        t.join("out.json").to_string_lossy().into_owned(),
        "--keep".into(),
        keep.clone(),
        "--brief".into(),
        t.join("brief.md").to_string_lossy().into_owned(),
    ];
    let r = p.plan(&words);
    assert_eq!(r.rc, 4, "{}", r.out);
    assert!(p.w.home.join("work/.tehas-workspaces").is_file());
    let _ = fs::remove_dir_all(&keep);
}

#[test]
fn an_outsiders_issue_gives_its_images_only_when_an_allowed_account_applied_the_plan() {
    let p = Plan::new("outsider");
    for (who, got) in [("alice", "1"), ("mallory", "0")] {
        p.images_on();
        p.net(&format!("{ASSETS}/1111"), PNG);
        p.issue_is(&format!("Look ![shot]({ASSETS}/1111)"), "NONE");
        p.labelled_by("Act::Plan", who);
        let r = p.plan(&p.turn());
        assert_eq!(r.rc, 0, "{who}: {}", r.out);
        assert_eq!(
            jq(".images | length", &p.manifest()),
            got,
            "{who}: {}",
            p.manifest()
        );
    }
}

#[test]
fn an_instance_that_still_sets_descriptions_writes_no_images_file() {
    let p = Plan::new("describe");
    p.images_on();
    p.w.minimal(&["TEHAS_WORK_IMAGES=1", "TEHAS_WORK_DESCRIBE=1"]);
    p.net(&format!("{ASSETS}/1111"), PNG);
    p.issue_is(&format!("Look ![shot]({ASSETS}/1111)"), "OWNER");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        names(&p.t().join("keep/images")),
        ["image-1.png", "manifest.json"]
    );
    assert_eq!(raw(".described", &p.manifest()), "null");
    assert_eq!(
        p.after("-v")
            .iter()
            .filter(|m| m.contains("images"))
            .count(),
        1
    );
    assert_eq!(
        p.after("-v")
            .iter()
            .filter(|m| **m == p.images_mount())
            .count(),
        1
    );
    p.env_names_are(&["PI_ENSEMBLE_EXTRA_IMAGE_DIRS", "PI_ENSEMBLE_PLAN_ISSUE"]);
    p.only_documented_options();
}

#[test]
fn an_image_the_sandbox_image_does_not_read_is_said_as_fetched_and_not_shown() {
    let p = Plan::new("image-blind");
    p.images_on();
    p.reads_image("0");
    p.net(&format!("{ASSETS}/1111"), PNG);
    p.issue_is(&format!("Look ![shot]({ASSETS}/1111)"), "OWNER");
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.after("-v")
            .iter()
            .filter(|m| **m == p.images_mount())
            .count(),
        1
    );
    let comments = posted(&p.w);
    lacks(&comments, "Tehas gave this planning session");
    has(
        &comments,
        "Tehas fetched 1 image from the issue text and mounted it read-only in the container of this planning session. The pi-rukas in the sandbox image does not read them, so no agent was shown one.",
    );
}

#[test]
fn with_images_off_nothing_is_fetched_or_mounted_and_no_line_names_a_missing_directory() {
    let p = Plan::new("images-off");
    p.plan_reset();
    p.w.minimal(&["PI_ENSEMBLE_EXTRA_IMAGE_DIRS=/elsewhere"]);
    p.w.site_beside_gh();
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.w.site_calls(tehas_ports::fake::Op::Blueprints(
            tehas_ports::fake::BlueprintsOp::Fetch
        )),
        0,
        "with images off the site is asked for no file"
    );
    // No images mount at all. The case's directory is named
    // plan-images-off, so the filter reads the mount's own name: no line
    // holds `.images`, which only an images mount's source carries.
    assert_eq!(
        p.after("-v")
            .iter()
            .filter(|m| m.contains(".images"))
            .count(),
        0
    );
    assert_eq!(p.passed_count("PI_ENSEMBLE_EXTRA_IMAGE_DIRS"), 0);
    let env = p.after("-e").join("\n");
    lacks(&env, "/elsewhere");
    lacks(&p.w.calls(DOCKER_BIN), "/elsewhere");
}

#[test]
fn with_images_off_a_replys_links_are_not_fetched_and_the_turn_is_not_told_the_issue() {
    let p = Plan::new("off-reply");
    p.plan_reset();
    p.runner_keeps("{\"turn\":1}");
    p.w.minimal(&["PI_ENSEMBLE_PLAN_ISSUE=99"]);
    p.net(&format!("{ASSETS}/2222"), JPG);
    p.reply_is(&format!("Like this ![b]({ASSETS}/2222)"));
    p.w.site_beside_gh();
    let r = p.plan(&p.resume("answer.md", Some("4003")));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.w.site_calls(tehas_ports::fake::Op::Blueprints(
            tehas_ports::fake::BlueprintsOp::Fetch
        )),
        0,
        "with images off the links of a reply fetch nothing"
    );
    assert_eq!(p.passed_count("PI_ENSEMBLE_PLAN_ISSUE"), 0);
    assert_eq!(
        p.after("-v")
            .iter()
            .filter(|m| m.contains(".images"))
            .count(),
        0
    );
}

// --- A reply's attachments ----------------------------------------------------

/// A reply with a link adds its image to the session, numbered on, the
/// answer sent to the agent names the new file, and the turn is told the
/// issue with no other mount or variable than a first turn has.
#[test]
fn a_reply_with_a_link_adds_its_image_to_the_session_and_the_turn_sees_it() {
    let p = Plan::new("reply-link");
    p.first_turn();
    p.net(&format!("{ASSETS}/2222"), JPG);
    p.reply_is(&format!(
        "Like this ![b]({ASSETS}/2222), not like ![shot]({ASSETS}/1111), and see https://example.com/x.png"
    ));
    let r = p.plan(&p.resume("answer.md", Some("4003")));
    assert_eq!(r.rc, 0, "{}", r.out);
    let t = p.t();
    assert_eq!(
        jq(".images | map([.file, .link, .source])", &p.manifest()),
        format!(
            "[[\"image-1.png\",\"{ASSETS}/1111\",\"body\"],[\"image-2.jpg\",\"{ASSETS}/2222\",\"answer:4003\"]]"
        )
    );
    // The reply's one new link came down over the console socket, by the
    // id the site answered for it: the record of the run's site is the
    // truth the observation reads now, not a curl that stands no more.
    assert_eq!(
        p.w.site_calls(tehas_ports::fake::Op::Blueprints(
            tehas_ports::fake::BlueprintsOp::Fetch
        )),
        1,
        "the reply's new link was fetched once over the sockets"
    );
    assert_eq!(
        jq(".images | map(.file)", &read(t.join("calls/manifest.seen"))),
        "[\"image-1.png\",\"image-2.jpg\"]"
    );
    assert_eq!(
        names(&t.join("keep/images")),
        ["image-1.png", "image-2.jpg", "manifest.json"]
    );

    // The answer sent to the agent names the new file.
    let answer = read(t.join("calls/answer.seen"));
    has(&answer, "Like this");
    has(&answer, &format!("- image-2.jpg, from {ASSETS}/2222"));

    // The turn is told the issue, and gets no other mount or variable than a
    // first turn has.
    assert_eq!(p.passed("PI_ENSEMBLE_PLAN_ISSUE"), "7");
    assert_eq!(
        p.after("-v")
            .iter()
            .filter(|m| **m == p.images_mount())
            .count(),
        1
    );
    p.env_names_are(&["PI_ENSEMBLE_EXTRA_IMAGE_DIRS", "PI_ENSEMBLE_PLAN_ISSUE"]);
    p.only_documented_options();
}

#[test]
fn a_reply_over_the_limits_leaves_the_link_out_and_says_so_on_the_issue() {
    let p = Plan::new("reply-limits");
    p.first_turn();
    for i in 2..=9 {
        p.net(&format!("{ASSETS}/000{i}"), PNG);
    }
    p.reply_is(
        &(2..=9)
            .map(|i| format!("![x]({ASSETS}/000{i}) "))
            .collect::<String>(),
    );
    let r = p.plan(&p.resume("answer.md", Some("4003")));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        jq(".images | length", &p.manifest()),
        "8",
        "{}",
        p.manifest()
    );
    assert_eq!(
        jq(".leftOut | map([.link, .reason, .source])", &p.manifest()),
        format!("[[\"{ASSETS}/0009\",\"More than 8 images.\",\"answer:4003\"]]")
    );
    has(
        &posted(&p.w),
        &format!("Tehas left out of your reply:\n- {ASSETS}/0009: More than 8 images."),
    );
}

/// The bot says what it left out of a reply, so a reply that links nothing
/// earns no note, and neither does one that links a file the session has.
#[test]
fn a_reply_with_nothing_left_out_is_told_nothing() {
    let p = Plan::new("reply-plain");
    p.first_turn();
    let wrote = p.w.site_world().wrote().len();
    for reply in [
        "Yes, the second one.".to_string(),
        format!("As in ![shot]({ASSETS}/1111)"),
    ] {
        p.reply_is(&reply);
        let r = p.plan(&p.resume("answer.md", Some("4003")));
        assert_eq!(r.rc, 0, "{}", r.out);
        lacks(&posted(&p.w), "left out");
        assert_eq!(p.w.site_world().wrote().len(), wrote, "{reply}");
    }
}

/// With no attachment checker, a reply that links nothing runs its turn and
/// a reply that links a file runs none and says no host path.
#[test]
fn with_no_attachment_checker_only_a_reply_that_links_a_file_is_refused() {
    let p = Plan::new("no-checker");
    p.first_turn();
    let attach = p.w.home.join("libexec/attach");
    let away = p.t().join("attach.away");
    fs::rename(&attach, &away).unwrap();
    p.reply_is("No link, only https://example.com/x.png");
    let wrote = p.w.site_world().wrote().len();
    let r = p.plan(&p.resume("answer.md", Some("4003")));
    assert_eq!(r.rc, 0, "{}", r.out);
    has(&read(p.t().join("calls/answer.seen")), "No link");
    // A reply that links nothing earns no note: the site took no write.
    assert_eq!(p.w.site_world().wrote().len(), wrote);

    p.reply_is(&format!("![b]({ASSETS}/2222)"));
    // The site holds that file as the issue's: its list is what stops the
    // turn, not the shape of the reply.
    assert!(p.w.site_world().list_file(
        &tehas_ports::TicketKey::Number(std::num::NonZeroU64::new(7).unwrap()),
        &format!("{ASSETS}/2222")
    ));
    let r = p.plan(&p.resume("answer.md", Some("4003")));
    assert_eq!(r.rc, 4, "{}", r.out);
    let comments = posted(&p.w);
    has(
        &comments,
        "the issue's files could not be checked (the attachment checker is not installed)",
    );
    lacks(&comments, &p.t().display().to_string());
    fs::rename(&away, &attach).unwrap();
}

#[test]
fn a_replys_link_that_cannot_be_fetched_runs_no_turn_and_leaves_the_sessions_images() {
    let p = Plan::new("reply-gone");
    p.first_turn();
    let before = p.manifest();
    p.reply_is(&format!("![b]({ASSETS}/9999)"));
    p.net_gone(&format!("{ASSETS}/9999"));
    let t = p.t();
    let r = p.plan(&p.resume("answer.md", Some("4003")));
    assert_eq!(r.rc, 4, "{}", r.out);
    assert_eq!(p.containers(), 0);
    assert_eq!(p.manifest(), before);
    let mut keep: Vec<String> = names(&t.join("keep"));
    keep.sort();
    assert_eq!(
        keep,
        ["brief.md", "commit", "exit", "images", "plan-sessions"]
    );
    has(
        &posted(&p.w),
        &format!(
            "Tehas ran no planning turn: {ASSETS}/9999 could not be fetched: \
             the site could not be reached."
        ),
    );
}

#[test]
fn without_comment_a_replys_links_are_not_read() {
    let p = Plan::new("reply-no-comment");
    p.first_turn();
    p.net(&format!("{ASSETS}/2222"), JPG);
    p.reply_is(&format!("![b]({ASSETS}/2222)"));
    let r = p.plan(&p.resume("answer.md", None));
    assert_eq!(r.rc, 0, "{}", r.out);
    assert_eq!(
        p.w.site_calls(tehas_ports::fake::Op::Blueprints(
            tehas_ports::fake::BlueprintsOp::Fetch
        )),
        0,
        "without the comment the links of a reply fetch nothing"
    );
}

#[test]
fn comment_where_it_does_not_belong_is_refused() {
    let p = Plan::new("comment-bad");
    let brief = p.t().join("brief.md").to_string_lossy().into_owned();
    for bad in [
        vec![
            "--brief".to_string(),
            brief.clone(),
            "--comment".into(),
            "4003".into(),
        ],
        vec![
            "--session".to_string(),
            "abc-123".into(),
            "--answer".into(),
            brief.clone(),
            "--comment".into(),
            "12a".into(),
        ],
    ] {
        p.plan_reset();
        let mut words = vec![
            "7".to_string(),
            "--out".into(),
            p.t().join("out.json").to_string_lossy().into_owned(),
            "--keep".into(),
            p.t().join("keep").to_string_lossy().into_owned(),
        ];
        words.extend(bad.clone());
        let r = p.plan(&words);
        assert_eq!(r.rc, 64, "{bad:?}: {}", r.out);
    }
}

/// The stone of the lenders' move (tehas-app/tehas-factory#5237): a
/// planning turn starts from the command's own main over the test world,
/// and the session's token for its container arrives through the token
/// command alone, over the credential port: the law's fake host answers
/// the mint, the session's folder is kept under the upstream mark, the
/// other kept folders stand untouched, no token of the load stands in any
/// child, and no in-process mint road is reached, so no ask of GitHub
/// goes out.
#[test]
fn the_turn_s_session_token_arrives_through_the_token_command_over_the_port() {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;
    use tehas_adapter_api::credential::{self as cred, Args, CredentialHost, Method};
    use tehas_adapter_api::frame::Item;
    use tehas_adapter_api::lend::Desk;
    use tehas_adapter_api::sockets::Socket;
    use tehas_ports::{At, Minted, Outcome, ProjectId, ProjectName, Scope, Secret, Token};

    /// The fake host's credential desk: it records the scope of every
    /// mint the token command asks and answers with a token of the law,
    /// for the instance's repository (tehas-app/tehas-factory#5638).
    struct Stone {
        asked: Mutex<Vec<Option<Scope>>>,
    }

    impl CredentialHost for Stone {
        fn credential(
            &self,
            _socket: Socket,
            method: Method,
            args: &Args,
            _for_project: Option<&str>,
            _at: Option<At>,
            _desk: &Desk,
        ) -> Result<Item, Outcome> {
            if method != Method::Mint {
                return Err(Outcome::Forbidden);
            }
            self.asked.lock().unwrap().push(args.scope);
            cred::end_mint(&Minted::new(
                Token::new(
                    Secret::new("ghs_stone_session"),
                    At::new(tehas_core::time::now() + 3600),
                ),
                args.scope.unwrap_or(Scope::Unknown),
                ProjectName::new("acme/widget"),
                ProjectId::new("1"),
            ))
            .ok_or(Outcome::Forbidden)
        }
    }

    let p = Plan::new("stone-token");
    p.runner_keeps("{\"turn\":1}");
    // The fake host beside a short socket directory of its own.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let dir = loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("stone-{n}"));
        match std::os::unix::fs::DirBuilderExt::mode(&mut std::fs::DirBuilder::new(), 0o700)
            .create(&d)
        {
            Ok(()) => break d,
            Err(_) if d.exists() => continue,
            Err(e) => panic!("the socket directory: {e}"),
        }
    };
    let stone = std::sync::Arc::new(Stone {
        asked: Mutex::new(Vec::new()),
    });
    for (socket, listener) in tehas_adapter_api::sockets::bind(&dir)
        .expect("the host binds")
        .into_bound()
    {
        let stone = stone.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { return };
                let world = tehas_ports::fake::World::new();
                let site = tehas_ports::fake::FakeSite::new(&world);
                let desk = Desk::new(std::time::Duration::from_secs(540));
                tehas_adapter_api::serve::answer_credentials(
                    stream,
                    socket,
                    &site,
                    &desk,
                    None,
                    Some(stone.as_ref()),
                );
            }
        });
    }
    // The instance names the upstream, and the ask runs over the port.
    p.w.minimal(&[
        "TEHAS_ADAPTER_UPSTREAM=https://adapter.example.org",
        "TEHAS_ADAPTER_UPSTREAM_SPKI=00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff",
        "TEHAS_ADAPTER_UPSTREAM_CERT=/home/u/tehas/adapter.crt",
        "TEHAS_ADAPTER_UPSTREAM_CERT_KEY=/home/u/tehas/adapter.key",
    ]);
    p.w.env_always("TEHAS_ADAPTER_SOCK_DIR", &dir.to_string_lossy());
    p.w.env_always("TEHAS_ADAPTER_RENEW_EVERY", "3600");
    // The ask stands witnessed: the road asks the console it is given,
    // so the law wraps that console with its own record.
    let t = p.t().display().to_string();
    p.w.stub(
        "console-token",
        &format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >>\"{t}/calls/console-token\"\nexec \"$TEHAS_CONSOLE\" \"$@\"\n"
        ),
    );
    p.w.env_always(
        "TEHAS_CONSOLE_CMD",
        &p.t().join("bin/console-token").to_string_lossy(),
    );
    let r = p.plan(&p.turn());
    assert_eq!(r.rc, 0, "{}", r.out);
    let _ = fs::remove_dir_all(&dir);
    // The token command ran, once, for the session's row alone.
    assert_eq!(
        p.w.calls("console-token").trim(),
        "tehasbot adapter-token --session",
        "the road asked the token command, and its session row alone"
    );
    // The fake desk saw one mint of the session's scope, the writable
    // table.
    assert_eq!(
        *stone.asked.lock().unwrap(),
        vec![Some(Scope::Session)],
        "the port saw the session's mint alone"
    );
    // The session's folder was kept by the command, under the upstream
    // mark, and the other folders stand as the world planted them.
    let session = p.w.at().token_dir(tehas_core::home::TokenDir::Session);
    assert_eq!(
        fs::read_to_string(session.join("token")).unwrap().trim(),
        "ghs_stone_session",
        "the command kept the minted token in the session's folder"
    );
    assert!(
        session.join("token.upstream").exists(),
        "the kept token carries the upstream's mark"
    );
    for (dir, token) in [
        (tehas_core::home::TokenDir::Cycle, "ghs_cycle"),
        (tehas_core::home::TokenDir::App, "ghs_app"),
    ] {
        let kept = p.w.at().token_dir(dir).join("token");
        assert_eq!(
            fs::read_to_string(&kept).unwrap().trim(),
            token,
            "the kept folders stay apart: the mint touched {}",
            kept.display()
        );
    }
    // No token of the load stands in any child of the turn.
    let env = fs::read_to_string(p.t().join("calls/docker.env")).unwrap_or_default();
    assert!(!env.is_empty(), "the clients recorded their environment");
    for line in env.lines() {
        assert_eq!(line, "GH_TOKEN=none", "a child was given the load token");
    }
    // No in-process mint road was reached: no ask of GitHub went out.
    assert_eq!(p.w.calls("curl"), "", "a mint road was reached");
}
