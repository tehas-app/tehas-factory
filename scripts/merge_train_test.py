#!/usr/bin/env python3
# Copyright 2026 Jani Tarvainen
# SPDX-License-Identifier: Apache-2.0
"""Tests of scripts/merge-train.py, on fixture answers. No network.
Run: python3 -I -m unittest discover -s scripts -p 'merge_train_test.py'

The answers have the shapes the code host gave for real pull requests
into refactor/coding-standard-v2, trimmed to the fields read, with the
names replaced."""

import contextlib
import importlib.util
import io
import json
import os
import re
import shutil
import sys
import tempfile
import unittest
from unittest import mock

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)

_spec = importlib.util.spec_from_file_location("merge_train", os.path.join(HERE, "merge-train.py"))
mt = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(mt)

REPO = "octo/widgets"
BRANCH = "refactor/coding-standard-v2"
TIP = "1" * 40
HEAD = "2" * 40
OLD_HEAD = "3" * 40
LABEL = "merge-train: go"
OWNER = {"login": "octo", "id": 7}
BOT = {"login": "github-actions[bot]", "id": 41898282}
EXPECT = ["verify", "zizmor"]


def config(**over):
    c = {"branch": BRANCH, "label": LABEL, "allowed": [dict(OWNER)],
         "expect": list(EXPECT), "may_skip": []}
    c.update(over)
    return c


def pr(**over):
    p = {
        "number": 5,
        "state": "open",
        "draft": False,
        "base": {"ref": BRANCH, "repo": {"full_name": REPO}},
        "head": {"sha": HEAD, "ref": "fix/thing", "repo": {"full_name": REPO}},
        "labels": [{"name": LABEL}],
    }
    p.update(over)
    return p


def label_event(event="labeled", actor=None, name=LABEL, at="2026-11-29T10:00:00Z"):
    a = actor or OWNER
    return {"event": event, "actor": {"login": a["login"], "id": a["id"], "type": "User"},
            "label": {"name": name, "color": "3e4b9e"}, "created_at": at,
            "commit_id": None, "performed_via_github_app": None}


def run_of(name, status="completed", conclusion="success", app_id=15368):
    return {"name": name, "status": status, "conclusion": conclusion, "head_sha": HEAD,
            "app": {"id": app_id, "slug": "github-actions"}}


def status_of(context, state="success", creator=None, description="ok", at="2026-11-29T10:01:00Z"):
    c = creator if creator is not None else {"login": "someone", "id": 9}
    return {"context": context, "state": state, "description": description,
            "creator": c, "created_at": at}


def go_status(sha=HEAD, state="pending", at="2026-11-29T10:01:00Z"):
    return status_of("merge-train", state, BOT, f"go from @octo on {sha[:7]}; waiting for the checks", at)


class World:
    """One fixture directory: every answer holds unless a case changes it."""

    def __init__(self, tmp):
        self.dir = tempfile.mkdtemp(prefix="case-", dir=tmp)
        self.set_pr(pr())
        self.write(f"repos/{REPO}/issues/5/events", [label_event()])
        self.write(f"repos/{REPO}/branches/{BRANCH}", {"name": BRANCH, "commit": {"sha": TIP}})
        self.set_compare("ahead", 0)
        self.set_runs([run_of("verify"), run_of("zizmor"), run_of("names")])
        self.set_combined([])
        self.set_statuses([go_status()])
        self.write(f"repos/{REPO}/rules/branches/{BRANCH}",
                   [{"type": "required_status_checks",
                     "parameters": {"strict_required_status_checks_policy": False,
                                    "required_status_checks": [{"context": "merge-train"}]}}])
        self.config = config()
        self.on_events = None

    def write(self, path, obj):
        with open(os.path.join(self.dir, path.replace("/", "_") + ".json"), "w", encoding="utf-8") as f:
            json.dump(obj, f)

    def remove(self, path):
        os.remove(os.path.join(self.dir, path.replace("/", "_") + ".json"))

    def set_pr(self, p):
        self.write(f"repos/{REPO}/pulls/5", p)

    def set_compare(self, status, behind, head=HEAD):
        self.write(f"repos/{REPO}/compare/{TIP}...{head}",
                   {"status": status, "ahead_by": 1, "behind_by": behind,
                    "merge_base_commit": {"sha": TIP if behind == 0 else "4" * 40}})

    def set_runs(self, runs, head=HEAD):
        self.write(f"repos/{REPO}/commits/{head}/check-runs", {"total_count": len(runs), "check_runs": runs})

    def set_combined(self, statuses, head=HEAD):
        self.write(f"repos/{REPO}/commits/{head}/status",
                   {"state": "success", "total_count": len(statuses), "statuses": statuses})

    def set_statuses(self, statuses, head=HEAD):
        self.write(f"repos/{REPO}/commits/{head}/statuses", statuses)

    def source(self):
        src = mt.Source("unused", self.dir, None)
        if self.on_events:
            read, hook = src.get_list, self.on_events
            calls = []

            def get_list(path):
                if path.endswith("/events"):
                    calls.append(path)
                    hook(len(calls))
                return read(path)
            src.get_list = get_list
        return src

    def evaluate(self):
        return mt.evaluate(self.source(), REPO, 5, self.config)

    def run(self, wait=0, interval=60, between=None, **event):
        """A whole evaluation run: its exit status, its posts and its lines.
        event: the push's event_before, when the run is for one."""
        src = self.source()
        clock = [0.0]

        def sleep(s):
            clock[0] += s
            if between:
                between()

        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = mt.run(src, REPO, 5, self.config, wait=wait, interval=interval,
                          sleep=sleep, clock=lambda: clock[0], run_url=None, **event)
        return code, src.posted, out.getvalue()

    def record_go(self, label=LABEL, head=HEAD, sender=OWNER, at="2026-11-29T10:00:01Z"):
        src = self.source()
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = mt.record_go(src, REPO, 5, self.config, label, head, (sender["login"], sender["id"]), at,
                                run_url=None)
        return code, src.posted, out.getvalue()


