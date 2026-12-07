---
title: The commands that hold work back
description: "An outside cap, a drain, the records of what ended, and stopping a cycle by hand."
---

# The commands that hold work back

## tehas limit

```
tehas limit [--json]
tehas limit set --cycles N [--plan on|off] [--for SECONDS | --until TIME] [--reason TEXT] [--json]
tehas limit clear
```

```
limit     1 cycle at once, planning off, until 2026-10-17T14:05:00Z: held for alpha
```

Sets, shows or clears the limit in `~/tehas/state/limit.json` (mode 600). The
dispatcher reads it on every poll: room for new cycles is the smaller of
`--cycles` and `TEHAS_MAX_CYCLES`, less the cycles running, and its
hold is `limit`. With `--plan off` no new planning session starts; an answer to a planning
question still runs. One that expired or cannot be read holds every start, answers and
answered retries included, while the poll goes on cleaning up. A `set` or `clear`
that lets more cycles run while the last poll's demand has an issue waiting
asks for a poll, as `tehas wake` does. See
[Limit and drain](/operating#limit-and-drain) and
[the factory API](/api#tehas-limit) for the JSON. The reading, the checks of an
argument that reaches it, the write and the words of the answer are the
console's (`~/tehas/libexec/console flags limit`); the command checks the shape
of its arguments, loads the settings, and stops with 78 without an instance or
1 when the file could not be written. Exit 0; 64 on a bad
argument, which writes nothing; 78 without an instance.

## tehas config

```
tehas config set NAME=VALUE [NAME=VALUE...]
```

```
TEHAS_SLICE_CONTAINERS 2 -> 4: the next poll takes it
container ceiling 12288 MiB, was 24576 MiB, for each container started from now
```

Changes `TEHAS_MAX_CYCLES` or `TEHAS_SLICE_CONTAINERS` in `instance.env`
while the factory runs. `tehas limit` only caps below `TEHAS_MAX_CYCLES`, in
a file of its own; this changes the settings themselves, up or down. Any
other name is 64: change it in the file and run `tehas setup`.

The command checks everything before it writes: each value by its rule, the
file as it will be (a `TEHAS_WORKSTREAMS` above 1 refuses a
`TEHAS_MAX_CYCLES` above 1), and that the reserve fits under the new
container ceiling. Each of the two names it sets must be assigned on
exactly one plain line, or not at all: `NAME=value` from the start of the
line, the value a number or a word of letters, digits and `_ . , : / @ % +
= -`, quoted whole or not. A line that is indented, starts with `export`,
shares its line with another command, or holds a redirection such as `<` or
`>`, a `$`, an open quote or a trailing backslash is 78, and so is a name
set on more than one line, even inside an `if` or inside the quoted value
of another setting; you edit the file and run `tehas setup`. A file that
holds a here-doc (a `<<` that is not `<<<`, on any line that is not a
comment), or a line that is not a comment and ends in a backslash, is 78
too: edit it by hand. Then the command asks bash whether the lines before
each counted line form complete commands: it parses them with `bash -n`
from a copy beside the file, mode 600, removed afterwards. When they do
not, the counted line is part of a larger command, such as the tail of a
`&&`, a pipe, an open quote or an `if` whose `fi` comes later, and the
command is 78: edit the file by hand. A simple `if ... fi` block above or
below the counted lines is fine.

These checks read lines, not shell, except the `bash -n` parse. The
command then runs the file's shell: it sources the file as it is, and the
file as it will be once, from a copy beside it, `.instance.env.<pid>.<i>.check`, mode 600, removed afterwards,
both in the environment of the command and not of the units. While the copy
is sourced, `$0` and `BASH_SOURCE` name the copy, not `instance.env`. A kill
during the check can leave the copy behind; it holds no token and is safe
to delete. A file bash cannot source, such as an `if` left without its
`fi`, is 78. So is a new file that does not end up with the values asked
for, as when a later line sets the name again, and one that gives any other
setting another value than the old file did. The check compares what the
two sources leave set, not the commands they run.

The checks do not prove that the rewrite keeps the meaning of a file. An
ordinary file, of assignments, comments, blank lines and simple top-level
blocks such as an `if` that sources a private file, is rewritten as
described. A file whose shell uses one of the two lines inside a larger
construct is not supported. `instance.env` is the operator's own code: it
runs as the tehas user in every command that loads the settings, so the
checks guard against a mistake, not against a file written to pass them.

An `instance.env` that is a symbolic link is 78 too: the write would replace
the link with a file. When every check passes, it rewrites those lines,
keeps every other line as it was, puts the file in place whole at mode 600, and
asks for a poll. The next poll takes the counts, and `capacity` in
`tehas status --json` shows them. Nothing is stopped: a lower count only
holds new starts. When the instance directory is a git checkout, `git
status` there shows `instance.env` changed after a write, until the change
is committed.

Each container's ceiling is the slice's memory over
`TEHAS_SLICE_CONTAINERS`. A running cycle sizes its next container with the
count it started under, so while cycles run, a change that would make the
ceiling smaller is 75 and writes nothing; `tehas drain` waits for them. A
change of `TEHAS_MAX_CYCLES` alone always passes. The refusal sees only
cycles that hold their lock: it does not count planning turns or sessions,
or a cycle that is starting. So the safe order for a raise of
`TEHAS_SLICE_CONTAINERS` is `tehas drain --wait 3600`, then
`tehas config set`, then `tehas limit clear`.

When another writer, such as `tehas setup`, changes the file while the
command runs, it is 75 too. That check is best effort: the two share no
lock, so do not run them at once.
On a machine that grows, grow it and reload the slice first
([Resize](/resize#changing-the-counts)), then set the counts.

A program that renders `instance.env` for the factory writes its own counts
at its next push. See [the factory API](/api#tehas-config). Exit 0 written,
or already so and nothing written;
1 the file could not be read or written; 64 a bad argument or a name it does
not set; 75 nothing written, try again later; 78 a setting refused it.

## tehas drain

```
tehas drain [--wait SECONDS] [--json]
```

Sets the limit `--cycles 0 --plan off --reason draining`, which does not
expire, then with `--wait` waits up to that long for the running cycles to
end. Exit 0 when none is running, 3 when some still are or a poll held its
lock for the whole wait (`not drained:`, `drained: false` with `--json`). Each
exit 0 or 3 prints the answer. `tehas limit clear` ends it.

While the factory stands drained the dispatcher's hold line names the way out:
it ends `; tehas limit clear starts the factory`, after the words a limit of no
cycles at once has always said (`holding: the limit allows 0 cycles at once and
0 are running: draining`). The suffix comes only when nothing runs, planning is
off and the limit carries no time that has run out; a limit that merely holds
every slot, or one that expired, keeps its words. `tehas update` on such a
factory ends with the same command in a line of its own (see
[tehas update](/tools-update#from-a-release)).

## tehas history

```
tehas history [--json] [--after CURSOR] [--issue N]
```

What has ended, oldest first: one line for each cycle and each planning turn,
in the order the state store wrote them, with `kind` telling them apart. It reads both from the state store
(`history-show`), so it needs no network, takes no lock a running cycle holds, and writes
nothing. A line it cannot read is left out, not an error. A store that does not
answer prints nothing, never a listing without the cycles: exit 1 when it was
busy, 78 when it is not installed or cannot be used.

`store prune` removes the history of an issue whose cycle ended more than its
window ago, keeping that issue's last row of each of the two tables, so a
`tehas history` of a long-closed issue gives one line of it and `--after` still
reads the lines it has not seen. `store upkeep` runs it with the window
`tehasbot clean` uses; see [Backups and restore](/operating#backups-and-restore).

`--after` takes the `next` the command printed before, so a program that keeps
it reads each line once. `--issue` takes one issue's lines, its cycle and its
planning turns together. Every field and the line it comes from are in
[the factory API](/api#tehas-history).

## tehas export

```
tehas export [--json] --after CURSOR <dir>
```

Copies what a person reading a cycle needs into `<dir>`: the cycle's result,
its logs and its agents' transcripts, each cycle in a
directory of its own named by its cursor. `--after` is required, so a program
that keeps the cursor it is given copies each cycle once.

Every file goes through the console's mask, so a token or a private address
that reached a log does not reach the copy, whatever bytes a file holds, and a
file over 32 MiB is left out. The mask catches
accidents and cannot stop what no pattern knows, so an export is still a copy of
what a cycle wrote. An export is never written under the factory's home, not
even through a link. The dispatcher's sweep removes
`~/.pi/agent/ensemble-runs/issue-<issue>` with the issue's workspace, so an
export of an issue the sweep has taken has no transcripts: its records and logs
are still copied. See
[the factory API](/api#tehas-export).

## tehas state

```
tehas state pack [--rehearse] -
tehas state unpack [--rehearse] -
```

Moves a stopped factory's state to another machine as one tar: `pack` writes it
to standard output and `unpack` reads it from standard input. It holds
`state/`, `repos/`, `live/` and `mcp/` of the home and the store as a copy the
store made of itself, behind a `tehas-state.json` that names the release and
the schema; the live token (`state/github`) is left out, and the target keeps
its own. `pack` refuses while a cycle or a planning turn runs or a `tehas-*`
unit is active. A cycle killed before it reported, by a power loss or the OOM
killer, leaves its record open with its lock free: `pack` refuses that too and
says `the cycle for #N was killed before it reported and its record is open:
tehas stop N ends it`. `--rehearse` does not refuse, changes nothing and marks the tar a
rehearsal that `unpack` takes only with `--rehearse`, which replaces the
target's state as `unpack` does: the old state is gone, so use it only on a
machine that will be rebuilt. `unpack` refuses while a
unit is active, another release or schema, a bad manifest, a link that is
absolute, leaves its directory or has a `..` after a name, a device, pipe or
socket, and a setuid, setgid or world-writable entry. It replaces the
four directories only after it has checked the tar and the store in a
directory beside the home, and starts no unit.

`pack` sends the tar only after tar has ended well, so a `pack` that fails sends
nothing and `unpack` replaces nothing. Run the pipe with `set -o pipefail`; the
source's files are untouched by a failed run, so run it again; its units stay
down until you start them (see
[Backups and restore](/operating#backups-and-restore)). `unpack` needs room
beside the home for the archive and the extracted tree. After `unpack`, restart
the docs container, because `live/` is a bind mount:
`. ~/tehas/env.sh && docker compose -f ~/tehas/edge/docs.compose.yaml up -d --force-recreate`. See
[the factory API](/api#tehas-state).

## tehas pause

```
tehas pause                                   # pause this host
tehas pause --reason "waiting for the gate"   # and say why
```

Writes the pause flag, `~/tehas/state/pause.json`, holding who set it, when and
why, in a file with mode 600. While it is there the dispatcher starts nothing:
no cycle, no planning turn, no answer to a planning question, no retry by an
answer. A cycle already running finishes, and the poll still stops one whose issue
is closed or whose pull request is merged or closed, and still clears an issue
marked `tehas:running` with no cycle behind it. The flag is read without asking
GitHub anything, so a host can be paused when GitHub cannot be reached. Pausing a
paused host succeeds and keeps the first flag, except over the update's hold of
a failed carry read: there the pause writes a flag of the operator's own, which
no later read lifts. The reason is the value of
`--reason`, kept to 200 characters, and it reaches pages that may be public. A
reason given without `--reason` is refused with 64 and names the flag.

The reading, the checks of the reason, the write and the words of the answer are
the console's (`~/tehas/libexec/console flags pause`); the command checks its
arguments, loads the settings, and stops with 78 without an
instance or a console. A flag is written through `pause.json.new`, mode 600, and
put in place by a rename, so what is there is always a whole flag.

Exit 0 when the host is paused, 64 on a bad argument, 78 when the
instance settings are missing or malformed, which writes nothing, 1 when the flag
could not be written, a directory in its way among them.

## tehas resume

```
tehas resume     # remove this host's pause flag
```

Removes the flag, and succeeds when there is none; the name the flag is written
through goes with it, so a leftover of an interrupted `tehas pause` cannot
outlive the flag. A name of the flag is taken away only when it holds a regular
file of this account, so a symlink left on one of them is reported and stays
where it is rather than being followed.
Removing it is the console's (`console flags pause clear`). It asks GitHub
nothing.

Exit 0 when the flag is gone, 64 on any argument, 78
when the instance settings are missing or malformed, 1 when a name of the flag
could not be removed, or is not this account's to remove.

## tehas stop

```
tehas stop 12                      # end the cycle for issue 12, take its workspace too
tehas stop 12 --keep-workspace     # end it and keep the workspace to read
```

Ends a cycle by hand and clears what it left on this host. It asks
`tehas-cycle@12.service` to stop, waits up to 10 seconds for the cycle to let go
of its lock, and removes the container `tehas-work-12` when it is still there.
Then it removes what says a cycle runs, owes something, or is parked:
`~/tehas/state/cycles/12.lock` with `.cid`, `.done`, `.stalled`,
`.timed`, `.signal`, `.oom`, `.forks`, `.disk`, `.nostart`, `.lean-refused`,
`.refused`, `.plugin-files-changed`, `.refresh-conflict`, `.comments`, `.progress.json`, `.result.json`, `.freeze`,
`.frozen` and `.heads`, a `.nostart.new`, `.runner_exit.new` or `.status.new` whose
write never finished, `~/tehas/live/console-12.txt`, `~/.pi/agent/ensemble-runs/issue-12`, and the
workspace `~/tehas/work/<name>-12` with its `.state`, `.before-retry` and
`.images` beside it. `--keep-workspace` keeps the workspace for you to read.

Before it asks the unit to stop, it writes `state/cycles/12.stopped`: the time
and the account that ran it. The cycle's record then says "A person stopped it
with `tehas stop` (<account>, at <UTC time>)", and its status stays
`interrupted`. When the file cannot be written, the stop goes through and says
so on stderr.

A cycle killed outright never reports, so its record in the state store stays
open. Once the unit is gone and the lock is free, `tehas stop` ends that record
as stopped, before the lock file goes, and says `ended the record of the cycle
of #12 as stopped`. A cycle quiet for two minutes may have been ended as
`lost` by the poll in the moment before; then it says `the record of the
cycle of #12 was already ended as lost`. An open record counts as something to stop. A record that
cannot be read or ended leaves the lock file and everything else where it is,
is said on stderr, and exits 1: run it again. A state store that is not
installed changes nothing, exit 78.

The park of issue 12, on the state store, then asks for nothing more, before
the lock file goes: its question is taken off the record (`took the park
question of #12 off the record`), so an answer to it starts nothing, and its
one retry is spent (`spent the retry of the park of #12`), so the dispatcher
does not start the issue again on its own after a provider outage. A park that
still has a question or an unspent retry counts as something to stop. A park
that cannot be read or cleared leaves everything where it is and exits 1, or 78
when the store cannot be used.

It keeps the cycle's record and every log: its record, history, park and
approval in the state store, `state/cycles/12.json`, `.manifest.json`, `.runner_exit` and
`.status`, and everything under `~/tehas/logs/`. A cycle stopped by hand did not
end well, and nothing here records its pi-rukas as proven.

It prints one line for each thing it stopped or removed, and
`nothing to stop for #12` when there is nothing to do, so running it twice is
safe. It names only paths for the number it was given: stopping 12 touches
nothing of 120. Nothing is removed while a cycle holds that issue's lock, and a
cycle that still holds it after the stop is left whole and said.

Its last step is the issue's own. When it stopped or removed something on this
host, and nothing of that failed, it reads issue 12 through the tickets port
(`several`, see [the forge](forge.md)) and takes `tehas:running` off when it is
there and no cycle of issue 12 holds its lock again (`unmark`), said as
`removed tehas:running from #12`. Both go through the `gh` on `PATH`. It adds
no other label and writes no comment.
A run that found nothing to do here makes no GitHub call, and a stop whose host
part failed leaves the label where it is: while a container still works on with
the bot's token, `tehas:running` is what the poll needs to park the issue. Each
call gets 10 seconds, and one that has not ended 5 seconds after it is asked
to stop is killed. A label it cannot read is said as `WARN: the labels of #12
could not be read, so tehas:running stays on the issue`, one it cannot take off
as `WARN: tehas:running could not be taken off #12`, and a cycle that took this
issue's lock again while the host was cleared as `WARN: a cycle for #12 holds
its lock again, so tehas:running stays on the issue`. For the first two the
host is already cleared, and a second run finds nothing to clear here and asks
GitHub for nothing: the label then goes by hand, or the poll parks the issue.
For the third there is a cycle of issue 12 on this host, and that cycle owns
`tehas:running`: it takes the label off when it ends, and taking it off by hand
while it runs takes the label out from under it. Running this again ends that
cycle too, as stopping any other cycle does. A number that is not an issue
of this project, a pull request's number or no item at all, is said on stderr
as `#12 is not an issue; tehas stops only issues`, exit 1, and nothing is
taken off: no read failed, so no warning about the labels is said.

Exit 0 when the leftovers are gone or there was nothing to do, 1 when the cycle
still holds its lock after the stop, something could not be removed,
`tehas:running` could not be read or taken off the issue, or a cycle of that
issue took its lock again before the label was read, the number is not an
issue, or the cycle's record could not be read or ended, 64 with no issue number, an issue that is not a
positive number, or an argument it does not know, 78 when the instance
settings are missing or malformed or the state store is not installed or
cannot be used, which changes nothing.

## tehas plugin

```
tehas plugin [--json]
tehas plugin review <name> [<commit>] [--json]
tehas plugin run <name>
tehas plugin hook <name> <pr>
tehas plugin log <name> [--hook <pr>]
tehas plugin check <dir> [--json]
tehas plugin test <dir> [--filter <text>] [--json]
tehas plugin call <name> <tool> --args <json> [--login <login>] [--json]
```

The plugins of this factory, as its settings set them: each one's pin, what
is granted at the pin, its state: `unbuilt`, `building`, `ready` or
`refused` with why, as the last `tehas update` left it, its last run and the
model tokens its runs used today, from the state store, and why its hook's
last commit status could not be written, when it could not. With the feature on,
`tehas update` fetches each pin into `~/tehas/plugins/<name>/repo.git`,
checks its manifest, skills, Dockerfile and `dist/`, pulls its base images by digest
and builds its image with no network, then prunes the repository to the pin's
commit. A plugin that breaks a rule is refused and left off, and the update
exits 1 at the end. A plugin taken out of `TEHAS_PLUGINS` loses its images
and its directory.

`review` fetches a commit, the pin by default, and prints what it asks, what
each ask lets it do and whether it is granted, the base images and their
ONBUILD triggers, where the model runs (the provider of
`PI_ENSEMBLE_SUBAGENT_PROVIDER`, on this host or another), the hash of
`dist/` (below), what changed since the pin and the lines to write. It writes nothing but the fetched objects and
the base images.
Exit 0; 1 the fetch or the read failed; 3 refused, with why; 64; 78.

`run` asks for a refresh now and `hook` for the plugin's hook on an open pull
request of the bot's, at its current head. The bot's means its author is the
factory's account by the id `~/tehas/state/account-ids` records for the
login in `~/tehas/state/github/login`, not by the login alone, and its head
is in the repository itself. With no id recorded, `hook` stops with 78 and
says so, before it asks GitHub anything: `console ids record` records the
pair when the bot is the millwright login (`TEHAS_MILLWRIGHT_LOGIN`). Each
writes a request under
`~/tehas/plugins/<name>/` and starts a unit with `systemctl --user start
--no-block`, and waits for nothing: `tehas-plugin@<name>.service` for a
refresh, `tehas-plugin-hook@<name>-<pr>.service` for a hook. Exit 0 asked; 3
one is running, the plugin is not ready, or there is no such open bot pull
request; 1 GitHub or systemd failed; 64; 78. A plugin refused because its
`/state` passed the disk limit runs again only through `run`.

`log` prints the last run's log, at most 1 MiB, as the plugin wrote it: the
last refresh's, or with `--hook` the last hook's on that pull request.
Exit 0; 3 none; 64; 78.

A run is one container of the plugin's image, started by `tehas-plugin`:
the arguments of [the security part of the
spec](https://github.com/tehas-app/tehas-factory/blob/main/docs/specs/2026-11-21-plugins-security.md),
a row in `plugin_runs`, a clone of the product's mirror at the run's head
when `product` is granted, the model socket when `model` is (a refresh only:
a hook gets no model in v1), `docker kill` at
the manifest's timeout, then `/out` read through the tar reader: a refresh's
view, with `view` or a `view:<id>` of its manifest granted, swapped into
`~/tehas/plugins/<name>/view/` with one rename, carrying `_tehas/commit`,
the plugin's commit it ran at, and not swapped in when `tehas update` moved
the plugin's state to another commit while it ran; a hook's
`/out/_tehas/verdict.json` (`api/plugin-verdict.schema.json`) kept as
`hooks/<pr>.verdict.json` until the tick removes it. The volumes are measured against `disk`, and the
container, its `/work` and `/out` and the run's files are removed. The row
ends `done`, `failed`, `timeout` or `lost`, with the model's tokens. A hook
waits for a refresh of the same plugin to end, at most one hook of a plugin
and two in all run at once, and a request for the same pull request written
while one runs, even at the same head, runs after it. A hook takes its
request before it runs, and reads the plugin's pin, grants and state again
before each run: a plugin no longer ready at its pin or no longer granted
`hook:after:change.offered` runs nothing and posts nothing. With `product` granted the
hook fetches the pull request's head into the mirror as
`refs/tehas/plugin-pr/<name>/<pr>`, one ref for each plugin, and when that
head moved since the request it asks GitHub for the head and base together
and runs with both, or does not run when GitHub gives another head.

A cycle asks for the hooks itself, on its event `change.offered`
([Events](/api#events)). After its report the cycle raises the events of its
history line; a line that names a pull request, was not stopped by a signal,
and did not end `refused` or `merged` raises `change.offered`, a refresh's
too. The plugins' bridge, a listener of the cycle's events while plugins are
on, then reads that pull request from GitHub, as the factory's account. It
is the bot's as for `hook` above: by the id `~/tehas/state/account-ids`
records, with its head in the repository itself. For each plugin granted
`hook:after:change.offered` and ready at its pin it writes
`~/tehas/plugins/<name>/hooks/<pr>.json` (the pull request, its head as
GitHub gave it, its base, the issue and the event's envelope) and starts
`tehas-plugin-hook@<name>-<pr>.service`. It waits for none of them. A hook
holds no slot, lock or label. A merged or closed pull request, or one not
the bot's, gets no hook.
The hook's `/run/context.json` has the envelope as `event`; a hook run by
hand with `tehas plugin hook` has none.

When a hook ends, `tehas-plugin` asks GitHub for the pull request's head and
posts one commit status on the head the hook read, and nothing else, never
a comment: context `tehas/plugin/<name>`; `success` for a `pass` or `note`
verdict; `error` with "the plugin's hook did not finish" for a hook that
failed, ran out of time or left a verdict that breaks its schema. The
description is the verdict's summary, cleaned as a question comment is
(check boxes, `<!--` markers and `@` mentions disarmed, secret-looking text
masked) and cut at 140 characters. With `view` granted the status links to
`https://plugin-<name>.<TEHAS_DOMAIN>/_hooks/<pr>`, or the one-level name
when `TEHAS_EDGE_ONE_LEVEL` is on, where the gate shows the head the hook
read and its findings, or that the hook did not finish. A post that fails is tried once more. GitHub
refuses a status with 403 when the App lacks "Commit statuses: Read and
write" ([the App's permissions](/github-app)): the refusal is kept in
`~/tehas/plugins/<name>/status-unwritten`, and `tehas plugin` says "the
status could not be written" (`status_unwritten` in `--json`) until a status
is written. A head that moved while the hook ran gets the status on the
commit the hook read, then a new request for the new head, which runs next.

`call` runs one call of a tool of a ready plugin, granted `tool:<id>` at
the pin, and prints its answer, one JSON object, or `{"api":1,"answer":...}`
with `--json`. The arguments are checked against the tool's `params` and
are at most 2 KiB. The image runs attached by the arguments of
`test/fixtures/argv/plugin-call`: no network, no product, no model,
`/state` read only, the arguments at `/run/call.json`, no log kept, killed
at the tool's timeout. Its stdout is the answer, at most 16 KiB, and its
stderr is dropped. At most two calls of a plugin run at once and one of
each caller; one past that is refused as busy and leaves no row. A call
with `--login` is that person's: the login must have `TEHAS_PLUGIN_ACCESS`
on `TEHAS_REPO`, checked as the plugins' gate checks it, by GitHub user id,
on every call, since a verdict kept for a login could pass for whoever holds
that login next. No access, or GitHub not
answering, is a refusal, and a person's lock is by their user id. The row,
kind `call`, keeps the time, the result and the answer's size, and no
login, and the run's files are removed. `tehas plugin` leaves calls out
of its last run, in the store's query. With `--json` every outcome but
78 is one object on stdout: the answer, or `{"api":1,"error":"..."}` with
why. Exit 0 answered; 1 the tool did not answer; 3 refused, busy among
them; 64 arguments the tool's `params` refuse; 78.

`tehas-plugin.timer` runs `tehasbot plugin tick` every 10 minutes. It reads
the head the poll fetched into the product's mirror, asks GitHub nothing,
and asks for a refresh of each ready plugin whose last refresh began at
another head. It starts nothing while the factory is paused by
`state/pause.json`, drained, read-only, or while `tehas update` runs, and
says why in `~/tehas/logs/plugins.log`, where the runs write too. It removes
the containers, volumes and files a run that died left, and ends its row as
`lost`, but not while a call of the plugin runs. It removes a hook's `hooks/<pr>.verdict.json`, and that pull
request's request unless its hook runs, when the verdict's head is in the
default branch of the mirror (merged), or when the verdict is older than 30
days (closed or left). Each removal is logged with why. `install.sh` installs `tehas-plugin`, the two templates, the timer
and its service only while the feature is on, and a first install enables
the timer.

`check` reads a plugin's folder on this machine as `review` reads a commit:
the manifest, its skills' text and the Dockerfile's rules, each ask known and
not reserved. It needs no instance settings, runs no git or docker and
reaches no network, so a plugin's author runs it anywhere tehas unpacks, with
the feature off too. It reads only the folder's regular files, through no
link. The bases' ONBUILD triggers need a pull, so `check` leaves them to
`review` and `tehas update` and says so. Exit 0 the folder keeps the rules;
3 refused, with why, a folder with no manifest among them; 64.

`test` runs the built tests of the plugin in a folder on this machine: each
WebAssembly component of `dist/test/*.wasm` of the world `plugin-test`
(`api/wit/test.wit`), in the order of their names, once, in a store of its
own in the operator's program, `tehas-operator` beside `tehas`, against
tehas's fakes of the host functions and under the manifest's grants and
`timeout`. A case starts from the
manifest's grants; a test may set others through its fake. It needs no
instance settings, runs no git or docker and reaches no network, but runs
only with the feature on. It prints each case, `pass` or `fail` with why, a
test that did not run with why, and the count; `--filter <text>` runs the
cases whose names hold the text. A test written in JavaScript runs through
the same runner once the engine is in the operator. Exit 0 every case
passed; 1 a case failed or a test did not run, or `tehas-operator` is not
there, does not run or gives no answer that reads; 64; 78 the feature is
off, or the folder holds no manifest that reads or no test. With `--json` it
prints one object, `api/plugin-test.schema.json`:

| Field | What it holds |
| --- | --- |
| `tests` | Each test file of `dist/test`, in the order of their names. |
| `tests.file` | The test's path in the folder. |
| `tests.cases` | The cases the test ran, by name; empty when it did not run. |
| `tests.cases.name` | The case's name, as the test gave it. |
| `tests.cases.failure` | Why the case failed; left out when it passed. |
| `tests.failure` | Why the test did not run; left out when it ran. |
| `passed` | The cases that passed. |
| `failed` | The cases that failed, and the tests that did not run. |

`check`, `review` and `tehas update` also vet the plugin's `dist/`, the code
that runs, before anything runs it. Vetting is an aid to the person who
approves a plugin, not the fence: the gate's content security policy on
every view, the sandbox of the frame a view runs in, and the grant check on
every call of a run are the boundary. It refuses what it cannot read for
certain:

- Only JavaScript, HTML, CSS, a `.wasm` the manifest's `wasm` or
  `view_wasm` lists, the files its `vendor` lists with their sha256, and
  for an adapter its route table at `dist/routes.json`, read as
  `api/adapter-routes.schema.json` describes it, every object closed. The
  plugin renders the table; tehas reads it only from the released
  package, by its vetted hash.
  The files the manifest names (`driver`, each view's and hook's entry,
  each module) must be there. Nothing may sit in `dist/view/_kit/`, where
  the gate serves the kit. A file's name holds only ASCII letters, digits
  and `.`, `_`, `-` and `/`, with no empty, `.` or `..` part, so a `%`, a
  backslash or a space cannot make a browser read it as another name.
- The caps: 512 KiB for `dist/view/` without its `wasm/`, 16 MiB for
  `dist/view/wasm/`, 8 MiB for `dist/vendor/`, 32 MiB for `dist/wasm/` and
  8 MiB for each module. A file of any other part is read up to 8 MiB.
- The plugin's own code, every JavaScript file but a listed library's: no
  line over 1,000 characters. Each file is parsed as a module by oxc, a
  parser of JavaScript, with the early errors of strict code (a legacy
  octal, a parameter named twice, `delete` of a name), and a file with any
  error the parser reports is refused. A file of `dist/view/` is read
  again as a classic script, which a view's module can load with a
  `<script src>`, where it parses as one: a `/` after `await` divides
  there, so what the module read takes for a pattern can be code, and
  what either read refuses is refused. In the parsed code vetting refuses `eval`, `Function` and
  `constructor` as any name, property or string (the name of a class's own
  constructor is allowed), a `with` statement, an `import()` of anything
  but a plain string, `<!--` and `-->` outside strings, comments and
  regular expressions, and a source map. Names and strings are read as the
  parser decodes them, so an escape or a space beyond ASCII does not change
  what vetting sees. A parse cannot see every way to run a string as code
  (a property computed at run time, a string given to a timer): those are
  left to the checks at run time.
- A driver imports only files of `dist/` and `tehas`. A view imports only
  files of `dist/view/`, the files `vendor` lists, the kit at
  `_kit/island.js` and `_kit/kit.css`, `solid-js` and `@solidjs/web`. A
  listed library's JavaScript that the plugin's code or pages reach, by
  an import or a load, is read too, as a module or else as a classic
  script: its imports as written are only the files `vendor` lists,
  `solid-js` and `@solidjs/web`, never `tehas`, a `node:` module or a URL,
  with no `import()` of a computed name, and it holds no `eval`, `Function`
  or `constructor` as a name, a property or a string, as the plugin's own
  code does not, for code built from a string can import what no import
  shows; it keeps no other rule of the plugin's own code. One library is
  reviewed by hand and let through with `Function` and `constructor`, by
  the sha256 of its file: elkjs 0.11.0's and 0.9.3's `lib/elk.bundled.js`
  as npm publishes them, generated output whose `Function` a view's
  policy still blocks and a driver runs under its grants. Each is held to
  its imports and `eval` as any library, and a file of any other sha256 is
  not let through.
  A listed file nothing of the plugin's reaches, such as a library's own
  tools, runs in no driver and no view and is held to its sha256 alone.
  Each address is resolved by the URL parser of the URL standard, as a
  browser resolves it. One with a scheme (`https:`, `x:` and the rest; a
  `data:` address is below) is refused whatever it names, and one holding
  a backslash or an ASCII control character is refused outright, as a
  browser reads it as another address.
- A page or a sheet loads nothing from outside through the attributes and
  rules listed here: no address that resolves to another origin, nor to a
  file out of `dist/view/` but a listed library's. A page is read by html5ever, the
  tokenizer and the tree builder of the HTML standard, so its tags,
  comments, character references, the text of its raw text elements and
  what `<svg>` and `<math>` hold are what a browser builds; a sheet is read
  by cssparser, the tokenizer of the CSS standard. A page's addresses are read from
  `src`, `href`, `xlink:href`, `srcset`, `imagesrcset`, `data`, `action`,
  `formaction`, `poster`, `background`, `manifest`, `ping`, a refresh's
  `content`, its `style` attributes and tags, the page in a `srcdoc` (four
  levels of `srcdoc` deep; a fifth is refused, not read), and
  each other attribute of an SVG or MathML element that holds a `(`, read
  as CSS (`fill`, `stroke`, `mask`, `clip-path`, `filter`, `cursor` and
  the markers take a `url()`);
  a sheet's from `@import`, `url()`, `image-set()` and `src()`, read
  through its escapes and comments as a browser reads them, and a string a
  line's end cuts is refused. A `data:` address is kept only for an image or a
  medium. A page holds no script of its own: no `<script>` body and no
  event handler such as `onload`, and every `<script>` is `type=module`.
  The gate's policy names every inline block of a page by its hash, so for
  a script written into a page this refusal is the only check. Refused,
  not guessed at: markup a browser reads only by recovering from an error
  (a `<` that starts no tag, a character reference with no `;`, an
  attribute given twice), an HTML comment or what a browser reads as one
  (`<?`, `<!x`, `</ `), a `<` in the text of a `textarea`, `title`,
  `noscript`, `xmp`, `noembed`, `noframes` or `iframe`, markup in a style
  tag, a `<plaintext>`, a `<base>`, an SVG `<animate>` or
  `<set>`, `attributionsrc`, and elements nested deeper than 512, past
  what a browser builds.
- The work of reading pages is bounded. The plugin's pages, with the pages
  in their `srcdoc`s, build no more than 65,536 elements and give them no
  more than 262,144 attributes and 4 MiB of attribute names and values in
  all, one budget for all of a plugin's pages, counting the formatting
  elements (`<b>`, `<i>`, `<a>` and the like) a browser opens again for
  each paragraph, each with a copy of its attributes, and the attributes
  the tree builder compares when a new one opens: a plugin past it is
  refused at the page where it ran out. An element with more than 256
  attributes is refused; every `<` is counted as the start of a tag for
  it, so a `<` and a letter followed by more than 256 words before a `>`,
  in text, a script, a comment or an attribute's value, is refused too. A
  page's first 16 errors of the tokenizer are each refused, and the rest
  are counted in one more line. In the tests, a plugin of each shape found
  so far at the view's cap (512 KiB) is vetted in under 1 s and 256 MiB in
  a release build.
- Each function of `tehas` the code uses is one of `tehas:plugin@2.0.0`'s
  (`api/wit/functions.txt`), and the manifest asks what it needs: `git.*`
  `product` or `history`, `model.chat` `model:<tokens>`, and `wasm.load` a
  module of `wasm`. The `fs` calls need no ask here, as a run always reads
  and writes its own `/out`; at run time each path is held to its grant.
  A namespace passed on whole, or an `import()` of `tehas`, needs them all.
  A test holds this table to the grants a run is given.

Each answer gives the hash of `dist/`, the sha256 of what
`find dist -type f | LC_ALL=C sort | xargs sha256sum` prints, and `review`
says when it changed since the pin. Both name what they do not check yet:
that the engine parses the code and the plugin's tests pass, each library
against its upstream, the audit of each module, and each import of
`solid-js` and `@solidjs/web` against the kit's exports.

Plugins are still being built in this release, so every subcommand but
`check` exits 78. [Plugins](/plugins) says how to set one up and run it. See the
`TEHAS_PLUGIN` rows of
[the settings table](/tools#instance-settings) and [what the feature leaves
visible](/contract#plugins).

### The gate of the views

A plugin's view is served at `plugin-<name>.<domain>`, and the sign-in at
`plugins.<domain>`, only by `tehas-plugin-gate`, behind a GitHub sign-in. Its
unit, `tehas-plugin-gate.service`, runs `tehasbot plugin-gate` with the
settings loaded. `install.sh` builds the program and installs the unit only
while `TEHAS_PLUGIN` is on, and a first install enables it. It listens on
`TEHAS_PLUGIN_GATE_ADDR`. It reads the GitHub App's client from
`~/.config/tehas/github-app.client-id` and `github-app.client-secret`, which
must be mode 600. Off, it says so and ends 0. A setting or a client file
missing or malformed ends it with 78, and systemd does not start it again;
any other end is restarted after 5 seconds. A restart signs everyone out.
The gate reads its settings once, when it starts, so `tehas update` restarts
it when it is running (`systemctl --user try-restart`): a changed
`TEHAS_PLUGIN_ACCESS`, `TEHAS_REPO`, pin or grant applies, and everyone
signed in signs in again. A restart that fails is said, and the update goes
on.
The edge router sends the two names to it: see
[Plugins' views](/edge#plugins-views) for the address the router reaches.

The gate serves 64 connections at once and answers one more with 503. It
reads a request's body only on a press and a sign-out, the routes that take
one: at most 16 KiB, with the rest of the request, within 10 seconds of the
connection, or it answers 408. At most 16 connections read a body at once; a
press or a sign-out past that is 503, so slow bodies cannot take the
connections the views need. The edge router passes a body on as it comes, so
these limits are the gate's own. After an answer the gate waits up to a
second for the rest of a request it did not read, so closing does not reset
the connection and lose the answer.

The gate serves a view only when its `_tehas/commit` is the pin, so a view
made at another commit, under that commit's grants, is 404, and so is one
from before the record. When `tehas update` finds the plugin's state at
another commit than the pin, or a view not made at the pin, it removes
`view/` and the head the last refresh began at, so the next tick refreshes
the plugin at the pin.

The client comes from `tehas setup --new-app`, which keeps it beside the
app's key, or, for an app made before, from `tehas setup --app-client-id <id>
--app-secret-file <file>` ([A GitHub App](/github-app#the-client-for-the-plugins-sign-in)).

`tehas update` lists each view in the plugins menu: for each plugin that is
ready at its pin, has `view` granted and a `view` in its manifest, it lists
the view `view` in `live/plugins.json` with the manifest's `view.label` and
the URL `https://plugin-<name>.<domain>/` (`plugin-<name>-<sub>.<domain>`
with `TEHAS_EDGE_ONE_LEVEL=on`), opening in the dock
([The plugins menu](/plugins#the-plugins-menu)). A plugin that goes or is
refused leaves the menu, and so does every plugin while the feature is off.
