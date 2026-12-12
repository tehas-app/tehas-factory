# Architecture

The knowledge map of tehas: each piece of knowledge, who owns it and
where else it is known; the ports; the crate graph; and what the 1.x
contract froze. It is the map the refactor to coding standard v2 works
from, and it is kept current as the steps land. The rules are in
`docs/architecture-rubric.md`, the questions for a pull request in
`docs/architecture-review.md`, and the checks in `.tehas/architecture.toml`.

Counts are at the fork, v1.4.0 (a0aa16a5), from `python3 -I
scripts/architecture.py --force`. They are grep counts and approximate.
Tests count, in files of their own and in `#[cfg(test)]` modules alike,
so a test that moves does not lower a count it did not fix.
The figures of the knowledge map are #2780's. The fork values measured
with today's patterns are under "Fork values".

## Knowledge map

| Knowledge | Check | Owner today | Known elsewhere (count) | Owner under v2 |
| --- | --- | --- | --- | --- |
| GitHub's REST paths, GraphQL, the API host | `github-rest` | the forge's GitHub adapter, for labels only (`console/github/`; its runner in `console/core/src/forge.rs` until T4.11) | 846, with GitHub's JSON fields and `--json`/`--jq`: the console 240, dispatch 225, ops 98; ops also writes GitHub's rate headers `x-ratelimit-remaining`, `x-ratelimit-reset` and `retry-after` (`console/ops/src/curl.rs`), which no check counts; cycle 93, the front pages 69, mcp 38, store 37, core 21, analytics 8, xtask 6 | the GitHub adapter of the three ports (T4) |
| Running `gh` | `gh-argv` | the forge's `GhRunner` | 408: dispatch 207, cycle 67, the console 62, ops 34, core 13, store 11, mcp, xtask 4 each | the GitHub adapter; the security shims a written floor if they stay |
| State labels and markers (`tehas:...`) | `label-words` | none; `host/labels.tsv` is the list | 1878, with `needs-human-attention` and `epic`: dispatch 1010, cycle 228, core 189, the console 184, ops 137, store 70, the front pages 34, mcp 21 | one module in core, checked against `host/labels.tsv` (T2) |
| The `$TEHAS_HOME` layout: `state/`, `live/`, `run/` | `home-layout` | none | 1356: dispatch 341, cycle 278, ops 238, store 145, the console 124, analytics 98, proxy 31, contractor, core 25 each, `install.sh` 21, mcp 16, the units 5 | `Home` (T5); the bash and the units at a written floor (T8) |
| The store's verbs and answers | review | the store's grammar (`console/store/src/verbs.rs`); the calls made of it, `tehas_core::verb::Verb` (`console/core/src/verb.rs`), which the store's tests hold to that grammar (`console/store/src/verb_tests.rs`) | the closures of `tehas_core::journal` still call the store through its words, at `console/cycle/src/host.rs` `store_value()` and dispatch's `Calls::store_words()`; every caller reads `Value` | the journal's own seam typed (T5's last step); the answers typed in T7 |
| `serde_json::Value` in signatures | `untyped-signatures` | none | 1421: dispatch 369, mcp 251, cycle 181, the console 162, core 128, ops 89, store 77, analytics 45, attach 42, plugin 33, proxy 28, contractor 16 | parsed at the edge (T3, T4, T5, T7) |
| `Value` in public fields, enum variants, tuple fields | `untyped-fields` | none | 66: dispatch 38, cycle 7, ops 5, attach, contractor, core, the console 3 each | types of ours (T3, T7) |
| Settings and their names | review | core's settings (`console/core/src/settings/`), `lib/config.sh` for bash | the contract's settings list | unchanged |
| GitHub's HTTP statuses | `raw-statuses` | none outside the forge | 259: core 92, dispatch 51, the console 46, ops 31, cycle 26, plugin 6 | the adapter, as the ports' named outcomes (T4) |
| The cycle's container: mounts, environment | `test/fixtures/argv/` | `console/core/src/sandbox.rs` | pinned by `test/work_test.sh`, `test/sandbox_argv_test.sh` | unchanged (AGENTS.md rule 4) |

## Outside systems

| System | How it is reached | From |
| --- | --- | --- |
| GitHub | `gh` (REST and GraphQL), and the REST API directly in `console/core/src/access.rs` | most crates; see `github-rest` and `gh-argv` |
| git | `git` | core, cycle, dispatch, ops, the console, plugin, xtask |
| Docker | `docker` | core (`sandbox.rs`), cycle, dispatch, ops, the console, plugin, mcp, xtask |
| systemd | `systemctl` and the units of `host/systemd/` | core, cycle, dispatch, ops, the console, plugin, `install.sh` |
| pi-rukas | the sandbox image, `console/core/src/rukas.rs` | core, ops |
| Caddy | the containers of `host/edge/` | ops (edge) |

## Ports

The traits that stand between the code and an outside system today.

| Trait | File | Abstracts | In our terms | Fake |
| --- | --- | --- | --- | --- |
| `Tickets`, `TicketWrites` | `console/ports/src/tickets.rs`, answered in part by the GitHub adapter in `console/github/` (T4.3) | a ticket's digest, its marks going on and off, the factory's labels made, a mark put on or taken off | yes | `tehas_ports::fake`; the adapter's own tests stub `GhRunner` |
| `GhRunner` | `console/core/src/forge.rs` | running `gh` for the forge | no: argv | stubbed `gh` runner in tests |
| `GitHub` | `console/core/src/access.rs` | a collaborator's permission | partly | in `access.rs` tests |
| `Net` | `console/attach/src/take.rs` | fetching an issue's files | yes | in attach's tests |
| `Hands` | `console/dispatch/src/finish.rs`, `auto_finish.rs` | the finish's effects | partly | in dispatch's tests |
| `Catalog`, `Refresh`, `Signins` | `console/plugin/src/gate.rs`, `gate/catalog.rs` | the gate of the views: a plugin's facts, a press's refresh (no runner answers it since #3312) and the sign-in | yes | in the crate's tests |
| `Exec` | `console/ops/src/plugin/exec.rs` | the git commands of a plugin's fetch | partly | in the crate's tests |
| `Outside`, `Shell` | `console/ops/src/rukas.rs`, `update/` | the update's outside world | partly | in the crate's tests |

v2 adds three ports, with GitHub as their one adapter (T4): **tickets**
(the work level), **blueprints** (the issues a cycle works from) and the
**code host** (changes, checks, merges, tags, releases). Each gets a fake.
The tickets and blueprints ports carry the issue's text as read on `raw`,
and a label event its own `event_id`, both None where the site gave none.

Their types are in a crate of their own, `console/ports/` (`tehas-ports`),
which a consumer vendors at the tag: std and serde alone, no supplier word,
no effects. T4.1 lands it in four parts. T4.1a: the data types (ids,
bodies, bounds, accounts, outcomes, marks and markers). T4.1b: the traits,
the board, the site, the links and the write, with the per-pass reports
the traits take (`Reports`, `Report`, `Caller`, `PortName`).
T4.1c: the ledger and health: `Ledger`, the budget and health state
shared across processes, keyed by `HostId` and `Whose` (the host, one
`Holder` on it, or one pool of a holder), and `health::next`, the pure step from one outcome to the
next state and the `Notice`, if the state changed. T4.1d: the fakes
(`tehas_ports::fake`: `World`, `FakeSite`, `Faulty`, the `NoticeLog` sink,
`MemoryLedger`, `MemoryTokens`), the laws (`tehas_ports::laws`, the
contract test of any adapter) and the `Writer`; with it the crate holds
what step T4.1 names. A handle takes `&mut self` and is `Send`; a `Site` and the
caller's stores (`Links`, `Keyring`, `TokenStore`) are `Send + Sync` and
take `&self`. `Join` is the board of a split setup: pure code over three
owned read handles and the links, each ticket answered alone.

## Checks of the core (R3, R8)

The core today is the dispatcher's `decide` and the modules it decides
from: `decide.rs`, `decide/`, `snapshot.rs`, `text.rs`,
`settings.rs`, `questions.rs`, `starts.rs`. `core-effects` holds it at 0:
no file, network, process, environment or clock, tehas-core's
`time::now` among them. `core-inward` holds it at
0 too: nothing of the shell or of tehas-core's effects. At the fork it
counted 3 in `decide.rs` (the push fault's hold from `read::host`,
`call::trim`, `apply::start::change_note`); `trim`, a pure cut of a log
line, is in tehas-core's `text` now.
tehas-core is not the core: it holds the forge, the sandbox and the
process runner. T6 settles where the core ends.

## Checks of the ports (R1, R3, R8)

Three checks hold `console/ports/` at 0, as the ports spec's "The crate"
asks. `ports-deps`: its manifest holds its package keys and serde alone,
so no other dependency, feature or build script, and serde only on the
spec's exact line (version 1, default features off, `std` and `derive`);
any other serde line counts. `ports-words`: no supplier name, `repos/`,
`api.`, `graphql` or label word in its source or manifest, doc lines
included. `ports-effects`: no file, network, process, environment, thread
or clock in its source, whether reached by a path, a grouped import
(`use std::{fs, ...}`, also spread over lines) or an alias
(`use std::{env as e}`, `std as`); no standard stream (`stdin`,
`stdout`, `stderr`); and no `print!`, `println!`, `eprint!`, `eprintln!`
or `dbg!`; no `thread_local!`, state kept per thread being hidden global
state. In-process sharing (`std::sync`), which the fakes use for
`Send + Sync`, is no effect and is not counted. The crate's tests round-trip
its types through a small serde format of their own, since the crate takes
no serde_json; `untyped-signatures` allows that one file by name, as its
matches are serde's own `Visitor::Value`.

`event-names` (R1, T11.1) holds an event name's string to the ports'
events module: a string literal equal to a name, quotes included, counts
anywhere else in `console/`, comments too. Code names `Name::CycleEnded`;
a test that needs a name in JSON takes it from `Name::as_str`. A new name
joins the pattern in the pull request that adds it.

`adapter-wiring` (R8, T4.2) holds the GitHub adapter, `tehas-github`, to
the wiring of the programs: a line that names `tehas_github` counts
anywhere in `console/` but the adapter and a program's `src/main.rs`. Its
count was the callers of `GitHub::new` that had not moved behind the
ports yet. T4.3 moved the last of them, so it is 0: the console's wiring
is a module of `console/src/main.rs`, and its commands take their handles
from there.

`adapter-link-rule` (R1, T4.8) counts the adapter's `attach` line in
`console/github/Cargo.toml`: the link rule of GitHub's store is written
once, in `console/attach/src/link.rs`, and the adapter takes it from there
for `Blueprints::attachments` and `attachments_in`. It is 1, a written
floor (above): core, dispatch, items and cycle read the rule as well.

`digest-labels` (R1, ports Decided 130) holds a ticket digest's label
names, `TicketDigest.labels`, to display: a line that reads `digest.labels`
or `d.labels` counts anywhere in `console/` but the ports and the adapter
that fills it. A caller decides on `marks`. A module that shows the names
joins `allowed` with a comment saying what it shows. It is 0. The
dispatcher's test `the_label_names_of_a_digest_are_never_read` pins the
rule: it maps a world whose tickets carry extra label names and one
without, and finds the page `decide` reads the same.

## Write guards

Each of these decides whether a GitHub call writes. They are kept
separate on purpose; whether any merge is the owner's (T4). Where each
sits against the ports is in `docs/specs/2026-11-22-ports.md`, "The write
guards".

- the dispatcher's read guard, `gh_reads` in
  `console/dispatch/src/read/run.rs`, inside the poll;
- the read-only host, `TEHAS_READ_ONLY` (`console/core/src/read_only.rs`),
  asked by the console's shim and by git pushes;
- the console's gh shim (`host/shim/gh`, with the adapter's
  `console/github/src/gh_shim.rs` and `gh_writes.rs`), under every host
  `gh` call;
