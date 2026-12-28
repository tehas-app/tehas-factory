### Changes

- `tehas top` draws no screen any more, and its `--json` prints no snapshot. The old name stays valid until 3.0, with its flags; it does nothing then and says so once, on standard error, with exit 0. `tehas status` shows the factory, its queue and its cycles, `tehas console <issue>` one cycle, and the system's own `top` the load of the host.

### Adopter action

Take `tehas top` out of your scripts. A program that read `tehas top --json` reads `tehas status --json`, and `tehas console <issue> --json` for the console of a cycle.
