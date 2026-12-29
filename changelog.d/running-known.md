### Changes

- `tehas status --json` says with `runningKnown` whether `running` holds every running cycle. `true` beside an empty `running` means that no cycle runs. `false` means that which cycles run could not all be read, and `state` is then never `pass`. The field is left out when that cannot be told, as when `stale` is `true` (#5939).