- the sandbox's gh shim (`host/sandbox/gh-shim`), in a cycle's container;
- cycle's relay (`console/cycle/src/relay.rs`), between the container and
  the host.

## Crate graph

From `cargo metadata`, inner crates first. Tests' own dependencies are in
the last column. `console/xtask/tests/crate_graph.rs` holds this table to
the workspace and prints it as it should be when they differ, so a change
of a manifest changes the table in the same commit.

| Crate | Depends on | Its tests also use |
| --- | --- | --- |
| tehas-describe | nothing of the workspace | |
| tehas-ports | nothing of the workspace | |
| tehas-wiki-render | nothing of the workspace | tehas-core |
| tehas-adapter-api | tehas-ports | |
| tehas-core | tehas-ports | attach |
| tehas-wiki-collect | tehas-wiki-render | tehas-core |
| attach | tehas-core | tehas-core |
| tehas-plugin-api | tehas-core, tehas-ports | tehas-core |
| analytics | tehas-core | tehas-core, tehas-mcp |
| store | tehas-core, tehas-ports | |
| tehas-front | tehas-core | |
| tehas-github | attach, tehas-core, tehas-ports | tehas-core |
| tehas-host-feed | tehas-core | tehas-core |
| tehas-items | attach, tehas-core | |
| tehas-mesh-feed | tehas-core | |
| tehas-operator | tehas-core, tehas-plugin-api | tehas-core, tehas-plugin-api |
| tehas-cycle | attach, tehas-adapter-api, tehas-core, tehas-github, tehas-ports | tehas-core |
| tehas-dispatch | attach, tehas-adapter-api, tehas-core, tehas-github, tehas-ports | tehas-core |
| tehas-mcp | tehas-adapter-api, tehas-core, tehas-github, tehas-ports | tehas-core |
| tehas-ops | store, tehas-adapter-api, tehas-core, tehas-cycle, tehas-ports | tehas-adapter-api, tehas-core, tehas-dispatch |
| tehas-plugin | tehas-core, tehas-ops, tehas-ports | tehas-adapter-api |
| tehas-xtask | tehas-adapter-api, tehas-core, tehas-github, tehas-ops, tehas-ports | |
| console | attach, store, tehas-core, tehas-cycle, tehas-github, tehas-ops, tehas-ports | tehas-core, tehas-dispatch, tehas-mcp, tehas-ops, tehas-ports |
| tehas-plugin-gate | tehas-adapter-api, tehas-core, tehas-github, tehas-ops, tehas-plugin, tehas-ports | |
| tehas-adapter | tehas-adapter-api, tehas-core, tehas-ports | |

The same test checks the direction (R8). Each crate has a layer, inner
to outer as the rows are grouped above, and a normal edge points to an
earlier layer. A pure crate, today tehas-ports alone, takes outside
crates only from serde, serde_json, regex and sha2; the `ports-deps`
check holds tehas-ports to serde alone. Only a program, a crate with a bin target, depends on
tehas-github, for its wiring. A dev edge is held to the table, not to
the layers: core's tests read links by attach's rule, which the issue
feed takes as a parameter.

core is not pure yet: it mixes the rules with effects (`sandbox.rs`,
`access.rs`, `call.rs`, `retry.rs`) and uses libc. T6 splits it, and
each step changes this table, the layers and the test together.

## Kept for the 2.1 plugins

Some crates have no caller in 2.0 on purpose. They hold the plumbing of the
features 2.0 took out of core (T14, T16), kept for the 2.1 plugins that bring
those features back
(`docs/specs/2026-11-22-plugin-lab.md`,
`docs/specs/2026-11-22-plugin-surfaces-2.1.md`). A dead-code pass of 2.0.x
leaves them alone.

| Crate | Kept for |
| --- | --- |
| `console/items` | the lab plugin's issue feed and page writer |
| `console/attach` | the `files:` grant and the plugin mode of attachments; 2.0's cycles use it too |
| `console/describe` | the `given` plugin's image descriptions |
| `console/wiki-collect` | the `history:` grant's raw sources |
| `console/wiki-render` | the `wiki` plugin's check, render and keep rules |
| `console/mesh-feed` | the host-made `feed:mesh` |
| `console/host-feed` | the host-made `feed:host` |

A kept read may also sit inside a live crate. `console/core/src/issue_feed.rs`
holds `tickets`, `texts` and `WHO`: the reading of an issue the lab plugin's
`issues:` grant needs (the plugin-lab spec, "Kept in T14"). Nothing in core
calls them yet, and a dead-code pass of 2.0.x leaves them alone.

`console/xtask/tests/kept_for_plugins.rs` fails when one of them leaves the
workspace or loses its tests, and when this table does not name it. A crate
leaves the list only with the plugin specification change that drops its
use. core's `outside.rs`, the rules of an outside page for the `frame`
surface, is kept too, but it is live: `tehas host-message` calls it.

## Grouping (R5)

The plan's reading, to be checked by the grades: the store, mcp, attach
and analytics are deep. core, ops, dispatch, cycle and
the console are grouped in places by the order the old bash ran, not by
what they know. The `public-items` report lists the widest files (3553
public items in all: core 1027, ops 411, cycle 385, store 299, the
console 255, dispatch 212).

## Tests that pin GitHub (R7)

The shell tests stub `gh` with `t_stub gh` (84 uses in `test/`), and several Rust tests assert
`gh` argument lists. T1 moves them onto the ports' fakes, keeping the
answers, crate by crate before the calls move.

## Contract

What 1.x froze is `host/docs/contract.md` with the `api/` files
(the surface list, `surface-2.0.txt` since T9, `commands.txt`,
`features.txt`, the schemas and samples) and `api/renames-1.0.tsv`. This work changes it only where the
refactoring needs to, each change named in its pull request, added beside
the old term and removed at T9, and agreed with the owner first.

