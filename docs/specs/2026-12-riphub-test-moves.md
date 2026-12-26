# Spec: the test moves, from assertions on `gh` arguments to assertions on state

**Status**: approved, 2026-12-15. Unit F-T0 of the RipHub 2.2 programme,
landed as a spec on the PM's word (day 0). RipHub 2.2 takes every
GitHub call out of the factory and into the GitHub plugin. The
factory's suites prove behaviour through a `gh` stub today; this record
says what each suite says afterwards: assertions on state, on the ports'
fake provider, served over the real sockets. The text below is the approved one,
kept whole; its decisions are not rewritten here.
The lists of section 4 and the script that checked them left the tree
with 2.3.0-rc.1, as point 2 of section 10 rules; the history keeps them.

Unit F-T0. Waiting on it: F-T1h, F-T2h, F-T3h, F-T5, F-T4b, and behind them the batches F-T1a to
F-T3c. All paths are in tehas-factory under `console/` unless a longer one is written.

Short names: **the fake** is the ports' fake provider (ports/src/fake: `World`, `FakeSite`, `Faulty`).
**The stub** is the shell script named `gh` that a test puts first on the PATH.

## 1. Decision

1. A test says what the site holds and what was written to it, never how it was asked. The program
   under test is the real binary; it reaches the fake over the real sockets (`Served`), as on a host.
2. Every stub assertion is one of fourteen kinds (3.3). Each has one form after. A line that fits none
   goes to a person; it is not improvised.
3. A law is the sentence a test proves. Laws are kept, not lines. A suite's ledger lists them before
   and after; the move is done when each law before has a law after or a written ruling.
4. Never dropped: that nothing was written, that nothing was asked, what happens on a failure, how
   often a thing is tried, and in which order two things happen. Dropped: the provider's spelling.
5. About 59 assertions of today prove nothing: they look for `issue edit` in calls that are spelled
   `api -X POST ../labels`. They become real ones and may fail. A failure there is a finding.
6. The fake lacks five things (3.6). They are built once, first, in a unit of their own.

## 2. What is there today

- The stub is forced on by each harness: tests/common/mod.rs:507, dispatch/tests/common/mod.rs:1557,
  cycle/tests/common/mod.rs:702 and cycle/tests/work/mod.rs:1160. `TEHAS_TEST_GH_STUB` keeps callers on it
  (core/src/features.rs:258 to 270); a release never reads it.
- Test files: console 80, dispatch 49, cycle 39. That is the 168; they hold 3,077 tests. **75 files under the three directories name the calls the stub
  recorded or its counted faults.** The rest need only the harness.
- The assertions, by search on one line each (a `let gh = w.gh()` hides more):

| | console | dispatch | cycle |
|---|---|---|---|
| nothing was asked: `assert_eq!(w.gh(), "")` | 30 | 33 | 6 |
| a call was not made: `lacks(&w.gh(), ..)` | 1 | 152 | 26 |
| a call was made: `has(&w.gh(), ..)` | 5 | 60 | 8 |
| a number of calls | 32 | 2 | 3 |
| the record taken into a variable first | 7 | 32 | 13 |
| a fault switched on by a fixture name | 96 | 153 | 36 |

- Dispatch is half moved. Its helpers `sent`, `on`, `off`, `changes`, `notes`, `noted`, `closed`, `parted`,
  `assigned`, `untouched` (dispatch/tests/common/mod.rs:1707 to 1899) read the store's journal, whose rows
  are the ports' own `Write`s. They name no provider.
- The stub translates for them already: `edit_fails` answers a port write "as gh issue edit would say it"
  (dispatch/tests/common/mod.rs:35 to 44). So a test arms a fault in words no program speaks any more.
- For the same reason a label change never shows as `issue edit` in the record: it is
  `api -X POST repos/acme/widget/issues/50/labels` (dispatch/tests/dispatch_refresh.rs:18).
  `lacks(&w.gh(), "issue edit")` is true whatever the program does. 59 lines hold it (a few of them in tests of the console's tidy, which still
  runs `gh issue edit`: those are real, ops/src/tidy.rs:425). Beside many of them
  stands the real check, `w.marks(Some(7)) == 0` (dispatch_park_record.rs:69, :70); beside others not.
- The pattern to copy is in the tree, whole: dispatch/tests/dispatch_adapter_reads.rs (a real poll over
  `Served`, no `gh` on the PATH, :36 to :72), cycle/tests/cycle_site_seam.rs, and the laws of `tehas stop`
  in ops/src/stop.rs:1085 on, which say in state what tests/stop.rs says in calls.

## 3. The design

### 3.1 The seam, the same in the three harnesses

```rust
/// A world served to this host's programs, and what it was asked.
pub struct Stand {
    pub world: tehas_ports::fake::World,
    pub site: Arc<Faulty<FakeSite>>,
    _served: Served,
}

impl World {                       // the harness's World, not the fake's
    /// Serve `site` to every program this host runs from here on. A second call takes the place of
    /// the first: the same fake world may be given again with other faults.
    pub fn serve(&self, site: fake::World) -> Stand { self.serve_with(site, |f| f) }
    pub fn serve_with(&self, site: fake::World,
        faults: impl FnOnce(Faulty<FakeSite>) -> Faulty<FakeSite>) -> Stand;
}

impl Stand {
    pub fn writes(&self) -> Vec<Write>;              // world.wrote(), the write alone, oldest first
    pub fn writes_on(&self, n: u64) -> Vec<Write>;   // those that name ticket, blueprint or change n
    pub fn marks_of(&self, n: u64) -> Vec<Mark>;     // the state now, read off the world
    pub fn notes_on(&self, n: u64) -> Vec<String>;   // the texts posted on n
    pub fn calls(&self, op: Op) -> u32;              // Faulty::calls
    pub fn asked(&self) -> Vec<Asked>;               // 3.6, 1
    pub fn mark_time(&self) -> Since;                // where the two logs stand now
    pub fn since(&self, t: &Since) -> Stand;         // the same stand, read from there
}
```

`serve_with` does what dispatch_adapter_reads.rs does by hand: `Served::temp`, the variable
`Served::env` names, `libexec/tehas-adapter` as an empty file, the stub and its setting taken away. Then the
`gh` on the PATH is the denied one, which records the run and fails (core/src/testing.rs, `DENIED`), and
**every test ends with `w.denied_nothing()`**: no program asked for a `gh`, `curl` or other denied tool. Drop
of the harness's `World` checks it, so no test can forget.