class MergeTrain(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="merge-train-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.w = World(self.tmp)

    def assertNotPosted(self, result, why):
        code, posted, out = result
        self.assertEqual(posted, [], out)
        self.assertIn(why, out)
        return code

    def assertWithdrawn(self, result, why):
        """No success: the go this job recorded on the head becomes failure."""
        code, posted, out = result
        self.assertEqual(code, 0, out)
        self.assertEqual([(path, body["state"]) for path, body in posted],
                         [(f"/repos/{REPO}/statuses/{HEAD}", "failure")], out)
        self.assertIn(why, out)

    def assertPostedSuccess(self, result):
        code, posted, out = result
        self.assertEqual(code, 0, out)
        self.assertEqual(len(posted), 1, out)
        path, body = posted[0]
        self.assertEqual(path, f"/repos/{REPO}/statuses/{HEAD}")
        self.assertEqual(body["state"], "success")
        self.assertEqual(body["context"], "merge-train")

    # Every condition holds.

    def test_all_hold_posts_success_on_the_head(self):
        self.assertPostedSuccess(self.w.run())

    # 1. Open, into the branch, not a draft, not a fork.

    def test_a_draft_gets_nothing(self):
        self.w.set_pr(pr(draft=True))
        self.assertNotPosted(self.w.run(), "draft")

    def test_a_closed_pull_request_gets_nothing(self):
        self.w.set_pr(pr(state="closed"))
        self.assertNotPosted(self.w.run(), "not open")

    def test_a_wrong_base_gets_nothing(self):
        self.w.set_pr(pr(base={"ref": "main", "repo": {"full_name": REPO}}))
        self.assertNotPosted(self.w.run(), "base")

    def test_a_fork_gets_nothing(self):
        self.w.set_pr(pr(head={"sha": HEAD, "ref": "x", "repo": {"full_name": "mallory/widgets"}}))
        self.assertNotPosted(self.w.run(), "fork")

    def test_a_fork_whose_repository_is_gone_gets_nothing(self):
        self.w.set_pr(pr(head={"sha": HEAD, "ref": "x", "repo": None}))
        self.assertNotPosted(self.w.run(), "fork")

    def test_a_fork_never_gets_a_withdrawal_either(self):
        self.w.set_pr(pr(head={"sha": HEAD, "ref": "x", "repo": {"full_name": "mallory/widgets"}}, labels=[]))
        self.assertNotPosted(self.w.run(), "fork")

    def test_a_closed_draft_or_retargeted_pull_request_withdraws_its_success(self):
        for p, why in [(pr(state="closed"), "not open"), (pr(draft=True), "draft"),
                       (pr(base={"ref": "main", "repo": {"full_name": REPO}}), "base")]:
            self.w.set_pr(p)
            self.w.set_statuses([go_status(state="success"), go_status()])
            self.assertWithdrawn(self.w.run(), why)
            self.w.set_statuses([go_status()])
            self.assertNotPosted(self.w.run(), why)

    def test_a_pull_request_into_another_base_posts_nothing_but_the_withdrawal(self):
        other = pr(base={"ref": "main", "repo": {"full_name": REPO}})
        self.w.set_pr(other)
        for statuses in [[], [go_status()], [status_of("merge-train", "success", {"login": "octo", "id": 7})],
                         [status_of("merge-train", "failure", BOT, "go withdrawn"), go_status()]]:
            self.w.set_statuses(statuses)
            self.assertNotPosted(self.w.run(), "base")
            self.assertNotPosted(self.w.record_go(), "base")
        self.w.set_statuses([go_status(state="success"), go_status()])
        self.assertWithdrawn(self.w.run(), "base")

    def test_a_fork_s_success_is_not_withdrawn(self):
        self.w.set_pr(pr(head={"sha": HEAD, "ref": "x", "repo": {"full_name": "mallory/widgets"}}))
        self.w.set_statuses([go_status(state="success")])
        self.assertNotPosted(self.w.run(), "fork")

    def test_a_draft_flag_that_is_not_false_is_a_draft(self):
        p = pr()
        del p["draft"]
        self.w.set_pr(p)
        self.assertNotPosted(self.w.run(), "draft")

    # 2. The head contains the branch's tip.

    def test_a_head_without_the_tip_gets_nothing(self):
        self.w.set_compare("diverged", 2)
        self.assertNotPosted(self.w.run(), "tip")

    def test_a_head_behind_the_tip_gets_nothing(self):
        self.w.set_compare("behind", 1)
        self.assertNotPosted(self.w.run(), "tip")

    def test_the_head_at_the_tip_holds(self):
        self.w.set_compare("identical", 0)
        self.assertPostedSuccess(self.w.run())

    # 3. Every other check finished well.

    def test_a_pending_check_run_gets_nothing(self):
        self.w.set_runs([run_of("verify", "in_progress", None), run_of("zizmor")])
        self.assertNotPosted(self.w.run(), "pending")

    def test_a_failed_check_run_gets_nothing(self):
        self.w.set_runs([run_of("verify", conclusion="failure"), run_of("zizmor")])
        self.assertNotPosted(self.w.run(), "failure")

    def test_a_cancelled_or_timed_out_check_run_gets_nothing(self):
        for c in ["cancelled", "timed_out", "action_required", "stale", "startup_failure"]:
            self.w.set_runs([run_of("verify", conclusion=c), run_of("zizmor")])
            self.assertNotPosted(self.w.run(), c)

    def test_a_reported_check_that_is_not_expected_counts_too(self):
        self.w.set_runs([run_of("verify"), run_of("zizmor"), run_of("cargo-tools", conclusion="failure")])
        self.assertNotPosted(self.w.run(), "cargo-tools")

    def test_a_skipped_or_neutral_check_fails_unless_listed(self):
        for c in ["skipped", "neutral"]:
            self.w.config = config()
            self.w.set_runs([run_of("verify"), run_of("zizmor"), run_of("cargo-tools", conclusion=c)])
            self.assertNotPosted(self.w.run(), "cargo-tools")
            self.w.config = config(may_skip=["cargo-tools"])
            self.assertPostedSuccess(self.w.run())

    def test_a_listed_skip_never_lets_an_expected_check_skip(self):
        self.w.config = config(may_skip=["verify"])
        self.w.set_runs([run_of("verify", conclusion="skipped"), run_of("zizmor")])
        self.assertNotPosted(self.w.run(), "verify")

    def test_an_expected_check_not_reported_yet_is_pending(self):
        self.w.set_runs([run_of("zizmor")])
        self.assertNotPosted(self.w.run(), "verify")

    def test_a_required_check_of_the_branch_rules_not_reported_is_pending(self):
        self.w.write(f"repos/{REPO}/rules/branches/{BRANCH}",
                     [{"type": "required_status_checks",
                       "parameters": {"required_status_checks": [{"context": "merge-train"}, {"context": "proofs"}]}}])
        self.assertNotPosted(self.w.run(), "proofs")

    def test_a_pending_or_failed_commit_status_gets_nothing(self):
        for state in ["pending", "failure", "error"]:
            self.w.set_combined([status_of("deploy", state)])
            self.assertNotPosted(self.w.run(), "deploy")

    def test_a_successful_commit_status_counts_as_a_check(self):
        self.w.set_runs([run_of("zizmor")])
        self.w.set_combined([status_of("verify", "success")])
        self.assertPostedSuccess(self.w.run())

    def test_merge_train_itself_and_this_job_are_left_out(self):
        self.w.set_runs([run_of("verify"), run_of("zizmor"),
                         run_of("merge-train: post", "in_progress", None),
                         run_of("merge-train: record go", conclusion="skipped")])
        self.w.set_combined([go_status()])
        self.assertPostedSuccess(self.w.run())

    def test_a_job_of_another_app_named_like_this_one_is_not_left_out(self):
        self.w.set_runs([run_of("verify"), run_of("zizmor"),
                         run_of("merge-train: post", "in_progress", None, app_id=99)])
        self.assertNotPosted(self.w.run(), "pending")

    def test_a_check_run_named_merge_train_is_not_left_out(self):
        self.w.set_runs([run_of("verify"), run_of("zizmor"), run_of("merge-train", "in_progress", None)])
        self.assertNotPosted(self.w.run(), "pending")

    def test_a_wait_sees_the_checks_finish_and_then_posts(self):
        self.w.set_runs([run_of("verify", "queued", None), run_of("zizmor")])
        rounds = []

        def between():
            rounds.append(1)
            if len(rounds) == 2:
                self.w.set_runs([run_of("verify"), run_of("zizmor")])

        self.assertPostedSuccess(self.w.run(wait=600, interval=60, between=between))
        self.assertEqual(len(rounds), 2)

    def test_a_wait_that_runs_out_posts_nothing(self):
        self.w.set_runs([run_of("verify", "queued", None), run_of("zizmor")])
        code = self.assertNotPosted(self.w.run(wait=180, interval=60), "pending")
        self.assertEqual(code, 0)

    def test_a_failure_ends_the_wait_at_once(self):
        self.w.set_runs([run_of("verify", conclusion="failure"), run_of("zizmor")])
        calls = []
        self.assertNotPosted(self.w.run(wait=600, between=lambda: calls.append(1)), "failure")
        self.assertEqual(calls, [])

    # 4. A go from an allowed account, on this head.

    def test_no_label_gets_nothing(self):
        self.w.set_pr(pr(labels=[]))
        self.w.write(f"repos/{REPO}/issues/5/events", [])
        self.w.set_statuses([])
        self.assertNotPosted(self.w.run(), "label")

    def test_a_label_by_an_account_not_allowed_gets_nothing(self):
        self.w.write(f"repos/{REPO}/issues/5/events", [label_event(actor={"login": "mallory", "id": 66})])
        self.assertWithdrawn(self.w.run(), "mallory")

    def test_an_allowed_login_with_another_id_is_not_allowed(self):
        self.w.write(f"repos/{REPO}/issues/5/events", [label_event(actor={"login": "octo", "id": 8})])
        self.assertWithdrawn(self.w.run(), "not allowed")

    def test_the_label_present_without_its_event_is_not_a_go(self):
        self.w.write(f"repos/{REPO}/issues/5/events", [])
        self.assertWithdrawn(self.w.run(), "label")

    def test_a_label_removed_after_it_was_applied_is_not_a_go(self):
        self.w.set_pr(pr(labels=[]))
        self.w.write(f"repos/{REPO}/issues/5/events",
                     [label_event(), label_event("unlabeled", at="2026-11-29T11:00:00Z")])
        self.w.set_statuses([])
        self.assertNotPosted(self.w.run(), "label")

    def test_the_last_label_event_decides(self):
        self.w.write(f"repos/{REPO}/issues/5/events", [
            label_event(),
            label_event("unlabeled", at="2026-11-29T11:00:00Z"),
            label_event(actor={"login": "mallory", "id": 66}, at="2026-11-29T12:00:00Z"),
        ])
        self.assertWithdrawn(self.w.run(), "mallory")

    def test_another_label_by_an_allowed_account_is_not_a_go(self):
        self.w.set_pr(pr(labels=[{"name": "docs"}]))
        self.w.write(f"repos/{REPO}/issues/5/events", [label_event(name="docs")])
        self.assertWithdrawn(self.w.run(), "label")

    def test_label_events_read_across_pages(self):
        self.w.write(f"repos/{REPO}/issues/5/events", [label_event(name="docs")] * 3)
        self.w.write(f"repos/{REPO}/issues/5/events_page2",
                     [label_event(actor={"login": "mallory", "id": 66}, at="2026-11-29T12:00:00Z")])
        self.assertWithdrawn(self.w.run(), "mallory")

    def test_a_label_older_than_the_head_gets_nothing(self):
        # The go was given on the head before; this head has none.
        self.w.set_statuses([])
        self.assertNotPosted(self.w.run(), "no go on this head")

    def test_a_go_left_on_an_earlier_head_never_comes_back(self):
        # Label on A, push B, label off, label on B, force-push back to A.
        self.w.write(f"repos/{REPO}/issues/5/events", [
            label_event(),
            label_event("unlabeled", at="2026-11-29T11:00:00Z"),
            label_event(at="2026-11-29T12:00:00Z"),
        ])
        self.w.set_statuses([go_status()])
        self.assertNotPosted(self.w.run(), "no go on this head")
        self.w.set_statuses([go_status(state="success", at="2026-11-29T10:05:00Z"), go_status()])
        self.assertWithdrawn(self.w.run(), "remove it and apply it again on this head")

    def test_a_go_counts_only_when_newer_than_the_label(self):
        self.w.set_statuses([go_status(at="2026-11-29T10:00:00Z")])
        self.assertNotPosted(self.w.run(), "no go on this head")
        self.w.set_statuses([go_status(at="2026-11-29T12:00:00Z")])
        self.assertPostedSuccess(self.w.run())

    def test_a_time_that_cannot_be_read_is_no_go(self):
        for go_at, label_at in [(None, "2026-11-29T10:00:00Z"), ("yesterday", "2026-11-29T10:00:00Z"),
                                ("2026-11-29T10:01:00Z", None), ("2026-11-29T10:01:00Z", "2026-11-29")]:
            self.w.set_statuses([go_status(at=go_at)])
            self.w.write(f"repos/{REPO}/issues/5/events", [label_event(at=label_at)])
            self.assertNotPosted(self.w.run(), "no go on this head")

    def test_a_go_posted_by_a_person_or_another_app_is_not_this_job_s_go(self):
        self.w.set_statuses([status_of("merge-train", "pending", {"login": "octo", "id": 7},
                                       f"go from @octo on {HEAD[:7]}; waiting for the checks")])
        self.assertNotPosted(self.w.run(), "no go on this head")

    def test_a_withdrawn_go_is_not_a_go(self):
        self.w.set_statuses([status_of("merge-train", "failure", BOT, "go withdrawn"), go_status()])
        self.assertNotPosted(self.w.run(), "no go on this head")

    def test_a_label_removed_after_the_go_withdraws_it(self):
        self.w.set_pr(pr(labels=[]))
        self.w.write(f"repos/{REPO}/issues/5/events",
                     [label_event(), label_event("unlabeled", at="2026-11-29T11:00:00Z")])
        for prior in [go_status(), go_status(state="success")]:
            self.w.set_statuses([prior])
            code, posted, out = self.w.run()
            self.assertEqual(code, 0, out)
            self.assertEqual(len(posted), 1, out)
            self.assertEqual(posted[0][1]["state"], "failure")
            self.assertEqual(posted[0][0], f"/repos/{REPO}/statuses/{HEAD}")

    def test_a_person_s_status_is_never_withdrawn(self):
        self.w.set_pr(pr(labels=[]))
        self.w.write(f"repos/{REPO}/issues/5/events", [])
        self.w.set_statuses([status_of("merge-train", "success", {"login": "octo", "id": 7})])
        self.assertNotPosted(self.w.run(), "label")

    def test_a_success_already_posted_is_not_posted_again(self):
        self.w.set_statuses([go_status(state="success"), go_status()])
        self.assertNotPosted(self.w.run(), "already")

    # A success is not final.

    def test_a_check_that_fails_on_a_re_run_withdraws_a_success(self):
        self.w.set_statuses([go_status(state="success"), go_status()])
        self.w.set_runs([run_of("verify", conclusion="failure"), run_of("zizmor")])
        self.assertWithdrawn(self.w.run(), "did not pass")

    def test_a_tip_no_longer_contained_withdraws_a_success(self):
        self.w.set_statuses([go_status(state="success"), go_status()])
        self.w.set_compare("diverged", 1)
        self.assertWithdrawn(self.w.run(), "tip")

    def test_a_check_that_runs_again_puts_a_success_back_to_the_go(self):
        self.w.set_statuses([go_status(state="success"), go_status()])
        self.w.set_runs([run_of("verify", "in_progress", None), run_of("zizmor")])
        code, posted, out = self.w.run()
        self.assertEqual(code, 0, out)
        self.assertEqual([(p, b["state"]) for p, b in posted], [(f"/repos/{REPO}/statuses/{HEAD}", "pending")], out)
        self.assertTrue(posted[0][1]["description"].startswith("go from @octo"), out)

    def test_after_a_check_runs_again_the_wait_posts_success(self):
        self.w.set_statuses([go_status(state="success"), go_status()])
        self.w.set_runs([run_of("verify", "in_progress", None), run_of("zizmor")])

        def between():
            self.w.set_statuses([go_status(), go_status(state="success")])
            self.w.set_runs([run_of("verify"), run_of("zizmor")])

        code, posted, out = self.w.run(wait=600, between=between)
        self.assertEqual(code, 0, out)
        self.assertEqual([b["state"] for _, b in posted], ["pending", "success"], out)

    def test_a_go_taken_back_just_before_posting_posts_nothing(self):
        def hook(n):
            if n == 2:
                self.w.write(f"repos/{REPO}/issues/5/events",
                             [label_event(), label_event("unlabeled", at="2026-11-29T11:00:00Z")])
        self.w.on_events = hook
        self.assertNotPosted(self.w.run(), "just before posting")

    def test_a_head_that_moved_just_before_posting_posts_nothing(self):
        def hook(n):
            if n == 1:
                self.w.set_pr(pr(head={"sha": OLD_HEAD, "ref": "fix/thing", "repo": {"full_name": REPO}}))
        self.w.on_events = hook
        self.assertNotPosted(self.w.run(), "moved")

    # A push: no success outlives the head it replaced.

    def test_a_push_withdraws_this_job_s_success_on_the_head_it_replaced(self):
        self.w.set_statuses([])
        self.w.set_statuses([go_status(OLD_HEAD, "success"), go_status(OLD_HEAD)], head=OLD_HEAD)
        code, posted, out = self.w.run(event_before=OLD_HEAD)
        self.assertEqual(code, 0, out)
        self.assertEqual([(path, body["state"]) for path, body in posted],
                         [(f"/repos/{REPO}/statuses/{OLD_HEAD}", "failure")], out)
        self.assertIn("the head moved", posted[0][1]["description"])
        self.assertIn("no go on this head", out)

    def test_a_push_leaves_the_replaced_head_alone_without_this_job_s_success(self):
        self.w.set_statuses([])
        for statuses in [[], [go_status(OLD_HEAD)], [status_of("merge-train", "failure", BOT, "go withdrawn")],
                         [status_of("merge-train", "success", {"login": "octo", "id": 7})]]:
            self.w.set_statuses(statuses, head=OLD_HEAD)
            self.assertNotPosted(self.w.run(event_before=OLD_HEAD), "no go on this head")

    def test_a_push_then_the_current_head_is_evaluated_as_before(self):
        self.w.set_statuses([go_status(OLD_HEAD, "success")], head=OLD_HEAD)
        code, posted, out = self.w.run(event_before=OLD_HEAD)
        self.assertEqual(code, 0, out)
        self.assertEqual([(path, body["state"]) for path, body in posted],
                         [(f"/repos/{REPO}/statuses/{OLD_HEAD}", "failure"),
                          (f"/repos/{REPO}/statuses/{HEAD}", "success")], out)

    def test_a_success_never_survives_on_an_earlier_head(self):
        # The reviewer's case: success on A, push B, label off, force-push back to A.
        a, b = OLD_HEAD, HEAD
        self.w.set_statuses([go_status(a, "success", at="2026-11-29T10:05:00Z"), go_status(a)], head=a)
        self.w.set_statuses([], head=b)
        _, posted, out = self.w.run(event_before=a)
        self.assertEqual([(path, body["state"]) for path, body in posted],
                         [(f"/repos/{REPO}/statuses/{a}", "failure")], out)
        withdrawn = dict(posted[0][1], creator=BOT, created_at="2026-11-29T10:10:00Z")
        self.w.set_statuses([withdrawn, go_status(a, "success", at="2026-11-29T10:05:00Z"), go_status(a)],
                            head=a)
        self.w.set_pr(pr(labels=[]))
        self.w.write(f"repos/{REPO}/issues/5/events",
                     [label_event(), label_event("unlabeled", at="2026-11-29T11:00:00Z")])
        self.assertNotPosted(self.w.run(), "is not on the pull request")
        self.w.set_pr(pr(labels=[], head={"sha": a, "ref": "fix/thing", "repo": {"full_name": REPO}}))
        self.assertNotPosted(self.w.run(event_before=b), "is not on the pull request")
        self.assertEqual(mt.newest_status(self.w.source(), REPO, a)["state"], "failure")

    def test_a_push_with_a_missing_or_malformed_head_replaced_says_so_and_goes_on(self):
        for before in ["", "not-a-sha", "3" * 39, "A" * 40]:
            code, posted, out = self.w.run(event_before=before)
            self.assertEqual(code, 0, (before, out))
            self.assertEqual([(path, body["state"]) for path, body in posted],
                             [(f"/repos/{REPO}/statuses/{HEAD}", "success")], (before, out))
            self.assertIn("the head the push replaced", out, before)
            self.assertIn("going on with the current head", out, before)

    def test_main_passes_the_head_a_push_replaced(self):
        path = os.path.join(self.tmp, "settings.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(config(), f)
        self.w.set_statuses([go_status(OLD_HEAD, "success")], head=OLD_HEAD)
        base = ["--repo", REPO, "--pr", "5", "--fixtures", self.w.dir, "--config", path]
        cases = [(["--event-action=synchronize", f"--event-before={OLD_HEAD}"], f"would post failure on {OLD_HEAD}"),
                 (["--event-action=synchronize", "--event-before="], "the head the push replaced"),
                 (["--event-action=labeled", "--event-before="], None),
                 ([], None)]
        for extra, said in cases:
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = mt.main(base + extra)
            self.assertEqual(code, 0, (extra, out.getvalue()))
            self.assertIn(f"would post success on {HEAD}", out.getvalue(), extra)
            if said:
                self.assertIn(said, out.getvalue(), extra)
            else:
                self.assertNotIn(OLD_HEAD, out.getvalue(), extra)
                self.assertNotIn("the head the push replaced", out.getvalue(), extra)

    def test_the_workflow_passes_the_head_a_push_replaced(self):
        text = " ".join(self.workflow().split())
        post = text[text.index('name: "merge-train: post"'):]
        self.assertIn("EVENT_ACTION: ${{ github.event.action }}", post)
        self.assertIn("EVENT_BEFORE: ${{ github.event.before }}", post)
        self.assertIn('--event-action="$EVENT_ACTION" --event-before="$EVENT_BEFORE"', post)

    # Recording the go, from the labeled event.

    def test_the_go_is_recorded_on_the_head_of_the_event(self):
        self.w.set_statuses([])
        code, posted, out = self.w.record_go()
        self.assertEqual(code, 0, out)
        self.assertEqual(len(posted), 1, out)
        path, body = posted[0]
        self.assertEqual(path, f"/repos/{REPO}/statuses/{HEAD}")
        self.assertEqual(body["state"], "pending")
        self.assertTrue(body["description"].startswith("go from @octo"), body)
        self.assertLessEqual(len(body["description"]), 140)

    def test_a_recorded_go_is_what_a_later_run_reads(self):
        self.w.set_statuses([])
        _, posted, _ = self.w.record_go()
        body = dict(posted[0][1], creator=BOT, created_at="2026-11-29T10:01:00Z")
        self.w.set_statuses([body])
        self.assertPostedSuccess(self.w.run())

    def test_no_go_when_the_head_moved_since_the_label(self):
        self.assertNotPosted(self.w.record_go(head=OLD_HEAD), "head moved")

    def test_no_go_from_another_label(self):
        self.assertNotPosted(self.w.record_go(label="docs"), "not the go label")

    def test_no_go_from_an_account_not_allowed(self):
        self.w.write(f"repos/{REPO}/issues/5/events", [label_event(actor={"login": "mallory", "id": 66})])
        self.assertNotPosted(self.w.record_go(sender={"login": "mallory", "id": 66}), "mallory")

    def test_no_go_when_the_sender_is_not_allowed_and_the_events_lag(self):
        # mallory took the label off and put it back; the list still ends with octo's event.
        self.w.set_statuses([])
        self.assertNotPosted(self.w.record_go(sender={"login": "mallory", "id": 66}), "mallory")

    def test_no_go_when_the_sender_is_allowed_but_not_the_newest_labeler(self):
        other = {"login": "hubot", "id": 12}
        self.w.config = config(allowed=[dict(OWNER), dict(other)])
        self.w.set_statuses([])
        self.assertNotPosted(self.w.record_go(sender=other), "caught up")

    def test_no_go_from_an_allowed_login_sent_with_another_id(self):
        self.w.set_statuses([])
        self.assertNotPosted(self.w.record_go(sender={"login": "octo", "id": 8}), "not allowed")

    def test_a_queued_go_job_records_nothing_for_a_later_label(self):
        # Label on A (this job queued), push B, label off and on again on B,
        # force-push back to A: the queued job must not post a go on A.
        self.w.write(f"repos/{REPO}/issues/5/events", [
            label_event(),
            label_event("unlabeled", at="2026-11-29T11:00:00Z"),
            label_event(at="2026-11-29T12:00:00Z"),
        ])
        self.w.set_statuses([])
        self.assertNotPosted(self.w.record_go(at="2026-11-29T10:00:01Z"), "after this event")

    def test_a_label_a_few_seconds_after_the_event_time_is_the_same_application(self):
        self.w.set_statuses([])
        self.w.write(f"repos/{REPO}/issues/5/events", [label_event(at="2026-11-29T10:00:05Z")])
        self.assertEqual(len(self.w.record_go(at="2026-11-29T10:00:00Z")[1]), 1)
        self.w.write(f"repos/{REPO}/issues/5/events", [label_event(at="2026-11-29T10:00:06Z")])
        self.assertNotPosted(self.w.record_go(at="2026-11-29T10:00:00Z"), "after this event")

    def test_a_label_event_older_than_the_event_means_the_events_lag(self):
        self.w.set_statuses([])
        self.assertEqual(len(self.w.record_go(at="2026-11-29T10:00:05Z")[1]), 1)
        self.assertNotPosted(self.w.record_go(at="2026-11-29T10:00:06Z"), "have not caught up")

    def test_a_queued_go_job_records_nothing_while_the_events_lag(self):
        # The reviewer's case: a queued job for the label at T1 runs after the
        # label was applied again on another head at T3 and the head returned,
        # while the events list still ends at T1.
        self.w.set_statuses([])
        self.assertNotPosted(self.w.record_go(at="2026-11-29T12:00:00Z"), "have not caught up")

    def test_every_go_decision_notes_both_times(self):
        self.w.set_statuses([])
        for event_at, label_at in [("2026-11-29T10:00:01Z", "2026-11-29T10:00:00Z"),
                                   ("2026-11-29T10:00:00Z", "2026-11-29T11:00:00Z"),
                                   ("2026-11-29T12:00:00Z", "2026-11-29T10:00:00Z"),
                                   ("2026-11-29T10:00:00Z", "2026-11-29")]:
            self.w.write(f"repos/{REPO}/issues/5/events", [label_event(at=label_at)])
            out = self.w.record_go(at=event_at)[2]
            self.assertIn(f"note  the event's time {event_at}, the newest label event's {label_at}", out)

    def test_no_go_when_a_time_of_the_event_or_the_label_cannot_be_read(self):
        self.w.set_statuses([])
        for event_at, label_at in [(None, "2026-11-29T10:00:00Z"), ("yesterday", "2026-11-29T10:00:00Z"),
                                   ("2026-11-29T10:00:01Z", None), ("2026-11-29T10:00:01Z", "2026-11-29")]:
            self.w.write(f"repos/{REPO}/issues/5/events", [label_event(at=label_at)])
            self.assertNotPosted(self.w.record_go(at=event_at), "time")

    def test_main_needs_the_sender_to_record_a_go(self):
        path = os.path.join(self.tmp, "settings.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(config(), f)
        self.w.set_statuses([])
        base = ["--repo", REPO, "--pr", "5", "--fixtures", self.w.dir, "--config", path,
                "--record-go", f"--event-label={LABEL}", f"--event-head={HEAD}"]
        sender = ["--event-sender-login=octo", "--event-sender-id=7"]
        for extra in [[], ["--event-sender-login=octo"], ["--event-sender-login=octo", "--event-sender-id=x"],
                      sender, sender + ["--event-at=yesterday"]]:
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = mt.main(base + extra)
            self.assertEqual(code, 1, (extra, out.getvalue()))
            self.assertNotIn("would post", out.getvalue())
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = mt.main(base + sender + ["--event-at=2026-11-29T10:00:01Z"])
        self.assertEqual(code, 0, out.getvalue())
        self.assertIn("would post pending", out.getvalue())

    def test_the_workflow_passes_the_sender_and_each_value_after_an_equals_sign(self):
        text = " ".join(self.workflow().split())
        self.assertIn("SENDER_LOGIN: ${{ github.event.sender.login }}", text)
        self.assertIn("SENDER_ID: ${{ github.event.sender.id }}", text)
        self.assertIn("EVENT_AT: ${{ github.event.pull_request.updated_at }}", text)
        for flag, var in [("event-label", "LABEL"), ("event-head", "HEAD_SHA"),
                          ("event-sender-login", "SENDER_LOGIN"), ("event-sender-id", "SENDER_ID"),
                          ("event-at", "EVENT_AT")]:
            self.assertIn(f'--{flag}="${var}"', text)

    def test_no_go_on_a_draft_a_fork_or_another_base(self):
        for p, why in [(pr(draft=True), "draft"),
                       (pr(head={"sha": HEAD, "ref": "x", "repo": {"full_name": "mallory/widgets"}}), "fork"),
                       (pr(base={"ref": "main", "repo": {"full_name": REPO}}), "base")]:
            self.w.set_pr(p)
            self.assertNotPosted(self.w.record_go(), why)

    # Answers that cannot be read: nothing is posted, the run fails.

    def test_each_unread_answer_fails_closed(self):
        for path in [f"repos/{REPO}/pulls/5", f"repos/{REPO}/issues/5/events",
                     f"repos/{REPO}/branches/{BRANCH}", f"repos/{REPO}/compare/{TIP}...{HEAD}",
                     f"repos/{REPO}/commits/{HEAD}/check-runs", f"repos/{REPO}/commits/{HEAD}/status",
                     f"repos/{REPO}/commits/{HEAD}/statuses", f"repos/{REPO}/rules/branches/{BRANCH}"]:
            w = World(self.tmp)
            w.remove(path)
            code, posted, out = w.run()
            self.assertEqual((code, posted), (1, []), (path, out))
            self.assertIn("cannot be read", out, path)

    def test_malformed_answers_fail_closed(self):
        cases = [
            (f"repos/{REPO}/pulls/5", []),
            (f"repos/{REPO}/pulls/5", pr(head={"sha": "not-a-sha", "ref": "x", "repo": {"full_name": REPO}})),
            (f"repos/{REPO}/issues/5/events", {"event": "labeled"}),
            (f"repos/{REPO}/branches/{BRANCH}", {"commit": {}}),
            (f"repos/{REPO}/compare/{TIP}...{HEAD}", {"status": "ahead"}),
            (f"repos/{REPO}/commits/{HEAD}/check-runs", {"total_count": 3, "check_runs": [run_of("verify")]}),
            (f"repos/{REPO}/commits/{HEAD}/check-runs", {"check_runs": "x"}),
            (f"repos/{REPO}/commits/{HEAD}/status", {"total_count": 2, "statuses": []}),
            (f"repos/{REPO}/commits/{HEAD}/statuses", {"context": "merge-train"}),
            (f"repos/{REPO}/rules/branches/{BRANCH}", {"rules": []}),
        ]
        odd_label = dict(label_event(), label="x")
        cases += [
            (f"repos/{REPO}/issues/5/events", [odd_label]),
            (f"repos/{REPO}/pulls/5", pr(base={"ref": BRANCH, "repo": "x"})),
            (f"repos/{REPO}/pulls/5", pr(base={"ref": BRANCH, "repo": [REPO]})),
        ]
        for path, body in cases:
            w = World(self.tmp)
            w.write(path, body)
            code, posted, out = w.run()
            self.assertEqual((code, posted), (1, []), (path, body, out))
            self.assertIn("cannot be read", out, (path, body))
        w = World(self.tmp)
        w.write(f"repos/{REPO}/issues/5/events", [odd_label])
        code, posted, out = w.record_go()
        self.assertEqual((code, posted), (1, []), out)
        self.assertIn("cannot be read", out)

    def assertWithdrawnUnread(self, result, head=HEAD):
        """A run that would withdraw but cannot read an answer posts failure."""
        code, posted, out = result
        self.assertEqual(code, 1, out)
        self.assertEqual([(path, body["state"]) for path, body in posted][:1],
                         [(f"/repos/{REPO}/statuses/{head}", "failure")], out)
        self.assertIn("could not be read", posted[0][1]["description"])
        self.assertLessEqual(len(posted[0][1]["description"]), 140)
        return posted

    def test_a_label_off_withdraws_when_the_statuses_cannot_be_read(self):
        self.w.set_pr(pr(labels=[]))
        self.w.write(f"repos/{REPO}/issues/5/events",
                     [label_event(), label_event("unlabeled", at="2026-11-29T11:00:00Z")])
        self.w.remove(f"repos/{REPO}/commits/{HEAD}/statuses")
        self.assertEqual(len(self.assertWithdrawnUnread(self.w.run())), 1)
        self.w.write(f"repos/{REPO}/commits/{HEAD}/statuses", {"context": "merge-train"})
        self.assertWithdrawnUnread(self.w.run())

    def test_a_label_off_needs_no_label_events(self):
        self.w.set_pr(pr(labels=[]))
        self.w.remove(f"repos/{REPO}/issues/5/events")
        self.w.set_statuses([go_status(state="success")])
        self.assertWithdrawn(self.w.run(), "is not on the pull request")
        self.w.set_statuses([])
        self.assertEqual(self.assertNotPosted(self.w.run(), "is not on the pull request"), 0)

    def test_a_label_by_an_account_not_allowed_withdraws_when_the_statuses_cannot_be_read(self):
        self.w.write(f"repos/{REPO}/issues/5/events",
                     [label_event(actor={"login": "mallory", "id": 66}, at="2026-11-29T12:00:00Z")])
        self.w.remove(f"repos/{REPO}/commits/{HEAD}/statuses")
        self.assertWithdrawnUnread(self.w.run())

    def test_a_closed_draft_or_retargeted_pull_request_withdraws_when_the_statuses_cannot_be_read(self):
        for p in [pr(state="closed"), pr(draft=True), pr(base={"ref": "main", "repo": {"full_name": REPO}})]:
            w = World(self.tmp)
            w.set_pr(p)
            w.remove(f"repos/{REPO}/commits/{HEAD}/statuses")
            self.assertWithdrawnUnread(w.run())

    def test_a_fork_is_never_written_to_even_when_the_statuses_cannot_be_read(self):
        self.w.set_pr(pr(head={"sha": HEAD, "ref": "x", "repo": {"full_name": "mallory/widgets"}}, labels=[]))
        self.w.remove(f"repos/{REPO}/commits/{HEAD}/statuses")
        self.assertNotPosted(self.w.run(), "fork")

    def test_a_failed_check_withdraws_a_success_when_a_later_answer_cannot_be_read(self):
        for path in [f"repos/{REPO}/commits/{HEAD}/status", f"repos/{REPO}/rules/branches/{BRANCH}"]:
            w = World(self.tmp)
            w.set_statuses([go_status(state="success")])
            w.set_runs([run_of("verify", conclusion="failure"), run_of("zizmor")])
            w.remove(path)
            self.assertWithdrawnUnread(w.run())
            w.set_statuses([go_status()])
            code, posted, out = w.run()
            self.assertEqual((code, posted), (1, []), (path, out))
        w = World(self.tmp)
        w.set_statuses([go_status(state="success")])
        w.set_combined([status_of("ci", "error")])
        w.remove(f"repos/{REPO}/rules/branches/{BRANCH}")
        self.assertWithdrawnUnread(w.run())

    def test_a_skip_is_not_a_failure_until_the_branch_rules_are_read(self):
        self.w.config = config(may_skip=["names"])
        self.w.set_statuses([go_status(state="success")])
        self.w.set_runs([run_of("verify"), run_of("zizmor"), run_of("names", conclusion="skipped")])
        self.w.remove(f"repos/{REPO}/rules/branches/{BRANCH}")
        code, posted, out = self.w.run()
        self.assertEqual((code, posted), (1, []), out)

    def test_a_push_withdraws_when_the_replaced_head_s_statuses_cannot_be_read(self):
        posted = self.assertWithdrawnUnread(self.w.run(event_before=OLD_HEAD), head=OLD_HEAD)
        self.assertIn("the head moved", posted[0][1]["description"])
        self.assertEqual([(path, body["state"]) for path, body in posted[1:]],
                         [(f"/repos/{REPO}/statuses/{HEAD}", "success")])

    def test_an_odd_head_repository_is_a_fork(self):
        for repo in ["x", [REPO], 7]:
            self.w.set_pr(pr(head={"sha": HEAD, "ref": "x", "repo": repo}))
            self.assertNotPosted(self.w.run(), "fork")

    def test_the_go_is_found_on_a_later_page_of_statuses(self):
        self.w.set_statuses([status_of(f"other-{i}") for i in range(mt.PAGE_SIZE)])
        self.w.write(f"repos/{REPO}/commits/{HEAD}/statuses_page2", [go_status()])
        self.assertPostedSuccess(self.w.run())

    def test_the_newest_status_on_a_first_page_with_more_is_found_live(self):
        src = mt.Source("https://api.example.test", None, "t")
        asked = []

        def fetch(path, params):
            asked.append(params["page"])
            return [status_of("verify"), go_status(), status_of("merge-train", "failure", BOT)], True
        src.fetch = fetch
        self.assertEqual(mt.newest_status(src, REPO, HEAD)["state"], "pending")
        self.assertEqual(asked, [1])

    def test_statuses_are_paged_live_until_merge_train(self):
        src = mt.Source("https://api.example.test", None, "t")
        answers = {1: ([status_of("verify")] * mt.PAGE_SIZE, True), 2: ([status_of("zizmor")], False)}
        src.fetch = lambda path, params: answers[params["page"]]
        self.assertIsNone(mt.newest_status(src, REPO, HEAD))
        src.fetch = lambda path, params: ([status_of("verify")], True)
        with self.assertRaises(mt.Unreadable):
            mt.newest_status(src, REPO, HEAD)

    def test_too_many_pages_of_events_is_unreadable(self):
        for page in range(2, mt.MAX_PAGES + 2):
            self.w.write(f"repos/{REPO}/issues/5/events_page{page}", [label_event(name="docs")])
        code, posted, out = self.w.run()
        self.assertEqual((code, posted), (1, []), out)

    def test_an_unreadable_answer_during_a_wait_fails_closed(self):
        self.w.set_runs([run_of("verify", "queued", None), run_of("zizmor")])
        code, posted, out = self.w.run(wait=600, between=lambda: self.w.remove(f"repos/{REPO}/pulls/5"))
        self.assertEqual((code, posted), (1, []), out)

    # The settings.

    def test_malformed_settings_fail_closed(self):
        good = config()
        bad = [
            {k: v for k, v in good.items() if k != "allowed"},
            dict(good, allowed=[]),
            dict(good, allowed=[{"login": "octo"}]),
            dict(good, allowed=[{"login": "octo", "id": "7"}]),
            dict(good, allowed=[{"login": "octo", "id": True}]),
            dict(good, label=""),
            dict(good, expect="verify"),
            dict(good, may_skip=[1]),
            dict(good, extra=1),
            [],
        ]
        for c in bad:
            path = os.path.join(self.tmp, "settings.json")
            with open(path, "w", encoding="utf-8") as f:
                json.dump(c, f)
            with self.assertRaises(mt.Unreadable, msg=c):
                mt.load_config(path)

    def test_the_repository_settings_load(self):
        c = mt.load_config(os.path.join(ROOT, ".github", "merge-train.json"))
        self.assertEqual(c["branch"], BRANCH)
        self.assertTrue(c["allowed"])

    def test_main_refuses_a_bad_pull_request_number(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = mt.main(["--repo", REPO, "--pr", "5; rm", "--fixtures", self.w.dir])
        self.assertEqual(code, 1, out.getvalue())

    def test_main_refuses_a_token_over_plain_http(self):
        out = io.StringIO()
        with mock.patch.dict(os.environ, {"GITHUB_TOKEN": "t"}), contextlib.redirect_stdout(out):
            code = mt.main(["--repo", REPO, "--pr", "5", "--base-url", "http://example.test"])
        self.assertEqual(code, 1, out.getvalue())

    def test_main_runs_on_fixtures_and_posts_nothing_there(self):
        path = os.path.join(self.tmp, "settings.json")
        with open(path, "w", encoding="utf-8") as f:
            json.dump(config(), f)
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            code = mt.main(["--repo", REPO, "--pr", "5", "--fixtures", self.w.dir, "--config", path])
        self.assertEqual(code, 0, out.getvalue())
        self.assertIn("would post success", out.getvalue())

    def test_the_docstring_says_the_strict_policy_is_off(self):
        doc = " ".join(mt.__doc__.split())
        self.assertNotIn("strict status policy makes a moved tip", doc)
        self.assertIn("strict status policy is off", doc)

    def test_the_docstring_says_a_go_belongs_to_the_commit(self):
        doc = " ".join(mt.__doc__.split())
        self.assertIn("statuses belong to the commit", doc)
        for line in mt.__doc__.splitlines():
            self.assertLessEqual(len(line), 79, line)

    def test_source_names_its_twin(self):
        with open(os.path.join(HERE, "merge-train.py"), encoding="utf-8") as f:
            text = f.read()
        at = text.index("class Source:")
        self.assertIn("check-repo-settings.py", text[at - 400:at + 400])

    # The workflow: never the pull request's code, least rights.

    def workflow(self):
        with open(os.path.join(ROOT, ".github", "workflows", "merge-train.yml"), encoding="utf-8") as f:
            return f.read()

    def test_the_workflow_never_checks_out_the_pull_request(self):
        text = self.workflow()
        branch = mt.load_config(os.path.join(ROOT, ".github", "merge-train.json"))["branch"]
        self.assertIn("pull_request_target:", text)
        self.assertNotIn("\n  pull_request:", text)
        self.assertNotIn("repository:", text)
        lines = [l.strip() for l in text.splitlines()]
        checkouts = [i for i, l in enumerate(lines) if "actions/checkout@" in l]
        self.assertEqual(len(checkouts), 2)
        for at in checkouts:
            self.assertEqual(lines[at + 1:at + 4], ["with:", "persist-credentials: false", f"ref: {branch}"])
        self.assertEqual([l for l in lines if "ref:" in l], [f"ref: {branch}"] * 2)

    def test_a_dispatch_runs_only_from_the_branch(self):
        # A dispatch on another ref would run that ref's script with statuses: write.
        branch = mt.load_config(os.path.join(ROOT, ".github", "merge-train.json"))["branch"]
        text = " ".join(self.workflow().split())
        self.assertIn(f"(github.event_name == 'workflow_dispatch' && github.ref == 'refs/heads/{branch}') ||", text)
        self.assertEqual(text.count("workflow_dispatch'"), 1)

    def test_a_closed_or_retargeted_pull_request_starts_a_run(self):
        # The branches filter matches the new base, so a pull request moved
        # away would start nothing; the script's base check decides instead.
        lines = self.workflow().splitlines()
        at = lines.index("  pull_request_target:")
        block = []
        for line in lines[at + 1:]:
            if not line.startswith("    "):
                break
            block.append(line.strip())
        self.assertFalse([l for l in block if l.startswith("branches")], block)
        types = [l for l in block if l.startswith("types:")]
        self.assertEqual(len(types), 1, block)
        for t in ["closed", "edited", "opened", "reopened", "synchronize", "labeled", "unlabeled"]:
            self.assertIn(t, re.findall(r"[a-z_]+", types[0].split(":", 1)[1]))

    def test_the_workflow_writes_statuses_and_nothing_else(self):
        text = self.workflow()
        self.assertIn("permissions: {}", text)
        bare = [l.split("#", 1)[0].strip() for l in text.splitlines()]
        writes = [l for l in bare if l.endswith(": write")]
        self.assertTrue(writes)
        self.assertEqual(set(writes), {"statuses: write"})

    def test_the_workflow_puts_no_expression_in_a_run_line(self):
        lines = self.workflow().splitlines()
        in_run = False
        for line in lines:
            stripped = line.strip()
            if stripped.startswith("run:"):
                in_run = True
                run_indent = len(line) - len(line.lstrip())
                self.assertNotIn("${{", stripped)
                continue
            if in_run and stripped and len(line) - len(line.lstrip()) <= run_indent:
                in_run = False
            if in_run:
                self.assertNotIn("${{", line)

    def test_the_workflow_skips_forks_before_it_runs(self):
        self.assertIn("github.event.pull_request.head.repo.full_name == github.repository", self.workflow())

    def job_names(self):
        """{job id: its name} of the workflow's jobs."""
        names, job, in_jobs = {}, None, False
        for line in self.workflow().splitlines():
            if line == "jobs:":
                in_jobs = True
            elif in_jobs and re.fullmatch(r"  [A-Za-z0-9_-]+:", line):
                job = line.strip()[:-1]
                names[job] = None
            elif in_jobs and job and line.startswith("    name: "):
                names[job] = line[len("    name: "):].strip().strip('"')
        return names

    def test_no_job_is_named_like_the_required_context(self):
        # A check run named merge-train meets the rule by itself, even skipped.
        names = self.job_names()
        self.assertEqual(set(names), {"go", "post"})
        for job, name in names.items():
            self.assertIsNotNone(name, job)
            self.assertNotEqual(name, mt.CONTEXT, job)
            self.assertNotEqual(job, mt.CONTEXT)
        self.assertEqual(set(names.values()), mt.OWN_JOBS)

    def test_every_action_is_pinned_by_sha(self):
        for line in self.workflow().splitlines():
            m = re.match(r"\s*(?:- )?uses:(.*)", line)
            if m:
                ref = m.group(1).split("#")[0].strip()
                self.assertRegex(ref, r"@[0-9a-f]{40}$", line)


if __name__ == "__main__":
    unittest.main()
