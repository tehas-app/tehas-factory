### Changes

- `tehas drain` asks the state store too, and says `drained` only when no cycle holds its lock and the store has none without an end. The folder of the locks can be gone while a cycle runs. A cycle that was killed keeps the drain at `not drained`, with its number, until its record is ended, by a poll or by `tehas stop <issue>`; `--wait` waits for that. A store that cannot be read is `not drained` as well (tehas-app/tehas-factory#5939).