The harness's default fake world is `fake::World::new().named("acme/widget").on_clock(now)` with the
accounts of `LOGINS`, the factory's account as the bot. `F-T?h` builds this beside the stub; `F-T?z` removes
the stub.

### 3.2 Fixtures become seeds

| Stub fixture | Seed |
|---|---|
| `issue-7.json`, `work-7.json` with state, title, body, labels | `.ticket(7, \|t\| t.title(..).text(..).mark(..))`, `.closed(reason)` |
| `ready.json`, `plans.json`, `refines.json`, `awaiting.json`, `marked.json` (lists) | nothing: the list is what the seeded tickets carry |
| `events-7.json`, `timeline.json` | `.marked(mark, "alice")`, `.act(act, "alice")`, `.event(..)` with the time |
| `comments-7.json` | `.note(id, login, at, body)`, `.note_edited(..)` |
| `prs.json`, `pull-12.json`, `pr.txt` | `.change(12, "branch", \|c\| c.closes(7)..)` |
| `closed.json` with a closer | `.closed_by(reason, closer)` |
| `labels.json` | `.kind`, marks on the world; ids with `board_id` |
| releases through `curl-rel.json` | `.release(tag, files)`, `.release_as(..)` |

One list in the stub often contradicts another, because each was one file. The fake cannot. When a test
needs the contradiction (a search that has not caught up with a label), that is kind 11.

### 3.3 The fourteen kinds

`before` is copied from the file named. `after` is the form; names of marks are the ports'.

**1. A write was made.** tests/status.rs:611
```rust
assert_eq!(gh_count(&w, MARKS), 1);
has(&w.gh(), "api -X POST repos/acme/widget/issues/20/labels -f labels[]=tehas:shipped");
```
```rust
assert_eq!(s.writes_on(20), [Write::Mark { ticket: key(20), mark: Mark::State(State::Shipped) }]);
```
Equality on the whole list of that item. It says the write, that it was once, and that nothing else was.

**2. No write was made.** dispatch/tests/dispatch_park_record.rs:69, cycle/tests/cycle_start.rs:115
```rust
lacks(&w.gh(), "issue edit");
lacks(&w.gh(), "issue comment");
```
```rust
assert_eq!(s.writes(), []);
```
Over the whole world, not over one item, unless the test expects another write; then list it: equality, not
"does not contain". This is the kind where today's line may prove nothing (section 2).

**3. Nothing was asked at all.** tests/limit.rs:69, tests/stop.rs:780
```rust
assert_eq!(w.gh(), "");
```
```rust
assert_eq!(s.world.sent(), 0);
```
`sent` counts every request that reached the world. Keep the neighbours, `w.calls("curl")` and the like: for
them `denied_nothing` stands.

**4. A read was made, as a step.** cycle/tests/cycle_crash.rs:50, cycle_start.rs:113
```rust
has(&w.gh(), &pr_list());
```
First choice: drop the line, when the output or a write of the same test could not be so without the read.
State the reason in the ledger ("the comment names pull request 347"). Else:
```rust
assert!(s.calls(Op::CodeHost(CodeHostOp::Changes)) >= 1);
```

**5. A read was not made.** cycle/tests/cycle_crash.rs:120, work_images.rs:367
```rust
lacks(&w.gh(), PRS_ASKED);
```
```rust
assert_eq!(s.calls(Op::CodeHost(CodeHostOp::Changes)), 0);
```
Never dropped: such a line guards cost or privacy.

**6. Only one item was asked about.** tests/stop.rs:713
```rust
for other in ["51", "55"] { lacks(&w.gh(), other); lacks(&r.out, other); }
```
```rust
assert!(s.asked().iter().all(|a| a.item == Some(ticket(5)) || a.item.is_none()));
for other in ["51", "55"] { lacks(&r.out, other); }
assert_eq!(s.marks_of(51), [Mark::State(State::Running)]);
```
The last line is new and stronger: the neighbours are as they were.

**7. A number of calls.** tests/stop.rs:613, cycle/tests/finish.rs:113
```rust
assert_eq!(w.gh().lines().count(), 4, "{}", w.gh());   // the read, its parent, the name, the label off
```
```rust
assert_eq!(s.calls(Op::Tickets(TicketsOp::Several)), 1);
assert_eq!(s.writes().len(), 1);
```
The total of HTTP calls is the adapter's and goes. What stays is one count per port method the comment of the
test names. A single `world.sent() == n` is used only where the law is the cost itself
(dispatch/tests/dispatch_cost.rs, dispatch_idle_cost.rs, tests/status.rs "completed_count"), and then with a
comment that says which calls the n are.

**8. How often a thing is tried.** cycle/tests/cycle_start.rs:208, dispatch/tests/dispatch_poll.rs:410
```rust
w.gh_fail(1, 1, common::BAD_GATEWAY);
w.gh_fail(2, 1, common::BAD_GATEWAY);
..
assert_eq!(asks(&w.gh()), 3);
```
```rust
let s = w.serve_with(site, |f| f.on(Op::Tickets(TicketsOp::WhatIs), Fault::Server { applied: false }));
..
assert_eq!(s.calls(Op::Tickets(TicketsOp::WhatIs)), 3);
```
Use `.times(n)` for "fails n times, then answers". Never arm by the place in the order of all calls: `gh_fail`
counts calls of every kind, and a new read moves the fault. The n of the assertion is the caller's retry;
a retry inside the adapter is the plugin's law, not this test's. If the number changes because a retry moved
into the adapter, that is a ruling in the ledger, with the design (DS6) that moved it.

**9. A call fails, and what follows.** tests/status.rs:944, dispatch/tests/dispatch_guard.rs:956
```rust
w.gh_fail(1, 1, "secondary rate limit exceeded");
w.fx("edit-fails-on", "issue edit 7\n");
w.fx("gh-stderr", "HTTP 403: refused\n");
```
```rust
|f| f.on(Op::Tickets(TicketsOp::List), Fault::Spent { pool: Pool::Priced, until })
|f| f.on(Op::Tickets(TicketsOp::Unmark), Fault::Forbidden).only(ticket(7))      // 3.6, 2
```
The fault table, the only one a batch may use:

