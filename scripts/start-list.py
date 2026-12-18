#!/usr/bin/env python3
"""The start list: every place of the shipped programs that can start a process.

    scripts/start-list.py [--root DIR] [--list]

The constructions that can start a process are few by name, and a new one
is a decision, not a detail: `Command::new` (the core's own road, and the
kill of a bounded call), `Child::start` (the adapter's child host), the
run roads `call::run...` and the bounded runner `Bounded` (every gh of
today rides one of these). The check reads the Rust files of the shipped
programs, finds every file holding such a construction outside its tests,
and names the files against the pinned table `.tehas/start-list.toml`,
which holds one line of why for each:

- a file that starts a process and is not in the table fails the check:
  the place is new, and it stands reviewed with the reviewer before it
  lands, with its why;
- a table line whose file holds no such construction any more fails too,
  and says so: the list is today's, and a pull that takes a start away
  takes its line in the same pull.

Tests, the xtask and the scripts outside the release stay out of the list:
a file stays out when its name carries `tests` as a path part or ends
`tests.rs`, `test.rs`, `testing.rs` (the core's own helper of test
executables) or `_tests.rs`, or it stands under `xtask/`; when its module
declaration in another file carries the `#[cfg(test)]` gate, it is a test
whole; and within a read file, its `#[cfg(test)]` regions are skipped
whole. A `Body::Bounded` of the http
wire is a size and not core's bounded runner, and a `Bounded(` of an
enum is a variant. The shell of the release is not a Rust road; its gh
words stay under the ratchet rows of the architecture test.

Exit: 0 when the list and the table name the same files, 1 otherwise.
With --list the found files print, one per line, without the comparison.
"""

import re
import sys
from pathlib import Path

# The constructions, each with the name the check says for it. A line
# comment is stripped before the match, so a doc naming Bounded does not
# pin a file; a trailing comment can, and its file answers with its why.
CONSTRUCTIONS = [
    (re.compile(r"\bCommand::new\b"), "Command::new"),
    (re.compile(r"\bChild::start\b"), "Child::start"),
    (re.compile(r"\bcall::run\b|\bcall::run_"), "call::run"),
    # Core's bounded runner only: a `Body::Bounded` of the http wire is
    # a size, and a `Bounded(` of an enum is a variant, not the runner.
    (re.compile(r"(?<!Body::)\bBounded\b(?!\s*\()"), "Bounded"),
]

TABLE = ".tehas/start-list.toml"


def read_table(root: Path) -> tuple[list[str] | None, list[str]]:
    """The pinned files of the table, and its problems, as two lists."""
    path = root / TABLE
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as gone:
        return None, [f"{TABLE}: {gone}"]
    files, problems = [], []
    for no, line in enumerate(text.splitlines(), 1):
        stripped = line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if "=" not in stripped:
            problems.append(f"{TABLE}:{no}: not a line of the table: {stripped}")
            continue
        name = stripped.split("=", 1)[0].strip().strip('"')
        if not name.endswith(".rs"):
            problems.append(f"{TABLE}:{no}: a table line names no Rust file: {name}")
            continue
        if name in files:
            problems.append(f"{TABLE}:{no}: {name} is named twice")
            continue
        files.append(name)
    return files, problems


def skipped(name: str) -> bool:
    """Whether a file is out of the list by its name: tests, the xtask,
    and the core's own test helper of executables, which is a test part
    by its nature: the feature that names it is a feature of tests."""
    base = name.rsplit("/", 1)[-1]
    return (
        "/tests/" in f"/{name}"
        or base in ("tests.rs", "test.rs", "testing.rs")
        or base.endswith("_tests.rs")
        or name.startswith("console/xtask/")
    )


def gated_mods(root: Path, tracked: list[str]) -> set[str]:
    """The files that are test modules whole: `#[cfg(test)] mod name;` in
    another file carries the gate, not the module's own first line."""
    out = set()
    decl = re.compile(r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?mod\s+([A-Za-z0-9_]+)\s*;$")
    for f in tracked:
        if skipped(f):
            continue
        lines = (root / f).read_text(encoding="utf-8", errors="replace").splitlines()
        gated = False
        for line in lines:
            code = line.strip()
            if "#[cfg(" in code and "test" in code:
                gated = True
                continue
            if code.startswith("#[") or code.startswith("//") or not code:
                continue
            named = decl.match(code)
            if named:
                if gated:
                    # The module's own directory: a `dir/base.rs` carries
                    # its submodules under `dir/base/`, a `dir/mod.rs`
                    # under `dir/`.
                    folder = f.rsplit("/", 1)[0]
                    base = f.rsplit("/", 1)[-1][: -len(".rs")]
                    if base != "mod":
                        folder += "/" + base
                    stem = folder + "/" + named.group(1)
                    for guess in (stem + ".rs", stem + "/mod.rs"):
                        if guess in tracked:
                            out.add(guess)
            gated = False
    return out


def hits(text: str) -> set[str]:
    """The constructions a file holds outside its tests and its comments."""
    lines = text.splitlines()
    found: set[str] = set()
    i, depth, skipping = 0, 0, False
    while i < len(lines):
        line = lines[i]
        if skipping:
            depth += line.count("{") - line.count("}")
            if depth <= 0:
                skipping, depth = False, 0
            i += 1
            continue
        code = line.strip()
        if code.startswith("//"):
            i += 1
            continue
        if "#[cfg(" in code and "test" in code:
            # The attribute, then the item it carries: skip the whole item.
            # It may open its braces on the attribute line, on a later
            # line, or hold none at all, as `mod tests;` does.
            j = i
            if "{" in line or "}" in line:
                depth = line.count("{") - line.count("}")
                if depth > 0:
                    i, skipping = i + 1, True
                    continue
                i += 1
                continue
            while j + 1 < len(lines):
                j += 1
                opened = lines[j].strip()
                if opened and not opened.startswith(("//", "#[")):
                    break
            if "{" in lines[j] or "}" in lines[j]:
                depth = lines[j].count("{") - lines[j].count("}")
                i = j + 1
                if depth > 0:
                    skipping = True
            else:
                i = j + 1
            continue
        for pattern, _ in CONSTRUCTIONS:
            if pattern.search(line):
                found.add(line)
        i += 1
    return found


def main(argv: list[str]) -> int:
    root, listing = Path("."), False
    rest = argv[1:]
    while rest:
        if rest[0] == "--root" and len(rest) > 1:
            root, rest = Path(rest[1]), rest[2:]
        elif rest[0] == "--list":
            listing, rest = True, rest[1:]
        else:
            print(f"start-list: says not: {rest[0]}", file=sys.stderr)
            return 2
    import subprocess

    tracked = subprocess.run(
        ["git", "-C", str(root), "ls-files", "--", "*.rs"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.split()

    gated = gated_mods(root, tracked)
    found = sorted(
        f
        for f in tracked
        if not skipped(f) and f not in gated and hits((root / f).read_text(encoding="utf-8", errors="replace"))
    )
    if listing:
        print("\n".join(found))
        return 0

    table, problems = read_table(root)
    if problems:
        for problem in problems:
            print(f"start-list: {problem}", file=sys.stderr)
        return 1
    missing = [f for f in found if f not in table]
    stale = [f for f in table if f not in found]
    for f in missing:
        print(f"start-list: {f} starts a process and the table does not name it: review the place, then give it its line of why", file=sys.stderr)
    for f in stale:
        print(f"start-list: {f} is in the table and starts nothing any more: take its line", file=sys.stderr)
    if missing or stale:
        return 1
    print(f"start-list: {len(found)} places, the table holds")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
