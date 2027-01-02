---
title: The commands that hold work back
description: "An outside cap, a drain, the records of what ended, and stopping a cycle by hand."
---

# The commands that hold work back

## tehas limit

```
tehas limit [--json]
tehas limit set --cycles N [--plan on|off] [--for SECONDS | --until TIME] [--reason TEXT] [--if-set TIME|none] [--json]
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
answered retries included, while the poll goes on cleaning up. A `set` that
lets more cycles run while the last poll's demand has an issue waiting asks
for a poll, as `tehas wake` does, and so does every `clear` that took a limit
off, so `tehas status` shows the factory without it at once. See
[Limit and drain](/operating#limit-and-drain) and
[the factory API](/api#tehas-limit) for the JSON. The reading, the checks of an
argument that reaches it, the write and the words of the answer are the
console's (`~/tehas/libexec/console flags limit`); the command checks the shape
of its arguments, loads the settings, and stops with 78 without an instance or
1 when the file could not be written. From v2.5.0, `--if-set TIME` writes only
when the limit there has that `set`; `--if-set none` writes only when there is
no limit. A mismatch prints the limit as it is and exits 3 without writing,
raising an event or asking for a poll. The read, comparison and write share a
lock with `set`, `clear` and `drain`; a lock held for more than 10 seconds ends
with 1 and changes nothing. Exit 0; 1 when the file could not be written or its
lock was held for more than 10 seconds; 3 when an `--if-set` condition did not
match; 64 on a bad argument, which writes nothing; 78 without an instance.

`tehas status` prints the limit that was in force when the health file was last
written. Each poll writes that file after it has decided, and so does the end of
a cycle. When another limit was set after that, or the limit was cleared, the
line says so before the old words, also where there was no limit then:

```
limit     read before the last change of the limit, made at 2026-10-17T14:00:10Z: 2 cycles at once, planning on, until cleared
```

`tehas limit` prints the limit in force now, and the next poll acts on it. The
mark goes when the health file is written again, by that poll at the latest. If
it stays, no poll runs: see that the timer does, as
[Nothing happens after I label an issue](/troubleshooting#nothing-happens-after-i-label-an-issue)
says.

A line with no mark does not say that a poll has acted on the limit. One set
while a poll runs, or just before a cycle ends, can be on the line at once, though
the last poll decided on the one before it. The next poll acts on it.

The time is when the limit in force was set, the `set` of `tehas limit --json`.
There is none for a limit that was cleared, for a file that cannot be read, and
for one written by hand or by a tehas that kept no `set`.

An ordinary `tehas limit set` of the same limit is no change, also with another
end: a program that renews its limit every minute marks nothing. A drain takes
a new `set` even when its values are unchanged, so an older conditional `set`
cannot replace it. One case is marked, with no time:
the health file has the limit as expired, and it is in force again. A limit that
ran out after the file was written is not marked. Its line names the end, and
the next poll says that it expired.

`tehas status --json` has `outdated` and `changedAt` in `limit` for all this
([the factory API](/api#tehas-status---json)).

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
end. Exit 0 when none is running, 3 when some still are, when a poll held its
lock for the whole wait, when the state store has a cycle without an end whose
lock nobody holds, or when which cycles run could not be read
(`not drained:`, `drained: false` with `--json`; `running` is empty then and
does not mean that none runs). Each exit 0 or 3 prints the answer. A drain that wrote its limit, not one over a
drain, then asks for a poll as `tehas wake` does, so `tehas status` says the
drain at once. `tehas limit clear` ends it.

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
the adapter anything, so a host can be paused when the adapter cannot be reached. Pausing a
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
Removing it is the console's (`console flags pause clear`). It asks the adapter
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
workspace `~/tehas/work/<name>-12` with its `.state` and
`.images` beside it, its scratch, and what a killed finish of it left. The trees that
retries set aside stay and go by their age; the command names those of the project's
name of today, and `tehas status` those of a former name too. The
workspace itself goes only where it is on record as the one of the last start. A retry
that ended or is stopped before its container ran has not touched it, so it is the work
of the cycle before: it is set aside as well, however often you run the command, and the
command says where it is and the first day on which it can go. `--keep-workspace` keeps the workspace for you to read.

A [finish](/tools-tehasbot#tehasbot-cycle) of the issue that is at work holds the
same lock and has no unit. Then the command stops and removes nothing, names the
finish's process and exits 1: wait until it has ended, or end it with `kill` and
that number, and run the command again.

A cycle that a person began with `tehas work 12` has no unit. Where the lock is
held and systemd says that the unit is inactive or failed, the command finds the
process that holds the lock, sends it the TERM that a stop of the unit sends,
waits up to 40 seconds for it, and says `stopped the cycle of #12, process
<pid>`. One that has not ended by then is named and left whole, exit 1: the end
of its container can take some minutes, so wait until it has ended and run the
command again. Any other process that holds the lock gets no signal: it is
named, nothing is removed, and the command exits 1. Where a cycle was killed, its
container `tehas-work-12` works on and holds the lock. The command names it: end
that container with `docker rm -f tehas-work-12` and run the command again. That
run removes the workspace too, unless you give it `--keep-workspace`.

Before it asks the unit or the process to stop, it writes `state/cycles/12.stopped`: the time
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

First it asks systemd and docker what is at work. When one of them does not
answer, it says which, stops and removes nothing, and exits 1. When docker hangs
and the cycle has to end now, stop its unit yourself with `systemctl --user stop
tehas-cycle@12`, or send a TERM to a `tehas work 12` that you began. That ends
the cycle, which stops its container as far as docker lets it, and removes
nothing here. Run `tehas stop 12` when docker answers again.

Just before the removals, under the issue's lock, it asks docker again. Until
docker says that the containers of issue 12 are gone, `tehas-work-12`, that of
a killed finish and those of a start's checks, one may still be at work in the workspace. Then nothing of the
issue is removed, and the command leaves `tehas:running` on, says what is still
there or that docker did not answer, and exits 1. End that container with `docker rm -f <name>`, or see that
docker answers, and run the command again. A container that docker does not show to be
this factory's is not ended, and the command names its folder instead: run it again when
that container is gone. With a broken docker the leftovers stay.

It prints one line for each thing it stopped or removed, and
`nothing to stop for #12` when there is nothing to do, so running it twice is
safe. It names only paths for the number it was given: stopping 12 touches
nothing of 120. Nothing is removed while a cycle holds that issue's lock, and a
cycle that still holds it after the stop is left whole and said.

