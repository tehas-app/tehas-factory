### Changes

- `tehas update` now holds when its hold file `state/update-hold` cannot be
  read. Before, only a missing file meant no hold and a file that was there
  but unreadable, such as a dangling link or one below a plain file, let a
  plain update run when a person meant to hold it. A file that is there is a
  hold whatever its text; only its absence lets the update through.
