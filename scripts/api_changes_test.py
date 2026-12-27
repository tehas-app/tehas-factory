# Copyright 2026 Jani Tarvainen
# SPDX-License-Identifier: Apache-2.0
"""Tests of api_changes.py: python3 -I -m unittest discover -s tools -p '*_test.py'"""
import contextlib
import io
import itertools
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import api_changes as ac

# git sets these for a hook, and they win over `-C` and the working
# directory: what is made here would land in the repository they name.
for name in [n for n in os.environ if n.startswith("GIT_")]:
    del os.environ[name]

SURFACE_10 = """# The surface of 1.x
command status
flag status --json
field status.api
setting X_ONE
"""

COMMANDS_1 = """# commands
status --json
limit --json
limit set --for --plan internal=--plan
panel --json building=panel
deploy --app-id:building=app --dry
"""

STATUS_1 = {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "type": "object",
    "required": ["api", "state"],
    "properties": {
        "api": {"const": 1},
        "state": {"enum": ["idle", "running"]},
        "running": {"type": "array", "items": {
            "type": "object", "properties": {"id": {"type": "string"}}}},
        "note": {"type": "string"},
    },
}


class Repo:
    """A throwaway git repository with one commit per call of `commit`."""

    def __init__(self, root: pathlib.Path):
        self.root = root
        self.beside: dict[str, object] = {}  # in each commit
        self.git("init", "-q")

    def git(self, *args: str) -> str:
        return subprocess.run(
            ["git", "-C", str(self.root), "-c", "user.name=t", "-c",
             "user.email=t@example.invalid", "-c", "commit.gpgsign=false", *args],
            check=True, capture_output=True, text=True).stdout

    def commit(self, files: dict[str, object], tag: str) -> None:
        api = self.root / "api"
        if api.exists():
            for p in api.iterdir():
                p.unlink()
        if self.beside:
            files = {**self.beside, **files}
        api.mkdir(exist_ok=True)
        for name, body in files.items():
            text = body if isinstance(body, str) else json.dumps(body)
            (api / name).write_text(text, encoding="utf-8")
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", tag)
        self.git("tag", "-f", tag)


def base_files() -> dict[str, object]:
    return {"surface-1.0.txt": SURFACE_10, "commands.txt": COMMANDS_1,
            "events.txt": "# events\ncycle.started\ncycle.ended\n",
            "settings-1.0.0.txt": "X_OLD\n",
            "status.schema.json": STATUS_1}


