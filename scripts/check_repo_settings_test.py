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
import sys
import tempfile
import types
import unittest
from collections.abc import Mapping, Sequence
from typing import TYPE_CHECKING, Self, TypedDict, Unpack, cast

sys.dont_write_bytecode = True

_spec = importlib.util.spec_from_file_location(
    "check_repo_settings",
    os.path.join(os.path.dirname(os.path.abspath(__file__)), "check-repo-settings.py"),
)
assert _spec is not None and _spec.loader is not None
settings_mod = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(settings_mod)

OWNER_REPO = "octo/widgets"
GATE = settings_mod.GATE_PATHS


class Rule(TypedDict, total=False):
    type: object
    parameters: dict[str, object]


class Ruleset(TypedDict, total=False):
    name: str
    target: str
    enforcement: str
    conditions: object
    rules: list[Rule]
    bypass_actors: list[object]


class Parts(TypedDict, total=False):
    """What a case may give to its `World`."""

    main: Mapping[str, object] | None
    codeowners: list[str] | None
    account: dict[str, object] | None
    files: Sequence[str]


def gate_lines(*extra: str) -> list[str]:
    """The default CODEOWNERS lines, with `extra` appended."""
    return ["* @octo"] + [f"{p} @octo" for p in GATE] + list(extra)


