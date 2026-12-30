#!/usr/bin/env python3
"""The start list: every place of the shipped programs that can start a process.

    scripts/start-list.py [--root DIR] [--list]

The constructions that can start a process are few by name, and a new one
is a decision, not a detail: `Command::new` (the core's own road, and the
kill of a bounded call), `Child::start` (the adapter's child host) and the
run roads `call::run...`, in a grouped import too. The check reads the Rust
files of the shipped programs, counts the construction lines each file holds outside its tests,
and names the files against the pinned table `.tehas/start-list.toml`,
which holds the count and one line of why for each:

- a file that starts a process and is not in the table fails the check:
  the place is new, and it is reviewed before it lands, with its why;
- a file of the table holding more construction lines than its pinned
  count fails: a new start in a file of the list, review it;
- a file holding fewer fails too: the list is today's, and a pull that
  takes a start away takes its number down in the same pull;
- a table line whose file holds no such construction any more fails as
  above, and says so.

Tests, the xtask and the scripts outside the release stay out of the list:
a file stays out when its name carries `tests` as a path part or ends
`tests.rs`, `test.rs`, `testing.rs` (the core's own helper of test
executables) or `_tests.rs`, or it stands under `xtask/`; when its module
declaration in another file carries the `#[cfg(test)]` gate, it is a test
whole; and within a read file, its `#[cfg(test)]` regions are skipped
whole. The shell of the release is not a Rust road and holds no start of
this list; its gh words stay under the ratchet rows of the architecture
test, and its places of gh are in the gh list.

The gh list, the table's `[gh]` part, names the places of the shipped
programs that can start gh or call GitHub's API by curl, checked the same
way: a new place, or a count that rose or fell, fails. In the Rust files
above, a place is a construction line that names the program `"gh"`, and
every construction line of a file that names the API's address
`api.github.com` outside its tests: its starts are that API's road. In the
shell of the release (the `.sh` files and the files with a shell's `#!`
line under `bin/`, `lib/`, `libexec/` and `host/`, `install.sh` and
`bootstrap.sh`) a place is a line outside a comment that runs gh with its
words, names gh's program at `bin/gh`, or names the API's address. The
list is to be empty by the end of 2.2: a place leaves it when its gh or
its call of the API goes.

The reads list, the table's `[reads]` part, names the places of these Rust
files that read what a program prints: a line that takes its output with
`.output()`, gives it a pipe, or makes one. Such a read lasts until the last
holder of the pipe is gone, and a program can leave another one running that
holds it, past any time limit of its own: tehas-app/tehas-factory#6106. The
shared reads of `console/core/src/call.rs` and `git_call.rs` end by the clock
or by the program's own end, so a new read goes through them. These two files
are not in the list; every other place has its line, which says why it cannot
wait for a program that was left behind. The check reads lines and not Rust: it
does not see a pipe under another name (`use ... Stdio as S`, an imported
`piped` or `pipe`), one that a macro makes, a socket pair, or `.output` with its
brackets on the next line. A new place in one of these forms is for the reader.

Exit: 0 when the files and counts the check measures are the files and
counts of the table, 1 otherwise. With --list the found files print with
their measured counts, one per line, without the comparison, and then the
places of the gh list, each line led by `gh`, and those of the reads list,
each led by `reads`.
"""

import re
import sys
import tomllib
from collections.abc import Callable
from pathlib import Path

# The constructions, each with the name the check says for it. A line
# comment is stripped before the match, so a doc naming one does not
# pin a file; a trailing comment can, and its file answers with its why.
CONSTRUCTIONS = [
    re.compile(r"\bCommand::new\b"),
    re.compile(r"\bChild::start\b"),
    re.compile(r"\bcall::run\b|\bcall::run_"),
    # The same roads in a grouped import, which `joined` puts on one line.
    re.compile(r"\bcall::\{(?:[^}]*[\s,{])?run(?:_\w*)?\b"),
]

# The program gh named on a construction line, and the API's address.
GH_PROGRAM = re.compile(r'"gh"')
GH_API = re.compile(r"\bapi\.github\.com\b")
# In the shell: gh run with its words, gh's program by its path, the API.
GH_SHELL = re.compile(
    r"\bgh\s+(?:-|(?:api|auth|issue|label|pr|release|repo|run|search)\b)"
    r"|\bbin/gh\b"
    r"|\bapi\.github\.com\b"
)
SHELL_DIRS = ("bin", "lib", "libexec", "host")
SHELL_FILES = ("install.sh", "bootstrap.sh")