| Stub's words | Fault |
|---|---|
| HTTP 502, 500, 503, `gh-down`, `*-fails` | `Server { applied: false }` |
| HTTP 403 "refused", "Forbidden" | `Forbidden` |
| HTTP 403 with a rate limit, 429, "secondary rate limit" | `Spent { pool, until }` |
| HTTP 403 that names nothing ("try again later", dispatch_poll.rs:407) | `Server { applied: false }`: the ports call it a bad minute |
| HTTP 404 | no seed for the item; `NotFound` is the world's own answer |
| HTTP 401, "gh auth login" | `SignedOut` |
| HTTP 422 | `Refused(Refusal::Invalid)`, or the refusal the test's words name |
| no answer in time; a write that may have landed | `Timeout`; `TimeoutMaybe { applied }`, both values, two cases |
| exit 1 with nothing said, `what-is-null` | `Malformed` |
| an answer cut off, a page missing | `Cut` |

The assertions after the fault stay: the line of output, the exit status, what is on record, and kind 2 or 3.
The text of the line changes only where it quoted the stub; then it is `Outcome::line`'s.

**10. One thing before another.** cycle/tests/cycle_start.rs:262 to 272, :413
```rust
let asked = start.iter().position(|l| l.contains("lastEditedAt"));
let read  = start.iter().position(|l| l.contains("subIssues(first: 100"));
assert!(matches!((asked, read), (Some(a), Some(r)) if a < r));
```
Between two writes: the order of `s.writes()`. Between reads, or a read and a write:
```rust
in_order(&s.asked(), &[Op::Blueprints(BlueprintsOp::Blueprint), Op::Tickets(TicketsOp::Several)]);
```
`in_order` passes when the ops appear in that order with anything between. When the order is against something
outside the site (the cycle started, a file written), the test keeps the outside witness: the fake start
command writes `s`'s request count beside its call. An order of two reads that the adapter now makes as one is
dropped with that reason.

**11. The world changes while the program runs.** tests/preview_notice_errors.rs:311 (merged between the list and
the read), dispatch/tests/dispatch_reask.rs:302 (a comment edited since the read). The stub does it by giving two
fixtures that disagree.
```rust
pulls(&w, &[&pull(&w, 12, &a)]);   // the list says open
close(&w, 12);                      // the read of one says closed
```
```rust
w.serve_with(site, |f| f.when(Op::CodeHost(CodeHostOp::Change), 1, |world| world.close_change(12)));
assert_eq!(s.writes(), []);
```
(3.6, 3.) Never dropped and never turned into a change made before the run: the edit of a comment has
`World::edit_comment_elsewhere` for it. Two fixtures that disagree within one answer (the labels list a mark that
the events took back, dispatch_approval.rs:1026) are a `Fault::Inconsistent` of that read.

**12. The words of a text posted on an item.** dispatch, 30 or so: `has(&w.gh(), "Planning session ended by alice.")`
```rust
assert!(s.notes_on(7).iter().any(|t| t.starts_with("Planning session ended by alice.")));
```
A marker in it is checked as a typed marker of the write (`Write::TicketNote { markers, .. }`), never as
`<!-- tehas:`. In dispatch `said_on` and `noted` keep their names and read the stand.

**13. The provider's spelling.** tests/status.rs:501 (`search(type: ISSUE, query: $q, first: 100`), :613 (path and
field), tests/labels.rs:199 (`-f owner=acme -f name=widget`), :274 (flags of `label create`).
Dropped here, in favour of a law over there: the ledger names the plugin's test or recorded exchange that holds
it (`method`, `law`), or says "none" and adds a row for the plugin's port of that method. One part is never
dropped: **which project** was asked. It becomes the world's name: the fake answers for `acme/widget` alone, and
a program with another repository gets the rename line (dispatch_adapter_reads.rs:176).

**14. No secret, no provider text in what is printed or kept.** dispatch_poll.rs:359
```rust
lacks(&r.out, "ghs_poll");
```
Kept as it is, over output, logs and records. The token is the one the test's token program or
`MemoryTokens` gives, spelled as a word no prefix rule knows (`token-of-the-poll`), so the test does not lean on
one provider's shape.

### 3.4 What may be dropped, and what never

May be dropped, with the ledger's reason: flags, paths, query text, field names (13); totals of HTTP calls (7); a
read that another assertion of the test already needs (4); a page size, unless the law is "more than one page",
which becomes a seed of more items than `ALL_MAX` or a `Cut`; a case whose feature is cut, which moves to the cut
ledger with its name and comes back with the feature.

Never: kinds 2, 3, 5, 8, 9, 10, 11 and 14; a whole test because it is hard; a test replaced by a unit law on a
function when it ran the binary, unless one end-to-end test of that program still goes through `Served`.

A weaker form is a drop. `assert_eq!(writes, [..])` to `contains` is weaker. So is one fault where the test ran
three.

### 3.5 The steps for one file

1. Write the ledger's `before` rows: one per `#[test]`, the law in one sentence from its name and comments, the
   kinds its lines are of.
2. Replace the stub's fixtures by seeds (3.2) and `gh_fail`, `*-fails*` fixtures by faults (kind 9's table).
3. Go through every line that holds `gh`: `w.gh()`, `calls("gh")`, `gh_fail`, `gh_stub`, `gh_count`, `calls_of`,
   `gh_reads`, `writes()` of the old shim's log. Find its kind. Write the form. No kind: stop, note the line.
4. Run the file. A test that fails on kind 2 where it passed before: do not weaken it. Note it as `FOUND` and go on.
5. Break it once: for each test of kinds 2, 3, 5, 8, 9, 11, take the fault or seed away and see it fail.
   Put it back. Tick the row.
6. Fill the ledger's `after` rows. Delete what is unused. The file no longer holds the word `gh`.

A builder does one file per change where the file is over 600 lines, else up to four.

### 3.6 What the fake lacks

Read in ports/src/fake. Built once, before the harnesses:

