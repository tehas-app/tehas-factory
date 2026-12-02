### Changes

- `tehas config set TEHAS_MAX_CYCLES=N TEHAS_SLICE_CONTAINERS=N` changes the counts of a running factory. It checks every value, the settings as they will be and the slice's room before it writes, keeps every other line of `instance.env`, and asks for a poll. A raise of `TEHAS_SLICE_CONTAINERS` that would lower the container ceiling while a cycle runs is refused with 75 and writes nothing. Nothing running is stopped. It writes plain lines only: when `instance.env` sets a count on more than one line or inside a larger command, it refuses and writes nothing, and you edit the file by hand.
- `tehas status --json` has `capacity`: the counts the last poll ran under and one container's memory ceiling. `tehas status` shows them on a `counts` line, and `tehas api` lists the feature `config-set`.
- `tehas setup` now stops with an error on an `instance.env` or `~/.config/tehas/env` that is not UTF-8 text, and leaves it as it was. Before, it read such a file as empty.

### Adopter action

To run more cycles on a machine that grows: grow the machine and check that the slice shows the new size, then run `tehas config set`. A program that renders `instance.env` for a factory writes both counts itself, or its next push takes back what the command set.
