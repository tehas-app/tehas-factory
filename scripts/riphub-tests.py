#!/usr/bin/env python3
# Copyright 2026 Jani Tarvainen
# SPDX-License-Identifier: Apache-2.0
"""The test moves' ledger and its check (RipHub 2.2, unit F-T0s).

    scripts/riphub-tests.py [--root DIR] [--summary FILE]

The record docs/specs/2026-12-riphub-test-moves.md section 4: one ledger
per suite, `docs/audits/riphub-tests/<package>-<file>.tsv`, written by the
change that moves the file. A law is the sentence a test proves; the move
is done when each law before has a law after or a written ruling.

A ledger is tab-separated. The first non-comment line is the header
`law    before_test    kinds    after_test    how    note`; each later
non-comment line is one row, six fields. A line whose first character is
`#` is a comment, unless after the header it holds the six fields of a
row: a law may begin with the `#` of an issue number. Two comments steer
the check:

- `# file <path>` names the Rust test file the ledger is for, as a path
  from the repository root;
- `# state seeded` (the default) or `# state landed` says who has written
  the ledger: `seeded` holds the laws of the record, filled as units land;
  `landed` says the unit has moved the file and completed every row.

`kinds` is a comma-separated list of the fourteen kinds of the record's
3.3, each a whole number 1 to 14. `how` is one of `moved`, `stronger`,
`plugin`, `cut`, `ruled`, `FOUND`. `weaker` is not a word of this file.
`after_test` is `same`, `-` (the law lives elsewhere: `plugin`, `cut` or
`ruled`), or the name of a `#[test]` of the file.

The check, at `landed` (the six checks of the record's section 4):

- every `#[test]` of the file is a row: its name stands in some row's
  `before_test` or `after_test`;
- every row has a `how`;
- every `after_test` exists: `same` names a `#[test]` that stands in
  `before_test`, and a name is a `#[test]` of the file;
- no `plugin` row lacks a note;
- the number of `#[test]`s of the file is not below the rows of the ledger
  minus its `plugin`, `cut` and `ruled` rows;
- the file holds no `gh` word (a whole word, so `github` and `ghs_poll`
  pass and `w.gh()` does not).

At `seeded` the ledger holds rows whose after columns are open (empty
`after_test` and `how`), as the unit that moves the file will fill them;
a completed seeded row is a ruling of the record itself: `plugin`, `cut`
or `ruled` with its note. No seeded row claims a moved law. Row structure
is checked in both states.

The run prints one line per ledger, the totals per suite, and the red list
of `FOUND` rows (the record: the totals go to the plan issue with the red
list).

Exit codes: 0 every ledger holds, 1 a ledger fails a check, 2 the ledger
folder or a file it names cannot be read. Needs python3, standard library
only. No network, no git.
"""

import argparse
import os
import re
import sys

LEDGER_DIR = os.path.join("docs", "audits", "riphub-tests")
HEADER = ["law", "before_test", "kinds", "after_test", "how", "note"]
HOWS = {"moved", "stronger", "plugin", "cut", "ruled", "FOUND"}
GONE = {"plugin", "cut", "ruled"}  # the laws that live elsewhere: after_test is -
MOVED = {"moved", "stronger", "FOUND"}  # a moved law names an after test
STATES = {"seeded", "landed"}
KINDS = [str(n) for n in range(1, 15)]
GH_WORD = re.compile(r"\bgh\b")
TEST_FN = re.compile(r"\bfn\s+(\w+)\s*\(")
SHOWN = 20


class LedgerError(Exception):
    """The ledger folder, or a file it names, cannot be read."""


class Row:
    def __init__(self, n, fields, path):
        self.n, self.path = n, path
        self.law, self.before_test, self.kinds, self.after_test, self.how, self.note = fields

    def where(self):
        return f"{self.path}:{self.n}"


class Ledger:
    def __init__(self, path):
        self.path = path
        self.name = os.path.basename(path)
        self.state = "seeded"
        self.file = None
        self.rows = []
        self.problems = []


def check_kinds(text, where):
    """Problems naming `where` for a kinds field: a comma-separated list of
    the fourteen kinds, or empty."""
    if text == "":
        return []
    bad = [p for p in text.split(",") if p not in KINDS]
    if bad:
        return [f"{where}: kinds must be a comma-separated list of 1 to 14, not {text!r}"]
    return []


