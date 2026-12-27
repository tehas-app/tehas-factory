#!/usr/bin/env python3
# Copyright 2026 Jani Tarvainen
# SPDX-License-Identifier: Apache-2.0
"""The API changes between two commits of a part, from its `api/` files.

Python 3.11 or later and git; no network, no third-party packages.

What it reads, at each of the two commits (contracts C2 and C3):

- the newest `api/surface-<major>.<minor>.txt`: one public name per line;
- `api/commands.txt`: a command per line, its flags and its marks. Only
  what is public is compared: a command marked `building=<feature>`, a flag
  marked `--flag:building=<feature>` and a flag named in
  `internal=<flag>,...` are not, so a feature that ships shows as added;
- every other list `api/<name>.txt` (`events.txt`, `features.txt`, ...),
  one entry per line, except the frozen `<name>-<x.y.z>.txt` records;
- every `api/*.schema.json`: each property's path, type, enum, const,
  `$ref`, whether it is required, and the keywords that bound its values
  (`format`, `pattern`, `minLength`, `maxLength`, `minimum`, `maximum`,
  `exclusiveMinimum`, `exclusiveMaximum`, `multipleOf`, `minItems`,
  `maxItems`, `uniqueItems`, `minProperties`, `maxProperties`). A change
  to a bound says whether it narrowed or widened what the schema accepts,
  when that can be told: a new lower bound above the old narrows, a
  removed `pattern` widens, a changed `pattern` is only changed. Under C3
  a narrowing or a widening is a change to the contract.
  Each further word, as `additionalProperties`, `not` or `default`, is held
  against the other side as it is written and told as a change, without a
  judgement. Not compared is only this: `$id`, the texts `title`,
  `summary`, `description`, `example`, `examples`, `externalDocs`,
  `$comment`, `deprecated`, `operationId`, `tags`, and names that begin
  with `x-`;
- `api/openapi.yaml`: each path and method, its parameters (those of the
  path count for each of its methods), its body, its answers by status with
  their headers, the schema of each of these by media type, and what a caller
  has to bring to be let in. A `$ref` into the document is followed, and so
  is each shape that a discriminator names. A schema may refer to an
  `api/*.schema.json` too: that reference is kept as written, as the file is
  compared by itself. A reference elsewhere is refused. A path or method that
  carries `x-building` is not compared, like a command that is being built.
  A word that the script does not know is compared too, and a change of it is
  told as one. Not compared is only this: `title`, `summary`, `description`,
  `example`, `examples`, `externalDocs`, `$comment`, `deprecated`,
  `operationId`, `tags`, `servers`, `links`, `callbacks`, `webhooks`, `info`,
  `openapi`, `jsonSchemaDialect`, the names of security schemes and of
  components, a component or an entry of `$defs` that nothing in a route
  refers to, and other names that begin with `x-`.
  The script reads the part of YAML that such a document needs, and refuses
  any other with its line and column (class Yaml).

Lines that are empty or start `#` are comments. A name is compared as
written, so a reworded comment is no change.

What it writes: Markdown (or JSON with `--format json`) listing what was
added, removed and changed. A CI job appends it to the job summary on every
pull request; a release workflow writes it as "API changes in vX.Y.Z".

When it knows what kind of release the head is (`--kind`, or `--from` and
`--to` versions), it marks what C4 and C3 forbid:

- a major: nothing is marked;
- a minor: every removal and change is marked (only additions are allowed),
  and of a route also an addition that callers must send: a required
  parameter, body or property of a body; and one that the script does not
  judge, as `additionalProperties` where there was none;
- a patch: every difference is marked (a patch changes no surface).

A pre-release is judged as the release it leads to: `2.0.0-alpha.2` is a
major, `2.1.0-beta.1` a minor.

Exit 0, or 1 with `--strict` when something is marked, or 2 when the changes
could not be judged: a usage or git error, a file at the head that can't be
read, or a fault of the script. A caller lets no status but 0 pass. The
reason of a 2 is on standard output too, as a pipe may lose the status. An
`openapi.yaml` at the base that can't be read is said, first and last, and
its routes are not compared: what was released can't be mended.
"""
from __future__ import annotations

import argparse
import json
import os
import pathlib
import re
import subprocess
import sys
import typing
import urllib.parse
from dataclasses import dataclass, field

SURFACE = re.compile(r"surface-([0-9]+)\.([0-9]+)\.txt")
FROZEN = re.compile(r".+-[0-9]+\.[0-9]+\.[0-9]+\.txt")
SEMVER = re.compile(
    r"v?([0-9]+)\.([0-9]+)\.([0-9]+)(?:-([0-9A-Za-z.-]+))?(?:\+[0-9A-Za-z.-]+)?"
)
KINDS = ("major", "minor", "patch")
OPENAPI = "openapi.yaml"


def reason(err: Exception) -> str:
    return str(err) if isinstance(err, Failure) else f"{type(err).__name__}: {err}"


class Failure(Exception):
    """A usage or git error: exit 2."""


# --- reading a commit ------------------------------------------------------


class Tree:
    """The `api/` files of one commit, or of the working tree."""

    def __init__(self, repo: pathlib.Path, ref: str | None, api: str):
        self.repo, self.ref, self.api = repo, ref, api.strip("/")

    def names(self) -> list[str]:
        """The file names directly under `api/`."""
        if self.ref is None:
            folder = self.repo / self.api
            if not folder.is_dir():
                return []
            return sorted(p.name for p in folder.iterdir() if p.is_file())
        git(self.repo, "rev-parse", "--verify", "--quiet", f"{self.ref}^{{commit}}")
        out = git(self.repo, "ls-tree", "--name-only", self.ref, "--", f"{self.api}/")
        prefix = f"{self.api}/"
        return sorted(line[len(prefix):] for line in out.splitlines()
                      if line.startswith(prefix) and "/" not in line[len(prefix):])

    def read(self, name: str) -> str:
        if self.ref is None:
            return (self.repo / self.api / name).read_text(encoding="utf-8")
        return git(self.repo, "show", f"{self.ref}:{self.api}/{name}")


def git(repo: pathlib.Path, *args: str) -> str:
    run = subprocess.run(["git", "-C", str(repo), *args], capture_output=True,
                         text=True)
    if run.returncode != 0:
        why = run.stderr.strip() or f"exit {run.returncode}"
        raise Failure(f"git {' '.join(args)}: {why}")
    return run.stdout


def entries(text: str) -> list[str]:
    """The lines of a list that are not comments, stripped, in order."""
    out = []
    for line in text.splitlines():
        line = line.strip()
        if line and not line.startswith("#"):
            out.append(line)
    return out


# --- reading api/openapi.yaml -----------------------------------------------

# The words that one reader of YAML takes for a string and another for a
# boolean, nothing or a number.
DOUBTFUL = re.compile(
    r"~|yes|no|on|off|[Tt]rue|TRUE|[Ff]alse|FALSE|[Nn]ull|NULL"
    r"|[-+]?\.(?:inf|nan)|[-+]?0[0-9_]+|[-+]?0[xob][0-9a-f_]+|\+[0-9.].*|[-+]?[0-9][0-9_]*_[0-9_.]*"
    r"|[-+]?[0-9]+(?::[0-5]?[0-9])+|[-+]?(?:[0-9]+\.|\.[0-9]+)(?:e[-+]?[0-9]+)?",
    re.IGNORECASE)
NUMBER = re.compile(r"-?(?:0|[1-9][0-9]*)(\.[0-9]+)?([eE][-+]?[0-9]+)?")
WORDS = {"true": True, "false": False, "null": None}
ESCAPES = {'"': '"', "\\": "\\", "/": "/", "b": "\b", "f": "\f", "n": "\n", "r": "\r", "t": "\t", "0": "\0"}
HEADER = re.compile(r"([|>])(?:([1-9])([-+]?)|([-+])([1-9]?))?")
DEEP = 60
MOST_PARTS = 100_000  # of a document, with all that is repeated or referred to


