#!/usr/bin/env python3
"""Regenerate the fixed fuzz corpora that this script owns.

    python3 -I fuzz/make_corpora.py        # from the repository root

It writes the seeds of four corpora, and only these four:

  corpora/door_ask/   whole door frames for `tehas_operator::fuzz::door_ask`.
                      The codec is `console/core/src/plugin/door.rs`: an
                      18-byte head (version 2, kind, key, call id, body
                      length, little endian) and a body whose grammar is
                      `Ask::decode`. The script builds frames the way
                      `Ask::encode` does, so every accepted seed reads back
                      and re-encodes byte for byte. Seeds that exercise a
                      refusal (bad version, bad tag, oversize length, over-
                      cap module count, cut stream) stay refusing; the
                      corpus law in `console/operator/src/fuzz.rs` holds a
                      majority of the seeds accepted and requires the
                      script form with two files, a non-empty module list,
                      and the over-cap module seed.

  corpora/link_join/  file sets for `tehas_operator::fuzz::link_join`. The
                      joiner is `console/core/src/plugin/dist/link.rs`. The
                      bytes split on 0xFF: the first part is the entry
                      `dist/driver/main.js`, each later part one further
                      file `dist/driver/a<i>.js`. The target appends an
                      import line to every part, so each seed's last text
                      line ends in `//` to keep the appended import of the
                      shape the seed speaks of. Refusal shapes covered:
                      a text holding the operator's `tehas$` prefix, a
                      `tehas:`-prefixed import, an `import()`, `import.meta`,
                      a top-level await, a parse failure, a missing import,
                      an export assigned again, no run export, a run-time
                      absent interface, and the file-count rule of
                      `FILES_MAX` at its boundary both ways. Two seeds
                      nest: `deep-array.bin` whole, and
                      `deep-unclosed.bin`, which a campaign found.

  corpora/forge_frame/ whole frames a container writes on forge.sock, for
                      `tehas_forge_supervise::fuzz::forge_frame`. The codec
                      is `console/forge-supervise/src/wire.rs`: a 4-byte
                      big-endian length and one map of the wire profile's
                      CBOR with exactly `port`, `method` and `args`. Seeds
                      that read: calls on the list, and calls off it.
                      Seeds that are refused: a member past the three, a
                      member missing, a key twice at the top and deep in
                      the arguments, a length of 0 and one past the bound,
                      a byte past the map, a cut body, a non-minimal head,
                      a port no port is, and a map that is not one.

  corpora/manifest_read/ plugins' manifests for
                      `tehas_plugin_manifest::fuzz::manifest_read`. The
                      reader is `console/plugin-manifest/src/manifest.rs`.
                      A name's front says the verdict, and the crate's
                      corpus test holds it: `ok-` reads as a repository's
                      own file, `annex-` as a file in the package of the
                      annex `sample` at 1.2, `bad-` as neither.

Other corpora under `corpora/` are handcrafted or minimised by a campaign
and are not written here. Run the fixed corpora as ordinary tests with:

    cd console && cargo test --locked -p tehas-operator corpora
"""

import json
import struct
import sys
from collections.abc import Callable, Sequence
from pathlib import Path
from typing import Literal, TypeAlias

HERE = Path(__file__).resolve().parent
DOOR_DIR = HERE / "corpora" / "door_ask"
LINK_DIR = HERE / "corpora" / "link_join"
FORGE_DIR = HERE / "corpora" / "forge_frame"
MANIFEST_DIR = HERE / "corpora" / "manifest_read"

# The door's own caps, from console/core/src/plugin/door.rs.
VERSION = 2
KIND_ASK = 1
KIND_ANSWER = 2
NAME_MAX = 64
GRANTS_MAX = 32
CTX_MAX = 64 << 10
PATH_MAX = 1024
FILES_MAX = 1024
MODULES_MAX = 16
BODY_MAX = 24 << 20

SEP = b"\xff"


def u16(n: int) -> bytes:
    return struct.pack("<H", n)


def u32(n: int) -> bytes:
    return struct.pack("<I", n)


def u64(n: int) -> bytes:
    return struct.pack("<Q", n)


def text16(s: str) -> bytes:
    b = s.encode("utf-8")
    return u16(len(b)) + b