| # | Missing | Why | Form |
|---|---|---|---|
| 1 | A log of requests with method and item | `World::sent` keeps the actor alone (world.rs:141), `Faulty::calls` a count per method (faulty.rs:695). Kinds 6, 10 | `Faulty::asked() -> Vec<Asked>`; `Asked { op: Op, item: Option<Item>, by: Actor, sent: bool }`, in the order the calls came in |
| 2 | A fault for one item | a rule matches the method and the actor only (faulty.rs:1005 to 1010). 31 places arm `edit-fails-on` for one issue or one label | `.only(item)` and, for marks, `.mark(mark)` on the last rule |
| 3 | A change of the world at the nth call | kind 11; the world can change only between runs, and a change of state of a pull request has no helper | `Faulty::when(op, n, impl Fn(&World) + Send + Sync + 'static)`, run before the site answers; `World::close_change(no)` and `World::merge_change(no, by)` |
| 4 | A call that waits until the test lets go | tests/status_analytics.rs:135 stops a program in the middle of a read (`sleep 1` in the stub) | `Fault::Held(Gate)`; `Gate::arrived()` blocks the test until the call is there, `Gate::open()` lets it answer |
| 5 | What a failed write would have said | `wrote` has applied writes only. The cycle's harness counts sent writes in process (cycle/tests/common/mod.rs:1330 `Counted`); the binaries cannot | `Asked` carries `write: Option<Write>` for a write call |

1 and 5 are one change. `by` and `op` are typed already, so nothing names a provider. Law for the fake itself:
`faulty::the_log_holds_each_call_once_in_order`, also across two connections of one `Served`.

Three helpers that v2.1.0-rc.1 has are gone from the factory's main, because nothing called them: `count_like`,
`note_free` and `delete_comment`. No example above uses them. By my search of test names, no moved test needs one. A batch that finds a case
that does (a comment deleted between the approval and the start would want the last) writes the need into the
ledger and does not add the helper itself.

Not a lack: turning a fault on between two runs (`gh-down` touched after the first run, tests/status.rs:916).
Call `serve_with` again with the same world.

Outside the fake, the harness needs a token without a `gh` token program: DS1 says what answers it. Until then
the stub of `tehasbot github-token` in dispatch_adapter_reads.rs:44 stays.

### 3.7 Kinds of suites with their own rule

- **Costs** (dispatch_cost.rs, dispatch_idle_cost.rs:151). `procs() + gh_reads()` becomes `procs()` and `world.sent()`,
  each with its own ceiling. The ceiling of processes is set to what is measured after the move, and may only
  fall. It must not keep the room the `gh` processes had.
- **The journal** (dispatch `sent`, `marks`, `notes`). Keep them: they prove what is on record. Where a test
  asserts a write, it asserts the world; where it asserts what a later poll would know, the journal. A test with
  both keeps both.
- **1.x rows** (`{"gh":[..]}` fixtures). The settle of 1.x is retired (plan section 12): those tests go with it
  and are not moved.
- **Real git** (tests of push, checkout, finish). `CodeHost::remote` of the fake answers
  `https://fake.test/<project>.git` (ports/src/fake/code_host.rs:531). The harness's git configuration sends that
  address to the test's bare repository with `url.<path>.insteadOf`. The fake does not change.
- **The shim, the relay, the container's gh**: DS3's; not moved here.
- **Shell tests** (F-T4b, 16 files name the stub or its setting). A shell test cannot hold a fake. One that
  proves shell keeps its other stubs and gets a site from a small test program, `serve-fake <world.json> <dir>`,
  which serves a world read from a file and writes `writes.json` and `asked.json` when its standard input ends.
  One whose law is of Rust code becomes a Rust test by this record. One of the two `gh` shims goes with them.

## 4. The ledger

One file per suite, `docs/audits/riphub-tests/<package>-<file>.tsv`, written by the change that moves the file:

```
law	before_test	kinds	after_test	how	note
a closed issue starts no cycle and is not written to	a_closed_issue_is_asked_for_and_refused_no_cycle_no_label_no_comment	4,2,2	same	moved	4 dropped: the refusal line says closed
the search names the repository	..	13	-	plugin	pg tests/..: board.open_work
#8 is not marked when its write is refused	..	9,2	same	FOUND	the mark is written: owner/repo#N
```

`how` is one of: `moved`, `stronger`, `plugin` (with the plugin's law in `note`), `cut` (with the cut ledger's
feature), `ruled` (with who ruled and why), `FOUND` (with the issue). `weaker` is not a word of this file.

A script, `scripts/riphub-tests.py`, checks: every `#[test]` of the file before the change is a row; every row has
a `how`; every `after_test` exists; no `plugin` row lacks a note; the number of laws after is not below before
minus `plugin`, `cut` and `ruled`; the file holds no `gh` word. Its totals go to the plan issue with the red list.

## 5. What leaves

`GH`, `GH_HEAD`, `GH_TAIL`, `gh_stub`, `gh_fail`, `gh_reads`, `BAD_GATEWAY`, `github_words/`, the fixtures under
`RESET_FX` that only the stub read, `write_methods`, `PRS_ASKED`, `pr_list`; `stub_gh` and `install_gh_shim`
(core/src/testing.rs, F-C4t); `TEHAS_TEST_GH_STUB` and `gh_stub_in` with the last caller; the check `tests-stub-gh`.

## 6. Other choices

- Replaying recorded answers: that is the plugin's own proof, and it would keep the provider in the core's tests.
- Asserting on the frames of the socket: the same fault in another spelling.
- Calling the functions in process instead of the binaries: faster, but it loses settings, exit status and wiring,
  where half of these suites' findings were. In-process laws are added, not swapped in.
- A codemod: the earlier count holds (33 regular places against about 1,190 of their own kind).

## 7. Laws and security

No security read. One point matters to the approval rules: kinds 2, 3 and 11 carry the laws that nothing starts on
a text nobody approved. Batches with `approval`, `guard`, `start_confirm`, `park` in the file name are read by a
second person, line by line against the ledger.

Laws of the move itself: the five of 3.6 in `ports`; `denied_nothing` proved by a program that runs `gh`;
`serve` proved by `a_poll_of_the_served_world_marks_the_ticket` in each harness; the script's own tests.

## 8. Units

| Unit | Builds |
|---|---|
| F-T1h, F-T2h, F-T3h | 3.1 in each harness, the default world, `denied_nothing`, one moved file each as the example: limit.rs, dispatch_park_record.rs, cycle_start.rs |
| F-T1a to F-T3c | 3.5, file by file |
| F-T5 | mcp/tests/serve.rs and events.rs: kind 3 and links; common.rs is on the fake |
| F-T4b | 3.7, shell tests, with `serve-fake` |

