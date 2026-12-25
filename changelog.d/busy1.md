### Changes

- A planning turn that the upstream refuses a token as busy waits 62 seconds
  and asks once more, where it parked the issue at once before. The upstream
  mints once a minute for a scope. Every other refusal ends the turn at once,
  as before.
- Before it asks again the turn looks again. If the issue was closed or held,
  or `tehas:planning` or `tehas:ready` was taken off meanwhile, or the epic
  that its approval came from was closed, held or lost the label, `tehas plan`
  exits 6 and the dispatcher ends the session, with no label for a person and
  no comment. If the factory was paused or limited, or the issue or its epic
  could not be read, it exits 75 and the dispatcher runs the turn at a later poll.
- A first planning turn that waits to run does not start while the limit holds
  new planning turns.
- `tehas dev` does not wait: it says to run it again in a minute.
- `tehasbot adapter-token --session` exits 5 where the upstream is busy, also
  for an ask that the minute after a busy answer holds off. It exited 1.
