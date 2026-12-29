### Changes

- `TEHAS_MCP_CHECKOUT` takes no folder in `~/tehas/work` or
  `~/tehas/dev`, which belong to the cycles and the sessions: the MCP server and
  its fetch stop with 78 and say so. A linked worktree is refused the same way.
- One function asks git for a person's own name and mail address.
- tehas runs no git hook and no file system monitor of `~/tehas/platform`, the
  product checkout and the pi-rukas clone when it works in them. The other programs
  that your git settings name still run there: ssh, a credential helper, gpg, a filter
  or a merge driver.
- A fetch or an update by tehas of such a checkout brings no submodule up to date.
  Your own `git fetch` does. A cycle's workspace has no submodules.
- Where a product's settings say `push.recurseSubmodules=check` or `on-demand`, a
  push by tehas looks into no submodule and pushes none. Your own `git push` does.
- `bootstrap.sh check` prints a note when the host's git is newer than the newest
  one that tehas was tried with. It does not change the exit status.

### Adopter action

- If `TEHAS_MCP_CHECKOUT` names a folder in `~/tehas/work` or `~/tehas/dev`, make
  a clone of the product somewhere else and name that. Do the same if it names a
  linked worktree. Then run `systemctl --user restart tehas-mcp.service`.
  `systemctl --user status tehas-mcp.service` shows it running, and an agent with
  a full key is served `factory_git_log` again.
- tehas runs none of your own git hooks in `~/tehas/platform`, in the product
  checkout and in `~/tehas/repos/pi-rukas`. If you need what one of them does, run
  it by hand.
- If you keep the submodules of the product checkout laid out, bring them up to
  date yourself after tehas has moved it: `git submodule update --init --recursive`
  in that checkout.
