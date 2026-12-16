#!/usr/bin/env python3
# Copyright 2026 Jani Tarvainen
# SPDX-License-Identifier: Apache-2.0
"""Tests of scripts/riphub-tests.py, on throwaway ledgers. No network.
Run: python3 -I scripts/riphub-tests_test.py"""

import contextlib
import importlib.util
import io
import os
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)

_spec = importlib.util.spec_from_file_location("riphub_tests", os.path.join(HERE, "riphub-tests.py"))
rt = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(rt)

LEDGERS = os.path.join("docs", "audits", "riphub-tests")
HEADER = "\t".join(["law", "before_test", "kinds", "after_test", "how", "note"])
RUST = "#[test]\nfn a() {\n    assert!(true);\n}\n\n#[test]\nfn b() {\n    assert!(true);\n}\n"


def ledger_text(rows=(), state=None, file=None, comments=(), header=HEADER):
    out = [f"# file {file}"] if file else []
    if state:
        out.append(f"# state {state}")
    out += [f"# {c}" for c in comments]
    out.append(header)
    for r in rows:
        out.append("\t".join((list(r) + ["", "", ""])[:6]))
    return "\n".join(out) + "\n"


def row(law, before, kinds, after="", how="", note=""):
    return (law, before, kinds, after, how, note)


MOVED_TWO = [row("a marks the ticket", "a", "1", "same", "moved"),
             row("b writes nothing", "b", "2", "same", "moved")]


class Tree:
    def __init__(self, files):
        """files: {path from the repository root: text}."""
        self.tmp = tempfile.TemporaryDirectory()
        unittest.addModuleCleanup(self.tmp.cleanup)
        self.root = self.tmp.name
        os.makedirs(os.path.join(self.root, LEDGERS), exist_ok=True)
        for path, text in files.items():
            full = os.path.join(self.root, path)
            os.makedirs(os.path.dirname(full), exist_ok=True)
            with open(full, "w") as f:
                f.write(text)

    def put(self, path, text):
        """Write a file by its path from the repository root."""
        full = os.path.join(self.root, path)
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w") as f:
            f.write(text)

    def run(self, *args):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = rt.main(["--root", self.root, "--summary", os.devnull, *args])
        return code, out.getvalue() + err.getvalue()


class Empty(unittest.TestCase):
    def test_a_folder_of_nothing_holds(self):
        code, out = Tree({}).run()
        self.assertEqual(code, 0, out)
        self.assertIn("Every ledger holds", out)

    def test_a_header_only_ledger_holds(self):
        code, out = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text()}).run()
        self.assertEqual(code, 0, out)
        self.assertIn("`x-a.tsv`: 0 laws, seeded", out)

    def test_a_missing_folder_is_exit_2(self):
        tmp = tempfile.TemporaryDirectory()
        unittest.addModuleCleanup(tmp.cleanup)
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = rt.main(["--root", tmp.name, "--summary", os.devnull])
        self.assertEqual(code, 2)
        self.assertIn("no such folder", err.getvalue())

    def test_the_repository_as_it_stands_holds(self):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = rt.main(["--root", ROOT, "--summary", os.devnull])
        self.assertEqual(code, 0, out.getvalue() + err.getvalue())