Rows to change:

| Row | Change |
|---|---|
| new F-T0f | factory, track 7, alpha, new-code, M: 3.6's five in console/ports/src/fake/faulty.rs and world.rs, and console/ports/tests/. Waits on F-T0 and F-IF-A (the same files: the methods DS6 drops leave `Op`). The plugin holds a copy of ports: it rides the next chain pass |
| F-T1h, F-T2h, F-T3h | wait on F-T0f |
| new F-T0s | factory, desk, alpha, tooling, S: scripts/riphub-tests.py and docs/audits/riphub-tests/ |
| F-T2b, F-T2d | park, guard, start: the second reading of section 7; size stays L, but split dispatch_approval.rs (it is in batch a) into a unit of its own, F-T2f |
| F-T3c | src/finish/tests.rs is on the fake already; only finish.rs of its tests is left there |
| F-T4b | +console/xtask or a test binary for `serve-fake`; 16 files by my search: the table lacks gh_shim_test.sh, install_fresh_test.sh and shim_writes_lib.sh, which go with F-L8b |
| F-T2e | the 1.x rows of apply_tests.rs are deleted with F-L4a, not moved; it waits on that unit |

Order inside a harness: kinds 1 to 3 first (most files are only these), files with 10 or 11 last.

## 9. Needs and gives

- DS1: what gives a program under test its token, without a `gh` token program.
- DS4: tests of setup and update start the program `tehas-adapter --child` beside the one under test. The harness
  puts a small test program of that name in `libexec` that prints `ready <dir>` of the running `Served`.
- DS5: the fake gets each added method and its `Op` in the same pass, or the moved tests cannot arm it.
- DS6: the final list of methods, and where each retry lives.
- DS9: the new words, in the same change as a test that quotes them.
- Gives DS7's measure 4(b): the three suites green with no plugin present.

## 10. Open

1. The 59 assertions that prove nothing today: some of the real ones may fail on 2.1's code too. Recommendation:
   tell the 2.1 programme of any `FOUND` row whose law is "nothing is written", the day it is found. Ruled so.
2. `docs/audits/riphub-tests/` holds about 168 small files. Recommendation: delete them at rc.1, after the totals
   are in the plan issue; history keeps them. Ruled so.

## 11. The cut ledger

Interface pass A (F-IF-A) drops the eighteen methods DS6 lists from the
ports, the shim, the fake and the built-in crate, and takes
`tehas:adapter@3.0.0` with the socket's PROTOCOL_V 2 here, once for the
passes of 2.2. No unit of the plan brings any of them back: each row is
retired. A row names the tests that left with the feature; a rename says
what shrank out of a kept test.

