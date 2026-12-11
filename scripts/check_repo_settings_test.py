#!/usr/bin/env python3
# Copyright 2026 Jani Tarvainen
# SPDX-License-Identifier: Apache-2.0
"""Tests of scripts/check-repo-settings.py, on fixture answers. No network.
Run: python3 -I -m unittest discover -s scripts -p 'check_repo_settings_test.py'"""

import contextlib
import importlib.util
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import types
import unittest

sys.dont_write_bytecode = True

_spec = importlib.util.spec_from_file_location(
    "check_repo_settings",
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "check-repo-settings.py"),
)
settings_mod = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(settings_mod)

OWNER_REPO = "octo/widgets"
GATE = settings_mod.GATE_PATHS


def gate_lines(*extra):
    """The default CODEOWNERS lines, with `extra` appended."""
    return ["* @octo"] + [f"{p} @octo" for p in GATE] + list(extra)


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


TAG_ENTRY = {"id": 7, "name": "release tags", "target": "tag"}


def tag_ruleset(**over):
    r = {
        "name": "release tags",
        "target": "tag",
        "enforcement": "active",
        "conditions": {"ref_name": {"include": ["refs/tags/v*", "refs/tags/engine-componentize-js-*"],
                                    "exclude": []}},
        "rules": [{"type": "creation"}, {"type": "update"}, {"type": "deletion"}],
        "bypass_actors": [{"actor_id": 5, "actor_type": "RepositoryRole", "bypass_mode": "always"}],
    }
    r.update(over)
    return r


def environment(**over):
    e = {
        "name": "engine",
        "protection_rules": [
            {"type": "required_reviewers", "reviewers": [{"type": "User", "reviewer": {"login": "octo"}}]},
            {"type": "branch_policy"},
        ],
        "deployment_branch_policy": {"protected_branches": False, "custom_branch_policies": True},
    }
    e.update(over)
    return e


def policies(*names, kind="tag"):
    return {"total_count": len(names), "branch_policies": [{"name": n, "type": kind} for n in names]}


ENV = "repos_octo_widgets_environments_engine.json"
POLICIES = "repos_octo_widgets_environments_engine_deployment-branch-policies.json"
SECRETS = "repos_octo_widgets_environments_engine_secrets.json"


