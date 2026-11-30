//! `tehasbot preview`: the notice at the top of a pull request's
//! description, and the text around it that is left alone. Run as a host
//! runs it, on the stubs of console/tests/preview/. Moved from
//! test/preview_notice_test.sh.

mod common;
#[macro_use]
#[path = "preview/mod.rs"]
mod preview;

use common::*;
use preview::*;

/// The second time GitHub gives for a pull request a person edited.
const LATER: &str = "2026-10-11T09:20:00Z";
const SAID: &str = "What the change does.";

#[test]
fn a_serving_preview_is_said_once_at_the_top_of_the_description() {
    let w = host("said-once");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
    has(
        &writes(&w),
        "api -X PATCH repos/acme/widget/pulls/12 -f body=<!-- tehas-preview -->",
    );
    assert_eq!(told(&w, "12"), format!("{}\n\n{SAID}", notice_of(&a)));
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
}

#[test]
fn a_pull_request_with_no_description_gets_the_notice_and_nothing_else() {
    let w = host("no-description");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(&w, 12, &a, "acme/widget", "MEMBER", "", WHEN)]);
    preview(&w, "");
    assert_eq!(told(&w, "12"), notice_of(&a));
}

#[test]
fn the_rest_of_the_description_is_kept_exactly_as_github_gave_it() {
    let w = host("kept-exactly");
    let desc = "Closes #7.\n\n```sh\necho \"hi\"\n```";
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    preview(&w, "");
    assert_eq!(told(&w, "12"), format!("{}\n\n{desc}", notice_of(&a)));
}

#[test]
fn a_description_that_ends_in_a_blank_line_keeps_it_and_so_does_its_copy() {
    let w = host("blank-line");
    let desc = "Fixes #7.\n\n";
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    preview(&w, "");
    // The last two bytes of what GitHub holds and of the copy kept on the
    // host. A command substitution would have taken them off.
    assert_eq!(bytes_of(&fx_file(&w, "desc-12"), 2), "0a0a");
    assert_eq!(
        bytes_of(&pdir(&w).join("12").join(".description"), 2),
        "0a0a"
    );
    // The copy is of a description that may hold anything its author wrote,
    // so it is readable by the tehas user only.
    assert_eq!(mode(&pdir(&w).join("12").join(".description")), 0o600);
}

#[test]
fn a_new_commit_edits_the_notice_in_place_and_asks_github_for_the_description_it_has()
{
    let w = host("edited-in-place");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    let a2 = commit(&w, "feature");
    let desc = told(&w, "12");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a2,
        "acme/widget",
        "MEMBER",
        &desc,
        WHEN,
    )]);
    let r = preview(&w, "");
    assert_eq!(writes_lines(&w), "2");
    has(
        &writes(&w).lines().next_back().unwrap().to_string(),
        "api -X PATCH repos/acme/widget/pulls/12",
    );
    lacks(&told(&w, "12"), &a[..7]);
    assert_eq!(told(&w, "12"), format!("{}\n\n{SAID}", notice_of(&a2)));
    // The write is said, and what GitHub had before it is kept on the host.
    has(&r.out, "#12: the notice was written");
    let kept = cat(&pdir(&w).join("12").join(".description"));
    has(&kept, &a[..7]);
    lacks(&kept, &a2[..7]);
}

#[test]
fn a_description_that_already_says_this_is_not_written_again() {
    let w = host("already-said");
    let a = commit(&w, "feature");
    let desc = format!("{}\n\n{SAID}", notice_of(&a));
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        &desc,
        WHEN,
    )]);
    preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(writes(&w), "");
    assert_eq!(
        cat(&pdir(&w).join("12").join(".notice")),
        format!("{a} serving none 0 {WHEN}")
    );
}