Its last step is the issue's own. When it stopped or removed something on this
host, and nothing of that failed, it reads issue 12 through the tickets port
(`several`, see [the forge](forge.md)) and takes `tehas:running` off when it is
there and no cycle of issue 12 holds its lock again (`unmark`), said as
`removed tehas:running from #12`. When issue 12 is open, its park is on record
and it lacks `needs-human-attention`, because the cycle's own label change was
lost, that label goes on first (`mark`), said as `added needs-human-attention
to #12`. All of it goes through the tickets port. It adds no other label and
writes no comment.
A run that found nothing to do here makes no adapter call, and a stop whose host
part failed leaves the label where it is: while a container still works on with
the bot's token, `tehas:running` is what the poll needs to park the issue. Each
call gets 10 seconds, and one that has not ended 5 seconds after it is asked
to stop is killed. A label it cannot read is said as `WARN: the labels of #12
could not be read, so tehas:running stays on the issue`, one it cannot take off
as `WARN: tehas:running could not be taken off #12`, a `needs-human-attention`
it cannot put on as `WARN: needs-human-attention could not be put on #12, so
tehas:running stays on the issue`, and a cycle that took this
issue's lock again while the host was cleared as `WARN: a cycle for #12 holds
its lock again, so tehas:running stays on the issue`. For the first three the
host is already cleared, and a second run finds nothing to clear here and asks
the adapter for nothing: the label then goes by hand, or the poll parks the issue.
For the last there is a cycle of issue 12 on this host, and that cycle owns
`tehas:running`: it takes the label off when it ends, and taking it off by hand
while it runs takes the label out from under it. Running this again ends that
cycle too, as stopping any other cycle does. A number that is not an issue
of this project, a pull request's number or no item at all, is said on stderr
as `#12 is not an issue; tehas stops only issues`, exit 1, and nothing is
taken off: no read failed, so no warning about the labels is said.

