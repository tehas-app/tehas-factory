//! A factory that stands alone, run as a host runs it: the real programs,
//! started from the copy `tehas-cycle` makes of the install, no console named
//! in the environment, the tokens kept in the home, and a site that refuses
//! what GitHub would refuse (work/strict.rs).

mod work;

use std::fs;
use std::path::Path;
use tehas_core::home::{Home, Live};
use tehas_core::testing::{copy_exe, install_gh_shim, link_exe};
use tehas_ports::Write;
use work::{has, lacks, Run, World, A, PNG};

/// The install in the home, and issue 7 ready, with an image in its text.
fn installed(name: &str) -> World {
    let w = World::new(name);
    w.images_on(&[]);
    w.writes_to_site();
    w.net(&format!("{A}/1111"), PNG);
    w.issue_is(&format!("Words ![shot]({A}/1111)"), "", "");
    w.ready_marked("alice");
    w.site_is_strict();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for d in ["bin", "lib"] {
        fs::create_dir_all(w.home.join(d)).unwrap();
        for e in fs::read_dir(root.join(d)).unwrap() {
            let e = e.unwrap();
            copy_exe(e.path(), w.home.join(d).join(e.file_name())).unwrap();
        }
    }
    let libexec = w.home.join("libexec");
    link_exe(w.path("console-bin"), libexec.join("console")).unwrap();
    link_exe(
        env!("CARGO_BIN_EXE_tehas-cycle"),
        libexec.join("tehas-cycle"),
    )
    .unwrap();
    install_gh_shim(&w.home).unwrap();
    // The environment alone names the instance, as ~/.config/tehas/env may:
    // no file under the person's home does.
    assert!(!w.path("home/.config/tehas").exists());
    w
}

/// `tehas-cycle <words>` of the home, with no console named.
fn start(w: &World, words: &str) -> Run {
    let cycle = w.home.join("libexec/tehas-cycle");
    let r = w.sh(&format!(
        "unset TEHAS_CONSOLE TEHAS_CONSOLE_CMD; {} {words}",
        cycle.display()
    ));
    has(&r.out, "runs from ");
    lacks(&r.out, "carries no token");
    lacks(&r.out, "ghs_");
    r
}

#[test]
fn a_cycle_with_an_image_labels_comments_and_leaves_the_board_fresh() {
    let w = installed("copy-cycle");
    let r = start(&w, "run 7");
    // The checker fetched the image through the home's real token command.
    let logs = w.sh("tail -n 40 $TEHAS_HOME/logs/*").out;
    let said = format!("{}\n{}\n{logs}", r.out, w.notes());
    has(&said, "Tehas gave this cycle 1 image from the issue text.");
    assert!(!w.cycle_args().is_empty(), "no container ran: {}", r.out);
    let wrote = w.site_wrote();
    assert!(
        wrote.iter().any(|w| matches!(w, Write::Mark { .. })),
        "{wrote:?}\n{}",
        r.out
    );
    assert!(!w.notes().is_empty(), "{wrote:?}\n{}", r.out);
    // The status run at the cycle's end read every list.
    lacks(&r.out, "stale");
    let live = Home::new(&w.home).live(Live::Status);
    let status = fs::read_to_string(live).expect("the status was written");
    has(&status, "\"queued\"");
    // Nothing the container was started with holds a token.
    lacks(&w.cycle_args().join("\n"), "ghs_");
}