def blob32(b: bytes) -> bytes:
    return u32(len(b)) + b


# ---- the door's ask, frame whole ------------------------------------------------

Grant: TypeAlias = (tuple[Literal["product", "history", "keep"]]
                    | tuple[Literal["model", "live", "files"], int]
                    | tuple[Literal["feed", "module"], str])


def grant(g: Grant) -> bytes:
    if g[0] == "product":
        return bytes([0])
    if g[0] == "history":
        return bytes([1])
    if g[0] == "keep":
        return bytes([2])
    if g[0] == "model":
        return bytes([3]) + u32(g[1])
    if g[0] == "feed":
        return bytes([4]) + text16(g[1])
    if g[0] == "live":
        return bytes([5]) + bytes([g[1]])
    if g[0] == "files":
        return bytes([6]) + u32(g[1])
    if g[0] == "module":
        return bytes([7]) + text16(g[1])
    raise ValueError(g[0])


def opt_path(p: str | None) -> bytes:
    return b"\x00" if p is None else b"\x01" + text16(p)


def code_component(b: bytes) -> bytes:
    return b"\x00" + blob32(b)


def code_script(entry: str, files: list[tuple[str, str]], count: int | None = None) -> bytes:
    body = b"\x01" + text16(entry) + u16(len(files) if count is None else count)
    for path, text in files:
        body += text16(path) + blob32(text.encode("utf-8"))
    return body


def modules_body(modules: list[tuple[str, bytes]], count: int | None = None) -> bytes:
    body = u16(len(modules) if count is None else count)
    for name, b in modules:
        body += text16(name) + blob32(b)
    return body


def head(kind: int, key: int, ident: int, length: int) -> bytes:
    return bytes([VERSION, kind]) + u64(key) + u32(ident) + u32(length)


def ask_frame(plugin: str, grants: Sequence[Grant], timeout: int, ctx: str, roots: tuple[str | None, ...],
              code: bytes, modules: list[tuple[str, bytes]], key: int = 7, ident: int = 9,
              plugin_len: int | None = None, ctx_len: int | None = None, module_count: int | None = None,
              tail: bytes = b"") -> bytes:
    body = b""
    pb = plugin.encode("utf-8")
    body += u16(len(pb) if plugin_len is None else plugin_len) + pb
    body += u16(len(grants)) + b"".join(grant(g) for g in grants)
    body += u64(timeout)
    cb = ctx.encode("utf-8")
    body += u32(len(cb) if ctx_len is None else ctx_len) + cb
    for root in roots:
        body += opt_path(root)
    body += code
    body += modules_body(modules, module_count) + tail
    return head(KIND_ASK, key, ident, len(body)) + body


MIN_COMPONENT = b"\x00asm\x01\x00\x00\x00"