def read_ledger(path):
    """The ledger at `path` as parsed, with its problems. LedgerError when
    the file is there and cannot be read."""
    try:
        with open(path, encoding="utf-8") as f:
            text = f.read()
    except OSError as e:
        raise LedgerError(f"{path}: cannot be read ({e.strerror or e})")
    ledger = Ledger(path)
    header_seen = False
    for n, line in enumerate(text.split("\n"), 1):
        if not line.strip():
            continue
        is_row = header_seen and len(line.split("\t")) == len(HEADER)
        if line.lstrip().startswith("#") and not is_row:
            body = line.lstrip()[1:].strip()
            if body.startswith("file "):
                ledger.file = body[len("file"):].strip()
            elif body.startswith("state"):
                state = body[len("state"):].strip()
                if state not in STATES:
                    ledger.problems.append(f"{ledger.path}:{n}: state must be one of {', '.join(sorted(STATES))}")
                else:
                    ledger.state = state
            continue
        if not header_seen:
            header_seen = True
            fields = line.split("\t")
            if fields != HEADER:
                ledger.problems.append(f"{ledger.path}:{n}: the header must be {chr(9).join(HEADER)!r}, not {line!r}")
            continue
        fields = line.split("\t")
        if len(fields) != len(HEADER):
            ledger.problems.append(f"{ledger.path}:{n}: a row has {len(fields)} fields, not {len(HEADER)}")
            continue
        row = Row(n, fields, ledger.path)
        ledger.rows.append(row)
    if not header_seen:
        ledger.problems.append(f"{ledger.path}: no header line {chr(9).join(HEADER)!r}")
    return ledger


def structure(ledger):
    """The row checks that hold in both states: kinds, how, plugin notes."""
    for row in ledger.rows:
        w = row.where()
        if not row.law.strip():
            ledger.problems.append(f"{w}: the law is empty")
        if not row.before_test.strip():
            ledger.problems.append(f"{w}: before_test is empty")
        ledger.problems += check_kinds(row.kinds, w)
        if row.how and row.how not in HOWS:
            ledger.problems.append(f"{w}: how must be one of {', '.join(sorted(HOWS))}, not {row.how!r}")
        if row.how == "plugin" and not row.note.strip():
            ledger.problems.append(f"{w}: a plugin row must name the plugin's law in note, or say none")
        if ledger.state == "seeded":
            if row.how in MOVED:
                ledger.problems.append(f"{w}: a moved law belongs to a landed ledger")
            elif row.how and row.how not in GONE:
                ledger.problems.append(f"{w}: how must be one of {', '.join(sorted(HOWS))}, not {row.how!r}")
            elif row.after_test or row.how:
                if row.how not in GONE or row.after_test != "-":
                    ledger.problems.append(f"{w}: a seeded row leaves after_test and how open, "
                                           f"or is a ruling of the record (plugin, cut, ruled) at after_test - with its note")
    return ledger.problems


def rust_tests(path):
    """The names of the `#[test]` functions of the Rust file at `path`, in
    the order they appear. LedgerError when it cannot be read."""
    try:
        with open(path, encoding="utf-8", errors="replace") as f:
            lines = f.read().split("\n")
    except OSError as e:
        raise LedgerError(f"{path}: cannot be read ({e.strerror or e})")
    names, i = [], 0
    while i < len(lines):
        if "#[test]" in lines[i]:
            for j in range(i + 1, min(i + 12, len(lines))):
                m = TEST_FN.search(lines[j])
                if m:
                    if m.group(1) not in names:
                        names.append(m.group(1))
                    break
        i += 1
    return names