// A marker line of someone's own, anywhere but as the notice at the very
// top, is text this command does not touch.
fn a_description_with_a_marker_line_of_its_own_is_left_alone(desc: &str) {
    let w = host("marker-own");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    let r = preview(&w, "");
    rc(&r, 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(writes(&w), "");
    has(
        &r.out,
        "#12: the description has a preview notice that is not this one, left alone",
    );
    assert_eq!(grep_c(&r.out, "left alone"), 1);
    assert_eq!(told(&w, "12"), "");
    has(
        &cat(&pdir(&w).join("12").join(".notice")),
        &format!("{a} serving refused"),
    );
    // Said once for each commit and state: the description is not asked
    // about again, and nothing is written, until one of them changes.
    rm_gh_calls(&w);
    let r = preview(&w, "");
    lacks(&r.out, "left alone");
    assert_eq!(writes(&w), "");
    assert_eq!(
        grep_c(&gh_calls(&w), r"pulls/12|pullRequest\(number: 12\)"),
        0
    );
}

cases!(a_description_with_a_marker_line_of_its_own_is_left_alone {
    a_description_open_with_no_close_is_left_alone: "<!-- tehas-preview -->\nopen with no close";
    a_description_close_with_no_open_is_left_alone: "<!-- /tehas-preview -->\nclose with no open";
    a_description_with_their_notice_then_a_block_is_left_alone: "Their notice\n<!-- tehas-preview -->\na\n<!-- /tehas-preview -->";
    a_description_with_two_blocks_back_to_back_is_left_alone: "<!-- tehas-preview -->\na\n<!-- /tehas-preview -->\n<!-- tehas-preview -->\nb\n<!-- /tehas-preview -->";
});

// A block of the marker lines at the very top is not this command's unless
// everything between them is one of the notices it writes.
#[test]
fn a_block_at_the_very_top_that_this_command_did_not_write_is_left_alone() {
    let w = host("not-ours-top");
    let desc = "<!-- tehas-preview -->\nSecurity review pending, do not merge.\n<!-- /tehas-preview -->\n\nReal description here.";
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    let r = preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(writes(&w), "");
    has(
        &r.out,
        "#12: the description has a preview notice that is not this one, left alone",
    );
    preview(&w, "");
    assert_eq!(writes(&w), "");
    // What was said about that commit and state stands while GitHub gives
    // the same time for the pull request as it did at the last look: no
    // read, no write, no line.
    let desc = "Real description here.";
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    rm_gh_calls(&w);
    preview(&w, "");
    assert_eq!(writes(&w), "");
    assert_eq!(
        grep_c(&gh_calls(&w), r"pulls/12|pullRequest\(number: 12\)"),
        0
    );
    // With the marker lines gone and a later time from GitHub, the same
    // commit and state do not wait for a new commit: the notice comes at
    // the run that sees the description change.
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        LATER,
    )]);
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
    assert_eq!(
        told(&w, "12"),
        format!("{}\n\nReal description here.", notice_of(&a))
    );
    assert_eq!(
        cat(&pdir(&w).join("12").join(".notice")),
        format!("{a} serving said 0 {LATER}")
    );
}

// Text between the marker lines that this command did not write is not
// written over, and the block is not taken as its own: all of it or none
// of it.
#[test]
fn text_a_person_put_inside_the_marker_lines_of_a_notice_is_left_alone() {
    let w = host("inside-block");
    let desc = "<!-- tehas-preview -->\nPreview of `deadbeef`: https://uat-12.example.org/\n\nIt is rebuilt when the branch changes and removed when this pull request is closed.\nDo not merge before Friday.\n<!-- /tehas-preview -->\n\nReal description here.";
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    let r = preview(&w, "");
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(writes(&w), "");
    has(
        &r.out,
        "#12: the description has a preview notice that is not this one, left alone",
    );
    assert_eq!(told(&w, "12"), "");
}

// A closing marker of its own below a notice of ours does not stop the
// notice: the block at the top is replaced and the rest stays as GitHub
// gave it.
#[test]
fn a_marker_line_below_a_notice_of_ours_keeps_its_place_in_the_description() {
    let w = host("quoted-marker");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    let desc = format!(
        "{}\n\nSomeone quoted the closing marker: <!-- /tehas-preview -->",
        told(&w, "12")
    );
    let a2 = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a2,
        "acme/widget",
        "MEMBER",
        &desc,
        WHEN,
    )]);
    preview(&w, "");
    assert_eq!(writes_lines(&w), "2");
    assert_eq!(
        told(&w, "12"),
        format!(
            "{}\n\n{SAID}\n\nSomeone quoted the closing marker: <!-- /tehas-preview -->",
            notice_of(&a2)
        )
    );
}