class World:
    """A fixture directory and a CODEOWNERS root, built once per case."""

    def __init__(self, tmp, main=None, codeowners=None, account=None, files=()):
        tmp = tempfile.mkdtemp(prefix="case-", dir=tmp)
        self.fixtures = os.path.join(tmp, "api")
        self.root = os.path.join(tmp, "checkout")
        os.makedirs(self.fixtures)
        os.makedirs(os.path.join(self.root, ".github"))
        os.makedirs(os.path.join(self.root, "api"))
        self.write("repos_octo_widgets.json", {"default_branch": "main"})
        self.list_rulesets({"id": 1, "name": "main", "target": "branch"})
        self.write("repos_octo_widgets_rulesets_1.json", main or main_ruleset())
        self.write("repos_octo_widgets_rulesets_7.json", tag_ruleset())
        self.write(ENV, environment())
        self.write(POLICIES, policies("engine-componentize-js-*"))
        self.write(SECRETS, {"total_count": 0, "secrets": []})
        with open(os.path.join(self.root, ".github", "CODEOWNERS"), "w", encoding="utf-8") as f:
            f.write("\n".join(gate_lines() if codeowners is None else codeowners) + "\n")
        if account:
            with open(os.path.join(self.root, "api", "plugins-review-account"), "w", encoding="utf-8") as f:
                json.dump(account, f)
        for name in files:
            path = os.path.join(self.root, name)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as f:
                f.write("x\n")

    def list_rulesets(self, *entries):
        """The ruleset list: `entries`, then the tag ruleset of the engine tags."""
        self.write("repos_octo_widgets_rulesets.json", list(entries) + [TAG_ENTRY])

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
        self.assertTrue(any(l.startswith("note") and "bypass actors and the secrets of the environment 'engine': "
                            "not checked here" in l and "--bypass" in l for l in lines), lines)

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
        w.list_rulesets(*listed)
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

    def test_a_later_ownerless_line_takes_a_gate_path_from_its_owner(self):
        # GitHub reads the last matching line, and a line with no owner
        # leaves the file unowned.
        lines = gate_lines(".github/workflows/verify.yml")
        fails = self.world(codeowners=lines).fails()
        self.assertTrue(any(".github/workflows/verify.yml" in f for f in fails), fails)

    def test_a_later_broader_line_takes_gate_paths_from_their_owner(self):
        lines = gate_lines(".github/ @someone")
        fails = self.world(codeowners=lines).fails()
        for p in GATE:
            if p.startswith(".github/"):
                self.assertTrue(any(repr(p) in f and ".github/" in f for f in fails), (p, fails))
        self.assertFalse(any("'api/" in f for f in fails), fails)
        lines = gate_lines("/api/ @other")
        fails = self.world(codeowners=lines).fails()
        self.assertTrue(any("api/plugins-blessed*" in f for f in fails), fails)
        lines = gate_lines("*.py @other")
        fails = self.world(codeowners=lines).fails()
        self.assertTrue(any("scripts/check-repo-settings.py" in f for f in fails), fails)

    def test_an_earlier_broader_line_does_not_take_a_gate_path(self):
        lines = [".github/ @someone", "* @octo"] + [f"{p} @octo" for p in GATE]
        self.assertEqual(self.world(codeowners=lines).fails(), [])

    def test_a_later_line_for_another_file_of_a_gate_glob_takes_it(self):
        # The glob covers files beside the stem and stem.json: each one in
        # the checkout is asked about. A line for a file that is not there
        # changes nothing on GitHub.
        gate = gate_lines()
        files = ["api/plugins-blessed.sig", "api/plugins-default-v2.json"]
        fails = self.world(codeowners=gate + ["api/plugins-blessed.sig"], files=files).fails()
        self.assertTrue(any("api/plugins-blessed*" in f for f in fails), fails)
        fails = self.world(codeowners=gate + ["api/plugins-default-v2.json @mallory"], files=files).fails()
        self.assertTrue(any("api/plugins-default*" in f for f in fails), fails)
        self.assertEqual(self.world(codeowners=gate + ["api/plugins-blessed.sig"]).fails(), [])

    def test_a_file_under_a_directory_the_gate_glob_names_is_asked_about(self):
        gate = gate_lines()
        fails = self.world(codeowners=gate + ["*.pub @other"], files=["api/plugins-signers.d/key.pub"]).fails()
        self.assertTrue(any("api/plugins-signers*" in f for f in fails), fails)

    def test_an_owner_is_a_name_or_an_email(self):
        lines = ["* @octo"] + [f"{p} @octo" for p in GATE if p != "api/plugins-blessed*"]
        fails = self.world(codeowners=lines + ["api/plugins-blessed* octo"]).fails()
        self.assertTrue(any("api/plugins-blessed*" in f and "no code owner" in f for f in fails), fails)
        self.assertEqual(self.world(codeowners=lines + ["api/plugins-blessed* dev@example.com"]).fails(), [])
        self.assertEqual(self.world(codeowners=lines + ["api/plugins-blessed* @octo/gate-team"]).fails(), [])

    def test_a_line_with_a_token_that_is_not_an_owner_owns_nothing(self):
        # GitHub skips a line it cannot parse, or keeps it with an owner it
        # cannot use. Either way the line gives no owner, and as the last
        # match it leaves a gate path without one.
        lines = ["* @octo"] + [f"{p} @octo" for p in GATE if p != "api/plugins-blessed*"]
        fails = self.world(codeowners=lines + ["api/plugins-blessed* @octo not,an-owner"]).fails()
        self.assertTrue(any("api/plugins-blessed*" in f and "no code owner" in f for f in fails), fails)
        for later in (".github/ @someone bad,token", ".github/ @foo_bar"):
            fails = self.world(codeowners=gate_lines(later)).fails()
            self.assertTrue(any(".github/workflows/verify.yml" in f for f in fails), (later, fails))

    def test_a_directory_only_line_and_a_root_star_reach_as_github_reads_them(self):
        gate = gate_lines()
        self.assertEqual(self.world(codeowners=gate + ["CODEOWNERS/ @x"]).fails(), [])
        fails = self.world(codeowners=gate + ["/* @x"]).fails()
        self.assertFalse(any(".github/" in f for f in fails), fails)

    def test_a_codeowners_file_that_is_not_text_cannot_be_read(self):
        w = self.world()
        with open(os.path.join(w.root, ".github", "CODEOWNERS"), "wb") as f:
            f.write(b"* @octo\n\xff\xfe bad\n")
        self.assertTrue(any("CODEOWNERS" in f for f in w.fails()), w.fails())

    def test_a_dir_star_line_does_not_reach_nested_paths(self):
        # GitHub: docs/* owns docs/a.md but not docs/x/b.md.
        lines = gate_lines(".github/* @someone")
        fails = self.world(codeowners=lines).fails()
        self.assertTrue(any("'.github/CODEOWNERS'" in f for f in fails), fails)
        self.assertFalse(any(".github/workflows/" in f for f in fails), fails)

    def test_double_star_question_mark_and_anchors(self):
        gate = gate_lines()
        fails = self.world(codeowners=gate + ["**/verify.yml @x"]).fails()
        self.assertTrue(any(".github/workflows/verify.yml" in f for f in fails), fails)
        fails = self.world(codeowners=gate + ["?cripts/ @x"]).fails()
        self.assertTrue(any("scripts/check-repo-settings.py" in f for f in fails), fails)
        self.assertTrue(any("scripts/check_repo_settings_test.py" in f for f in fails), fails)
        self.assertEqual(self.world(codeowners=gate + ["x/.github/ @x"]).fails(), [])

    def test_a_ruleset_with_malformed_rules_or_conditions_cannot_be_read(self):
        for over in ({"rules": ["x"]}, {"rules": "x"}, {"conditions": "x"},
                     {"conditions": {"ref_name": "x"}},
                     {"rules": [{"type": "required_status_checks", "parameters": ["x"]}]}):
            fails = self.world(main=main_ruleset(**over)).fails()
            self.assertTrue(any("cannot be read" in f for f in fails), (over, fails))

    def test_a_ruleset_naming_the_default_branch_by_ref_covers_it(self):
        r = main_ruleset(conditions={"ref_name": {"include": ["refs/heads/main"], "exclude": []}})
        self.assertEqual(self.world(main=r).fails(), [])

    def test_an_evaluate_ruleset_is_not_protection(self):
        w = self.world(main=main_ruleset(enforcement="evaluate"))
        self.assertTrue(any("whole-branch" in f for f in w.fails()), w.fails())

    def test_required_checks_join_across_whole_branch_rulesets(self):
        r = main_ruleset()
        for x in r["rules"]:
            if x["type"] == "required_status_checks":
                x["parameters"]["required_status_checks"] = []
        second = main_ruleset(name="checks", rules=[{"type": "required_status_checks",
                                                     "parameters": {"required_status_checks": [{"context": "verify"}]}}])
        w = self.world(main=r)
        w.list_rulesets({"id": 1, "name": "main", "target": "branch"},
                        {"id": 2, "name": "checks", "target": "branch"})
        w.write("repos_octo_widgets_rulesets_2.json", second)
        self.assertEqual(w.fails(), [])

    def test_a_run_with_no_repository_named_fails(self):
        w = self.world()
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            status = settings_mod.main(["--repo", "", "--fixtures", w.fixtures])
        self.assertEqual(status, 1)
        self.assertIn("no repository named", out.getvalue())

    def test_the_ok_lines_name_the_repository(self):
        status, lines = self.world().run_main()
        self.assertEqual(status, 0, lines)
        self.assertTrue(any(l.startswith("ok") and OWNER_REPO in l for l in lines), lines)
        status, lines = self.world().run_main("--bypass")
        self.assertTrue(any(l.startswith("ok") and OWNER_REPO in l for l in lines), lines)

    def test_a_ruleset_entry_without_a_known_target_cannot_be_read(self):
        # Only tag and push rulesets are skipped; a missing or unknown
        # target is not taken to mean "not a branch ruleset".
        for entry in ({"id": 2, "name": "sneaky"}, {"id": 2, "name": "sneaky", "target": None},
                      {"id": 2, "name": "sneaky", "target": "newkind"}):
            w = self.world()
            w.write("repos_octo_widgets_rulesets.json", [{"id": 1, "name": "main", "target": "branch"}, entry])
            self.assertTrue(any("cannot be read" in f for f in w.fails(bypass=True)), (entry, w.fails(bypass=True)))
            self.assertTrue(any("cannot be read" in f for f in w.fails()), (entry, w.fails()))
        w = self.world()
        w.list_rulesets({"id": 1, "name": "main", "target": "branch"},
                        {"id": 3, "name": "pushes", "target": "push"})
        self.assertEqual(w.fails(bypass=True), [])
        self.assertEqual(w.fails(), [])

    def test_a_dir_star_slash_line_reaches_only_under_subdirectories(self):
        fails = self.world(codeowners=gate_lines(".github/*/ @x")).fails()
        self.assertFalse(any("'.github/CODEOWNERS'" in f for f in fails), fails)
        self.assertTrue(any(".github/workflows/verify.yml" in f for f in fails), fails)

    def test_a_token_is_never_sent_over_plain_http(self):
        w = self.world()
        out = io.StringIO()
        old = os.environ.get("GITHUB_TOKEN")
        os.environ["GITHUB_TOKEN"] = "secret-value"
        try:
            with contextlib.redirect_stdout(out):
                status = settings_mod.main(["--repo", OWNER_REPO, "--base-url", "http://api.example", "--bypass"])
        finally:
            if old is None:
                del os.environ["GITHUB_TOKEN"]
            else:
                os.environ["GITHUB_TOKEN"] = old
        self.assertEqual(status, 1)
        self.assertIn("https", out.getvalue())

    def test_force_push_must_be_blocked(self):
        r = main_ruleset()
        r["rules"] = [x for x in r["rules"] if x["type"] != "non_fast_forward"]
        fails = self.world(main=r).fails()
        self.assertTrue(any("force-push is not blocked" in f for f in fails), fails)

    def test_an_owner_has_the_shape_github_reads(self):
        others = [f"{p} @octo" for p in GATE if p != "api/plugins-blessed*"]
        for bad in ("@octo;", "@octo,", "@oc!to", "@/", "@-octo", "@octo/", "a@b", "@"):
            fails = self.world(codeowners=["* @octo"] + others + [f"api/plugins-blessed* {bad}"]).fails()
            self.assertTrue(any("api/plugins-blessed*" in f and "no code owner" in f for f in fails), (bad, fails))
        for good in ("@octo", "@octo-cat", "@acme/gate-team", "@acme/gate_team.x", "dev@example.com"):
            self.assertEqual(self.world(codeowners=["* @octo"] + others + [f"api/plugins-blessed* {good}"]).fails(),
                             [], good)

    def test_a_rule_type_that_is_not_text_cannot_be_read(self):
        r = main_ruleset()
        r["rules"].append({"type": ["x"]})
        fails = self.world(main=r).fails()
        self.assertTrue(any("cannot be read" in f for f in fails), fails)

    def test_a_codeowners_file_github_will_not_load_owns_nothing(self):
        # GitHub ignores a CODEOWNERS file of 3 MB or more.
        w = self.world()
        with open(os.path.join(w.root, ".github", "CODEOWNERS"), "a", encoding="utf-8") as f:
            f.write("# " + "x" * (3 * 1024 * 1024) + "\n")
        self.assertTrue(any("CODEOWNERS" in f and "3 MB" in f for f in w.fails()), w.fails())

    def test_the_ruleset_list_asks_for_a_full_page(self):
        asked = []

        class Recording(settings_mod.Source):
            def get(self, path, params=None):
                asked.append((path, params))
                return super().get(path, params)

        w = self.world()
        settings_mod.check(types.SimpleNamespace(repo=OWNER_REPO, bypass=False),
                           Recording("unused", w.fixtures, None), w.root)
        self.assertIn(("/repos/octo/widgets/rulesets", {"per_page": settings_mod.PAGE_SIZE}), asked)

    def test_an_answer_with_a_next_page_cannot_be_read(self):
        class Answer(io.BytesIO):
            headers = {"Link": '<https://api.example/x?page=2>; rel="next"'}

            def __enter__(self):
                return self

            def __exit__(self, *a):
                return False

        real = settings_mod.urllib.request.urlopen
        settings_mod.urllib.request.urlopen = lambda req, timeout: Answer(b"[]")
        try:
            with self.assertRaises(settings_mod.Unreadable):
                settings_mod.Source("https://api.example", None, None).get("/x")
        finally:
            settings_mod.urllib.request.urlopen = real

    def test_a_review_account_file_that_is_not_an_object_is_malformed(self):
        w = self.world()
        with open(os.path.join(w.root, "api", "plugins-review-account"), "w", encoding="utf-8") as f:
            json.dump(["x"], f)
        self.assertTrue(any("malformed" in f for f in w.fails()), w.fails())

    def test_an_exclude_says_why_the_ruleset_does_not_count(self):
        r = main_ruleset(conditions={"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": ["refs/heads/gh-pages"]}})
        fails = self.world(main=r).fails()
        self.assertTrue(any("exclude" in f for f in fails), fails)

    def test_the_repository_codeowners_holds(self):
        here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        with open(os.path.join(here, ".github", "CODEOWNERS"), encoding="utf-8") as f:
            lines = f.read().splitlines()
        self.assertEqual(self.world(codeowners=lines).fails(), [])

    def test_the_check_and_its_tests_are_gate_paths(self):
        self.assertIn("scripts/check-repo-settings.py", GATE)
        self.assertIn("scripts/check_repo_settings_test.py", GATE)

    def test_the_merge_train_files_are_gate_paths(self):
        for path in [".github/merge-train.json", ".github/workflows/merge-train.yml",
                     "scripts/merge-train.py", "scripts/merge_train_test.py"]:
            self.assertIn(path, GATE)

    def test_the_engine_release_files_are_gate_paths(self):
        # The workflow that builds and publishes the plugin engine, the tree
        # it builds it with, the laws its build answers, and the check it
        # holds the engine to.
        for path in [".github/workflows/engine.yml", "console/xtask/src/engine.rs",
                     "tools/engine/build.mjs", "tools/engine/laws.mjs",
                     "tools/engine/package-lock.json", "tools/engine/package.json"]:
            self.assertIn(path, GATE)

    def test_the_engine_and_plugin_wit_are_gate_paths(self):
        # The contract the engine is built for, and the one a plugin calls.
        for path in ["api/engine/", "api/wit/"]:
            self.assertIn(path, GATE)

    def test_a_codeowners_without_the_vetted_list_line_fails_naming_it(self):
        # The vetted list's schema and samples are gate files: a CODEOWNERS
        # that drops their line fails, and the failure names the glob.
        self.assertIn("api/vetted-list*", GATE)
        lines = ["* @octo"] + [f"{p} @octo" for p in GATE if p != "api/vetted-list*"]
        fails = self.world(codeowners=lines).fails()
        self.assertTrue(any("api/vetted-list*" in f and "no code owner" in f for f in fails), fails)
        self.assertEqual(self.world(codeowners=lines + ["api/vetted-list* @octo"]).fails(), [])

    def test_a_gate_directory_without_its_own_line_has_no_owner(self):
        for gate in ("api/wit/", "api/engine/"):
            lines = ["* @octo"] + [f"{p} @octo" for p in GATE if p != gate]
            fails = self.world(codeowners=lines).fails()
            self.assertTrue(any(repr(gate) in f and "no code owner" in f for f in fails), (gate, fails))

    def test_a_later_line_for_a_file_under_a_gate_directory_takes_it(self):
        # A directory gate covers every file under it in the checkout: each
        # one is asked about, as GitHub reads the file. A later line for one
        # of them takes the gate from its own line.
        files = ["api/wit/plugin.wit", "api/wit/deps/x.wit", "api/engine/engine.wit"]
        gate = gate_lines()
        fails = self.world(codeowners=gate + ["*.wit @other"], files=files).fails()
        self.assertTrue(any("'api/wit/'" in f and "*.wit" in f for f in fails), fails)
        self.assertTrue(any("'api/engine/'" in f and "*.wit" in f for f in fails), fails)
        fails = self.world(codeowners=gate + ["api/wit/plugin.wit @mallory"], files=files).fails()
        self.assertTrue(any("'api/wit/'" in f for f in fails), fails)
        self.assertFalse(any("'api/engine/'" in f for f in fails), fails)
        fails = self.world(codeowners=gate + ["api/wit/deps/ @x"], files=files).fails()
        self.assertTrue(any("'api/wit/'" in f for f in fails), fails)
        self.assertEqual(self.world(codeowners=gate, files=files).fails(), [])

    def test_an_earlier_broader_line_does_not_take_a_gate_directory(self):
        files = ["api/wit/plugin.wit", "api/wit/deps/x.wit", "api/engine/engine.wit"]
        lines = ["api/ @someone", "* @octo"] + [f"{p} @octo" for p in GATE]
        self.assertEqual(self.world(codeowners=lines, files=files).fails(), [])

    def test_the_workflow_keeps_no_credentials_in_the_checkout(self):
        here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        with open(os.path.join(here, ".github", "workflows", "repo-settings.yml"), encoding="utf-8") as f:
            lines = [l.strip() for l in f]
        at = next(i for i, l in enumerate(lines) if "actions/checkout@" in l)
        self.assertEqual(lines[at + 1:at + 3], ["with:", "persist-credentials: false"])

    def test_a_full_page_of_rulesets_is_unreadable(self):
        w = self.world()
        listed = [{"id": 1, "name": "main", "target": "branch"}]
        listed += [{"id": 1000 + i, "name": f"t{i}", "target": "tag"} for i in range(settings_mod.PAGE_SIZE - 1)]
        w.write("repos_octo_widgets_rulesets.json", listed)
        self.assertTrue(any("cannot be read" in f and "full page" in f for f in w.fails()), w.fails())
        self.assertTrue(any("cannot be read" in f for f in w.fails(bypass=True)), w.fails(bypass=True))

    def test_a_ruleset_list_that_is_not_a_list_is_unreadable(self):
        w = self.world()
        w.write("repos_octo_widgets_rulesets.json", {"message": "Not Found"})
        self.assertTrue(any("cannot be read" in f for f in w.fails()), w.fails())

    def test_a_tag_ruleset_is_read_for_the_engine_tags_only(self):
        # Both runs read a tag ruleset's detail for the engine tags, and one
        # they cannot read (no fixture exists for 9) fails.
        w = self.world()
        w.list_rulesets({"id": 1, "name": "main", "target": "branch"}, {"id": 9, "name": "tags", "target": "tag"})
        self.assertTrue(any("tag rules cannot be read" in f for f in w.fails(bypass=True)), w.fails(bypass=True))
        self.assertTrue(any("tag rules cannot be read" in f for f in w.fails()), w.fails())
        # A tag ruleset that names the default branch is no protection of it.
        w = self.world()
        w.write("repos_octo_widgets_rulesets.json", [TAG_ENTRY])
        w.write("repos_octo_widgets_rulesets_7.json",
                tag_ruleset(conditions={"ref_name": {"include": ["~DEFAULT_BRANCH", "~ALL"], "exclude": []}},
                            rules=main_ruleset()["rules"] + [{"type": "creation"}, {"type": "update"}]))
        self.assertEqual(w.fails(), ["no branch ruleset covers the default branch 'main'"])

    def test_the_engine_tags_need_a_tag_ruleset(self):
        # GitHub reads `?` and `[...]` as one character and a `*` as
        # stopping at a slash, so those patterns leave most engine tags out.
        for include in (["refs/tags/v*"], ["refs/tags/engine-componentize-js-0*"], ["refs/heads/*"], [],
                        ["refs/tags/engine-componentize-js-?"], ["refs/tags/engine-componentize-js-[*]"],
                        ["refs/tags/engine-componentize-js-[0-9]*"], ["refs/*"], ["*"], ["refs/tags/*-js-*"],
                        ["refs/tags/engine-componentize-js-*.*.*"], ["~DEFAULT_BRANCH"], [None]):
            w = self.world()
            w.write("repos_octo_widgets_rulesets_7.json",
                    tag_ruleset(conditions={"ref_name": {"include": include, "exclude": []}}))
            self.assertEqual(w.fails(), [f"no active tag ruleset covers {settings_mod.ENGINE_TAGS}: "
                                         "any account that can push could cut an engine tag"], include)
        for include in (["refs/tags/*"], ["~ALL"], ["refs/tags/engine-*"], ["refs/tags/engine-componentize-js-*"],
                        ["refs/**"], ["**"], ["refs/tags/**"], ["refs/tags/engine-componentize-js-**"]):
            w = self.world()
            w.write("repos_octo_widgets_rulesets_7.json",
                    tag_ruleset(conditions={"ref_name": {"include": include, "exclude": []}}))
            self.assertEqual(w.fails(), [], include)

    def test_a_disabled_or_excluding_tag_ruleset_does_not_cover_the_engine_tags(self):
        w = self.world()
        w.write("repos_octo_widgets_rulesets_7.json", tag_ruleset(enforcement="evaluate"))
        self.assertTrue(any("no active tag ruleset" in f for f in w.fails()), w.fails())
        w = self.world()
        w.write("repos_octo_widgets_rulesets_7.json",
                tag_ruleset(conditions={"ref_name": {"include": ["refs/tags/*"],
                                                     "exclude": ["refs/tags/engine-componentize-js-9*"]}}))
        self.assertTrue(any("no active tag ruleset" in f for f in w.fails()), w.fails())
        w = self.world()
        w.write("repos_octo_widgets_rulesets.json", [{"id": 1, "name": "main", "target": "branch"}])
        self.assertTrue(any("no active tag ruleset" in f for f in w.fails()), w.fails())

    def test_the_engine_tags_restrict_creation_update_and_deletion(self):
        for kind in ("creation", "update", "deletion"):
            w = self.world()
            rules = [{"type": k} for k in ("creation", "update", "deletion") if k != kind]
            w.write("repos_octo_widgets_rulesets_7.json", tag_ruleset(rules=rules))
            self.assertEqual(w.fails(), [f"the engine tags {settings_mod.ENGINE_TAGS}: their {kind} is not restricted"])
        # Two rulesets that cover the tags restrict them together.
        w = self.world()
        w.write("repos_octo_widgets_rulesets_7.json", tag_ruleset(rules=[{"type": "creation"}]))
        w.list_rulesets({"id": 1, "name": "main", "target": "branch"}, {"id": 8, "name": "engine", "target": "tag"})
        w.write("repos_octo_widgets_rulesets_8.json",
                tag_ruleset(name="engine", rules=[{"type": "update"}, {"type": "deletion"}],
                            conditions={"ref_name": {"include": ["refs/tags/engine-*"], "exclude": []}}))
        self.assertEqual(w.fails(), [])

    def test_the_engine_environment_admits_the_engine_tags(self):
        for listed in (policies("v*"), policies("engine-componentize-js-*", kind="branch"),
                       policies("engine-componentize-js-0.23.0"), policies("engine-componentize-js-*.*.*-*"),
                       {"total_count": 1, "branch_policies": [{"name": "engine-componentize-js-*"}]}):
            w = self.world()
            w.write(POLICIES, listed)
            fails = w.fails()
            self.assertEqual(len(fails), 1, (listed, fails))
            self.assertIn("admits no engine tag", fails[0])
        for names in (("engine-componentize-js-*",), ("*",), ("v*", "engine-*")):
            w = self.world()
            w.write(POLICIES, policies(*names))
            self.assertEqual(w.fails(), [], names)

    def test_the_engine_environment_waits_for_a_reviewer(self):
        w = self.world()
        w.write(ENV, environment(protection_rules=[{"type": "branch_policy"}]))
        self.assertEqual(w.fails(), ["the environment 'engine' does not wait for a reviewer"])
        w = self.world()
        w.write(ENV, environment(protection_rules=[{"type": "required_reviewers", "reviewers": []}]))
        self.assertEqual(w.fails(), ["the environment 'engine' does not wait for a reviewer"])

    def test_the_engine_environment_must_exist(self):
        # The release environment is not read in its place.
        w = self.world()
        os.remove(os.path.join(w.fixtures, ENV))
        w.write("repos_octo_widgets_environments_release.json", environment(name="release"))
        fails = w.fails()
        self.assertEqual(len(fails), 1, fails)
        self.assertIn("the environment 'engine' is missing or unread", fails[0])

    def test_engine_tag_rulesets_admit_only_the_admin_role(self):
        others = ({"actor_id": 4, "actor_type": "RepositoryRole", "bypass_mode": "always"},
                  {"actor_id": 1, "actor_type": "Team", "bypass_mode": "always"},
                  {"actor_id": 9, "actor_type": "Integration", "bypass_mode": "always"},
                  {"actor_id": None, "actor_type": "DeployKey", "bypass_mode": "always"},
                  {"actor_id": 1, "actor_type": "OrganizationAdmin", "bypass_mode": "always"},
                  {"actor_id": "5", "actor_type": "RepositoryRole", "bypass_mode": "always"})
        admin = tag_ruleset()["bypass_actors"][0]
        for actor in others:
            w = self.world()
            w.write("repos_octo_widgets_rulesets_7.json", tag_ruleset(bypass_actors=[admin, actor]))
            self.assertEqual(w.fails(bypass=True),
                             [f"the engine tags' ruleset 'release tags': bypass actors other than the admin role: {[actor]}"])
            # CI's token cannot read the list: the default run leaves it out.
            self.assertEqual(w.fails(), [])
        for actors in ([], [admin], [dict(admin, bypass_mode="pull_request")]):
            w = self.world()
            w.write("repos_octo_widgets_rulesets_7.json", tag_ruleset(bypass_actors=actors))
            self.assertEqual(w.fails(bypass=True), [], actors)
        for r in (tag_ruleset(bypass_actors=None), {k: v for k, v in tag_ruleset().items() if k != "bypass_actors"},
                  tag_ruleset(bypass_actors=["admin"])):
            w = self.world()
            w.write("repos_octo_widgets_rulesets_7.json", r)
            self.assertEqual(w.fails(bypass=True),
                             ["the engine tags' ruleset 'release tags': the bypass actor list is not readable"])

    def test_a_tag_ruleset_that_does_not_cover_the_engine_tags_may_name_others(self):
        w = self.world()
        w.list_rulesets({"id": 1, "name": "main", "target": "branch"}, {"id": 8, "name": "v tags", "target": "tag"})
        w.write("repos_octo_widgets_rulesets_8.json",
                tag_ruleset(name="v tags", conditions={"ref_name": {"include": ["refs/tags/v*"], "exclude": []}},
                            bypass_actors=[{"actor_id": 1, "actor_type": "Team", "bypass_mode": "always"}]))
        self.assertEqual(w.fails(bypass=True), [])

    def test_the_bypass_run_fails_when_no_tag_ruleset_covers_the_engine_tags(self):
        w = self.world()
        w.write("repos_octo_widgets_rulesets.json", [{"id": 1, "name": "main", "target": "branch"}])
        self.assertTrue(any("no active tag ruleset" in f for f in w.fails(bypass=True)), w.fails(bypass=True))

    def test_the_engine_environment_holds_no_secret(self):
        w = self.world()
        w.write(SECRETS, {"total_count": 1, "secrets": [{"name": "MINISIGN_SECRET_KEY"}]})
        self.assertEqual(w.fails(bypass=True),
                         ["the environment 'engine' holds 1 secrets, and no engine run needs one: ['MINISIGN_SECRET_KEY']"])
        self.assertEqual(w.fails(), [])
        w = self.world()
        w.write(SECRETS, {"total_count": 1, "secrets": []})
        self.assertEqual(len(w.fails(bypass=True)), 1, w.fails(bypass=True))
        for listed in ({"message": "Not Found"}, [], {"secrets": []}, {"total_count": 0}, {"total_count": "0", "secrets": []}):
            w = self.world()
            w.write(SECRETS, listed)
            fails = w.fails(bypass=True)
            self.assertEqual(len(fails), 1, (listed, fails))
            self.assertIn("the secrets of the environment cannot be read", fails[0])
        w = self.world()
        os.remove(os.path.join(w.fixtures, SECRETS))
        self.assertTrue(any("secrets of the environment cannot be read" in f for f in w.fails(bypass=True)))
        self.assertEqual(w.fails(), [])

    def test_the_engine_environment_needs_its_own_tag_policy(self):
        for policy in (None, {"protected_branches": True, "custom_branch_policies": False}):
            w = self.world()
            w.write(ENV, environment(deployment_branch_policy=policy))
            os.remove(os.path.join(w.fixtures, POLICIES))
            fails = w.fails()
            self.assertEqual(len(fails), 1, (policy, fails))
            self.assertIn("has no tag policy of its own", fails[0])

    def test_an_unreadable_environment_fails_closed(self):
        w = self.world()
        os.remove(os.path.join(w.fixtures, ENV))
        self.assertTrue(any("environment cannot be read" in f for f in w.fails()), w.fails())
        w = self.world()
        os.remove(os.path.join(w.fixtures, POLICIES))
        self.assertTrue(any("environment cannot be read" in f for f in w.fails()), w.fails())
        for listed in ({"total_count": 101, "branch_policies": [{"name": "*", "type": "tag"}]},
                       {"message": "Not Found"}, ["*"], {"branch_policies": ["*"]}):
            w = self.world()
            w.write(POLICIES, listed)
            self.assertTrue(any("environment cannot be read" in f for f in w.fails()), (listed, w.fails()))
        w = self.world()
        w.write(ENV, environment(protection_rules="none"))
        self.assertTrue(any("environment cannot be read" in f for f in w.fails()), w.fails())

    def test_the_engine_publishes_in_the_engine_environment(self):
        here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        with open(os.path.join(here, ".github", "workflows", "engine.yml"), encoding="utf-8") as f:
            lines = [l.rstrip("\n") for l in f]
        at = lines.index("  publish:")
        end = next((i for i in range(at + 1, len(lines)) if lines[i].startswith("  ") and not lines[i].startswith("   ")),
                   len(lines))
        job = lines[at:end]
        self.assertIn("    environment: engine", job)
        # No other job enters an environment, and none names a secret.
        self.assertEqual([l for l in lines if l.strip().startswith("environment:")], ["    environment: engine"])
        self.assertFalse([l for l in lines if "secrets." in l], "engine.yml names a secret")
        with open(os.path.join(here, ".github", "workflows", "repo-settings.yml"), encoding="utf-8") as f:
            self.assertIn("  actions: read", [l.rstrip("\n") for l in f])

    def test_malformed_answers_say_they_cannot_be_read(self):
        w = self.world()
        w.write("repos_octo_widgets_rulesets.json", ["not a ruleset"])
        self.assertTrue(any("cannot be read" in f for f in w.fails()), w.fails())
        w = self.world()
        w.write("repos_octo_widgets_rulesets_1.json", ["not a ruleset"])
        self.assertTrue(any("cannot be read" in f for f in w.fails()), w.fails())
        r = main_ruleset()
        for x in r["rules"]:
            if x["type"] == "required_status_checks":
                x["parameters"] = None
        r["rules"].append({"type": "deletion", "parameters": None})
        fails = self.world(main=r).fails()
        self.assertTrue(any("'verify' is not required" in f for f in fails), fails)

    def test_bypass_run_checks_every_branch_ruleset(self):
        # A ruleset that reaches main by ~ALL with an exclude, or one on
        # another branch: --bypass checks them all, the simpler closed side.
        w = self.world()
        other = main_ruleset(name="all", conditions={"ref_name": {"include": ["~ALL"], "exclude": ["refs/heads/gh-pages"]}},
                             bypass_actors=[{"actor_id": 1, "actor_type": "Team"}])
        w.list_rulesets({"id": 1, "name": "main", "target": "branch"},
                        {"id": 2, "name": "all", "target": "branch"})
        w.write("repos_octo_widgets_rulesets_2.json", other)
        fails = w.fails(bypass=True)
        self.assertTrue(any("'all'" in f and "bypass actors" in f for f in fails), fails)
        other["bypass_actors"] = []
        w.write("repos_octo_widgets_rulesets_2.json", other)
        status, lines = w.run_main("--bypass")
        self.assertEqual(status, 0, lines)
        self.assertTrue(any(l.startswith("ok") and "2 branch rulesets" in l for l in lines), lines)

    def test_a_branch_ruleset_names_each_vxy_branch_exactly(self):
        # The engine workflow counts a vX.Y branch whose rules block its
        # deletion and force pushes and require a pull request. A ruleset
        # that reaches vX.Y branches by a pattern gives those rules to a
        # branch any account that can push creates, at any commit, so the
        # pattern is refused whatever the ruleset's enforcement or exclude.
        for include in (["refs/heads/v*"], ["refs/heads/v*.*"], ["refs/heads/v[0-9].[0-9]"], ["refs/heads/v?.?"],
                        ["refs/heads/v2.*"], ["refs/heads/v2.1*"], ["refs/heads/v10.?"], ["refs/heads/*"],
                        ["refs/heads/**"], ["refs/**"], ["**"], ["~ALL"], ["refs/heads/{v2.1,v2.2}"],
                        ["refs/heads/main", "refs/heads/v2.*"], [None]):
            for enforcement in ("active", "evaluate", "disabled"):
                w = self.world()
                w.list_rulesets({"id": 1, "name": "main", "target": "branch"},
                                {"id": 2, "name": "branches", "target": "branch"})
                w.write("repos_octo_widgets_rulesets_2.json",
                        main_ruleset(name="branches", enforcement=enforcement,
                                     conditions={"ref_name": {"include": include, "exclude": ["refs/heads/v1.0"]}}))
                self.assertEqual(w.fails(), [f"the branch ruleset 'branches' reaches vX.Y branches by the pattern "
                                             f"{include[-1]!r}, not by their names: a branch any account that can push "
                                             "creates under it, at any commit, would count as protected for an "
                                             "engine tag"], (include, enforcement))
        for include in (["refs/heads/v2.1"], ["refs/heads/v2.1", "refs/heads/v2.2"], ["refs/heads/feature/*"],
                        ["refs/heads/release-*"], ["refs/heads/refactor/coding-standard-v2"], ["~DEFAULT_BRANCH"],
                        ["refs/heads/va*"], ["refs/heads/v2-*"], ["refs/heads/v2.1-*"], ["refs/tags/*"], []):
            w = self.world()
            w.list_rulesets({"id": 1, "name": "main", "target": "branch"},
                            {"id": 2, "name": "branches", "target": "branch"})
            w.write("repos_octo_widgets_rulesets_2.json",
                    main_ruleset(name="branches", conditions={"ref_name": {"include": include, "exclude": []}}))
            self.assertEqual(w.fails(), [], include)

    def test_the_token_is_not_sent_on_a_redirect(self):
        src = settings_mod.Source("https://api.example", None, "secret-value")
        req = src.request("/repos/octo/widgets", None)
        self.assertNotIn("Authorization", req.headers)
        self.assertEqual(req.unredirected_hdrs.get("Authorization"), "Bearer secret-value")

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


HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
VERIFY_FLAGS = ["--signer-workflow", "--source-ref refs/tags/", "--source-digest", "--deny-self-hosted-runners"]


def engine_step(name):
    """The `run` script of the step of engine.yml whose name starts with `name`."""
    with open(os.path.join(HERE, ".github", "workflows", "engine.yml"), encoding="utf-8") as f:
        lines = f.read().split("\n")
    at = next(i for i, l in enumerate(lines) if l.startswith(f"      - name: {name}"))
    run = next(i for i in range(at + 1, len(lines)) if lines[i] == "        run: |")
    body = []
    for l in lines[run + 1:]:
        if l.strip() and not l.startswith("          "):
            break
        body.append(l[10:])
    return "\n".join(body) + "\n"


class EngineWorkflow(unittest.TestCase):
    """The engine workflow's own steps: the notes it publishes, and the
    guard of the tag, run with bash on a real git history and recorded
    API answers."""

    def test_the_notes_and_the_docs_give_the_whole_verify_command(self):
        step = engine_step("verify the engine's provenance, then publish it")
        verify = "".join(l for l in step.splitlines() if l.lstrip().startswith(("verify=", "verify+=")))
        for flag in VERIFY_FLAGS:
            self.assertIn(flag, verify)
        self.assertIn('"    $verify"', step)
        with open(os.path.join(HERE, "host", "docs", "tools-releases.md"), encoding="utf-8") as f:
            docs = f.read()
        section = docs[docs.index("### The plugin engine"):docs.index("### Prereleases")]
        command = section[section.index("gh attestation verify"):]
        command = command[:command.index("```")]
        for flag in VERIFY_FLAGS:
            self.assertIn(flag, command)

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="engine-guard-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.repo = os.path.join(self.tmp, "repo")
        self.api = os.path.join(self.tmp, "api")
        bin_dir = os.path.join(self.tmp, "bin")
        for d in (self.repo, self.api, bin_dir):
            os.makedirs(d)
        # curl answers from the recorded files: the path after the
        # repository, / as _, without the query; a missing file fails as a
        # 404 does.
        with open(os.path.join(bin_dir, "curl"), "w", encoding="utf-8") as f:
            f.write('#!/bin/bash\nurl=${!#}\npath=${url#https://api.github.com/repos/octo/widgets/}\n'
                    'path=${path%%\\?*}\nf="$ENGINE_API/${path//\\//_}.json"\n'
                    '[ -f "$f" ] || exit 22\ncat "$f"\n')
        os.chmod(os.path.join(bin_dir, "curl"), 0o755)
        self.env = {"PATH": bin_dir + os.pathsep + os.environ.get("PATH", "/usr/bin:/bin"),
                    "HOME": self.tmp, "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_NOSYSTEM": "1",
                    "ENGINE_API": self.api, "GH_TOKEN": "t", "REPO": "octo/widgets", "ACTOR": "octo",
                    "TAG": "engine-componentize-js-0.23.0"}
        self.git("init", "-q")
        os.makedirs(os.path.join(self.repo, "host"))
        self.commits = []
        for n in range(3):
            with open(os.path.join(self.repo, "host", "versions.env"), "w", encoding="utf-8") as f:
                f.write(f"# {n}\nENGINE_COMPONENTIZE_JS_VERSION=0.23.0\n")
            self.git("add", "-A")
            self.git("-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "-m", f"c{n}")
            self.commits.append(self.git("rev-parse", "HEAD"))
        self.answer("collaborators_octo_permission", {"permission": "admin"})

    def git(self, *args):
        return subprocess.run(["git", "-C", self.repo, *args], env=self.env, check=True,
                              capture_output=True, text=True).stdout.strip()

    def answer(self, name, obj):
        with open(os.path.join(self.api, name + ".json"), "w", encoding="utf-8") as f:
            json.dump(obj, f)

    def branch(self, name, commit, rules=None):
        """origin/<name> at commit `commit`, with the rules GitHub gives for it."""
        self.git("update-ref", f"refs/remotes/origin/{name}", self.commits[commit])
        if rules is not None:
            self.answer(f"rules_branches_{name}", [{"type": t, "ruleset_id": 1} for t in rules])

    def guard(self, head=2):
        """Run the step at commit `head`: its exit status and output."""
        self.git("checkout", "-q", "--detach", self.commits[head])
        script = os.path.join(self.tmp, "guard.sh")
        with open(script, "w", encoding="utf-8") as f:
            f.write(engine_step("the tag names the pinned componentize-js"))
        r = subprocess.run(["bash", "--noprofile", "--norc", "-eo", "pipefail", script], cwd=self.repo,
                           env=self.env, capture_output=True, text=True)
        return r.returncode, r.stdout + r.stderr

    PROTECTED = ["deletion", "non_fast_forward", "pull_request", "required_status_checks"]

    def test_a_tag_on_protected_main_passes(self):
        self.branch("main", 2, self.PROTECTED)
        status, out = self.guard()
        self.assertEqual(status, 0, out)
        self.assertIn("is on main, pushed by octo", out)

    def test_a_tag_on_a_protected_vxy_branch_passes(self):
        self.branch("main", 0, self.PROTECTED)
        self.branch("v2.1", 2, self.PROTECTED[:3])
        status, out = self.guard()
        self.assertEqual(status, 0, out)
        self.assertIn("is on v2.1", out)

    def test_a_vxy_branch_without_its_rules_is_refused(self):
        # Any account that can push can create v9.9 at any commit.
        self.branch("main", 0, self.PROTECTED)
        self.branch("v9.9", 2, [])
        status, out = self.guard()
        self.assertEqual(status, 1, out)
        self.assertIn("is on v9.9, whose rules lack: deletion non_fast_forward pull_request", out)
        self.assertIn("is not on main or a protected vX.Y branch", out)
        for missing in ("deletion", "non_fast_forward", "pull_request"):
            self.branch("v9.9", 2, [t for t in self.PROTECTED if t != missing])
            status, out = self.guard()
            self.assertEqual(status, 1, (missing, out))
            self.assertIn(f"whose rules lack: {missing}", out)

    def test_main_without_its_rules_is_refused(self):
        self.branch("main", 2, ["required_status_checks"])
        status, out = self.guard()
        self.assertEqual(status, 1, out)
        self.assertIn("is on main, whose rules lack", out)

    def test_an_unprotected_branch_beside_protected_main_does_not_matter(self):
        self.branch("main", 2, self.PROTECTED)
        self.branch("v9.9", 2, [])
        status, out = self.guard()
        self.assertEqual(status, 0, out)
        self.assertIn("is on main", out)

    def test_other_branches_are_not_asked_about(self):
        # No recorded answer exists for them: reading their rules would fail.
        self.branch("main", 0, self.PROTECTED)
        for name in ("feature", "v2.1-board", "v2", "mainline"):
            self.branch(name, 2)
        status, out = self.guard()
        self.assertEqual(status, 1, out)
        self.assertIn("is not on main or a protected vX.Y branch", out)
        self.assertNotIn("cannot be read", out)

    def test_rules_that_cannot_be_read_refuse_the_tag(self):
        self.branch("main", 2)
        status, out = self.guard()
        self.assertEqual(status, 1, out)
        self.assertIn("the rules of main cannot be read", out)
        rules = {t: {"type": t} for t in self.PROTECTED}
        for answer in ({"message": "Not Found"}, ["deletion"], None, rules):
            self.answer("rules_branches_main", answer)
            status, out = self.guard()
            self.assertEqual(status, 1, (answer, out))
            self.assertIn("the rules of main are not a list of rules", out)

    def test_a_name_that_reads_as_a_remote_branch_refuses_the_tag(self):
        # git reads a short name as a ref under refs/, a tag or a branch
        # before a remote branch, so a tag named origin/main at a commit
        # that is not on main would stand for main. The guard names the
        # remote branch in full, and refuses a name that reads two ways.
        self.branch("main", 0, self.PROTECTED)
        self.git("tag", "origin/main", self.commits[2])
        status, out = self.guard()
        self.assertEqual(status, 1, out)
        self.assertIn("origin/main is ambiguous: refs/tags/origin/main names it too", out)
        self.assertNotIn("is on main", out)
        # At a commit main holds, the name still reads two ways.
        self.branch("main", 2, self.PROTECTED)
        status, out = self.guard()
        self.assertEqual(status, 1, out)
        self.assertIn("origin/main is ambiguous: refs/tags/origin/main names it too", out)
        self.git("tag", "-d", "origin/main")
        self.assertEqual(self.guard()[0], 0)
        for other in ("refs/origin/v2.1", "refs/heads/origin/v2.1", "refs/tags/origin/v2.1"):
            self.branch("main", 0, self.PROTECTED)
            self.branch("v2.1", 0, self.PROTECTED)
            self.git("update-ref", other, self.commits[2])
            status, out = self.guard()
            self.assertEqual(status, 1, (other, out))
            self.assertIn(f"origin/v2.1 is ambiguous: {other} names it too", out)
            self.assertNotIn("is on v2.1", out)
            self.git("update-ref", "-d", other)

    def test_the_guard_reads_the_remote_branch_by_its_full_name(self):
        # The ambiguity refusal aside, the branch is read as
        # refs/remotes/origin/<branch>, never by a name git may read as
        # something else.
        step = engine_step("the tag names the pinned componentize-js")
        self.assertIn('git merge-base --is-ancestor HEAD "refs/remotes/origin/$b"', step)
        self.assertNotIn('"origin/$b"', step)

    def test_the_tag_names_the_pinned_version_and_an_admin_pushed_it(self):
        self.branch("main", 2, self.PROTECTED)
        for tag in ("engine-componentize-js-0.24.0", "engine-componentize-js-0.23.0-x"):
            self.env["TAG"] = tag
            status, out = self.guard()
            self.assertEqual(status, 1, (tag, out))
            self.assertIn("does not name componentize-js 0.23.0", out)
        self.env["TAG"] = "engine-componentize-js-0.23.0-2"
        self.assertEqual(self.guard()[0], 0)
        self.answer("collaborators_octo_permission", {"permission": "write"})
        status, out = self.guard()
        self.assertEqual(status, 1, out)
        self.assertIn("who is not an admin", out)
        self.env["ACTOR"] = "renovate[bot]"
        status, out = self.guard()
        self.assertEqual(status, 1, out)
        self.assertIn("not by a person", out)


if __name__ == "__main__":
    unittest.main()