def check_landed(ledger, root):
    """The six checks of the record's section 4, on a landed ledger."""
    if not ledger.file:
        ledger.problems.append(f"{ledger.path}: a landed ledger needs a # file comment naming the test file")
        return
    full = os.path.join(root, ledger.file)
    if not os.path.isfile(full):
        raise LedgerError(f"{ledger.path}: # file names {ledger.file}, and it is not there")
    names = rust_tests(full)

    for row in ledger.rows:
        w = row.where()
        for field, value in (("law", row.law), ("before_test", row.before_test),
                             ("kinds", row.kinds), ("after_test", row.after_test), ("how", row.how)):
            if not value.strip():
                ledger.problems.append(f"{w}: a landed row must fill {field}")
        if row.how not in HOWS:
            continue
        if row.after_test == "same":
            if row.before_test not in names:
                ledger.problems.append(f"{w}: after_test same, and before_test {row.before_test!r} is no #[test] of {ledger.file}")
        elif row.after_test == "-":
            if row.how not in GONE:
                ledger.problems.append(f"{w}: after_test - is for plugin, cut and ruled rows, not for {row.how}")
        elif row.after_test and row.after_test not in names:
            ledger.problems.append(f"{w}: after_test {row.after_test!r} is no #[test] of {ledger.file}")

    said = set()
    for row in ledger.rows:
        if row.before_test.strip():
            said.add(row.before_test)
        if row.after_test not in ("", "-", "same"):
            said.add(row.after_test)
    for name in names:
        if name not in said:
            ledger.problems.append(f"{ledger.path}: #[test] {name} of {ledger.file} has no row")

    dropped = sum(1 for row in ledger.rows if row.how in GONE)
    if len(names) < len(ledger.rows) - dropped:
        ledger.problems.append(f"{ledger.path}: {len(ledger.rows)} laws before, {dropped} of them plugin, cut or ruled, "
                               f"and the file holds {len(names)} #[test]s: the laws after fall below the laws before")

    with open(full, encoding="utf-8", errors="replace") as f:
        for n, line in enumerate(f.read().split("\n"), 1):
            if GH_WORD.search(line):
                ledger.problems.append(f"{ledger.file}:{n}: a landed file holds no gh word")


def totals(ledgers):
    """(rows, moved, dropped, found) over the ledgers of one suite."""
    rows = sum(len(l.rows) for l in ledgers)
    moved = sum(1 for l in ledgers for r in l.rows if r.how in MOVED)
    dropped = sum(1 for l in ledgers for r in l.rows if r.how in GONE)
    found = sum(1 for l in ledgers for r in l.rows if r.how == "FOUND")
    return rows, moved, dropped, found


def run(root, summary):
    """The check over every ledger under --root. Returns the exit code."""
    directory = os.path.join(root, LEDGER_DIR)
    if not os.path.isdir(directory):
        print(f"riphub-tests: {LEDGER_DIR}: no such folder", file=sys.stderr)
        return 2
    ledgers = []
    for name in sorted(os.listdir(directory)):
        if not name.endswith(".tsv"):
            continue
        if not name[0].isalnum():
            print(f"riphub-tests: {LEDGER_DIR}/{name}: skipped, a ledger is named after its suite", file=sys.stderr)
            continue
        ledgers.append(read_ledger(os.path.join(directory, name)))

    out = ["## RipHub test moves", ""]
    failures, red = [], []
    for ledger in ledgers:
        structure(ledger)
        if ledger.state == "landed":
            check_landed(ledger, root)
        for r in ledger.rows:
            if r.how == "FOUND":
                red.append(f"  {ledger.name}: {r.law} ({r.where()})")
        state = "landed" if ledger.state == "landed" else "seeded"
        out.append(f"- `{ledger.name}`: {len(ledger.rows)} laws, {state}")
        failures += ledger.problems

    suites = {}
    for ledger in ledgers:
        suite = ledger.name[:-len(".tsv")].split("-")[0]
        suites.setdefault(suite, []).append(ledger)
    out += ["", "| Suite | Ledgers | Laws | Moved | Elsewhere | FOUND |", "| --- | --- | --- | --- | --- | --- |"]
    for suite in sorted(suites):
        rows, moved, dropped, found = totals(suites[suite])
        out.append(f"| {suite} | {len(suites[suite])} | {rows} | {moved} | {dropped} | {found} |")
    if red:
        out += ["", "### Red list", ""] + red
    if failures:
        out += ["", "### What fails", ""] + failures
    else:
        out += ["", "Every ledger holds."]
    text = "\n".join(out) + "\n"
    print(text)
    if summary:
        with open(summary, "a", encoding="utf-8") as f:
            f.write(text)
    return 1 if failures else 0


def main(argv=None):
    parser = argparse.ArgumentParser(
        prog="riphub-tests.py",
        description="Check the test moves' ledgers of docs/audits/riphub-tests (RipHub 2.2).")
    parser.add_argument("--root", default=os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                        help="the repository to check (default: the one this script lives in)")
    parser.add_argument("--summary", help="append the report to this file as well")
    args = parser.parse_args(argv)
    try:
        return run(args.root, args.summary)
    except LedgerError as e:
        print(f"riphub-tests: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.exit(main())