class Yaml:
    """The part of YAML that an OpenAPI document needs, read as YAML 1.2.

    Maps and lists by their indentation, plain and quoted scalars over one or
    more lines, `|` and `>` texts, lists and maps in brackets, and a value
    named with `&name` that `*name` repeats further down. What is not read is
    refused with its line and never guessed at: tabs, tags, merge keys, `?`
    keys, a key given twice, a second document, and a plain word that readers
    of YAML take differently (`no`, `010`).
    A key is always its text, as in JSON: `200:` is "200".
    """

    def __init__(self, text: str):
        self.lines = text.removesuffix("\n").split("\n")
        self.is_ended = text.endswith("\n")
        self.at = 0
        self.names: set[str] = set()
        self.named: dict[str, tuple[object, int]] = {}  # those whose value is read, with its size
        self.size = 0
        for i, line in enumerate(self.lines):
            if (bad := re.search(r"[^\x20-\x7e\x85\xa0-\ud7ff\ue000-\ufefe\uff00-\ufffd\U00010000-\U0010ffff]", line)):
                self.refuse("a tab" if bad.group() == "\t" else f"the character {ascii(bad.group())}", i,
                            bad.start())

    def refuse(self, why: str, line: int | None = None, column: int | None = None) -> typing.NoReturn:
        line = min(self.at if line is None else line, len(self.lines) - 1)
        if column is None:
            column = len(self.lines[line]) - len(self.lines[line].lstrip())
        raise Failure(f"line {line + 1}, column {column + 1}: {why}")

    def read(self) -> object:
        if self.look() and re.match(r"---( |$)", self.lines[self.at]):
            if self.lines[self.at].split(" #")[0].rstrip() != "---":
                self.refuse("more behind '---'")
            self.at += 1
        if not self.look() or self.is_item(self.indent()) or self.key(self.indent()) is None:
            self.refuse("no key: the document is a map")
        value = self.mapping(self.indent(), 0)
        if self.look():
            self.refuse("this does not belong to what is above it")
        return value

    def look(self) -> bool:
        """Goes to the next line that says something. False at the end."""
        while self.at < len(self.lines):
            if (line := self.lines[self.at].strip()) and not line.startswith("#"):
                if re.match(r"(---|\.\.\.)( |$)", self.lines[self.at]) and self.at and any(
                        x.strip() and not x.startswith("#") for x in self.lines[:self.at]):
                    self.refuse("a second document")
                return True
            self.at += 1
        return False

    def indent(self) -> int:
        line = self.lines[self.at]
        return len(line) - len(line.lstrip())

    def node(self, above: int, depth: int) -> object:
        """What begins on this line, as part of something indented by `above`."""
        if depth > DEEP:
            self.refuse(f"more than {DEEP} levels")
        column = self.indent()
        if self.is_item(column):
            return self.sequence(column, depth)
        if self.key(column) is not None:
            return self.mapping(column, depth)
        return self.value(column, above, depth)

    def is_item(self, column: int) -> bool:
        return re.match(r"-( |$)", self.lines[self.at][column:]) is not None

    def sequence(self, column: int, depth: int) -> list:
        out = []
        while self.look() and self.indent() == column and self.is_item(column):
            line, before = self.lines[self.at], self.size
            rest, name = self.naming(line[column + 1:])
            if not rest.strip() or rest.lstrip().startswith("#"):
                self.at += 1
                out.append(self.node(column, depth + 1) if self.look() and self.indent() > column else None)
            else:
                # What follows the dash stands there as on a line of its own.
                self.lines[self.at] = line[:column] + " " + rest
                if name and (self.is_item(self.indent()) or self.key(self.indent()) is not None):
                    self.refuse(f"'&{name}' before a key or a dash of the same line")
                out.append(self.node(column, depth + 1))
            self.keep(name, out[-1], before)
            self.shallower(column)
        return out

    def naming(self, rest: str) -> tuple[str, str]:
        """What follows a `&name`, at the same places of the line, and that name."""
        found = re.match(r" *&([A-Za-z0-9_-]+)(?= |$)", rest)
        if not found:
            return rest, ""
        if found[1] in self.names:
            self.refuse(f"'&{found[1]}' is there twice")
        self.names.add(found[1])
        return " " * found.end() + rest[found.end():], found[1]

    def keep(self, name: str, value: object, before: int) -> None:
        """Counts a value, and keeps one that has a name. One that is repeated
        counts whole each time."""
        self.size += 1
        if self.size > MOST_PARTS:
            self.refuse(f"with what is repeated more than {MOST_PARTS} values")
        if name:
            self.named[name] = (value, self.size - before)

    def shallower(self, column: int) -> None:
        if self.look() and self.indent() > column:
            self.refuse("this does not belong to what is above it")

    def key(self, column: int) -> tuple[str, int] | None:
        """The key that the line has at `column`, and where its value begins."""
        line = self.lines[self.at]
        if line[column] in "\"'":
            begun = self.at
            text, end = self.quoted(column)
            is_key = self.at == begun and re.match(r" *:( |$)", line[end:])
            self.at = begun
            return (text, line.index(":", end) + 1) if is_key else None
        if line[column] in "[{":
            return None
        found = re.match(r"((?:(?! #|:(?: |$)).)+):(?= |$)", line[column:])
        if not found:
            return None
        name = found[1].rstrip()
        if name[0] in "&*!|>%@`,]}#" or re.match(r"[?-]( |$)", name) or name == "<<":
            self.refuse(f"{name.split()[0]!r} where a key is")
        return name, column + found.end()

    def mapping(self, column: int, depth: int) -> dict:
        out: dict = {}
        while self.look() and self.indent() == column:
            found = None if self.is_item(column) else self.key(column)
            if found is None:
                self.refuse("no key, where the lines above have one")
            name, end = found
            if name in out:
                self.refuse(f"the key {name!r} is there twice")
            before = self.size
            rest, label = self.naming(self.lines[self.at][end:])
            if rest.strip() and not rest.lstrip().startswith("#"):
                out[name] = self.value(end + len(rest) - len(rest.lstrip()), column, depth)
            else:
                self.at += 1
                is_there = self.look() and (self.indent() > column or self.indent() == column and self.is_item(column))
                out[name] = self.node(column, depth + 1) if is_there else None
            self.keep(label, out[name], before)
            self.shallower(column)
        return out

    def value(self, column: int, above: int, depth: int) -> object:
        """A scalar or something in brackets. It ends with its line."""
        first = self.lines[self.at][column]
        if first in "|>":
            return self.block(column, above)
        if first in "\"'":
            text, end = self.quoted(column, above)
        elif first in "[{":
            text, end = self.bracket(column, depth)
        elif first == "*":
            found = re.match(r"\*([A-Za-z0-9_-]+)(?= |$)", self.lines[self.at][column:])
            if not found or found[1] not in self.named:
                self.refuse("'*' with no such '&' above", column=column)
            text, size = self.named[found[1]]
            self.size, end = self.size + size, column + found.end()
        elif first in "&!%@`,]}#" or re.match(r"[?:-]( |$)", self.lines[self.at][column:]):
            self.refuse(f"{first!r} where a value is", column=column)
        else:
            return self.plain(column, above)
        if not re.fullmatch(r" *| +#.*", self.lines[self.at][end:]):
            self.refuse("more after the end of a value", column=end)
        self.at += 1
        return text

    def plain(self, column: int, above: int) -> object:
        begun, words, blank = self.at, "", 0
        text, begins = self.lines[self.at][column:], column
        while True:
            is_last = " #" in text
            text = text.split(" #")[0].rstrip()
            if (colon := re.search(r":( |$)", text)):
                self.refuse("': ' in a plain text begins a key: quote the text, or write it with '>-'",
                            column=begins + colon.start())
            text = text.lstrip()
            words += ("\n" * blank or " ") * bool(words) + text
            self.at += 1
            blank = 0
            while self.at < len(self.lines) and not self.lines[self.at].strip():
                self.at += 1
                blank += 1
            if (is_last or self.at == len(self.lines) or self.indent() <= above
                    or self.lines[self.at].lstrip().startswith("#")):
                break
            text, begins = self.lines[self.at], 0
        return self.word(words, begun, column)

    def word(self, text: str, line: int | None = None, column: int | None = None) -> object:
        if text in WORDS:
            return WORDS[text]
        if (number := NUMBER.fullmatch(text)):
            if len(text) > 300:
                self.refuse("a number of more than 300 signs", line, column)
            return float(text) if number[1] or number[2] else int(text)
        if DOUBTFUL.fullmatch(text):
            self.refuse(f"{text!r} is a word to one reader of YAML and something else to another: "
                        "quote it, or write true, false, null or a plain number", line, column)
        return text

    def quoted(self, column: int, above: int = -1) -> tuple[str, int]:
        """The text in quotes that begins at `column`, and where its last line goes on."""
        begun, mark = self.at, self.lines[self.at][column]
        line, i, out = self.lines[self.at], column + 1, ""
        hard = 0  # what is before it came from an escape, and is no blank at a line's end
        while True:
            if i >= len(line):
                blank = 0
                out = out[:hard] + out[hard:].rstrip(" ")
                self.at += 1
                while self.at < len(self.lines) and not self.lines[self.at].strip():
                    self.at += 1
                    blank += 1
                if self.at == len(self.lines) or self.indent() <= above:
                    self.refuse("the quote never ends", begun, column)
                out += "\n" * blank or " "
                hard, line, i = len(out), self.lines[self.at], self.indent()
            elif line[i] == mark == "'" and line[i + 1:i + 2] == "'":
                out, i = out + "'", i + 2
            elif line[i] == mark:
                return out, i + 1
            elif line[i] == "\\" and mark == '"':
                code = re.match(r"x([0-9a-fA-F]{2})|u([0-9a-fA-F]{4})", line[i + 1:])
                if code:
                    number = int(code[1] or code[2], 16)
                    if 0xD800 <= number < 0xE000:
                        self.refuse("half of a character: write the character itself", column=i)
                    out, i = out + chr(number), i + 1 + code.end()
                elif line[i + 1:i + 2] in ESCAPES and i + 1 < len(line):
                    out, i = out + ESCAPES[line[i + 1]], i + 2
                else:
                    self.refuse(f"{line[i:i + 2]!r} in a quoted text", column=i)
                hard = len(out)
            else:
                out, i = out + line[i], i + 1

    def block(self, column: int, above: int) -> str:
        """A text after `|` or `>`."""
        head = self.lines[self.at][column:]
        found = HEADER.fullmatch(re.sub(r"( +#.*| *)$", "", head))
        if not found:
            self.refuse(f"{head!r} at the head of a text", column=column)
        chomp = found[3] or found[4] or ""
        self.at += 1
        deep = max(above, 0) + int(found[2] or found[5]) if found[2] or found[5] else None
        lines: list[str] = []
        while self.at < len(self.lines):
            line = self.lines[self.at]
            if line.strip():
                if deep is None:
                    deep = self.indent()
                    if deep > above and any(len(x) > deep for x in lines):
                        self.refuse("an empty line above has more blanks than the text")
                if self.indent() < deep or deep <= above:
                    if not (found[2] or found[5] or any(x.strip() for x in lines)):
                        deep = None
                    break
            lines.append(line)
            self.at += 1
        lines = ["" if deep is None else line[deep:] for line in lines]
        # The last line of a file may have no end of its own.
        is_cut = self.at == len(self.lines) and not self.is_ended
        count = len(lines)
        while lines and not lines[-1]:
            lines.pop()
        ends = count - len(lines)
        if found[1] == "|":
            out = "\n".join(lines)
        else:
            out = lines[0] if lines else ""
            blank, last = (0, lines[0]) if lines and lines[0] else (1, None)
            for line in lines[1:]:
                if not line:
                    blank += 1
                    continue
                if last is None:  # nothing but empty lines before it
                    out = "\n" * blank + line
                elif line[0] == " " or last[0] == " ":
                    out += "\n" * (blank + 1) + line
                else:
                    out += ("\n" * blank or " ") + line
                blank, last = 0, line
        if chomp == "+":
            return out + "\n" * max(ends + bool(lines) - is_cut, 0)
        return out + "\n" * (chomp == "" and bool(lines) and not (is_cut and not ends))

    def bracket(self, column: int, depth: int) -> tuple[object, int]:
        """A list or a map in brackets, over as many lines as it takes."""
        if depth > DEEP:
            self.refuse(f"more than {DEEP} levels")
        begun, is_map = self.at, self.lines[self.at][column] == "{"
        end = "}" if is_map else "]"
        named_ones: dict[str, object] = {}
        items: list[object] = []
        i = self.gap(column + 1, begun)
        while self.lines[self.at][i] != end:
            line = self.at
            value, i = self.flow(i, depth)
            i = self.gap(i, begun)
            if is_map:
                if self.lines[self.at][i] != ":" or self.at != line or not isinstance(value, Text):
                    self.refuse("no key with a value, inside '{'", column=i)
                if value in named_ones:
                    self.refuse(f"the key {str(value)!r} is there twice")
                if value == "<<":
                    self.refuse("'<<' where a key is")
                i = self.gap(i + 1, begun)
                if self.lines[self.at][i] in ",}":
                    self.refuse("no key with a value, inside '{'", column=i)
                one, i = self.flow(i, depth)
                i = self.gap(i, begun)
                named_ones[str(value)] = self.said(one)
            else:
                items.append(self.said(value))
            if self.lines[self.at][i] == ",":
                i = self.gap(i + 1, begun)
            elif self.lines[self.at][i] != end:
                self.refuse(f"no ',' and no '{end}'", column=i)
        return named_ones if is_map else items, i + 1

    def said(self, value: object) -> object:
        if isinstance(value, Text):
            return str(value) if value.is_quoted else self.word(str(value))
        return value

    def gap(self, i: int, begun: int) -> int:
        """The next place inside brackets that says something."""
        while True:
            line = self.lines[self.at]
            while line[i:i + 1] == " ":
                i += 1
            if i < len(line) and not (line[i] == "#" and (i == 0 or line[i - 1] == " ")):
                return i
            self.at, i = self.at + 1, 0
            if self.at == len(self.lines):
                self.refuse("the bracket never ends", begun)

    def flow(self, i: int, depth: int) -> tuple[object, int]:
        line = self.lines[self.at]
        if line[i] in "[{":
            return self.bracket(i, depth + 1)
        if line[i] in "\"'":
            text, i = self.quoted(i)
            return Text(text, True), i
        found = re.match(r"(?:(?! #|:(?:[ ,\[\]{}]|$))[^,\[\]{}])+", line[i:])
        if not found or found[0][0] in "&*!|>%@`#" or re.match(r"[?-]( |$)", found[0]):
            self.refuse(f"{line[i]!r} inside brackets", column=i)
        return Text(found[0].rstrip(), False), i + found.end()


