### Changes

- With pi-rukas 2.3, a lean pull request whose checks passed and that GitHub
  still holds waits in `tehas:awaiting-merge`, and the comment on the issue says
  what it waits for: the required checks that have not reported, by name, or
  that lean could not read which checks the branch requires.
- The manual says how far to lower `TEHAS_CHILD_TIMEOUT` when
  `TEHAS_WORK_TIMEOUT` is lowered, now that a ticket runs two sessions under
  lean. The defaults stay.