| Part | Where frozen | Expected to change in 2.0 |
| --- | --- | --- |
| Commands and flags | `api/commands.txt`, `surface-2.0.txt`; frozen since v1.0.0-beta.1 | `tehas github check` and `tehas github writes` name a supplier; to be named for the ports |
| Exit statuses | contract, "Exit statuses"; since v1.0.0-beta.1 | no |
| Settings | contract, "Settings and the knob rule"; `api/settings-rules.json`; since v1.0.0-beta.1 | settings that choose the adapters; the release repository at the rename (T10) |
| Labels | `host/labels.tsv`; since v1.0.0-beta.1 | the contract names the act (approve, block, plan, refine); labels become the GitHub adapter's answer |
| The factory API | `api/api.schema.json`, `status.schema.json` and the other schemas; since v1.0.0-beta.1, each later name added in the release `tehas api` lists it under | fields that name GitHub's shapes, where the ports rename them |
| The plugin API | `api/plugin-*.schema.json`, the grants; not frozen until the feature ships | written into the 2.0 contract as it stands; events (`hook:<when>:<event>`) added (T11) |
| Events | none yet | new: the event names and schemas (T11) |

## Departures and floors

A count that stays above 0 at the end of the work is written here with
its reason, as a floor; a departure from a should rule (R5) likewise.

