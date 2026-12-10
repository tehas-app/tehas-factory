# The GitHub adapter's replayed exchanges

Three files of tehas-app/tehas-plugin-github, copied byte for byte from
its rc.5 candidate (the line after v1.0.0-rc.4), for the host's replay
law (`console/adapter/src/host/replay_tests.rs`):

| file | from the plugin | sha256 |
| --- | --- | --- |
| `exchanges.json` | `tests/replay/exchanges.json` | `c79d4f614af739c3624d05745ff500bf3f6a4ce22421615c247ee2f9bbba3f66` |
| `routes.json` | `src/routes.json` | `658fff111cce58b4705e5a9e9e2c1a2590a1244d59d7e8fbc1a6ec2a50bd7f6c` |
| `operations.json` | `src/operations.json` | `0ecdefaa550c2ca78d05ac19d4fa2621fbf0247f233821c5d8acb05e3f1e9ede` |

Each graphql exchange names the body the host sends for a port call: the
operation's name and every variable of its route, the owner and the name
from the instance and the rest filled from the typed arguments of the
port call in flight (the plugin's `tests/replay/README.md`, The key). The
law makes the port call the plugin's own replay names for each exchange,
through the real shim and the table the host loads from these files, and
holds the body the gate sends to the exchange's. The law refuses a file
here that is not of the sha256 above, so a new copy changes this table
too.

The plugin's `routes.json` names no port method; the law adds the
`methods` of the reads it replays, each to the operations the plugin
serves it with, and changes nothing else.
