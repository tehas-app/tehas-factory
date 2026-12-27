### Changes

- The sandbox base and `bootstrap.sh user` build pi-rukas with steps of their
  own: its prompts, its packages, its bundles and the links Pi finds it by. A
  pi-rukas after 2.2.0, which has no `install.sh`, builds the same way as 2.2.0.
- `bootstrap.sh user` leaves the pi-rukas clone on the commit the factory
  follows, and stops with a plain line when the clone is not on it or holds
  changed files. Before, the installer of pi-rukas 1.1 to 2.2 could move the
  clone to a newer release while it was being installed.
- `bootstrap.sh check` calls pi-rukas `MISSING` when a run stopped before its
  end, and `bootstrap.sh user` then builds it again, also when the clone is on
  the commit already. While `user` builds it, a `pi` started by hand on the host
  has no pi-rukas.
- `bootstrap.sh user` takes away the links in `~/.pi/agent/skills` to skills of
  the clone that pi-rukas no longer has. Your own folders, and your links under
  other names to skills it still has, stay.
- A folder in the place of `~/.pi/agent/extensions/pi-rukas` stops
  `bootstrap.sh user` before it changes the clone, with a line that names it.