Exit 0 when the leftovers are gone or there was nothing to do, 1 when the cycle
still holds its lock after the stop, a process that is no cycle of the issue holds it, a finish of the issue is at work, systemd or docker did not answer, docker did not say that the issue's containers are gone, something could not be removed,
`tehas:running` could not be read or taken off the issue,
`needs-human-attention` could not be put on it, or a cycle of that
issue took its lock again before the label was read, the number is not an
issue, or the cycle's record could not be read or ended, 64 with no issue number, an issue that is not a
positive number, or an argument it does not know, 78 when the instance
settings are missing or malformed or the state store is not installed or
cannot be used, which changes nothing.

## tehas plugin

```
tehas plugin [--json]
tehas plugin review <name> [<commit>|<version>] [--json]
tehas plugin skills [--chat <chat>] [--json]
tehas plugin views [--json]
tehas plugin check <dir> [--json]
tehas plugin enable <address>[@<version>|@<commit>] [--tokens <number>] [--yes <commit>]
tehas plugin disable <name> [--yes <commit>]
tehas plugin remove <name> [--yes <commit>]
tehas plugin update <name> [<version>|<commit>] [--tokens <number>] [--yes <commit>]
tehas plugin take <name> <commit> < <pack>
tehas plugin test <dir> [--filter <text>] [--json]
```