| Check | Floor | Where | Reason |
| --- | --- | --- | --- |
| gh-argv, tests-stub-gh | 1 each | `console/tests/top_snapshot.rs` | the short name "gh" of a process in a fixture of /proc (`"name":"gh"`, #2859), which tehas top shows. Nothing runs gh. A pattern that skipped it would be fragile and allowing the file would hide a later gh call there, so it stays counted as a floor |
| gh-argv, tests-stub-gh | 3 and 2 | gh-argv: `console/ops/src/pins/tools.rs` 1 and `console/ops/src/pins/tests.rs` 2; tests-stub-gh: `console/ops/src/pins/tests.rs` 2 | the pinned tool named "gh" in the release's list of pinned tools (`host/versions.env`) and its tests (ports spec, Decided 71). Nothing runs gh there; the name is the tool's |
| adapter-link-rule | 1 | `console/github/Cargo.toml`, its `attach` line | the link rule of GitHub's store stays in `console/attach/src/link.rs`, written once, and the adapter takes it from there for `Blueprints::attachments` and `attachments_in` (the tehas lead's ruling for the alpha, 2026-11-24; ports spec, T4.8). dispatch (`text.rs`), items (`store.rs`), cycle (`gives.rs`) and the console (`src/attach.rs`) read the rule as well and may not name the adapter; core reads it only in its tests, since `issue_feed::refs` takes the links as a parameter. Stands for 2.0, the owner's A3 answer to OD 17 (2026-11-25): the one match is the adapter's `attach` line, its only way to the rule written once, and it stays while those four read the rule from `attach`. The way to 0 is #3335 (2.1): the readers move behind the ports, then the GitHub part of `link.rs` moves into the adapter and the row goes |
| home-layout | 16, in the bash and the units | `install.sh` 12, `host/systemd/` 4 | T8's freeze, below |
| gh-argv | 3, in the bash | `lib/github-app.sh` 1, `host/sandbox/gh-shim` 1, `scripts/tag-release.sh` 1 | T8's freeze, below |
| github-rest | 4, in the bash | `host/sandbox/gh-shim` 4 | T8's freeze, below |
| tests-stub-gh | 71, in the shell tests that stay shell (83 at the freeze) | 17 files of `test/` | T8's freeze, below |
| untyped-signatures, untyped-fields | 131 and 2 | four causes, file by file | T7's floors, below |
| untyped-signatures, untyped-fields | 770 and 19, rc.1 floors (frozen, may only fall); 955 and 21 at alpha.1; planned for 2.1 (#3773) | the rest, per crate | T7's rc.1 floor, below |
| github-rest, gh-argv | 406 and 119, rc.1 floors (frozen, may only fall); 713 and 193 at alpha.1; planned for 2.1 (#3774) | the rest, per area | T4's rc.1 floors, below |
| T4.6 step 6 and D4 (no check counts it) | the poll's reads, and the resilience parts no program wires | `console/dispatch/src/read/github.rs`, `read/build.rs`'s `Sources`; the ports' `Watch`, `Ledger`, `Notices` | a written departure since alpha.1, planned for 2.1 (#3772), T4's rc.1 floors below |
| label-words, home-layout, raw-statuses, tests-stub-gh | 1093, 19, 179 and 73, rc.1 floors (frozen, may only fall); 1467, 20, 198 and 131 at alpha.1; planned for 2.1 (#3768 for label-words and home-layout, #3774 for raw-statuses and the Rust tests, #2597 for the 4 shell test lines outside T8's floor) | the rest, per area | rc.1 floors, below |
| github-rest, gh-argv, label-words, untyped-signatures | 26, 2, 4 and 16 | `console/src/tickets.rs` 30 and `console/src/epics.rs` 18 | the reads of `tehas tickets` and `tehas epics`, which the two commands still build for themselves: the GraphQL pages, fields and cursors (19 and 7), the one `gh` run each (`tickets.rs` line 97, `epics.rs` line 92), the word `"epic"` (the `EPIC_LABEL` constant, `epics.rs` line 194, and three test nodes), and the readers and test builders that take `serde_json::Value` (8 each). Cause: reads the tickets port does not answer yet, it has no open-epics or changed-since read (the B52 plan's finding). A written floor for 2.0 (the trio PM's ruling, 2026-11-27); falls with #3440, the owner's line (open, milestone 2.1), which moves the two commands onto the ports' reads. Until then the tests of #3441, `the_files_keep_their_bytes` and `the_file_keeps_its_bytes`, pin the bytes of the two files, so the move changes none. A count here may only fall: a match added to these two files is a rise |
| github-rest | 24, in the MCP answers | `console/mcp/src/tools.rs` 8, `console/mcp/src/tickets.rs` 4, `console/mcp/tests/tools.rs` 7, `console/mcp/tests/tickets.rs` 5 | tehas's own `createdAt` and `updatedAt` in the answers of `factory_issues`, `factory_endings`, `factory_console`, `factory_ticket` and `factory_tickets`, and in the ticket files those answers are read from. The MCP tools' answers are public (`host/docs/contract.md`, "Public", and `host/docs/mcp-server.md`), so the names are frozen for 2.0. All twenty appear in `api/surface-2.0.txt`: the table's fifteen and the five served separately in `console/mcp/src/rpc.rs`, whose entries the surface guard reads from `tickets::entries` and `git::entries_in`. The five carry no output schema, so their lines stop after the arguments: a written departure, until they get one. They copy GitHub's names, but no GitHub call is made there. Counted, not allowed, so a GitHub read added to these files is a rise. A count here may only fall |
| github-rest | 22, in the live files | `console/src/queue.rs` 4, `console/store/src/live.rs` 2, `console/store/src/live_tests.rs` 8, `console/src/snapshot.rs` 1, `console/tests/status.rs` 2, `console/tests/top/mod.rs` 2, `console/mcp/tests/sessions.rs` 2, `console/mcp/tests/logs.rs` 1 | the `createdAt` and `updatedAt` of the lists of `live/status.json` (`host/docs/tools-health.md`) and the `updatedAt` of the cycles of `live/running.json`, which tehas writes and the MCP answers above pass on unchanged. The files under `live/` are internal (`host/docs/contract.md`), but a rename here would rename the frozen answers, so they stay with them for 2.0. Counted, not allowed: `queue.rs` and `status.rs` hold other matches, which stay T4's. The two of `status.rs` are its tests' asserts of the keys and the value of the completed items of `live/status.json`; the file's other `createdAt` and `updatedAt` lines, which answered the snapshot's read as GitHub gave it, moved to the answer templates of `tests/fixtures/` on the fixture fold of 2026-12-01. A count here may only fall |
| github-rest | 7, in the front pages | `host/fun/factory/tehas-factory-issues.model.js` 5, `host/fun/factory/tehas-factory-console.model.js` 1, `host/fun/console-tabs.js` 1 | the pages read the `updatedAt` of `live/status.json` and `live/running.json`, and the `closedAt` of the completed list of `live/status.json`, the keys of the files of the row above. 7 is what `scripts/architecture.py` counts in `host/fun` on 2026-12-01; the row said 6, missing the issues model's `closedAt`. Counted, not allowed. A count here may only fall |
| tests-stub-gh | 15, allowed by name | `console/store/tests/fixtures/store-v0.30.0.sql`, `store-v0.30.1.sql`, `store-v0.30.2.sql`, `store-v0.31.0.sql` and `store-v0.32.0.sql` 2 each; `console/core/tests/drafts/tehas-1015.drafted.md` and `tehas-1015.person.md` 2 each; `console/mcp/tests/fixtures/logs/dispatch.log` 1 | test data that keeps an old or a real shape because the test reads that shape: the `actions` rows (`{"gh":[...]}`) of a store made by tehas v0.30 to v0.32, which `console/store/src/schema_tests.rs` gives to the migrate to prove the refusal of a store that old (2.0 updates only from the v1.4 store); the drafts of tehas#1015 as the planner and a person posted them, which `console/core/tests/real_drafts.rs` reads; a gh error line in the sample log the MCP log tools read and mask. Nothing runs gh there. Allowed by name in `.tehas/architecture.toml`, each file with what it covers, so the count fell by 15 (184 to 169). A new fixture is not allowed by this row |
| git-argv, docker-argv, systemd-calls | 230, 271 and 198 | the counted files, per area | measured floors, TF-B56b: nothing may add a direct git, docker or systemctl call; unit files and the one slice unit line that runs one command are not counted. The patterns were widened before landing (the PM's ruling of 2026-11-30) and are frozen from then on. The split by owner is 2.1 work (#3643). Below, "The commands that run outside the ports" |
| Actor of the stop handle | a written departure, no check counts it | `console/ops/src/stop.rs`, the handle `stop::main` is given | T4.10 (#2987) made `tehas stop` read and take off the running mark through the tickets port. The handle is the gh on `PATH`, never the site's actor choice: `path_tickets` (`console/src/commands.rs` line 487) makes it through `wiring::tickets` (`console/src/main.rs` line 415). On a host that sourced `host/env.sh` that gh is the GitHub App shim, so the handle writes as the factory's App: it fails with no App, and under `TEHAS_READ_ONLY=1` it does nothing yet reports success (known issue #3653). A shell that never sourced `env.sh` uses the person's own gh. R2 would have it take `Actor::Operator` (`console/ports/src/account.rs` line 105) from the site's actors; this is a written departure from that; it ends when stop takes its handle from the site's actors (#3652, milestone 2.1) |
| std4 §7, the property tests of a release candidate and a final | a written departure, no check counts it | `.github/workflows/release-gate.yml`, `scripts/tag-release.sh` and `console/xtask/src/tag.rs` | std4 tags a release candidate and a final only on a gate run on that exact commit in which every Kani proof passed and every property test passed at its larger number. The property tests half is not met: since #4356 the five page models of `host/fun/factory` have property tests, each with its larger number written beside it, but the gate does not yet run them at that number and the tag task asks for none. The proofs half is not met either, the row below. Met by #4357 (milestone 2.1) |
| std4 §7, the proofs of a release candidate and a final | a written departure, no check counts it | `.github/workflows/release-gate.yml`, its `proofs` job; `console/xtask/src/tag.rs`, its `--local-gate` and `--no-verify`; `scripts/tag-release.sh`, which documents both | std4 says that no option of the tagging tool skips the proofs for a release candidate or a final, a local gate included, and that the proofs run last: in the release gate the proofs jobs depend on every other job. Neither holds. The tag task asks the release gate for a run with proofs for every release but an alpha or a beta (`needs_proofs`), but `--local-gate` runs only `scripts/verify.sh`, which runs no Kani proof, and `--no-verify` runs no gate at all, so either tags a release candidate or a final with no proofs. The `proofs` job of the release gate has no `needs`, so it starts alongside `gate` and `names` instead of after them. Both stood under v3 for a final as well, with no departure written. Met by #4358 (milestone 2.1) |
| std4 §7, decisions with weight in proved Rust (a should rule) | a written departure, no check counts it | `console/core/src/credit.rs`, `console/core/src/accounts.rs`, `console/plugin-api/src/grant.rs`, and the rest of the decisions not surveyed yet | where the decisions live holds: the pages decide nothing of weight, their models shape what a page shows, and the permissions, transitions and limits are decided in Rust. The proofs do not: Kani proofs stand in five modules only (`console/core/src/grant.rs`, `slice.rs` and `retry.rs`, `console/attach/src/unpack.rs` and `zip.rs`). Proved first: the credit of an approval (`credit.rs`, `judge`), the accounts that may authorise work (`accounts.rs`, `vouch`) and what a plugin's run may reach (`plugin-api/src/grant.rs`); then the store's transitions and the limits, each proved or written down with its reason. Met by #4359 (milestone 2.2) |
| Value forms of the upstream settings, written three times | a written departure, no check counts it | `console/core/src/settings/rules.rs` (the `upstream`, `spki-pins` and `path` rules), `bootstrap.sh` (its plugin part) and `host/release/install` | the four settings of an upstream (`TEHAS_ADAPTER_UPSTREAM`, `_SPKI`, `_CERT`, `_CERT_KEY`) are held to their forms by the Rust settings rules when tehas loads, and again by `bootstrap.sh` and the release installer, which take the same values as options. The two scripts run as root before tehas is built or downloaded on the host, so they cannot ask the Rust rules, and a value they let through would be written into the adapter host's unit and then stop every load with 78. So the forms are written once in each, with the same reasons. install.sh compares the unit's four lines with the instance's settings as text and holds no forms. A shared table of good and bad values run against all three would hold them equal (2.1.1) |

### The bash that stays (T8)

The owner, 2026-11-23: T8 does not rewrite the bash that is left. It is
frozen at its count of that day, as a written floor. A count here may
only fall. A pull request that adds a match in bash takes out as many,
and the one that takes a match out lowers the number here and the
check's `max`. The numbers are ceilings measured on 9a6e173df, which
holds #2981, by `scripts/architecture.py`'s count over the files named.
#2981 was the one small change that could lower a count: `install.sh`
now writes each path under `state/` once.

What is still bash, and why it stays bash in 2.0:

| Piece | What it still owns | Why it stays bash |
| --- | --- | --- |
| `install.sh` | the copies into the home, the build of the programs, the update lock and the dispatcher's lock, the first `state/` | it is what builds and installs the programs, so it runs where none is installed yet; it builds a console first and asks it for the settings, the waits and the steps, but no console verb prints a path of the home |
| `bootstrap.sh` | the tools of a fresh host at the versions of `host/versions.env` | a fresh host has no Rust toolchain and no program of ours until it has run |
| the units, `host/systemd/` | when and as whom the programs run | systemd reads them; a unit is given a path, it cannot ask a program for one |
| `lib/config.sh`, `lib/paths.sh`, `host/env.sh` | loading the instance's settings and the tool PATH into a login shell and a unit | a shell's environment is set by sourcing; the settings' names and rules are core's, which `lib/config.sh` asks through the console |
| `lib/github-app.sh`, `host/shim/gh` | a login shell acting as the GitHub App | environment and PATH of the shell, and a `gh` on PATH; the token is made in Rust |
| `bin/`, `libexec/` | finding the console and running it | 24 and 55 lines that exec the console; `libexec/setup` builds one where a new host has none |
| `host/sandbox/gh-shim`, `host/sandbox/build.sh` | the `gh` of a cycle's container, the image build | the shim is the sandbox's security shim and runs in an image with no program of ours; one of the write guards above |
| `scripts/` | the gate and the release | they run in a checkout and in CI, before anything is built |

The lines of `bin/`, `lib/` and `libexec/` have their own ceiling,
`scripts/bash-lines.max`: 186, and 186 measured. The shell of `test/` has
its ceiling in `scripts/test-lines.max`, and the gate holds the count to
the file.

The checks that read bash, and what each still counts there:

| Check | Frozen | Fork value of the whole check | What the matches are |
| --- | --- | --- | --- |
| label-words | 0 | 1878 | none in bash or the units |
| home-layout | 16 | 1356 | `install.sh` 12: ten paths under the home it writes once each (the state directory, `state/tehas.db`, `state/backup`, `state/dispatch.lock`, `state/update.lock`, `state/sandbox.Dockerfile.sha256`, `state/first-install`, `state/cycles` in a note, `state/index.json`, and `live` on the line that makes the home's directories) and two comments (lines 97 and 140). The units 4: `tehas-dispatch.path` and `tehas-dispatch.service` name `state/dispatch.again`, `tehas-mcp-fetch.socket` names `run/mcp-fetch/fetch.sock`, and `tehas-cycle@.service` line 9 is a comment |
| gh-argv | 3 | 408 | `lib/github-app.sh` line 19, the credential helper string git is given, which names the console's shim. Two comments: `host/sandbox/gh-shim` line 33 and `scripts/tag-release.sh` line 68 |
| github-rest | 4 | 857 | `host/sandbox/gh-shim`: lines 43, 50 and 57 read whether a `gh api graphql` call is a mutation, to refuse a write on a read-only host. Line 33 is a comment |
| tests-stub-gh | 71 | 405 | the shell tests that ports spec T4.12 and the tests-stub-gh row of its Done keep as written floors: `github_app_test.sh` 21 (22 at the freeze, 1 fewer with #3580), `gh_fail_test.sh` 21 (the test of `t_gh_fail` in `test/lib.sh`), the six `shim_writes_*` files 16, `tag_release_test.sh` 2 (6 at the freeze), `install_first_test.sh` 4, and 1 each in `sandbox_argv_test.sh` (rule 4), `gh_shim_test.sh`, `bootstrap_lib.sh`, `bootstrap_test.sh`, `install_lib.sh`, `setup_test.sh` and `config_defaults_test.sh`. The spec names `install_fresh_test.sh` and `config_test.sh`; their cases are in `install_first_test.sh` and `config_defaults_test.sh` now, and `bootstrap_test.sh`'s 2 are split with `bootstrap_lib.sh`. `init_product_test.sh`'s 7 left with #3762, which made it a Rust test. 83 at the freeze, 79 at alpha.1, 71 now |

Six of the 23 matches outside the tests are comments, on five lines
(`host/sandbox/gh-shim` line 33 counts in two checks). They count
because those checks skip lines that start `//`, the Rust comment, and
not `#`. They are left as they are: rewording a comment to miss a pattern
fixes nothing.

Why the rest stays. `install.sh` has a console by the time it writes to
the home, and could ask `Home` for these ten paths if a console verb
printed them. None does. Adding one is new Rust and a new command in the
contract (`api/commands.txt`), not a small change to the bash, and the
owner's freeze leaves it out of 2.0. The units need real paths: systemd
cannot ask. The credential helper is a string git reads from the environment of a
login shell. The gh shim of the sandbox must read `gh`'s arguments to
decide whether a call writes. The 71 matches in shell tests are those whose point
is the bash, as the ports spec keeps them: the shims, the container's
argument lists (rule 4), the App's shell side, the harness's own gh
failure, install, bootstrap and setup, the settings library
and the release script.

Not in this floor. The other 4 matches of tests-stub-gh in 3 files of
`test/`, `update_test.sh` among them, stub `gh` for a behaviour of Rust
code: ports spec T4.12 moves them into Rust over the fake, with the
crate they test, and the plan's T15 ports the shell tests to Rust. Its 36
matches in data files of Rust tests are not bash. Dispatch's JSON
fixtures 21 give way to builders at T4.6. The store's 1.x SQL fixtures
10, core's text samples 4 and mcp's log sample 1 are written floors of T4
(ports spec T4.4, T4.8 and T4.11, and its Done). home-layout's matches in
the Rust test files of cycle (70) and of the console (8, and 1 in
`console/src/wake.rs`) are T5's, whose Done is home-layout at 0 outside
`Home`: cycle's are 64 shell stubs of the runner writing its notes under
`state/cycles`, 3 expected values and 3 files a test checks are not made;
the console's are 5 shell stubs in its update tests (`tests/update.rs` 2,
`update/mod.rs` 2, `update_checkout.rs` 1) and 4 paths a test holds to
check against, `wake.rs` line 89 an expected path.

### The commands that run outside the ports (git, Docker, systemd)

TF-B56b, the trio PM's ruling of 2026-11-30. git, Docker and systemd are
the three outside systems tehas calls directly that are not a supplier
behind a port on purpose: git drives tehas's own local repositories, the
repository being tehas's workspace and not someone's API (the code host
port answers the code host, not the local object store); Docker is tehas's
own sandbox, its container arguments made once in
`console/core/src/sandbox.rs` and pinned by rule 4; systemd is the host's
service manager, whose units `install.sh` installs. The three rows of
`.tehas/architecture.toml` (R2, siblings of gh-argv) are measured floors: a new
direct call of git, docker or systemctl anywhere in the counted files is
a rise. The patterns were widened before landing, the PM's ruling of
2026-11-30: a ratchet that misses calls is a false floor. The git row
also matches `-C <dir>` before the verb, the docker row also matches
`image`, `container` and `compose` after the program. From then on the
patterns are frozen; the rest of the gaps are #3643's. The split by
owner, an `allowed` entry naming what each owner owns, is 2.1 work
(#3643); until then every match counts, tests and fakes included.

The count per row is what the check itself counts now, and its `max` in
`.tehas/architecture.toml`. Its why there holds the per-area figures of the
landing head, and the survey of 2026-11-30 every match's file:line.
docker-argv was 414 on the landing head. It fell to 407 with #3639,
whose dev tests name the program only through the harness's
`DOCKER_BIN` constant:

| Row | Count | Main owners |
| --- | --- | --- |
| git-argv | 230 | the cycle's finish and conflict modules, the ops' update and checkout modules, core's depth and install, the xtask's tag task, the sandboxes' build scripts, `install.sh` and `bootstrap.sh` |
| docker-argv | 271 | core's sandbox, the sandbox image build (`host/sandbox/build.sh`), the disk figures' reads, install.sh's image steps; the rest are stub words and not-called assertions in tests |
| systemd-calls | 198 | `install.sh`, which installs the units, the host control commands, dispatch's snapshot of `systemctl show`, and the ports' fake and test stubs that name the program without running it |

Unit files are not counted: the rows read the files that run commands,
so a unit's comment line naming docker does not count either.
The one unit line that runs a command,
`host/slice/tehas-slice-reload.service`'s
`ExecStart=/usr/bin/systemctl daemon-reload`, stays out as a unit line
and runs no other command (the PM's ruling of the same day).

### Typed seams that stay untyped (T7)

The lead, 2026-11-24: what is untyped by nature stays, as a
written floor; everything else is typed in T7's series. A count here may
only fall: a pull request that adds a match to one of these files says
which cause it is of, or types it. Measured on bc3bf1fe3 by
`scripts/architecture.py`'s count, function by function.

| Cause | untyped-signatures | untyped-fields | Where |
| --- | --- | --- | --- |
| A JSON Schema is a JSON document, and a check of any JSON against one walks the JSON | 81 | 1 | the MCP tools' input and output schemas: `console/mcp/src/tools.rs` 23 (`prop` to `stats_schema`, `build_entries`, `list_scoped`, `entries`, `spec_of`, `spec_of_keys`), `sessions.rs` 16 (the schema builders, `tools`, `spec`, `spec_of`, `issue_spec`), `outcomes_schema.rs` 9, `logs.rs` 4 (`described`, `tool`, `arr`, `search_tool`), `disk.rs` 2 (`tool`, `spec`), `decisions.rs`, `events.rs`, `park.rs` 1 each (`tool`); the checkers: `console/mcp/src/conform.rs` 5, `console/core/src/plugin/params.rs` 8 (a tool's parameters against its schema, and its tests' samples: checking any JSON against a schema walks the JSON, and `params::rules` walks the schema at read while `params::check` holds each tool call to it; the MCP server no longer serves it, as its plugin calls went with #3312), `schema.rs` 3 (the api/ schemas the tests hold the files to); the eight test helpers of `console/core/src/plugin/manifest.rs` (TF-B06, 2026-11-26), which build the manifest documents a plugin's author writes and hand them to `read` as bytes: the wire itself is typed by the serde structs of that file, one per closed object as the schema's field table holds them, and the rules take their `Field`s, so the reader of a manifest says no `Value` in any signature; what stays untyped in the manifest is a tool's own schema, `Tool::params`; the figures and the named functions are those of bc3bf1fe3, the commit the sentence above the table names as the measurement |
| A body passed through whole, checked against its shape, not read | 0 | 0 | none left since #3312: the model endpoint of a plugin run (`console/plugin/src/model.rs` 12 and its tests 11) went with the 1.x run path, and the arguments and the answer of a plugin's tool (`console/mcp/src/plugins.rs` 3, `call`, `answered`, `exchange`) with the MCP server's plugin calls |
| pi's `models.json`, which tehas edits in place and must keep every key it does not own | 16 | 1 | `console/core/src/models.rs` 4 and `ModelFile::json`, `console/ops/src/update/pi.rs` 6, `console/ops/src/setup.rs` 3, `console/ops/src/update/findings.rs` 1, `console/src/product.rs` 2 |
| A contract test that walks any answer against its schema or lists its keys | 14 | 0 | `console/mcp/tests/tools.rs` 6 (`paths`, `key_paths`, `schema_paths`, `spec_paths`, `schema_of`, `described`), `sessions.rs` 5, `park.rs` 1 (`schema_paths`), `common.rs` 1 (`conforms`), `console/analytics/tests/sessions_contract.rs` 1 (`json_type`) |

The sixteen of the plugin's manifest and its tool params stand as the
PM's ruling of 2026-11-30, with the trio PM's arguments of 2026-11-26
behind them, item by item. The trio PM, 2026-11-30: sixteen accepted by
name as written floors (order typed instead). By nature: no end; a
count here may only fall.

- `console/core/src/plugin/params.rs` 8: `rules` and `check` are the two
  entries. `rules` judges the schema a manifest brings: a plugin's
  author's JSON, whole and not yet known good. `check` holds a call's
  arguments to that schema: the caller's JSON, shaped by it. `walk` and
  `fits` are their descents: each reads a document it is about to
  refuse, and a typed read would refuse it before any of the words is
  made. `types` reads the `type` of any node, and `is_type` answers the
  seven types of JSON for a value. `find_doc` and `every_keyword` are
  the tests' own sample documents: the spec's tool, and every keyword at
  once.
- `console/core/src/plugin/manifest.rs` 8: `full` and `schema` read the
  samples under `api/`, `with`, `text_only` and `tooled` edit a sample
  into the document of a case, and `refusals`, `refusals_of_specs` and
  `refusals_of_docs` hand the document back to `read` as bytes and
  answer its refusal words. They build the manifest as a plugin's author
  writes it, broken on purpose: nulls where a list is expected, entries
  that are no object, keys that are missing. The reader's interface is
  bytes, and a test that could only hand it well-formed documents could
  not test the refusal of a wrongly shaped one. The wire of the reader
  is typed by the serde structs of that file, so what is left here is
  the tests' side of it, of the kind of the contract tests that walk any
  answer above.

Not in this floor: the rest of the files of the table. The MCP tools' answers
(`status`, `issues`, `console`, `stats`, the sessions' `list`, `one`,
`failures` and `issue`, `park`, `events`, `logs`), the listing of a
plugin's tools are typeable and are typed in T7's series. The JSON-RPC
frame of a request (`rpc::Frame`) and the answers' allowlists
(`spec::Spec`) are typed (#3505); a tool's arguments stay the client's
JSON inside `Args`, and an answer's `structuredContent` is any JSON
object by both revisions; so are the dispatcher's, the cycle's, the
console's, ops' and the store client's, as T3 to T5 leave them.

<a id="the-alpha1-floor"></a>

#### The rc.1 floor (frozen, may only fall)

The trio PM's ruling at alpha.1: T7 closes alpha.1 on written floors.
The open T7 pull requests land first, and what is still untyped is
written down here. There is no typing lane before the tag.

The PM's ruling of 2026-12-01: this floor stands as an rc.1 floor,
frozen, and may only fall, with its cause and its end below. At rc.1 it
was 770 and 19: untyped-signatures 917 less the floor above (131) and the
reads of `tehas tickets` and `tehas epics` (16), untyped-fields 21 less
the floor above (2). The table keeps its alpha.1 figures as history.

Cause: typing them is T7's remaining lane, which collides with the T4/T5
moves. End: T7's remaining lane, planned for 2.1 (#3773).

Measured on 491a63264, after #3201, #3215 and #3221 landed, and again
on ca27f5a18, with the alpha.1 floors below, by `scripts/architecture.py`'s own count
(`count()` with the checks' pattern, files and `allowed` from
`.tehas/architecture.toml`), per crate, with the floor above taken out file by
file. "The console" is `console/src` and `console/tests`.

| Area | untyped-signatures | untyped-fields |
| --- | --- | --- |
| dispatch | 313 | 9 |
| mcp | 137 (215, less 78 above) | 1 |
| cycle | 121 | 5 |
| the console | 115 (117, less 2 above) | 0 |
| core | 77 (110, less 33 above) | 1 (3, less 2 above) |
| ops | 60 (70, less 10 above) | 3 |
| store | 59 | 1 |
| attach | 36 | 1 |
| analytics | 22 (23, less 1 above) | 0 |
| plugin | 10 (33, less 23 above) | 0 |
| github | 4 | 0 |
| items | 1 | 0 |
| **alpha.1 floor** | **955** | **21** |
| the floor above | 147 | 2 |
| **the check's count** | **1102** | **23** |

The two parts add up to the check's count and its `max`: 955 and 147 is
1102, 21 and 2 is 23. A count here may only fall, as above.

#3201, #3215 and #3221, the T7 pull requests open at the ruling, have
landed, and the floor is measured after them: they took untyped-signatures
from 1124 to 1110, 12 in mcp and 2 in ops. untyped-fields did not move.
Since then T4's pull requests took it to 1102, none of it in the floor
above: core's `access.rs` 2, dispatch's `decide.rs` 2, ops' `shipped.rs`
4, the console's `tests/status.rs` 1, less dispatch's `dispatch_red.rs`
1 that came in.

<a id="alpha1-floors"></a>

### rc.1 floors (frozen, may only fall)

The trio PM's rulings at alpha.1: alpha.1 closes on written floors.
The plan's Done asks for every count in `.tehas/architecture.toml` at 0 or at a
floor written here. Each check whose count is above 0 and not yet
written down in full has its alpha.1 floor below, per area, with its
cause. End, for every row: the step that owns the check, planned for
2.1 (#3768). A count here may only fall.

The PM's ruling of 2026-12-01, by name: these floors stand as rc.1
floors, frozen, and may only fall, each with its cause below and its
2.1 issue (#3774, #3768, #3773, #3772, #2597). At rc.1 each was the
check's count less the other floors written in "Departures and floors":
github-rest 406, gh-argv 119, label-words 1093, home-layout 19,
raw-statuses 179 and tests-stub-gh 73. The tables below keep their
alpha.1 figures as history.

Measured on ca27f5a18 (the branch's tip 7a3f6d2bb merged), after the
riders it waited for had landed (the T4 adapter pull requests #3208,
#3216, #3234, #3233, #3261, T4.10b and #3254; the T5 stack #3237 to
#3239; T4.7's PR 7 (#3265); #3268, which took `core-inward` to 0), by
`scripts/architecture.py`'s own count (`count()` with the checks'
pattern, files and `allowed` from `.tehas/architecture.toml`), per file, then
per area, with the floors above taken out file by file. A floor of an
earlier step that is already written in full is not repeated: the
untyped floors (T7, above) and adapter-link-rule 1 (the table above).
The checks at 0 need none.

| Check | alpha.1 floor | Floors above | The check's count |
| --- | --- | --- | --- |
| github-rest | 713 | 4 | 717 |
| gh-argv | 193 | 7 | 200 |
| label-words | 1467 | 0 | 1467 |
| home-layout | 20 | 16 | 36 |
| raw-statuses | 198 | 0 | 198 |
| tests-stub-gh | 131 | 82 | 213 |

<a id="t4s-alpha1-floors"></a>

#### T4's rc.1 floors (frozen, may only fall)

`github-rest` and `gh-argv`, the counts of T4. T4's Done asks for
`github-rest` at 0 and `gh-argv` at 0 or at its written floor. What is
still written outside the GitHub adapter after T4's adapter pull
requests is written down here, per area, with its cause. End, for every
row: T4's remaining lane, planned for 2.1 (#3774).

"The console" is `console/src` and `console/tests`; "the front pages" is
`host/fun`, which `gh-argv` does not read.

| Area | github-rest | gh-argv |
| --- | --- | --- |
| the console | 207 | 30 (31, less 1 above) |
| dispatch | 187 | 91 |
| ops | 84 | 24 (27, less 3 above) |
| the front pages | 68 | not read |
| cycle | 63 | 29 |
| mcp | 37 | 4 |
| store | 32 | 7 |
| core | 20 | 4 |
| analytics | 8 | 0 |
| attach | 2 | 2 |
| items | 2 | 0 |
| front | 2 | 0 |
| xtask | 1 | 2 |
| **alpha.1 floor** | **713** | **193** |
| the floors above | 4 | 7 |
| **the check's count** | **717** | **200** |

After alpha.1, TF-B51 took the factory floor out of core: `github-rest`
is 655 (62 fewer): the front pages hold 7 of it (61 fewer:
`sample-issues.js` 52, `game-view.js` 8, `game-data.js` 1), and 1 went
with the console's hourly read of every issue for the floor's words
(`queue.rs`).

The two parts add up to each check's count and its `max`: 713 and 4 is
717, 193 and 7 is 200. The floors above are, for `github-rest`, the 4 of
`host/sandbox/gh-shim` (T8); for `gh-argv`, the /proc fixture of
`console/tests/top_snapshot.rs` (1), the pinned tool "gh" in
`console/ops/src/pins/` (3) and the bash of T8 (3).

The causes, per area:

- **The console.** Reads that no adapter pull request has moved yet:
  the queue's search, GraphQL counts and events (`queue.rs` 27 and 2;
  TF-B52's plan PR 16 moved the status snapshot's four reads onto the
  tickets port, so 15 and 0 are left, the snapshot's own `createdAt`,
  `updatedAt` and `closedAt` fields and their tests),
  `tehas tickets` and `tehas epics`' GraphQL (`tickets.rs` 19,
  `epics.rs` 7), the label ids (`labels.rs` 6), the notice's pull
  request, the preview's pull requests and verdict, the platform's
  release list, `tehas attach` and `tehas start`'s issue read. The
  console's own security shim, `gh_shim.rs` (18 and 7), which decided
  whether a gh call writes: the owner agreed to the merge (T4), and
  TF-B52's plan PR 14 moved it and `gh_writes.rs` into the adapter, so
  those counts are gone. tehas's own `--json` flag,
  kept until the end of T4 (Decided 72). And its tests that stub gh with
  GitHub's JSON, not yet on the ports' fakes (`status_summary.rs` 19,
  `status.rs` 12, `status_health.rs`, `status_analytics.rs`,
  `common/mod.rs`).
- **dispatch.** The queue page's GraphQL question and parse
  (`read/github.rs` 31, `read/build.rs` 19 and 9, `snapshot.rs` 8),
  refresh's mergeable and head reads (`refresh.rs` 18 and 5), the
  start's comments, reviews and collaborator permission
  (`apply/start.rs` 9), the plan's issue reads (`apply/plan.rs` 4), the
  questions' test data (`questions.rs` 21), and its tests that stub gh,
  not yet on the ports' fakes (`apply_tests.rs` 10 and 38,
  `dispatch/tests/`).
- **ops.** The App's installation token and the shipped search
  (`github.rs` 4, `shipped.rs` 0 since #3654), the pinned tools' release reads
  (`pins/tools.rs` 2), setup, tidy and ids, and `forge.rs`' finding of
  the gh program and its shim (0 in `gh-argv` since #3654). Two written floors,
  counted inside github-rest as written floors, not `allowed` in
  `.tehas/architecture.toml` (the trio PM's ruling of 2026-11-30, on #3654): `health.rs`'s 24 are tehas's own
  cycle-state keys, all `updatedAt` (4 in the code, 20 in the test
  fixtures) in the sort and project entries, tehas's own state words
  shared with the cycle-runtime writers, which beta.3 changes; the joint rename is #3657 (milestone 2.0) and the
  count falls with it. And 18 of ops's 27 `--json` matches are tehas's
  own flags of `tehas limit/drain/pause` in `holds.rs` (9) and
  `tehas plugin` in `plugin.rs` (9): tehas's own CLI flags, not
  GitHub's words, and renaming a user-facing flag is wrong. The other
  9 are `host_message.rs` 4, `freeze.rs` 2, `disk.rs` 1,
  `settings.rs` 1 and `tidy.rs` 1, the last gh's own flag.
  `tehas update`'s release list and download have moved onto the code
  host (#3233 and T4.10b).
- **The front pages.** GitHub's field names (`createdAt`, `updatedAt`,
  `closedAt` and the rest) in the pages that draw the queue's JSON,
  which copies GitHub's names unchanged: the factory's issues model 5,
  the console model 1 and `console-tabs.js` 1. `sample-issues.js` 52,
  `game-view.js` 8 and `game-data.js` 1 went with the factory floor
  (TF-B51). They go when T4 or T7 renames those names or gives them one
  owner.
- **cycle.** The cycle's own issue, pull request and hook reads
  (`apply.rs`, `gives.rs`, `hook.rs`, `start.rs`, `supervise.rs`), the
  report's reads of the pull request's `createdAt` and `isDraft`
  (`report.rs` 13), the gh program its runners start, and its tests not
  yet on the ports' fakes.
- **mcp.** The MCP tools' answers keep GitHub's field names
  (`createdAt`, `updatedAt`, `closedAt`, `mergedAt`) in `tickets.rs` and
  `tools.rs`, as the queue does; `gh-argv`'s 4 are gh's error lines the
  events tool reads, in its tests.
- **store.** tehas's own `--json` flag (22, most of them in tests), the
  `updatedAt` key of its live rows, and the poll's `gh` call count.
- **core.** gh's error texts in the fault classifiers' tests
  (`end_fault.rs`, `call.rs`), api.github.com in the egress list, the
  issue feed and `issue_pull.rs`' `headRefName` (9, most in tests), and
  in `gh-argv` the sandbox's credential helper and the token prefix
  check. The journal's call of gh went in #3265.
- **The rest.** analytics' 8 are tehas's own `--json`, most of them in
  its tests; attach's issue link and issue read; items' `updatedAt` key;
  front's tests' `--json`; xtask's release gate run list in `tag.rs`
  (the floor T4.11 left with `scripts/tag-release.sh`) and the gh it
  hands the adapter as the operator's runner.

At the rc, the `createdAt` and `updatedAt` that the mcp and front pages
causes above name, and the keys of the live files they pass on, are not
renamed: they are a written floor for 2.0, 53 of `github-rest`'s count
(the table under "Departures and floors").

#### T4.6 step 6 and D4: a written departure

No check counts these; they are written here as a departure since alpha.1
(the trio PM's ruling). T4.6 step 6 and D4 at alpha.1: the poll's reads
still go through gh (`console/dispatch/src/read/github.rs`, which
`read/build.rs` asks for the queue with the gh calls of `read/run.rs`'s
`Calls`); `Sources` holds no port handles (its fields are the home, the
calls, systemctl, the time, the models and the endpoint); nothing calls
`open_work` but the dispatcher's own tests in `read/board.rs` and the
adapter that answers it; no program wires `Watch`, `Ledger` or
`NoticeLog` (`Watch` and `NoticeLog` are the ports' fakes, core's
`FileLedger` is made only in its own tests, and no program implements
`Notices`), and `health::next` is used only in the fakes. Cause: step 6
and D4 are days of work after the T4 adapter pull requests. End:
planned for 2.1 (#3772). So the resilience test covers the parts on the ports only, at
alpha.1.

#### label-words

T2 gave the state words their owners: the GitHub adapter's table,
checked against `host/labels.tsv`, and the acts of the tickets port.
What is left names a label or marker by its word outside them: 1467,
most of them in tests. `tehas:ready` alone is about 430, then
`tehas:plan`, `tehas:running`, `tehas:question` and
`needs-human-attention`.

| Area | label-words |
| --- | --- |
| dispatch | 849 |
| the console | 153 |
| core | 145 |
| ops | 115 |
| cycle | 97 |
| store | 61 |
| mcp | 21 |
| the front pages | 21 |
| analytics | 4 |
| plugin | 1 |
| **alpha.1 floor** | **1467** |

After alpha.1, TF-B51 took the factory floor out of core: `label-words`
is 1446 (21 fewer): the front pages hold 2 of it (19 fewer), and 2 went
with the console's read for the floor's words (`queue.rs` 1) and its status
test (`console/tests/status.rs` 1).

Cause: the dispatcher's decide still reads the queue page by label names
(`decide.rs` 73, `decide/flow.rs` 26, `decide/plan.rs` 19,
`decide/retry.rs` 35, `decide/clean.rs` 16, `pins.rs` 50,
`read/github.rs` 48, `read/build.rs` 22), and its tests build that page
from the names (`apply_tests.rs` 139, `dispatch/tests/` 316). Core's
events, question and text modules (`events.rs` 34, `text.rs` 25,
`question.rs` 17) and its label pins (`label_pins.rs` 44) read and pin the
words; ops' tidy (`tidy.rs` 96; 3 since F1-1 moved its states onto marks), the console's queue and status, the store's approval and plan records and mcp's decisions name them too. F1-4 took out the plan records' tests, 8 of mcp's decisions and the front pages' 2: the empty queue's line of the issues model names `tehas start`, and an epic's row takes the CSS class "saga". The move is onto the ports' acts and marks,
with the tests on the ports' fakes. End: T2's remaining lane with T4's,
planned for 2.1 (#3768).

#### home-layout

T5 gave the layout one owner, `Home`, and the T5 stack #3237 to #3239
took the count from 319 to 36. The floor above is T8's 16 (`install.sh`
12, the units 4). The rest, 20:

| Area | home-layout |
| --- | --- |
| dispatch | 17 |
| ops | 3 |
| **alpha.1 floor** | **20** |

Cause: of dispatch's 17, 2 are source: the poll's check for an older
tehas's records names `state/cycles` in its message (`poll.rs` lines 187
and 205). The other 15 are tests that keep a literal path, not yet
asking `Home` for the path they expect (`dispatch_approval.rs` 6,
`dispatch_queue.rs` 9). ops' 3 are the token dirs' test in
`ops/src/github.rs`. The owner accepted T5's floors (group A3). End:
T5's last steps, planned for 2.1 (#3768).

#### raw-statuses

| Area | raw-statuses |
| --- | --- |
| core | 88 |
| dispatch | 43 |
| the console | 36 |
| cycle | 14 |
| ops | 12 |
| mesh-feed | 3 |
| mcp | 2 |
| **alpha.1 floor** | **198** |

The max today is **158** (the v3 move of 2026-12-05: the check is the
standard's rust library's from there on, whose pattern is the pre-TF-B54
one, and v3 keeps the pattern with the standard: a repository holds
scope and counts, never a pattern. The 20 places the repository's added
clauses saw did not leave the guard: the standard lets a repository keep
checks of its own with ids its libraries do not use (repository
conventions, section 1.3), and the PM's ruling of 2026-12-06 keeps the
clauses counting as the repository check `status-forms` of
`.tehas/architecture.toml`, at its measured 20, under this check's scope
and allowed list; its comparison clause excludes the plain
`status == 404` forms the library's pattern counts, so the two checks
take each place once. The reads the clauses pinned stay the T4 work of
#3774. Measured 158 at the merge base's tree and at the head's, both
under the library's pattern. Before the move:
**178** (181 at TF-B54, 2026-11-30, three fewer since), where the pattern
took clauses for `Some(4xx)` and `4xx..=5xx` arms, comparisons and fields
of names ending in status or code, and `HTTP {}` format strings, and
counted 20 the old pattern missed (core 14, ops 5, dispatch 1); the max
moved then because the pattern saw more, not because code added calls).
The 198 above stands as the alpha.1 history. console/src/top.rs is
allowed: its 401 and 201 are the clamped test's terminal columns and
rows.

Cause: gh's error text, which names GitHub's HTTP statuses, is still
read outside the adapter to classify a failure, and most of the count is
the tests of that reading: core's retry and fault classifiers
(`retry.rs` 67, `end_fault.rs` 27), dispatch's auto finish and its tests
(`auto_finish.rs` 14, `dispatch_auto_finish.rs` 11), the console's
security shim (`gh_shim.rs` 15, gone into the adapter with TF-B52's
plan PR 14) and status (`status.rs` 8), cycle's
failed end and supervise. The journal's 5 went in #3265. mesh-feed's 3
are the factory's own viiwork mesh answering its `judge`, a contract
tehas makes with itself and asked with no GitHub token: the file is
allowed by name. Whose fault a failed call was is now asked once, of
`Outcome::sites_fault` on the ports: the end-fault record, the cycle's
failed end and `retry::githubs_fault` ask it and read no status of
their own. T4 turns the rest into the ports' named outcomes, read in
the adapter. End: T4's remaining lane, planned for 2.1 (#3774).

#### tests-stub-gh

The floors above were 82 at alpha.1 and are 74 now: T8's shell tests,
79 at alpha.1 and 71 now (83 at the freeze; `tag_release_test.sh` was 2
of its 6 by alpha.1, `github_app_test.sh` is 21 of its 22 since #3580,
and `init_product_test.sh`'s 7 left with #3762), the /proc fixture of `console/tests/top_snapshot.rs` (1) and the
pinned tool's tests in `console/ops/src/pins/tests.rs` (2). The rest at
alpha.1, 131:

| Area | tests-stub-gh |
| --- | --- |
| dispatch | 71 |
| the shell tests | 20 (99, less 79 above) |
| store | 14 |
| cycle | 10 |
| the console | 7 (8, less 1 above) |
| core | 4 |
| mcp | 4 |
| attach | 1 |
| ops | 0 (2, less 2 above) |
| **alpha.1 floor** | **131** |

Cause: tests that stub gh, or pin a gh argument list, for a behaviour of
Rust code, not yet on the ports' fakes: dispatch's `apply_tests.rs` 39
and its JSON fixtures 21 (which give way to builders, T4.6); cycle's
finish and work tests; the console's 7 in its common harness, status
and update tests. The update tests' 20 went with #3233 and T4.10b. The
store's 1.x SQL fixtures 10 and its poll tests 4, core's text samples 4
and mcp's events tests and log sample 4 are data of the old shapes
(ports spec T4.4, T4.8, T4.11). The shell tests' 20 stub gh for a
behaviour of Rust code (`plan_turns_test.sh` 4 and 16 files of 1 or 2):
ports spec T4.12 moves them into Rust over the fake, and T15 ports the
shell tests (#2597, milestone 2.1). End: T15's ports with #2597, and
T4's remaining lane for the Rust tests, planned for 2.1 (#3774).

At the rc, the store's SQL fixtures of v0.30 to v0.32 (10), core's draft
samples (4) and mcp's log sample (1) are allowed by name, a floor in the
table under "Departures and floors": `tests-stub-gh` was 169 then; 147
on 2026-12-01.

### The shipped front end (v3 R11 to R13)

The code this repository ships to a browser is `host/fun`: the factory's
pages under `host/fun/factory`, their five islands and the kit in
`host/fun/kit`. The kit's Solid and its declarations are the only vendor
files, each named with a sha256 in `host/fun/kit/MANIFEST`, and the
browser test checks those checksums. The checks of R11 to R13 came in with
the v3 move of 2026-12-05; what stays open is here.

- `ts-escape`, 14: the kit's own feed, state, island, press, request and
  stream carry the page's JSON as `any` by their contract (9 places),
  and the vendored `host/fun/kit/vendor/solid.d.ts` keeps 5: its hash in
  the MANIFEST is its pin, it is not edited here, the same way the
  standard's two vendored scripts stand in `py-escape`. End: #4258, the
  kit's typing of what its feed and state answer.
- `rs-escape`, 292, and `sh-escape`, 155: both hold today's count and
  both have a ticket. sh-escape rose from 151 with the tip merge of
  2026-12-06: four per-line shellcheck disable SC2016 directives in
  test/verify_report_test.sh came in with the #4269 fix of issue 2532
  after the v3 move's branch base, and the PM's ruling of 2026-12-06
  names the rise with its measured value. #4256 takes the harness
  fields the tests never read out of the Rust first. #4257 holds the two `bootstrap.sh` places;
  the `test/` part falls with #2597, the T15 ports of the shell tests to
  Rust, file by file.
- The plain page scripts that poll the live files with a direct fetch
  (`dock.js`, `epics-view.js`, `versions.js`, `tehas-factory-tail.js`
  and the host bridge `host-bridge.js`, which the kit's feed itself
  reads through) are page code, outside the island and render files
  R11's `kit-own-fetch` counts: #4237, the front-end clean-up, holds
  them as its finding.
- `py-escape` is 0 and `mypy --strict` is not in CI over the
  repository's own two scripts yet. New Python enters typed, as R12 asks
  of new code. The checker job of the standard's CI table is open work,
  and #4237 names tsc over the page scripts outside the kit.

### Temporary rises

Empty since #2890. A T15 pull request that raises a count narrows the check in the same pull request: a test file whose every match is the check's data or tehas's own words goes in the check's `allowed`, by name and with what it covers, or a list copied in many tests gets one owner. A real finding goes to the step that fixes it in the plan.

#2890 cleared the rows of #2859, #2860, #2866 and #2879 that way. Allowed by name: console/tests/store_paths.rs for label-words and home-layout (the store lint's patterns and sample lines), console/tests/host_bridge.rs for raw-statuses (the docs server's 404), and console/cycle/tests/headless_caps.rs, top_snapshot.rs, top_view.rs, top_frame.rs, drain.rs, host_message.rs, limit.rs, export.rs, history.rs and api.rs for github-rest (the runner's --json and that of tehas top, drain, host-message, limit, export, history and api, tehas's running.json). The list of tools every test stubs to fail has one owner, console/core/src/testing.rs, allowed in gh-argv, in place of eight copies of the deny list and three lists of tools stubbed to fail; that took out 10 in gh-argv and tests-stub-gh, 5 of them older than T15. Its findings moved: two github-rest lines to T4's Done, one untyped-signatures line to T7's, and the /proc fixture to the floor above. Counts at #2890: github-rest 819, gh-argv 386, tests-stub-gh 401, home-layout 491, label-words 1855, raw-statuses 259.

### Fork values

Each check's count at the fork (v1.4.0), measured fresh on 2026-12-01: this branch's `scripts/architecture.py`, the script of the tag tehas-standard v2, and its `.tehas/architecture.toml`, run with `--force` on a checkout of v1.4.0. One row per check, in the order of `.tehas/architecture.toml`. A check whose subject the fork does not have is 0: `console/ports` and `console/github` did not exist. #2780 measured github-rest 846, core-effects 0, raw-statuses 259 and tests-stub-gh 419 once its patterns were final; the patterns have widened since (raw-statuses at TF-B54), and the PM's ruling of 2026-12-01 takes the fresh values as the baseline in their place. A fork value is a measured baseline, not a `max`. The final review compares each count with this.

| Check | Fork value |
| --- | --- |
| github-rest | 857 |
| gh-argv | 408 |
| label-words | 1878 |
| home-layout | 1356 |
| untyped-signatures | 1421 |
| untyped-fields | 66 |
| core-effects | 1 (`tehas_core::time::now` in dispatch's `decide.rs`) |
| core-inward | 3 |
| raw-statuses | 308 |
| tests-stub-gh | 405 |
| ports-deps | 0 (no `console/ports` at the fork) |
| ports-words | 0 (no `console/ports` at the fork) |
| ports-effects | 0 (no `console/ports` at the fork) |
| digest-labels | 0 (no `TicketDigest` at the fork) |
| event-names | 0 |
| adapter-link-rule | 0 (no `console/github` at the fork) |
| adapter-wiring | 0 |
| git-argv | 259 |
| docker-argv | 339 |
| systemd-calls | 219 |

Above its fork value today: adapter-link-rule (1, fork 0), which stands for 2.0 by the owner's A3 answer to OD 17 and ends with #3335 (2.1), a written floor in "Departures and floors". At its fork value: ports-deps, ports-words, ports-effects, digest-labels, event-names and adapter-wiring (0). Below it: github-rest (476, 381 below), gh-argv (120, 288 below), label-words (1040, 838 below), home-layout (35, 1321 below), untyped-signatures (904, 517 below), untyped-fields (21, 45 below), core-effects (0, 1 below), core-inward (0, 3 below), raw-statuses (178, 130 below), tests-stub-gh (147, 258 below), git-argv (230, 29 below), docker-argv (271, 68 below) and systemd-calls (198, 21 below). Each first number is the check's count by `scripts/architecture.py --force` on 2026-12-02, the same as its `max` in `.tehas/architecture.toml`; each second is the fork value of the table above less that count.

## Grades

The grade is the ten bands, never a sum. Rows are appended, never
rewritten.

| Date | Commit | R1 | R2 | R3 | R4 | R5 | R6 | R7 | R8 | R9 | R10 | Pass line |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 2026-11-22 | 0538004d (baseline) | partial | partial | partial | partial | partial | partial | partial | mostly | mostly | baseline: no pull requests since a grade | below adopting: the test is not in CI yet |
| 2026-11-25 | 4efcb956 (T4) | partial | partial | partial | partial | partial | partial | partial | mostly | mostly | partial | adopting |

The baseline was graded by the overseer's three fresh graders on a
one-commit export of 0538004d, with `docs/plans/` and this section cut.
All three agree on R1 to R8. On R9 two read `mostly` and one `met`; the
lower band stands. A person confirms the grade.

The T4 row was graded by three fresh graders on a one-commit export of
4efcb956, with `docs/plans/` and this section cut, each blind to the
others. The bands are combined by the lower band per rule. They differed
on two rules: on R3 one read `partial` and two `mostly`, and on R8 two
read `mostly` and one `met`; the lower band stands for both. All three
read the pass line as adopting. The grade was confirmed by the owner,
2026-11-25.