// A notice at the top that mimics this command's is corrected, not kept.
#[test]
fn a_block_at_the_top_that_gives_another_address_is_written_over() {
    let w = host("mimic-top");
    let desc = "<!-- tehas-preview -->\nPreview of `deadbeef`: https://not-the-preview.example/\n\nIt is rebuilt when the branch changes and removed when this pull request is closed.\n<!-- /tehas-preview -->\n<!-- /tehas-preview -->\nReal description here.";
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
    has(&told(&w, "12"), "https://uat-12.example.org/");
    lacks(&told(&w, "12"), "not-the-preview");
}

// Ownership of a description is only its text, so it is looked at again
// whenever GitHub says the pull request moved. A block written by someone
// else, in the shape of the bot's, after the bot had spoken is found at
// the next run: it does not stand until someone pushes.
#[test]
fn a_block_someone_put_at_the_top_after_this_command_spoke_is_written_over_at_the_next_run(
) {
    let w = host("put-after");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    let r = preview(&w, "");
    has(&r.out, "#12: the notice was written");
    let desc = "<!-- tehas-preview -->\n\nPreview of `deadbeef`: https://not-the-preview.example/\n\nIt is rebuilt when the branch changes and removed when this pull request is closed.\n<!-- /tehas-preview -->\nWhat the change does.";
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        LATER,
    )]);
    rm_writes(&w);
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
    has(&writes(&w), "api -X PATCH repos/acme/widget/pulls/12");
    has(&told(&w, "12"), "https://uat-12.example.org/");
    lacks(&told(&w, "12"), "not-the-preview");
    lacks(&told(&w, "12"), "deadbeef");
    assert_eq!(last_line(&told(&w, "12")), SAID);
    assert_eq!(
        cat(&pdir(&w).join("12").join(".notice")),
        format!("{a} serving said 0 {LATER}")
    );
    // The record carries the time of that look, so the run after it looks
    // no more.
    rm_gh_calls(&w);
    rm_writes(&w);
    preview(&w, "");
    assert_eq!(
        grep_c(&gh_calls(&w), r"pulls/12|pullRequest\(number: 12\)"),
        0
    );
    assert_eq!(writes(&w), "");
}

#[test]
fn a_notice_a_person_removed_comes_back_at_the_next_run() {
    let w = host("removed-notice");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    assert_eq!(count(&pdir(&w).join("12"), ".notice"), 1);
    let desc = "What the change does. And a note added later.";
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        LATER,
    )]);
    rm_writes(&w);
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
    assert_eq!(
        told(&w, "12"),
        format!("{}\n\n{desc}", notice_of(&a))
    );
}

// A pull request moves for a comment or a label as much as for a
// description. The look that follows costs one read and nothing else: no
// write, and no line in the log.
#[test]
fn a_pull_request_that_moved_with_its_description_unchanged_is_read_once_and_written_not_at_all(
) {
    let w = host("moved-unchanged");
    let a = commit(&w, "feature");
    pulls(&w, &[&pull(&w, 12, &a)]);
    preview(&w, "");
    // The description GitHub holds is the one the command wrote: only the
    // pull request moved, for a comment or a label.
    let desc = told(&w, "12");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        &desc,
        LATER,
    )]);
    rm_gh_calls(&w);
    rm_writes(&w);
    let r = preview(&w, "");
    assert_eq!(
        grep_c(&gh_calls(&w), r"pulls/12|pullRequest\(number: 12\)"),
        1
    );
    assert_eq!(writes(&w), "");
    lacks(&r.out, "notice");
    assert_eq!(
        cat(&pdir(&w).join("12").join(".notice")),
        format!("{a} serving none 0 {LATER}")
    );
    rm_gh_calls(&w);
    preview(&w, "");
    assert_eq!(
        grep_c(&gh_calls(&w), r"pulls/12|pullRequest\(number: 12\)"),
        0
    );
}

