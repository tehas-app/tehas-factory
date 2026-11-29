#!/usr/bin/env python3
# Copyright 2026 Jani Tarvainen
# SPDX-License-Identifier: Apache-2.0
"""Tests of scripts/check-repo-settings.py, on fixture answers. No network.
Run: python3 -I -m unittest discover -s scripts -p '*_test.py'"""

import contextlib
import io
import json
import os
import shutil
import sys
import tempfile
import types
import unittest

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import importlib.util

_spec = importlib.util.spec_from_file_location(
    "check_repo_settings",
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "check-repo-settings.py"),
)
settings_mod = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(settings_mod)

OWNER_REPO = "octo/widgets"
GATE = settings_mod.GATE_PATHS


def main_ruleset(**over):
    r = {
        "name": "main",
        "target": "branch",
        "enforcement": "active",
        "conditions": {"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []}},
        "rules": [
            {"type": "deletion"},
            {"type": "non_fast_forward"},
            {"type": "pull_request",
             "parameters": {"required_approving_review_count": 1,
                            "require_code_owner_review": True}},
            {
                "type": "required_status_checks",
                "parameters": {
                    "required_status_checks": [
                        {"context": "verify"},
                        {"context": "repo-settings"},
                    ]
                },
            },
        ],
        "bypass_actors": [],
    }
    r.update(over)
    return r


class World:
    """A fixture directory and a CODEOWNERS root, built once per case."""

    def __init__(self, tmp, main=None, codeowners=None, account=None):
        tmp = tempfile.mkdtemp(prefix="case-", dir=tmp)
        self.fixtures = os.path.join(tmp, "api")
        self.root = os.path.join(tmp, "checkout")
        os.makedirs(self.fixtures)
        os.makedirs(os.path.join(self.root, ".github"))
        os.makedirs(os.path.join(self.root, "api"))
        self.write("repos_octo_widgets.json", {"default_branch": "main"})
        self.write("repos_octo_widgets_rulesets.json", [{"id": 1, "name": "main", "target": "branch"}])
        self.write("repos_octo_widgets_rulesets_1.json", main or main_ruleset())
        lines = ["* @octo"]
        for p in GATE:
            lines.append(f"{p} @octo")
        with open(os.path.join(self.root, ".github", "CODEOWNERS"), "w", encoding="utf-8") as f:
            f.write("\n".join(lines if codeowners is None else codeowners) + "\n")
        if account:
            with open(os.path.join(self.root, "api", "plugins-review-account"), "w", encoding="utf-8") as f:
                json.dump(account, f)

    def write(self, name, obj):
        with open(os.path.join(self.fixtures, name), "w", encoding="utf-8") as f:
            json.dump(obj, f)

    def read(self, name):
        with open(os.path.join(self.fixtures, name), encoding="utf-8") as f:
            return json.load(f)

    def fails(self, bypass=False):
        src = settings_mod.Source("unused", self.fixtures, None)
        args = types.SimpleNamespace(repo=OWNER_REPO, bypass=bypass)
        return settings_mod.check(args, src, self.root)

    def run_main(self, *flags):
        """The exit status and the printed lines of a whole run."""
        out = io.StringIO()
        here = os.getcwd()
        os.chdir(self.root)
        try:
            with contextlib.redirect_stdout(out):
                status = settings_mod.main(["--repo", OWNER_REPO, "--fixtures", self.fixtures, *flags])
        finally:
            os.chdir(here)
        return status, out.getvalue().splitlines()


class CheckRepoSettings(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="repo-settings-")
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def world(self, **over):
        return World(self.tmp, **over)

    def test_all_hold(self):
        self.assertEqual(self.world().fails(), [])

    def test_main_disabled(self):
        w = self.world(main=main_ruleset(enforcement="disabled"))
        self.assertTrue(any("whole-branch" in f for f in w.fails()), w.fails())
        w = self.world(main=main_ruleset(rules=[]))
        self.assertTrue(any("deletion is not blocked" in f for f in w.fails()), w.fails())

    def test_missing_bypass_list_is_unreadable(self):
        # The workflow token may not see the list at all, so only the
        # owner's --bypass run reads it. Absent or null is not empty: it is
        # an answer nobody can read, and fails.
        r = main_ruleset()
        del r["bypass_actors"]
        fails = self.world(main=r).fails(bypass=True)
        self.assertTrue(any("bypass actor list is not readable" in f for f in fails), fails)
        fails = self.world(main=main_ruleset(bypass_actors=None)).fails(bypass=True)
        self.assertTrue(any("bypass actor list is not readable" in f for f in fails), fails)

    def test_bypass_actor(self):
        w = self.world(main=main_ruleset(bypass_actors=[{"actor_id": 1, "actor_type": "Team"}]))
        self.assertTrue(any("bypass actors" in f for f in w.fails(bypass=True)), w.fails(bypass=True))

    def test_default_run_does_not_read_the_bypass_list(self):
        # CI's token cannot see the list (the owner, 2026-11-29): the
        # default run leaves it to the owner's --bypass run.
        r = main_ruleset()
        del r["bypass_actors"]
        self.assertEqual(self.world(main=r).fails(), [])
        self.assertEqual(self.world(main=main_ruleset(bypass_actors=None)).fails(), [])
        actor = [{"actor_id": 1, "actor_type": "Team"}]
        self.assertEqual(self.world(main=main_ruleset(bypass_actors=actor)).fails(), [])

    def test_default_run_says_the_bypass_list_is_not_checked(self):
        r = main_ruleset()
        del r["bypass_actors"]
        status, lines = self.world(main=r).run_main()
        self.assertEqual(status, 0, lines)
        self.assertTrue(any(l.startswith("note") and "bypass actors: not checked here" in l
                            and "--bypass" in l for l in lines), lines)

    def test_bypass_run_checks_only_the_list(self):
        r = main_ruleset()
        for x in r["rules"]:
            if x["type"] == "required_status_checks":
                x["parameters"]["required_status_checks"] = []
        self.assertEqual(self.world(main=r).fails(bypass=True), [])
        status, lines = self.world(main=r).run_main("--bypass")
        self.assertEqual(status, 0, lines)
        self.assertFalse(any("not checked here" in l for l in lines), lines)

    def test_bypass_run_with_no_ruleset_on_main_fails(self):
        r = main_ruleset(conditions={"ref_name": {"include": ["refs/heads/other"], "exclude": []}})
        fails = self.world(main=r).fails(bypass=True)
        self.assertTrue(any("covers the default branch" in f for f in fails), fails)

    def test_no_pull_request_rule(self):
        r = main_ruleset()
        r["rules"] = [x for x in r["rules"] if x["type"] != "pull_request"]
        w = self.world(main=r)
        self.assertTrue(any("pull request is not required" in f for f in w.fails()), w.fails())

    def test_check_not_required(self):
        r = main_ruleset()
        for x in r["rules"]:
            if x["type"] == "required_status_checks":
                x["parameters"]["required_status_checks"] = []
        w = self.world(main=r)
        self.assertTrue(any("verify" in f for f in w.fails()), w.fails())

    def test_relaxed_review_rules_are_silent(self):
        # The owner's call, 2026-11-28: what review a merge needs is not
        # this check's to demand. Off parameters and a wholly disabled
        # code-owner ruleset must read as relaxed, not as broken.
        r = main_ruleset()
        for x in r["rules"]:
            if x["type"] == "pull_request":
                x["parameters"] = {"required_approving_review_count": 0,
                                   "require_code_owner_review": False}
        self.assertEqual(self.world(main=r).fails(), [])
        second = dict(main_ruleset(), name="code owner", enforcement="disabled",
                      rules=[{"type": "pull_request",
                              "parameters": {"required_approving_review_count": 1,
                                             "require_code_owner_review": True}}])
        listed = [{"id": 1, "name": "main", "target": "branch"},
                  {"id": 2, "name": "code owner", "target": "branch"}]
        w = self.world()
        w.write("repos_octo_widgets_rulesets.json", listed)
        w.write("repos_octo_widgets_rulesets_2.json", second)
        self.assertEqual(w.fails(), [])

    def test_ref_exclude_says_nothing_about_main(self):
        # A decoy ruleset: it names the default branch and takes it back
        # out again, so it protects nothing. It must not count as covering
        # main, and its rules must not be credited as its protection.
        r = main_ruleset(conditions={"ref_name": {"include": ["~DEFAULT_BRANCH"],
                                                  "exclude": ["refs/heads/main"]}})
        fails = self.world(main=r).fails()
        self.assertTrue(any("covers the default branch" in f for f in fails), fails)

    def test_vacuous_path_condition_is_not_whole_branch(self):
        # A condition nobody can read as plainly whole-branch counts as
        # path-limited, so a decoy that excludes everything cannot stand
        # in for the whole-branch ruleset.
        for paths in ({"exclude": ["*"]}, {"include": [], "exclude": []}, {}):
            r = main_ruleset(conditions={"ref_name": {"include": ["~DEFAULT_BRANCH"],
                                                      "exclude": []},
                                         "paths": paths})
            fails = self.world(main=r).fails()
            self.assertTrue(any("whole-branch" in f for f in fails), (paths, fails))

    def test_path_limited_ruleset_is_not_whole_branch(self):
        # A genuine path-scoped ruleset also may not carry the
        # whole-branch checks; a wide one must sit beside it.
        r = main_ruleset(conditions={"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []},
                                     "paths": {"include": ["api/*"], "exclude": []}})
        fails = self.world(main=r).fails()
        self.assertTrue(any("whole-branch" in f for f in fails), fails)

    def test_gate_path_without_owner(self):
        lines = ["* @octo"] + [f"{p} @octo" for p in GATE[:-1]]
        w = self.world(codeowners=lines)
        self.assertTrue(any(GATE[-1] in f and "no code owner" in f for f in w.fails()), w.fails())

    def test_unreadable_fails_closed(self):
        w = self.world()
        os.remove(os.path.join(w.fixtures, "repos_octo_widgets_rulesets.json"))
        self.assertTrue(any("cannot be read" in f for f in w.fails()), w.fails())

    def test_reviewing_account_must_own_the_gate(self):
        w = self.world(account={"login": "octo-review", "id": 42})
        fails = w.fails()
        self.assertTrue(all("reviewing account" in f for f in fails), fails)
        self.assertEqual(len(fails), len(GATE))
        lines = ["* @octo"] + [f"{p} @octo @octo-review" for p in GATE]
        w2 = self.world(account={"login": "octo-review", "id": 42}, codeowners=lines)
        self.assertEqual(w2.fails(), [])

    def test_reviewing_account_malformed(self):
        w = self.world(account={"login": "octo-review"})
        self.assertTrue(any("malformed" in f for f in w.fails()), w.fails())


if __name__ == "__main__":
    unittest.main()
