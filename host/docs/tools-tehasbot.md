---
title: tehasbot and tehasbot cycle
description: "The command the units run, and one cycle for one issue with its report."
---

# tehasbot and tehasbot cycle

## tehasbot

What the units run. Nothing here is needed in daily use; it is the place to
look when a timer or service has to be run once by hand.

Two of its old commands have public names on `tehas`, and stay here as
aliases through 1.x: `tehasbot refresh` is
[tehas refresh](/tools-adapter#tehas-refresh), and `tehasbot github-token --check`
is [tehas adapter check](/tools-adapter#tehas-adapter-check). `tehasbot
github-writes` is refused with exit 1: its command left with the built in
code that called the code host itself ([the commands page](/tools-adapter#tehas-github-writes)).

```
tehasbot dispatch             # one poll; what tehas-dispatch.timer runs
tehasbot cycle <issue>        # one cycle and its report; what tehas-cycle@<issue>.service runs
tehasbot push-probe           # ask the sandbox whether it can push, for no issue; what tehas-push-probe.service runs
tehasbot push-probe --clean   # remove what a killed one left
tehasbot status               # write the queue snapshot
tehasbot health               # write the health file
tehasbot preview              # keep the previews; what tehas-preview.timer runs
tehasbot preview --sweep      # the second check; what tehas-preview-sweep.timer runs
tehasbot refresh --pr N       # tehas refresh --pr N, by its old name
tehasbot clean                # remove what the host can make again; what tehas-clean.timer runs
tehasbot adapter-token         # the adapter's app's token for the product repository only; what the host's git asks through its helper
tehasbot adapter-token --cycle [--check]  # the cycle's token: the product repository only
tehasbot adapter-token --session [--check]  # the same body, for a planning turn or a manual session
tehasbot adapter-token --lend [--check]  # what the host's supervisor lends its own calls for a container; no container holds it
tehasbot adapter-token --read [--check]  # the plugin gate's reads: the product repository, read only
tehasbot git-credential get|store|erase  # git's credential helper on the host; what git itself runs
tehasbot github-token --check  # tehas adapter check, under the name 1.0 had, read with a notice
tehasbot github-writes         # refused with exit 1: the operator adapter makes the writes
tehasbot adapter-writes        # refused with exit 1: no command keeps a list of the writes of the day
tehasbot mcp serve            # the read-only MCP server; what tehas-mcp.service runs
tehasbot mcp fetch            # fetch its shared checkout; what tehas-mcp-fetch@.service runs
tehasbot read serve           # the read interface's server; what tehas-read.service runs
tehasbot plugin-gate          # the gate of the plugins' views; what tehas-plugin-gate.service runs
```

The units are `tehas-dispatch.timer`, `tehas-dispatch.path` (a poll as soon
as a cycle ends), the previews' `tehas-preview.timer` and
`tehas-preview-sweep.timer`, the cleaner's `tehas-clean.timer` (installed, and enabled
by a person), `tehas-mcp.service` (installed, and enabled by a person; it runs
`tehasbot mcp serve` only while `TEHAS_MCP=1`, and
[The MCP server](/mcp-server) is how it is switched on),
`tehas-read.service` (installed, and enabled by a person; it runs
[`tehasbot read serve`](#tehasbot-read-serve) only while `TEHAS_READ_SERVER` is on),
the gate of the plugins' views, `tehas-plugin-gate.service`, which runs
`tehasbot plugin-gate`
([the plugins' gate](/tools-control#the-gate-of-the-views)), installed only while
`TEHAS_PLUGIN` is on: [tehas plugin](/tools-control#tehas-plugin)), and one
`tehas-cycle@<issue>.service` per running
cycle. A cycle's container is `tehas-work-<issue>`.

## tehasbot cycle

One cycle for one issue, and its report. The dispatcher starts it as a unit;
it is not typed in daily use.

```
systemctl --user status 'tehas-cycle@*'    # the cycles that are running
systemctl --user stop tehas-cycle@12       # end the cycle for issue 12
```

The unit runs `tehas-cycle run <issue>`, which gives the cycle its own copy of
the code: it hardlinks `~/tehas/bin`, `~/tehas/libexec` and `~/tehas/lib` into
`~/tehas/run/cycle-<issue>-<pid>/` and runs `tehasbot cycle` from there. An
update replaces each file by renaming a new one over it, so the copy keeps the
files the cycle started with, and the cycle ends on the version it began on.
The state store and the analytics program are the exception: the cycle calls
the installed ones, because they own the databases. `dispatch.log` says
`tehas-cycle: #N runs from <copy>` when the cycle starts. A copy that cannot be
made is said there as `#N runs from the install: its own copy could not be made
(<why>)`, and the cycle runs from `~/tehas` as before. Each start removes the
copies whose process has ended.

`tehasbot cycle` is `tehas-cycle cycle`, which the console execs with the
settings loaded. It takes `state/cycles/<issue>.lock`, waiting up to 5 seconds
for it (exit 3 when another cycle of the issue holds it), and hands it down to
`tehas work` and the docker client, so a cycle killed outright keeps its place
until they are gone too. Then it puts the start on record, asks what the number
is, runs `tehas work` and sees to the report. A stop reaches it as the main
process of the unit. With no `libexec/tehas-cycle` nothing starts: exit 78.

**The clock a cycle is measured on.** `tehas-cycle clock` counts a cycle on a
monotonic clock: the seconds since boot, read from the first number of
`/proc/uptime`. The wall clock is not read at all, so the time a VM was saved
counts against nothing. `tehas-cycle clock now` prints those seconds;
`tehas-cycle clock mark <file>` writes them into a file, which is how a cycle
marks its start and the last growth of its logs; `tehas-cycle clock check
<file> --limit <s> --stall <s> --since <s>` reads the mark of the start in
`<file>` and the mark of the last log growth in `--since` (a number `clock now`
printed), prints `ok`, `stalled` or `over` and exits 0, 1 or 2, counting the
limit before the stall. A mark that is missing or is not one number, or a time
that would run backwards (a mark ahead of the clock, as after the boot was
redone), prints `unknown` and exits 3: a caller stops nothing on a guess. The
seconds are whole seconds since boot truncated down, and one mark file holds
one number; a mark file of more than 32 bytes, or one that is not a regular
file, is no mark. The watch of `tehas-cycle work` asks the same clock in its own process.

**The pull request of a stopped cycle.** `tehas-cycle finish <issue> --home
<dir> --repo <owner/name> --default <branch> --reason <text>` takes what a
stopped cycle left and opens it as a draft pull request, so the factory does
the push and nobody outside the host needs write access to the code. It finds
the kept workspace `$TEHAS_WORK_DIR-<issue>`, which is
`~/tehas/work/<name>-<issue>` for a host that keeps its settings in `~/tehas`,
and the branch `lean/issue-<issue>` in it, or `feature/issue-<issue>-*` of an
older cycle.
It makes a repository of its own beside the workspace, fetches the
workspace's branches into it with `git fetch <workspace>/.git`, rebases the
branch's commits onto the remote's `<branch>` there, pushes them to a new
branch `finish/issue-<issue>` of the remote the code host names for a push, with no
force, and opens the draft through the code host port. It prints the URL. No
git command of the host runs in the workspace: the cycle's container wrote it,
git configuration included, so nothing that configuration names (a hook, a
filter, a signing program, a credential helper, a remote) is used.

The sending side of that one fetch, `git upload-pack`, runs in a container of the
sandbox image that `PI_ENSEMBLE_IMAGE` names, `tehas-finish-<issue>-<pid>`. It has
the workspace, read-only and at the same path, and no other folder of the host, no
network, no capability, a read-only root, 64 processes and 1 GB of memory with no swap. The
host's git takes the pack that comes out of it. So the image has to be on the
host. Without it the finish refuses before it reads the workspace or asks the code
host about the issue, and names the command that builds it,
`~/tehas/sandbox/build.sh`; it is never pulled, and the workspace is not read in
any other way. The container goes with the fetch, one that a stopped or overdue
fetch left is removed by its name, and after 10 minutes it ends by itself. A
workspace whose pack needs more than that memory is refused with words that say so,
and one whose `.git` holds a pipe or a device is refused before the container
starts. So is one whose `.git` holds `commondir`, `objects/info/alternates` or a link,
other than `hooks`, a link in it, or `info/exclude`: the refusal names what it found,
and a person takes the branch out by hand, as
[Taking work out of a kept workspace](/troubleshooting#taking-work-out-of-a-kept-workspace)
says.

Whether
work was left uncommitted is read with the workspace as the work tree of the
run's own repository; its `.git/info/exclude` is copied as text and not read
through a link. A workspace that a running container still has is refused, and
so is one of an issue whose cycle, or another finish, is running. A workspace
whose `.git` is no folder, or needs something outside the workspace in any other way,
is refused: as no git repository, or as one that could not be read to
its end. If that is your own doing, copy what it needs into the workspace and ask
again. A list of packs in the workspace is not used, and no other repository is
asked for an object that is missing there.
The kept workspace is only ever read and the cycle's own branch never moves.
The run's repository, `<name>-<issue>.finish.<pid>` beside the workspace, goes
on every path: the refusals, and a TERM, INT or HUP, which also ends the git
under way. What a KILL leaves, its container too, is removed by the next
[`tehasbot clean`](/tools-clean#tehasbot-clean), once nothing works in it.

The branch's `.gitattributes` counts, so line ends and `merge=union` are as the
project says, but no filter and no merge driver of the host's own git config,
the account's or the system's, is started by it: a filter passes the file on as
it is, and a driver is git's own merge by lines. A project whose merges need a
driver of the host can so conflict here where a merge by hand does not. The check
of a refresh merges the same way, as the container of the refresh does. git-lfs
alone runs, for the read of uncommitted work, where it asks no server.

Before the branch is laid out, its commits are counted: files, links,
submodules, folders, depth and bytes. A branch may hold what the default branch
holds and 50 000 entries and 512 MiB on top, with no path of more than 40
parts. git-lfs may copy as much of the workspace as half of the free disk to
read it. A rebase writes a file anew for each commit, so what git writes is more
than was counted. The run's folder is watched whenever git writes into it, and
has one limit for the whole run: what the workspace's objects take and 512 MiB
for the fetch of them, then half of the free disk for what the project gained,
and from there what the default branch holds, 50 000 entries and 512 MiB for all
the rest. A refusal says the bound, and the number where it was counted before.

The commits that the rebase makes carry the name and address of the account's git
settings, as a cycle's do. Where git holds none, or only one of the two, they are
the factory's bot's: its login and its address at GitHub, which `tehas setup` gives
git too. The author of each commit stays.

Each git of a finish may hold 2048 MiB of data of its own, or a twelfth of the
host's memory where that is less: 1280 MiB on a host of 15 GiB, 938 on one of 11.
It starts no more than four threads for a pack. A merge takes about six times the size of a text file that
both sides changed, and more where its lines are short: with the 682 MiB of a host
of 8 GiB, a file of 95 MB is refused with lines of 40 characters, one of 50 MB with
lines of 10 and one of 20 MB with lines of 4. A branch that needs more is
refused: the line says the bound and, where git gives it, how much more it asked
for. A person then takes the branch out by hand and opens the pull request, as
[Taking work out of a kept workspace](/troubleshooting#taking-work-out-of-a-kept-workspace)
says. The check of a refresh that conflicts has the same bound.

**Merges on the branch.** The rebase of a finish leaves merges out. Each merge that the
branch has over the default branch is made again first, with git's own merge of its
parents. Where that gives the same files, as for a plain merge of the default branch,
the finish goes on, and the draft says that merges were left out. Where the merge holds
more, such as a conflict that was resolved in it or a change made in it, the finish
refuses with the merge's commit. The workspace stays, and a person takes the branch out
by hand and opens the pull request, as
[Taking work out of a kept workspace](/troubleshooting#taking-work-out-of-a-kept-workspace)
says.

**Files kept with git-lfs.** tehas 2.4 does not finish a branch that brings a new
file kept with git-lfs, that is a pointer the default branch does not hold. An
older version of a file may come back when the default branch held it before at the
same path, as far back as the workspace's history goes (`TEHAS_CLONE_DEPTH`
commits); one that is older is refused as a new file is. Files of the branch with the
same content count as one, at the path that git names first: they come back together
or are refused together. A finish
sends no such file and does not ask the server for one. The refusal names up to five of the files, also when the
cycle did send them. A person has to send the files and open the pull request by
hand, before the workspace goes: when the issue closes, or after
`TEHAS_WORKSPACE_KEEP_DAYS` days.

The draft's body says `Fixes #<issue>.`, that the factory opened it from a
stopped cycle, and that nothing in the draft is vouched for by the cycle's
gate: the finish rebased its branch onto the default branch and ran no gate
after that,
with the `--reason` as the asker put it: whether the
failure was outside the change is the asker's judgement, and
the draft never says the gate was green. Of its environment it reads only
`TEHAS_WORK_DIR`, the name the workspace was given by, `PI_ENSEMBLE_IMAGE`, the
image it is read in, and `TEHAS_BOT_LOGIN`
(the App's login, which loading the settings sets) and
`TEHAS_ALLOWED_LABELERS`, whose pull requests count; the rest it is given,
so what it works on is what the caller named. It asks no authorisation: who asked
is what [the poll's finish step](/operating#finishing-a-stopped-cycle) checks
before it calls this.

When `TEHAS_ALLOWED_LABELERS` names no account it exits 78, a missing
setting, with `tehas-cycle: finish: #<issue>: TEHAS_ALLOWED_LABELERS names no
account` on standard error. It says so before it asks the adapter anything, and
`TEHAS_MILLWRIGHT_LOGIN` alone does not count. An empty `PI_ENSEMBLE_IMAGE` ends
it with 78 in the same way. It reads the recorded user ids
from `state/account-ids` under `--home`, never from `TEHAS_HOME`. Its own
check and its list of open pull requests both use these ids. When that file
cannot be read it also exits 78, with the file's line on standard error,
before it asks the adapter anything. A readable file under `TEHAS_HOME` does not
stand in for it.

It refuses with one line on standard error and exit 1, and changes nothing,
when: `state/account-ids` under `--home` records
no id for the bot's account (then it cannot tell the
factory's own pull requests), the sandbox image is not on the host or docker does
not answer, a cycle of the issue or another finish of it is running, the
workspace or the branch is missing or is no git repository, the workspace's `.git`
names another folder or holds a link, the
working tree holds work that was never committed (nobody has checked it), the
branch holds no commit over `origin/<branch>`, `origin/<branch>` is not a branch
of the remote, `finish/issue-<issue>` already stands on the remote, the issue
already has an open pull request of its branch or one whose body closes it (a
body that denies the closing word, `this does not fix #<n>`, names no pull
request of the issue), a commit of the branch is too large, it brings a new file
of git-lfs, the workspace's `.lfsconfig` takes settings from another file, git needs more memory than it may hold, a call of git runs out of its time, or the
rebase conflicts or fails. A push that was stopped, or whose end was not read, may have
been taken: the line then says that the branch stands on the remote, or may, and
that its pull request is to be opened by hand or the branch deleted, for the next
finish refuses while it stands. Only the factory's own open
pull requests count, as for the poll: one on a branch of the repository that
the bot or an account of `TEHAS_ALLOWED_LABELERS` opened. One from a fork, or
from any other account, does not stop it. The open pull requests are read in
parts, the list to its last page and then the factory's own by number; a part
it cannot read whole, or a list of more than 50 pages of 100, refuses the
run. A push the remote refuses is not
tried again. When the push went through and the answer to opening the draft
was lost, the open pull requests of `finish/issue-<issue>` are read once: the
factory's own one there is the run's draft. When the draft could not be opened,
or may have been and is not found, `finish/issue-<issue>` stays on the remote
and the refusal says so: open its pull request by hand, or delete the branch
before asking again, since a branch of that name refuses the next run. A refusal
names the rule and, where a command failed, what the finish knows of the call
or the faults of a fixed list that the command named, and nothing else of its words. On a
host the poll runs it when an issue asks with a marked comment and
`tehas:finish`; see [finishing a stopped cycle](/operating#finishing-a-stopped-cycle).

It runs [tehas work](/tools-work#tehas-work) for the issue, reads the runner's result
that `tehas work` left in `~/tehas/state/cycles/<issue>.result.json` (status,
the step it stopped in, cap, branch, token usage), finds the pull request the
bot opened, and relabels and
comments: merged, `tehas:awaiting-merge`, or `needs-human-attention`. A cycle
that stopped is parked on the state store first (`store park`: why it parked,
its step and its pull request), then gets its comment with its choices as plain lines and the
label `tehas:question`. The comment's id goes on the store as the park's
question, with the sha256 of the body posted, which is what lets the
dispatcher take an answer to it. A park the store does not take asks no
question: the comment is the plain one that says to apply `tehas:ready`, with
no choices and no `tehas:question`, and the log says `WARN: could not record the
park of #N (...), so it asks no question`. A question the store does not take
is posted all the same, and the log says a reply to it will not count. A question
whose label cannot be added is taken off the record again, and the issue is
told a reply to it does nothing. It
then removes the workspace of a cycle that merged or left a pull request, and
keeps the workspace of one that stopped. The images `tehas work` fetched for
the cycle are removed in every case. A runner that started no cycle (exit 4) is
parked as a cycle that never ran: `tehas work` has already said on the issue which reason it was (an image
or file it could not be given, or an issue whose text or title is not the approved one),
and tehasbot cycle's own line names the exit status and the possible causes
without picking one, who approved the start and
when from the approval its start used, and where the run log is, naming no
status, step, duration or token usage as that cycle's. The approval of such a
start is taken off the record with the report: the millwright, a refresh and a later
start never rest on an approval that started nothing. One cause has its own
park reason: when a plugin's filed files are not the ones its record pins,
`tehas work` leaves the note `state/cycles/<issue>.plugin-files-changed`, and
the park's reason is `plugin-files-changed` rather than the one of any other
exit 4.
A retry sets a stopped workspace aside as
`<name>-<issue>.before-retry.<time>`, right before its container runs
([where the work of earlier cycles is](/tools-work#where-the-work-of-earlier-cycles-is)).
The dispatcher removes that tree by its age alone. It
removes a kept workspace at once when its issue is closed, where it is on record as the
one of the last start and else sets it aside, and
otherwise once no cycle has run on its issue for `TEHAS_WORKSPACE_KEEP_DAYS`
days (7 by default), three issues a poll at most. With the workspace go what a cycle leaves
outside it: the agents' transcripts in
`~/.pi/agent/ensemble-runs/issue-<issue>`, the console
`~/tehas/live/console-<issue>.txt`, and a planning session's transcripts in
`~/.pi/agent/ensemble-runs/plan-<issue>`, all of them the names `tehas stop`
removes. An issue whose workspace is already gone loses those three on their
own: the sweep looks for them whether or not the issue still has a workspace.
The two guards of `tehas stop` and `tehasbot clean` hold for all of it: the
issue's lock has to be a lock file, and every name it goes by has to be one the
poll can date, with one `stat` for all of them. Each name is built from the issue number, so the sweep of 5 touches nothing of
51. Under the lock it asks docker too: until docker says that the containers of the
issue are gone, the cycle's and that of a killed finish, nothing of the issue goes,
the log says why, and the next poll tries again. The dated directories of `~/.pi/agent/ensemble-runs` are the runner's
and stay for a person. `tehas export` reads `~/.pi/agent/ensemble-runs/issue-
<issue>`, so an export made after the sweep has no transcripts of that issue.
A
stopped unit stops the container and is reported as a cycle that ended without
a pull request. The report of a stopped cycle tries each call to the adapter once,
cuts it after 20 seconds and does not refresh the status, so it ends within
the unit's `TimeoutStopSec`. A hangup is taken as a stop too. It checks no authorisation:
the dispatcher did that before it started the unit. It does check the number:
once it holds its lock it starts its record in the state store, then asks
the adapter what the number is before a label is changed, a comment is posted or a
container starts, tried three times like its other calls, each try cut after
29 seconds, and refuses a closed
issue and a pull request (exit 65) with one line in the log, ending its record
as refused. A number the adapter could not answer for at all is refused the same
way, with a line that says that. Because the start was on record first, the
poll that started the unit takes such a cycle as one that came up: the issue
keeps `tehas:running`, and the next poll clears it in silence.

**The start on record.** The record holds the attempt, when it started, the
approval it used and who gave it, how (`approved`, `reply`, `answer`, `millwright`,
`refresh`, `outage-retry`, `host`, or `hand`), whether it is the one
retry after an outage, and the pi-rukas commit of the sandbox image. Docker is asked for that
commit before the record starts, and a daemon that has not answered in 30
seconds costs only the commit: the start goes on record without it. Started by
`tehas-cycle@.service`, which sets `TEHAS_CYCLE_FROM=unit` (a unit file not
refreshed yet is known by systemd's `INVOCATION_ID`), the start needs the
approval the dispatcher recorded and uses it; without one it runs nothing.
Typed by hand, with neither, the start is on record as one by hand: it uses no
approval, and its history says `hand` and names no account. When the store
will not start the record, the cycle exits before any label, comment or
container: 75 when the store stayed busy through three tries, 77 when no
approval is waiting, when the approval on record is a comment and comment
approval is off (in both, the store is then not asked to start), or when the
store refused the start (the issue's lock not held as the store sees it), 78
when the store is not installed or cannot be used. The
dispatcher's wait then finds no new attempt, finds the lock free and gives the
start up. `tehas work` is run with `TEHAS_CYCLE_ATTEMPT`, the attempt.

**The end on record.** Once its comments and labels are done, the cycle ends
its record: the status, step and exit, the runner's own exit, the counts of
memory kills, refused starts, a stall and a time limit, the branch, the pull
request by its number, the cap, park reason and failure, whether a provider
outage stopped it and whether it parked, and the result and progress that
`tehas work` left, each kept as a claim only when the store can read it (a
link is refused, and progress older than the start is not kept). It writes one
line of history per end, the last 50 of each issue, of which `store prune` takes
those of an issue whose cycle ended more than its window ago, keeping that
issue's last row of each history. A store that does not take the end after five
tries is `ERROR: the end of #N is not on record (...)` with
every argument named; the record stays open, the issue's next start replaces
it, and the cycle ends with exit 70 rather than 0, so the unit does not read as
a cycle that got its end on record. tehas work's files that carried these are
read and removed as before, except the result and the progress, which stay
until the next start for
`tehas export`.

`tehas:awaiting-merge` is given only to a run that ended as `handoff`, with the
runner's exit 10 or 11, has an open pull request of the bot that names the
issue, and stopped on the cap `awaiting-human-merge`: only the merge is left to
a person. Even then it is not given when a stable `cap-hit` line of the
cycle's progress ended the review on `round-cap` and sent it on to `ci` (the
review ran out of rounds with findings open), when the progress cannot be
read, or when the issue carries `needs-human-attention` at the end, as the adapter
answers, or the adapter does not answer. Any other end with a pull request open gets
`needs-human-attention` only, and the comment names the cap and the pull
request. The cap is the result's `cap`, from the vocabulary pi-rukas publishes
in `--capabilities`.

The cycle posts pi-rukas's handoff: the runner is given
`PI_ENSEMBLE_HANDOFF_CHANNEL=host`, so it posts none, and its result carries
the body. It goes into the park comment on the issue, or with the token usage
on the pull request for a merge that waits. It is cleaned like any agent's
words (boxes, markers and @-mentions are escaped) and headed by pi-rukas's
marker `<!-- pi-rukas:handoff issue=N cap=CAP -->`, made from the cap.

An issue that carries `needs-human-attention` when its cycle starts is run with
`--restart`: the start is a person's answer to the handoff. pi-rukas lets that
cycle past its check of the label. The cycle takes the label off on the host
before the runner starts, since the container cannot change a label: left on,
the end would park a pull request that waits only for a merge. A 404 says the
label is off already. A removal that fails after three tries is a `WARN` line
in the log, and the cycle runs all the same. One that a stop cut short says
`a stop ended it` there.

The pull request is looked up in every state. One that a person merged while
the cycle ran ends the cycle as merged, whatever the result says: the
issue only loses `tehas:running`, the comment says the pull request was merged
while the cycle ran and names the runner's exit, the cycle's record ends
`merged` with exit status 0 (the runner's own stays its `runner_exit`), nothing
is parked, and the tail of every poll,
[`console tidy run`](/tools-dispatch#tehas-dispatch), and
[tehasbot status](/tools-health#tehasbot-status-and-the-console)
label the closed issue `tehas:shipped`. One that a person closed without
merging gets `needs-human-attention` and a plain comment that says so, without
the retry choices: to try again, apply `tehas:ready`.

What the result says is checked against the adapter. A pull request counts as the
cycle's only when the bot opened it on the branch the result names and it
names the issue: its head is
`lean/issue-<n>`, as pi-rukas names a branch, or the older
`feature/issue-<n>-...`, or its body closes `#<n>`
(`Fixes #<n>`, `Closes #<n>`, `Resolved #<n>`; a body that denies it, `does
not fix #<n>`, closes nothing). Finish and the dispatcher read a pull request
by the same rule. A pull request on that branch that names
another issue is said in the comment and not taken. A result of `merged` is
reported as merged only when the bot has a merged pull request for the issue
on that branch. Without one the issue is parked, the comment says that the
bot has no merged pull request for the issue, and both workspaces are kept. A
result that is a link, of another schema than 4, or with no entry for the
issue, is not read: the status is then `unknown`. pi-rukas's state file in
the workspace is never read.

A result file with nothing in it is no result: the runner died before it could
write one. Such a cycle is still reported, from what the host has of its own,
and is never left as `tehas:running`. Its last step is the last step its run log
`~/tehas/logs/work-<issue>-<time>.jsonl` says it started, and the comment says
`read from its run log`, which is the runner's own word and not the verdict of a
result. Only a cycle `tehas work` watched is read this way, and only its own
newest log: the summary `tehas work` wrote of the run, in
`state/cycles/<issue>.progress.json`, is what says the log is of this cycle, and
`state/cycles/<issue>.runner_exit`, which it writes with the runner's own exit,
is what says the run was watched at all. The
comment names that exit, because `tehas work` exits 2 for a runner that died
however it died and 137 only for a container it saw killed.

When those steps reach `commit-pr`, the step name right after the last of them
is the branch pi-rukas pushed, and the adapter is asked for the bot's pull request of
that branch. The last, because a run that pushed twice (a retry round, or a
refresh that pushes to the same pull request) ends on its last push, and that is
the branch the code host holds.
Only a name of this issue's own branch, `feature/issue-<issue>-...`, is asked
about: a step of any other shape is a step and not a branch, and asks the adapter
nothing. The adapter decides whether one exists; a line of a log only says which
branch to ask about, so no log can report a pull request the adapter does not list.
With one found the cycle is reported as a handoff whose review did not finish:
`needs-human-attention`, the pull request named, and no box for a clean retry,
which would redo what the open pull request already holds. With none found, or
with no branch to ask about, the cycle is parked as any other that stopped
without a pull request. Nothing of a log is read for a cycle that wrote a
result: that result names its step and its branch, and the two are not mixed.

The label change that ends a cycle is tried three times, five seconds apart,
and so are the cycle's comment on the issue and the search for the pull
request. If the adapter still refuses the label change, the log says
`WARN: label change on #N failed`, the cycle's comment says that the label
could not be changed, and the issue stays `tehas:running` until the next poll
of [tehas dispatch](/tools-dispatch#tehas-dispatch) finds it. A comment the adapter still refuses
after three tries is one line `WARN: comment on #N failed` in the log, and the
cycle is reported as far as it could be. A search for the pull request that
the adapter refuses three times is not taken for a cycle
that left none: the issue is parked with a comment that says the pull request
could not be looked up and names the branch, and the branch stays on the
cycle's record in the state store until the issue's next cycle starts. The
search reads the bot's pull requests of the branch whole; a list too long to
read whole is not tried again and parks the issue the same way. An open pull
request of the branch is the cycle's, even beside a merged or closed one. A
merged or closed one speaks for the cycle only when no open one is there, and
only the newest of them.

A parked cycle's cap, from the result, goes into its history line and its
park on the state store (the park's reason is `provider-outage` for an outage,
else the cap, else the status; a cap or status that reads `provider-outage` is
recorded as `cap:provider-outage`, as only tehas names an outage). The park
comment's reason is kept whole up to 2000 characters; a longer one ends
` (cut)`. The line `tehas work` writes to the cycle's `$log.err` at a cap is
never the bare cap word: a cap whose reason is empty, or only repeats the cap
or its first word, says `no evidence from the driver`. When processes in the
container were killed for memory it says how many and names them where the
kernel log gives their names, so a memory plan that is too tight is not read as
a change that failed its gate, and the console file gets the line
`tehas work: <n> processes in this cycle's container were killed for memory`.
When every post of pi-rukas's handoff failed, on the issue and on its pull
request, the log says
`WARN: the handoff of #N reached no comment: it is only in the run log`. A
cycle that ended at tehas's own bound gets tehas's cap: `wall-clock` for the
time limit, `stall` for the stall, `runner-never-started` for the container
that ended before the driver wrote its first event, and `signal` for a
container stopped on a `TERM`, `INT` or `HUP`. A cap of an end the runner
reached before the stop is kept. Where the result gives a failure of another
kind than `cap`, the park comment names its kind, role, cause and message. A
provider outage is said as one: `Tehas cycle parked by a provider outage`,
with the cap and the reason. That is a result whose `failure.kind` is
`provider`. For an image whose result has no `failure` (v0.12.80) it is
`step-failed:<step>` or `adversarial-infra-failure` whose reason names the
provider, a timeout, a connection or a 5xx status. That is
the cycle's own word, so the park is recorded under its cap and owes no retry:
its comment says it waits for a person.

Once its history line is written, the cycle records the run in the factory's
analytics, `~/tehas/state/analytics.db`: `~/tehas/libexec/analytics run` with
the run's facts (its history line, approval, settings snapshot and the image's
commit, gathered into a private file for the call), the image, its pi-rukas
commit and the counts of kills and refused forks it read, then `analytics
event <issue> ended`. Each call may take 5 seconds. One that fails or runs out
of time is a line `WARN analytics <subcommand>: exit N` in the log, facts that
cannot be written are `WARN analytics run: no facts written`, and neither
changes anything in the report. The run and the event are then
[written by a later call](/analytics#what-waits). A stopped cycle is recorded too.
`TEHAS_ANALYTICS=off`, or a host where the program is not installed, makes no
call.

| Exit | Meaning                                              |
| ---- | ---------------------------------------------------- |
| 0    | The cycle ran and was reported, whatever its outcome |
| 3    | A cycle for this issue is already running            |
| 64   | The argument is not an issue number                  |
| 65   | The number is not work the factory takes: a pull request, a closed issue, or an answer the adapter could not give after three tries. Nothing was changed and no container started. The cycle still claimed its place, so a poll that started it does not report a failed start |
| 70   | The state store did not take the cycle's end after five tries. The cycle reported what it could and its record stays open, which the issue's next start replaces. The `ERROR:` line names every argument of the `cycle-end` it tried |
| 78   | The instance settings are invalid                    |

## tehasbot read serve

The server of [the read interface](/read-interface). `tehas-read.service` runs the
command. Two steps switch it on: `TEHAS_READ_SERVER=on` in `~/.config/tehas/env`, and
`systemctl --user enable --now tehas-read.service`. **Nobody has tried to break into it
yet:** read [who may reach the port until then](/read-interface) before you take them.

While the setting is off or unset, the command removes a container left running,
starts nothing and exits 0, so the unit stays stopped. A server that runs reads the
setting again in the two files, `~/.config/tehas/env` and `instance.env`, with each look:
within about a minute after the line says `off` or nothing, or is taken out, it closes the
port and ends with 0, and the unit stays stopped until a person starts it. A shell reads the
files for it, as at a start, so any line counts for what it does there. These change nothing
while it runs: a value that is neither, a file that cannot be read, is no plain file or has
more than 1 MiB, one that ends the shell or takes more than 10 seconds, and an `instance.env`
whose last command fails. Two things end the server though a start would be refused: with the
setting off, an `instance.env` that is missing, or that has another value a start does not
take. What a file leaves running in the shell's process group is ended with it. A program that
leaves the group, as one behind `setsid`, a daemon or a job under `set -m`, stays, and each look
can add one more: do not start one in these files. The shell has few names of the server's
environment, so a line that takes its value from another one of them can read otherwise than at
a start. To close the port at
once, or when the setting came from the shell and no file had it, run
`systemctl --user stop tehas-read.service`, or end the command where it runs. While a
server may still listen with the setting off, `tehasbot health` warns. When
`TEHAS_PLUGIN_GATE_ADDR` names port 8083, the plugins' gate keeps that port: the
command ends with 78 and names both settings. Give the gate another port.

**On a full disk** the server starts and answers, as long as Docker can start its container. It
gives no log that is not yet on record, and within a minute none at all, because it cannot write
down who reads one. It cannot write its time either, so an hour after the last one the port is
shut. [The health file](/tools-health#tehasbot-health) cannot be written then: it keeps its last
state and its `time` stops. The journal of `tehas-read.service` says that there is no room.

Make room, then restart the unit. Once there is room the health file is written again, and it
warns until that restart, because it cannot tell whether a secret was added since the start. When
the port was shut for that hour, run [`tehas read confirm`](/tools-control#tehas-read-cert) first.

It needs no key, and makes its first certificate ([tehas read-cert](/tools-control#tehas-read-cert)) itself:
without one the server refuses every request.

The first start fetches one image, Caddy, from Docker Hub, unless the host has it already.
That takes about a minute, and the port opens after it. On a host without a way out to Docker
Hub the port stays shut: `checks.read` in [the health file](/tools-health#tehasbot-health)
warns, the journal of `tehas-read.service` names the image, and the unit tries again by itself.

It starts two parts of `~/tehas/libexec/tehas-read` and stays while both run. One
is on the host. It has port 8083 on `TEHAS_HOST_ADDR` (the loopback address without
it) and copies bytes. The other answers, in a container `tehas-read` that has no
network. The two meet at one socket in `~/tehas/run/read-front`. When one part ends,
the other is ended too, and the command ends. It ends too, with 1, when the container
closes its standard output, though it may still run: nobody could write down any more who
reads a log. `tehas-read.service` then starts it anew. At a stop the
journal can have docker's own line `Error waiting for container` beside it, which means
nothing more.

A run in the answers has the addresses of its issue and its pull request on the code host.
Each [`tehasbot status`](/tools-health#tehasbot-status-and-the-console) writes them to `~/tehas/mcp/links.json`,
for the server has no way to the adapter. A run that is newer than the last status has none until
the next, which comes within some five minutes. Without an adapter there are none. When the adapter
gives no address, the log of the poll has a line that begins `WARN no new links for the read
interface`, and the links that are there stay.

Logs are read and masked one at a time, and the turn goes round by key. A read waits
three seconds for its turn at most and is then refused with `busy`. At most eight
answers with a log are in memory at once, and two of one key, each until its last byte
is sent. A ninth is refused with `busy` and a third of one key with `too-many`.

The container runs as the tehas user, with a read-only root, no capabilities,
`no-new-privileges`, 256 MB of memory and no swap, 128 processes, and at most two processors and
half of the host's. The unit, which holds the part on the host, has 256 MB and half a
processor. The container is given, all read only, `~/tehas/live`, `~/tehas/mcp`,
`~/tehas/logs`, `~/tehas/read`, its program and the folder of that socket. An empty
folder lies over `~/tehas/mcp/tickets`, whose tickets no route reads. The host's
names to mask are arguments. The salted sums of its secret values are in
`TEHAS_MCP_MASK`, not the values. On its standard output it says which key asked for what,
and on its standard input the command answers whether a log may be given. It is given
nothing else.

At each start the command says how many secret values and names the server hides. It
does not start when one of [the files the mask reads](/host#what-the-mask-reads) is
there and cannot be read, or when one of the four folders holds a socket or a named
pipe, which a read-only mount does not close. It names the file.

Before the port opens it looks at the state of the interface:

- It waits until the system calls its clock synchronised (`timedatectl`). The port is
  shut that long.
- The time in `~/tehas/read/alive` must fit the clock. After a stop of more than an hour
  a person says [`tehas read confirm`](/tools-control#tehas-read-cert) first, and after a
  restore the steps there come before that.
- The keys must be ones that `keys.log` vouches for. `tehas read-key list` says what is
  wrong with them and what to do.
- When there is no certificate it makes the first one and prints its pin. One that is
  there and cannot be used stays as it is, and the port stays shut.

While it runs it looks again, at once and then each minute, at all of this but the
certificate, and writes the time. It also looks whether the four folders are still the
ones that the container was given: with another in the place of one, the server would go
on with the old one, and a key taken out would still read. When two looks, two seconds
apart, are bad, it closes the port and ends with 78. When only the clock is not
synchronised any more, a folder is another one, or another command holds the lock of the
keys too long, it ends with 1, and a new start waits for the clock and looks again. One bad
look closes nothing. A key that ends while the disk is full, or while another command holds
the lock, closes nothing either. By the clock it opens nothing from its end on. Until its end
is written down, a clock that is set back by up to about an hour lets it read again up to its date.

| Exit | Meaning |
| ---- | ------- |
| 0    | `TEHAS_READ_SERVER` is off, or was taken to off while the server ran |
| 1    | One of the two parts ended, the container closed its standard output, the clock is not synchronised any more, a folder of the container was changed for another, another command holds the lock of `~/tehas/read` too long, or something that a new start can mend: Docker does not answer, or the program is not installed |
| 64   | Another word than `serve` |
| 78   | A new start does not mend it: a setting, the plugins' gate on port 8083, an address in `TEHAS_HOST_ADDR` that is a name, a file of secrets that cannot be read, a socket or a pipe in a folder, a port that is taken, a state, keys or a certificate that keep the port shut, or a 78 of either part |
