### Changes

- The plugin operator links `model.chat` and forwards each call to
  core over the run's channel, under the run's remaining time up to
  300 s and the run's grants. Core answers it with the instance's own
  model and key, which never travel on the channel. A prompt is at
  most 64 messages of 1 MiB together; a call refused by these rules
  sends nothing and spends nothing (#3298).

### Adopter action

Nothing to do. Nothing changes on a host until the operator's run
wiring lands: neither end of the model call is wired into a plugin
run yet.
