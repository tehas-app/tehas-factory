# The GitHub adapter's replayed exchanges

Three files of tehas-app/tehas-plugin-github, copied byte for byte from
its v2.0.0-alpha.6 (the plugin's commit
ae3bae1374b0f4b8a57b7403fe0ff657e3c22086) and kept with it, for the
host's replay law (`console/adapter/src/host/replay_tests.rs`).
The copy of the operations list is the corpus the adapter ships: the
corpus's own laws stand at the plugin now, and the copy keeps every
byte as the row below says. The documents that joined the corpus at
the corpus join, DeltaIssues, BoardClosed and BoardClosedClosers,
BoardTarget and BoardTargetClosers, IssueCommentEdits and TagsByTime,
stand in it with the plugin's bytes. The copy of the exchanges leaves
out the three rows of the marked ticket reads, which wait for their
wiring unit and ask no call of the host; apart from that the copies
are the plugin's files:

| file | from the plugin | sha256 |
| --- | --- | --- |
| `exchanges.json` | `tests/replay/exchanges.json`, without the three rows that wait for their wiring unit | `65b3a6ab28f4b423305a8d61d6e65173aa23113bab877f7f3c1059725f8393e6` |
| `routes.json` | `src/routes.json`, beside the words rows of the history's kinds | `01ea19f44a2041c41a7e900876feb12b57378ae5d3f1f82bc276a44e9416748a` |
| `operations.json` | `src/operations.json`, as the shipped corpus | `f64d76ef36022d3e1b22d3507825d4552d8348ba424ec01748eac2f54605f3c4` |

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

The plugin's `routes.json` carries the registry's methods as they were
written, each with the operations the plugin serves it by; a law holds
that the unvetted table begins no request and sends nothing. For the
replayed reads the law reads the routes on its own entry: the table
takes its `methods` from the vetted entry alone, a persisted variable
no exchange fills or sends comes from the port call rather than the
component (the search word `q` among them), and its sink routes stand
as written. Each replayed read's
port method with the operations the plugin serves it with, the port
methods of the two search reads (`tickets.recent` and `tickets.count`,
which now reach the plugin with no filter word of the shim), the port
methods of the hold laws (`tickets.closed_since`, `board.open_work`,
`board.work_item` and `board.closed_work`), each with an operation its
plain call fills, which is the law's own choice and not the plugin's,
and the ticket read `tickets.ticket` with the plugin's own first-issue
read, whose exchange rides the digests until its wiring unit joins it.
Every method it adds asks no credential and no write.
