### Changes

- The plugin operator now links all ten `git.*` functions and
  `model.chat` and forwards each call to core over the run's channel,
  under the call's deadline (10 s for git, the run's remaining time up
  to 300 s for the model) and the run's grants. Core answers the git
  rows from its own clone with fixed git commands, the left-out files
  absent at every commit, and `model.chat` with the instance's own model
  and key, which never travel on the channel. The channel has one
  version, and a frame that is cut short, carries extra bytes, claims
  more than a cap or holds an argument of the wrong shape is refused
  with a named error. A git path that is a pathspec magic is refused,
  and a prompt is at most 64 messages of 1 MiB together; a call refused
  by these rules sends nothing and spends nothing. `git.head` answers
  the run's commit, not the clone's HEAD, and `HEAD` in any other git
  call names the run's commit too; `git.status` lists tracked
  changes only; `git.blob` answers missing for a blob no commit shows at
  a path; and a path the channel cannot carry is left out of listings
  (#3298).