/// The checker is started with the environment a cycle and a planning turn
/// close for it, where a file under the person's home names another instance.
/// The token it needs is made anew, by the App of the instance it runs for.
#[test]
fn the_checkers_token_is_made_by_the_app_of_the_instance_it_runs_for() {
    let w = installed("copy-app");
    w.images_on(&["TEHAS_ADAPTER_APP_ID=4711"]);
    w.fs(
        "other/instance.env",
        "TEHAS_REPO=acme/widget\nTEHAS_ADAPTER_APP_ID=42\nTEHAS_ALLOWED_LABELERS=alice\n\
         PI_ENSEMBLE_SUBAGENT_MODEL=m\nPI_ENSEMBLE_SUBAGENT_PROVIDER=p\n",
    );
    let other = format!("{}\n", w.path("other").display());
    w.fs("home/.config/tehas/instance-dir", other);
    w.fs("home/.config/tehas/adapter-app.pem", "a key\n");
    let kept = Home::new(&w.home).token_dir(tehas_core::home::TokenDir::App);
    fs::remove_file(kept.join("token")).unwrap();
    fs::write(kept.join("installation"), "acme 11\n").unwrap();
    // The closed environment names no `$T`, so the stubs hold their paths.
    let signed = w.path("signed").display().to_string();
    w.stub(
        "openssl",
        &format!("#!/bin/bash\ncat >>'{signed}'\necho >>'{signed}'\nprintf signature\n"),
    );
    w.stub(
        "curl",
        "#!/bin/bash\ncat >/dev/null\ncase \"$*\" in *access_tokens*) \
         printf '{\"token\":\"ghs_app\",\"expires_at\":\"%s\"}' \
         \"$(date -u -d '+1 hour' +%FT%TZ)\" ;; *) exit 22 ;; esac\n",
    );
    let names: Vec<&str> = tehas_core::attach_env::NAMES
        .iter()
        .map(|(name, _)| *name)
        .collect();
    let attach = w.home.join("libexec/attach");
    let r = w.sh(&format!(
        "set --; for n in {}; do v=$(printenv $n) && set -- \"$@\" \"$n=$v\"; done; \
         env -i \"$@\" '{a}' issue 7 '{}' --approved approved --record '' \
         --repo acme/widget --attach '{a}' --images 1 </dev/null",
        names.join(" "),
        w.path("given").display(),
        a = attach.display()
    ));
    assert_eq!(r.rc, 0, "{}", r.out);
    lacks(&r.out, "carries no token");
    let claims = w.sh(&format!(
        "cut -d. -f2 '{signed}' | tr '_-' '/+' | while read -r c; do \
         for end in '' = ==; do printf %s \"$c$end\" | base64 -d 2>/dev/null && break; done; \
         echo; done"
    ));
    has(&claims.out, r#""iss":"4711""#);
    lacks(&claims.out, r#""iss":"42""#);
    assert!(w.path("given/image-1.png").exists(), "{}", r.out);
}

/// A row that may not write is refused its writes: the guard of the test
/// above holds.
#[test]
fn a_cycle_whose_token_may_not_write_issues_changes_no_label() {
    let w = installed("copy-forbidden");
    let home = Home::new(&w.home);
    let kept = |dir| home.token_dir(dir).join("token");
    use tehas_core::home::TokenDir;
    fs::copy(kept(TokenDir::Cycle), kept(TokenDir::App)).unwrap();
    let r = start(&w, "run 7");
    assert!(w.site_wrote().is_empty(), "{}", r.out);
    has(&r.out, "this actor may not do this");
}

#[test]
fn a_planning_turn_updates_the_issue_and_files_its_plan() {
    let w = installed("copy-plan");
    let session = "3f2a9c1e-0000-4000-8000-000000000001";
    let body = format!(
        "## Spec\n\nCount them.\n\n<!-- pi-rukas:provenance v1 plan-session={session} -->\n"
    );
    let draft = serde_json::json!({"title": "Count the parts", "spec": "Count them.",
                                   "shown": {"title": "Count the parts", "body": body}});
    w.fs("keep/draft.json", draft.to_string());
    w.fs("keep/exit", "12\n");
    let turn = |choice: &str| {
        w.fs("answer.md", format!("alice chose: {choice}\n"));
        let at = |name: &str| w.path(name).display().to_string();
        let r = start(
            &w,
            &format!(
                "pin plan 7 plan 7 --out '{}' --keep '{}' --session {session} --answer '{}'",
                at("out.json"),
                at("keep"),
                at("answer.md")
            ),
        );
        assert_eq!(r.rc, 0, "{}", r.out);
        w.read("out.json")
    };
    has(&turn("Update this issue"), "\"update\"");
    has(&turn("File as a new issue"), "\"filed\"");
    let filed = |w: &&Write| matches!(w, Write::OpenBlueprint(_));
    assert_eq!(w.site_wrote().iter().filter(filed).count(), 1);
}
