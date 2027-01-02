//! The images an issue links, fetched by tehas work for the cycle, and their
//! descriptions.

mod work;

use std::fs;
use std::path::Path;
use tehas_core::testing::DOCKER_BIN;
use tehas_ports::fake::{BlueprintsOp, Fault, Op, TicketsOp};
use work::{
    count_of, has, lacks, security_of, unknown_options, World, A, DOCKER_OPTS, F, GIF, JPG, PNG,
    RUNNER, WANT, WEBP,
};

fn world(name: &str) -> World {
    curled(World::new(name))
}

/// `w` with what a world of these laws holds besides its own.
fn curled(w: World) -> World {
    // The home keeps no shim of gh: the reads answer on the served site. A
    // run that still asked gh would reach the denied recorder of the PATH and
    // fail by name.
    // What the curl stub hands out for the files the fetch asks.
    w.stub_curl();
    w
}

fn sorted(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v
}

/// The names of `NAME=value` words.
fn names(words: Vec<String>) -> Vec<String> {
    words
        .into_iter()
        .map(|e| e.split_once('=').map_or(e.clone(), |(n, _)| n.to_string()))
        .collect()
}

fn lines(text: &str) -> Vec<String> {
    text.lines().map(String::from).collect()
}

/// The mounts of a cycle given nothing, and these besides.
fn mounts(w: &World, more: &[String]) -> Vec<String> {
    let mut v = lines(&w.mounts_off());
    v.extend_from_slice(more);
    sorted(v)
}

/// The variables of a cycle, by name, and these besides.
fn want(more: &[&str]) -> Vec<String> {
    let mut v = lines(WANT);
    v.extend(more.iter().map(|s| s.to_string()));
    sorted(v)
}

fn images_mount(w: &World) -> String {
    format!("{}:{}.images:ro", w.imgs.display(), w.inside.display())
}

fn images_var(w: &World) -> String {
    format!("PI_ENSEMBLE_EXTRA_IMAGE_DIRS={}.images", w.inside.display())
}

/// The `-e` words of the cycle that name the images' variable.
fn image_vars(w: &World) -> Vec<String> {
    w.after("-e")
        .into_iter()
        .filter(|e| e.starts_with("PI_ENSEMBLE_EXTRA_IMAGE_DIRS"))
        .collect()
}

/// The entries under `dir` as `find . -mindepth 1` names them, sorted.
fn found(dir: &Path) -> String {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        for e in fs::read_dir(dir).unwrap().flatten() {
            let n = format!("{rel}/{}", e.file_name().to_string_lossy());
            if e.path().is_dir() {
                walk(&e.path(), &n, out);
            }
            out.push(n);
        }
    }
    let mut out = vec![];
    walk(dir, ".", &mut out);
    out.sort();
    out.iter().map(|n| format!("{n} ")).collect()
}