# The accepted seeds: every one reads as an ask and re-encodes whole.
# `ask-script-two-files` carries the script form with two files and
# `ask-modules` carries a non-empty module list: the corpus law at the foot
# of console/operator/src/fuzz.rs demands both.
DOOR_ACCEPTED: list[tuple[str, Callable[[], bytes]]] = [
    ("ask-min.bin", lambda: ask_frame(
        "law", [], 30_000, '{"trigger":"gate"}',
        (None, None, None, None), code_component(MIN_COMPONENT), [])),
    ("ask-rich.bin", lambda: ask_frame(
        "netwasm.playground",
        [("product",), ("history",), ("keep",), ("model", 100_000),
         ("feed", "feeds/nightly.md"), ("live", 3), ("files", 5),
         ("module", "libscore.wasm")],
        5_000, '{"item":42,"trigger":"cron"}',
        ("/runs/product", "/runs/feed", "/srv/live", "/runs/given"),
        code_component(MIN_COMPONENT), [])),
    ("ask-grants-full.bin", lambda: ask_frame(
        "grants-at-cap",
        [("model", at) for at in range(GRANTS_MAX)],
        60_000, "{}", (None, None, None, None),
        code_script("dist/driver/main.js",
                    [("dist/driver/main.js", "export function run(){ return 1; }\n")]),
        [])),
    ("ask-script-two-files.bin", lambda: ask_frame(
        "two-files", [], 30_000, "{}",
        (None, None, None, None),
        code_script("dist/driver/main.js", [
            ("dist/driver/main.js",
             'import { answer } from "./util.js";\nexport function run(ctx) { return answer(ctx); }\n'),
            ("dist/driver/util.js",
             'export function answer(ctx) { return ctx; }\n')]),
        [])),
    ("ask-script-three-files.bin", lambda: ask_frame(
        "three-files", [], 30_000, "{}",
        (None, None, None, None),
        code_script("dist/driver/main.js", [
            ("dist/driver/main.js",
             'import { a } from "./a.js";\nexport function run(){ return a(); }\n'),
            ("dist/driver/a.js", 'import { b } from "./b.js";\nexport function a(){ return b(); }\n'),
            ("dist/driver/b.js", 'export function b(){ return "b"; }\n')]),
        [])),
    ("ask-script-unicode.bin", lambda: ask_frame(
        "ünïcode-plug", [], 30_000, '{"名前":"日本語"}',
        (None, None, None, None),
        code_script("dist/日本/main.js", [
            ("dist/日本/main.js",
             'const ünïcode = "日本語のプラグイン";\nexport function run(){ return ünïcode; }\n')]),
        [])),
    ("ask-modules.bin", lambda: ask_frame(
        "with-modules", [("module", "score"), ("module", "map")],
        30_000, "{}", (None, None, None, None),
        code_script("dist/driver/main.js",
                    [("dist/driver/main.js", "export function run(){ return 1; }\n")]),
        [("score", MIN_COMPONENT), ("map", bytes(4096))])),
    ("ask-modules-near-cap.bin", lambda: ask_frame(
        "sixteen-modules", [], 30_000, "{}", (None, None, None, None),
        code_script("dist/driver/main.js",
                    [("dist/driver/main.js", "export function run(){ return 1; }\n")]),
        [("m%d" % at, MIN_COMPONENT) for at in range(MODULES_MAX)])),
    ("ask-name-cap.bin", lambda: ask_frame(
        "n" * NAME_MAX, [], 1, "",
        ("/" + "p" * (PATH_MAX - 1), None, None, "/" + "g" * (PATH_MAX - 1)),
        code_component(MIN_COMPONENT), [])),
    # No record of a compile, then the address of the plugin's repository.
    ("ask-repo.bin", lambda: ask_frame(
        "keeps", [("keep",)], 30_000, '{"trigger":"clock"}',
        (None, None, None, None), code_component(MIN_COMPONENT), [],
        tail=b"\x00\x01" + text16("https://github.com/acme/keeps"))),
    ("ask-component-empty.bin", lambda: ask_frame(
        "empty-parts", [], 0, "", (None, None, None, None),
        code_component(b""), [])),
]

# The refusing seeds: each one names the refusal the reader must reproduce.
DOOR_REFUSED: list[tuple[str, Callable[[], bytes]]] = [
    ("empty.bin", lambda: b""),
    ("wrong-version.bin", lambda: bytes([0x09])
     + ask_frame("law", [], 30_000, "{}", (None, None, None, None),
                 code_component(MIN_COMPONENT), [])[1:]),
    ("head-only.bin", lambda: head(KIND_ASK, 7, 9, 40)),
    ("ask-truncated.bin", lambda: head(KIND_ASK, 7, 9, 40) + bytes(16)),
    ("huge-len.bin", lambda: head(KIND_ASK, 0, 0, 0xFFFF_FFFF)),
    ("answer-frame.bin", lambda: head(KIND_ANSWER, 7, 9, 1) + b"\x03"),
    ("bad-code-tag.bin", lambda: ask_frame(
        "bad-tag", [], 30_000, "{}", (None, None, None, None),
        b"\x07" + u32(0) + u16(0) + u16(0), [])),
    ("oversize-plugin.bin", lambda: ask_frame(
        "p" * 50, [], 30_000, "{}", (None, None, None, None),
        code_component(MIN_COMPONENT), [], plugin_len=100)),
    ("modules-over-cap.bin", lambda: ask_frame(
        "over-modules", [], 30_000, "{}", (None, None, None, None),
        code_component(MIN_COMPONENT), [("one", MIN_COMPONENT)],
        module_count=MODULES_MAX + 1)),
]