def main_ruleset(**over: object) -> Ruleset:
    r: Ruleset = {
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
    r.update(cast("Ruleset", over))
    return r


class World:
    """A fixture directory and a CODEOWNERS root, built once per case."""

    def __init__(self, tmp: str, main: Mapping[str, object] | None = None, codeowners: list[str] | None = None,
                 account: dict[str, object] | None = None, files: Sequence[str] = ()) -> None:
        tmp = tempfile.mkdtemp(prefix="case-", dir=tmp)
        self.fixtures = os.path.join(tmp, "api")
        self.root = os.path.join(tmp, "checkout")
        os.makedirs(self.fixtures)
        os.makedirs(os.path.join(self.root, ".github"))
        os.makedirs(os.path.join(self.root, "api"))
        self.write("repos_octo_widgets.json", {"default_branch": "main"})
        self.list_rulesets({"id": 1, "name": "main", "target": "branch"})
        self.write("repos_octo_widgets_rulesets_1.json", main or main_ruleset())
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

    def list_rulesets(self, *entries: dict[str, object]) -> None:
        """The ruleset list: `entries`, and nothing else."""
        self.write("repos_octo_widgets_rulesets.json", list(entries))

    def write(self, name: str, obj: object) -> None:
        with open(os.path.join(self.fixtures, name), "w", encoding="utf-8") as f:
            json.dump(obj, f)

    def read(self, name: str) -> object:
        with open(os.path.join(self.fixtures, name), encoding="utf-8") as f:
            return json.load(f)

    def fails(self, bypass: bool = False) -> list[str]:
        src = settings_mod.Source("unused", self.fixtures, None)
        args = types.SimpleNamespace(repo=OWNER_REPO, bypass=bypass)
        return cast("list[str]", settings_mod.check(args, src, self.root))

    def run_main(self, *flags: str) -> tuple[int, list[str]]:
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
    def setUp(self) -> None:
        self.tmp = tempfile.mkdtemp(prefix="repo-settings-")
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def world(self, **over: Unpack[Parts]) -> World:
        return World(self.tmp, **over)

    def test_all_hold(self) -> None:
        self.assertEqual(self.world().fails(), [])

    def test_main_disabled(self) -> None:
        w = self.world(main=main_ruleset(enforcement="disabled"))
        self.assertTrue(any("whole-branch" in f for f in w.fails()), w.fails())
        w = self.world(main=main_ruleset(rules=[]))
        self.assertTrue(any("deletion is not blocked" in f for f in w.fails()), w.fails())

    def test_missing_bypass_list_is_unreadable(self) -> None:
        # The workflow token may not see the list at all, so only the
        # owner's --bypass run reads it. Absent or null is not empty: it is
        # an answer nobody can read, and fails.
        r = main_ruleset()
        del r["bypass_actors"]
        fails = self.world(main=r).fails(bypass=True)
        self.assertTrue(any("bypass actor list is not readable" in f for f in fails), fails)
        fails = self.world(main=main_ruleset(bypass_actors=None)).fails(bypass=True)
        self.assertTrue(any("bypass actor list is not readable" in f for f in fails), fails)

    def test_bypass_actor(self) -> None:
        w = self.world(main=main_ruleset(bypass_actors=[{"actor_id": 1, "actor_type": "Team"}]))
        self.assertTrue(any("bypass actors" in f for f in w.fails(bypass=True)), w.fails(bypass=True))

    def test_default_run_does_not_read_the_bypass_list(self) -> None:
        # CI's token cannot see the list (the owner, 2026-11-29): the
        # default run leaves it to the owner's --bypass run.
        r = main_ruleset()
        del r["bypass_actors"]
        self.assertEqual(self.world(main=r).fails(), [])
        self.assertEqual(self.world(main=main_ruleset(bypass_actors=None)).fails(), [])
        actor = [{"actor_id": 1, "actor_type": "Team"}]
        self.assertEqual(self.world(main=main_ruleset(bypass_actors=actor)).fails(), [])

    def test_default_run_says_the_bypass_list_is_not_checked(self) -> None:
        r = main_ruleset()
        del r["bypass_actors"]
        status, lines = self.world(main=r).run_main()
        self.assertEqual(status, 0, lines)
        self.assertTrue(any(l.startswith("note") and "bypass actor lists of the branch rulesets: "
                            "not checked here" in l and "--bypass" in l for l in lines), lines)

    def test_bypass_run_checks_only_the_list(self) -> None:
        r = main_ruleset()
        for x in r["rules"]:
            if x["type"] == "required_status_checks":
                x["parameters"]["required_status_checks"] = []
        self.assertEqual(self.world(main=r).fails(bypass=True), [])
        status, lines = self.world(main=r).run_main("--bypass")
        self.assertEqual(status, 0, lines)
        self.assertFalse(any("not checked here" in l for l in lines), lines)

    def test_bypass_run_with_no_ruleset_on_main_fails(self) -> None:
        r = main_ruleset(conditions={"ref_name": {"include": ["refs/heads/other"], "exclude": []}})
        fails = self.world(main=r).fails(bypass=True)
        self.assertTrue(any("covers the default branch" in f for f in fails), fails)

    def test_no_pull_request_rule(self) -> None:
        r = main_ruleset()
        r["rules"] = [x for x in r["rules"] if x["type"] != "pull_request"]
        w = self.world(main=r)
        self.assertTrue(any("pull request is not required" in f for f in w.fails()), w.fails())

    def test_check_not_required(self) -> None:
        r = main_ruleset()
        for x in r["rules"]:
            if x["type"] == "required_status_checks":
                x["parameters"]["required_status_checks"] = []
        w = self.world(main=r)
        self.assertTrue(any("verify" in f for f in w.fails()), w.fails())

    def test_relaxed_review_rules_are_silent(self) -> None:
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

    def test_ref_exclude_says_nothing_about_main(self) -> None:
        # A decoy ruleset: it names the default branch and takes it back
        # out again, so it protects nothing. It must not count as covering
        # main, and its rules must not be credited as its protection.
        r = main_ruleset(conditions={"ref_name": {"include": ["~DEFAULT_BRANCH"],
                                                  "exclude": ["refs/heads/main"]}})
        fails = self.world(main=r).fails()
        self.assertTrue(any("covers the default branch" in f for f in fails), fails)

    def test_vacuous_path_condition_is_not_whole_branch(self) -> None:
        # A condition nobody can read as plainly whole-branch counts as
        # path-limited, so a decoy that excludes everything cannot stand
        # in for the whole-branch ruleset.
        paths: object
        for paths in ({"exclude": ["*"]}, {"include": [], "exclude": []}, {}):
            r = main_ruleset(conditions={"ref_name": {"include": ["~DEFAULT_BRANCH"],
                                                      "exclude": []},
                                         "paths": paths})
            fails = self.world(main=r).fails()
            self.assertTrue(any("whole-branch" in f for f in fails), (paths, fails))

    def test_path_limited_ruleset_is_not_whole_branch(self) -> None:
        # A genuine path-scoped ruleset also may not carry the
        # whole-branch checks; a wide one must sit beside it.
        r = main_ruleset(conditions={"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": []},
                                     "paths": {"include": ["api/*"], "exclude": []}})
        fails = self.world(main=r).fails()
        self.assertTrue(any("whole-branch" in f for f in fails), fails)

    def test_gate_path_without_owner(self) -> None:
        lines = ["* @octo"] + [f"{p} @octo" for p in GATE[:-1]]
        w = self.world(codeowners=lines)
        self.assertTrue(any(GATE[-1] in f and "no code owner" in f for f in w.fails()), w.fails())

    def test_a_later_ownerless_line_takes_a_gate_path_from_its_owner(self) -> None:
        # GitHub reads the last matching line, and a line with no owner
        # leaves the file unowned.
        lines = gate_lines(".github/workflows/verify.yml")
        fails = self.world(codeowners=lines).fails()
        self.assertTrue(any(".github/workflows/verify.yml" in f for f in fails), fails)

    def test_a_later_broader_line_takes_gate_paths_from_their_owner(self) -> None:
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

    def test_an_earlier_broader_line_does_not_take_a_gate_path(self) -> None:
        lines = [".github/ @someone", "* @octo"] + [f"{p} @octo" for p in GATE]
        self.assertEqual(self.world(codeowners=lines).fails(), [])

    def test_a_later_line_for_another_file_of_a_gate_glob_takes_it(self) -> None:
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

    def test_a_file_under_a_directory_the_gate_glob_names_is_asked_about(self) -> None:
        gate = gate_lines()
        fails = self.world(codeowners=gate + ["*.pub @other"], files=["api/plugins-signers.d/key.pub"]).fails()
        self.assertTrue(any("api/plugins-signers*" in f for f in fails), fails)

    def test_an_owner_is_a_name_or_an_email(self) -> None:
        lines = ["* @octo"] + [f"{p} @octo" for p in GATE if p != "api/plugins-blessed*"]
        fails = self.world(codeowners=lines + ["api/plugins-blessed* octo"]).fails()
        self.assertTrue(any("api/plugins-blessed*" in f and "no code owner" in f for f in fails), fails)
        self.assertEqual(self.world(codeowners=lines + ["api/plugins-blessed* dev@example.com"]).fails(), [])
        self.assertEqual(self.world(codeowners=lines + ["api/plugins-blessed* @octo/gate-team"]).fails(), [])

    def test_a_line_with_a_token_that_is_not_an_owner_owns_nothing(self) -> None:
        # GitHub skips a line it cannot parse, or keeps it with an owner it
        # cannot use. Either way the line gives no owner, and as the last
        # match it leaves a gate path without one.
        lines = ["* @octo"] + [f"{p} @octo" for p in GATE if p != "api/plugins-blessed*"]
        fails = self.world(codeowners=lines + ["api/plugins-blessed* @octo not,an-owner"]).fails()
        self.assertTrue(any("api/plugins-blessed*" in f and "no code owner" in f for f in fails), fails)
        for later in (".github/ @someone bad,token", ".github/ @foo_bar"):
            fails = self.world(codeowners=gate_lines(later)).fails()
            self.assertTrue(any(".github/workflows/verify.yml" in f for f in fails), (later, fails))

    def test_a_directory_only_line_and_a_root_star_reach_as_github_reads_them(self) -> None:
        gate = gate_lines()
        self.assertEqual(self.world(codeowners=gate + ["CODEOWNERS/ @x"]).fails(), [])
        fails = self.world(codeowners=gate + ["/* @x"]).fails()
        self.assertFalse(any(".github/" in f for f in fails), fails)

    def test_a_codeowners_file_that_is_not_text_cannot_be_read(self) -> None:
        w = self.world()
        with open(os.path.join(w.root, ".github", "CODEOWNERS"), "wb") as f:
            f.write(b"* @octo\n\xff\xfe bad\n")
        self.assertTrue(any("CODEOWNERS" in f for f in w.fails()), w.fails())

    def test_a_dir_star_line_does_not_reach_nested_paths(self) -> None:
        # GitHub: docs/* owns docs/a.md but not docs/x/b.md.
        lines = gate_lines(".github/* @someone")
        fails = self.world(codeowners=lines).fails()
        self.assertTrue(any("'.github/CODEOWNERS'" in f for f in fails), fails)
        self.assertFalse(any(".github/workflows/" in f for f in fails), fails)

    def test_double_star_question_mark_and_anchors(self) -> None:
        gate = gate_lines()
        fails = self.world(codeowners=gate + ["**/verify.yml @x"]).fails()
        self.assertTrue(any(".github/workflows/verify.yml" in f for f in fails), fails)
        fails = self.world(codeowners=gate + ["?cripts/ @x"]).fails()
        self.assertTrue(any("scripts/check-repo-settings.py" in f for f in fails), fails)
        self.assertTrue(any("scripts/check_repo_settings_test.py" in f for f in fails), fails)
        self.assertEqual(self.world(codeowners=gate + ["x/.github/ @x"]).fails(), [])

    def test_a_ruleset_with_malformed_rules_or_conditions_cannot_be_read(self) -> None:
        for over in ({"rules": ["x"]}, {"rules": "x"}, {"conditions": "x"},
                     {"conditions": {"ref_name": "x"}},
                     {"rules": [{"type": "required_status_checks", "parameters": ["x"]}]}):
            fails = self.world(main=main_ruleset(**over)).fails()
            self.assertTrue(any("cannot be read" in f for f in fails), (over, fails))

    def test_a_ruleset_naming_the_default_branch_by_ref_covers_it(self) -> None:
        r = main_ruleset(conditions={"ref_name": {"include": ["refs/heads/main"], "exclude": []}})
        self.assertEqual(self.world(main=r).fails(), [])

    def test_an_evaluate_ruleset_is_not_protection(self) -> None:
        w = self.world(main=main_ruleset(enforcement="evaluate"))
        self.assertTrue(any("whole-branch" in f for f in w.fails()), w.fails())

    def test_required_checks_join_across_whole_branch_rulesets(self) -> None:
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

    def test_a_run_with_no_repository_named_fails(self) -> None:
        w = self.world()
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            status = settings_mod.main(["--repo", "", "--fixtures", w.fixtures])
        self.assertEqual(status, 1)
        self.assertIn("no repository named", out.getvalue())

    def test_the_ok_lines_name_the_repository(self) -> None:
        status, lines = self.world().run_main()
        self.assertEqual(status, 0, lines)
        self.assertTrue(any(l.startswith("ok") and OWNER_REPO in l for l in lines), lines)
        status, lines = self.world().run_main("--bypass")
        self.assertTrue(any(l.startswith("ok") and OWNER_REPO in l for l in lines), lines)

    def test_a_ruleset_entry_without_a_known_target_cannot_be_read(self) -> None:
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

    def test_a_dir_star_slash_line_reaches_only_under_subdirectories(self) -> None:
        fails = self.world(codeowners=gate_lines(".github/*/ @x")).fails()
        self.assertFalse(any("'.github/CODEOWNERS'" in f for f in fails), fails)
        self.assertTrue(any(".github/workflows/verify.yml" in f for f in fails), fails)

    def test_a_token_is_never_sent_over_plain_http(self) -> None:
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

    def test_force_push_must_be_blocked(self) -> None:
        r = main_ruleset()
        r["rules"] = [x for x in r["rules"] if x["type"] != "non_fast_forward"]
        fails = self.world(main=r).fails()
        self.assertTrue(any("force-push is not blocked" in f for f in fails), fails)

    def test_an_owner_has_the_shape_github_reads(self) -> None:
        others = [f"{p} @octo" for p in GATE if p != "api/plugins-blessed*"]
        for bad in ("@octo;", "@octo,", "@oc!to", "@/", "@-octo", "@octo/", "a@b", "@"):
            fails = self.world(codeowners=["* @octo"] + others + [f"api/plugins-blessed* {bad}"]).fails()
            self.assertTrue(any("api/plugins-blessed*" in f and "no code owner" in f for f in fails), (bad, fails))
        for good in ("@octo", "@octo-cat", "@acme/gate-team", "@acme/gate_team.x", "dev@example.com"):
            self.assertEqual(self.world(codeowners=["* @octo"] + others + [f"api/plugins-blessed* {good}"]).fails(),
                             [], good)

    def test_a_rule_type_that_is_not_text_cannot_be_read(self) -> None:
        r = main_ruleset()
        r["rules"].append({"type": ["x"]})
        fails = self.world(main=r).fails()
        self.assertTrue(any("cannot be read" in f for f in fails), fails)

    def test_a_codeowners_file_github_will_not_load_owns_nothing(self) -> None:
        # GitHub ignores a CODEOWNERS file of 3 MB or more.
        w = self.world()
        with open(os.path.join(w.root, ".github", "CODEOWNERS"), "a", encoding="utf-8") as f:
            f.write("# " + "x" * (3 * 1024 * 1024) + "\n")
        self.assertTrue(any("CODEOWNERS" in f and "3 MB" in f for f in w.fails()), w.fails())

    def test_the_ruleset_list_asks_for_a_full_page(self) -> None:
        asked: list[tuple[str, dict[str, int] | None]] = []

        if TYPE_CHECKING:  # a class of a module loaded by its path is no base mypy knows
            class Source:
                def __init__(self, base_url: str, fixtures: str, token: str | None) -> None: ...
                def get(self, path: str, params: dict[str, int] | None = None) -> object: ...
        else:
            Source = settings_mod.Source

        class Recording(Source):
            def get(self, path: str, params: dict[str, int] | None = None) -> object:
                asked.append((path, params))
                return super().get(path, params)

        w = self.world()
        settings_mod.check(types.SimpleNamespace(repo=OWNER_REPO, bypass=False),
                           Recording("unused", w.fixtures, None), w.root)
        self.assertIn(("/repos/octo/widgets/rulesets", {"per_page": settings_mod.PAGE_SIZE}), asked)

    def test_an_answer_with_a_next_page_cannot_be_read(self) -> None:
        class Answer(io.BytesIO):
            headers = {"Link": '<https://api.example/x?page=2>; rel="next"'}

            def __enter__(self) -> Self:
                return self

            def __exit__(self, *a: object) -> None:
                return None

        real = settings_mod.urllib.request.urlopen
        settings_mod.urllib.request.urlopen = lambda req, timeout: Answer(b"[]")
        try:
            with self.assertRaises(settings_mod.Unreadable):
                settings_mod.Source("https://api.example", None, None).get("/x")
        finally:
            settings_mod.urllib.request.urlopen = real

    def test_a_review_account_file_that_is_not_an_object_is_malformed(self) -> None:
        w = self.world()
        with open(os.path.join(w.root, "api", "plugins-review-account"), "w", encoding="utf-8") as f:
            json.dump(["x"], f)
        self.assertTrue(any("malformed" in f for f in w.fails()), w.fails())

    def test_an_exclude_says_why_the_ruleset_does_not_count(self) -> None:
        r = main_ruleset(conditions={"ref_name": {"include": ["~DEFAULT_BRANCH"], "exclude": ["refs/heads/gh-pages"]}})
        fails = self.world(main=r).fails()
        self.assertTrue(any("exclude" in f for f in fails), fails)

    def test_the_repository_codeowners_holds(self) -> None:
        here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        with open(os.path.join(here, ".github", "CODEOWNERS"), encoding="utf-8") as f:
            lines = f.read().splitlines()
        self.assertEqual(self.world(codeowners=lines).fails(), [])

    def test_the_check_and_its_tests_are_gate_paths(self) -> None:
        self.assertIn("scripts/check-repo-settings.py", GATE)
        self.assertIn("scripts/check_repo_settings_test.py", GATE)

    def test_the_engine_release_files_are_gate_paths(self) -> None:
        # The workflow that builds and checks the plugin engine, the tree it
        # builds it with, the laws its build answers, and the check it holds
        # the engine to.
        for path in [".github/workflows/engine.yml", "console/xtask/src/engine.rs",
                     "tools/engine/build.mjs", "tools/engine/laws.mjs",
                     "tools/engine/package-lock.json", "tools/engine/package.json"]:
            self.assertIn(path, GATE)

    def test_the_engine_and_plugin_wit_are_gate_paths(self) -> None:
        # The contract the engine is built for, and the one a plugin calls.
        for path in ["api/engine/", "api/wit/"]:
            self.assertIn(path, GATE)

    def test_no_tag_ruleset_or_environment_is_asked_about(self) -> None:
        # The separate engine release no longer exists, so the check reads
        # no tag ruleset and no environment: with a valid default branch
        # ruleset and CODEOWNERS, and no tag ruleset and no environment
        # answer files at all, both runs exit 0. The ruleset list names no
        # tag ruleset, and no branch ruleset names a bypass actor.
        w = self.world()
        self.assertEqual(sorted(os.listdir(w.fixtures)),
                         ["repos_octo_widgets.json", "repos_octo_widgets_rulesets.json",
                          "repos_octo_widgets_rulesets_1.json"])
        self.assertEqual(w.read("repos_octo_widgets_rulesets.json"),
                         [{"id": 1, "name": "main", "target": "branch"}])
        status, lines = w.run_main()
        self.assertEqual(status, 0, lines)
        status, lines = w.run_main("--bypass")
        self.assertEqual(status, 0, lines)

    def test_a_codeowners_without_the_vetted_list_line_fails_naming_it(self) -> None:
        # The vetted list's schema and samples are gate files: a CODEOWNERS
        # that drops their line fails, and the failure names the glob.
        self.assertIn("api/vetted-list*", GATE)
        lines = ["* @octo"] + [f"{p} @octo" for p in GATE if p != "api/vetted-list*"]
        fails = self.world(codeowners=lines).fails()
        self.assertTrue(any("api/vetted-list*" in f and "no code owner" in f for f in fails), fails)
        self.assertEqual(self.world(codeowners=lines + ["api/vetted-list* @octo"]).fails(), [])

    def test_a_gate_directory_without_its_own_line_has_no_owner(self) -> None:
        for gate in ("api/wit/", "api/engine/"):
            lines = ["* @octo"] + [f"{p} @octo" for p in GATE if p != gate]
            fails = self.world(codeowners=lines).fails()
            self.assertTrue(any(repr(gate) in f and "no code owner" in f for f in fails), (gate, fails))

    def test_a_later_line_for_a_file_under_a_gate_directory_takes_it(self) -> None:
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

    def test_an_earlier_broader_line_does_not_take_a_gate_directory(self) -> None:
        files = ["api/wit/plugin.wit", "api/wit/deps/x.wit", "api/engine/engine.wit"]
        lines = ["api/ @someone", "* @octo"] + [f"{p} @octo" for p in GATE]
        self.assertEqual(self.world(codeowners=lines, files=files).fails(), [])

    def test_the_workflow_keeps_no_credentials_in_the_checkout(self) -> None:
        here = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
        with open(os.path.join(here, ".github", "workflows", "repo-settings.yml"), encoding="utf-8") as f:
            lines = [l.strip() for l in f]
        at = next(i for i, l in enumerate(lines) if "actions/checkout@" in l)
        self.assertEqual(lines[at + 1:at + 3], ["with:", "persist-credentials: false"])

    def test_a_full_page_of_rulesets_is_unreadable(self) -> None:
        w = self.world()
        listed = [{"id": 1, "name": "main", "target": "branch"}]
        listed += [{"id": 1000 + i, "name": f"t{i}", "target": "tag"} for i in range(settings_mod.PAGE_SIZE - 1)]
        w.write("repos_octo_widgets_rulesets.json", listed)
        self.assertTrue(any("cannot be read" in f and "full page" in f for f in w.fails()), w.fails())
        self.assertTrue(any("cannot be read" in f for f in w.fails(bypass=True)), w.fails(bypass=True))

    def test_a_ruleset_list_that_is_not_a_list_is_unreadable(self) -> None:
        w = self.world()
        w.write("repos_octo_widgets_rulesets.json", {"message": "Not Found"})
        self.assertTrue(any("cannot be read" in f for f in w.fails()), w.fails())

    def test_malformed_answers_say_they_cannot_be_read(self) -> None:
        w = self.world()
        w.write("repos_octo_widgets_rulesets.json", ["not a ruleset"])
        self.assertTrue(any("cannot be read" in f for f in w.fails()), w.fails())
        w = self.world()
        w.write("repos_octo_widgets_rulesets_1.json", ["not a ruleset"])
        self.assertTrue(any("cannot be read" in f for f in w.fails()), w.fails())
        r = main_ruleset()
        for x in r["rules"]:
            if x["type"] == "required_status_checks":
                x["parameters"] = cast("dict[str, object]", None)
        r["rules"].append({"type": "deletion", "parameters": cast("dict[str, object]", None)})
        fails = self.world(main=r).fails()
        self.assertTrue(any("'verify' is not required" in f for f in fails), fails)

    def test_bypass_run_checks_every_branch_ruleset(self) -> None:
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

    def test_the_token_is_not_sent_on_a_redirect(self) -> None:
        src = settings_mod.Source("https://api.example", None, "secret-value")
        req = src.request("/repos/octo/widgets", None)
        self.assertNotIn("Authorization", req.headers)
        self.assertEqual(req.unredirected_hdrs.get("Authorization"), "Bearer secret-value")

    def test_unreadable_fails_closed(self) -> None:
        w = self.world()
        os.remove(os.path.join(w.fixtures, "repos_octo_widgets_rulesets.json"))
        self.assertTrue(any("cannot be read" in f for f in w.fails()), w.fails())

    def test_reviewing_account_must_own_the_gate(self) -> None:
        w = self.world(account={"login": "octo-review", "id": 42})
        fails = w.fails()
        self.assertTrue(all("reviewing account" in f for f in fails), fails)
        self.assertEqual(len(fails), len(GATE))
        lines = ["* @octo"] + [f"{p} @octo @octo-review" for p in GATE]
        w2 = self.world(account={"login": "octo-review", "id": 42}, codeowners=lines)
        self.assertEqual(w2.fails(), [])

    def test_reviewing_account_malformed(self) -> None:
        w = self.world(account={"login": "octo-review"})
        self.assertTrue(any("malformed" in f for f in w.fails()), w.fails())


if __name__ == "__main__":
    unittest.main()
