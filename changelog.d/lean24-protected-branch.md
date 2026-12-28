### Changes

- From pi-rukas 2.2.1 on, a lean pull request whose checks passed and that GitHub
  still holds waits in `tehas:awaiting-merge`, as it did with 2.2.0. The comment on
  the issue says that lean could not read which checks the branch requires,
  because the `gh` of a cycle does not answer that yet: look on the pull request
  whether a required check has not reported or only an approval is missing.
- The manual says how far to lower `TEHAS_CHILD_TIMEOUT` when
  `TEHAS_WORK_TIMEOUT` is lowered, now that a ticket runs two sessions under
  lean. The defaults stay.