class Text(str):
    """A scalar inside brackets, before it is known whether it is a key."""

    is_quoted: bool

    def __new__(cls, text: str, is_quoted: bool) -> "Text":
        self = super().__new__(cls, text)
        self.is_quoted = is_quoted
        return self


# --- what a commit's API is ------------------------------------------------


@dataclass
class Api:
    surface_file: str | None = None
    surface: list[str] = field(default_factory=list)
    commands: dict[str, "Command"] = field(default_factory=dict)
    lists: dict[str, list[str]] = field(default_factory=dict)
    schemas: dict[str, dict[str, dict]] = field(default_factory=dict)
    routes: dict[str, "Facts"] | None = None
    unread: str = ""  # why `routes` is None though the document is there


def load(tree: Tree) -> Api:
    api = Api()
    names = tree.names()
    surfaces = [(tuple(map(int, m.groups())), n) for n in names
                if (m := SURFACE.fullmatch(n))]
    if surfaces:
        api.surface_file = max(surfaces)[1]
        api.surface = entries(tree.read(api.surface_file))
    for name in names:
        if name == "commands.txt":
            api.commands = commands(tree.read(name))
        elif (name.endswith(".txt") and not SURFACE.fullmatch(name)
              and not FROZEN.fullmatch(name)):
            api.lists[name] = entries(tree.read(name))
        elif name.endswith(".schema.json"):
            try:
                doc = json.loads(tree.read(name))
            except json.JSONDecodeError as err:
                raise Failure(f"{tree.api}/{name} at {tree.ref or 'the working tree'}"
                              f": not JSON ({err})") from err
            api.schemas[name] = doc
        elif name == OPENAPI:
            try:
                api.routes = OpenApi(Yaml(tree.read(name)).read(),
                                     [n for n in names if n.endswith(".schema.json")]).routes()
            except Exception as err:  # whatever is wrong with it, it can't be judged
                api.unread = f"{tree.api}/{name} at {tree.ref or 'the working tree'}: {reason(err)}"
    return api