# A read of what a program prints: its whole output taken, or a pipe for it.
# The pipe of a standard input is none.
READ = re.compile(r"\.output\(\)|\bCommand::output\b|\bpipe::pipe\(|(?<!\.stdin\()\bStdio::piped\(\)|\bio::pipe\(\)|\bpipe_with\(")
READERS = ("console/core/src/call.rs", "console/core/src/git_call.rs")

TABLE = ".tehas/start-list.toml"
GH = "gh"
READS = "reads"


def read_rows(rows: dict[str, object], where: str, rust_only: bool) -> tuple[dict[str, int], list[str]]:
    """The file to count of the rows of a part of the table, and its problems."""
    counts, problems = {}, []
    for name, entry in rows.items():
        if rust_only and not name.endswith(".rs"):
            problems.append(f"{where}: a line of the table names no Rust file: {name}")
            continue
        if not isinstance(entry, dict) or set(entry) != {"count", "why"}:
            problems.append(f"{where}: {name} holds no count and no why, or more: {entry}")
            continue
        count, why = entry["count"], entry["why"]
        if not isinstance(count, int) or isinstance(count, bool) or count < 1:
            problems.append(f"{where}: {name} holds no whole count of at least 1: {count}")
        if not isinstance(why, str) or not why.strip():
            problems.append(f"{where}: {name} holds no line of why")
            continue
        counts[name] = count
    return counts, problems


def read_table(root: Path) -> tuple[dict[str, int] | None, dict[str, dict[str, int]], list[str]]:
    """The pinned file to count of the table and of its two lists, and the
    problems, as three parts."""
    try:
        with open(root / TABLE, "rb") as table_file:
            table = tomllib.load(table_file)
    except (OSError, tomllib.TOMLDecodeError) as refused:
        return None, {}, [f"{TABLE}: {refused}"]
    parts, problems = {}, []
    for name in (GH, READS):
        rows = table.pop(name, {})
        if not isinstance(rows, dict):
            return None, {}, [f"{TABLE}: [{name}] is no table: {rows}"]
        parts[name], said = read_rows(rows, f"{TABLE} [{name}]", name == READS)
        problems += said
    counts, said = read_rows(table, TABLE, True)
    return counts, parts, said + problems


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


def tests_alone(code: str) -> bool:
    """Whether a line is the gate of a part that only tests have. What `not(test)`
    gates is the shipped part."""
    return "#[cfg(" in code and "test" in code.replace("not(test)", "")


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
            if tests_alone(code):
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


def joined(lines: list[str], at: int) -> str:
    """The line at `at`, and where it opens a grouped import of `call::{`
    that ends further down, with the lines up to its brace: the group is
    one construction line, as an import of one road is."""
    line = lines[at]
    while re.search(r"\bcall::\{[^}]*$", line) and at + 1 < len(lines):
        at += 1
        line += " " + lines[at].split("//")[0].strip()
    return line


def starts(line: str) -> bool:
    """Whether a line, joined as `joined` gives it, carries a construction."""
    return any(pattern.search(line) for pattern in CONSTRUCTIONS)


def hits(text: str, keep: Callable[[str], object] = starts) -> list[str]:
    """The lines a file holds outside its tests and its comments that
    `keep` takes, the construction lines by default, one entry per line,
    so the count the table pins is the number of lines that carry one."""
    lines = text.splitlines()
    found: list[str] = []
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
        if tests_alone(code):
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
        if keep(joined(lines, i)):
            found.append(line)
        i += 1
    return found


def measure(
    root: Path, tracked: list[str], keep: Callable[[str], object] = starts
) -> dict[str, int]:
    """The files that hold a line that `keep` takes outside their tests, the
    construction lines by default, with the number of them each holds."""
    gated = gated_mods(root, tracked)
    return {
        f: len(h)
        for f in tracked
        if not skipped(f) and f not in gated
        and (h := hits((root / f).read_text(encoding="utf-8", errors="replace"), keep))
    }


