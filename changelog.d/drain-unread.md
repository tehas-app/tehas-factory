### Changes

- `tehas drain` no longer says `drained` when it could not read which cycles run. It says `not drained:` with the reason, `drained: false` with `--json`, and exits 3. `tehas config` does not lower the memory of the containers then (#5939).