@dataclass
class Command:
    public: bool
    flags: dict[str, bool]  # flag -> public


def commands(text: str) -> dict[str, Command]:
    """`api/commands.txt`: the command words, then its flags and marks.

    A line is `<command> [<subcommand>] [--flag[:building=f] ...]
    [building=f] [internal=--a,--b]`; the words before the first flag or
    mark name the command.
    """
    out: dict[str, Command] = {}
    for line in entries(text):
        words: list[str] = []
        flags: dict[str, bool] = {}
        public, internal = True, set()
        for token in line.split():
            if token.startswith("-"):
                name, _, mark = token.partition(":")
                flags[name] = not mark.startswith("building=")
            elif token.startswith("building="):
                public = False
            elif token.startswith("internal="):
                internal |= {f for f in token[len("internal="):].split(",") if f}
            elif "=" in token or flags:
                raise Failure(f"api/commands.txt: cannot read {token!r} in {line!r}")
            else:
                words.append(token)
        for name in internal:
            flags[name] = False
        out[" ".join(words)] = Command(public, flags)
    return out


LOWER = ("minLength", "minimum", "exclusiveMinimum", "minItems", "minProperties")
UPPER = ("maxLength", "maximum", "exclusiveMaximum", "maxItems", "maxProperties")
SHAPE = ("format", "pattern", "multipleOf", "uniqueItems")  # direction only when added or removed
BOUNDS = SHAPE + LOWER + UPPER


def direction(key: str, old: object, new: object) -> str:
    """"narrowed", "widened" or "" for a change to a bound."""
    if key == "uniqueItems":
        old, new = (old or None), (new or None)  # false is no bound
    if old is None:
        return "narrowed"
    if new is None:
        return "widened"
    numbers = all(isinstance(v, (int, float)) and not isinstance(v, bool) for v in (old, new))
    if key in LOWER and numbers:
        return "narrowed" if new > old else "widened"
    if key in UPPER and numbers:
        return "narrowed" if new < old else "widened"
    return ""


COMPOSITIONS = ("allOf", "anyOf", "oneOf")
NESTED = ("properties", "$defs", "definitions")
SINGLE = {"items": "[]", "additionalProperties": ".*"}


def text_of(value: object) -> str:
    """A value as one text: the keys in order, and 1.0 as the 1 that it is."""
    def level(one: object) -> object:
        if isinstance(one, dict):
            return {key: level(sub) for key, sub in one.items()}
        if isinstance(one, list):
            return [level(sub) for sub in one]
        return int(one) if isinstance(one, float) and one.is_integer() else one
    return json.dumps(level(value), sort_keys=True, ensure_ascii=False)


def same(a: object, b: object) -> bool:
    return text_of(a) == text_of(b)


def differs(key: str, was: dict, now: dict) -> bool:
    return (key in was) != (key in now) or not same(was.get(key), now.get(key))


def aligned(base: object, head: object) -> object:
    """`head` with each composition's branches put in `base`'s order where
    they can be paired, so reordering branches is no change. A head branch
    identical to a base branch takes that branch's index; the branches
    left over fill the indexes left over in their own order, and are
    compared there; extra head branches follow. The walk goes on into
    paired properties, items, `$defs` and branches."""
    if not (isinstance(base, dict) and isinstance(head, dict)):
        return head
    out = dict(head)
    for key in NESTED:
        if isinstance(base.get(key), dict) and isinstance(head.get(key), dict):
            out[key] = {name: aligned(base[key].get(name), sub) for name, sub in head[key].items()}
    for key in SINGLE:
        if isinstance(base.get(key), dict) and isinstance(head.get(key), dict):
            out[key] = aligned(base[key], head[key])
    for key in COMPOSITIONS:
        was, now = base.get(key), head.get(key)
        if isinstance(was, list) and isinstance(now, list):
            out[key] = in_order(was, now, aligned)
    return out


def in_order(was: list, now: list, align: typing.Callable[[object, object], object]) -> list:
    slots: list[object] = [None] * len(was)
    taken, left = set(), []
    texts: dict[str, list[int]] = {}
    for i, branch in reversed(list(enumerate(was))):
        texts.setdefault(text_of(branch), []).append(i)
    for branch in now:
        alike = texts.get(text_of(branch))
        match = alike.pop() if alike else None
        if match is None:
            left.append(branch)
        else:
            taken.add(match)
            slots[match] = branch
    free = [i for i in range(len(was)) if i not in taken]
    for i, branch in zip(free, left):
        slots[i] = align(was[i], branch)
    # a branch with no partner stays a gap (None), so the branches after
    # it keep their indexes and its own paths read as removed
    return slots + left[len(free):]


def bare(schema: object) -> object:
    """A schema as it is written, without what is not compared (TEXTS, `$id`, `x-`)."""
    if not isinstance(schema, dict):
        return schema
    out = rest(schema, "$id")
    for key, value in out.items():
        if isinstance(value, dict) and (key in BY_NAME or key in ("$defs", "definitions")):
            out[key] = {name: bare(sub) for name, sub in value.items()}
        elif key in ONE:
            out[key] = [bare(sub) for sub in value] if isinstance(value, list) else bare(value)
        elif key in MANY and isinstance(value, list):
            out[key] = [bare(sub) for sub in value]
        elif key in ("required", "enum") and isinstance(value, list):  # their order says nothing
            out[key] = sorted(value, key=text_of)
    return out


def flatten(doc: object, path: str = "", required: bool = False,
            out: dict[str, dict] | None = None, via: tuple[str, str] | None = None) -> dict[str, dict]:
    """Each property of a JSON Schema by its path: `a.b`, `a[]` for items,
    `a.*` for the values of a map.

    The root is `.`. Each branch of a composition has a path of its own,
    `oneOf[1].source`, so a change in one branch is never hidden by
    another; `$defs` entries are walked as `$defs.<name>`. A `$ref` is
    kept as written, not followed, so a change in the referenced file
    shows there. Before the walk, branches are paired (aligned()), so a
    reorder is no change. What the walk doesn't follow or judge stands
    whole under `words`. `via` is the keyword and the place that hold it.
    """
    out = {} if out is None else out
    if doc is None:  # a gap that aligned() left
        return out
    here = out.setdefault(path or ".", {})
    here["via"], here["words"] = via, {}
    if not isinstance(doc, dict):
        if doc is not True:  # true is the empty schema
            here["words"]["schema"] = doc
        doc = {}
    if path:
        here["required"] = here.get("required", False) or required
    for key in ("type", "const", "$ref") + BOUNDS:
        if key in doc:
            here[key] = doc[key]
    if "enum" in doc and isinstance(doc["enum"], list):
        here["enum"] = sorted(map(text_of, doc["enum"]))
    walked = {**dict.fromkeys((*NESTED, *SINGLE), dict), "enum": list, "required": list,
              **dict.fromkeys(COMPOSITIONS, list), **dict.fromkeys(("type", "const", "$ref", *BOUNDS), object)}
    here["words"].update((key, value) for key, value in typing.cast(dict, bare(doc)).items()
                         if not isinstance(value, walked.get(key, ())))
    needed = set(doc.get("required", []) if isinstance(doc.get("required"), list)
                 else [])
    props = doc.get("properties")
    if not isinstance(props, dict):
        props = {}
    if (loose := sorted(needed - props.keys())):
        here["words"]["required"] = loose
    at = path or "."
    for name, sub in props.items():
        below = json.dumps(name) if name in NESTED else named(name)  # beside the keyword of that name
        flatten(sub, f"{path}.{below}" if path else below, name in needed, out, ("properties", at))
    for key, form in SINGLE.items():
        if isinstance(doc.get(key), dict):
            flatten(doc[key], path + form if path else form.removeprefix("."), False, out, (key, at))
    for key in ("allOf", "anyOf", "oneOf"):
        for i, sub in enumerate(doc.get(key, []) if isinstance(doc.get(key), list) else []):
            flatten(sub, f"{path}.{key}[{i}]" if path else f"{key}[{i}]", False, out, (key, at))
    for key in NESTED[1:]:
        for name, sub in doc[key].items() if isinstance(doc.get(key), dict) else ():
            flatten(sub, f"{path}.{key}.{named(name)}" if path else f"{key}.{named(name)}", False, out, (key, at))
    return out