class Seeded(unittest.TestCase):
    def test_open_rows_hold(self):
        t = Tree({os.path.join(LEDGERS, "console-status.tsv"): ledger_text(
            rows=[row("the law says it", "status.rs:611", "1"),
                  row("another law", "status.rs:944", "9,2")],
            file="console/tests/status.rs")})
        code, out = t.run()
        self.assertEqual(code, 0, out)

    def test_a_record_ruling_holds(self):
        t = Tree({os.path.join(LEDGERS, "console-labels.tsv"): ledger_text(
            rows=[row("the provider's spelling", "labels.rs:199", "13", "-", "plugin", "pg tests: label_create")],
            file="console/tests/labels.rs")})
        code, out = t.run()
        self.assertEqual(code, 0, out)

    def test_a_plugin_ruling_without_a_note_fails(self):
        t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(
            rows=[row("spelling", "a.rs:1", "13", "-", "plugin")], file="src/a.rs")})
        code, out = t.run()
        self.assertEqual(code, 1)
        self.assertIn("a plugin row must name", out)

    def test_a_moved_row_in_a_seeded_ledger_fails(self):
        t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(
            rows=[row("written", "a", "1", "same", "moved")], file="src/a.rs", state="seeded")})
        code, out = t.run()
        self.assertEqual(code, 1)
        self.assertIn("belongs to a landed ledger", out)

    def test_a_seeded_row_with_one_open_column_fails(self):
        t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(
            rows=[row("half filled", "a.rs:2", "2", "same")], file="src/a.rs")})
        code, out = t.run()
        self.assertEqual(code, 1)
        self.assertIn("leaves after_test and how open", out)

    def test_a_law_may_begin_with_the_hash_of_an_issue(self):
        t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(
            rows=[row("#7 is not marked when its write is refused", "a.rs:69", "9,2")], file="src/a.rs")})
        code, out = t.run()
        self.assertEqual(code, 0, out)
        self.assertIn("`x-a.tsv`: 1 laws, seeded", out)

    def test_an_unknown_state_fails(self):
        t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(state="done")})
        code, out = t.run()
        self.assertEqual(code, 1)
        self.assertIn("state must be one of", out)

    def test_bad_kinds_fail_in_both_states(self):
        for state in (None, "landed"):
            with self.subTest(state=state):
                t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(
                    rows=[row("l", "a", "1,15")], file="src/a.rs", state=state),
                    "src/a.rs": RUST})
                code, out = t.run()
                self.assertEqual(code, 1, out)
                self.assertIn("kinds must be a comma-separated list of 1 to 14", out)

    def test_kinds_may_name_a_kind_twice_as_the_record_does(self):
        t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(rows=[row("l", "a", "4,2,2")], file="src/a.rs")})
        code, out = t.run()
        self.assertEqual(code, 0, out)

    def test_an_unknown_how_fails(self):
        t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(
            rows=[row("l", "a", "1", "-", "nearer")], file="src/a.rs")})
        code, out = t.run()
        self.assertEqual(code, 1)
        self.assertIn("how must be one of", out)

    def test_a_short_row_fails(self):
        t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(file="src/a.rs")})
        t.put(os.path.join(LEDGERS, "x-a.tsv"), ledger_text(file="src/a.rs") + "l\tb\t1\n")
        code, out = t.run()
        self.assertEqual(code, 1)
        self.assertIn("a row has 3 fields", out)

    def test_a_wrong_header_fails(self):
        t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(header="law\tbefore\tkinds")})
        code, out = t.run()
        self.assertEqual(code, 1)
        self.assertIn("the header must be", out)

    def test_a_row_without_a_law_fails(self):
        t = Tree({os.path.join(LEDGERS, "x-a.tsv"): ledger_text(rows=[row("", "a.rs:1", "2")], file="src/a.rs")})
        code, out = t.run()
        self.assertEqual(code, 1)
        self.assertIn("the law is empty", out)

    def test_a_ledger_named_after_a_dot_is_skipped(self):
        t = Tree({os.path.join(LEDGERS, ".scratch.tsv"): ledger_text()})
        code, out = t.run()
        self.assertEqual(code, 0)
        self.assertIn("skipped", out)