def write_door() -> list[tuple[str, str]]:
    for f in DOOR_DIR.glob("*.bin"):
        f.unlink()
    inventory = []
    for name, make in DOOR_ACCEPTED:
        (DOOR_DIR / name).write_bytes(make())
        inventory.append((name, "accepted"))
    for name, make in DOOR_REFUSED:
        (DOOR_DIR / name).write_bytes(make())
        inventory.append((name, "refused"))
    return inventory


# ---- the joiner's file sets -----------------------------------------------------

def parts_seed(parts: list[str]) -> bytes:
    return SEP.join(p.encode("utf-8") for p in parts)


def chain_parts(leaf_count: int, chain: int = 64) -> list[str]:
    """An entry, a chain of `chain` files each importing the next by its
    own text, and `leaf_count` further files the entry imports. The walk
    reaches the joiner's bound `done + open == FILES_MAX` at the last
    leaf's import: the bound is what the file-count rule counts, so the
    seeds sit one file to each side of it. The chain is kept shallow on
    purpose: the joiner walks it recursively, and the boundary of the
    rule is the count, not the depth. Every part ends in `//` so the
    import the target appends is a comment: with it the target's own
    cycle (its last file imports its first) never forms, and only the
    chain and fan the seed spells is walked."""
    parts = ['export function run(){ return 1; }\nimport "./a1.js";\n//']
    for i in range(1, chain + 1):
        if i < chain:
            parts.append('const v%d = %d;\nimport "./a%d.js";\n//' % (i, i, i + 1))
        else:
            parts.append('const v%d = %d;\n//' % (i, i))
    for i in range(chain + 1, chain + 1 + leaf_count):
        parts.append('const v%d = %d;\n//' % (i, i))
    return parts


LINK_NEW: list[tuple[str, str, Callable[[], bytes]]] = [
    # Accepted shapes.
    ("unicode-ident.bin", "accepted: unicode identifiers and text",
     lambda: parts_seed(['const ünïcode = "日本語のプラグイン";\n'
                         'export function run(){ return ünïcode; }\n'])),
    ("namespace-world.bin", "accepted: a namespace import of the world",
     lambda: parts_seed(['import * as t from "tehas";\n'
                         'export function run(){ return typeof t.log; }\n'])),
    # The file-count rule of FILES_MAX at its boundary, both ways: 256
    # files join, and the 257th is refused with its own words. The
    # structure is a 64-file import chain the entry starts plus the rest
    # as leaves of the entry; the rule counts the walk's files, and a
    # 256-deep recursion of the joiner's own reader is not what the rule
    # speaks of.
    ("chain-256.bin", "accepted: FILES_MAX files, at the bound",
     lambda: parts_seed(chain_parts(191))),
    ("chain-257-over.bin", "refused: over FILES_MAX files to join",
     lambda: parts_seed(chain_parts(192))),
    # Code nested far deeper than an ordinary stack reads, which the
    # target reads on a stack of its own. It is no longer than the seeds
    # above: a campaign tries no input longer than its longest seed.
    ("deep-array.bin", "accepted: an array 3000 deep",
     lambda: parts_seed(["export const a = " + "[" * 3000 + "]" * 3000 + ";\n"
                         "export function run(){ return 1; }\n"])),
    # Refusal shapes, one seed each.
    ("own-dollar.bin", "refused: the text holds the operator's tehas$ prefix",
     lambda: parts_seed(['const tehas$m0 = 1;\nexport function run(){ return tehas$m0; }\n'])),
    ("own-colon-import.bin", "refused: a tehas:-prefixed import is no file and no world",
     lambda: parts_seed(['import { log } from "tehas:plugin/fs";\n'
                         'export function run(){ return 1; }\n'])),
    ("import-call.bin", "refused: an import()",
     lambda: parts_seed(['export const run = () => import("./a1.js");\n'])),
    ("import-meta.bin", "refused: import.meta",
     lambda: parts_seed(['export const run = () => import.meta.url;\n'])),
    ("top-await.bin", "refused: an await at the file's top",
     lambda: parts_seed(['await 1;\nexport function run(){ return 1; }\n'])),
    ("parse-fail.bin", "refused: it does not parse as a module",
     lambda: parts_seed(['export const run = ;\n'])),
    ("export-mutation.bin", "refused: an export assigned again",
     lambda: parts_seed(['export let run = () => "x";\nrun = null;\n'])),
    ("missing-import.bin", "refused: an import of a file not in dist/",
     lambda: parts_seed(['import "./gone.js";\nexport function run(){ return 1; }\n'])),
    ("no-run.bin", "refused: it exports no run",
     lambda: parts_seed(['export const go = 1;\n'])),
    ("tehas-types.bin", "refused: tehas has no types at run time",
     lambda: parts_seed(['import { types } from "tehas";\n'
                         'export function run(){ return 1; }\n'])),
]


