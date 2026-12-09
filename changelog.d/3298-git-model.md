### Changes

- The plugin operator now links all ten `git.*` functions and forwards
  each call to core over the run's channel, under the call's deadline
  (10 s) and the run's grants. Core answers them from its own clone
  with fixed git commands, the left-out files absent at every commit.
  The channel has one version, and a frame that is cut short, carries
  extra bytes, claims more than a cap or holds an argument of the wrong
  shape is refused with a named error. A git path that is a pathspec
  magic is refused, and a call refused by these rules sends nothing.
  `git.head` answers the run's commit, not the clone's HEAD, and `HEAD`
  in any other git call names the run's commit too; `git.status` lists
  tracked changes only; `git.blob` answers missing for a blob no commit
  shows at a path; and a path the channel cannot carry is left out of
  listings (#3298).
