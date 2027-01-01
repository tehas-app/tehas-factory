# Spec: the factory's read interface

**Status**: proposed, 2026-12-24. For release 2.4, and built in parts: no release has it yet.
Read once for correctness and three times for security. All readings are taken in.
Tracked as tehas-app/tehas-factory#5936.

## Purpose

A factory answers its readers today over MCP, a protocol made for AI agents.
Most of its readers are programs. From 2.4 a factory also answers plain JSON
over HTTPS, on a port of its own. Programs move to it step by step. MCP keeps
working through 2.x, is announced as going away in 2.4, and leaves in 3.0.

This page settles the routes, the refusals, the keys, the certificate, how
versions mix, and how the work is tested and split.

Evidence is given as `file:line`. For this repository it is the `v2.3` branch
at `7275e48c1`. For tehas-app/tehas-industry, the main reader today, it is its
`v2.3` branch at `84c9a6b69` and is marked "industry".

## Decided before this page

- HTTPS only, on a port of its own. Nothing answers over plain HTTP there.
- Read only. No route changes anything.
- MCP's address, keys and answers do not change in 2.x.
- MCP is deprecated in 2.4 and removed in 3.0.
- Keys are small: each has named rights and an end date.
- The factory makes its own certificate. A reader learns it over the command
  channel it already trusts, and accepts no other.
- When a read fails, the reader stops and says why. It never falls back to
  plain HTTP or to MCP.
- A feature word tells a reader whether a factory has the interface.

## The shape of it

**One code base, a server of its own.** The read server is a second program,
`tehas-read`, built from the same crate as `tehas-mcp`. It calls the same
functions, so both doors give the same facts. It runs in its own container,
with no network, and in its own unit, `tehas-read.service`.

The reasons for a server of its own, and not a second port of `tehas-mcp`:

- MCP's container arguments, keys and restarts stay as they are. Two tests pin
  those arguments (`console/ops/src/mcp.rs:619`, `console/tests/mcp.rs:515`).
- `tehas-mcp` does not start without an MCP key (`console/ops/src/mcp.rs:77`).
  A factory that has no MCP key any more must still be readable.
- Each has its own memory (256 MB), its own 32 connections
  (`console/mcp/src/main.rs:61`) and its own places for logs
  (`LOGS_AT_ONCE` in `console/mcp/src/logs.rs`). One cannot starve the other.
- A bad certificate stops the read server alone.
- The TLS code is in one program only.
- In 3.0 the removal is a deletion, not a rebuild.

**How it is run.** As `tehas-mcp` is run today (`console/ops/src/mcp.rs:215`):
a read-only container, no capabilities, no new privileges, 256 MB, the login user's
ids. It may have 128 processes and not 64, because each of its 80 connections has a
thread. It has no network, a limit on its processor time
and a bound on its log, see below. The unit's command is
`tehasbot read serve`. The container gets the program file, the four folders of this
table and a folder with one socket, which is described below. All are read
only. That does not close a socket or a named pipe that lies in one of them: the container
can connect to the one and write into the other. So none of the four may hold one, and
`tehasbot read serve` ends with 78 and names it when it finds one at the start:

| Folder on the host | What it is for |
| --- | --- |
| `~/tehas/live` | status, issues, endings |
| `~/tehas/mcp` | the snapshot of runs. The folder also holds the tickets that MCP answers from, with bodies and comments. No route here reads those, so an empty folder (`--tmpfs`) lies over `mcp/tickets`. The counts of how runs ended and the report of the last fetch of the shared checkout are single files beside the snapshot, and no mount hides those: each is replaced by a new file |
| `~/tehas/logs` | the logs, the events, the decisions |
| `~/tehas/read` | the keys' hashes and the certificate, new |

**The links in the answers come from a file.** The server has no way to the adapter. A link
needs no request to the code host, so the host makes them: each `tehasbot status`
asks the adapter for the links of the issues and pull requests that the snapshot of runs
names, and writes `~/tehas/mcp/links.json`, beside that snapshot, with the repository's name.
It runs after a poll that changed the queue, when a cycle ends, and at the start of a poll when
the last status is five minutes old.

- A link is made of that name and a number, and of no text of an issue or a run.
- The server gives a link only while the file names the same repository as the status. A file
  that is missing or does not read costs the links and no answer.
- A run that is newer than the last status has no link until the next one. A status waits 2 s
  for links at most, however the adapter hangs, and leaves the rest to the next.
- A call to the adapter that gives no address changes no link that is there. It ends the asking,
  and the log of the poll says so. Only another address than the kept one takes the kept ones out.
- The health check says nothing of links. Nobody decides by one, and a factory without an adapter
  has none.
- With the interface off no link is asked for, and there is no file.

The shared checkout is not mounted, because no route needs it.

**No network.** The container is started with `--network none`. It has one unix
socket and nothing else: that of the part on the host, which is
described next. It can open no connection to the host's own ports, a model endpoint,
another container, the local network or the internet. The end-to-end run holds this and
is red when any connection is accepted.

Docker's own seccomp and AppArmor profiles stay in force. The test of the pinned
arguments fails on `seccomp=unconfined`, on `apparmor=unconfined`, on `--privileged` and
on an added capability. A vsock is no part of a network that `--network none` takes away,
and on a rented machine it can lead to that machine's own host. Docker's seccomp profile
is what refuses it, so the end-to-end run also tries to make a socket of family 40.

**The part on the host.** Someone must listen on port 8083 and bring the connections
into the container. That is a small program of its own, `tehas-read front`, on the host
beside the container:

- **It copies bytes.** It never passes a connection itself, its descriptor, into the
  container. A connection made on the host stays in the host's network wherever it is
  passed, and someone who took over the container could connect it anew to a port of the
  host. (The trial did it, from a container without a network.) TLS is not opened by this
  part.
- **Nobody can take its connections from it.** Whoever is connected to a unix socket can
  ask the kernel for a handle on the process at the other end. With that handle the
  container could copy the descriptors of this part, its listening port among them,
  because both run as the same user. Seccomp, AppArmor and Yama each refuse that. This part
  does not lean on them: before it opens a socket it tells the kernel that it may not be
  traced (`PR_SET_DUMPABLE` 0).
- **It listens on both sides.** It opens the port and one unix socket, in a folder of
  mode 0700 that holds this socket alone. The container gets that folder read only and
  connects from the inside, one connection for each that it is ready to serve. The
  server keeps 16 spare ones waiting at all times, also when its pools are full. It
  takes the new connection first and then makes room for it. Never the other way
  round: in a folder that the container may write, it could put a link to
  another socket in the place of its own. The part asks for the uid at the other end
  and takes the factory's user only. It keeps at most 32 connections of the container
  waiting and closes each further one at once. It takes at most 32 new ones before it
  looks at its other work again, so a container that connects without end does not stop it.
- **It is small.** It runs as the factory's user, because nothing else is there without
  root. It opens no file, holds no key, takes no word from a client and looks at no byte
  that it copies.
- **It says the caller's address.** Before the first byte it gives the server one fixed
  line with it. The server believes that line from this socket only, uses it for the
  strangers' pool, and never writes it to a log.
- **It has 128 places**, more than the 80 of the server, so the server decides who goes. The
  spare ones that wait do not count. If all 128 are taken, those that are closing go
  first, and only then the oldest connection of the address that holds the most. When no
  connection of the container waits, a new one is closed at once and not queued.
- **It holds little.** The buffer is 64 KiB each way, so a slow reader meets the server's
  time limit and fills no memory here. The unit has a bound on memory, and one on processor
  time, half of one processor. In the trial 1000 new connections a second took a twentieth
  of one.
- **The server decides when a connection is over.** When it has written its answer it ends
  its own direction only, and waits for the client's end inside the same time limit. Then
  it closes. This part passes the end of the answer on when all of the answer has gone out.
  When the server has closed the connection whole, or is gone, the client's side is closed
  within 2 s, and what it has not taken by then is dropped. This part looks for that also
  while it cannot write to the client. A client that ends its own direction after its
  question still gets its answer: that end starts no clock, and the server's limit alone
  decides. So a place at the server is held no longer than the server's limit, and one here
  no longer than that and 2 s.
- **It writes counts only**, one line a minute.