def write_link() -> list[tuple[str, str]]:
    inventory = []
    for f in sorted(LINK_DIR.glob("*.bin")):
        inventory.append((f.name, "kept (written by hand)"))
    for name, why, make in LINK_NEW:
        (LINK_DIR / name).write_bytes(make())
        inventory.append((name, why))
    return inventory


# The forge frame's bound, from console/forge-supervise/src/wire.rs:
# the profile's MAX_FRAME less the supervisor's own members.
FORGE_MAX = (1 << 20) - (64 << 10)


def cbor_head(major: int, n: int) -> bytes:
    """A head of the profile: the shortest form of `n`."""
    if n < 24:
        return bytes([major << 5 | n])
    if n < 1 << 8:
        return bytes([major << 5 | 24]) + struct.pack(">B", n)
    if n < 1 << 16:
        return bytes([major << 5 | 25]) + struct.pack(">H", n)
    if n < 1 << 32:
        return bytes([major << 5 | 26]) + struct.pack(">I", n)
    return bytes([major << 5 | 27]) + struct.pack(">Q", n)


Cbor: TypeAlias = "int | bytes | str | None | tuple[tuple[Cbor, Cbor], ...] | list[Cbor]"


def cbor(v: Cbor) -> bytes:
    """The profile's CBOR of a value: ints, bools, None, bytes, text,
    lists, and maps given as lists of pairs (so a key may come twice)."""
    if v is True:
        return b"\xf5"
    if v is False:
        return b"\xf4"
    if v is None:
        return b"\xf6"
    if isinstance(v, int):
        return cbor_head(0, v) if v >= 0 else cbor_head(1, -1 - v)
    if isinstance(v, bytes):
        return cbor_head(2, len(v)) + v
    if isinstance(v, str):
        b = v.encode("utf-8")
        return cbor_head(3, len(b)) + b
    if isinstance(v, tuple):
        return cbor_head(5, len(v)) + b"".join(cbor(k) + cbor(x) for k, x in v)
    return cbor_head(4, len(v)) + b"".join(cbor(x) for x in v)


def forge(body: bytes) -> bytes:
    return struct.pack(">I", len(body)) + body


def ask(port: str, method: str, args: Cbor, *extra: tuple[str, Cbor]) -> bytes:
    return cbor((("port", port), ("method", method), ("args", args)) + extra)


FORGE_SEEDS: list[tuple[str, str, Callable[[], bytes]]] = [
    ("ok-change.frame", "reads: code-host change", lambda: forge(ask("code-host", "change", [7, 5]))),
    ("ok-merge-as.frame", "reads: a merge under the grant",
     lambda: forge(ask("code-host-writes", "merge-as", [7, "a" * 40, "main", "Squash", None, False]))),
    ("ok-comment-markers.frame", "reads: a comment whose markers the supervisor drops",
     lambda: forge(ask("blueprint-writes", "comment", [3, "hi", [(("type", "HoldCleared"),)]]))),
    ("ok-off-list.frame", "reads: a port method off the list, refused after",
     lambda: forge(ask("board", "work-item", None))),
    ("ok-mint.frame", "reads: the mint, refused after", lambda: forge(ask("mint", "cycle", [True]))),
    ("ok-facts-null.frame", "reads: facts of no arguments", lambda: forge(ask("code-host", "facts", None))),
    ("extra-token.frame", "refused: a token member",
     lambda: forge(ask("code-host", "facts", None, ("token", "secret")))),
    ("extra-scope.frame", "refused: a scope member",
     lambda: forge(ask("code-host", "facts", None, ("scope", "full")))),
    ("extra-handle.frame", "refused: a handle member",
     lambda: forge(ask("code-host", "facts", None, ("handle", 3)))),
    ("missing-args.frame", "refused: no args",
     lambda: forge(cbor((("port", "code-host"), ("method", "facts"))))),
    ("dup-port.frame", "refused: port twice",
     lambda: forge(ask("code-host", "facts", None, ("port", "site")))),
    ("dup-deep.frame", "refused: a key twice inside the arguments",
     lambda: forge(ask("code-host", "change", [(("a", 1), ("b", [(("x", 1), ("x", 2))]))]))),
    ("len-zero.frame", "refused: a length of 0", lambda: struct.pack(">I", 0)),
    ("len-over.frame", "refused: a length past the bound",
     lambda: struct.pack(">I", FORGE_MAX + 1) + b"\xa0"),
    ("trailing-outside.frame", "refused: a byte after the frame",
     lambda: forge(ask("code-host", "facts", None)) + b"\x00"),
    ("trailing-inside.frame", "refused: a byte past the map inside the length",
     lambda: forge(ask("code-host", "facts", None) + b"\x00")),
    ("cut.frame", "refused: a body cut short", lambda: forge(ask("code-host", "facts", None))[:-3]),
    ("nonminimal.frame", "refused: a non-minimal head",
     lambda: forge(b"\xb8\x03" + ask("code-host", "facts", None)[1:])),
    ("no-port.frame", "refused: a port no port is", lambda: forge(ask("nowhere", "facts", None))),
    ("list.frame", "refused: a list, not a map", lambda: forge(cbor(["code-host", "facts", None]))),
]