# --- the delta -------------------------------------------------------------


@dataclass
class Change:
    where: str      # "surface", "commands", "events.txt", "x.schema.json"
    what: str       # "added", "removed", "changed"
    name: str
    detail: str = ""
    marked: str = ""  # why C3/C4 forbids it for this release, or empty
    breaks: str = ""  # why callers can't take it, though it is added
    part: str = ""  # of a route: what changed, without where
    like: object = None  # of a route: what else makes two changes the same one

    def as_dict(self) -> dict:
        return {k: v for k, v in self.__dict__.items() if v and k not in ("breaks", "part", "like")}


def diff(base: Api, head: Api) -> list[Change]:
    out: list[Change] = []
    out += diff_names("surface", base.surface, head.surface)
    out += diff_commands(base.commands, head.commands)
    for name in sorted(base.lists.keys() | head.lists.keys()):
        if name not in head.lists:
            out.append(Change(name, "removed", name, "the list"))
        elif name not in base.lists:
            out.append(Change(name, "added", name, "the list"))
        out += diff_names(name, base.lists.get(name, []), head.lists.get(name, []))
    for name in sorted(base.schemas.keys() | head.schemas.keys()):
        if name not in head.schemas:
            out.append(Change(name, "removed", name, "the schema"))
        elif name not in base.schemas:
            out.append(Change(name, "added", name, "the schema"))
        else:
            was, now = base.schemas[name], head.schemas[name]
            out += diff_schema(name, flatten(was), flatten(aligned(was, now)))
    if base.unread:  # said by note_of()
        if head.routes is None:
            out.append(Change(OPENAPI, "removed", OPENAPI, "the document"))
    elif (base.routes is None) != (head.routes is None):
        out.append(Change(OPENAPI, "added" if base.routes is None else "removed", OPENAPI, "the document"))
    elif base.routes is not None and head.routes is not None:
        out += diff_routes(OPENAPI, base.routes, head.routes)
    return out


def diff_commands(base: dict[str, Command], head: dict[str, Command]
                  ) -> list[Change]:
    out: list[Change] = []
    for name in sorted(base.keys() | head.keys()):
        was, now = base.get(name), head.get(name)
        was_public = bool(was and was.public)
        now_public = bool(now and now.public)
        if was_public and not now_public:
            out.append(Change("commands", "removed", name,
                              "now building" if now else ""))
            continue
        if now_public and not was_public:
            assert now is not None
            flags = sorted(f for f, public in now.flags.items() if public)
            detail = ("was building; " if was else "") + " ".join(flags)
            out.append(Change("commands", "added", name, detail.strip("; ")))
            continue
        if not (was_public and now_public):
            continue
        assert was is not None and now is not None
        old = {f for f, public in was.flags.items() if public}
        new = {f for f, public in now.flags.items() if public}
        for flag in sorted(new - old):
            out.append(Change("commands", "added", f"{name} {flag}",
                              "flag, was building or internal" if flag in was.flags
                              else "flag"))
        for flag in sorted(old - new):
            out.append(Change("commands", "removed", f"{name} {flag}",
                              "flag, now building or internal" if flag in now.flags
                              else "flag"))
    return out


def diff_names(where: str, base: list[str], head: list[str]) -> list[Change]:
    was, now = set(base), set(head)
    return ([Change(where, "added", n) for n in head if n not in was]
            + [Change(where, "removed", n) for n in base if n not in now])


def diff_schema(where: str, base: dict[str, dict], head: dict[str, dict]
                ) -> list[Change]:
    out: list[Change] = []
    for path in sorted(base.keys() | head.keys()):
        if path not in head:
            out.append(Change(where, "removed", path))
            continue
        if path not in base:
            link, above = head[path]["via"] or ("", "")
            is_one_more = link in ("anyOf", "oneOf") and any(one["via"] == (link, above) for one in base.values())
            breaks = "" if above not in base or link in NESTED or is_one_more else NOT_JUDGED
            told = (describe(head[path]), breaks)
            out.append(Change(where, "added", path, "; ".join(x for x in told if x), breaks=breaks))
            continue
        was, now = base[path], head[path]
        for key in ("type", "const", "$ref"):
            if differs(key, was, now):
                out.append(Change(where, "changed", path,
                                  f"{key}: {show(was.get(key))} -> {show(now.get(key))}"))
        for key in BOUNDS:
            if differs(key, was, now):
                way = direction(key, was.get(key), now.get(key))
                if way or key != "uniqueItems":
                    out.append(Change(where, "changed", path,
                                      f"{key}: {show(was.get(key))} -> {show(now.get(key))}"
                                      + (f", {way}" if way else "")))
        old, new = set(was.get("enum", [])), set(now.get("enum", []))
        if "enum" not in was and "enum" in now:
            out.append(Change(where, "changed", path,
                              f"enum: none -> {', '.join(sorted(new))}, narrowed"))
        elif "enum" in was and "enum" not in now:
            out.append(Change(where, "changed", path,
                              f"enum: {', '.join(sorted(old))} -> none, widened"))
        elif "enum" in was:
            for value in sorted(new - old):
                out.append(Change(where, "added", path, f"enum value {value}"))
            for value in sorted(old - new):
                out.append(Change(where, "removed", path, f"enum value {value}"))
        if was.get("required", False) != now.get("required", False):
            out.append(Change(where, "changed", path,
                              "now required" if now.get("required") else "now optional"))
        words, others = was["words"], now["words"]
        for key in sorted(words.keys() | others.keys()):
            if differs(key, words, others):
                shown = parted(*(text_of(one[key]) if key in one else "none" for one in (words, others)))
                out.append(Change(where, "changed", path, f"{key}: {shown[0]} -> {shown[1]}"))
    return out


def parted(was: str, now: str) -> list[str]:
    """Two texts as they are shown: a long one only from shortly before the place where they part."""
    begin = max(0, len(os.path.commonprefix([was, now])) - 40)
    return [text if len(text) <= 120 else "…" * (begin > 0) + text[begin:begin + 120] + "…" * (len(text) > begin + 120)
            for text in (was, now)]


def describe(prop: dict) -> str:
    bits = []
    if "type" in prop:
        bits.append(f"type {show(prop['type'])}")
    if prop.get("required"):
        bits.append("required")
    return ", ".join(bits)


def show(value: object) -> str:
    return "none" if value is None else json.dumps(value)


# --- what an OpenAPI document says --------------------------------------------

METHODS = ("get", "put", "post", "delete", "options", "head", "patch", "trace", "query")
# What says nothing to a caller's program. With the names in OpenApi.operation()
# and what begins with `x-` it is all that is not compared; whatever else the
# script does not know is held against each other and told.
TEXTS = ("title", "summary", "description", "example", "examples", "externalDocs", "$comment",
         "deprecated", "operationId", "tags")
# The keywords of a schema that hold schemas: by name, one, or a list of them.
BY_NAME = {"properties": ".{}", "patternProperties": ".{{{}}}", "dependentSchemas": ".if {}", "mapping": ".when {}"}
ONE = {"items": "[]", "additionalProperties": ".*", "unevaluatedItems": "[*]", "unevaluatedProperties": ".**",
       **{key: f"({key})" for key in ("not", "if", "then", "else", "contains", "propertyNames", "contentSchema")}}
MANY = (*COMPOSITIONS, "prefixItems", "beside")
MOST_REFS = 50
# What, said of an answer beside its shape, only promises more.
PROMISES = {"type", "enum", "const", "required", *BOUNDS}


@dataclass
class Part:
    """A part of a route: what is said of it, and the shape of its value."""
    said: dict
    schema: dict | None = None


@dataclass
class Node:
    """A place in a shape: what is said there, and how it hangs on its parent."""
    said: dict
    parent: str | None
    via: str
    is_needed: bool


Facts = dict[str, Part]


