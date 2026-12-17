# The GitHub adapter's replayed exchanges

Three files of tehas-app/tehas-plugin-github, copied byte for byte from
its rc.5 candidate (the line after v1.0.0-rc.4) and kept with it, for
the host's replay law (`console/adapter/src/host/replay_tests.rs`).
The copy of the operations list follows the corpus the adapter ships:
it was re-taken byte for byte from that corpus, which stands byte for
byte too at the plugin's line
b23bd13bdf2684d6c77f50ee7ee1e418a32261b0, and the one exchange key
that named the ticket list document moved with that corpus's revision;
nothing else in the two copies changed:

| file | from the plugin | sha256 |
| --- | --- | --- |
| `exchanges.json` | `tests/replay/exchanges.json`, with the one moved key | `56af1340fd504cec099eca90ac61403585268eb9481bde454fc29efa8c61dfd4` |
| `routes.json` | `src/routes.json`, beside the words rows of the history's kinds | `ab8a76143cbfdcc20a9938bfc7c7977737f30cb0db9b442cc54a790ae08391a4` |
| `operations.json` | `src/operations.json`, as the shipped corpus | `d39eb7f537d310a5abd53d00891317313e2f8e28a1b14d5d33dfa70a8a0a50d9` |

Each graphql exchange names the body the host sends for a port call: the
operation's name and every variable of its route, the owner and the name
from the instance and the rest filled from the typed arguments of the
port call in flight (the plugin's `tests/replay/README.md`, The key). The
law makes the port call the plugin's own replay names for each exchange,
through the real shim and the table the host loads from these files, and
holds the body the gate sends to the exchange's. The law refuses a file
here that is not of the sha256 above, so a new copy changes this table
too.

The copy of `routes.json` carries the words rows of the history's kinds
on each route with a `types` variable: the shim names the kinds in the
caller's own words, and the host's fill turns them into the site's item
type names by these rows. The plugin files the rows in its file named
`src/routes.json` with its own tool, and the copy will stand byte for
byte with the plugin again then.

The plugin's `routes.json` names no port method, so the host loads it as
it is and routes nothing; a law holds that. The replay law adds one
`methods` object to it and changes nothing else, its sink routes
included: each replayed read's port method with the operations the
plugin serves it with, the port methods of the two search reads
(`tickets.recent` and `tickets.count`, which now reach the plugin with
no filter word of the shim), and the port methods of the hold laws
(`tickets.closed_since`, `board.open_work`, `board.work_item` and
`board.closed_work`), each with an operation its plain call fills,
which is the law's own choice and not the plugin's. Every method it
adds asks no credential and no write.