def write_forge() -> list[tuple[str, str]]:
    inventory = []
    for name, why, make in FORGE_SEEDS:
        (FORGE_DIR / name).write_bytes(make())
        inventory.append((name, why))
    return inventory


def manifest(*without: str, **fields: object) -> bytes:
    """A manifest of the least fields, with `fields` set over them."""
    m: dict[str, object] = {"plugin": 2, "spec": "2.0.0-r8", "name": "floorplan", "label": "Floorplan",
         "asks": ["product"]}
    m.update(fields)
    return json.dumps({k: v for k, v in m.items() if k not in without}).encode()


SHA256 = "0" * 64
VIEW: dict[str, object] = {"id": "map", "entry": "dist/view/map.html", "open": "dock"}
MANIFEST_ADAPTER: dict[str, object] = {
    "name": "relay", "kind": "adapter", "runtime": "component", "asks": ["http"],
    "adapter": {"world": "tehas:adapter@1.0.0", "component": "dist/wasm/relay.wasm",
                "realms": ["code-host", "issues"], "ports": ["https"], "credential": "token"},
}

MANIFEST_SEEDS: list[tuple[str, str, Callable[[], bytes]]] = [
    ("ok-least.json", "reads: the required fields alone", manifest),
    ("ok-driver.json", "reads: a driver, an action with arguments and a hook",
     lambda: manifest(
         driver="dist/driver/main.js", timeout=300,
         asks=["model:2000000", "action:refresh", "hook:after:change.offered"],
         actions={"refresh": {"label": "Refresh", "args": {
             "type": "object", "properties": {"why": {"type": "string", "maxLength": 200}},
             "required": ["why"], "additionalProperties": False}}},
         hooks=[{"at": "hook:after:change.offered", "entry": "dist/hook/change.js"}])),
    ("ok-views.json", "reads: a view in a group, a skill and a version line",
     lambda: manifest(
         version="0.3.1", requires={"tehas": "2.1", "sample": "0.4"}, solid="1.8.1",
         asks=["view:map", "skill:grill"], skills=["skills/grill/SKILL.md"],
         groups=[{"id": "plans", "title": "Plans", "area": "top", "order": 10}],
         views=[dict(VIEW, group="plans", order=20)])),
    ("ok-modules.json", "reads: modules, a library and an origin",
     lambda: manifest(
         wasm={"engine": {"path": "dist/wasm/engine.wasm", "source": "src/engine/",
                          "recipe": {"tool": "componentize-js", "at": 0.23}}},
         view_wasm={"main": {"path": "dist/view/wasm/main.wasm"}},
         vendor={"ms": {"version": "2.1.3", "upstream": "npm:ms@2.1.3",
                        "files": {"index.js": SHA256}}},
         origins={"api": {"url": "https://api.example.test", "credential": False,
                          "methods": ["GET"], "body": "bounded(65536)"}})),
    ("ok-adapter.json", "reads: an adapter", lambda: manifest(**MANIFEST_ADAPTER)),
    ("ok-clock.json", "reads: times of the day", lambda: manifest(asks=["clock:mon-fri@06:30"])),
    ("annex-claim.json", "reads under its annex: the claim, a repository and a commit",
     lambda: manifest(requires={"annex": {"sample": "1.2"}}, version="1.2.3",
                      repo_id="42", commit="a" * 40)),
    ("bad-annex-release.json", "refused: a claim of another release",
     lambda: manifest(requires={"annex": {"sample": "1.3"}})),
    ("bad-annex-two.json", "refused: a claim of two annexes",
     lambda: manifest(requires={"annex": {"sample": "1.2", "other": "1.2"}})),
    ("bad-empty.json", "refused: no bytes", lambda: b""),
    ("bad-cut.json", "refused: JSON cut short", lambda: manifest()[:-9]),
    ("bad-list.json", "refused: a list, not an object", lambda: b"[" + manifest() + b"]"),
    ("bad-utf8.json", "refused: a label that is no UTF-8",
     lambda: manifest().replace(b"Floorplan", b"\xff\xfe")),
    ("bad-deep.json", "refused: nested past the parser's depth",
     lambda: manifest()[:-1] + b', "wasm": ' + b"[" * 200 + b"]" * 200 + b"}"),
    ("bad-major.json", "refused: manifest version 1", lambda: manifest(plugin=1)),
    ("bad-missing.json", "refused: no label", lambda: manifest("label")),
    ("bad-field.json", "refused: a field that does not print, unknown",
     lambda: manifest(**{"a\u202e\n\u0007b": 1})),
    ("bad-label-line.json", "refused: a line break in the label",
     lambda: manifest(label="Floor\nplan")),
    ("bad-ask.json", "refused: an ask that is no grant", lambda: manifest(asks=["root:all"])),
    ("bad-ask-twice.json", "refused: an ask twice",
     lambda: manifest(asks=["product", "product"])),
    ("bad-path-out.json", "refused: a driver outside dist/",
     lambda: manifest(driver="dist/../main.js", timeout=1)),
    ("bad-skill-out.json", "refused: a skill outside skills/",
     lambda: manifest(asks=["skill:grill"], skills=["skills/../grill/SKILL.md"])),
    ("bad-group-ring.json", "refused: two groups in each other",
     lambda: manifest(
         asks=["view:map"], views=[dict(VIEW, group="a")],
         groups=[{"id": "a", "title": "A", "area": "top", "order": 1, "group": "b"},
                 {"id": "b", "title": "B", "area": "top", "order": 1, "group": "a"}])),
    ("bad-origin-address.json", "refused: an origin that is an address",
     lambda: manifest(origins={"api": {"url": "https://127.0.0.1", "credential": False,
                                       "methods": ["GET"], "body": "none"}})),
    ("bad-adapter-driver.json", "refused: an adapter with a driver",
     lambda: manifest(driver="dist/driver/main.js", timeout=1, **MANIFEST_ADAPTER)),
    ("bad-number.json", "refused: seconds past 64 bits",
     lambda: manifest(driver="dist/driver/main.js", timeout=10 ** 30)),
]


def write_manifest() -> list[tuple[str, str]]:
    inventory = []
    for name, why, make in MANIFEST_SEEDS:
        (MANIFEST_DIR / name).write_bytes(make())
        inventory.append((name, why))
    return inventory


def main() -> None:
    if not DOOR_DIR.is_dir() or not LINK_DIR.is_dir():
        sys.exit("run from the repository: fuzz/corpora/{door_ask,link_join} must exist")
    FORGE_DIR.mkdir(exist_ok=True)
    MANIFEST_DIR.mkdir(exist_ok=True)
    print("door_ask:")
    for name, kind in write_door():
        print("  %-32s %s" % (name, kind))
    print("link_join:")
    for name, kind in write_link():
        print("  %-32s %s" % (name, kind))
    print("forge_frame:")
    for name, kind in write_forge():
        print("  %-32s %s" % (name, kind))
    print("manifest_read:")
    for name, kind in write_manifest():
        print("  %-32s %s" % (name, kind))


if __name__ == "__main__":
    main()