def mapping(part: object, what: str) -> dict:
    if part is None:
        return {}
    if not isinstance(part, dict):
        raise Failure(f"{what} is no map")
    return part


def listed(part: object, what: str) -> list:
    if part is None:
        return []
    if not isinstance(part, list):
        raise Failure(f"{what} is no list")
    return part


def named(name: str) -> str:
    """A name as a part of a path: in quotes when it holds more than letters
    and the like, so that no two places read alike."""
    return name if re.fullmatch(r"[\w$@/-]+", name) else json.dumps(name, ensure_ascii=False)


def rest(part: dict, *known: str) -> dict:
    """What a map says beside the keys that are known and the texts."""
    return {key: value for key, value in part.items()
            if key not in known and key not in TEXTS and not key.startswith("x-")}


class OpenApi:
    def __init__(self, doc: object, files: typing.Iterable[str] = ()):
        self.doc = mapping(doc, "the document")
        self.files = set(files)  # beside it, each compared by itself
        self.parts = 0
        self.heirs: dict[str, list[str]] | None = None  # who refers to a shape as its own
        # Where these stand, `additionalProperties: true` says something.
        self.is_counted = '"unevaluated' in json.dumps(doc)

    def routes(self) -> dict[str, Facts]:
        """Each public operation, `GET /a/{b}`, with its parts by name: "" for
        itself, then `query limit`, `body application/json`, `200`,
        `200 header retry-after`."""
        out: dict[str, Facts] = {}
        mapping(self.doc.get("components"), "`components`")
        for path, item in mapping(self.doc.get("paths"), "`paths`").items():
            if path.startswith("x-"):
                continue
            item = self.whole(item, path, is_item=True)
            for method in METHODS:
                if method not in item:
                    continue
                name = f"{method.upper()} {path}"
                deed = mapping(item[method], name)
                # One that is being built is not public yet (C6).
                if not deed.get("x-building", item.get("x-building")):
                    out[name] = self.operation(name, item, deed)
        return out

    def whole(self, part: object, what: str, seen: tuple[str, ...] = (), is_item: bool = False) -> dict:
        """`part`, or what its `$ref` into the document points to."""
        part = mapping(part, what)
        if "$ref" not in part:
            return part
        ref = part["$ref"]
        if not isinstance(ref, str) or not ref.startswith("#"):
            raise Failure(f"{what}: a $ref to a file is read in a schema alone")
        if ref in seen:
            raise Failure(f"{ref} points to itself")
        beside = {key: value for key, value in part.items() if key != "$ref"}
        if rest(beside) and not is_item:
            raise Failure(f"{what}: {', '.join(rest(beside))} beside a $ref")
        return {**self.whole(self.target(ref), what, (*seen, ref), is_item), **beside}

    def target(self, ref: str) -> object:
        at: object = self.doc
        if ref != "#" and not ref.startswith("#/"):
            raise Failure(f"{ref}: a $ref is read as a path from the document's root")
        for name in urllib.parse.unquote(ref).split("/")[1:]:
            name = name.replace("~1", "/").replace("~0", "~")
            if isinstance(at, dict) and name in at:
                at = at[name]
            elif isinstance(at, list) and re.fullmatch(r"0|[1-9][0-9]{0,5}", name) and int(name) < len(at):
                at = at[int(name)]
            else:
                raise Failure(f"{ref} points to nothing")
        return at

    def operation(self, name: str, item: dict, deed: dict) -> Facts:
        out: Facts = {"": Part({
            "security": self.secured(deed["security"] if "security" in deed else self.doc.get("security")),
            **rest(item, "parameters", "servers", *METHODS),
            **rest(deed, "parameters", "requestBody", "responses", "security", "callbacks", "servers")})}

        def shape(part: dict) -> dict | None:
            return self.plain(part["schema"]) if "schema" in part else None

        def media(above: str, part: dict) -> None:
            for kind, one in mapping(part.get("content"), f"{name} {above}: `content`").items():
                one = self.whole(one, f"{name} {above} {kind}")
                out[f"{above} {kind.lower().replace(' ', '')}"] = Part(rest(one, "schema"), shape(one))

        def told(part: str, one: dict, style: str) -> None:
            style = one.get("style", style)
            out[part] = Part({"required": one.get("required") is True, "style": style,
                              "explode": one.get("explode", style == "form"),
                              "allowReserved": one.get("allowReserved", False),
                              **rest(one, "name", "in", "required", "schema", "content", "style", "explode",
                                     "allowReserved")}, shape(one))
            media(part, one)

        # An operation's own parameter stands for the path's of the same name.
        for owner in (item, deed):
            for one in listed(owner.get("parameters"), f"{name}: `parameters`"):
                one = self.whole(one, f"{name}: a parameter")
                where, called = str(one.get("in")), str(one.get("name"))
                part = f"{where} {named(called.lower() if where == 'header' else called)}"
                for old in [old for old in out if old == part or old.startswith(part + " ")]:
                    del out[old]
                told(part, one, "form" if where in ("query", "cookie") else "simple")
        if "requestBody" in deed:
            body = self.whole(deed["requestBody"], f"{name}: the body")
            out["body"] = Part({"required": body.get("required") is True, **rest(body, "required", "content")})
            media("body", body)
        for status, answer in mapping(deed.get("responses"), f"{name}: `responses`").items():
            if status.startswith("x-"):
                continue
            answer = self.whole(answer, f"{name} {status}")
            out[status] = Part(rest(answer, "headers", "content", "links"))
            media(status, answer)
            for header, one in mapping(answer.get("headers"), f"{name} {status}: `headers`").items():
                told(f"{status} header {header.lower()}", self.whole(one, f"{name} {status} {header}"), "simple")
        return out

    def secured(self, security: object) -> list[str]:
        """Each way in, by what a caller has to bring: neither the order nor
        the names of the schemes say anything."""
        schemes = mapping(mapping(self.doc.get("components"), "`components`").get("securitySchemes"),
                          "`securitySchemes`")

        def scheme(name: str) -> object:
            if name not in schemes:
                raise Failure(f"the security scheme {name!r} is not in the document")
            one = rest(self.whole(schemes[name], f"the security scheme {name!r}"))
            if "flows" in one:
                flows = mapping(one["flows"], "`flows`")
                one["flows"] = {kind: {**mapping(flow, kind), "scopes": sorted(mapping(flow, kind).get("scopes") or [])}
                                for kind, flow in flows.items()}
            return one

        ways = [sorted(json.dumps([scheme(name), sorted(map(str, listed(scopes, "`security`")))], sort_keys=True)
                       for name, scopes in mapping(way, "a way of `security`").items())
                for way in listed(security, "`security`") or [{}]]
        return sorted(" and ".join(way) for way in ways)

    def plain(self, schema: object, seen: tuple[str, ...] = ()) -> dict:
        """The schema with what each `$ref` into the document points to in its
        place, without texts, and with one form for what may be said in two."""
        self.parts += 1
        if self.parts > MOST_PARTS:
            raise Failure(f"with its references followed the document has more than {MOST_PARTS} parts")
        if isinstance(schema, bool):
            return {} if schema else {"nothing": True}
        out = rest(mapping(schema, "a schema"), "$defs", "definitions")
        for key in ("$id", "$dynamicRef", "$recursiveRef"):
            if key in out:
                raise Failure(f"`{key}` is not read")
        if "discriminator" in out:
            self.told_apart(out, seen[-1] if seen else "")
        ref = out.get("$ref")
        if "$ref" in out and not (isinstance(ref, str) and ref.startswith("#")):
            file = str(ref).split("#")[0].removeprefix("./")
            if file not in self.files:
                raise Failure(f"{ref}: a $ref to a file is read only to a *.schema.json that stands beside the document")
            out["$ref"] = str(ref).removeprefix("./")
        elif "$ref" in out:
            del out["$ref"]
            if len(seen) > MOST_REFS:
                raise Failure(f"{ref}: more than {MOST_REFS} references, each in the one before")
            there = ({"$ref": f"itself, {len(seen) - seen.index(ref)} references up"} if ref in seen
                     else self.plain(self.target(ref), (*seen, ref)))
            return {**there, "beside": [*there.get("beside", []), self.plain(out, seen)]} if out else there
        for key in BY_NAME:
            if key in out:
                out[key] = {name: self.plain(sub, seen) for name, sub in mapping(out[key], f"`{key}`").items()}
        for key in ONE:
            if out.get(key) is True and not self.is_counted and key.endswith(("tems", "Properties")):
                del out[key]
            elif key in out:
                out[key] = self.plain(out[key], seen)
        for key in MANY:
            if key in out:
                out[key] = [self.plain(sub, seen) for sub in listed(out[key], f"`{key}`")]
        if list(out) == ["allOf"] and len(out["allOf"]) == 1:
            return out["allOf"][0]
        for key in ("nullable", "uniqueItems", "readOnly", "writeOnly"):
            if out.get(key) is False:
                del out[key]
        if isinstance(out.get("type"), list):
            types = sorted(map(str, out["type"]))
            out["type"] = types[0] if len(types) == 1 else types
        if "required" in out:
            out["required"] = sorted(set(map(str, listed(out["required"], "`required`"))))
        if "enum" in out:
            out["enum"] = sorted({json.dumps(value, sort_keys=True) for value in listed(out["enum"], "`enum`")})
        return out


    def told_apart(self, out: dict, own: str) -> None:
        """Puts the shape for each value of a discriminator under `mapping`:
        those it lists, and by the name of its component, as that is the value
        which is sent for it, each branch and whatever inherits by `allOf` from
        the shape itself, which `own` refers to."""
        one = mapping(out["discriminator"], "`discriminator`")
        shapes = mapping(mapping(self.doc.get("components"), "`components`").get("schemas"), "`schemas`")
        head = "#/components/schemas/"
        listed_ = {value: head + to if to in shapes else to
                   for value, to in mapping(one.get("mapping"), "`mapping`").items()}
        for key in ("oneOf", "anyOf"):
            for branch in listed(out.get(key), f"`{key}`"):
                ref = branch.get("$ref") if isinstance(branch, dict) else None
                if isinstance(ref, str) and ref.startswith(head) and ref not in listed_.values():
                    listed_.setdefault(ref.removeprefix(head), ref)
        if self.heirs is None:
            self.heirs = {}
            for name, shape in shapes.items():
                if isinstance(shape, dict):
                    # One that is a $ref and no more is another name of it.
                    for part in (shape, *listed(shape.get("allOf"), "`allOf`")):
                        if isinstance(part, dict) and "$ref" in part:
                            self.heirs.setdefault(str(part["$ref"]), []).append(head + name)
        family = {own: None}  # in order, each once
        waiting = [own]
        while waiting:
            for heir in self.heirs.get(waiting.pop(), []):
                if heir not in family:
                    family[heir] = None
                    waiting.append(heir)
        values = set(listed_.values())
        for ref in family:
            if ref != own and ref not in values:
                listed_.setdefault(ref.removeprefix(head), ref)
        out["discriminator"] = rest(one, "mapping")
        if listed_:
            out["mapping"] = {value: {"$ref": to} for value, to in listed_.items()}


