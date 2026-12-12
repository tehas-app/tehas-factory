### Changes

- The plugin operator links `model.chat` and forwards each call to
  core over the run's channel, under the run's grants. The run waits
  for the answer at most 300 s, and no longer than the run has left;
  core's own call to the model has its fixed 300 s bound. A call that
  answers in time gives back what it reserved and did not use; a call
  that failed, or that the run stopped waiting for, keeps its
  reservation spent; a call that never started gives back its whole
  reservation; a model answer with no usage figures keeps its whole
  hold, the prompt's tokens beside the ask, and gives nothing back. The
  whole call is held before it is sent: the prompt's
  tokens (its bytes over three, rounded up) beside the token ask, and a
  call that is more than the run has left is refused with `budget` and
  sends nothing and reserves nothing, and a token ask over 16384 is
  refused too. Core answers it with the instance's own model and key,
  which never travel on the channel. A prompt is at most 64 messages
  of 1 MiB together; a call refused by these rules sends nothing and
  spends nothing (#3298).

### Adopter action

Nothing to do. Nothing changes on a host until the operator's run
wiring lands: neither end of the model call is wired into a plugin
run yet.