class Landed(unittest.TestCase):
    def landed(self, rows=MOVED_TWO, rust=RUST, state="landed", file="src/a.rs"):
        files = {os.path.join(LEDGERS, "console-x.tsv"): ledger_text(rows=rows, state=state, file=file)}
        if rust is not None:
            files["src/a.rs"] = rust
        return Tree(files)

    def test_a_fully_written_ledger_holds(self):
        code, out = self.landed().run()
        self.assertEqual(code, 0, out)
        self.assertIn("`console-x.tsv`: 2 laws, landed", out)

    def test_a_landed_ledger_without_a_file_fails(self):
        code, out = self.landed(file=None).run()
        self.assertEqual(code, 1)
        self.assertIn("needs a # file comment", out)

    def test_a_landed_ledger_naming_no_such_file_is_exit_2(self):
        code, out = self.landed(rust=None).run()
        self.assertEqual(code, 2)
        self.assertIn("is not there", out)

    def test_a_test_without_a_row_fails(self):
        code, out = self.landed(rows=MOVED_TWO[:1]).run()
        self.assertEqual(code, 1)
        self.assertIn("#[test] b of src/a.rs has no row", out)

    def test_an_incomplete_row_fails(self):
        code, out = self.landed(rows=[row("written", "a", "1", "same", ""),
                                      row("other", "b", "2", "same", "moved")]).run()
        self.assertEqual(code, 1)
        self.assertIn("a landed row must fill how", out)

    def test_an_after_test_that_does_not_exist_fails(self):
        code, out = self.landed(rows=[row("written", "a", "1", "marks_it", "moved"),
                                      row("other", "b", "2", "same", "moved")]).run()
        self.assertEqual(code, 1)
        self.assertIn("is no #[test] of src/a.rs", out)

    def test_same_needs_its_before_name_to_be_a_test(self):
        code, out = self.landed(rows=[row("written", "gone", "1", "same", "moved"),
                                      row("other", "b", "2", "same", "moved")]).run()
        self.assertEqual(code, 1)
        self.assertIn("before_test 'gone' is no #[test]", out)

    def test_a_dash_needs_a_row_that_lives_elsewhere(self):
        code, out = self.landed(rows=[row("written", "a", "1", "-", "moved"),
                                      row("other", "b", "2", "same", "moved")]).run()
        self.assertEqual(code, 1)
        self.assertIn("after_test - is for plugin, cut and ruled rows", out)

    def test_the_laws_after_may_not_fall_below_the_laws_before(self):
        code, out = self.landed(rows=[row("one", "a", "1", "same", "moved"),
                                      row("two", "b", "2", "same", "moved"),
                                      row("three", "a", "1", "a", "moved"),
                                      row("elsewhere", "old", "13", "-", "plugin", "pg: x")]).run()
        self.assertEqual(code, 1)
        self.assertIn("fall below the laws before", out)

    def test_a_landed_file_holding_the_gh_word_fails(self):
        code, out = self.landed(rust="#[test]\nfn a() {\n    has(&w.gh(), \"issue edit\");\n}\n\n#[test]\nfn b() {}\n").run()
        self.assertEqual(code, 1)
        self.assertIn("src/a.rs:3: a landed file holds no gh word", out)

    def test_words_built_on_gh_do_not_fail(self):
        code, out = self.landed(rust="#[test]\nfn a() {\n    let ghs_poll = \"github words\";\n    assert!(ghs_poll.len() > 0);\n}\n\n#[test]\nfn b() {}\n").run()
        self.assertEqual(code, 0, out)

    def test_a_found_row_is_on_the_red_list(self):
        code, out = self.landed(rows=[row("nothing is written", "a", "2", "same", "FOUND", "owner/repo#7"),
                                      row("other", "b", "2", "same", "moved")]).run()
        self.assertEqual(code, 0, out)
        self.assertIn("Red list", out)
        self.assertIn("nothing is written", out)

    def test_a_found_row_whose_law_begins_with_a_hash_is_on_the_red_list(self):
        code, out = self.landed(rows=[row("#7 is not marked when its write is refused", "a", "9,2", "same", "FOUND", "owner/repo#77"),
                                      row("other", "b", "2", "same", "moved")]).run()
        self.assertEqual(code, 0, out)
        self.assertIn("Red list", out)
        self.assertIn("#7 is not marked when its write is refused", out)

    def test_a_plugin_row_needs_no_test(self):
        code, out = self.landed(rows=[row("written", "a", "1", "same", "moved"),
                                      row("other", "b", "2", "same", "moved"),
                                      row("spelling", "old", "13", "-", "plugin", "pg tests: board.open")]).run()
        self.assertEqual(code, 0, out)

    def test_the_totals_are_printed_per_suite(self):
        t = self.landed()
        t.put(os.path.join(LEDGERS, "dispatch-y.tsv"), ledger_text())
        code, out = t.run()
        self.assertEqual(code, 0, out)
        self.assertIn("| console | 1 | 2 | 2 | 0 | 0 |", out)
        self.assertIn("| dispatch | 1 | 0 | 0 | 0 | 0 |", out)


class Help(unittest.TestCase):
    def test_help_exits_0(self):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            with self.assertRaises(SystemExit) as e:
                rt.main(["--help"])
        self.assertEqual(e.exception.code, 0)
        self.assertIn("--root", out.getvalue())


if __name__ == "__main__":
    unittest.main()