class Base(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Repo(pathlib.Path(self.tmp.name))
        self.repo.commit(base_files(), "v1.0.0")

    def tearDown(self):
        self.tmp.cleanup()

    def head(self, change) -> None:
        files = base_files()
        change(files)
        self.repo.commit(files, "head")

    def run_tool(self, *args: str) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = ac.main(["--repo", str(self.repo.root), "--base", "v1.0.0",
                          "--head", "head", *args])
        return rc, out.getvalue(), err.getvalue()

    def changes(self, *args: str) -> list[dict]:
        rc, out, err = self.run_tool("--format", "json", *args)
        self.assertEqual(rc, 0, err)
        return json.loads(out)["changes"]

    def names(self, *args: str) -> set[tuple[str, str, str]]:
        return {(c["where"], c["what"], c["name"]) for c in self.changes(*args)}


class NoChange(Base):
    def test_same_files(self):
        self.head(lambda f: None)
        self.assertEqual(self.changes(), [])
        rc, out, _ = self.run_tool()
        self.assertEqual(rc, 0)
        self.assertIn("No API changes.", out)

    def test_comments_are_no_change(self):
        def change(f):
            f["surface-1.0.txt"] = "# reworded\n\n" + SURFACE_10.split("\n", 1)[1]
            f["events.txt"] = "cycle.started\n   cycle.ended  \n# new comment\n"
        self.head(change)
        self.assertEqual(self.changes(), [])


class Lists(Base):
    def test_surface_added_and_removed(self):
        def change(f):
            f["surface-1.0.txt"] = SURFACE_10.replace("setting X_ONE\n", "") + "setting X_TWO\n"
        self.head(change)
        self.assertEqual(self.names(), {("surface", "added", "setting X_TWO"),
                                        ("surface", "removed", "setting X_ONE")})

    def test_newest_surface_file_wins(self):
        def change(f):
            f["surface-1.1.txt"] = SURFACE_10 + "command freeze\n"
            f["surface-1.9.txt"] = SURFACE_10 + "command other\n"
            f["surface-1.10.txt"] = SURFACE_10 + "command newest\n"
        self.head(change)
        self.assertEqual(self.names(), {("surface", "added", "command newest")})
        _, out, _ = self.run_tool()
        self.assertIn("`surface-1.0.txt` -> `surface-1.10.txt`", out)

    def test_event_list(self):
        self.head(lambda f: f.update({"events.txt": "cycle.started\nticket.closed\n"}))
        self.assertEqual(self.names(), {("events.txt", "added", "ticket.closed"),
                                        ("events.txt", "removed", "cycle.ended")})

    def test_frozen_record_is_not_compared(self):
        self.head(lambda f: f.update({"settings-1.0.0.txt": "X_CHANGED\n"}))
        self.assertEqual(self.changes(), [])

    def test_new_and_dropped_list(self):
        def change(f):
            del f["events.txt"]
            f["features.txt"] = "status\n"
        self.head(change)
        self.assertEqual(self.names(), {
            ("features.txt", "added", "features.txt"),
            ("features.txt", "added", "status"),
            ("events.txt", "removed", "events.txt"),
            ("events.txt", "removed", "cycle.started"),
            ("events.txt", "removed", "cycle.ended")})


class Commands(Base):
    def edit(self, old: str, new: str) -> None:
        self.head(lambda f: f.update({"commands.txt": COMMANDS_1.replace(old, new)}))

    def test_flag_added(self):
        self.edit("status --json", "status --json --wide")
        self.assertEqual(self.names(), {("commands", "added", "status --wide")})

    def test_command_removed(self):
        self.edit("limit --json\n", "")
        self.assertEqual(self.names(), {("commands", "removed", "limit")})

    def test_building_command_is_not_public(self):
        self.edit("panel --json building=panel", "panel --json --all building=panel")
        self.assertEqual(self.changes(), [])

    def test_shipped_feature_is_an_addition(self):
        self.edit("panel --json building=panel", "panel --json")
        [c] = self.changes("--kind", "minor")
        self.assertEqual((c["what"], c["name"]), ("added", "panel"))
        self.assertIn("was building", c["detail"])
        self.assertNotIn("marked", c)

    def test_back_to_building_is_a_removal(self):
        self.edit("status --json", "status --json building=redo")
        [c] = self.changes("--kind", "minor")
        self.assertEqual((c["what"], c["name"]), ("removed", "status"))
        self.assertIn("marked", c)

    def test_building_flag_ships(self):
        self.edit("--app-id:building=app", "--app-id")
        self.assertEqual(self.names(), {("commands", "added", "deploy --app-id")})

    def test_internal_flag_is_not_public(self):
        self.edit("limit set --for --plan internal=--plan", "limit set --for")
        self.assertEqual(self.changes(), [])
        self.edit("limit set --for --plan internal=--plan", "limit set --for --plan")
        self.assertEqual(self.names(), {("commands", "added", "limit set --plan")})

    def test_unreadable_line_is_refused(self):
        self.edit("status --json", "status odd=1 --json")
        rc, _, err = self.run_tool()
        self.assertEqual(rc, 2)
        self.assertIn("cannot read", err)


class Schemas(Base):
    def edit(self, change) -> None:
        def apply(f):
            doc = json.loads(json.dumps(STATUS_1))
            change(doc)
            f["status.schema.json"] = doc
        self.head(apply)

    def test_property_added_and_removed(self):
        def change(d):
            del d["properties"]["note"]
            d["properties"]["running"]["items"]["properties"]["by"] = {"type": "string"}
        self.edit(change)
        self.assertEqual(self.names(), {
            ("status.schema.json", "added", "running[].by"),
            ("status.schema.json", "removed", "note")})

    def test_type_change(self):
        self.edit(lambda d: d["properties"]["note"].update({"type": ["string", "null"]}))
        [c] = self.changes()
        self.assertEqual((c["what"], c["name"]), ("changed", "note"))
        self.assertIn('type: "string" -> ["string", "null"]', c["detail"])

    def test_enum_values(self):
        self.edit(lambda d: d["properties"]["state"].update({"enum": ["idle", "parked"]}))
        self.assertEqual({(c["what"], c["detail"]) for c in self.changes()}, {
            ("added", 'enum value "parked"'), ("removed", 'enum value "running"')})

    def test_bounds_narrowed_and_widened(self):
        # bodyshop's case: any non-empty string became ^unix:///
        def change(d):
            d["properties"]["note"].update({"pattern": "^unix:///", "minLength": 9})
            d["properties"]["running"].update({"maxItems": 4})
        self.edit(change)
        self.assertEqual({(c["what"], c["name"], c["detail"]) for c in self.changes()}, {
            ("changed", "note", 'pattern: none -> "^unix:///", narrowed'),
            ("changed", "note", "minLength: none -> 9, narrowed"),
            ("changed", "running", "maxItems: none -> 4, narrowed")})

    def test_bounds_moving_both_ways(self):
        files = base_files()
        bounded = json.loads(json.dumps(STATUS_1))
        bounded["properties"]["note"].update({"minLength": 2, "maxLength": 10, "pattern": "^a", "format": "uri"})
        files["status.schema.json"] = bounded
        self.tmp.cleanup()
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Repo(pathlib.Path(self.tmp.name))
        self.repo.commit(files, "v1.0.0")
        head = json.loads(json.dumps(bounded))
        head["properties"]["note"].update({"minLength": 1, "maxLength": 5, "pattern": "^b"})
        del head["properties"]["note"]["format"]
        self.repo.commit(dict(files, **{"status.schema.json": head}), "head")
        self.assertEqual({c["detail"] for c in self.changes()}, {
            "minLength: 2 -> 1, widened", "maxLength: 10 -> 5, narrowed",
            'pattern: "^a" -> "^b"', 'format: "uri" -> none, widened'})

    def test_an_enum_added_narrows(self):
        self.edit(lambda d: d["properties"]["note"].update({"enum": ["a", "b"]}))
        [c] = self.changes()
        self.assertEqual((c["what"], c["detail"]), ("changed", 'enum: none -> "a", "b", narrowed'))

    def test_a_bound_change_is_marked_in_a_minor(self):
        self.edit(lambda d: d["properties"]["note"].update({"minLength": 1}))
        [c] = self.changes("--kind", "minor")
        self.assertIn("only additions", c.get("marked", ""))

    def test_an_enum_value_removed_at_any_depth(self):
        # bodyshop's log line: "settings" left an enum in one branch of a
        # oneOf, inside $defs; the branch after it must not hide it
        def line(values):
            return {"$defs": {"line": {"oneOf": [
                {"properties": {"source": {"enum": values}}},
                {"properties": {"source": {"const": "host"}}}]}},
                "items": {"anyOf": [{"properties": {"source": {"enum": values}}}, {"type": "null"}]},
                "allOf": [{"properties": {"source": {"enum": values}}}, {"properties": {"source": {"type": "string"}}}]}
        def change(f):
            f["log.schema.json"] = line(["agent", "core"])
        files = base_files()
        files["log.schema.json"] = line(["agent", "core", "settings"])
        self.tmp.cleanup()
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Repo(pathlib.Path(self.tmp.name))
        self.repo.commit(files, "v1.0.0")
        self.head(change)
        self.assertEqual({(c["what"], c["name"], c["detail"]) for c in self.changes()}, {
            ("removed", "$defs.line.oneOf[0].source", 'enum value "settings"'),
            ("removed", "[].anyOf[0].source", 'enum value "settings"'),
            ("removed", "allOf[0].source", 'enum value "settings"')})

    def reset_base(self, schema):
        files = base_files()
        files["log.schema.json"] = schema
        self.tmp.cleanup()
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Repo(pathlib.Path(self.tmp.name))
        self.repo.commit(files, "v1.0.0")

    def test_swapped_branches_are_no_change(self):
        a = {"properties": {"source": {"enum": ["agent", "core"]}}}
        b = {"properties": {"source": {"const": "host"}}, "required": ["source"]}
        self.reset_base({"oneOf": [a, b], "items": {"anyOf": [a, b]}})
        self.head(lambda f: f.update({"log.schema.json": {"oneOf": [b, a], "items": {"anyOf": [b, a]}}}))
        self.assertEqual(self.changes(), [])
        rc, _, _ = self.run_tool("--strict", "--kind", "minor")
        self.assertEqual(rc, 0)

    def test_a_changed_branch_is_compared_after_pairing(self):
        a = {"properties": {"source": {"enum": ["agent", "core", "settings"]}}}
        b = {"properties": {"source": {"const": "host"}}}
        a2 = {"properties": {"source": {"enum": ["agent", "core"]}}}
        self.reset_base({"oneOf": [a, b]})
        self.head(lambda f: f.update({"log.schema.json": {"oneOf": [b, a2]}}))
        self.assertEqual({(c["what"], c["name"], c["detail"]) for c in self.changes()}, {
            ("removed", "oneOf[0].source", 'enum value "settings"')})

    def test_a_removed_branch_keeps_the_others_in_place(self):
        a = {"properties": {"source": {"enum": ["agent"]}}}
        b = {"properties": {"source": {"const": "host"}}}
        c = {"properties": {"kind": {"type": "string"}}}
        self.reset_base({"oneOf": [a, b, c]})
        self.head(lambda f: f.update({"log.schema.json": {"oneOf": [c, a]}}))
        self.assertEqual({(x["what"], x["name"]) for x in self.changes()}, {
            ("removed", "oneOf[1]"), ("removed", "oneOf[1].source")})

    def test_required(self):
        def change(d):
            d["required"] = ["api", "note"]
        self.edit(change)
        self.assertEqual({(c["name"], c["detail"]) for c in self.changes()}, {
            ("note", "now required"), ("state", "now optional")})

    def test_const_and_ref(self):
        def change(d):
            d["properties"]["api"] = {"const": 2}
            d["properties"]["note"] = {"$ref": "note.schema.json"}
        self.edit(change)
        details = {c["detail"] for c in self.changes()}
        self.assertIn("const: 1 -> 2", details)
        self.assertIn('$ref: none -> "note.schema.json"', details)
        self.assertIn('type: "string" -> none', details)

    def test_composition_walked(self):
        self.edit(lambda d: d.update({"allOf": [{"properties": {"extra": {"type": "integer"}}}]}))
        self.assertEqual(self.names(), {("status.schema.json", "added", "allOf[0]"),
                                        ("status.schema.json", "added", "allOf[0].extra")})

    def told_between(self, was: object, now: object) -> list[tuple[str, str, str]]:
        """What is told of a schema that goes from `was` to `now`, all of it marked in a minor."""
        self.reset_base(was)
        self.head(lambda f: f.update({"log.schema.json": now}))
        out = self.changes("--kind", "minor")
        self.assertEqual([c for c in out if not c.get("marked")], [])
        return [(c["what"], c["name"], c.get("detail", "")) for c in out]

    def test_a_word_that_the_script_does_not_judge_is_told(self):
        text, number = {"type": "string"}, {"type": "integer"}
        for word, was, now in (
            ("additionalProperties", None, False), ("additionalProperties", False, None), ("additionalProperties", True, False),
            ("unevaluatedProperties", False, True), ("patternProperties", {"^x": text}, {"^x": number}),
            ("not", {"required": ["a"]}, {"required": ["b"]}), ("if", text, number), ("then", text, None), ("else", None, text),
            ("prefixItems", [text], [number]), ("contains", text, number), ("propertyNames", {"pattern": "a"}, {"pattern": "b"}),
            ("dependentRequired", {"a": ["b"]}, {"a": ["c"]}), ("dependentSchemas", {"a": text}, {"a": number}), ("default", 1, 2),
            ("default", None, False), ("default", {"title": "a"}, {"title": "b"}),
            ("$schema", "a", "b"), ("$anchor", "a", "b"), ("a new word", 1, 2), ("items", False, None), ("items", [text], [number]),
            ("properties", {"title": True}, {"title": False}), ("required", ["a"], ["b"]), ("required", None, ["a"]),
        ):
            for at, deep in (("", lambda sub: sub), ("a.b", lambda sub: {"properties": {"a": {"properties": {"b": sub}}}}),
                             ("a[].oneOf[1]", lambda sub: {"properties": {"a": {"items": {"oneOf": [{"const": 1}, sub]}}}})):
                with self.subTest(word=word, was=was, now=now, at=at):
                    told = self.told_between(*(deep({} if value is None else {word: value}) for value in (was, now)))
                    self.assertEqual(len(told), 1, told)
                    self.assertTrue(told[0][1].startswith(at or "."[:word not in ("properties",)]), told)
                    self.assertIn("title" if word == "properties" else word, " ".join(told[0]))

    def test_the_words_that_are_not_compared_are_a_closed_list(self):
        words = {"title": "a", "description": "a", "$comment": "a", "examples": ["a"], "deprecated": True, "$id": "a", "x-mark": 1}
        for sub in ({}, {"properties": {"a": {}}}, {"additionalProperties": {}}, {"not": {}}, {"prefixItems": [{}]}, {"patternProperties": {"a": {}}}):
            with self.subTest(sub=sub):
                deep = json.loads(json.dumps(sub).replace("{}", json.dumps(words)))
                self.assertEqual(self.told_between({"type": "object", **sub}, {"type": "object", **words, **deep}), [])

    def test_two_places_with_names_alike_are_two(self):
        text, number = {"type": "string"}, {"type": "integer"}
        for was, now in (
            ({"additionalProperties": text}, {"additionalProperties": number}), ({"definitions": {"title": text}}, {"definitions": {"title": number}}),
            ({"$defs": {"x": text}, "properties": {"a": {"$defs": {"x": text}}}}, {"$defs": {"x": number}, "properties": {"a": {"$defs": {"x": text}}}}),
            ({"$defs": {"x": {"not": text}}, "properties": {"a": {"$defs": {"x": {}}}}}, {"$defs": {"x": {}}, "properties": {"a": {"$defs": {"x": {}}}}}),
            ({"properties": {"a.b": {"default": 1}, "a": {"properties": {"b": {}}}}}, {"properties": {"a.b": {"default": 2}, "a": {"properties": {"b": {}}}}}),
            ({"$defs": {"A.b": text, "A": {"properties": {"b": text}}}}, {"$defs": {"A.b": number, "A": {"properties": {"b": text}}}}),
            ({"definitions": {"x": text}, "properties": {"definitions": {"properties": {"x": text}}}},
             {"definitions": {"x": number}, "properties": {"definitions": {"properties": {"x": text}}}}),
            ({"$defs": {"x": text}, "properties": {"$defs": {"properties": {"x": text}}}},
             {"$defs": {"x": text}, "properties": {"$defs": {"properties": {"x": number}}}}),
        ):
            with self.subTest(was=was):
                self.assertEqual(len(self.told_between(was, now)), 1)

    def test_a_bound_of_another_kind_is_a_change(self):
        for word, was, now in (("exclusiveMinimum", True, 1), ("minLength", None, 3), ("maxLength", 5, None)):
            with self.subTest(word=word):
                self.assertEqual(len(self.told_between({word: was}, {word: now})), 1)
        self.assertEqual(len(self.told_between({}, {"format": None})), 1)

    def test_the_same_said_otherwise_is_no_change(self):
        for was, now in (
            ({"minimum": 1}, {"minimum": 1.0}), ({"default": 1}, {"default": 1.0}), ({"const": 2.0}, {"const": 2}), ({"enum": [1]}, {"enum": [1.0]}),
            ({"not": {"required": ["a", "b"]}}, {"not": {"required": ["b", "a"]}}), ({"if": {"enum": [1, 2]}}, {"if": {"enum": [2, 1]}}),
        ):
            with self.subTest(was=was):
                self.assertEqual(self.told_between(was, now), [])

    def test_growth_in_the_values_of_a_map_is_an_addition(self):
        def values(names, **more):
            return {"type": "object", "properties": {"kind": {"enum": names}, **more}}
        for hold in (lambda one: {"additionalProperties": one}, lambda one: {"definitions": {"x": one}},
                     lambda one: {"properties": {"m": {"additionalProperties": {"additionalProperties": one}}}}):
            with self.subTest(hold=hold({})):
                self.reset_base(hold(values(["a"])))
                self.head(lambda f: f.update({"log.schema.json": hold(values(["a", "b"], more={"type": "string"}))}))
                out = self.changes("--kind", "minor")
                self.assertEqual([(c["what"], c.get("marked")) for c in out], [("added", None)] * 2)

    def test_a_long_value_is_cut_short(self):
        (told,) = self.told_between({"default": "a" * 5000}, {"default": "a" * 5000 + "b"})
        self.assertEqual(told[:2], ("changed", "."))
        self.assertLess(len(told[2]), 400)
        self.assertRegex(told[2], "^default: .*…")
        # And shows where the two part, wherever that is.
        shape = {"type": "object", "properties": {f"p{i}": {"type": "string"} for i in range(40)}}
        other = json.loads(json.dumps(shape).replace('"p33": {"type": "string"}', '"p33": {"type": "integer"}'))
        (told,) = self.told_between({"not": shape}, {"not": other})
        self.assertRegex(told[2], 'p33.*"string".* -> .*p33.*"integer"')
        # Keys in another order don't hide it.
        turned = {"type": "integer", "minimum": 0, "description": "x"}
        (told,) = self.told_between({"not": {"minimum": 0, "type": "string"}}, {"not": turned})
        self.assertRegex(told[2], '"string".* -> .*"integer"')

    def test_a_shape_that_is_new_beside_an_old_one_is_not_judged(self):
        text = {"type": "string"}
        for was, now, marked in (
            ({}, {"allOf": [{"required": ["a"]}]}, True), ({"allOf": [text]}, {"allOf": [text, {"minLength": 3}]}, True),
            ({}, {"oneOf": [text]}, True), ({"oneOf": [text]}, {"oneOf": [text, {"type": "integer"}]}, False),
            ({}, {"items": text}, True), ({}, {"properties": {"a": {"items": text, "allOf": [text]}}}, False),
        ):
            with self.subTest(was=was, now=now):
                self.reset_base(was)
                self.head(lambda f: f.update({"log.schema.json": now}))
                out = self.changes("--kind", "minor")
                self.assertTrue(out)
                self.assertEqual(any(c.get("marked") for c in out), marked, out)

    def test_schema_file_added_and_removed(self):
        def change(f):
            del f["status.schema.json"]
            f["limit.schema.json"] = {"type": "object", "properties": {"set": {"type": "string"}}}
        self.head(change)
        self.assertEqual(self.names(), {
            ("limit.schema.json", "added", "limit.schema.json"),
            ("status.schema.json", "removed", "status.schema.json")})

    def test_bad_json_is_a_failure(self):
        self.head(lambda f: f.update({"status.schema.json": "{not json"}))
        rc, _, err = self.run_tool()
        self.assertEqual(rc, 2)
        self.assertIn("not JSON", err)


class Kinds(unittest.TestCase):
    def test_kind_from_versions(self):
        cases = [("1.4.1", "2.0.0-alpha.1", "major"), ("2.0.0", "2.1.0", "minor"),
                 ("2.1.0", "2.1.1", "patch"), ("v2.0.0-alpha.1", "v2.0.0-alpha.2", "major"),
                 ("2.0.0", "2.1.0-beta.1", "minor"), ("2.1.0-beta.1", "2.1.0", "minor"),
                 ("2.1.1-rc.1", "2.1.1", "patch"), (None, "3.0.0", "major"),
                 (None, "3.2.0", "minor"), (None, "3.2.4", "patch")]
        for frm, to, kind in cases:
            with self.subTest(frm=frm, to=to):
                self.assertEqual(ac.kind_of(frm, to), kind)

    def test_bad_versions(self):
        for frm, to in [(None, "2.1"), ("x", "2.1.0"), ("2.1.0", "2.0.9")]:
            with self.subTest(frm=frm, to=to), self.assertRaises(ac.Failure):
                ac.kind_of(frm, to)


class Marking(Base):
    def setUp(self):
        super().setUp()

        def change(f):
            f["events.txt"] = "cycle.started\nticket.closed\n"
        self.head(change)

    def test_major_marks_nothing(self):
        self.assertTrue(all("marked" not in c for c in self.changes("--kind", "major")))

    def test_minor_marks_removals_only(self):
        marked = {(c["what"], c["name"]) for c in self.changes("--kind", "minor")
                  if "marked" in c}
        self.assertEqual(marked, {("removed", "cycle.ended")})

    def test_patch_marks_everything(self):
        self.assertTrue(all("marked" in c for c in self.changes("--kind", "patch")))

    def test_strict_exit(self):
        self.assertEqual(self.run_tool("--from", "1.0.0", "--to", "1.1.0", "--strict")[0], 1)
        self.assertEqual(self.run_tool("--from", "1.0.0", "--to", "1.1.0")[0], 0)
        self.assertEqual(self.run_tool("--from", "1.0.0", "--to", "2.0.0", "--strict")[0], 0)

    def test_markdown_title_and_mark(self):
        rc, out, _ = self.run_tool("--from", "1.0.0", "--to", "1.1.0")
        self.assertEqual(rc, 0)
        self.assertTrue(out.startswith("## API changes in v1.1.0\n"))
        self.assertIn("Judged as a minor release.", out)
        self.assertIn("**1 not allowed in this release.**", out)
        self.assertIn("- removed: `cycle.ended` **not allowed: removed in a minor", out)

    def test_usage_errors(self):
        self.assertEqual(self.run_tool("--kind", "minor", "--to", "1.1.0")[0], 2)
        self.assertEqual(self.run_tool("--from", "1.0.0")[0], 2)


class WorkingTreeAndMissing(Base):
    def test_working_tree_head(self):
        (self.repo.root / "api" / "events.txt").write_text("cycle.started\n")
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = ac.main(["--repo", str(self.repo.root), "--base", "v1.0.0",
                          "--format", "json"])
        self.assertEqual(rc, 0, err.getvalue())
        names = {(c["what"], c["name"]) for c in json.loads(out.getvalue())["changes"]}
        self.assertEqual(names, {("removed", "cycle.ended")})

    def test_base_without_api_folder(self):
        self.repo.git("checkout", "-q", "--orphan", "empty")
        self.repo.git("rm", "-rq", "--cached", ".")
        self.repo.git("commit", "-q", "--allow-empty", "-m", "empty")
        self.repo.git("tag", "empty")
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            rc = ac.main(["--repo", str(self.repo.root), "--base", "empty",
                          "--head", "v1.0.0", "--format", "json"])
        self.assertEqual(rc, 0)
        changes = json.loads(out.getvalue())["changes"]
        self.assertTrue(changes and all(c["what"] == "added" for c in changes))

    def test_unknown_ref(self):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            rc = ac.main(["--repo", str(self.repo.root), "--base", "nope"])
        self.assertEqual(rc, 2)
        self.assertIn("api_changes: git", err.getvalue())


OPENAPI = """\
openapi: 3.1.0
info:
  title: Things
  version: 1.0.0
security:
  - person: []
paths:
  /things/{id}:
    parameters:
      - $ref: "#/components/parameters/id"
    get:
      summary: One thing.
      parameters:
        - {name: limit, in: query, schema: {type: integer, maximum: 100}}
      responses:
        200:
          description: The thing.
          headers:
            ETag: {schema: {type: string}}
          content:
            application/json:
              schema: {$ref: "#/components/schemas/Thing"}
        404: &problem
          description: No such thing.
          content:
            application/problem+json:
              schema: {$ref: problem.schema.json}
    put:
      security: []
      requestBody:
        content:
          application/json:
            schema:
              type: object
              required: [name]
              properties:
                name: {type: string}
      responses:
        204: {description: Kept.}
        404: *problem
    delete:
      x-building: bin
      responses:
        204: {description: Gone.}
components:
  parameters:
    id: {name: id, in: path, required: true, schema: {type: string}}
  securitySchemes:
    person: {type: http, scheme: bearer, description: A person.}
  schemas:
    Thing:
      type: object
      properties:
        name: {type: string}
        parts:
          type: array
          items: {$ref: "#/components/schemas/Thing"}
"""
GET, PUT = "GET /things/{id}", "PUT /things/{id}"


class Routes(Base):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Repo(pathlib.Path(self.tmp.name))
        self.repo.beside = {name: {} for name in ("problem.schema.json", "other.schema.json")}
        self.repo.commit({"openapi.yaml": OPENAPI}, "v1.0.0")

    def told(self, *pairs: tuple[str, str]) -> list[tuple[str, str, str, bool]]:
        """What a minor says of the document with these words changed."""
        text = OPENAPI
        for old, new in pairs:
            self.assertEqual(text.count(old), 1, old)
            text = text.replace(old, new)
        self.repo.commit({"openapi.yaml": text}, "head")
        for change in self.changes("--kind", "patch"):
            self.assertIn("marked", change)
        return [(c["what"], c["name"], c.get("detail", ""), "marked" in c)
                for c in self.changes("--kind", "minor")]

    def test_an_added_answer_is_marked_in_a_patch_alone(self):
        new = ("        204: {description: Kept.}\n",
               "        204: {description: Kept.}\n        503: {description: Later.}\n")
        self.assertEqual(self.told(new), [("added", f"{PUT} 503", "", False)])
        self.assertEqual(self.run_tool("--kind", "patch", "--strict")[0], 1)
        self.assertEqual(self.run_tool("--kind", "minor", "--strict")[0], 0)
        self.repo.commit({"openapi.yaml": OPENAPI}, "head")
        self.assertEqual(self.run_tool("--kind", "patch", "--strict")[0], 0)

    def test_each_part_of_a_route_is_compared(self):
        limit = "        - {name: limit, in: query, schema: {type: integer, maximum: 100}}\n"
        etag = "            ETag: {schema: {type: string}}\n"
        body = "      requestBody:\n        content:"
        for old, new, want in (
            # A route.
            ("    delete:\n      x-building: bin", "    delete:", [("added", "DELETE /things/{id}", "", False)]),
            ("    put:\n", "    patch:\n",
             [("added", "PATCH /things/{id}", "", False), ("removed", PUT, "", True)]),
            # A parameter.
            (limit, limit + "        - {name: q, in: query, schema: {type: string}}\n",
             [("added", f"{GET} query q", "", False)]),
            (limit, limit + "        - {name: q, in: query, required: true}\n",
             [("added", f"{GET} query q", "required", True)]),
            ("      parameters:\n" + limit, "", [("removed", f"{GET} query limit", "", True)]),
            ("in: query,", "in: query, required: true,", [("changed", f"{GET} query limit", "now required", True)]),
            ("in: query,", "in: header,",
             [("added", f"{GET} header limit", "", False), ("removed", f"{GET} query limit", "", True)]),
            ("in: query,", "in: query, explode: false,",
             [("changed", f"{GET} query limit", "explode: true -> false", True)]),
            ("maximum: 100", "maximum: 50",
             [("changed", f"{GET} query limit", "maximum: 100 -> 50, narrowed", True)]),
            # One of the path counts for each of its methods.
            ("required: true, schema: {type: string}", "required: true, schema: {type: integer}",
             [("changed", f"{m} path id", 'type: "string" -> "integer"', True) for m in (GET, PUT)]),
            # A body.
            (body, "      requestBody:\n        required: true\n        content:",
             [("changed", f"{PUT} body", "now required", True)]),
            ("                name: {type: string}\n      resp", "                name: {type: string}\n"
             "                note: {type: string}\n      resp",
             [("added", f"{PUT} body application/json note", 'type "string"', False)]),
            ("required: [name]\n              properties:\n",
             "required: [name, note]\n              properties:\n                note: {type: string}\n",
             [("added", f"{PUT} body application/json note", 'type "string", required', True)]),
            ("required: [name]\n              properties:\n",
             "required: [name]\n              properties:\n                note: {required: [a], properties: {a: {}}}\n",
             [("added", f"{PUT} body application/json note", "", False),
              ("added", f"{PUT} body application/json note.a", "required", False)]),
            (body + "\n", body + "\n          text/plain: {}\n", [("added", f"{PUT} body text/plain", "", False)]),
            # An answer.
            ("        204: {description: Kept.}\n", "", [("removed", f"{PUT} 204", "", True)]),
            (etag, "", [("removed", f"{GET} 200 header etag", "", True)]),
            (etag, etag + "            Age: {required: true}\n",
             [("added", f"{GET} 200 header age", "", False)]),
            ("ETag: {schema: {type: string}}", "ETag: {schema: {type: integer}}",
             [("changed", f"{GET} 200 header etag", 'type: "string" -> "integer"', True)]),
            ("ETag", "etag", []),
            ('schema: {$ref: "#/components/schemas/Thing"}\n', "{}\n".replace("{}", "example: 1"),
             [("changed", f"{GET} 200 application/json", "no schema now", True)]),
            # What a `$ref` into the document points to, also inside itself.
            ("    Thing:\n      type: object\n      properties:\n",
             "    Thing:\n      type: object\n      properties:\n        size: {type: integer}\n",
             [("added", f"{GET} 200 application/json parts[].size", 'type "integer"', False),
              ("added", f"{GET} 200 application/json size", 'type "integer"', False)][1:]),
            ("$ref: problem.schema.json", "$ref: other.schema.json",
             [("changed", f"{m} 404 application/problem+json",
               '$ref: "problem.schema.json" -> "other.schema.json"', True) for m in (GET, PUT)]),
            # Who may ask.
            ("      security: []\n", "", [("changed", PUT, "security", True)]),
            ("scheme: bearer", "scheme: basic", [("changed", GET, "security", True)]),
            # Words.
            ("One thing.", "A thing.", []),
            ("description: A person.", "description: Somebody.", []),
            ("title: Things", "title: Parts", []),
        ):
            with self.subTest(old=old, new=new):
                self.assertEqual(self.told((old, new)), want)

    def told_of(self, was: str, now: str, extra: tuple[str, str] = ("", "")) -> list[tuple[str, str, bool]]:
        """What a minor says when the body of a PUT, or else the answer of a
        GET, goes from one schema to another; first of the body."""
        out = []
        for part in ("body", "200"):
            texts = []
            for schema, more in zip((was, now), extra):
                holder = "requestBody: {content: {a/b: {schema: %s}}}" if part == "body" else (
                    "responses: {200: {content: {a/b: {schema: %s}}}}")
                texts.append("openapi: 3.1.0\npaths:\n  /x:\n    put:\n      " + holder % schema
                             + "\ncomponents:\n  schemas:\n    Name: {properties: {name: {type: string}}}\n"
                             "    Tok: {required: [token], properties: {token: {type: string}}}\n" + more)
            self.repo.commit({"openapi.yaml": texts[0]}, "v1.0.0")
            self.repo.commit({"openapi.yaml": texts[1]}, "head")
            out.append([(c["what"], c["name"].removeprefix(f"PUT /x {part} a/b").strip(), "marked" in c)
                        for c in self.changes("--kind", "minor")])
        return out

    def test_a_word_that_is_not_known_is_told_and_marked(self):
        ref = "{$ref: '#/components/schemas/Name'}"
        for was, now, where in (
            ("{type: object}", "{type: object, nullable: true}", ""),
            ("{default: 1}", "{default: 2}", ""), ("{x: 1}", "{y: 1}", ""),
            ("{const: 1}", "{const: true}", ""), ("{const: null}", "{}", ""),
            ("{}", "{dependentRequired: {a: [b]}}", ""), ("{}", "{required: [a]}", ""),
            ("{}", "{readOnly: true}", ""), ("{properties: {a: true}}", "{properties: {a: false}}", "a"),
            ("{additionalProperties: {type: string}}", "{additionalProperties: {type: integer}}", "*"),
            ("{patternProperties: {^a: {type: string}}}", "{patternProperties: {^a: {type: integer}}}", '{"^a"}'),
            ("{not: {type: string}}", "{not: {type: integer}}", "(not)"),
            ("{if: {type: string}}", "{if: {type: integer}}", "(if)"),
            ("{prefixItems: [{type: string}]}", "{prefixItems: [{type: integer}]}", "prefixItems[0]"),
            ("{contains: {type: string}}", "{contains: {type: integer}}", "(contains)"),
            ("{allOf: [%s, {type: object}]}" % ref, "{allOf: [%s, {type: object, required: [name]}]}" % ref, "allOf[1]"),
            ("{discriminator: {propertyName: a}}", "{discriminator: {propertyName: b}}", ""),
        ):
            with self.subTest(was=was, now=now):
                for told in self.told_of(was, now):
                    self.assertTrue(told)
                    for what, name, is_marked in told:
                        self.assertEqual((what, name, is_marked), ("changed", where, True))
        for told in self.told_of("{type: object}", "{type: object, additionalProperties: false}"):
            self.assertEqual(told, [("added", "*", True)])
        for told in self.told_of("{type: object, additionalProperties: false}", "{type: object}"):
            self.assertEqual(told, [("removed", "*", True)])

    def test_what_an_asker_must_send_is_marked_in_a_body_alone(self):
        name, tok = "{$ref: '#/components/schemas/Name'}", "{$ref: '#/components/schemas/Tok'}"
        for was, now, new, marked in (
            (name, "{allOf: [%s, %s]}" % (name, tok), None, None),
            ("{allOf: [%s, {type: object}]}" % name, "{allOf: [%s, {type: object}, %s]}" % (name, tok),
             "allOf[2].token", True),
            ("{properties: {a: {}}}", "{required: [a.b], properties: {a: {}, a.b: {}}}", '"a.b"', True),
            ("{properties: {a: {}}}", "{properties: {a: {}, b: {required: [c], properties: {c: {}}}}}", "b.c", False),
            ("{properties: {a: {}}}", "{required: [b], properties: {a: {}, b: {required: [c], properties: {c: {}}}}}",
             "b.c", True),
            ("{anyOf: [%s, {type: string}]}" % name, "{anyOf: [%s, {type: string}, %s]}" % (name, tok),
             "anyOf[2].token", False),
        ):
            with self.subTest(was=was, now=now):
                body, answer = self.told_of(was, now)
                if new is None:
                    self.assertTrue(any(is_marked for _, _, is_marked in body))
                    continue
                self.assertIn(("added", new, marked), body)
                self.assertFalse([one for one in answer if one[2]])

    def test_a_shape_that_a_discriminator_names_is_followed(self):
        cat = "    Cat: {allOf: [{$ref: '#/components/schemas/Name'}, {properties: {lives: {type: %s}}}]}\n"
        extra = (cat % "integer", cat % "string")
        by_map = "{discriminator: {propertyName: k, mapping: {c: %s}}}"
        for to in ("'#/components/schemas/Cat'", "Cat"):
            for told in self.told_of(by_map % to, by_map % to, extra):
                self.assertEqual(told, [("changed", "when c.allOf[1].lives", True)])
        # Without a mapping the name of the shape is the value that is sent.
        by_name = "{oneOf: [{$ref: '#/components/schemas/%s'}], discriminator: {propertyName: k}}"
        dog = (extra[0], extra[0].replace("Cat", "Dog"))
        for told in self.told_of(by_name % "Cat", by_name % "Dog", dog):
            self.assertIn(("removed", "when Cat", True), told)
        both = by_name.replace("propertyName: k", "propertyName: k, mapping: {c: '#/components/schemas/%s'}")
        self.assertEqual(self.told_of(both % ("Cat", "Cat"), both % ("Dog", "Dog"), dog), [[], []])

    def test_who_inherits_from_a_shape_with_a_discriminator_is_followed(self):
        def shapes(lives: str) -> str:
            return ("    Pet: {discriminator: {propertyName: k}}\n"
                    "    Cat: {allOf: [{$ref: '#/components/schemas/Pet'}, {properties: {name: {}}}]}\n"
                    "    Kitten: {allOf: [{$ref: '#/components/schemas/Cat'}, {properties: {lives: {type: %s}}}]}\n"
                    "    Stone: {allOf: [{$ref: '#/components/schemas/Name'}, {type: %s}]}\n" % (lives, lives))
        pet = "{$ref: '#/components/schemas/Pet'}"
        for told in self.told_of(pet, pet, (shapes("integer"), shapes("string"))):
            self.assertEqual(told, [("changed", "when Kitten.allOf[1].lives", True)])
        # A listed value stands before a component of the same name, whose own
        # shape is told apart by it no more; and an alias is the shape itself.
        for pet, dog, where in (
            ("{discriminator: {propertyName: k, mapping: {Dog: '#/components/schemas/DogV2'}}}", "DogV2", "Dog"),
            ("{discriminator: {propertyName: k}}", "Dog", "Dog"),
        ):
            for order, above in itertools.product((("DogV2", "Dog"), ("Dog", "DogV2")), ("Pet", "Other")):
                def zoo(lives: str) -> str:
                    return ("    Pet: %s\n    Other: {$ref: '#/components/schemas/Pet'}\n" % pet + "".join(
                        "    %s: {allOf: [{$ref: '#/components/schemas/%s'}, {properties: {lives: {type: %s}}}]}\n"
                        % (name, above, lives if name == dog else "boolean") for name in order))
                with self.subTest(pet=pet, order=order, above=above):
                    ref = "{$ref: '#/components/schemas/Pet'}"
                    for told in self.told_of(ref, ref, (zoo("integer"), zoo("string"))):
                        self.assertIn(("changed", f"when {where}.allOf[1].lives", True), told)

    def test_what_is_put_beside_a_shape_is_judged(self):
        name = "{$ref: '#/components/schemas/Name'}"
        for more in ("writeOnly: true", "nullable: true", "default: 1", "x: 1"):
            for now in ("{$ref: '#/components/schemas/Name', %s}" % more, "{allOf: [%s, {%s}]}" % (name, more)):
                with self.subTest(now=now):
                    for told in self.told_of("{allOf: [%s, {}]}" % name if "allOf" in now else name, now):
                        self.assertTrue([one for one in told if one[2]], told)
        for was, now in (("{allOf: [{}, {}]}", "{allOf: [{}, {}, {contains: {type: string}}]}"),
                         ("{type: string}", "{type: string, anyOf: [{maxLength: 3}]}")):
            for told in self.told_of(was, now):
                self.assertTrue([one for one in told if one[2]], told)
        # An answer that promises more is an addition.
        _, answer = self.told_of(name, "{$ref: '#/components/schemas/Name', required: [name], maxProperties: 3}")
        self.assertEqual([one[2] for one in answer], [False])

    def test_under_a_not_more_is_less(self):
        for was, now in (
            ("{not: {enum: [a]}}", "{not: {enum: [a, b]}}"),
            ("{not: {anyOf: [{type: string}, {type: integer}]}}",
             "{not: {anyOf: [{type: string}, {type: integer}, {type: boolean}]}}"),
            ("{if: {properties: {a: {}}}}", "{if: {properties: {a: {}, b: {type: string}}}}"),
            ("{contains: {enum: [a]}, maxContains: 1}", "{contains: {enum: [a, b]}, maxContains: 1}"),
        ):
            with self.subTest(now=now):
                for told in self.told_of(was, now):
                    self.assertTrue(told)
                    self.assertTrue(all(one[2] for one in told), told)

    def test_a_new_property_may_hold_a_not(self):
        for told in self.told_of("{properties: {a: {}}}", "{properties: {a: {}, b: {not: {type: string}}}}"):
            self.assertEqual(sorted(told), [("added", "b", False), ("added", "b(not)", False)])

    def test_no_two_places_have_one_name(self):
        for word in ("not", "if", "then", "else", "contains", "propertyNames", "contentSchema"):
            for form in ("{properties: {%s: {type: %s}}, %s: {type: boolean}}", "{properties: {a: {properties: "
                         "{%s: {type: %s}}, %s: {type: boolean}}}}"):
                with self.subTest(word=word):
                    for told in self.told_of(form % (word, "string", word), form % (word, "integer", word)):
                        self.assertEqual([(what, is_marked) for what, _, is_marked in told], [("changed", True)])
        for told in self.told_of("{additionalProperties: true, unevaluatedProperties: false}",
                                 "{unevaluatedProperties: false}"):
            self.assertEqual(told, [("removed", "*", True)])
        two = OPENAPI.replace("name: limit, in: query,", "name: a, in: query, schema: {type: string}}\n"
                              "        - {name: a b, in: query, schema: {type: string}}\n"
                              "        - {name: limit, in: query,")
        self.assertNotEqual(two, OPENAPI)
        self.repo.commit({"openapi.yaml": two}, "v1.0.0")
        self.repo.commit({"openapi.yaml": OPENAPI}, "head")
        self.assertEqual(self.names(), {("openapi.yaml", "removed", 'GET /things/{id} query a'),
                                        ("openapi.yaml", "removed", 'GET /things/{id} query "a b"')})

    def test_only_what_is_alike_is_told_as_one(self):
        def doc(shape: str) -> str:
            body = "requestBody: {content: {a/b: {schema: {properties: {%s}}}}}"
            answer = "responses: {200: {content: {a/b: {schema: {properties: {%s}}}}}}"
            return "openapi: 3.1.0\npaths:\n" + "".join(
                f"  /{i}:\n    put:\n      {(body if i % 2 else answer) % (shape % ('string' if i < 8 else 'integer') if shape else '')}\n"
                for i in range(16))
        self.repo.commit({"openapi.yaml": doc("name: {type: %s}")}, "v1.0.0")
        self.repo.commit({"openapi.yaml": doc("")}, "head")
        told = [(c["name"], c["detail"]) for c in self.changes()]
        self.assertEqual(sorted(told), [
            ("name", 'type "integer"; in 4 places, the first PUT /10 200 a/b'),
            ("name", 'type "integer"; in 4 places, the first PUT /11 body a/b'),
            ("name", 'type "string"; in 4 places, the first PUT /0 200 a/b'),
            ("name", 'type "string"; in 4 places, the first PUT /1 body a/b')])

    def test_what_goes_whole_is_told_once(self):
        put = "        404: *problem\n"
        without = OPENAPI.replace(put, "")
        self.assertNotEqual(without, OPENAPI)
        for old, new, want in ((OPENAPI, without, "removed"), (without, OPENAPI, "added")):
            self.repo.commit({"openapi.yaml": old}, "v1.0.0")
            self.repo.commit({"openapi.yaml": new}, "head")
            self.assertEqual(self.names(), {("openapi.yaml", want, "PUT /things/{id} 404")})
        texts = [without.replace("204: {description: Kept.}", "204: {content: {'text/plain%s': {}}}" % more)
                 for more in ("; charset=utf-8", ";charset=utf-8")]
        self.repo.commit({"openapi.yaml": texts[0]}, "v1.0.0")
        self.repo.commit({"openapi.yaml": texts[1]}, "head")
        self.assertNotEqual(*texts)
        self.assertEqual(self.changes(), [])

    def test_one_more_way_in_is_an_addition(self):
        one, two = "      security: [{person: []}]", "      security: [{person: []}, {}]"
        for old, new, want in ((one, two, "added"), (two, one, "changed")):
            texts = [OPENAPI.replace("      security: []", x) for x in (old, new)]
            self.assertNotIn(OPENAPI, texts)
            self.repo.commit({"openapi.yaml": texts[0]}, "v1.0.0")
            self.repo.commit({"openapi.yaml": texts[1]}, "head")
            told = [(c["what"], "marked" in c) for c in self.changes("--kind", "minor")]
            self.assertEqual(told, [(want, want == "changed")])

    def test_a_long_document_is_compared_in_seconds(self):
        many = "{oneOf: [%s]}"
        began = time.monotonic()
        self.told_of(many % ", ".join(f"{{const: {i}}}" for i in range(1000)),
                     many % ", ".join(f"{{const: {i}, type: integer}}" for i in range(1000)))
        self.assertLess(time.monotonic() - began, 20)

    def test_the_same_said_in_another_way_is_no_change(self):
        ref = "{$ref: '#/components/schemas/Name'}"
        flat = "{properties: {name: {type: string}}}"
        loop = ("", "    Tree: {properties: {kids: {items: {$ref: '#/components/schemas/Tree'}}}}\n",
                "    Wood: {properties: {kids: {items: {$ref: '#/components/schemas/Wood'}}}}\n")
        for was, now, extra in (
            (ref, flat, ("", "")), (ref, "{$ref: '#/components/schemas/Name', title: A, examples: [1], x-a: 2}", ("", "")),
            (ref, "{allOf: [%s], description: A}" % ref, ("", "")),
            ("{oneOf: [{type: string, description: a}, {type: integer}]}",
             "{oneOf: [{type: integer}, {type: string, description: b}]}", ("", "")),
            ("{type: [string, 'null']}", "{type: ['null', string]}", ("", "")), ("{type: [string]}", "{type: string}", ("", "")),
            ("{items: true, nullable: false}", "true", ("", "")), ("{enum: [a, b]}", "{enum: [b, a]}", ("", "")),
            ("{not: {enum: [a, b]}}", "{not: {enum: [b, a]}}", ("", "")),
            ("{$ref: '#/components/schemas/Tree'}", "{$ref: '#/components/schemas/Wood'}", loop[1:]),
        ):
            with self.subTest(was=was, now=now):
                self.assertEqual(self.told_of(was, now, extra), [[], []])
        self.repo.commit({"openapi.yaml": OPENAPI}, "v1.0.0")
        for old, new in (
            ("paths:\n", "paths:\n  x-a: text\n"),
            ("      responses:\n        200", "      responses:\n        x-a: text\n        200"),
            ("in: query,", "in: query, style: form, explode: true, allowReserved: false,"),
            ("    person: {type", "    human: {type"),
        ):
            pairs = [(old, new)] + ([("- person", "- human")] if "human" in new else [])
            self.assertEqual(self.told(*pairs), [], new)
        self.repo.commit({"openapi.yaml": OPENAPI.replace("      security: []", "      security: [{}]")}, "head")
        self.assertEqual(self.changes(), [])

    def test_what_stands_beside_a_reference_of_a_path_counts(self):
        def doc(more: str) -> str:
            return ("openapi: 3.1.0\npaths:\n  /x:\n    $ref: '#/components/pathItems/P'\n" + more
                    + "components: {pathItems: {P: {get: {responses: {200: {description: a}}}}}}\n")
        self.repo.commit({"openapi.yaml": doc("    delete: {responses: {}}\n")}, "v1.0.0")
        self.repo.commit({"openapi.yaml": doc("")}, "head")
        self.assertEqual(self.names(), {("openapi.yaml", "removed", "DELETE /x")})

    def test_whatever_is_wrong_with_a_document_is_two_and_never_one(self):
        put = "openapi: 3.1.0\npaths:\n  /x:\n    put:\n      %s\n"
        chain = "".join(f"    S{i}: {{$ref: '#/components/schemas/S{i + 1}'}}\n" for i in range(500)) + "    S500: {}\n"
        all_of = "".join(f"    S{i}: {{properties: {{" + ", ".join(
            f"p{k}: {{$ref: '#/components/schemas/S{k}'}}" for k in range(12)) + "}}\n" for i in range(12))
        first = put % "requestBody: {content: {a/b: {schema: {$ref: '#/components/schemas/S0'}}}}"
        twice = "\n".join(f"a{i}: &a{i} [*a{i - 1}, *a{i - 1}]" for i in range(1, 40))
        for text in (put % "security: [a]", put % "responses: [a]", put % "parameters: 3",
                     put % "requestBody: {content: [a]}", put % "responses: {200: {headers: [a]}}",
                     put % "responses: {200: {content: {a/b: {schema: 3}}}}", "paths: {}\ncomponents: [x]\nsecurity: [{a: []}]",
                     "openapi: 3\npaths: {/x: {$ref: x.yaml}}", put % "requestBody: {$ref: b.yaml}",
                     put % "parameters: [{$ref: p.json}]", put % "requestBody: {content: {a/b: {schema: {$ref: '#Cat'}}}}",
                     put % "requestBody: {$ref: '#/a', required: true}\na: {}",
                     *(put % ("requestBody: {content: {a/b: {schema: {%s}}}}" % ref) for ref in (
                         "$ref: shapes/a.schema.json", "$ref: a.yaml", "$ref: ../a.schema.json", "$ref: a.schema.json",
                         "$ref: 'https://example.org/a.schema.json'", "$dynamicRef: '#a'", "$recursiveRef: '#'",
                         "$id: a", "discriminator: {propertyName: a, mapping: {b: '#/no'}}")),
                     "a: " + "9" * 5000, "a: 1\nb: \udcff",
                     first + "components:\n  schemas:\n" + chain, first + "components:\n  schemas:\n" + all_of,
                     "a0: &a0 x\n" + twice):
            with self.subTest(text[:90]):
                for ref, other in (("head", "v1.0.0"), ("v1.0.0", "head")):
                    self.repo.commit({"openapi.yaml": OPENAPI}, other)
                    path = self.repo.root / "api/openapi.yaml"
                    path.write_bytes(text.encode("utf-8", "surrogateescape"))
                    self.repo.git("commit", "-qam", ref)
                    self.repo.git("tag", "-f", ref)
                    for more in ((), ("--format", "json")):
                        rc, out, _ = self.run_tool("--strict", "--kind", "patch", *more)
                        self.assertEqual(rc, 2 if ref == "head" else 0)
                        self.assertIn("could not be judged" if ref == "head" else "are not compared", out)
                        self.assertNotIn("Recursion", out)

    def test_a_document_that_goes_is_told_also_when_the_released_one_can_t_be_read(self):
        self.repo.commit({"openapi.yaml": "a: b: c"}, "v1.0.0")
        self.repo.commit({}, "head")
        self.assertEqual(self.names(), {("openapi.yaml", "removed", "openapi.yaml")})

    def test_where_the_shape_stands_is_no_change(self):
        inline = "schema: {type: string}}\n          content"
        self.assertEqual(self.told((inline, "$ref: '#/components/headers/tag'}\n          content"),
                                   ("components:\n", "components:\n  headers:\n    tag: {schema: {type: string}}\n")), [])

    def test_a_change_in_many_places_is_told_once(self):
        more = "".join(f"  /more/{i}:\n    get:\n      responses:\n        404: *problem\n" for i in range(3))
        self.repo.commit({"openapi.yaml": OPENAPI.replace("components:\n", more + "components:\n")}, "v1.0.0")
        text = OPENAPI.replace("components:\n", more + "components:\n").replace(
            "            application/problem+json:\n", "            text/plain: {}\n            application/problem+json:\n")
        self.repo.commit({"openapi.yaml": text}, "head")
        change, = self.changes("--kind", "patch")
        self.assertEqual((change["name"], change["detail"]),
                         ("404 text/plain", "in 5 places, the first GET /more/0"))
        self.assertIn("marked", change)

    def test_a_document_at_one_commit_only_is_added_or_removed(self):
        self.repo.commit({}, "head")
        self.assertEqual(self.names("--kind", "minor"), {("openapi.yaml", "removed", "openapi.yaml")})
        self.repo.commit({}, "v1.0.0")
        self.repo.commit({"openapi.yaml": OPENAPI}, "head")
        self.assertEqual(self.names(), {("openapi.yaml", "added", "openapi.yaml")})

    def test_one_that_cannot_be_read_stops_the_run_at_the_head_and_is_said_at_the_base(self):
        bad = OPENAPI.replace("title: Things", "title: Things: all")
        self.repo.commit({"openapi.yaml": bad}, "head")
        rc, out, err = self.run_tool()
        self.assertEqual(rc, 2)
        # In the notes too, where a pipe may have lost the status.
        self.assertIn("**The API changes could not be judged: api/openapi.yaml at head: line 3, column 16: ", out)
        self.assertIn("api/openapi.yaml at head: line 3, column 16: ", err)
        self.repo.commit({"openapi.yaml": bad}, "v1.0.0")
        self.repo.commit({"openapi.yaml": OPENAPI}, "head")
        rc, out, _ = self.run_tool("--kind", "patch", "--strict")
        self.assertEqual(rc, 0)
        self.assertIn("The routes are not compared: ", out.splitlines()[-1])
        self.assertIn("The routes are not compared: api/openapi.yaml at v1.0.0: line 3, column 16: ", out)
        self.assertIn("No other API changes.", out)
        self.assertIn("line 3", json.loads(self.run_tool("--format", "json")[1])["note"])

    def test_a_document_that_does_not_hold_together_is_refused(self):
        for old, new, why in (
            ("#/components/parameters/id", "#/components/parameters/no", "points to nothing"),
            ("id: {name: id, in: path, required: true, schema: {type: string}}",
             "id: {$ref: '#/components/parameters/id'}", "points to itself"),
            ("    person: {type", "    robot: {type", "'person' is not in the document"),
            ("paths:\n  /things/{id}:", "paths: [a]\nmore:\n  /things/{id}:", "`paths` is no map"),
        ):
            with self.subTest(why):
                self.repo.commit({"openapi.yaml": OPENAPI.replace(old, new)}, "head")
                rc, _, err = self.run_tool()
                self.assertEqual(rc, 2)
                self.assertIn(why, err)


class YamlReader(unittest.TestCase):
    def test_it_reads_what_json_says(self):
        for text, want in (
            ("a: 1", {"a": 1}),
            ("---\na: -1.5e3 # more\n200: x", {"a": -1500.0, "200": "x"}),
            ("a: true\nb: false\nc: null\nd:\ne: 'true'\nf: 1.0.0\ng: a#b\nh: http://x/y?z",
             {"a": True, "b": False, "c": None, "d": None, "e": "true", "f": "1.0.0", "g": "a#b", "h": "http://x/y?z"}),
            ("# head\na:\n  b:\n    c: 1\n\n  # between\n  d: 2\ne: 3\n", {"a": {"b": {"c": 1}, "d": 2}, "e": 3}),
            ("a:\n- 1\n- 2\nb:\n  - c: 1\n    d: 2\n  - - 3\n    - 4\n  -\n    e: 5\n  -\n",
             {"a": [1, 2], "b": [{"c": 1, "d": 2}, [3, 4], {"e": 5}, None]}),
            ('"a b": 1\n\'c\' : 2\n/a/{b}: 3\n$ref: 4', {"a b": 1, "c": 2, "/a/{b}": 3, "$ref": 4}),
            ("a: one\n  two\n\n  three # end\nb: x", {"a": "one two\nthree", "b": "x"}),
            ('a: "one\n  two \\"q\\" \\u00e4\\n"\nb: \'it\'\'s\n\n  so\'', {"a": 'one two "q" \u00e4\n', "b": "it's\nso"}),
            ("a: |\n  one\n    two\n\n  three\n\nb: |-\n  x\nc: |+\n  y\n\n",
             {"a": "one\n  two\n\nthree\n", "b": "x", "c": "y\n\n"}),
            ("a: >\n  one\n  two\n\n  three: 3 # no comment\n    more\n  four\nb: >-\n  x\n  y\nc: |2\n   z\n",
             {"a": "one two\nthree: 3 # no comment\n  more\nfour\n", "b": "x y", "c": " z\n"}),
            ("a: [1, 'b', \"c,\", d e, [f], {g: h}, ]\nb: {c: 1, \"d\":2, 'e': [], f: {}}\nc: [\n  x, # one\n  y\n]",
             {"a": [1, "b", "c,", "d e", ["f"], {"g": "h"}], "b": {"c": 1, "d": 2, "e": [], "f": {}}, "c": ["x", "y"]}),
            ("a: &one\n  b: 1\nc: *one\nd: &two x\ne:\n  - *two\n  - &three\n    f: 2\n  - *three",
             {"a": {"b": 1}, "c": {"b": 1}, "d": "x", "e": ["x", {"f": 2}, {"f": 2}]}),
            ("a: |\n  x", {"a": "x"}), ("a: |2\n   \nb: 1", {"a": " \n", "b": 1}),
        ):
            with self.subTest(text):
                read = ac.Yaml(text).read()
                self.assertEqual(json.dumps(read), json.dumps(want))

    def test_where_it_stops_is_told_to_the_column(self):
        for text, where in (("a: b\n  c d: e", "line 2, column 6: "), ("a: b: c", "line 1, column 5: "),
                            ("a:  %b", "line 1, column 5: "), ("a: [b, *c]", "line 1, column 8: "),
                            ("a: 1\nb:\tc", "line 2, column 3: "), ("a: 'b' c", "line 1, column 7: ")):
            with self.subTest(text), self.assertRaises(ac.Failure) as caught:
                ac.Yaml(text).read()
            self.assertTrue(str(caught.exception).startswith(where), caught.exception)

    def test_what_it_does_not_take_is_refused_with_its_line(self):
        for text, line, why in (
            ("a: 1\n\tb: 2", 2, "a tab"), ("a: 1\r\nb: 2", 1, "character"),
            ("a: 1\n<<: 2", 2, "'<<'"), ("a: {<<: 2}", 1, "'<<'"), ("a: 1\n? b", 2, "no key"), ("a: 1\n? b: 1", 2, "'?'"),
            ("a: !x 1", 1, "'!'"), ("a: *b", 1, "no such"), ("a: &b 1\nc: &b 2", 2, "twice"), ("a: &b\n  c: *b", 2, "no such"),
            ("a:\n  - &b c: 1", 2, "'&b'"), ("a: [*b]", 1, "inside brackets"), ("a: [&b c]", 1, "inside brackets"),
            ("a: 1\nb: 2\na: 3", 3, "twice"), ("a: {b: 1, b: 2}", 1, "twice"), ("a: 1\n--- \nb: 2", 2, "second document"),
            ("a: 1\n...", 2, "second document"), ("--- a: 1", 1, "'---'"), ("a: b: c", 1, "': '"), ("a: b\n  c: d", 2, "': '"), ("a: b:", 1, "': '"),
            ("a: 'b' c", 1, "more after"), ("a: [b] c", 1, "more after"),
            ("a: 'b", 1, "never ends"), ("a: 'b\nc'", 1, "never ends"), ("a: [b,\n  c", 1, "never ends"),
            ("a: [b\n  c]", 2, "no ','"), ("a: [b: c]", 1, "no ','"), ("a: {b}", 1, "no key"), ("a: {b: }", 1, "no key"),
            ("a: [,]", 1, "inside brackets"), ('a: "\\q"', 1, "quoted text"), ('a: "\\ud83d\\ude00"', 1, "half of a character"),
            ("a:\n  b: 1\n c: 2", 3, "does not belong"), ("a:\n  - 1\n  b: 2", 3, "does not belong"), ("- a", 1, "is a map"),
            ("a", 1, "is a map"), ("", 1, "is a map"), ("[a]", 1, "is a map"), ("a: |x\n  b", 1, "head of a text"),
            ("a: |\n    \n  b", 3, "more blanks"), ("a: %b", 1, "'%'"), ("a: @b", 1, "'@'"), ("a: `b", 1, "'`'"),
            ("a: 1 # b\n  c", 2, "does not belong"),
            *((f"a: {w}", 1, "one reader of YAML") for w in ("no", "Yes", "on", "OFF", "~", "True", "NULL", "010",
                                                             "0x1f", "1_000", "+1", ".5", "1.", ".inf", "12:30")),
            ("a: [no]", 1, "one reader of YAML"), ("a: " + "[" * 99 + "]" * 99, 1, "levels"),
            ("\n".join(" " * i + "a:" for i in range(99)), 62, "levels"),
        ):
            with self.subTest(text):
                with self.assertRaises(ac.Failure) as caught:
                    ac.Yaml(text).read()
                self.assertTrue(str(caught.exception).startswith(f"line {line}, column "), caught.exception)
                self.assertIn(why, str(caught.exception))


if __name__ == "__main__":
    unittest.main()