**One unit for all.** `tehasbot read serve` makes the checks of this page, starts the
container and the part on the host, and writes the kept log and the time (see "The
access log" and "An old state is noticed"). If the container or the part on the host
ends, the other is ended too, the open connections and the port are closed, and systemd
starts all of it again. A 78 is passed on and is not started again. A mount holds a folder and
not its name. So `tehasbot read serve` knows the four folders by device and inode from before
the container starts, and looks at once and then each minute: when another folder stands under a name, it
closes the port and ends with 1, and the new start judges the new folder and mounts it. A folder
that a person exchanges and puts back within one start is not noticed. The health check
asks through port 8083, so it sees every part.

The container belongs to Docker and not to the unit. When the unit's own process is killed
hard, nobody ends the container for it. So the server ends by itself when it could not
connect to the socket of the part on the host for 3 s, that part asks the kernel to end it
with its parent, and each start first removes a container of this name that was left. A
container that stands still (`docker pause`) ends nothing and keeps the port open without an
answer. Only the health check sees that.

**Processor time.** At most two processors, and at most half of the host's, by
`--cpus`. On a host with two processors that is one.

**Its log.** `--log-opt max-size=10m` and `max-file=2`, as the way-out proxy and the
previews have (`console/core/src/egress.rs:294`, `console/src/preview/build.rs:134`).

**What the mask needs.** The mask hides more than fixed patterns. It must be told
what this host's private words are. The container gets both things that
`tehas-mcp` gets, made by the same functions (`console/ops/src/mcp.rs:366`):

- **The host's private names**, each as one `--private` argument: the host
  aliases, the hosts of the model endpoints and the bot's email. They are names
  and no secrets. As with MCP, another account on the host may see them in the list
  of processes.
- **The salted sums of the host's secret values**, in the environment variable
  `TEHAS_MCP_MASK`, given to Docker by name and never as an argument. The server
  hides those values and never holds them.

Without them a log would show here what MCP hides. So the server does not start
without `TEHAS_MCP_MASK`, or with one it cannot read: it ends with 78. The MCP
server does start without it and masks by the patterns alone
(`console/mcp/src/main.rs:243`). That stays as it is.

That variable alone does not show that anything is hidden: a line with the salt and
no sums is valid and hides nothing (`console/core/src/mask/sums.rs:329`), and a
model file that cannot be read adds nothing and says nothing. So
`tehasbot read serve` says at each start how many values it masks. It ends with 78
when a file that secrets come from is there and cannot be read.

Both are made when the unit starts. A secret or a name that is added or changed
later is hidden only after `tehas-read.service` is started again. The health file
warns when one of those files is newer than the server's start.

The container gets nothing beside what this section names. A test pins the whole
list of arguments, these two, the bounds and the mounts among them, as for MCP.
Its standard output and input are two pipes to `tehasbot read serve`. On the one it says
which key asked for what, on the other it hears whether a log may be given ("The access
log"). When its output ends, nobody could write down who reads a log any more, so the unit
ends with 1 and is started anew.

**The setting.** `TEHAS_READ_SERVER`, `on` or `off`, off when unset. Like every
switch it takes `1` and `0` too (`console/core/src/settings/rules.rs:50`). It is a
host setting in `~/.config/tehas/env`, like `TEHAS_MCP`. It is not called
`TEHAS_READ`, because `TEHAS_READ_ONLY` is there already and means something else.
The port is 8083, on the address `TEHAS_HOST_ADDR` names, else on the loopback. 8080
and 8081 are the edge's, 8082 is MCP's and 8095 is the plugin gate's when nothing
else is set.

- **Switching it on** is two steps, as for MCP: the line in `~/.config/tehas/env`,
  and `systemctl --user enable --now tehas-read.service`. `tehas config set` does
  not take this setting. It takes two counts only.
- **While it is off**, `tehas read-key` and `tehas read-cert` work all the same, so
  the keys and the certificate can be made first. When more than an hour goes by before
  the unit starts, `tehas read confirm` comes before it, see "An old state is noticed".
- **Switching it off while it runs** closes the port within about a minute: the look of
  each minute reads the setting again, and the unit ends with 0 and stays stopped.
- **When the plugin gate has the port.** `TEHAS_PLUGIN_GATE_ADDR` may already name
  port 8083. Only 8080 and 8081 are refused there
  (`console/core/src/settings/rules.rs:792`), and a minor release must not begin to
  refuse a setting that worked. So the gate keeps the port. With `TEHAS_READ_SERVER`
  on, the read server does not start: it ends with 78 and names both settings, and
  the health check says so. The operator moves the gate to another port.

**What must be on.** Runs, stop reasons and the logs of a run that has ended come
from, or are found by, the snapshot that the analytics program writes
(`call` in `console/mcp/src/logs.rs`). With `TEHAS_ANALYTICS` off there is no snapshot
(`console/src/publish.rs:1`). Those routes then answer `no-source`. The logs of a
cycle that is still running, and all other routes, work without it.

## The routes

Every route is `GET`. Every answer is one JSON object with `"api": 1`, in
camelCase, and a field with no value is left out, as in all of tehas's JSON.
`/v1/` in the address and `"api": 1` in the answer are the same version.

| Route | Parameters | Right | Same facts as |
| --- | --- | --- | --- |
| `/v1/status` | none | `status` | `factory_status` |
| `/v1/issues` | `stage` | `status` | `factory_issues` |
| `/v1/endings` | none | `status` | `factory_endings` |
| `/v1/events` | `after`, `limit` | `events` | `factory_events` |
| `/v1/decisions` | `limit` | `events` | `factory_decisions` |
| `/v1/runs` | see below | `runs` | `factory_sessions` |
| `/v1/runs/{id}` | none | `runs` | `factory_session` |
| `/v1/issues/{n}/stop` | none | `runs` | `factory_park` |
| `/v1/runs/{id}/logs/{file}` | `offset`, `bytes` | `logs` | `factory_log` |

Nothing of ours reads `/v1/issues` and `/v1/endings` today. They are here
because a dashboard key of MCP may read exactly these two and the status
(`console/mcp/src/tools.rs:622`). Without them such a reader would lose
something in 3.0 with nothing in its place.

A parameter the route does not know, or one given twice, is refused. A
misspelt filter must not look like an answer to the question asked.

### The answers

The fields are those of the tool's answer today, with the same names and
meanings. They are recorded under `api/`, in the `tool <name> answer` lines of
the surface lists. The differences are these:

| Route | Fields at the top | Different from the tool |
| --- | --- | --- |
| `/v1/status` | `status`, `output`, `time`, `stale`, `generatedAt`, `repo`, `paused`, `planning`, `limit`, `queue`, `cycles`, `demand`, `platform`, `harness`, `hostMessages`, `manager`, `hold`, `held` | `rukas` is left out: it is a frozen name that has not been answered since 2.1 |
| `/v1/issues` | `generatedAt`, `queued`, `planning`, `running`, `awaiting`, `stopped`, `completed` | none |
| `/v1/endings` | `endings`, `failed` | none |
| `/v1/events` | `events`, `next`, `gaps`, `more` | none |
| `/v1/decisions` | `decisions`, `whole` | with no `dispatch.log` yet, the list is empty and `whole` is true. The tool gives an error |
| `/v1/runs` | `days`, `stale`, `runs`, `next`, `leftOut` | the list is `runs`, not `sessions` |
| `/v1/runs/{id}` | `stale`, `run` | the object is `run`, not `session` |
| `/v1/issues/{n}/stop` | all of `factory_park` | the field `provider` is `providerOutage`, as in a run. It stands under `provider` too, always the same, deprecated and gone in 3.0: v2.4.0-alpha.3 had that name |
| `/v1/runs/{id}/logs/{file}` | `id`, `file`, `size`, `offset`, `next`, `text`, `unfinished` | `gzipBytes` and the compressed form are left out. `bytes` may be 0 |

"Run" is the word the routes use, so the answers use it too. Everything inside
a run keeps its name.

`workOrder` stands in the schemas of status, events, runs and one run, marked as
being built, as in the tools' schemas today (`console/mcp/src/tools.rs:119`). No
answer has it until the release that brings work orders fills it for both doors.

**Missing and empty are two things.** A file that is always there on a working
factory, such as the live files and the snapshot, gives `no-source` when it is
missing. The dispatcher's log is different: a new factory has none until its first
poll. With no such log, events and decisions answer 200 with an empty list. A log
that is there and cannot be read gives `no-source` on both, and so does a folder of
logs that is not there. A stop reason is answered without that folder too: its `result`
is `gone`, as the tool says.

**The status says what it does not know.** An empty list of cycles, a count of nought
and a field left out all read as none. So whoever finds a field empty also says when
its source could not be read. The health run names such fields in `checks.unknown` of
`live/health.json`, and the server leaves a named field out and answers `stale` true.
It does not look at the source itself, which can be whole again by then. It does so
only for `hold` and `held`, whose file it reads itself. The tool `factory_status` has
no such mark, and says `stale` true where the running cycles could not be read. There
the health run warns and says so too, so neither
answer has `status` `pass` then.

### Parameters and paging

| Route | Parameter | Values |
| --- | --- | --- |
| `/v1/issues` | `stage` | `queued`, `planning`, `running`, `awaiting`, `stopped` or `completed`; all of them when left out |
| `/v1/events` | `after` | the `next` of the answer before; the newest events when left out |
| | `limit` | 1 to 500, 100 when left out |
| `/v1/decisions` | `limit` | 1 to 200, 50 when left out |
| `/v1/runs` | `issue`, `kind`, `outcome`, `failureKind`, `how`, `image`, `tehasVersion`, `rukasVersion` | as the tool takes them |
| | `limit` | 1 to 200, 50 when left out |
| | `before` | the `next` of the answer before |
| `/v1/runs/{id}/logs/{file}` | `offset` | a byte of the masked log, 0 when left out |
| | `bytes` | 0 to 1048576, 1048576 when left out, as for the tool |

A list has more when it gives `next`. The events always give `next`, and
`more` says whether to ask again at once. The events' marker holds only
letters, digits and dots (`console/mcp/src/events.rs:75`), so it goes into an
address as it is. A reader treats every marker as opaque.

A marker from MCP is good here, and the other way round. The same code reads
both, and both doors have the same mask. The mask matters, because the marker
holds a hash of masked bytes (`console/mcp/src/events.rs:106`). A reader that
changes doors keeps its place in the events. If a secret was added and only one of
the servers was started again since, the hash can differ. The reader then gets the
log again from its start, with the log named in `gaps`. It may see an event twice.

`before` names a run. When that run is no longer kept, the answer is `old-marker`,
and the reader starts the list again without `before`.

`{id}` is a run's id, like `work-12-1792485967`. A cycle that is still running has
no run yet, and has an id of its own.

- **What it is.** `work-<issue>-<start>`. The start is in seconds since 1970. The
  status gives the cycle's `startedAt` as text in UTC, so the reader converts it.
- **Where it is good.** On the log route only, as with the tools today. One run,
  `/v1/runs/{id}`, answers `no-run` for it, because the run is written when the
  cycle has ended. What is known of a running cycle is in the status.
- **When it ends.** The id goes with the cycle. The run that is kept has another
  id, with a somewhat later start (`running` in `console/mcp/src/logs.rs`). A reader that
  follows a log then gets `no-run`, though the run is kept. It asks
  `/v1/runs?issue=<issue>&kind=work&limit=1` and goes on with the id it finds
  there. The list is written at each poll, so the run can be missing for a few
  minutes. The reader takes a run only if its start is not before the cycle's, and
  otherwise asks again later.

The tool's second way to name a log, by issue number, is left out, because the
status gives what makes the id.

`{file}` is a word and never a file's name. A work run has `transcript`, `err`,
`preflight`, `console`, `result` and `dispatch`. A planning turn has
`progress`, `result` and `dispatch`.

### Logs

**A log is read in parts.** One answer holds at most 1 MiB of text. The whole
log is read by following `next`. There is no route for the whole log in one
answer. The tool's compressed form exists, but the only caller in the industry
wants just the size from it (industry `crates/mcp/src/reads.rs`, `log_size`).

**The size without the log.** Every answer has `size`, the bytes of the whole
masked log at that moment. With `bytes=0` the answer has `size` and an empty
`text`, and never a `next`. The shared code gives at least one character today
(`piece` in `console/mcp/src/logs.rs`), so this is a case of its own. With any other
`bytes`, `next` is always larger than `offset`, so a reader never goes round in a
circle. No route of its own is needed for the size. `HEAD` is not served.

`/v1/runs/{id}` gives the same number as `bytes` of each log. A log that is not served
is not in the list, and `logsLeftOut` counts those: a run with none left has no such
field. The server masks a log for it once and keeps the number in memory while the file does not change
(`sizes` in `console/mcp/src/logs.rs`). Each such masking takes its turn as the read of
a log does, so a run can be refused with `busy` or `too-many` too.

The server still reads and masks the whole file to learn the size, because the
mask changes the length (`Masked` in `console/mcp/src/logs.rs`). So the size costs the
factory as much as a part does. It costs the network nothing. For the same reason
a reader takes the largest part it can: a log of 16 MiB is masked 16 times when
read in parts of 1 MiB, and 256 times in parts of 64 KiB.

**Limits.** A log over 16 MiB or of more than 1,000,000 lines is not served, over MCP too
(`LOG_MAX` and `LINES_MAX` in `console/mcp/src/logs.rs`). An `offset` past the end is refused, and the
refusal carries the `size`.

**A log that still grows.** The mask looks at the whole file, and a new line can
make it hide more of the lines before it (`Masked` in `console/mcp/src/logs.rs`). The
masked text can then get shorter, and an `offset` from an earlier answer can point
at another place. The join of the parts is then wrong, and no answer says so. What
a reader may rely on:

- The parts put together equal the masked log only when the log did not grow while
  they were read.
- Each single part is right for the moment it was read.
- The last line of a log that is still written is left out while it has no end:
  a line is masked whole. `unfinished` says so, and a later read has the line. The
  logs of a running cycle are such, and every `dispatch`: the next cycle of the issue
  goes on with that of its runs, and the next turn of its planning with that of the
  planning. In the log of a cycle that ended, a last line without an end is
  given as `***`, so `size` and the offsets hold.
- Parts of a growing log are for watching, not for keeping. A reader that needs the
  whole text reads it again from `offset=0` when the run has ended.

**A slow reader holds nobody back.** Today a place for a log is held until the
answer is sent (`acquire` in `console/mcp/src/logs.rs`), so two slow readers block all
others. Here two things are counted apart:

- **One place to read and mask.** It is held only while the file is read and
  masked, and given back before the first byte is sent. A second read waits up to
  three seconds for it, then is refused with `busy`. The place goes round by key: of
  those that wait, the key that had it longest ago is next, and a key waits with one
  read at a time. So a key that asks again at once does not win each time.
  A key that is refused with `busy` has a claim: it keeps its place for 8 s, the 5 s of
  `Retry-After` and 3 s to come back, and a key that had the place later does not get it
  meanwhile. A claim is for one turn. One that nobody came back for counts as a turn, so
  nobody holds the others off with claims. There are 64 at most, and a claim opens nothing:
  the key is asked for all the same. The place has no limit of time: the most bytes and
  lines of a log bound how long one is masked.
- **Eight log answers in memory**, from the masking until the last byte is sent, and
  at most two of them for one key. The ninth is refused with `busy`, and the third of
  one key with `too-many`. JSON can make a part of odd bytes six times larger, so
  an answer can be 6 MiB, and eight are 48 MiB. Without this bound all 32
  connections could hold one, 192 MiB of the container's 256.

### Limits of the server

| Limit | Value | Today |
| --- | --- | --- |
| Request line and headers | 8 KiB | the same, `console/mcp/src/http.rs:18` |
| Request body | none; one is refused | |
| From the connection to a good key: handshake, headers, key | 5 s in all | 10 s for the request, `console/mcp/src/http.rs:19` |
| Connections that have shown no good key yet | 32, in a pool of their own, and 16 more kept for addresses that have shown a good key | none of their own |
| Sending the answer | 10 s, and one more for each 128 KiB | the same, `console/mcp/src/http.rs:22` |
| Connections with a good key at once | 32 | 32 in all, `console/mcp/src/main.rs:61` |
| Connections of one key at once | 8 | new |
| Log answers in memory at once | 8, and 2 for one key | 2, `LOGS_AT_ONCE` in `console/mcp/src/logs.rs` |
| Logs read and masked at once | 1 | 1, whoever comes first |
| Requests on one connection | 1 | the same |

The limit for one key is what keeps a single reader from taking every place. It
counts from the moment the key is known.

**Strangers have a pool of their own.** A connection starts among the 32 that have
shown no good key. It has 5 s in all, for the handshake, the headers and the answer
when the key is refused. A finished handshake gives it no more time. When the pool is
full, room is made for the new one: of the address that holds the most places, the
oldest connection is closed. Addresses of IPv6 are counted by /64, because one machine
has a whole /64 of them. So one container or one machine that floods pushes out only
itself. Only with a good key does a connection take one of the 32 places for readers. So
idle connections never keep a reader out.

**A reader that has read before has places kept.** Counting addresses does not stop someone
who has many: a /48 of IPv6, which anyone can get, holds 65,536 networks of /64. So the
server remembers the last 64 addresses from which a good key came, an IPv6 one by its /64.
A connection from one of them starts among 16 places of its own, with the same 5 s and the
same way of making room. Strangers from elsewhere cannot take one. An address opens nothing:
the key is asked for all the same. The list is in memory only, is never written to a log,
and is empty after a start.

**The limit of this.** From the moment its connection is taken, a reader needs one round trip
to show its key. The oldest goes first, so N places bear N new connections in each round
trip:

| Round trip | 32 places, a reader not seen before | 16 places, a flood from the reader's own address |
| --- | --- | --- |
| 20 ms | 1600 a second | 800 a second |
| 80 ms | 400 a second | 200 a second |
| 200 ms | 160 a second | 80 a second |

Above that a reader not seen before can be kept out while the flood lasts, and so can one
that shares its address with the flood, such as behind the same forwarder or a proxy. What the
processor bears is a second limit, for everyone. The factory's work goes on, and nothing is
read by the flood.

A stranger need not come from the internet. By default a work container can connect
to the host's own ports (`host/docs/host.md`, "Where a container may connect"). The
manual names this beside the internet, and says that `TEHAS_EGRESS=on` closes that
way.

One request on a connection keeps the server as simple as it is. A handshake
costs little beside the industry's one event read every 30 s for each factory
(industry `crates/workshop-sync/src/watch.rs:34`).

Every answer has `Cache-Control: no-store` and `Date`. The date lets a reader
see that the two clocks differ.

Every answer, a refusal too, has a `Content-Length` and is never sent in chunks: the server
has it whole before it sends the first byte. A reader that gets fewer bytes takes the read as
failed and uses nothing of it. So a cut never looks like the end.

## Refusals

Every refusal is `application/problem+json` (RFC 9457) with `type`, `title` and
`status`. `type` is `urn:tehas:factory:<kind>`. A reader decides by the
status and the kind, never by the sentence. It takes a kind it does not know as
unknown.

| Status | Kind | Sentence | More members |
| --- | --- | --- | --- |
| 400 | `bad-request` | The request could not be read, or has a body. | |
| 400 | `bad-parameter` | A parameter is unknown, given twice or out of range. | `parameter` |
| 400 | `old-marker` | The run named by before is not kept. Start the list again. | `days` |
| 400 | `past-end` | The offset is past the end of the log. | `size` |
| 401 | `no-key` | This needs a key of the read interface. | |
| 401 | `key-ended` | This key has passed its end date. | `ended` |
| 403 | `no-right` | This key has not the right to read this. | `right` |
| 403 | `browser` | Web pages cannot read a factory. | |
| 404 | `no-route` | There is nothing at this address. | |
| 404 | `no-run` | No run with this id is kept. A running cycle's id ends with the cycle. | `days` |
| 404 | `no-log` | This run has no such log. | `logs` |
| 404 | `no-stop` | This issue has no stopped run that is kept. | `days` |
| 405 | `method` | This interface only answers GET. | |
| 408 | `slow` | The request took too long. | |
| 413 | `log-too-large` | This log is too large to serve. | |
| 429 | `too-many` | This key has too many requests open. | |
| 431 | `head-too-large` | The request's headers are too large. | |
| 503 | `no-source` | The factory's file with this answer is missing or cannot be read. | `source` |
| 503 | `busy` | The factory is busy. Try again in a few seconds. | |

- `405` has `Allow: GET`. `401` has `WWW-Authenticate: Bearer`. `busy` and
  `too-many` have `Retry-After: 5`.
- `{id}`, `{n}` and `{file}` in an address are parameters too. One that has not the
  right form, or a `{file}` that is none of the words, gets `bad-parameter` with
  its name. A good word that this run has no log for gets `no-log`.
- `parameter` for a name that the route does not know is the word `unknown`. The name that
  was sent is not repeated, because a key could stand there.
- A body of any length is refused with `bad-request`. A `Content-Length` of 0 is no
  body.
- `no-source` is also the refusal where the answer made from the file does not fit its
  schema: a reader is never sent one that it could take wrongly.
- `source` is a word: `live`, `runs`, `logs`, `keys` or `read-log`. It is never a file's
  address on the host.
- A missing key, a wrong one and a removed one all get `no-key`. Nobody learns
  which ids exist. `key-ended` is said only when the secret is right.
- The checks run in this order, and the first that fails answers: the request's
  form, `Origin`, the key, how many requests it has open, the method, the address,
  the right, the parameters.
  The key comes early, so a stranger learns nothing about the routes.
- A connection that has shown no good key in 5 s, or has to make room in a full pool, is
  closed with no answer. An answer in plain text would break "HTTPS only". The reader
  sees a failed connection and tries again after 1 s, five times at most, before it says
  that the read failed. A connection with a good key that finds
  all 32 places taken gets `busy`.
- Something that speaks plain HTTP to the port gets a closed connection, with at most the
  few bytes of a TLS alert before it, and no redirect. A redirect would teach a reader to send its key in the clear.

**The shared code must say the kind first.** Today its functions give an error as a
sentence. No run, no log, no stop, past the end and busy are all one type,
`BadArgs`, that differ by their words only (`console/mcp/src/tools.rs:86`,
`console/mcp/src/sessions.rs:416`, three places in `console/mcp/src/logs.rs`,
`console/mcp/src/park.rs:361`). A log that is too large is a `File` error, again
known by its words. This interface must not guess a kind from a sentence. So the
errors get a type for each kind in the shared crate before any route is written.
MCP's sentences do not change by it, and a test holds them.

MCP's refusals stay as they are, with their empty bodies.

## Rights

| Right | Opens |
| --- | --- |
| `status` | `/v1/status`, `/v1/issues`, `/v1/endings` |
| `events` | `/v1/events`, `/v1/decisions` |
| `runs` | `/v1/runs`, `/v1/runs/{id}`, `/v1/issues/{n}/stop` |
| `logs` | `/v1/runs/{id}/logs/{file}` |

A key has one or more of them. No right includes another. There is no word for
"all": a key for everything names all four, so its list shows it, and a right
added later is not given to old keys.

The line between `runs` and `logs` is the one that matters. A run is a record of
known fields. A log is the free text of a model and its tools, and the mask is
"a net for accidents, not a wall" (`host/docs/mcp-server.md`). An event's text
is a line of the dispatcher, cut at 1000 characters. The stop reason holds some
free text too, such as the last error and the failed checks. That is why it
needs `runs` and not `events`.

The rights follow the idea in tehas-app/tehas-factory#2690. Keys that people
make for themselves stay in that ticket.

## Keys

**Format.** `tehasr_<id>_<secret>`. The id is 8 hexadecimal digits. The secret
is 32 random bytes in base64url, 43 characters. The id is no secret: lists, logs
and commands use it. The prefix lets the mask and secret scanners find a key
that was pasted somewhere. The mask learns the prefix as a pattern, because the
factory has no whole key that it could compare with.

A key is sent as `Authorization: Bearer <key>` and in no other way. The OpenAPI
document declares it under `securitySchemes` as `readKey`, and each route names it
(std5, C8).

**The store.** `~/tehas/read/keys.json`, mode 0600, in a folder of mode 0700.
For each key it holds the id, a name, the rights, when it was made, when it
ends, and the SHA-256 of the secret. The hashes are compared in constant time, as
MCP's keys are (`console/mcp/src/keys.rs:159`). The key itself is shown once and kept
nowhere. A slow hash as for passwords is not needed: the secret is 256 random
bits, which nobody can guess from its hash.

**What the store does not know closes the key.** A field or a right that this release
does not know makes that key refused, with `no-key`. It is never ignored (std5, C5).
Otherwise a limit that a later release puts on a key would be gone after a step back.
A command that writes the file again leaves such a key as it found it. Only `remove`
takes it out.

**The kept log decides which keys were taken out.** `~/tehas/read-log/keys.log` has a line
for each key made and one for each taken out. Each is on the disk before the store
changes. Every `read-key` command, the health run and the start of the server hold the
store against it, and the server's part on the host does so once a minute:

- **A key with a line of its removal is never good again**, also when an old store is put
  back alone. It is taken out of the store again, and `list` shows it as `removed` in the
  run that finds it.
- **When the log has lost lines while the store has keys, no key is good until a person has
  looked.** The signs are: it is missing or cannot be read, a line of it does not read, a
  key of the store has no line of its making, or it lacks the removal of an id that the
  store knows as taken out (`removed`). The store then gets `closed`, and every request gets `no-source`.
  `list` and the health file say so, with a word and the command to use (see "The access
  log"), and what is wrong with the log in the words for a person: the mode it must have, or
  that something else stands in its place. The person takes every key out with `remove --all`
  and makes new ones. No copy of the log is ever put back: the lines written since would go
  with it, and a key taken out since could open again. Only a wrong mode of the file itself is
  mended in its place. `make` refuses until then.
- **`remove --all` works also when the log cannot be read**: another mode, a link, a folder or
  a file over 64 MiB in its place. It deletes nothing. What stands there is kept beside it as
  `keys.log.aside-<time>-<number>`, and a new log begins with a line `empty`. The ids that
  the store knows as taken out follow, so none of them is used again, and no store of before
  opens anything. On a full disk the store is taken away before that: its ids are then
  forgotten, and a new key could draw one of them by chance, 1 in 4 billion.
- **Only the id is never used again.** The name stays free, as a renewal is a second key of
  the same name.
- **When only the line of a removal cannot be written**, the key goes from the store all the
  same, the command ends 1, and the store keeps the id under `owed`. The next command, health
  run or look of the server writes the line. Until then an old store that is put back would
  bring the key back.
- **On a full disk the removal may fail; the command then ends with 1 and says that the key
  still opens: make room and run it again.** `list` does not call such a key removed, and
  ends 1 too when the removal has its line in the log. The way for a stolen key on a full
  disk is `tehas read-key remove --all`: when the store cannot be replaced it is taken away,
  which needs no room and shuts every key, whatever became of the log and its folder. That
  needs no lock either, so a command that is stuck with the lock keeps no key open: the
  removal waits for it, ends 75 and says that every key is shut. No other command brings the
  store back. Each writes its new store to a file of its own name first, looks then whether
  the store is still the one that it had read, and renames last; the removal takes the store,
  every such new file, and the store once more, and does so again until it has found nothing. It
  does that also where it finds no store. A command that has written its store takes such new
  files away too, and looks once more whether the store is still its own, before it says that it
  is done. These promises hold against any order of tehas's own commands, stopped or killed;
  they do not hold against somebody who changes the files in `~/tehas/read` by hand while a
  command runs: that is the factory's own user, who can make a key anyway. A `make` that had found no store at all is
  taken as one that came after the removal: its own new key is good, and no other is in it. A removal that was
  stopped looks at the store that is there, last of all, and says whether a key still opens; it opens one
  only where nothing can be changed in `~/tehas/read` itself. If there is still no room after
  that, the command ends 1, the second time and each time after it too, while the log cannot
  be written or has a key that it does not call taken out. While the log has not got the lines of the
  removals it says that too, and to make room and run it again, as an old store that is put
  back before that could open its keys. With the store lost and no room for one,
  `remove <id>` says that every key is shut too. It speaks for its own key alone, says how
  many others an old store could still open, and names `remove --all` for them. It never
  names an old store as a way back: a removal that was cut off has no line in the log, so
  its key would open again.
- **A first key** finds no store, or one with no key. The log is judged only against a store
  that holds keys, so a new home is not closed. If the log had lost lines, a line `empty`
  goes before the new key's, and no key of before it is good. A log that cannot be read closes
  a store with no key too.
- **A key that the log alone has is said.** Its line says that it was made, none says that it
  was taken out, and the store does not hold it. It opens nothing, but an old store that is
  put back would open it. That is what a `remove --all` leaves that was cut off on a full
  disk, a `make` that was cut off, a lost store and one that came back from an older day.
  `list` and the health run say it with the command to use, until each such key is out:
  `remove --all` when there is no store, and `remove <id>` for each, by its id, when there is
  one, as the keys of that store are good. They look twice, the second time under the lock,
  because `make` writes the line before the store and a key that is just being made is not to
  be taken out. While another command holds the lock too long they say nothing of it. A key
  whose line the store still owes is not said, as the next look writes that line. While the
  store is closed that alone is said. The server's port stays open for the keys that the
  store has.

*What it misses:* an old store together with an old log, which is a restore of the home (see
"An old state is noticed"). And the server does not see the log, so an old store that is
put back while it runs can open for up to a minute. After some 65,000 keys taken out the
store has no room for one more id. No key can then be made, and one alone cannot be taken
out: the command ends 1 and the key still opens. `remove --all` still shuts every key, by
taking the store away, and ends 1 each time. It says that every key is shut and that the log
has each line, so no second run is needed.

The store has at most 64 keys, ended ones among them. `make` takes out keys that
ended more than 30 days ago, on the same condition as below for the clock, so
renewals never fill it. It is not a setting, because
settings are read once at a start (`console/mcp/src/main.rs:254`) and a key must be
removable without a restart.

**The end date.** Every key has one. It is 90 days ahead when not given, and at
most 365. The factory's own clock decides. A key that a command or the health run
finds ended is written down as ended. It stays so when the clock is set back. It is
written down only while the system says that the clock is synchronised and the time in
`alive` fits it (see "An old state is noticed"). So a clock that is far ahead ends no key
for good. *What it misses:* until the end is written down, a clock that is set back by up to
about an hour, which that look does not notice, lets the key read again up to its date.

**The commands.** Like all of the factory's commands, they run as the factory's
user on its host.

```
tehas read-key make --name NAME --rights status,events [--days N] [--json]
tehas read-key list [--json]
tehas read-key remove <id> [--json]
tehas read-key remove --all [--json]
```

- `make` prints the key once, with its id and end date. With `--json` the key is
  in one field, `key`, and a person's words go to standard error.
- `list` never shows a key or a hash. The `state` of a key is `good`, `ended`, `unknown`,
  `removed` or `closed`. Only `good` is good: a reader that meets a word it does not know
  takes the key as not good.
- `list --json` has `closed` while no key is good because the kept log has lost lines, and
  leaves it out otherwise. It is `{word, step}`. `word` is from a fixed list, today `log-lost`
  alone, and `step` is the command to use. A reader goes by the word and shows a sentence of
  its own, never the text of `step` as it came. A word that it does not know means closed
  too.
- `list --json` has `unlisted`, `{word, step, ids}` too, while the kept log has a key that was not
  taken out and the store does not hold it, and leaves it out otherwise and beside `closed`.
  `word` is `list-lost`, there is no store, or `list-short`, it lacks such a key. The ids are
  on standard error and, with `list-short`, in `ids`, at most 8 at a time. It says nothing against the keys that are listed, so `list` ends 0, as it
  does for a closed store: what it was asked is done.
- `remove` of an id that is not there exits 0, says so and names the home it looked in, and
  whether that id was taken out before or the kept log has none of that id. It is safe to repeat.
- `remove --all` takes out every key and says how many. It takes keys with a field it does
  not know too, and works on a file that it cannot read. It is for the cases where a list
  cannot be trusted, see "Special cases". It ends the keys of all readers, so each needs a
  new one.
- `NAME` is 1 to 64 lower-case letters, digits, dots, dashes and underscores, so it can
  do nothing to a terminal or a list. `make` gives an id that neither the store nor
  the kept log has.
- A name belongs to one reader. That reader may have two keys of its name, so a new
  key stands beside the old one while it changes over. Two readers never share a
  name, because each would remove the other's keys by the rule below. The factory
  cannot see who asks, so whoever makes the keys keeps the names apart. `make`
  says how many keys the name has already.
- If the answer of `make` cannot be written, the new key is taken out again and the command
  does not end 0. If `make` itself was cut off before that, a key is left that nobody has.
  It can do nothing, and `list` shows it. The reader removes keys of its own
  name that it does not hold, then makes a new one.
- No key is ever an argument.

Exit statuses are the usual ones: 0, 1, 64, 75 when another command holds the
folder's lock for too long, and 78. They work while `TEHAS_READ_SERVER` is
off and do not exit 78 for that.

64 and 75 depart from the standard, which wants 2 for wrong usage and 3 to 63 for a
command's own statuses (std5, C10). They are this repository's form in every
command (`host/docs/contract.md`, "Exit statuses"), and a new command follows the
API it joins. The departure has its row in `docs/architecture.md` under "Departures
and floors".

**How a removed key stops working.** The server reads `keys.json` anew for every
request. The file is small, and there is then no cached answer that could be
old. The commands write a new file and rename it into place, so the server sees
the old list or the new one and never half of one. The folder is mounted, not
the file, because a mounted file would keep showing the old one after a rename.
A request already being answered is finished.

If the file is missing, no key is good. If it cannot be read, is closed, or is open to
another account, every request gets `no-source`. Neither ever opens a route.

### The access log

The log holds the server's own words only, and never a text of a client. A request
does not write a line of its own. What is alike within one minute is one line with a
count, so a stranger cannot fill the disk or push older lines out:

- **With a good key:** one line for each key, route and status: the key's id, the
  route's name (as `read-stop`), the status, the count and the longest time taken. On the log route
  also the run's id and the word of the file, and one line for each of them. They are
  written only after the server has found that run.
- **Refused with a good key**, and with one that has ended: the same line, with the
  kind of the refusal.
- **Without a good key:** one line for each kind of refusal, with its count, and one
  count of connections closed with no answer. No id is written, as none is proven.

These lines go to the unit's journal, which keeps them as long as the host has it set.
One key gets at most 60 lines there in a minute, and one more that counts the rest.

**The kept log.** Who read which log must still be known when a loss is noticed
late. `tehasbot read serve` therefore writes a log of its own, straight from what
the server says, before the bound of 60 lines, and not by way of the journal. It
stands in `~/tehas/read-log/`, folder 0700 and files 0600, and the container does
not get it.

- **What it holds.** For the log route one line for each key, run, file and day, with the
  first and the last time and the count. The other routes and the refusals are counts for
  each key and day, and strangers are counts for each day. `read-key make`, `remove` and
  `remove --all` write a line for each key they touch: id, name, rights, made, ends,
  removed. Without that nobody could say later whose an id was.
- **How long.** What tells of a key is kept while the key is in the store, and 90 days after
  it left. The counts of strangers are kept for 90 days. Lines are deleted for their age
  only while the clock is synchronised and `alive` fits it. **The line of a removal stays for
  good**, and so does the line of the making of each key that is still in the store:
  whatever shortens this log keeps both. A removal takes some 200 bytes.
- **How much one key can add.** 256 KiB of lines a day, some 1900 lines. Past that it gets
  one line for each run, without the files, up to as much again, so that a theft in bulk is
  more than a count. Only then there is one line that says that more is not listed, and
  how many.
- **How much in all.** 512 MiB. Four keys that fill their share of lines each day reach it in
  some 512 days, 64 such keys in 32.
- **At the bound old days are shrunk before they are dropped.** The counts go first: those of
  strangers, then the refusals, then the other routes. Then the reads of logs are shrunk, the
  oldest days first and the key with the most lines first: one line for each key and run over
  all those days, with the first and the last time and the count. Lines are dropped only when
  that is not enough, and a key's first day last of all. The lines of keys made never go
  before their time, and those of keys removed never.
- **When it cannot be written**, the log route answers `no-source` with `read-log` as its
  `source`, the other routes go on, and the health file warns. The first read of a run by a
  key on a day is on the disk before its answer is sent. `tehasbot read serve` tells the
  server so over the container's standard input, so this needs no second socket.
- **What it is worth when the container was taken over.** Each word is of a fixed list or of a
  checked form, at most 512 bytes, the key must be in the list, and the time is the host's.
  Within that a taken container can say false reads of a listed key, up to that key's share of
  a day, and it can read the logs that it is given and say nothing. So from that moment on the
  log proves nothing. The days before stay as they are.
- *What it misses:* when the clock ran some days behind, a day can be taken for one that was
  shrunk already. Its runs stay named, their counts and first times do not.

A restore of the home brings this log back to an older day too. The manual says to copy it
off first.

## The certificate

**What it is.** A certificate the factory signs itself, with an ECDSA P-256 key.
It is made on the host by the command itself, with the libraries `aws_lc_rs` and
`x509-cert`, which stand in the lock file already. No `openssl` program is run: so
the private key never leaves the program that makes it but for its own file, no
temporary file holds it for another program, there is no second program to trust, and
no new library comes. Its name is always `tehas-read`. It lasts 90 days when not
given, at least 14 and at most 365.

The server speaks TLS 1.3 only, with HTTP/1.1, no session tickets and no early
data. All readers are new, so nothing older is needed. The keys are exchanged by
X25519MLKEM768, X25519 or P-256, in this order, and by nothing else. The program names the
three itself and does not take the library's own list, which can change with an update.
Of the ways that a client begins with, the server takes the first in this order.
The first of them keeps traffic that is recorded today closed to a later quantum computer.

**Where the private key is.** In `~/tehas/read/`, in the same file as its
certificate. The folder has mode 0700 and the file 0600 from its first byte on. The
private key never stands in an argument of a program. The server sees the folder
read only. It cannot write there, so it makes no key and no certificate. The
commands on the host do.

A server that ends TLS must be able to read the key. Someone who takes over the
container can therefore copy it. If they also stand on the network between the two,
they can pose as this factory's read interface to every reader that still holds that
certificate's pin, and collect the keys those readers send. They change nothing on
the factory. "Special cases" has the cure. A separate program for TLS would only
move that risk, so there is none.

**What stays home.** `tehas state pack` takes `state/`, `repos/`, `live/` and
`mcp/`. It does not take `read/`, and that must stay so.

### What a reader pins

The SHA-256 of the certificate's public key (its SubjectPublicKeyInfo), as 64
lower-case hexadecimal digits. The factory and the industry already use this
form for the upstream's pins (`host/docs/contract.md:2687`).

- A reader holds one or two pins for each factory.
- It accepts a connection only when the server's public key matches a pin and the
  handshake proves that the server holds the private key.
- With each pin it keeps the `ends` that `read-cert show` gave for it, and refuses a pin
  whose end has passed, by its own clock. The date inside the certificate it is shown does
  not count: someone with a stolen private key can sign a new certificate for the same key
  with any date. Each certificate has a key of its own, so a pin has one end. If `show` ever
  gives a later one for a pin that the reader holds, it keeps the earlier.
- It does not check the name, the dates or any authority of the certificate it is shown. The
  pin says more than all of them.
- It sends no key before the certificate is accepted.
- When the pin is wrong it stops reading and says why, with the pin it saw and the
  pins it holds. **It never takes a new pin by itself.** A person tells it to learn
  the factory's certificate again, and it then asks `read-cert show` over the
  command channel. The renewal below, when the reader began it itself, is the one time
  it learns a pin without a person, and there it learns the next one before it is used.
- **It drops a pin by itself.** At least once a day, and at once when its key is
  refused, it compares its pins with `read-cert show` over the command channel. A pin
  that is neither `current` nor `next` there is dropped. If none is left it stops, and
  a person tells it to learn the new one. When the comparison fails, it changes
  nothing, says so and tries again. After three days without a good comparison it stops
  reading. Someone in between could be blocking the command channel too.

### The commands

```
tehas read-cert show [--json]
tehas read-cert make [--days N] [--replace] [--json]
tehas read-cert switch --to <pin> [--json]
tehas read confirm
```

`show` gives the factory's time as `now`, and `current` and `next`, each with
`pin`, `made`, `ends` and the public certificate as text. It never shows a
private key.

It also gives `state`, with `word`, one word, and `written`, the time last written, when there is one. The
word is of the time alone, not of the keys: those have `closed` in `read-key list`. It is judged by
the same function as the start of the server (see "An old state is
noticed"): `good`, `new` for a folder with no key, no certificate and no time, `old`, `ahead`,
`missing`, or `clock` while the system does not call its clock synchronised. `show` writes
nothing by it. A reader may show the word to a person and say since when the factory stood.
**It never runs `tehas read confirm` by itself**, and it asks which of the two it was, because
a machine that was only off and one that was restored look the same here. Neither the word
nor the time goes into an answer over HTTPS or onto the public health page.

There are two files, `current.pem` and `next.pem`. Each holds the private key
and its certificate together, so one rename moves both.

- `make` writes `next.pem`. If one is there already, it changes nothing and gives
  that one, as long as it has at least half of its life left. An older one is left
  over from a renewal that was cut off long ago. `make` replaces it, because readers
  would soon refuse it. If there is no current certificate, `make` writes
  `current.pem`. With `--replace` it writes a new `next.pem` over a waiting one of
  any age. If there is no current certificate then, the new one becomes `current.pem` and
  no waiting one is left, as its private key may be the one that was lost.
- `--days` is 14 to 365. With 14 or more, a waiting certificate that `make` gives
  again never ends within the 7 days that a reader refuses (see "Special cases").
- `switch --to <pin>` renames `next.pem` to `current.pem`, if the pin is that of
  `next`. If the pin is already that of `current`, it changes nothing and exits 0.
  For any other pin it changes nothing and exits 1.
- `tehas read confirm` says that this machine was only stopped and its state is not an old
  one, see "An old state is noticed". It writes the time and nothing else.

All that write hold the folder's lock. Their exit statuses are those of `read-key`.
They write to a file with another name and rename it, so a cut leaves the old file
whole.

The server reads `current.pem` for each new connection, so a switch needs no
restart. If the file cannot be read, it goes on with the last good one and says
so in its log. After a switch the last good one can be the one that was to go, so the
health file warns when the server shows another certificate than `current`.

The first certificate is made by the unit's command on the host, before it starts
the container for the first time, and only when there is no `current.pem`. When the
file is there and broken, the command ends with 78 and makes no new one: that would
lock the readers out without a word.

### A renewal

TLS shows one certificate at a time. So the server does not serve two. The
reader trusts two for a while, and that is what makes the change seamless.

| Step | Who | What | Cut off after it |
| --- | --- | --- | --- |
| 1 | factory | `read-cert make` | `current` is still served. Running it again gives the same `next` |
| 2 | reader | reads `next` with `read-cert show` and trusts both pins | `current` is still served and trusted |
| 3 | factory | `read-cert switch --to <pin of next>` | the new one is served, and the reader trusts it already |
| 4 | reader | reads once and sees the new pin | it trusts one pin too many until its next daily comparison drops it |
| 5 | reader | drops the old pin | done |

A reader that starts again at step 1 after any cut must first look at `show`. If
`current` is a pin it learned at step 2, it goes on at step 4. Otherwise a new
`next` would be made for nothing.

A reader starts a renewal when a third of the life is left. With 90 days that
leaves 30 days for a failure to be seen and repaired.

With more than one reader, each must know `next` before the switch. The factory
does not know who has read it. The one who renews makes sure of it.

**The factory never renews by itself.** It cannot tell whether its readers have
learned the new pin, and a switch too early locks them all out. It warns
instead, in the health file, as `checks.read`:

- **It warns when a fifth of the life is left.** That is later than the third at
  which a reader starts to renew, so a renewal that goes well never shows. With 90
  days there are 18 left.
- **It warns, with another sentence, when the certificate has ended.** It never
  makes the factory's state `fail`. A `fail` calls a person to a factory whose work
  is broken: `tehas status` then exits 3. A factory whose certificate has ended
  still takes work and still answers commands. A silent MCP server is a `warn` too
  (`console/ops/src/health.rs:2050`).
- **It asks whether the server answers**, as `checks.mcp` does, and warns when it
  does not. The question is a request with no key, and the right answer is 401 from
  a server that shows the current certificate. The program `tehas-read` asks it
  itself, with a word of its own (`tehas-read probe`), so the TLS code stays in one
  program. It is bounded at 2 s.
- **It warns when the mask is older than its sources**, see "What the mask needs".
- **It warns when the port is shut because of an old state**, or until the clock is synchronised. It names what to do for each.
- **It warns when the kept log cannot be written.** `tehasbot read serve` says so itself, each
  minute, in `~/tehas/state/read-keeper.json`, and the health run reads that: whether a log is
  given is known there alone. While a server listens and the file is more than three minutes old,
  the health file warns of that.

`checks.read` is `{on}` when the server is off, with `reason` while it may still listen, else `on`, `installed`, `answers`,
`ends` and, when something is wrong, `reason`. While no key is good because the kept log has
lost lines it also has `closed`, the same object as in `read-key list --json`. That the log has
a key which the store does not hold is in `reason` alone. The status is then `warn`.

### Special cases

| Case | What happens |
| --- | --- |
| The private key may be known to others | In this order: (1) `read-key remove --all`, (2) `read-cert make --replace`, (3) `read-cert switch`, (4) for each reader, a person has it drop every old pin and learn the new one, and only then does it get a new key. The keys go first, because a reader that meets the impostor still trusts the old pin and hands its key over. That key is then worth nothing. Until a reader has compared its pins the impostor can still show it false answers. That is a day at most, or three when the impostor blocks the command channel too, because the reader then stops |
| `~/tehas/read` came back from an older day: a restored backup of the machine or of the home | Keys removed since would work again, and no list shows which they were. So **every key goes and a new certificate is made**, see the steps below. The restore of the store alone, as the manual has it, does not touch `~/tehas/read` and needs none of this |
| `keys.json` alone came back from an older day | The kept log knows which keys were taken out, so they go again and the others work on, see "Keys". Keys made since are not in the list any more: `list` and the health file name them, a person takes each out by its id, and their readers get new ones. Where a removal ended 1 and was not run again to its end, its line may not be in the log: then `remove --all` |
| `keys.json` is gone, or it lacks a key that was never taken out | `list` and the health file say so with the command to use, see "Keys": an older `keys.json` that is put back could open such a key. When the file is gone, `remove --all` is the only way: a removal that was cut off may have no line in the log, and a copy put back would open its key |
| `keys.log` is missing, damaged, cut or cannot be read | No key is good, and `list` and the health file say so and why. A person runs `read-key remove --all`, which keeps an unreadable one under another name, and makes new keys. No copy of the log is put back |
| A machine that was copied | Both hold the same private key and the same keys, and a reader cannot tell them apart. The same steps are run on the copy. A copy that starts more than an hour later is noticed, see "An old state is noticed". One that starts within the hour is not, as it is the same in every file |
| The factory was on 2.3 for a while | 2.3 has no command to remove a key, so one lost in that time is still in the store. The same steps are run on the return |
| The unit was started before a secret was added | The mask does not know that secret by its value until `tehas-read.service` is started again |
| State moved with `tehas state pack` | `read/` does not travel. The new machine makes its own certificate and has no keys. Its readers are set up anew |
| The factory's clock is wrong | Keys may be refused too early or too late. While it is far ahead no key is written down as ended and no line of the kept log is deleted. New certificates get wrong dates. `show` gives the factory's time, and the reader compares it with its own before it trusts a pin. If they differ by more than five minutes it says so. If the certificate would end within 7 days by the reader's clock, it does not take it |
| The reader's clock is wrong | It may refuse a good certificate as ended. Its message gives the end date, its own time and the factory's `Date` |
| A factory with no industry | The operator uses the same commands. `--days 365` makes it a task of once a year, and the health file warns ahead |

**The steps after a restore, a copy or a return from 2.3:**

```
systemctl --user disable --now tehas-read.service
tehas read-key remove --all
tehas read-cert make --replace
tehas read-cert switch --to <the pin that make gave>
tehas read confirm
systemctl --user enable --now tehas-read.service
```

Then each reader learns the new pin, by a person's word, and gets a new key. Nobody
checks a list. The unit must not run before the second and the fourth step are done.

**An old state is noticed.** A machine that starts by itself after a restore starts its
units before anyone has run the steps. So the unit looks for the sign of an old state by
itself:

- While it runs, `tehasbot read serve` writes the time to `~/tehas/read/alive` once a
  minute. The command that makes the first key or certificate writes it too, but only in a
  folder that has no key, no certificate and no `alive`.
- At the start it waits until the system says that the clock is synchronised. Then it
  compares, **before anything is written**, the first certificate included. Is the written
  time more than an hour old, or more than five minutes in the future, or missing while
  there are keys, the port stays shut: the unit ends with 78 and the health file says why.
- It does the same every minute while it runs: read, compare, and only then write. When the
  comparison fails it writes nothing. A machine that was saved with its
  memory wakes with the unit running. When its clock is set right the time jumps, and the
  port is closed the same way.
- With the same look it reads the kept log of the keys. A list that the log does not vouch for
  closes the port with 78. When another command holds the folder's lock too long and more than
  the end of a key waits to be written down, the unit ends with 1, and a new start looks
  again. The end of a key that could not be written down, as on a full disk, **closes
  nothing**: the date alone shuts that key, and the other readers go on.
- There are two ways on. After a restore, a copy or a return from 2.3: the steps above.
  For a machine that was only switched off: a person says `tehas read confirm`, which writes
  the time anew, and then starts the unit with `systemctl`.

*What it costs:* one confirmation after each stop of more than an hour, one small write a
minute, and no reads until the clock is right. Setting up is quicker than an hour, or ends
with the same command. An update that keeps the unit stopped for more than an hour wants
`tehas read confirm` afterwards too. *What it misses:* a backup younger than an hour, and a
copy started within the hour. There the steps are still a person's to remember. It also
misses a machine that wakes with its memory while the time service is blocked: the system
goes on calling its clock right, and the port **stays open** with the old keys until the
clock is put right. At a start it is the other way: a clock that is not synchronised keeps
the port shut.

The manual names `tehas-read.service` in its steps for moving, restoring and going back
as well. `tehas state pack` and `unpack` refuse while any unit of tehas is active.

### A proxy in front

A proxy such as Caddy may stand in front, for a reader that needs a public name.

- **Passing TLS through.** The proxy forwards the connection unopened. The reader
  pins the factory, as without a proxy. This is the better way. Caddy does this
  only with an extra module.
- **Ending TLS at the proxy.** The proxy has a certificate of its own and speaks
  HTTPS to the factory. It is given the factory's certificate as its only trusted
  one, and `tehas-read` as the name to expect. The proxy then sees every key and
  every answer. Its readers trust the proxy's certificate and not a pin. After
  each renewal the proxy must be given the new certificate.

A proxy never speaks plain HTTP on either side. The manual shows both forms.

### The way from the industry's workshop

The workshop's container **cannot connect to a factory's port directly**. Both
are isolated on the network bridge, and isolated machines reach only the host and
the outside (industry `crates/provision/src/create.rs:1049`,
`crates/service-containers/src/workshop.rs:586`). MCP works today because the
industry's Caddy on the host passes `/mcp` on, over plain HTTP (industry
`crates/service-containers/src/names.rs:382`).

So the industry needs a small forwarder on its host, which passes the TLS
connection through unopened to one factory's port 8083 and to nothing else. TLS
then ends in the workshop and in the factory, and the host's proxy sees no key.
How it is built is the industry's to decide. This interface must only allow it:
the server ignores the name a client asks for in the handshake, so a forwarder
may use it to pick the factory. It can be any name that DNS could have, or none.
A text that is no such name, as one with a space, is refused with an alert by the
TLS library.

## The feature word

`read-interface`, added at the end of `api/features.txt`. A reader sees it in
`features` of `tehas api --json`, over the command channel. It says that the
release has the interface, not that this factory has it switched on.

| Industry | Factory | What happens |
| --- | --- | --- |
| 2.4 | 2.3 | No word, so the industry reads by MCP, as before |
| 2.3 | 2.4 | The industry does not know the word and ignores it. MCP answers as before |
| 2.4 | 2.4, not yet set up | The word is there. The industry switches `TEHAS_READ_SERVER` on, learns the pin and makes its keys. Until all three are done and one read has worked, it stays on MCP |
| 2.4 | 2.4, set up | The industry reads by the new interface only. A failure is shown and is not hidden by MCP |
| 2.4 | 2.4, then back to 2.3 | Before the step back the unit is stopped and disabled, see below. The word is gone. The industry learns that over the command channel, not from a failed read, and goes back to MCP |

The step from MCP to the new interface is recorded once for each factory. After
that only a missing word leads back. An attacker on the network can stop reads,
but cannot push a reader down to plain HTTP.

**The way back to 2.3.** Release 2.3 knows neither the unit nor its command. It
does not remove the unit, and a unit that is still enabled would fail at each start
and make the health file warn. So whoever takes a factory back first runs
`systemctl --user disable --now tehas-read.service`. The manual says so where it
speaks of going back. `~/tehas/read` stays. When the factory returns to 2.4, the steps
under "Special cases" take out its keys and make a new certificate before the unit
starts.

**The update to 2.4.** An update begun by 2.3 is finished by the console that was
just installed, so 2.3 need not know the new unit
(`console/ops/src/update/run.rs:149`). That holds only while both give the same
number for the update's own plan, `API` in `console/ops/src/update/mod.rs:130`,
which is 1. **Release 2.4 keeps that number.** A 2.3 factory whose
settings have the line `TEHAS_READ_SERVER` already is not refused for it
(`console/core/src/settings/load.rs:807`).

The dashboard's public health page needs no key and does not change. It is not
part of this interface and is no replacement for a failed read.

## MCP tools called by name today

The question was whether some caller uses a tool that has no typed read behind
it, and so would need a route. In the industry that way is
`industry-mcp call <tool>`. The places found:

| Where | What it names | Route needed |
| --- | --- | --- |
| Industry `crates/millwright/src/bin/industry_mcp.rs:267`, `crates/mcp/src/lib.rs:188` | the command itself; takes any name | no |
| Industry `crates/millwright/tests/it/mcp_verbs.rs`, `mcp_client.rs` | `factory_status`, `factory_events`, in tests | has one |
| Industry `docs/mcp.md` | describes `call` | no |
| Industry `docs/plans/2026-11-21-coding-standard-v2.md` | `factory_decisions` and `factory_park` through `call`; both have commands of their own since | has one |
| Industry `skills/millwright/adapters/tehas/README.md:134` | status, sessions, events, decisions, park; and `factory_disk` as one that is not used (`:191`) | has one |
| This repository, `host/docs/agents.md:58`, `host/docs/llms.txt:132` | tell outside agents to call the tools by name | see "The notice" |

**No program, script or skill that is shipped uses `call`.** Two commands of the
millwright, `decisions` and `park-evidence`, print the tool's answer with no type
behind it. Both have a route here.

So no further route is needed for 2.4. One limit of this search: the millwright's
agent has a shell and could type `call` by itself. No text tells it to. The MCP
server's access log names the tool of each call, so a factory in use can show it.

## Left out, and why

| Left out | Why |
| --- | --- |
| Routes for `factory_search`, `factory_failures`, `factory_outcomes`, `factory_disk`, `factory_console`, `factory_issue`, the tickets and the git tools | No reader of ours uses them. A route is easy to add and hard to take away |
| A stream of events | A read every 30 s is enough for its reader today |
| A whole log in one answer, compressed answers, `HEAD`, ranges | Parts and `bytes=0` do the same with one way |
| Several requests on one connection, HTTP/2 | More states to get wrong, for little gain at this rate |
| Two certificates served at once | TLS cannot do it for one name, and trusting two pins does the same |
| Client certificates | Keys already say who reads, and can be removed one by one |
| Renewal by the factory itself | It could lock its readers out |
| When a key was last used | The server cannot write. The access log has it |
| Keys that people make for themselves | tehas-app/tehas-factory#2690 |

## The notice about MCP

The contract and the manual say from 2.4: the MCP server, its tools, its settings
and `tehas mcp` are deprecated and go in 3.0. A major may only remove what was
announced together with its replacement, so the notice names one for each:

| Tool | Instead |
| --- | --- |
| `factory_status`, `factory_issues`, `factory_endings`, `factory_events`, `factory_decisions`, `factory_sessions`, `factory_session`, `factory_park`, `factory_log` | the routes above |
| `factory_console` | `tehas console --json`; for a running cycle also its `console` log here |
| `factory_disk` | `tehas disk --json` |
| `factory_failures`, `factory_outcomes` | no direct one; `/v1/runs` with its filters for 30 days, `tehas analytics copy --json` for longer |
| `factory_search` | no direct one; read the logs and search them |
| `factory_issue` | `/v1/runs?issue=`, `/v1/issues/{n}/stop` and the issue itself |
| the tickets and git tools | the code host, or a clone |

The notice also says that a new, separate MCP server is planned for a release
after 3.0, and that there is none in between.

One thing must not be lost in 3.0: `tehas-mcp` is also the way-out proxy of the
sandboxes (`console/core/src/egress.rs:14`). That part needs a new home before
the program can go.

## Tests and laws

Each of these is a test in this repository unless it says otherwise.

**The same facts.** For one set of files, each route's answer equals its tool's,
apart from the differences in the table above. MCP's own answers and sentences are
the same bytes before and after the errors get their types.

**The document.** `api/openapi.yaml` describes every route, its parameters, its
right, its answer and its refusals. It is tested against the router in both
directions. Every answer has a schema and samples in `api/`.

**The surface.** The surface list of 2.4 gets a new kind of line, `route`. A route
or a field that disappears fails the test, as a tool does today.

**The mask.** A log, an event, a decision and a stop reason that hold a private name
and a secret value of the host, each printed bare, are masked the same by both
doors. The container's pinned arguments have `--private` and `TEHAS_MCP_MASK`. The
server without `TEHAS_MCP_MASK` ends with 78.

**Read only.** Every method but `GET` is refused on every route. The pinned
container arguments show that each folder is read only.

**Rights.** Every route is asked with every single right, and only the right one
opens it. The whole refusal is looked at, and holds no fact of the factory.
A route with no right in the table does not compile or fails the test.

**Keys.** A removed key and an ended key are refused on the next request, with the
server not restarted. An unreadable store opens nothing. No key and no hash is
found in any output, log or error of the whole test run.

**HTTPS only.** Plain HTTP on the port gets no HTTP answer. TLS 1.2 is refused.

**The certificate.** A renewal is cut off after each step and finishes on the next
run. A reader that trusts both pins reads during all of it. A half-written file
never replaces a good one. `make` gives a young `next` again and replaces an old
one. An ended certificate gives `warn` in the health file and never `fail`. A
`current.pem` that is broken ends the start with 78 and is still the same file after it.

**Logs.** With a log just under 16 MiB, and one of odd bytes that JSON makes six
times larger:

- With all 32 connections open from four keys, all asking for the largest part and
  reading slowly, the memory stays inside the 256 MB. The figure is written down.
- Some of those requests are refused with `busy` or `too-many`. That is right. Each
  one that is asked again after `Retry-After` is answered in the end.
- A slow reader does not delay another key's read.
- The parts put together equal the masked log, for a log that does not grow. For one
  that grows between two parts, each part is right by itself.
- `bytes=0` never gives a `next`, and following `next` always ends.

**Two doors.** With both servers on, neither's load or restart changes the other's
answers, the links in them included. With MCP off, the read interface works.

### Tests that each guard against one harm

Each of these must be seen red once for the harm it names: the guard is taken out, and
the test fails because the harm happens. A test that only looks at a message or a status
does not count.

| Test | The harm | Seen red when |
| --- | --- | --- |
| **Strangers on all places.** Half of them are idle, half finish their handshake, and none ends by itself. The delay is one of the network, in a network namespace of the test's own, and not a wait in the client. Three cases for 20 s each: (1) 100 connections a second from as many addresses, round trip 200 ms, a reader not seen before. (2) 1000 a second from one other address, 80 ms, a reader not seen before. (3) 1000 a second from as many addresses, 80 ms, a reader that has read once before the flood. The reader reads once a second and asks again 1 s after a failure. In each case at least 19 of 20 reads are whole and right at the first try. A test that only wants an answer within 10 s stays green without the guard | anyone who reaches the port hides the factory from its owner | (1) there are 16 places, strangers and readers share one pool, or a full pool turns the new one away; (2) the address is not looked at; (3) no places are kept |
| **An honest slow reader is not cut.** 300,000 bytes are read at 40,000 a second, inside the server's limit, once by a client that keeps its own direction open and once by one that ends it after its question. Both get every byte. A client that reads nothing has lost its place at the part on the host 2 s after the server's limit | slow readers get half an answer, or one that reads nothing holds a place for ever | the server closes whole as soon as it has written; the client's end starts the 2 s; the part on the host does not look for the server's end while it cannot write |
| **The part on the host cannot be opened from inside.** A program in a container with seccomp and AppArmor off asks for the handle of the process at the other end of the socket and tries to copy its descriptors. The part on the host allows any tracer for the test, as on a host without Yama. It gets none | whoever takes over the container takes the port, or a connection of the host's network | the part on the host does not close itself to tracing |
| **A container that connects without end.** It opens 900 connections to the part on the host and always more. The part holds 32 of them, and a reader's connection already open goes on | the part on the host runs out of descriptors, or serves nobody | the number of waiting ones has no bound |
| **The impostor gets no key.** A server with the lost certificate stands in the factory's place. Two things are looked at: what it received, and what a key it got is worth. A reader with no pin for it sends no `Authorization` header. A reader that still trusts the old pin loses it at its next comparison and sends no header after that. A key caught before gets 401 at the factory | a stolen private key turns into stolen reads | the reader sends its key before it checks the pin, never compares its pins, or the keys are not removed first |
| **The modes of the files.** `~/tehas/read` and `~/tehas/read-log` are 0700 and each file in them 0600, also while it is being written and with a loose umask | another account on the host reads the private key or the hashes | a file is made first and closed afterwards |
| **`read/` is left out of the pack.** `tehas state pack` with a full `~/tehas/read` gives a tar without any file or any byte of a key from it | the private key and the keys travel to another machine | `read` is added to the folders of the pack |
| **A removed key after a restore.** `~/tehas/read` is saved, a key is removed, the saved folder is put back and the written steps are run. The removed key gets 401 and no fact of the factory | a stolen key that was taken away is good again | the step `remove --all` is left out |
| **A removed key and an old list alone.** `keys.json` is saved, a key is removed and the saved file is put back. After a command, the health run or a minute of the server the key gets 401 and another key reads on. With `keys.log` missing, cut in a line, cut between two lines or not readable, no key is good, and `list` and the health file name the command to use | a stolen key that was taken away is good again, and nobody sees it | the log is not asked, or a cut one is believed |
| **The disk stays free.** 10,000 refused requests in one minute leave no more lines than there are kinds of refusal | a stranger fills the disk, and a low disk stops new cycles | each refusal writes a line |
| **A greedy key.** One key with `logs` asks again at once, without end. A second key's log read is answered within its first three tries | one reader keeps the logs from all others | the place goes to whoever asks first |
| **No text of a client in the log.** Odd paths, headers and parameters are sent, and none of their bytes is in the access log | forged lines, or a secret in the log | the server logs the address it was asked for |
| **Missing, wrong and removed keys look alike.** The three whole answers are equal but for the date | a stranger learns which ids exist | the refusal of a removed key differs |
| **A mask that is empty or old.** With a secret file that cannot be read the command ends with 78. With one newer than the server's start the health file warns | both doors show a secret alike, and the test of the two doors is green | the source is skipped without a word |
| **A field or a right that is not known.** A key in the store has one more field, and another a right of a later release. Both get 401. `remove --all` takes both out, also from a file that cannot be read | a limit that was put on a key is gone after a step back, and the key opens more than it should | the unknown field is ignored, or `--all` leaves such a key |
| **The clock is set back.** A key has ended and a command or the health run has seen it. The clock goes back to a day before its end. It still gets 401 | an ended key reads again | only the date is compared |
| **A key holder floods the log.** A key with `logs` asks for every run and file, without end, for a day of the test's clock. The line of its first read is still there, and so are another key's lines and the lines of keys made and removed | a thief wipes out the trace of what he read | the oldest line goes first, whoever it belongs to |
| **The command channel is shut.** The impostor stands in the factory's place and the reader cannot compare its pins. After three days it asks no more | false answers without an end | a failed comparison only tries again |
| **The part on the host passes no connection.** A program in the container tries to connect all that it was given anew, to a port that listens on the host. Nothing arrives there | whoever takes over the container reaches the host | the descriptor is passed in and no bytes are copied |
| **One part dies.** The container is killed, then the part on the host. Each time the port closes, and comes back with both | a port that takes connections with nobody behind it, or a container that nobody watches | the unit goes on with one of them |
| **An old state shuts the port.** The unit starts with a written time of two hours ago, and once more the clock jumps while it runs. The port is shut, a removed key that came back gets no connection, and `read confirm` opens it | a restored machine takes old keys before a person has come | the time is not compared, or only at the start |
| **A link of numbers alone.** The texts of a run name another address, and so does a file of links of another repository. Neither is in an answer, and a file that does not read costs the links alone | whoever writes an issue sends a reader to an address of their own | a link is taken from a text, or the repository is not compared |
| **The bound of the whole log.** The kept log is filled past 512 MiB, by one key with the most and others with less. It stays inside the bound. Every run that a key read is still named with its first and last time, also those of its first day, and the lines of keys made and removed are there | the disk fills up, or the theft itself is what gets dropped | the oldest days are dropped and not shrunk, or nothing bounds the whole |
| **A clock far ahead.** The clock stands two years ahead. The health run, `read-key make` and `read serve` run. The clock is put right, and every key that had not ended reads again, and no line of the kept log is gone | good keys end for good, and the evidence is deleted | a key is written down as ended, or a line deleted, without asking whether the clock is right |
| **The file of the time is gone.** `alive` and `current.pem` are missing and keys are there. The unit starts: the port stays shut, and neither file was made. With a time that is some seconds ahead it opens | a restored machine makes its own fresh time and takes old keys | the first certificate or the time is written before the comparison |
| **The uid at the socket.** A process of another account connects to the socket of the part on the host, with the folder opened to it for the test. It is given no connection | another account takes the readers' connections, or shuts them out | the uid is not asked |

### What the end-to-end run must show

1. Industry 2.4 with factory 2.3, and industry 2.3 with factory 2.4.
2. The same pages and the same queue by both doors for one factory.
3. The key that watches events is refused on a log.
4. A wrong pin, and then an ended certificate, stop the reads with a clear message.
   The factory's state is not `fail` and it goes on taking work. Commands
   still work, and nothing is asked over MCP or plain HTTP.
5. A renewal cut off at each step, with the watch running throughout and no event
   lost.
6. The connection from the workshop's container to a factory on the real isolated
   network, and none to anything it could not reach before.
7. A host's secret value and one of its private names, printed into a log, are
   hidden by both doors.
8. A step back from 2.4 to 2.3 and forward again, with no failed unit left behind and
   no old key that still works.
9. From inside the read server's container, no connection is accepted by the host's
   ports 22, 8080 to 8083 and 8095, a model endpoint, another container, a machine on the
   local network, one on the internet, or the link-local address
   where clouds answer with a machine's own data. The run is red when any one
   is. It is seen red once with a container on Docker's own bridge.
10. A new install, one issue taken to a merged pull request, all of it read over the
   new interface.

## How the work splits

| Ticket | Work | Change to its text |
| --- | --- | --- |
| tehas-app/tehas-factory#5937 | The key store, the three `read-key` commands, the check of a key and its rights as a function, the mask's new prefix | It should say that a name belongs to one reader, and name `remove --all` and the row for the exit statuses |
| tehas-app/tehas-factory#5938 | The three `read-cert` commands, the renewal, `~/tehas/read` and its place outside `tehas state pack` | "Commands ... drop the old one" goes: that is the reader's step and no command. It should name the steps after a restore, a copy or a return from 2.3 |
| tehas-app/tehas-factory#5939 | **First, a type for each kind of error in the shared crate**, with MCP's sentences unchanged. Then the program `tehas-read`, its unit, container, setting and health check; install and update; six routes and the refusals; the first `api/openapi.yaml`; the `route` lines | It should say that the typed errors come first, as a change of their own. It should say that the container gets the host's private names and the mask's sums, and that the health check warns and never fails. It should name the strangers' pool, that the host makes the links, the bounds of the container and that it has no network. It should ask for the trial below, before anything is built on it, and name `tehas read confirm` and the kept log. Six routes means five facts and the stop reason, which needs the runs' snapshot |
| tehas-app/tehas-factory#5940 | Runs, one run, a log in parts, the size, the two bounds on logs | It should say what a reader of a growing log may rely on, and test with all 32 connections |
| tehas-app/tehas-factory#5941 | The feature word, the contract, the manual with the two proxies and the copied machine, the notice, `agents.md` and `llms.txt` | It should say that it takes the mark `building` off the names, and does not bring them |
| tehas-app/tehas-industry#3403 | The forwarder from the workshop to a factory's port | none |
| tehas-app/tehas-standard#174 | The read interface's row among the standard's seams, MCP marked as going away | See below |

tehas-app/tehas-factory#5937 and tehas-app/tehas-factory#5938 can be built side by
side. tehas-app/tehas-factory#5939 has the most risk. The security reading should
look at it, at the certificate and at the key store.

**A small trial comes first** in tehas-app/tehas-factory#5939: the part on the host, a
container without a network, and nothing else of the interface. It shows that a TLS
connection goes through as bytes, that a program in the container can reach nothing but the
sockets that it is given (two in the trial, one since the host makes the links), that a client which stops reading holds its place no longer than the server's
time limit, that the port closes when either part is killed, and what rate of new
connections it bears. The security reader sees the result before more is built on it.
It was made on 27 December 2026 and its changes are taken into this page. No real network, no
real unit and not the adapter's real socket were part of it.

**Every planned name is written down from the first alpha** (std5, C15). From
`v2.4.0-alpha.1` on, the contract, the schemas, `api/openapi.yaml`,
`api/commands.txt` and `api/surface-2.4.txt` hold each command, setting, route,
field and refusal of this page, marked `building=read-interface`. A mark says that
the name is planned and promises nothing yet. The names come with the first of these
tickets that lands, and before that alpha is tagged. tehas-app/tehas-factory#5941
takes the marks off when the rest is built. Two details:

- The surface lists up to 2.3 hold no name that is still being built
  (`api/surface-2.3.txt`, its first lines). The list of 2.4 does, with the mark, and its
  test (`console/tests/surface.rs`) learns the mark first.
- The test of the OpenAPI document against the router leaves out a route that is
  marked and not yet served. It fails on a served route that the document lacks.

**The standard comes along.** A new external API needs its row in the standard's
table of seams before it ships (std5, contracts, section 3). tehas-app/tehas-standard#174
asks for the row. Two things should be added to it: that the read interface is
public, and a change to the sentence that an industry reaches a factory "only
through the factory API, its settings, its events and the host bridge", which
leaves this interface out.

The server's TLS is `rustls` with its `aws_lc_rs` provider, as the adapter has it
(`console/adapter/Cargo.toml:43`). It is not the `ring` provider: rustls 0.23.48 of 3 December
2026 marks that one as deprecated, because it has no key exchange that stands against a
quantum computer. This is said of the provider and not of the crate `ring`. A small static
server with each of them was built for this page: `aws_lc_rs` makes the program some 2 MB
larger, needs `musl-gcc`, which `install.sh` asks for already, and no `cmake`.

## For the security reader

This section gathers the facts of the design in one place, and its answers to the
questions of the security reading. It adds no rule.

### What the design trusts

- **The factory's user on its host, and root there.** Who has either can read every
  log unmasked, make any key and take the private key. Nothing here guards against
  them.
- **The command channel**, SSH or the platform's way to run a command. The first pin
  and every key pass over it. Who can use it can already change the factory.
- **The shared code**, which picks the fields, finds the files and masks the text. It
  is the same as MCP's.
- **The part on the host**, which copies every connection. It sees no more than anyone on the
  way, because TLS stays closed in it.
- **Docker's walls around the container, the TLS library** in the program, **and the two
  libraries that make the certificate** on the host.
- **The two clocks**, for the end of keys and certificates.
- **Each reader**, to keep its key secret and to check the pin before it sends it.

It does not trust the network, a forwarder on the way, other machines on the bridge,
or anyone without a key. The text inside logs, events, stop reasons, issue titles
and host messages was written by strangers and models. A reader takes it as data
and never as instructions.

### What each key can and cannot reach

| Who | Can read | Cannot |
| --- | --- | --- |
| No key, or a wrong, removed or ended one | nothing of the factory. It sees the certificate, that a server is there, and the date | learn which keys or routes exist |
| `status` | the state, the queue, issue titles, endings, host messages | events, runs, logs |
| `events` | the lines of the dispatcher's and the refresh log, masked and cut at 1000 characters, and the decisions | status, runs, logs |
| `runs` | the runs of the last 30 days, their figures, and why an issue stopped, with some free text, masked | the logs themselves |
| `logs` | the log files of those runs and of running cycles, masked. The `dispatch` log of an issue holds all its runs, older ones too. On a private repository this is its code, its issue text and what the models wrote | the host's own logs, any file by its name |
| A proxy that ends TLS | everything that passes it, and each reader's key | the factory's private key |
| Someone who took over the container | the four folders with **unmasked** logs, the snapshot, the hashes of the keys, the private key and that of a certificate that waits, the mask's sums, and each key that is sent meanwhile | change a file, but for false lines that it has the host write into the kept log, make a key, ask the adapter or the code host, get a token, connect to anything but the one socket |

No key changes anything, gives a key, or is a key of MCP. A key with `logs` alone
cannot list the runs. That is no protection: an id is an issue and a second, and can be
guessed.

The sums are SHA-256 with a salt, beside each value's length. Someone who has them
can try guesses. A long random secret cannot be found so. A short or common one can.

### What happens when something goes wrong

**A key is lost.** Whoever has it, and can reach the port, reads what its rights
open until it is removed or ends. `tehas read-key remove <id>` works from the next
request on. A request that is being answered is finished. The other keys and the
certificate are not touched. What was read stays read. If nobody notices the loss,
the end date stops it, after 90 days when none was given and 365 at most. The access
log shows how the key was used, by its id, and on which days it read which run's logs. It
is kept while the key is in the store and 90 days after. That the key was removed is kept
for good.

**The certificate's private key is lost.** Having it opens no route. It lets someone
who also stands on the network path pose as the factory: show false answers, and
collect the keys of the readers that come. It does not open traffic recorded
earlier, because TLS 1.3 uses a fresh secret for each connection and there are no
session tickets. There is no list of revoked certificates. The factory's own keys go
first, so what the impostor collects is worth nothing. Then the certificate is changed.
Each reader compares its pins at least once a day and drops the old one by itself, and stops
after three days in which it could not compare. It
takes the new one only by a person's word, and gets a new key after that. The order is in
"Special cases".

**An old state comes back**, by a restore, a copy or a return from 2.3. All keys go and a
new certificate is made before the unit starts. A machine that starts by itself sees that
the time it wrote last is old, and keeps the port shut until a person has come. It misses
a state younger than an hour, and a machine that wakes with its memory while the time
service is blocked.

**A renewal is cut off.** The old or the new certificate is served, always a whole
one, and the reader trusts it. No step opens a route, and none falls back to HTTP.
What can stay behind is a waiting private key in the folder and one trusted pin too
many. The next renewal cleans up both. If no renewal is ever finished, the health
file warns, then the certificate ends and reading stops. The factory works on.

**A reader asks without end.**

- *With a key:* it has at most 8 connections and 2 log answers. One log at a time is
  read and masked for everybody, and the place goes round by key, so each other key has
  its turn. Memory, processes and processor time are bounded by the container. Its lines
  in the log are bounded by the minute and by the day. Removing the key ends it.
- *Without a key:* it stays among the 32 places for strangers, for 5 s at most, and is
  closed first when its address holds the most of them. It takes no place of a reader and
  writes one counted line a minute. It reads nothing. A flood from many addresses can still
  keep out a reader that has not read before, and a flood through the readers' own forwarder
  any reader, while it lasts. That is a limit of this design. The rates are in "The limit of
  this".
- In both cases MCP, the commands and the factory's work go on, since the read
  server is a program of its own.

**A log holds a secret that the mask does not know.** It is served as it stands to
every key with `logs`, and through MCP to every full key. The mask is a net for
accidents and not a wall. It misses a secret in a form no pattern knows, one that
was changed or cut in pieces, and one that was added after the server started. The
health file warns of that last one. While a log grows, an earlier answer may also
show lines that the mask hides once a later line has come. What is sent cannot be
called back. The cure is to change the secret at its source, to take the log file
off the host, and to start the unit again if the secret is one of the host's
settings. The kept log says which key read that run's log, and on which day, while
the key is in the store and 90 days after.

### The answers to the six questions

1. **The access log names the run** and the word of the file on the log route, and
   the kind of each refusal. What tells of a key is kept while the key is in the store
   and 90 days after, inside a bound in size.
2. **The container has two processors at most, and at most half of the host's.** The
   place for masking goes round by key.
3. **Strangers have 32 places of their own**, 5 s in all until the key. When they are
   full, the oldest one of the address that holds the most is closed. They never take one
   of the 32 for readers, nor one of the 16 that are kept for addresses that have shown a good
   key.
4. **The read server has no socket at the adapter.** The host makes the links, so it takes
   no place of MCP's.
5. **No reader takes a new pin without a person**, but in a renewal that it began
   itself. It drops old pins by itself, and stops when it cannot compare them for three
   days.
6. **The container has no network.** It has one unix socket, that of the
   part on the host, which copies bytes. The end-to-end run is red when it reaches
   anything else.

## Open questions for the owner

1. **Is it all right that search, failures and outcomes have no direct replacement
   between 3.0 and the new MCP?** Recommended: yes, if the notice in 2.4 says so
   plainly. Nothing of ours uses them. A route can still be added in a later 2.x if
   someone asks.
2. **Is 90 days right for keys and certificates, with up to 365 on request?**
   Recommended: yes. The industry renews them without anyone noticing. A factory
   without an industry can take a year, and is warned ten weeks ahead.