def paired(base: object, head: object) -> object:
    """aligned(), for schemas out of OpenApi.plain()."""
    if not (isinstance(base, dict) and isinstance(head, dict)):
        return head
    out = dict(head)
    for key in base.keys() & head.keys():
        if key in BY_NAME:
            out[key] = {name: paired(base[key].get(name), sub) for name, sub in head[key].items()}
        elif key in ONE:
            out[key] = paired(base[key], head[key])
        elif key in COMPOSITIONS:
            out[key] = in_order(base[key], head[key], paired)
        elif key in MANY:
            out[key] = [paired(was, sub) for was, sub in zip(base[key], head[key])] + head[key][len(base[key]):]
    return out


def places(schema: dict | None, path: str = "", parent: str | None = None, via: str = "",
           is_needed: bool = False, out: dict[str, Node] | None = None) -> dict[str, Node]:
    """Each place of a shape by its path, as flatten() names it."""
    out = {} if out is None else out
    if schema is None:
        return out
    here = path or "."
    props = schema.get("properties", {})
    said = {key: value for key, value in schema.items()
            if key not in BY_NAME and key not in ONE and key not in MANY and key != "required"}
    needed = schema.get("required", [])
    if (loose := [name for name in needed if name not in props]):
        said["required"] = loose
    out[here] = Node(said, parent, via, is_needed)
    for key, form in BY_NAME.items():
        for name, sub in schema.get(key, {}).items():
            below = f"{path}{form.format(named(name))}"
            places(sub, below if path else below.removeprefix("."), here, key, key == "properties" and name in needed, out)
    for key, form in ONE.items():
        if key in schema:
            places(schema[key], (path + form) if path else form.removeprefix("."), here, key, False, out)
    for key in MANY:
        for i, sub in enumerate(schema.get(key, [])):
            places(sub, f"{path}.{key}[{i}]" if path else f"{key}[{i}]", here, key, False, out)
    return out


REFUSED = "an asker without it is refused"
NOT_JUDGED = "what it does is not judged"


def way_up(path: str, shape: dict[str, Node]) -> list[Node]:
    out = [shape[path]]
    while (above := out[-1].parent) is not None:
        out.append(shape[above])
    return out


def is_turned(path: str, shape: dict[str, Node], was: dict[str, Node]) -> bool:
    """Whether a place is in what must not be, only asks or is counted, and
    that of something that was there: more may be less in it."""
    return any(node.via in ("not", "if", "contains") and node.parent in was for node in way_up(path, shape))


def only_promises(path: str, shape: dict[str, Node]) -> bool:
    """Whether all that is said at a place and below it is of PROMISES."""
    return all(node.said.keys() <= PROMISES and (node is shape[path] or node.via in (
                   "properties", "items", "additionalProperties", *MANY))
               for at, node in shape.items() if shape[path] in way_up(at, shape))


def why_it_breaks(path: str, was: dict[str, Node], now: dict[str, Node], is_asked: bool) -> str:
    """Why callers may not take a place that is new in a shape, or ""."""
    node = now[path]
    if is_turned(path, now, was):
        return NOT_JUDGED
    if node.via != "properties":
        if node.parent not in was:  # told with the place that it is in
            return ""
        beside = [one.via for one in was.values() if one.parent == node.parent]
        if node.via in ("anyOf", "oneOf", "mapping") and node.via in beside:  # as a value of an enum
            return ""
        is_more = node.via in ("allOf", "beside") and not is_asked and only_promises(path, now)
        return "" if is_more else NOT_JUDGED
    while is_asked and node.via in ("allOf", "beside") or node.via == "properties" and node.is_needed:
        if node.parent in was or node.parent is None:
            return REFUSED if is_asked else ""
        node = now[node.parent]
    return ""


def diff_routes(where: str, base: dict[str, Facts], head: dict[str, Facts]) -> list[Change]:
    out: list[Change] = []
    for name in sorted(base.keys() | head.keys()):
        if name not in head or name not in base:
            out.append(Change(where, "removed" if name in base else "added", name))
            continue
        was, now = base[name], head[name]
        for part in sorted(was.keys() | now.keys()):
            full = f"{name} {part}".rstrip()
            if part not in now:
                if not is_under(part, was, now):
                    out.append(Change(where, "removed", full, part=part))
            elif part not in was:
                is_needed = now[part].said.get("required") is True and " header " not in part
                if not is_under(part, now, was):
                    out.append(Change(where, "added", full, "required" if is_needed else "",
                                      breaks=REFUSED if is_needed else "", part=part))
            else:
                out += diff_part(where, full, was[part], now[part], not re.match(r"[0-9]|default", part))
    return gathered(out)


def gathered(changes: list[Change]) -> list[Change]:
    """The same change in more than three places, as of a shape that many
    answers share, is told once, with their number and the first of them."""
    alike: dict[tuple, list[Change]] = {}
    for i, c in enumerate(changes):
        alike.setdefault((c.what, c.part or i, c.detail, c.breaks, c.like), []).append(c)
    out = []
    for same_ones in alike.values():
        first, many = same_ones[0], len(same_ones)
        if many > 3:
            places_ = f"in {many} places, the first {first.name.removesuffix(first.part).rstrip()}"
            first.name, first.detail = first.part, "; ".join(x for x in (first.detail, places_) if x)
            same_ones = [first]
        out += same_ones
    return out