def measure_gh(root: Path, found: dict[str, int], shell: list[str]) -> dict[str, int]:
    """The places that can start gh or call GitHub's API: of the Rust files
    that start a process, each construction line that names gh, and every
    construction line of a file that names the API; of the shell of the
    release, the lines that run gh, name its program or name the API."""
    out = {}
    for f in found:
        text = (root / f).read_text(encoding="utf-8", errors="replace")
        if hits(text, GH_API.search):
            out[f] = found[f]
        elif named := hits(text, lambda line: starts(line) and GH_PROGRAM.search(line)):
            out[f] = len(named)
    for f in shell:
        lines = (root / f).read_text(encoding="utf-8", errors="replace").splitlines()
        if count := sum(
            1 for line in lines if not line.strip().startswith("#") and GH_SHELL.search(line)
        ):
            out[f] = count
    return out


def shell_files(root: Path, tracked: list[str]) -> list[str]:
    """The shell of the release: `install.sh`, `bootstrap.sh`, and under
    its directories the `.sh` files and those whose `#!` line names a shell."""
    out = []
    for f in tracked:
        if f in SHELL_FILES:
            out.append(f)
            continue
        if f.split("/", 1)[0] not in SHELL_DIRS or f.endswith(".rs"):
            continue
        if f.endswith(".sh"):
            out.append(f)
            continue
        try:
            with open(root / f, "rb") as opened:
                first = opened.readline(200)
        except OSError:
            continue
        if re.match(rb"#!\S*(?:/|\s)(?:ba|da|k|z)?sh\b", first):
            out.append(f)
    return out


def compared(found: dict[str, int], table: dict[str, int], says: dict[str, str]) -> bool:
    """Whether the found files and counts differ from the table's, each
    difference said on standard error in the words of `says`."""
    failed = False
    for f in sorted(set(found) | set(table)):
        if f not in table:
            said = says["new"]
        elif f not in found:
            said = says["gone"]
        elif found[f] > table[f]:
            said = f"holds {found[f]} {says['what']} and the table pins {table[f]}: {says['more']}"
        elif found[f] < table[f]:
            said = f"holds {found[f]} {says['what']} and the table pins {table[f]}: take the number down"
        else:
            continue
        print(f"start-list: {f} {said}", file=sys.stderr)
        failed = True
    return failed


STARTS = {
    "what": "starts",
    "new": "starts a process and the table does not name it: review the place, then give it its line of why",
    "gone": "is in the table and starts nothing any more: take its line",
    "more": "a new start in a file of the list, review it",
}
GH_PLACES = {
    "what": "places of gh",
    "new": f"can start gh or call GitHub's API and [{GH}] does not name it: take it to the adapter, or give it its line of why",
    "gone": f"is in [{GH}] and starts no gh and calls no GitHub API any more: take its line",
    "more": f"a new place of gh in a file of [{GH}], take it to the adapter",
}
READ_PLACES = {
    "what": "reads of a program's output",
    "new": f"reads what a program prints and [{READS}] does not name it: read it through console/core/src/call.rs, or say in its line of why it cannot wait for a program left behind",
    "gone": f"is in [{READS}] and reads no program's output any more: take its line",
    "more": f"a new read in a file of [{READS}], take it through console/core/src/call.rs",
}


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

    every = subprocess.run(
        ["git", "-C", str(root), "ls-files"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout.split()
    tracked = [f for f in every if f.endswith(".rs")]

    found = measure(root, tracked)
    gh = measure_gh(root, found, shell_files(root, every))
    reads = measure(root, [f for f in tracked if f not in READERS], READ.search)
    if listing:
        for f in sorted(found):
            print(f"{found[f]}\t{f}")
        for f in sorted(gh):
            print(f"gh\t{gh[f]}\t{f}")
        for f in sorted(reads):
            print(f"reads\t{reads[f]}\t{f}")
        return 0

    table, lists, problems = read_table(root)
    if problems:
        for problem in problems:
            print(f"start-list: {problem}", file=sys.stderr)
        return 1
    assert table is not None  # read_table gives None only beside a problem
    failed = compared(found, table, STARTS)
    failed = compared(gh, lists[GH], GH_PLACES) or failed
    failed = compared(reads, lists[READS], READ_PLACES) or failed
    if failed:
        return 1
    print(
        f"start-list: {len(found)} places, {sum(found.values())} starts, the table holds;"
        f" {len(gh)} places can start gh or call GitHub's API, {sum(gh.values())} lines, [{GH}] holds;"
        f" {len(reads)} places read a program's output, {sum(reads.values())} lines, [{READS}] holds"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