The plugins of this factory, as its settings set them: each one's pin, with
the commit beside [a version](/plugins#pin-a-version), what
is granted at the pin, its state: `unbuilt`, `ready` (with the parts that do not work yet, or `on, but not working` where nothing does) or `refused` with why, as the last `tehas update` left it, or `off` with the reason its enablement record keeps for a plugin named on `TEHAS_PLUGINS_OFF`, and its last run and the
model tokens its runs used today, from the state store.
Where a plugin that is off was also refused, the line says both:
`off: <reason> (refused: <why>)`; `--json` gives the off reason alone.
With the feature on,
`tehas update` fetches each pin into `~/tehas/plugins/<name>/repo.git`,
checks its manifest, skills and `dist/`, then prunes the repository to the
pin's commit. A copy there that git cannot open is fetched anew; where that
fails, the plugin stays as it was and the next update tries again. It builds
no image and runs no container. A plugin that
breaks a rule is refused and left off, and the update exits 1 at the end. A
plugin taken out of `TEHAS_PLUGINS` loses its directory.

`enable` writes `instance.env` after one yes and turns a plugin on from the
address of its repository ([Turn one on](/plugins#turn-one-on)). `disable` and
`remove` write it after one yes and turn the plugin
off at once ([Turn one off](/plugins#turn-one-off)). `remove` also deletes the
data the plugin keeps for itself on this host, and says so before it asks.
`update` writes it after
one yes and moves a plugin to another version ([Move one to another
version](/plugins#move-one-to-another-version)). [Their
statuses](/contract#tehas-plugin).

`take` reads the code of a plugin from standard input in place of the
network: a git pack of the one commit the settings run it at, whole, with
no history. It is for a factory that cannot fetch the plugin itself. Write
the settings first, then run `take`, then `tehas update`. It approves
nothing, and a pack it refuses leaves nothing behind. Its limits, and what
a program that writes the pack has to know, are in [the
contract](/contract#amended-for-23), its statuses
[there too](/contract#tehas-plugin).

After the plugins comes the adapter this release pins, in a row of its own
of the kind `adapter`: the tag and commit of the adapter plugin's release,
and the sha256 of its release asset and of the component inside it, as
`api/adapter/component.pin` of the release names them. `adapter` at the top
level of `--json` names it. It is `ready` when `~/tehas/libexec` holds the
adapter host and a component of the pinned sha256, and `refused` with the
reason otherwise: an install from a checkout carries no adapter, so it is
refused, not installed. Each is read as `install.sh` copies it, a file of
its own and never a link: the host a program that runs, the component at
most 64 MiB. A link, a pipe, a folder or a device in either place, or a
larger component, is refused unread.

`review` fetches a commit, the pin by default or the one [a version's
tag](/plugins#pin-a-version) is at now, and prints what it asks, what
each ask lets it do and whether it is granted, where the model runs (the provider of
`PI_ENSEMBLE_SUBAGENT_PROVIDER`, on this host or another), the hash of
`dist/` (below), what changed since the pin and the lines to write. It
writes nothing but the fetched objects and, of a version, what its tag
answered, in `~/tehas/plugins/<name>/versions.json`.
It shows a character that is not seen by its code, and has [a limit on what it
reads](/plugins#the-fetch).
Exit 0; 1 the fetch or the read failed; 3 refused, with why; 64; 78.

`views` lists the views of each ready plugin that are granted at its pin, as
its manifest declares them: `--json` prints one object,
`api/plugin-views.schema.json`, with what a page needs to list them. It runs
nothing and writes nothing, and a view in the list is not one that has
something to show: no run makes a view in this release. A view of a manifest
of number 2 has no label, so its id stands for it, and it does not say what it
reads: `reads` is null, which is not an empty list. Each has every granted
action of its plugin. Without the grant `menu` a view is listed with `menu`
false. A character of a plugin's text that is not seen is shown by its code.
A plugin that is not ready is left out with why, in `left_out` and on a line of
its own, and the others are listed. A plugin named on `TEHAS_PLUGINS_OFF`, one
an annex delivered and the adapter are not in the list. Exit 0, also when a
plugin is left out; 64; 78 the feature is off or the settings do not load.

`check` reads a plugin's folder on this machine as `review` reads a commit:
the manifest and its skills' text, each ask known and not reserved. It needs
no instance settings, runs no git or docker and reaches no network, so a
plugin's author runs it anywhere tehas unpacks, with the feature off too. It
reads only the folder's regular files, through no link. Exit 0 the folder
keeps the rules; 3 refused, with why, a folder with no manifest among them; 64.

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
  `api/adapter-routes.schema.json` describes it, and its persisted GraphQL
  operations at `dist/operations.json`, read as
  `api/adapter-operations.schema.json` describes them, every object
  closed. The plugin renders both; tehas reads them only from the released
  package, by its vetted hash. Each route of kind `graphql` names an
  operation of `dist/operations.json`, of the route's type, a query when
  the route leaves it out. No operation is named twice, no port method or
  intent field is given twice, and no route declares a variable twice.
  The files the manifest names (`driver`, each view's and hook's entry,
  each module) must be there. Nothing may sit in `dist/view/_kit/`, where
  the gate serves the kit. A file's name holds only ASCII letters, digits
  and `.`, `_`, `-` and `/`, with no empty, `.` or `..` part, so a `%`, a
  backslash or a space cannot make a browser read it as another name.
- The caps: 512 KiB for `dist/view/` without its `wasm/`, 16 MiB for
  `dist/view/wasm/`, 8 MiB for `dist/vendor/`, 32 MiB for `dist/wasm/` and
  8 MiB for each module. The one module the gate runs as a component, the
  listed module whose path is the entry of the hook at the gate's point,
  is held instead to 32 MiB, the door's default component cap: a hook
  built by componentize-js stands at that size. A file of any other part
  is read up to 8 MiB.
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
  as npm publishes them, generated output that names `Function` but
  builds no code from a string with it; in a view the policy blocks such
  code, and in a driver the engine refuses it at run time. Each is held to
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

With the feature off the eight verbs that need it exit 78, and `enable`
turns it on. The
list, `tehas plugin [--json]`, still answers with 0: it shows each plugin
`off`, with the reason that the feature needs `TEHAS_PLUGIN=on`, and the
adapter's row. It reads no state, no enablement record and no runs for
the plugins, and runs no plugin. `check` works too. [Plugins](/plugins) says how to set one up. See the
`TEHAS_PLUGIN` rows of
[the settings table](/tools#instance-settings) and [what the feature leaves
visible](/contract#plugins).

### The gate of the views

A plugin's view is served at `plugin-<name>.<domain>`, and the sign-in at
`plugins.<domain>`, only by `tehas-plugin-gate`, behind a GitHub sign-in. Its
unit, `tehas-plugin-gate.service`, runs `tehasbot plugin-gate` with the
settings loaded. `install.sh` builds the program and installs the unit only
while `TEHAS_PLUGIN` is on, and a first install enables it. It listens on
`TEHAS_PLUGIN_GATE_ADDR`. It reads the client of the adapter's app from
`~/.config/tehas/adapter-app.client-id` and `adapter-app.client-secret`, which
must be mode 600; with an upstream named it reads the client id alone, and the
industry's gateway holds the secret. Off, it says so and ends 0. A setting or a client file
missing or malformed ends it with 78, and systemd does not start it again;
any other end is restarted after 5 seconds. A restart signs everyone out.
The gate reads its settings once, when it starts, so `tehas update`, `tehas
plugin disable` and `tehas plugin remove` restart it when it is running (`systemctl --user try-restart`): a changed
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
--app-secret-file <file>` ([A GitHub App](/adapter-app#the-client-for-the-plugins-sign-in)).

The gate needs `TEHAS_DOMAIN`, `TEHAS_REPO` and `TEHAS_PLUGIN_ACCESS` to
start at all, whether or not a plugin is granted `view`: with the feature on
and one of them missing, its unit ends with 78. A sign-in starts at
`https://plugins.<domain>/_auth/start?for=<name>`, the link of a plugin's
view, and only for a plugin that is pinned, not turned off, ready and
granted a view. For any other name it answers 404 with a page that says no
plugin of that name is served here; a pinned plugin that is not ready still
shows the sign-in page at `plugin-<name>.<domain>`, and its link answers that
page. Only an account that can see the adapter's app can sign in: the app
`tehas setup --new-app` makes is private, so a person outside the account
that owns it, an outside collaborator among them, gets GitHub's 404 page.
See [the view and the sign-in](/plugins#the-view-and-the-sign-in).

`tehas update` lists a ready plugin granted `menu` or the bare v1 word
`view` in the plugins menu when it has a view the menu may list. A
`view:<id>` enters the menu only when `menu` is granted; granted without
`menu` it is still served behind the sign-in but is not listed. For v1,
a plugin that is ready at its pin, has `view` granted and a `view` in
its manifest gets the view `view` listed in `live/plugins.json`, with
the manifest's `view.label` as its label and the URL
`https://plugin-<name>.<domain>/` (`plugin-<name>-<sub>.<domain>` with
`TEHAS_EDGE_ONE_LEVEL=on`), opening in the dock
([The plugins menu](/plugins#the-plugins-menu)). A plugin with no view
the menu may list has no entry: `menu` with no granted view, or bare
`view` with no v1 panel and no other listed view. A plugin that goes or
is refused leaves the menu, and so does every plugin while the feature
is off.

## tehas read-key

```
tehas read-key make --name <name> --rights <right,...> [--days N] [--json]
tehas read-key list [--json]
tehas read-key remove <id> [--json]
tehas read-key remove --all [--json]
```

The keys of [the read interface](/read-interface), which answers programs that read this
factory with plain JSON. The two lists of keys of
[the MCP server](/mcp-server) are other keys and are not touched.

A key names what its reader may read and stops working on its end date, so a
lost key is worth little and not for long. The command needs no settings, and
it does not ask whether the interface is on.

- **`make`** prints the key once. Only the SHA-256 of its secret is kept.
  `--rights` is one or more of `status`, `events`, `runs` and `logs`, with
  commas between. None includes another. [What each right
  shows](#what-each-right-shows) stands below, and `make` says it on standard error when it
  gives `events`, `runs` or `logs`. `--days` is 1 to 365, 90 when left out. When the answer
  cannot be written, the new key is taken out again and the command does not end 0.
- **A name belongs to one reader.** It is 1 to 64 lower-case letters, digits,
  dots, dashes and underscores. The reader may have two keys of its name while
  it changes over, and `make` says how many the name had already.
- **`list`** never shows a key or its hash. A key is `good`, `ended`,
  `unknown`: one with a field or a right that this release does not know, which
  is refused and never read as if the field were not there, `removed`: one that
  was taken out before and stood in the list again, or `closed`, see below.
- **`remove <id>`** takes a key out. It is refused at the next request. An id
  that is not there is no error: the answer names the home that was looked in,
  and says whether the key was taken out before or `keys.log` has none of that id.
  Without `TEHAS_HOME` that is the home of this account.
- **`remove --all`** takes out every key, also an unknown one, and works on a
  list that cannot be read. Use it after a restore of the home or the machine,
  on a copy of a machine, and when a list cannot be trusted. It ends the keys of
  all readers, so each needs a new one. Where an industry runs the factory, a
  person has it renew its keys on the industry's host.

Never give a key as an argument: others on the host can see the arguments of a
program. The commands take an id, which is no secret.

**A key that was taken out never works again.** `keys.log` decides that. Each
command and the health run hold the list against it, so an old `keys.json` that is
put back alone brings no key back whose removal ended with 0. If `keys.log` is missing, damaged, cut or cannot be
read, **no key is good**: `list` shows the keys as `closed`, and `list` and the
health run say why. Then run `tehas read-key remove --all` and make new keys. A file that
cannot be read, or what else stands in its place, is kept beside it as
`keys.log.aside-<time>-<number>`. Put neither that file nor another copy of `keys.log`
back: a key that was taken out since could open again. Only where the file itself is whole
and has a wrong mode, `chmod 600` is enough.

**A key that `keys.log` alone has** was made and never taken out, and `keys.json` does
not hold it. It opens nothing, but an older `keys.json` that is put back would open it.
It is left when `remove --all` or `make` was cut off, or when `keys.json` was lost or came
back from an older day. `list` and the health run say it until the key is out:

- When there is no `keys.json`, run `tehas read-key remove --all` and make new keys. Do not
  put a copy of `keys.json` back: where a removal ended with 1, `keys.log` may not have its
  line, and the copy would open that key again.
- When there is one, run `tehas read-key remove <id>` for each id that they name. The keys
  that `list` shows go on working. If it came back from an older day and a removal had ended
  with 1, run `remove --all` instead.

They look again when no other command is at work, so a key that is just being made is not
named.

No id that `keys.log` or `keys.json` knows is used again. A name is free again at once.

**On a full disk** a removal may fail. The command then ends with 1 and says that
the key still opens: make room and run it again. For a stolen key run
`tehas read-key remove --all`: it shuts every key even then, by taking the list
away, whatever became of `keys.log` and its folder. It does so too when another command
holds the lock and does not end: it waits ten seconds, ends with 75 and says that
every key is shut. End that command then, and run it again. Only where nothing can be
changed in `~/tehas/read` itself does a key go on opening, and the command says
so. While there is no room and `keys.log` cannot be written or still has a key
that was not taken out, it ends with 1 each time and says that every key is
shut. Run it once more when there is room, or an old list that is put back could open its keys. With
`keys.json` gone and no room for a new one, `remove <id>` says the same, and how many
other keys an old list could still open: it takes out its own key alone.

There can be 64 keys. `make` takes out those that ended more than 30 days ago.
A key that a command or the health run finds ended is written down as ended and
stays so when the clock is set back, but only while the system says that its
clock is synchronised and the time in `~/tehas/read/alive` fits it, so a clock
that is far ahead ends no key for good.

What tells of a key is kept while the key is in the list and 90 days after it was taken
out, and the counts of strangers for 90 days. The journal of `tehas-read.service` has
lines of the same each minute, at most 60 and one for the rest of each key.

| File | What it holds |
| --- | --- |
| `~/tehas/read/keys.json` | The id, the name, the rights, the dates and the hash of each key. A folder of mode 0700 and a file of 0600; the command refuses the folder when others can open it |
| `~/tehas/read/alive` | The time: written with the first key or certificate, then once a minute by the server while it runs, and by `tehas read confirm` |
| `~/tehas/read-log/keys.log` | A line of JSON for each key made, and one more when it was taken out: id, name, rights, `made`, `ends`, `removed`. So a loss that is noticed late can still be traced. Each line is written before the list changes. Do not shorten the file: without the line of a removal the keys are closed |
| `~/tehas/read-log/access-<day>.log` | Who read what on that day, written by `tehasbot read serve`: a line of JSON for each key, run and file of a log, with the first and last time and the count, and counts of the other routes, of the refusals and of requests without a good key. The first read of a log is in it before the log is sent. When it cannot be written, no log is given. One with lines that do not read is kept as `access-<day>.log.aside-<time>-<number>` and the rest goes on: it counts in the 512 MiB and is never shortened, so take it away once you have looked at it. Docker keeps the same words of the server, ids of keys and runs among them, in the log of the container `tehas-read`, 20 MB at most, until that container ends |
| `~/tehas/read-log/access-key-<id>.log` | The reads of older days of that key, one line for each run. The files are shortened to it when all of the folder nears 512 MiB |

With `--json` each prints one object: `api/read-key-make.schema.json` has
`id`, `name`, `rights`, `made`, `ends`, `key` and `sameName`, the number of keys
the name had already; `api/read-key-list.schema.json` has `keys`, each with its
`state`, `closed` while no key is good, and `unlisted` while `keys.log` alone has a key:
its `word` is `list-lost`, there is no `keys.json`, or `list-short`, it lacks the key,
and with that word `ids` has up to 8 of them for `remove <id>`;
and `api/read-key-remove.schema.json` has `removed`, and `unreadable`
when `--all` met a list that it could not read. A person's words go to standard
error. `list` ends 0 with either of the two, and 1 when a key still opens that should
not. The exit statuses are in
[the contract](/contract#tehas-read-and-tehas-read-cert-and-tehas-read-key).

### What each right shows

What `events` and `logs` give goes through the mask, and so do the lines from a log that `runs` gives.

| Right | What its reader sees |
| --- | --- |
| `status` | The state of the factory and its queue: titles of issues, why the factory holds, in the dispatcher's words, and how the last cycles ended and what failed |
| `events` | Lines of the dispatcher's log, as it wrote them |
| `runs` | The runs of the last 30 days: how each ended, the provider and the model of each role **as they were set**, also a wrong word, and for a run that stopped the reason, with lines from its result log |
| `logs` | Whole logs of a run: what the models, their tools, git, docker and Pi wrote |

**The mask does not know every password.** It knows the values of settings that are made for a
secret, and known forms of tokens. A password that stands in another setting, such as one pasted
into the wrong line, is not known to it and can stand in what `events`, `runs` and `logs` show. So
look over `instance.env` and `~/.config/tehas/env` before you make a key with one of these, and
give it only to people who may read the repository, and who may know how the factory is set.

## tehas read-cert

```
tehas read-cert show [--json]
tehas read-cert make [--days N] [--replace] [--json]
tehas read-cert switch --to <pin> [--json]
tehas read confirm
```

The certificate of [the read interface](/read-interface). The commands work also
while the interface is off.

- **`show`** gives the pin and the dates of the certificate that is served and of
  the one that waits, and never a private key.
- **`make`** makes the first certificate, or one that waits beside it. The server
  makes the first one itself when it starts and there is none. A waiting
  one is given again. `--replace` makes a new one in its place; if none is served,
  the new one is served and none is left waiting.
- **`switch --to <pin>`** puts the waiting one in the place of the served one.
- **`tehas read confirm`** says that this machine was only switched off. The server
  writes the time to `~/tehas/read/alive` once a minute, and keeps its port shut when
  that is more than an hour old, more than five minutes ahead or gone while there are
  keys or a certificate. `confirm` prints what it confirms, with the last time, the
  number of keys and the certificate, also that this one has ended and one that waits
  for its switch. Then it writes the time anew and nothing else.
  It writes only into the folder that it looked at: when another one stands at
  `~/tehas/read` by then, or a file in it has changed, it writes nothing and ends with 1.
  From then on the port can open, so start the server only when it was so. It cannot
  see that a home was restored. It refuses, with 1, where the files show that a step
  below is not done, and while the system does not call its clock synchronised
  (`timedatectl`).

A renewal: `make`, let each reader learn the new pin, then `switch`.

After a restore of the home or the machine, on a copy, and on a return from 2.3,
keys that were taken out since would work again. Run these, and then give each
reader the new pin and a new key:

```
systemctl --user disable --now tehas-read.service
tehas read-key remove --all
tehas read-cert make --replace
tehas read-cert switch --to <the pin that make gave>
tehas read confirm
systemctl --user enable --now tehas-read.service
```

**When somebody may have got into the server's container**, or may know a private key,
take the same steps but `confirm`, in this order:

```
systemctl --user disable --now tehas-read.service
tehas read-key remove --all
tehas read-cert make --replace
tehas read-cert switch --to <the pin that make gave>
systemctl --user enable --now tehas-read.service
```

The stop ends the container, and the start makes a new one. The keys go first: a
reader that still trusts the old pin would hand its key to whoever has the old
private key, and that key is then worth nothing. `make --replace` also throws away a
certificate that waited, whose private key the container could read. If the server
was off for more than an hour, its port stays shut until `tehas read confirm`.

It worked when `tehas read-key list` says `no keys`, and `tehas read-cert show` gives the
new pin as the one that is served and none that waits. Then a person has each reader drop
every old pin and learn the new one, and only after that make it a new key.

The container could also read `~/tehas/logs` as they lie on the disk, without the mask.
Change each secret that may stand in them.

## tehas remote

```
tehas remote offers [--json]
tehas remote take --blueprint <n> [--json]
tehas remote download --cycle <id>
tehas remote token --cycle <id> [--json]
tehas remote check-in --cycle <id> [--json]
tehas remote result --cycle <id> [--json]
tehas remote stopped --cycle <id> --outcome <word> [--reason <text>] [--json]
```

The runner commands, which hand a prepared attempt to a runner outside the
factory, of the feature `remote-runner`, still being built
([what it leaves visible](/contract#remote-runner)). Only their shapes are in
this release: each subcommand reads its arguments, 64 for a bad one, and
exits 78, and nothing offers, takes or runs an attempt. The objects they will
print and read are `api/remote-*.schema.json`, and their exit statuses are in
[the contract](/contract#tehas-remote). A `--reason` that starts with `--` is
refused with 64, so a flag is never taken for the reason.