fn docker_runs(w: &World) -> usize {
    fs::read_dir(w.path("calls"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("docker.args."))
        .count()
}

/// Every word of every docker run, one per line.
fn all_docker_args(w: &World) -> String {
    let mut s = String::new();
    for e in fs::read_dir(w.path("calls")).unwrap().flatten() {
        if e.file_name().to_string_lossy().starts_with("docker.args.") {
            s.push_str(&fs::read_to_string(e.path()).unwrap());
        }
    }
    s
}

fn cycle_line(w: &World) -> String {
    w.cycle_args().join(" ")
}

/// The options the cycle's docker run may carry.
fn no_unknown_options(w: &World) {
    let valued = format!("--name {DOCKER_OPTS} --user --cidfile -w -v -e");
    assert_eq!(
        unknown_options(&w.cycle_args(), &w.image, &valued, "--rm -i --init"),
        Vec::<String>::new()
    );
    assert_eq!(count_of(&w.cycle_args(), "--tmpfs"), 1);
}

#[test]
fn with_images_off_github_is_not_asked_nothing_is_fetched_and_no_directory_is_made() {
    let w = world("images-off");
    w.images_on(&[]);
    w.minimal(&[]);
    w.issue_is(&format!("![shot]({A}/1111)"), "", "");
    w.net(&format!("{A}/1111"), PNG);
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(w.calls("curl"), "");
    assert!(!w.imgs.exists());
    assert_eq!(sorted(w.after("-v")), mounts(&w, &[]));
    assert_eq!(sorted(names(w.after("-e"))), want(&[]));
}

#[test]
fn a_setting_that_is_not_0_or_1_starts_nothing_and_asks_nobody() {
    let w = world("images-bad");
    w.images_on(&[]);
    w.minimal(&["TEHAS_WORK_IMAGES=yes"]);
    let r = w.work7();
    assert_eq!(r.rc, 78, "{}", r.out);
    assert_eq!(format!("{}{}", w.calls("curl"), w.calls(DOCKER_BIN)), "");
    assert!(!w.home.join("work").exists());
}

/// A start with images on, of an issue that links each kind GitHub keeps and
/// some it does not. The issue is read on the site and the start's notes go
/// to it, as on a served host.
fn many(name: &str) -> World {
    let w = world(name);
    w.images_on(&[]);
    w.net(&format!("{A}/1111"), PNG);
    w.net(&format!("{F}/21/side.JPG"), JPG);
    w.net(
        &format!("{A}/2222"),
        r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#,
    );
    w.net(&format!("{F}/24/drawing.svg"), "<svg/>");
    w.net(&format!("{A}/3333"), GIF);
    w.net("https://user-images.githubusercontent.com/9/old.webp", WEBP);
    w.issue_is(
        &format!(
            "Look: ![shot]({A}/1111) and again ![shot]({A}/1111)
[side.JPG]({F}/21/side.JPG) [all.zip]({F}/23/all.zip) [drawing.svg]({F}/24/drawing.svg)
<img src=\"{A}/2222\"> ![anim]({A}/3333) https://user-images.githubusercontent.com/9/old.webp
and https://example.com/not-ours.png"
        ),
        "",
        "",
    );
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    w
}

#[test]
fn with_images_on_the_cycle_gets_one_more_mount_read_only_and_one_more_variable() {
    let w = many("images-on");
    assert_eq!(sorted(w.after("-v")), mounts(&w, &[images_mount(&w)]));
    assert_eq!(
        sorted(names(w.after("-e"))),
        want(&["PI_ENSEMBLE_EXTRA_IMAGE_DIRS"])
    );
    assert_eq!(image_vars(&w), vec![images_var(&w)]);
    no_unknown_options(&w);
}

#[test]
fn the_push_checks_container_is_given_no_image_and_not_the_variable() {
    let w = many("images-push-check");
    let pre = w.preflight_args();
    assert_eq!(
        w.of_the_clone(security_of(&pre, "-v")),
        vec![
            format!("{}:{}", w.ws.display(), w.inside.display()),
            format!(
                "{}:/run/tehas/adapter:ro",
                tehas_core::home::Home::new(&w.home)
                    .token_dir(tehas_core::home::TokenDir::Cycle)
                    .display()
            ),
        ]
    );
    assert_eq!(sorted(names(security_of(&pre, "-e"))), want(&["HOME"]));
}

#[test]
fn nothing_is_made_on_the_host_at_the_images_path_inside_the_container() {
    let w = many("images-inside");
    let mut p = w.inside.clone().into_os_string();
    p.push(".images");
    assert!(!Path::new(&p).exists());
}

#[test]
fn png_jpg_gif_and_webp_are_taken_in_the_order_written_under_names_of_tehass_own() {
    let w = many("images-order");
    assert_eq!(
        found(&w.imgs),
        "./image-1.png ./image-2.jpg ./image-3.gif ./image-4.webp ./manifest.json "
    );
    assert_eq!(w.manifest(".issue"), "7");
    assert_eq!(
        w.manifest(".images | map([.file, .link, .type, .bytes])"),
        format!(
            "[[\"image-1.png\",\"{A}/1111\",\"image/png\",15],[\"image-2.jpg\",\"{F}/21/side.JPG\",\"image/jpeg\",11],[\"image-3.gif\",\"{A}/3333\",\"image/gif\",13],[\"image-4.webp\",\"https://user-images.githubusercontent.com/9/old.webp\",\"image/webp\",16]]"
        )
    );
    assert_eq!(fs::read(w.imgs.join("image-1.png")).unwrap(), PNG);
}

#[test]
fn another_type_is_left_out_and_said_and_one_known_by_its_name_is_not_fetched() {
    let w = many("images-left-out");
    assert_eq!(
        w.manifest(".leftOut | map([.link, .reason])"),
        format!(
            "[[\"{F}/23/all.zip\",\"Not a png, jpg, webp or gif image.\"],[\"{F}/24/drawing.svg\",\"Not a png, jpg, webp or gif image.\"],[\"{A}/2222\",\"Not a png, jpg, webp or gif image.\"]]"
        )
    );
    let curl = w.calls("curl");
    lacks(&curl, "all.zip");
    lacks(&curl, "drawing.svg");
    lacks(&curl, "example.com");
}

/// On the served path the start holds no app token: the fetch runs with
/// none and a named limit, and it crosses the console socket now, not a
/// curl of its own (cycle/src/main.rs, `served`). What the start still
/// holds to is that no token of any kind rides the fetch, nothing on the
/// roads the run can see names one; the going of a token on standard input
/// is the fetch's own law (attach, the token and github.com alone).
#[test]
fn no_token_rides_the_image_fetch_of_a_served_start() {
    let w = many("images-token");
    // The fetch went over the sockets: the five files the issue links that
    // the checker could not know by name were each asked of the site by
    // the id the site gave for its link.
    assert_eq!(
        w.site_calls(Op::Blueprints(BlueprintsOp::Fetch)),
        5,
        "the image fetches crossed the console socket"
    );
    // The claim the curl days wrote stands: no token rides the fetch. No
    // curl call the host can see names one, and none rode a header.
    lacks(&w.calls("curl"), "ghs_app");
    lacks(&w.calls("curl"), "ghs_cycle");
    lacks(&w.calls("curl-headers"), "Authorization");
}

#[test]
fn the_issue_is_told_how_many_images_the_cycle_was_given_and_what_was_left_out() {
    let w = many("images-told");
    has(
        &w.notes(),
        "Tehas gave this cycle 4 images from the issue text.",
    );
    has(
        &w.notes(),
        &format!("- {F}/23/all.zip: Not a png, jpg, webp or gif image."),
    );
}

#[test]
fn the_limit_counts_all_images_together_each_fetch_may_take_what_is_left() {
    let w = many("images-limit");
    // The same ladder the curl --max-filesize flags once carried, read
    // where the cap now stands: each fetch is asked over the socket with
    // the `most` the limit leaves, the taken bytes spend it and an unknown
    // left out leaves its turn whole.
    assert_eq!(
        w.site_fetch_caps(),
        vec![10_485_760, 10_485_745, 10_485_734, 10_485_734, 10_485_721],
    );
}

/// A start with images on of an issue that links one png. The issue is read
/// on the site and the start's notes go to it, as on a served host.
fn one_png(w: &World, assoc: &str) {
    w.net(&format!("{A}/1111"), PNG);
    w.issue_is(&format!("![shot]({A}/1111)"), assoc, "");
    w.writes_to_site();
}

#[test]
fn an_image_the_sandbox_image_does_not_read_is_said_as_fetched_and_not_shown_and_still_mounted() {
    let w = world("images-not-read");
    w.images_on(&[]);
    w.reads_image("0");
    one_png(&w, "");
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert!(w.after("-v").contains(&images_mount(&w)));
    assert_eq!(image_vars(&w), vec![images_var(&w)]);
    lacks(&w.notes(), "Tehas gave this cycle");
    has(
        &w.notes(),
        "Tehas fetched 1 image from the issue text and mounted it read-only in the container of this cycle. The pi-rukas in the sandbox image does not read them, so no agent was shown one.",
    );
}

#[test]
fn a_sandbox_image_that_says_nothing_is_not_claimed_to_have_shown_the_images() {
    let w = world("images-unsaid");
    w.images_on(&[]);
    w.reads_image("none");
    one_png(&w, "");
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    lacks(&w.notes(), "Tehas gave this cycle");
    has(
        &w.notes(),
        &format!(
            "The sandbox image does not say whether its pi-rukas reads them: rebuild it with {}/sandbox/build.sh, which records the answer.",
            w.home.display()
        ),
    );
}

#[test]
fn a_sandbox_image_that_reads_them_is_said_to_have_given_them() {
    let w = world("images-read");
    w.images_on(&[]);
    w.reads_image("1");
    one_png(&w, "");
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(
        &w.notes(),
        "Tehas gave this cycle 1 image from the issue text.",
    );
}

#[test]
fn bytes_that_are_not_the_image_the_name_says_are_left_out() {
    let w = world("images-bytes");
    w.images_on(&[]);
    w.net(
        &format!("{F}/21/shot.png"),
        r#"<svg xmlns="http://www.w3.org/2000/svg"><script/></svg>"#,
    );
    w.net(&format!("{F}/22/empty.png"), "");
    w.issue_is(
        &format!("[shot.png]({F}/21/shot.png) [empty.png]({F}/22/empty.png)"),
        "",
        "",
    );
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(
        w.manifest("[(.images | length), (.leftOut | map(.reason))]"),
        r#"[0,["Not a png, jpg, webp or gif image.","Not a png, jpg, webp or gif image."]]"#
    );
    assert_eq!(w.manifest(".linksUnavailable"), "null");
    assert_eq!(found(&w.imgs), "./manifest.json ");
}

#[test]
fn an_issue_with_no_image_still_gets_the_mount_with_an_empty_list_and_no_comment() {
    let w = world("images-none");
    w.images_on(&[]);
    w.issue_is("Words only.", "", "");
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(w.manifest("[.images, .leftOut]"), "[[],[]]");
    assert_eq!(
        w.manifest(".linksUnavailable"),
        r#""The text links no file of the code host's storage.""#
    );
    assert!(w.after("-v").contains(&images_mount(&w)));
    // No comment: the site took no note of the start.
    assert_eq!(w.notes(), "");
}

#[test]
fn an_issue_by_someone_outside_the_repository_is_given_no_image_and_nothing_is_fetched() {
    let w = world("images-outsider");
    w.images_on(&[]);
    one_png(&w, "NONE");
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(w.calls("curl"), "");
    assert_eq!(
        w.manifest("[.images, (.leftOut | map([.link, .reason]))]"),
        format!(
            "[[],[[\"{A}/1111\",\"The issue was not opened by an owner, member or collaborator, and its label was not applied by an allowed account.\"]]]"
        )
    );
    has(
        &cycle_line(&w),
        &format!("{RUNNER} work-lean 7 --timeout 360 --json --base main"),
    );
}

#[test]
fn an_outsiders_issue_that_an_allowed_account_labelled_is_given_its_images() {
    let w = world("images-outsider-labelled");
    w.images_on(&[]);
    one_png(&w, "NONE");
    // The read of who applied the label asks the site: the event of
    // `alice` applying tehas:ready is seeded on the site's issue, as the
    // landed served laws of this file seed it, and the read goes there.
    w.ready_marked("alice");
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(
        w.manifest("[(.images | map(.link)), .leftOut]"),
        format!("[[\"{A}/1111\"],[]]")
    );
    assert!(w.after("-v").contains(&images_mount(&w)));
}

#[test]
fn one_labelled_last_by_an_account_outside_the_list_is_not_and_nothing_is_fetched() {
    let w = world("images-mallory");
    w.images_on(&[]);
    one_png(&w, "NONE");
    // The ready mark's one event names `mallory`, an account outside the
    // list: the judged read of the site sees it and credits nobody.
    w.ready_marked("mallory");
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(w.calls("curl"), "");
    assert_eq!(w.manifest(".images"), "[]");
}

#[test]
fn events_that_cannot_be_read_start_no_cycle_exit_4_said_on_the_issue() {
    let w = world("images-events-fail");
    w.images_on(&[]);
    w.issue_is(&format!("![shot]({A}/1111)"), "NONE", "");
    w.ready_marked("author");
    w.writes_to_site();
    w.site_refuses(Op::Tickets(TicketsOp::History), Fault::Cut);
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    has(
        &r.out,
        "tehas work: the issue's label events could not be read for its images, not starting a cycle",
    );
    assert_eq!(docker_runs(&w), 0);
    assert_eq!(w.calls("curl"), "");
    w.denied_nothing();
    has(
        &w.notes(),
        "Tehas started no cycle: the issue's label events could not be read",
    );
}

#[test]
fn at_most_eight_images_the_ninth_is_left_out_and_not_fetched() {
    let w = world("images-nine");
    w.images_on(&[]);
    let mut body = String::new();
    for i in 1..=9 {
        w.net(&format!("{A}/000{i}"), PNG);
        body.push_str(&format!(" ![s]({A}/000{i})"));
    }
    w.issue_is(&body, "", "");
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(
        w.manifest("[(.images | length), (.leftOut | map([.link, .reason]))]"),
        format!("[8,[[\"{A}/0009\",\"More than 8 images.\"]]]")
    );
    lacks(&w.calls("curl"), &format!("{A}/0009"));
}

#[test]
fn an_image_over_what_is_left_of_the_limit_is_left_out_and_the_cycle_starts() {
    let w = world("images-big");
    w.images_on(&[]);
    // One byte over the 10 MB the issue may give: the store hands nothing
    // past the `most` the fetch is asked with, so the row is left out with
    // the limit's word, the truth the curl `--max-filesize` of 63 once
    // carried, told at the socket now.
    w.net(&format!("{A}/1111"), vec![0x42u8; 10 * 1024 * 1024 + 1]);
    w.issue_is(&format!("![big]({A}/1111)"), "", "");
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    assert_eq!(
        w.manifest(".leftOut | map(.reason)"),
        r#"["Over the 10 MB limit of an issue."]"#
    );
    has(
        &cycle_line(&w),
        &format!("{RUNNER} work-lean 7 --timeout 360 --json --base main"),
    );
}

#[test]
fn an_image_that_cannot_be_fetched_curl_rc_starts_no_cycle_exit_4_said_on_the_issue() {
    let w = world("images-fetch-fails");
    for rc in [22, 6, 28] {
        w.images_on(&[]);
        w.net(&format!("{A}/1111"), PNG);
        w.net(&format!("{A}/2222"), PNG);
        w.net_rc(&format!("{A}/2222"), rc);
        w.issue_is(&format!("![a]({A}/1111) ![b]({A}/2222)"), "", "");
        w.writes_to_site();
        let r = w.work7();
        assert_eq!(r.rc, 4, "curl {rc}: {}", r.out);
        // The store cannot hand the link out: the fetch ends with the
        // host's word and the start is held with it.
        has(
            &r.out,
            &format!("tehas work: {A}/2222 could not be fetched: the site could not be reached, not starting a cycle"),
        );
        assert_eq!(docker_runs(&w), 0);
        assert!(!w.imgs.exists() && !w.ws.exists());
        has(
            &w.notes(),
            &format!("Tehas started no cycle: {A}/2222 could not be fetched"),
        );
    }
}

/// In a private repository the code host gives the factory no file of an
/// issue: one that cannot be fetched is left out with that reason, said on
/// the issue, and the cycle starts with what came (tehas-app/tehas-plugin-github#331).
#[test]
fn an_image_of_a_private_repository_that_cannot_be_fetched_is_left_out_and_the_cycle_starts() {
    let w = world("images-private");
    w.images_on(&[]);
    w.net(&format!("{A}/1111"), PNG);
    w.net_rc(&format!("{A}/2222"), 22);
    w.issue_is(&format!("![a]({A}/1111) ![b]({A}/2222)"), "", "");
    w.site_private();
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    let why = "Not fetched: the repository is private, and the code host does not give its files to the factory. The fetch said: the site could not be reached.";
    assert_eq!(
        w.manifest(".leftOut | map(.reason)"),
        format!(r#"["{why}"]"#)
    );
    assert_eq!(w.manifest(".images | length"), "1");
    has(&w.notes(), &format!("- {A}/2222: {why}"));
    has(
        &cycle_line(&w),
        &format!("{RUNNER} work-lean 7 --timeout 360 --json --base main"),
    );
}

#[test]
fn an_issue_github_does_not_hand_out_starts_no_cycle_and_what_the_last_cycle_left_stays_where_it_is(
) {
    // It serves the cycle's forge.sock: a short folder, so its path fits.
    let w = curled(World::short());
    w.images_on(&[]);
    // The site holds no issue 7: the fetch of the images has nothing to
    // read the links from, as on a host whose GitHub does not hand the
    // issue out.
    w.serve(tehas_ports::fake::World::new().named("acme/widget"));
    fs::create_dir_all(&w.ws).unwrap();
    w.home_file("work/.tehas-workspaces", "");
    fs::write(w.ws.join("kept.txt"), "unpushed\n").unwrap();
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    assert_eq!(
        fs::read_to_string(w.ws.join("kept.txt")).unwrap(),
        "unpushed\n"
    );
    let mut kept = w.ws.clone().into_os_string();
    kept.push(".before-retry");
    assert!(!Path::new(&kept).exists());
    has(
        &r.out,
        "tehas work: the issue could not be read for its images, not starting a cycle",
    );
    assert_eq!(docker_runs(&w), 0);
    // Again: the issue is still not there to hand out, and the start says
    // the same and still runs no container.
    let r = w.work7();
    assert_eq!(r.rc, 4, "{}", r.out);
    assert_eq!(docker_runs(&w), 0);
}

#[test]
fn a_comment_that_cannot_be_posted_does_not_stop_the_cycle() {
    let w = world("images-comment-fails");
    w.images_on(&[]);
    one_png(&w, "");
    // The note the start tries to leave is refused by the site, as a
    // comment GitHub refuses on a host.
    w.site_refuses(
        Op::Tickets(TicketsOp::Note),
        Fault::Server { applied: false },
    );
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(
        &cycle_line(&w),
        &format!("{RUNNER} work-lean 7 --timeout 360 --json --base main"),
    );
    w.denied_nothing();
}

#[test]
fn the_images_are_remade_for_every_cycle_what_an_earlier_one_left_is_gone() {
    let w = world("images-remade");
    w.images_on(&[]);
    fs::create_dir_all(&w.imgs).unwrap();
    w.home_file("work/.tehas-workspaces", "");
    fs::write(w.imgs.join("image-9.png"), "old\n").unwrap();
    w.issue_is("Words only.", "", "");
    w.writes_to_site();
    w.work7();
    assert_eq!(found(&w.imgs), "./manifest.json ");
}

#[test]
fn a_path_of_the_instances_own_for_the_variable_is_replaced_not_added_to() {
    let w = world("images-own-path");
    w.images_on(&["PI_ENSEMBLE_EXTRA_IMAGE_DIRS=/elsewhere"]);
    w.issue_is("Words only.", "", "");
    w.writes_to_site();
    w.work7();
    assert_eq!(image_vars(&w), vec![images_var(&w)]);
    lacks(&all_docker_args(&w), "/elsewhere");
}

// --- No image is described ---------------------------------------------------

#[test]
fn an_instance_that_still_sets_describe_loads_and_nothing_is_described() {
    let w = world("images-alone");
    w.images_on(&["TEHAS_WORK_DESCRIBE=1"]);
    w.fs(
        "home/.pi/agent/models.json",
        "{\"providers\": {\"test-provider\": {\"baseUrl\": \"https://models.test/v1\"}}}\n",
    );
    w.net(&format!("{A}/1111"), PNG);
    w.issue_is(&format!("![a]({A}/1111)"), "", "");
    w.writes_to_site();
    let r = w.work7();
    assert_eq!(r.rc, 2, "{}", r.out);
    has(&r.out, "TEHAS_WORK_DESCRIBE is no longer read");
    assert!(!w.imgs.join("images.md").exists());
    lacks(&w.calls("curl-config"), "chat/completions");
    assert_eq!(w.manifest(".described"), "null");
}