def is_under(part: str, one: Facts, other: Facts) -> bool:
    """Whether what `part` belongs to, as an answer's header does to the
    answer, is not in `other` either: then that alone is told."""
    return any(part.startswith(above + " ") and above not in other for above in one if above and above != part)


def diff_part(where: str, name: str, was: Part, now: Part, is_asked: bool) -> list[Change]:
    out = [Change(where, what, name, detail) for what, detail in diff_said(was.said, now.said)]
    if (was.schema is None) != (now.schema is None):
        out.append(Change(where, "changed", name, "no schema now" if now.schema is None else "a schema now"))
        return out
    old = places(was.schema)
    new = places(typing.cast(dict, paired(was.schema, now.schema)))

    def tell(what: str, path: str, detail: str, breaks: str = "") -> None:
        part = "" if path == "." else path
        out.append(Change(where, what, f"{name} {part}".rstrip(), detail, breaks=breaks, part=part, like=is_asked))

    for path in sorted(old.keys() | new.keys()):
        if path not in new:
            tell("removed", path, describe({**old[path].said, "required": old[path].is_needed}))
        elif path not in old:
            node, why = new[path], why_it_breaks(path, old, new, is_asked)
            told = describe({**node.said, "required": node.is_needed})
            tell("added", path, "; ".join(x for x in (told, why if why == NOT_JUDGED else "") if x), why)
        else:
            for what, detail in diff_said(old[path].said, new[path].said, is_turned(path, new, old)):
                tell(what, path, detail)
            if old[path].is_needed != new[path].is_needed:
                tell("changed", path, "now required" if new[path].is_needed else "now optional")
    return out


def diff_said(was: dict, now: dict, is_turned: bool = False) -> typing.Iterator[tuple[str, str]]:
    """What is said of a part or a place, word by word."""
    for key in sorted(was.keys() | now.keys()):
        old, new = was.get(key), now.get(key)
        if key in was and key in now and same(old, new):
            continue
        if key == "security":
            is_more = isinstance(old, list) and isinstance(new, list) and set(old) < set(new)
            yield ("added", "one more way in") if is_more else ("changed", key)
        elif key == "required" and isinstance(new, bool):
            yield "changed", "now required" if new else "now optional"
        elif key == "enum" and key in was and key in now and not is_turned:
            for value in new:
                if value not in old:
                    yield "added", f"enum value {value}"
            for value in old:
                if value not in new:
                    yield "removed", f"enum value {value}"
        else:
            way = direction(key, old, new) if key in BOUNDS else ""
            shown = [show(one[key]) if key in one else "none" for one in (was, now)]
            yield "changed", f"{key}: {shown[0]} -> {shown[1]}" + (f", {way}" if way else "")


# --- what the release may change -------------------------------------------


def kind_of(base: str | None, head: str) -> str:
    """The release kind of `head` against the version `base`."""
    to = SEMVER.fullmatch(head)
    if not to:
        raise Failure(f"--to {head!r} is not a SemVer version")
    major, minor, patch = (int(x) for x in to.groups()[:3])
    if base is not None:
        frm = SEMVER.fullmatch(base)
        if not frm:
            raise Failure(f"--from {base!r} is not a SemVer version")
        was = tuple(int(x) for x in frm.groups()[:3])
        if (major, minor, patch) < was:
            raise Failure(f"--to {head} is lower than --from {base}")
        if major != was[0]:
            return "major"
        if minor != was[1]:
            return "minor"
        if patch != was[2]:
            return "patch"
    # Same core (a pre-release step) or no base: the release it leads to.
    if minor == 0 and patch == 0:
        return "major"
    return "minor" if patch == 0 else "patch"


def mark(changes: list[Change], kind: str | None) -> None:
    for change in changes:
        if kind == "patch":
            change.marked = "a patch changes no surface (C3)"
        elif kind == "minor" and change.what != "added":
            change.marked = f"{change.what} in a minor; only additions (C4)"
        elif kind == "minor" and change.breaks:
            change.marked = f"added in a minor, and {change.breaks} (C4)"


# --- writing ---------------------------------------------------------------


def note_of(base: Api) -> str:
    """What was released can't be mended, so a document of the base that
    can't be read stops nothing. It is said, and never passes for no change."""
    return f"The routes are not compared: {base.unread}." if base.unread else ""


def markdown(changes: list[Change], title: str, kind: str | None,
             base: Api, head: Api) -> str:
    lines = [f"## {title}", ""]
    if kind:
        lines += [f"Judged as a {kind} release.", ""]
    if base.surface_file != head.surface_file:
        lines += [f"Surface list: `{base.surface_file or 'none'}` -> "
                  f"`{head.surface_file or 'none'}`.", ""]
    if (note := note_of(base)):
        lines += [f"**{note}**", ""]
    if not changes:
        lines += ["No other API changes." if note else "No API changes.", ""]
        return "\n".join(lines)
    marked = [c for c in changes if c.marked]
    if marked:
        lines += [f"**{len(marked)} not allowed in this release.**", ""]
    order = {"surface": 0, "commands": 1}
    groups: dict[str, list[Change]] = {}
    for change in changes:
        groups.setdefault(change.where, []).append(change)
    for where in sorted(groups, key=lambda w: (order.get(w, 2 if w.endswith(".txt") else 3), w)):
        label = {"surface": "Surface", "commands": "Commands and flags"}.get(
            where, f"`{where}`")
        lines += [f"### {label}", ""]
        for what in ("added", "removed", "changed"):
            for c in (c for c in groups[where] if c.what == what):
                text = f"- {what}: `{c.name}`"
                if c.detail:
                    text += f" ({c.detail})"
                if c.marked:
                    text += f" **not allowed: {c.marked}**"
                lines.append(text)
        lines.append("")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="List the API changes between two commits from api/.")
    parser.add_argument("--repo", default=".", help="the repository (default .)")
    parser.add_argument("--base", required=True, help="the earlier commit or tag")
    parser.add_argument("--head", help="the later commit (default: the working tree)")
    parser.add_argument("--api", default="api", help="the API folder (default api)")
    parser.add_argument("--kind", choices=KINDS, help="the head's release kind")
    parser.add_argument("--from", dest="frm", metavar="VERSION",
                        help="the base's version, with --to")
    parser.add_argument("--to", metavar="VERSION", help="the head's version")
    parser.add_argument("--title", help="the heading (default from the versions)")
    parser.add_argument("--format", choices=("md", "json"), default="md")
    parser.add_argument("--strict", action="store_true",
                        help="exit 1 when something is not allowed")
    args = parser.parse_args(argv)
    try:
        return judged(args)
    except Exception as err:  # never 1, which is a judgement
        # On standard output too: there it lands in the notes of a caller
        # that lost the status in a pipe.
        text = f"The API changes could not be judged: {reason(err)}"
        print(json.dumps({"error": text}) if args.format == "json" else f"**{text}**", flush=True)
        print(f"api_changes: {reason(err)}", file=sys.stderr)
        return 2


def judged(args: argparse.Namespace) -> int:
    if args.kind and args.to:
        raise Failure("give --kind or --to, not both")
    if args.frm and not args.to:
        raise Failure("--from needs --to")
    repo = pathlib.Path(args.repo)
    kind = args.kind or (kind_of(args.frm, args.to) if args.to else None)
    base = load(Tree(repo, args.base, args.api))
    head = load(Tree(repo, args.head, args.api))
    if head.unread:
        raise Failure(head.unread)
    changes = diff(base, head)
    mark(changes, kind)
    title = args.title or (f"API changes in {'v' + args.to.lstrip('v')}" if args.to
                           else f"API changes against {args.base}")
    if args.format == "json":
        print(json.dumps({"title": title, "kind": kind,
                          "surface": [base.surface_file, head.surface_file],
                          **({"note": note} if (note := note_of(base)) else {}),
                          "changes": [c.as_dict() for c in changes]}, indent=2))
    else:
        print(markdown(changes, title, kind, base, head))
        if (note := note_of(base)):  # last too, where the end of a run is read
            print(f"**{note}**")
    return 1 if args.strict and any(c.marked for c in changes) else 0


if __name__ == "__main__":
    sys.exit(main())
