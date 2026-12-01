# The tests run the git program through one name in the core testing module (#3744)

`GIT_BIN` joins `DENIED` and `UNREACHED` in `console/core/src/testing.rs`
as the one owner of the git program name for the tests; `UNREACHED` names
it there too. The update harness (`console/tests/update/mod.rs`) re-exports
it, as it now does `SYSTEMCTL_BIN` since #3743. The console test cases and
the cycle, mcp and dispatch test crates import it from the owner directly.
The rider harness (`console/tests/common/mod.rs`) holds no re-export:
clippy compiles each of the package's test binaries separately under
`-D warnings`, and a re-export that only some binaries use is an unused
import in the rest (it passed for `SYSTEMCTL_BIN` only because the
harness's own `STUBS` table names it). Importing the owner from the cases
keeps the same one-owner rule, and is what the cycle, mcp and dispatch
tests already do, their commons being held (the commons of
`console/cycle/tests` and `console/dispatch/tests` are on the private-set
hold list; the cycle's own `work` and `index` harness modules import it).

45 places folded: `Command::new("git")` sites, the name args of `stub` and
`calls`, `which` sites and one path join, across `console/tests` (api,
export, history, dev, status_platform, status_health, preview_network,
store_paths, repo_name, console_run, update, update_push, clean, preview),
`console/cycle/tests` (finish, internals, work_host,
work_refresh_judge, work, index), `console/mcp/tests` (git, serve) and
`console/dispatch/tests` (dispatch_guard).

Kept readable, as the PM ordered: only the program name moved to the owner.
Expected texts that name git as their subject (the failed-push messages, the
merge-tree usage line, the expected fetched-call binding), assert messages,
stub script bodies that call the real git and directory names that happen to
be git stay as words.

`git-argv` measures 229 on this head: `architecture.toml` lowers its max to
229 with the why kept.

## Closes #3744 items (the PM's order, 2026-12-01)

- The systemd-calls why's untrue clause about the update tests'
  expected-calls binding is corrected, and its stale split recount now reads
  console/tests 16 and console/core 6 on this head.
- `docs/architecture.md` says 229 and 198 (was 274 and 257 at :291, :394,
  :396).
- The remaining items stay for the PM to route: the held commons of the
  cycle and dispatch test crates keep their literals until the hold lifts
  (2 + 4 + 1 places in `console/cycle/tests/apply.rs`,
  `console/dispatch/tests/common/mod.rs`, `dispatch_checkout.rs` and
  `console/tests/state.rs`), and `DENIED` in `console/core/src/testing.rs`
  still lists the names.

Adjacent, not touched here: the docs still say docker-argv 414 (:291, :395)
while the toml max is 407. A separate low for #3643 or the train.

## Note on the last commit

It holds the floor lowering, the docs figures and the corrected
systemd-calls why together, as one logical change to the two floor files.

## Gate

Ran on head GATE_HEAD (verify.sh and architecture.py --force --base origin/refactor/coding-standard-v2, one log /mnt/bulk/work/wt/tehas-pub-git-argv/notes/gate-1.txt):

```
GATE_VERIFY
GATE_ARCH
```