| Feature | Returns | Tests that left |
|---|---|---|
| identity account | retired | the `account` cross asserts in adapter-api `tests/laws/identity.rs`; the `account` line of `what_no_caller_asks_yet_is_unsupported_before_any_request` in `github/tests/identity.rs`; the slow-answer carrier in `caller_laws.rs` moved to `board assignable`; the gate's doubles and forwarding wrappers in `plugin` and `plugin-gate` |
| identity is-organisation | retired | the four `is_organisation` asserts in `github/tests/identity.rs`'s bot test; the cross asserts in adapter-api `tests/laws/identity.rs`; the frame-method carrier in `caller_laws.rs` moved to `assignable` |
| tickets recently-closed | retired | the law `recently_closed_is_newest_updated_first` and its ports test; `tickets_recent_and_recently_closed_are_newest_updated_first` renamed to `tickets_recent_is_newest_updated_first` in `ports/tests/laws.rs` and adapter-api `tests/laws/tickets.rs`, losing its closed-page and `both_ways` parts; the probe's registration |
| tickets members | retired | the `members` and `both_ways` asserts in adapter-api `tests/laws/tickets.rs`; the probe's registration |
| tickets changed | retired | the probe's registration and the counted entry; the stand-ins in `cycle/src/relay.rs`, `src/start.rs` and the ops update doubles |
| code-host compare | retired | the `compare` asserts in adapter-api `tests/laws/code_host.rs`; the counted entry; the ops update doubles |
| code-host changed | retired | the `changed` asserts in adapter-api `tests/laws/code_host.rs` and the `changed` line of `what_no_caller_asks_yet_is_unsupported_before_any_request` in `github/tests/blueprints.rs`; the counted entry; the stand-ins in `src/start.rs` and the ops update doubles |
| blueprints comment-edits | retired | `a_comment_history_reads_its_markers_apart` in `github/tests/edits.rs`; the marker fixture and edits asserts in adapter-api `tests/laws/blueprints.rs`; the comment half of the notes law's comparison there |
| blueprints comment-edits-of | retired | `a_read_of_comments_keeps_the_edited_ones_node_ids`, `a_comment_that_is_not_on_an_issue_here_is_not_found_or_untrusted` and `an_untrusted_comment_history_fails_that_item_alone` in `github/tests/edits.rs`; the comment half of `a_deleted_issue_is_not_found_and_a_comments_404_names_no_comment`, renamed to `a_deleted_issue_is_not_found` |
| blueprints changed | retired | the probe's registration and the counted entry; the stand-ins in `cycle/src/relay.rs` |
| ticket-writes reopen | retired | the store word and journal arms for it; the `Write` variant in `served_laws.rs`; the probe's registration; the wit signature list |
| ticket-writes set-priority | retired | the same set as reopen's row |
| ticket-writes remove-part | retired | the same set as reopen's row |
| blueprint-writes close | retired | `a_blueprint_is_closed_done_or_not_as_asked` in adapter-api `tests/laws/blueprints.rs`; `the_unbuilt_writes_are_refused_before_any_request` in `github/tests/blueprint_writes.rs`; the standing carrier in `triage_is_below_write_and_maintain_is_not` moved to a ticket mark; the probe's registration and the wit signature list |
| code-host-writes set-status | retired | the ten status tests of `github/tests/code_host_writes.rs` (`a_status_is_one_post_to_the_commit...` through `a_status_whose_repository_id_is_not_the_one_the_handle_read_is_refused`, with `a_runner_that_takes_no_input_sends_no_status`); the status halves of the adapter-api code-host-write laws and the trap asserts; the scope laws renamed away from `tags_and_releases` |
| code-host-writes new-release | retired | the release halves of the same laws, with `release()` and the `NewRelease` parts of `scope_world` and `merge_world` gone; `each_merge_way_status_state_and_release_flag_is_written_as_asked` renamed to `each_merge_way_is_written_as_asked` |
| code-host-writes upload | retired | `the_writer_answers_an_upload_whose_bytes_are_gone_refused` in `ports/tests/laws.rs`; the upload halves of `a_write_call_given_files...`, `bytes_that_do_not_match...`, `refused_before_the_adapter...`, the past-deadline case and the pin tests; the past-deadline `Counted` |
| code-host-writes publish-release | retired | the publish asserts of the adapter-api code-host-write laws and their trap counts |
| push probe of the dispatch poll | retired | `a_probe_that_passes_takes_the_fault_off_and_lets_the_poll_start`, `a_probe_that_is_refused_writes_the_fault_fresh`, `a_probe_the_host_could_not_run_records_nothing_and_holds_nothing` and `a_probe_on_a_host_runs_the_cycles_push_check_with_the_cycle_token` in dispatch `src/apply_tests.rs`; `a_dry_run_asks_nothing_and_keeps_the_hold` there retold without the probe as `a_dry_poll_on_an_aged_fault_names_no_start_and_keeps_the_hold` and the freed start's laws `an_aged_push_fault_lets_one_start_ask_again`, `a_young_push_fault_starts_nothing` and `a_start_refused_again_renews_the_hold` in `tests/dispatch_queue.rs`; `an_aged_push_fault_is_held_and_no_probe_is_run` renamed to `an_aged_push_fault_frees_one_start_and_asks_the_sandbox_nothing` in `tests/dispatch_adapter_reads.rs` |
| poll gh side (token, retry queue, gh_process) | retired | `only_reads_pass` and `pages_are_one_list` in dispatch `src/read/run.rs`, their shape told by the queue laws of `src/read/build.rs`; `a_stub_that_fails_once_answers_on_the_second_try`, with `a_502_then_an_answer_is_tried_once_more` in tehas-core `src/retry.rs`, asked of every queue read by `again` in `src/read/build.rs`, holding the second try; `a_failed_read_leaves_its_line_for_the_poll`, with `a_failed_call_is_an_outcome_in_our_words` there and `a_failed_queue_read_leaves_its_kind_for_the_health_record` and `a_poll_without_the_handles_of_the_queue_read_fails_closed_on_it` in `src/read/build.rs` holding the line; `a_read_that_gives_up_at_its_first_attempt_says_why`, with `a_wait_that_cannot_be_measured_buys_no_retry` in tehas-core `src/retry.rs` holding the one-attempt reason; `a_read_refused_for_a_spent_budget_says_so_at_one_attempt`, with `the_seventh_retry_of_a_poll_is_not_made` and `spend_takes_one_retry_or_refuses` there holding the spent budget; `a_read_whose_answer_is_never_read_fails_and_says_so`, with `a_call_whose_answer_could_not_be_read_is_tried_again` there holding the unread answer; `a_poll_takes_the_token_once_however_many_calls_it_makes` and `a_token_that_could_not_be_had_leaves_the_calls_as_they_were` leave with the token, and `calls_without_gh_run_none_and_count_none` retires with the side it refused; `the_poll_carries_no_gh_and_asks_no_token_whichever_side_the_site_is_on` in `src/poll.rs`, where `the_auto_finish_reads_its_issue_on_the_ports_and_runs_no_gh` has its heir `the_auto_finish_reads_the_issue_on_the_ports_or_the_record_waits`; `the_poll_gives_its_host_commands_its_token` and `host_commands_get_none_without_a_token` in `src/apply_tests.rs` leave with the token, and the dry poll's tidy keeps its dry run word inside the kept law `the_status_is_told_the_poll_ran_it_and_the_others_are_not`, which loses only its token precondition; `the_blocked_issues_read_their_comments_side_by_side_and_their_blockers_once`, `a_ready_label_no_newer_than_the_last_start_reads_the_events_whole` and `the_refreshing_sweep_reads_the_events_of_its_pull_requests` in `src/read/build.rs` keep their gh-stub-silent words and lose the poll's own count beside them, and the stub helper loses its count part; the case "a renamed repository stops the poll and says its new name" of `tests/fixtures/guard.json` now says the words the code host |
| dispatch 1.x settle and the looked_1x keys (the gh arms of `src/apply/settle.rs`) | retired (F-L4b merged into it, no unit brings it back) | `a_write_never_attempted_is_abandoned_and_one_that_landed_is_done`, `a_comment_is_found_by_its_sum_and_one_not_there_is_not_posted_again`, `a_comment_by_a_login_with_two_bot_suffixes_is_not_the_bots`, `a_write_github_took_but_answered_with_a_5xx_is_not_sent_again`, `an_unknown_write_a_read_cannot_settle_is_not_sent`, `an_unknown_write_a_read_finds_missing_is_sent_once`, `a_question_a_1x_row_posted_is_not_posted_again`, `a_question_posted_as_json_is_found_by_the_sum_of_its_body`, `an_action_a_read_cannot_settle_stays_open`, `a_sub_issue_add_is_done_only_when_its_own_id_is_linked`, `a_sub_issue_add_without_a_readable_id_stays_open`, `a_changes_mark_is_settled_by_its_labels_under_either_word`, `a_plans_issue_edit_is_settled_by_its_title`, `a_plans_issue_edit_is_settled_by_its_body_not_its_title`, `a_body_written_whole_settles_as_done_by_its_sum` and `a_note_that_did_not_land_on_a_filed_issue_did_not_happen` in dispatch `src/apply_tests.rs`; `a_journal_row_of_no_port_kind_is_refused_with_no_gh` and `a_label_row_and_a_comment_row_settle_through_the_ports` in `tests/dispatch_adapter_reads.rs`; the helpers `open_label_swap`, `park_tell`, `unknown_tell`, `gh_comments` and `open_sub_issue_add` there, with `after`, `sum_of` and `names` gone beside the settle arms in `src/apply/settle.rs` |
| dispatch poll start frame (plain world, no site) | retold on the served road | `a_real_poll_records_when_it_took_the_lock`, `a_poll_that_finds_the_lock_held_for_a_short_while_says_nothing`, `a_poll_that_finds_the_lock_held_for_longer_than_a_turn_may_take_says_so_once_and_exits_0`, `a_poll_that_finds_the_lock_held_leaves_the_ended_cycles_request_so_the_path_unit_starts_a_poll_when_the_running_one_ends` and `the_issue_is_read_again_before_it_is_parked_and_a_failed_read_ends_the_poll` in dispatch `tests/dispatch_start.rs` keep their names and stand on the served world, the lock held by the test and the ready issue credited as the queue laws plant it; `with_no_owner_the_claim_assigns_nobody`, `the_polls_lock_is_not_passed_on_to_the_cycle_it_starts` and `a_poll_that_finds_the_lock_held_does_not_change_when_it_was_taken` there move with them, for on the plain world they could only pass by refusal; the parked clear law arms the apply's read again, which the fake gives as the second of the pass's several calls, the first being the own read of the ends; and `a_store_that_is_not_installed_or_records_of_an_older_tehas_end_the_poll_with_78` in `tests/dispatch_poll.rs` is retold beside them: its records half stands served again after its reset, as production is, with one line more that without a site and old records in the way the poll still ends at 78 and changes nothing |
| cycle relay gh side (host token ask, gh runner) | retired | `the_relays_gh_turns_the_shims_write_retry_off`, `the_relays_gh_takes_an_input_on_standard_input_with_its_token`, `the_relays_gh_with_no_credential_is_the_exit_status_alone`, `the_relays_gh_runs_nothing_once_its_time_is_up`, `a_token_command_that_hangs_is_given_up_on` and `the_handle_is_given_a_gh_with_the_token_asked_for_this_request` in cycle `src/relay.rs`; `a_served_relay_asks_no_token_and_writes_through_the_port` there retold as `the_relay_asks_no_token_and_writes_through_the_port` for the relay whole, with the refusal's cure words pinned inside it, and `the_relay_gives_the_handle_a_runner_that_runs_no_gh_and_names_the_cure` new beside it; `a_read_only_served_relay_writes_nothing_through_the_port` there retired, its read-only law kept by `a_read_only_instance_relays_nothing`; `a_relay_outlives_the_first_token` in `src/work.rs` retires with the host token ask, the renewer's own laws in `src/renew.rs` standing; `a_relay_that_is_held_up_does_not_hold_up_the_end` kept, its stall moved from a token command to a write handle that runs long |
| retry words classifier of a failed call (the classes, their read from words, the fault read, the outcome parse) | retired | the five cases `a_failed_call_is_an_outcome_in_our_words`, `a_limit_that_names_no_reset_holds_for_the_floor`, `only_the_digits_of_an_http_line_are_a_status`, `one_reading_gives_the_whole_verdict` and `status_agrees_with_what_the_poll_logs` in tehas-core `src/retry.rs`, their sentences held by the kept `the_rate_headers_of_an_answer_say_a_limit_and_until_when`, `a_passing_read_is_asked_once_more_and_a_refusal_never` and `a_reset_the_answer_named_is_kept_and_the_floor_holds_what_named_none` there, and by `a_ports_answer_is_recorded_by_the_kind_it_names` and `the_health_line_of_an_answer_names_its_kind` in `src/github_fails.rs`; `the_line_and_githubs_fault_read_a_failure_alike` there retired with the classifier, the alike reading held by those two; the record of failed calls gains `no_line_names_a_provider` in `src/github_fails.rs`, holding that no line of it names a provider; `githubs_failures_are_told_apart_from_the_requests_own` in `src/end_fault.rs` retired with the classifier: its sentence is held by the typed `an_answer_of_the_ports_is_the_sites_fault_when_the_site_did_not_answer_or_failed` there, and the comment that waited the names pass left with it |
| whose-fault and the retry read out of words (the end fault record, the poll's auto finish, the cycle report's handoff) | retold on typed answers | `a_push_that_failed_on_githubs_side_is_on_record_on_the_results_word` in cycle `src/end_failed.rs` renamed to `a_push_that_failed_is_on_record_on_the_results_words`, losing the whose-fault part, held by the typed core law above; `a_pull_request_refused_is_the_requests_own` there renamed to `a_pull_request_failure_is_told_by_its_step_words_alone`, both its cases saying none, and `the_progress_names_the_step_when_the_result_does_not` kept without its whose-fault part; `a_push_that_failed_502_once_is_finished_on_the_next_poll` in dispatch `src/auto_finish.rs` renamed to `a_push_the_site_failed_once_is_finished_on_the_next_poll` and standing on the typed server answer, `a_pull_request_that_fails_429_three_times_is_left_for_the_ask` there and `a_pull_request_that_fails_429_three_times_stops_after_3_tries_and_is_left_for_the_ask` in `tests/dispatch_auto_finish.rs` renamed to the finish the bound ended, since only that answer is tried again, and `a_422_is_not_retried_and_nothing_is_said` renamed to `a_request_the_site_refused_is_not_retried_and_nothing_is_said`; the words variant of the report's failed write leaves with its one law `a_cycle_with_its_pull_request_failed_only_what_came_after` kept on the typed answer; the record's fixed lines take the words of the design table, and `a_failed_queue_read_leaves_its_kind_for_the_health_record` in `src/read/build.rs`, `adapter_calls_failing_in_the_last_ten_minutes_warn_and_are_counted` in ops `src/health.rs`, `a_failed_snapshot_read_records_the_kind_the_answer_names` in console `src/queue.rs`, `a_cycle_waiting_to_be_finished_has_its_next_try_or_why_not` in `src/status.rs` and `a_list_of_issues_the_site_rate_limited_records_the_limit_it_named` with the stale-read law of `tests/status.rs` stand retold beside the table; the sentence of a step the host did not see names no side and the due asks it first, held by `the_sentence_of_a_record_the_host_did_not_see_names_no_side` and `a_handoff_the_site_refused_still_says_the_requests_own` in `src/end_fault.rs`, by the failed push law of cycle `src/end_failed.rs` which tells its record without a side, and by the two no-side lines of the status law above, while `the_why_holds_only_the_words_of_the_list` and `a_failure_only_the_cycles_result_names_is_never_tried` in `src/end_fault.rs` and `the_auto_finish_reads_the_issue_on_the_ports_or_the_record_waits` in dispatch `src/poll.rs` stand retold beside them |
| GitHub's recorded answers (F-NH6) | retired | the ten samples and the list of recorded exchanges, which the plugin now serves of its own; the nine laws that replayed them, each held in the plugin over its own recordings: `every_graphql_exchange_of_the_plugin_is_the_body_the_gate_sends` by `every_recorded_exchange_replays_through_the_transport`, `each_graphql_exchange_is_keyed_by_the_body_the_host_sends`, `an_http_recording_is_named_by_its_request` and `what_is_not_served_names_a_reason_and_an_issue`; `the_list_fills_the_filter_words_the_question_names` by `the_tickets_list_asks_the_filling_operation_and_keeps_only_the_tickets_its_words_name`, the request naming the persisted operation whose shipped text carries the label and milestone fill; `the_list_holds_every_narrowing_no_word_carries` by `the_walk_keeps_the_filter_from_every_page_it_read`; `board_open_work_holds_a_narrowing_ask` by `an_open_work_filter_of_no_word_is_refused_before_any_request` and `an_open_work_filter_the_page_narrows_is_answered_from_the_page`; `board_work_item_holds_a_narrowing_ask` by `a_work_item_filter_the_page_cannot_carry_is_refused_before_any_request`; `board_closed_work_holds_a_narrowing_ask` by `a_closed_work_filter_the_queue_cannot_carry_is_refused_before_any_request`; `tickets_recent_reaches_the_plugin_with_no_filter_word` by `the_recent_more_is_told_from_kept_past_wanted_never_a_page_word`; `tickets_count_reaches_the_plugin_with_no_filter_word` by `every_string_sent_carries_the_repository_qualifier_first_and_whole`; and `tickets_closed_since_holds_a_narrowing_filter` by `a_closed_since_walk_refuses_a_broad_ask_and_keeps_only_the_tickets_its_words_name` |
| the record of ids' gh road (`ask_site`, the gh token and environment it gave its gh) | retired (tehas-app/tehas-factory#5522): the record asks the adapter's child host alone and refuses where none stands | `the_upstream_record_asks_the_mint_and_not_the_app`, `a_login_gh_does_not_find_is_missing` and `a_failed_call_of_gh_is_named_by_its_exit_and_not_by_its_words` in ops `src/ids.rs`, the child's own `the_child_token_asks_the_mint_once_and_the_direct_road_the_app` holding the mint and the App, and `the_record_starts_no_gh_and_its_refusal_names_the_adapter` new beside them; `the_child_is_the_whole_adapter_beside_the_console_then_the_homes_then_none` there loses the stub's none; `ids_record_with_no_gh_token_asks_gh_with_a_token_made_from_the_key` in console `tests/adapter_app.rs`, and `ids_record_with_no_gh_token_and_no_usable_key_stops_with_78_and_asks_gh_nothing` there retold as `ids_record_with_no_adapter_program_refuses_with_78_naming_the_cure_and_asks_gh_nothing`; `the_upstream_ids_record_gives_gh_only_the_minted_token` in ops `src/github/tests/upstream_tests.rs` retold as `the_upstream_ids_record_asks_the_child_with_the_minted_token`, losing the environment its gh saw, and the gh parts of `the_ids_record_of_the_first_update_from_2_1_takes_the_token_its_updater_kept` and `the_update_gate_leaves_the_process_the_person_environment` there, whose runs ask a child on the ids law's site; `an_update_asks_github_for_the_ids_and_runs_on_when_they_are_the_recorded_ones` in `tests/update_checkout.rs` renamed `an_update_asks_the_adapter_for_the_ids_and_runs_on_when_they_are_the_recorded_ones`, and `a_login_that_no_longer_resolves_stops_the_update_with_78_and_is_named` there told by the child's not-found, the update harness standing that child in every home; the case "a first install with an app and no GH_TOKEN records the ids through the app's token" of `test/install_first_test.sh`; the two cases of `test/install_fresh_test.sh` that stopped on the gh stub's 404 told by a child world without the login; the user-id answers of the gh stubs of `test/lib.sh` and `test/setup_test.sh`, every home of `test/install_lib.sh` holding a child of the fake provider instead |
| host gh shim and the host gh install (`host/shim/gh`, its read-only guard, `bootstrap.sh`'s gh, `GH_VERSION` and `GH_SHA256`) | retired (tehas-app/tehas-factory#5181): a gh on the host is the person's own | `test/shim_read_only_test.sh` whole, its 19 cases and the 20 cases of `test/fixtures/gh-read-only.txt`; the case "the shim runs no gh when no token could be had" of `test/adapter_app_test.sh`, whose cases of `tehas_github_app_env` and env.sh are retold as putting nothing on `PATH` and leaving `gh` the person's; `the_shim_of_a_home_runs_the_gh_of_path` in tehas-core `src/testing.rs`, with `install_gh_shim` and its seven users; `the_upstream_run_stops_when_the_factory_s_shim_is_missing` in ops `src/setup.rs`, with `the_app_gets_its_shim_and_helper_and_loses_a_token` renamed `the_app_gets_its_helper_and_loses_a_token_and_the_path_stays` and `the_upstream_run_gives_its_children_the_shim_and_no_token_of_the_person_s` renamed `the_upstream_run_gives_its_children_the_helper_and_no_token_of_the_person_s`; `a_refresh_finds_the_homes_shim_and_bin_first_and_keeps_the_rest` in console `src/run.rs` renamed `a_refresh_finds_the_homes_bin_first_and_keeps_the_rest`; the gh row of the pinned-tool cases of `test/bootstrap_rukas_test.sh`, and "check reports a tool at another version and exits 1" of `test/bootstrap_test.sh` retold on bun with no row of gh; the gh pin's rows of xtask `src/pins/tests.rs`, whose full-page and refused-read laws read oven-sh/bun; the shim of the setup run's homes in `test/setup_test.sh` and ops `src/github/tests/upstream_tests.rs`, and `test/install_layout_test.sh`'s "a real run removes them, and nothing else in bin" renamed "a real run removes them and the retired gh, and nothing else in bin" |