// A description this command cannot own is looked at again when GitHub says
// it moved, and still left alone. The line about it is said once for that
// commit and state, not once for every look.
#[test]
fn a_description_still_not_this_commands_is_looked_at_again_and_said_about_once() {
    let w = host("said-about-once");
    let desc =
        "<!-- tehas-preview -->\nSecurity review pending, do not merge.\n<!-- /tehas-preview -->";
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    let r = preview(&w, "");
    assert_eq!(grep_c(&r.out, "left alone"), 1);
    let desc = "<!-- tehas-preview -->\nSecurity review pending, do not merge.\nAnd a line added later.\n<!-- /tehas-preview -->";
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        LATER,
    )]);
    rm_gh_calls(&w);
    rm_writes(&w);
    let r = preview(&w, "");
    assert_eq!(
        grep_c(&gh_calls(&w), r"pulls/12|pullRequest\(number: 12\)"),
        1
    );
    assert_eq!(writes(&w), "");
    assert_eq!(grep_c(&r.out, "left alone"), 0);
    has(
        &cat(&pdir(&w).join("12").join(".notice")),
        &format!("{a} serving refused"),
    );
}

// A description that is only the notice, with the newline its closing
// marker line ends with, already says what it should say: it is not
// written again, and its last line is not eaten.
#[test]
fn a_description_that_is_only_the_notice_is_not_written_again() {
    let w = host("only-notice");
    let a = commit(&w, "feature");
    let desc = format!("{}\n", notice_of(&a));
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        &desc,
        WHEN,
    )]);
    let r = preview(&w, "");
    rc(&r, 0);
    assert_eq!(state_of(&w, "12"), "serving");
    assert_eq!(writes(&w), "");
    assert_eq!(
        cat(&pdir(&w).join("12").join(".notice")),
        format!("{a} serving none 0 {WHEN}")
    );
    lacks(&r.out, "the notice was written");
}

// A carriage return at the end of a line does not hide a marker line, and
// does not make a second notice.
#[test]
fn a_description_whose_lines_end_with_a_carriage_return_is_read_as_one_description()
{
    let w = host("carriage-returns");
    let desc = "<!-- tehas-preview -->\r\nPreview of `deadbeef`: https://uat-12.example.org/\r\n\r\nIt is rebuilt when the branch changes and removed when this pull request is closed.\r\n<!-- /tehas-preview -->\r\nWhat the change does.\r\n";
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
    let told = told(&w, "12");
    assert_eq!(
        told.split('\n')
            .filter(|l| *l == "<!-- tehas-preview -->")
            .count(),
        1
    );
    assert_eq!(
        told.split('\n')
            .filter(|l| *l == "<!-- /tehas-preview -->")
            .count(),
        1
    );
    has(
        &told,
        &format!(
            "Preview of `{}`: https://uat-12.example.org/",
            &a[..7]
        ),
    );
    lacks(&told, "deadbeef");
    assert_eq!(last_line(&told), "What the change does.\r");
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
}

#[test]
fn a_block_of_carriage_returns_that_is_not_this_commands_is_left_alone() {
    let w = host("cr-not-ours");
    let desc = "<!-- tehas-preview -->\r\nSecurity review pending, do not merge.\r\n<!-- /tehas-preview -->\r\nReal description here.\r\n";
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    let r = preview(&w, "");
    assert_eq!(writes(&w), "");
    has(
        &r.out,
        "#12: the description has a preview notice that is not this one, left alone",
    );
}

#[test]
fn a_marker_line_inside_someones_sentence_does_not_stop_the_notice() {
    let w = host("inside-sentence");
    let desc = "A preview lives at <!-- tehas-preview --> somewhere in here.";
    let a = commit(&w, "feature");
    pulls(&w, &[&pull_time(
        &w,
        12,
        &a,
        "acme/widget",
        "MEMBER",
        desc,
        WHEN,
    )]);
    preview(&w, "");
    assert_eq!(writes_lines(&w), "1");
    has(
        &told(&w, "12"),
        &format!(
            "Preview of `{}`: https://uat-12.example.org/",
            &a[..7]
        ),
    );
    assert_eq!(
        last_line(&told(&w, "12")),
        "A preview lives at <!-- tehas-preview --> somewhere in here."
    );
}
