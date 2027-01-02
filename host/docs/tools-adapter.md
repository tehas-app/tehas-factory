---
title: The GitHub commands
description: "Asking for refreshes, the tokens of the adapter's app, and the writes of the last day."
---

# The GitHub commands

## tehas refresh

```
tehas refresh --pr 50       # ask for the refresh of pull request #50 now
tehas refresh --pr 50 --json  # the same, and say what it asked as one object
tail ~/tehas/logs/refresh.log
```

`tehasbot refresh` is the same command under its old name. It stays through
1.x, so a program that calls it keeps working, and prints the same words and
the same object.

It finds the factory's own tools whatever `PATH` the caller gives: it puts
`~/tehas/bin` first on `PATH`, so a caller without a login shell runs them as
a login shell would. It starts no `gh`.

Asks for the refresh of one of the factory's own pull requests that conflicts
with the branch: it writes a request, `~/tehas/state/refresh/<issue>.json`, for
the dispatcher to start (see [refreshes](/operating#refreshes)). Nothing runs it
on a timer: what schedules the factory's refreshes runs it for each pull
request. The poll reads a request of up to 4096 bytes; a larger file is not
read, counts as an unreadable request, and the poll's log names it with a
`WARN:` line. Deterministic, no model, no container.

It reads pull request N now and applies the refresh rule. A `CONFLICTING` or
`UNKNOWN` one gets its request, with a last field `"asked": "pr"`:

```
{
  "at": "2026-11-13T09:00:00Z",
  "pr": 50,
  "head_sha": "<40 hex>",
  "base_sha": "<40 hex>",
  "asked": "pr"
}
```

A request for the same pull request at the same head keeps its `at`. It
removes no other request. Its line in `~/tehas/logs/refresh.log` is
`asked for pull request #50: wrote the request of #7` or `asked for pull
request #50: not refreshed: <why>`. Exit 0 the request is written; 3 it is not
a pull request the factory refreshes, or it does not conflict, with the reason
on standard error and nothing written; 1 the adapter's read failed or took
more than 20 seconds, or named no pull request, nothing written; 64 no `--pr`,
or N is not a whole number above 0, before any setting is read; 78 a setting
is missing or malformed.

With `--json` it also prints one object on standard output on exit 0, 3 and
1, so a caller does not read standard error for the reason:

```
{"api": 1, "asked": true, "pr": 50, "issue": 7, "headSha": "<40 hex>", "why": null}
{"api": 1, "asked": false, "pr": 50, "issue": 7, "headSha": "<40 hex>", "why": "it does not conflict: GitHub says MERGEABLE"}
```

| Field | Meaning |
| --- | --- |
| `api` | The version of the object, 1, as in every `--json` object of the [factory API](/api) |
| `asked` | `true` when the request was written |
| `pr` | The pull request asked about |
| `issue` | The issue it closes; `null` when the adapter did not name it, as when its read failed |
| `headSha` | The head commit of the pull request; `null` when the adapter did not name it |
| `why` | `null` when the request was written; otherwise the same words as standard error |

Exit 64 and 78 print no object. `api/refresh.schema.json` in the source says
what the object holds, and `api/refresh.asked.json`, `api/refresh.declined.json`
and `api/refresh.failed.json` are samples of it. The old name `tehasbot refresh --pr N --json` prints the same object.

## tehas adapter check

```
tehas adapter check              # the account, the installation, and what it lacks
```

Asks the code host once, with the app's own JWT, whether the app is installed on
`TEHAS_REPO`, and prints the app, the installation and the account the app
acts as, then either that it is installed here or the word that says the app
is not installed there. It prints each permission the cycle needs that the
installation does not hold, with what the installation holds instead, and
never a token: it mints none. Where an adapter host belongs to the instance
and the adapter host's unit that root's plugins part writes is missing, it
says so beside its answers, naming the unit, prints the command of root's
step, and ends 78 though every answer passed; `tehas setup` reads that 78 as
the owed step, not as a settings fault, and says the same command last.
Whether an adapter host belongs to the instance is decided as install.sh
decides it: where `TEHAS_HOME`'s `libexec` is not `~/tehas/libexec` and holds
`tehas-adapter`, none does and nothing of the unit is said; otherwise one does
where `tehas-adapter` stands in `~/tehas/libexec`. None of this is said with
an upstream named: there the check ends 78 before it, as it has no route
through an upstream, and names no unit. It is
`tehasbot github-token --check` under its public name; the old form is
still read, with a notice. Exit 0 the check passed; 1 no answer, an app not installed here,
or a permission the cycle needs that the installation lacks; 64 an argument it
does not know; 78 settings that are missing, malformed or name no app, or the
answers passed while the adapter host's unit was owed: then the owed unit ends
78, the step is not done (tehas-app/tehas-factory#5605).

It also reads the running processes of the adapter host and of the plugin
operator, with an upstream named too: whether each has `NoNewPrivs` 1, and
whether the operator has another network than process 1. For one that has not,
and for an operator that ended at its start for that while plugins are on, a
line names the unit and the protection, and the check ends 78 though every
answer passed. Under it stands who mends it: root's step, where systemd has not
got what the unit names; otherwise the host, with
[the two ways out](/bootstrap#the-drop-ins-of-the-plugin-services). `tehas
setup` goes on past a 78 of this kind and leaves what was said standing. An
adapter host that is down with status 226, as the host refused the mounts its
unit names, is named and ends 78 too, with plugins on or off: in a container
with root's step, which has fewer lines to try there, and on any other host
with where to read what was refused and how to start it again. Any other unit
with no process, or one that did not answer, is said as not seen and changes no
status. So does what the mounts of a process do not show of `ProtectProc`,
`ProtectKernelTunables` and `ProtectControlGroups`; the unit's other
protections are not read. `tehasbot health` reads the same and keeps the alert
`plugin-units` in `tehas status` meanwhile; this check says why. The process of
the fetch-only run, `tehas-af-<id>`, is not read, as it has one only while it
fetches. Where a container refused the mounts of the adapter host's or the
fetch-only run's drop in, so that `bootstrap.sh` wrote one with fewer lines, a
line names the unit, the cause and the file; it changes no status.

## tehasbot adapter-token

```
tehasbot adapter-token           # print the app's token
tehasbot adapter-token --cycle   # print the cycle's token, narrowed to TEHAS_REPO
tehasbot adapter-token --session # the session's body, for a planning turn or a manual session
tehasbot adapter-token --lend    # what the host's supervisor lends its own calls for a container
tehasbot adapter-token --read    # the reads on TEHAS_REPO, for the plugin gate
tehasbot adapter-token --release # the read of the instance's release repository
```

What the host's git, the poll and the cycles run for a token. A person checks
the token with [tehas adapter check](#tehas-adapter-check).

Makes the installation token of the adapter's app named by `TEHAS_ADAPTER_APP_ID`.
Without an upstream it asks the adapter host's credential port, on the
cycle's socket, for each new token, the app's key signing that one call. There
the host's own token is minted for `TEHAS_REPO` alone, with the permissions of
the adapter plugin's `full` row that the installation holds, and it is refused
when the installation lacks Contents, Issues or Pull requests write; the
command then names the write the app lacks. Where no adapter host takes the
call (no socket directory set, the release's list of hosts unreadable, or
nothing listening on the cycle's socket), or the host answers that it does not
serve the credential port at all, the app mints the token in this process, as
in 2.1, with the project's id held, as the rest of this section says. Two
roads lead here: a host updated from 2.1 before its adapter host is set up,
which in 2.2 keeps it, and a first `tehas setup`, which always runs before
root's `bootstrap.sh plugins` step. One line on standard error says why, and for what the
app mints: always for `TEHAS_REPO` alone, and for the host's own token with
every permission the app holds. While a host token minted that way is kept,
each command that is handed
it asks the adapter host once first, where a socket directory is set. When the
host answers, its token replaces the kept one and nothing more is said of it.
Where no host takes the call, the kept token is handed out and the command says
so on standard error, until a new token replaces it; a host that takes the call
and fails ends the command as below, and the kept token stays. A cycle's socket
that stands but does not take the call, such as one this user may not open or
a host that takes no more connections, ends the command with exit 1 and the
socket's own words, and the app mints nothing in this process. A host that
took the call and failed (its plugin would not start, the code host could
not be reached, or it refused) ends the command with exit 1 and the host's
line: nothing is kept and the app mints nothing in this process. Only a
refusal, or an answer the host could not read, is followed by the question of
which write the app lacks; a time out or an unreachable code host is not. On that road the
host's own token names `TEHAS_REPO` at the mint and no permission: the code
host gives it the permissions the installation holds, on that repository
alone, and an app that holds fewer permissions than the manifest asks
still gets it. On both roads the tokens given to containers are narrowed: their
ask names one repository and the container's own permissions and nothing else,
and the adapter refuses a mint that names a permission the installation does not
hold.
See [Which tokens are narrowed, and which are not](/adapter-app#which-tokens-are-narrowed-and-which-are-not).
On the app's own road, the app's installation on `TEHAS_REPO` is looked up at
the code host with the app's key and kept in `~/tehas/state/github/installation`. On
both roads the app's login is looked up at the code host with the app's key, in this
process, and kept in `~/tehas/state/github/login`. Each new token asks the code host for the login again
and rewrites the file when the app was renamed or is another one, with a line on
standard error, and so does `TEHAS_BOT_LOGIN` for the rest of that command. For
a new login, another app, or one that `state/github/login.app` does not name,
the code host is asked for the user id, which goes to `state/account-ids`; one
that differs from the id on record is not taken, and each new token says so
until `tehas update --accept-id` accepts it ([the bot's login](/adapter-app)).
Look at the account on GitHub before you accept an id: a name that was given up
can be taken by somebody else. If the app is not
installed on `TEHAS_REPO`, the command names the repository and the install
link. It signs a JSON Web
Token with the app's key, `~/.config/tehas/adapter-app.pem` (mode 600, never
given to a container), and exchanges it at the code host for a token that lasts an
hour. The token is kept in `~/tehas/state/github/token` (mode 600) and made
again when fewer than 10 minutes are left; one command makes it at a time.
Until then the kept token is used without asking the code host: when the app loses
`TEHAS_REPO`, or is installed again, commands fail with the old token for up
to 50 minutes. Removing `~/tehas/state/github/token` and
`~/tehas/state/adapter-cycle/token` makes the next command make a new one. Do
so too after you change `TEHAS_REPO` by hand, with the `token` file of each
`adapter-*` folder there and of `git-read` and `git-push`: a kept token is for
the old repository.
`tehas setup --force` drops them itself.
After it makes another app, what the earlier app did counts as done by a
stranger: where it took `tehas:ready` off as it started an issue, that reads as
a removal that ended the approval, for `tehas start` too. A fresh
`tehas:ready` by an allowed account is the way, once for each such issue.
The web token and the token go to curl on its standard input, never on its
command line. Without `--check` it prints the token and nothing else. `--check`
is [tehas adapter check](#tehas-adapter-check); it mints nothing and prints
the account, whether the app is installed here, and what the installation
lacks. Each token it mints but `--release`'s is held to the project's id: the code host answers the
token for one repository id, and a token answered for a project other than the
id on record in the state store is dropped with exit 78 and the words that the
project was made again under its name or the name moved. No record on the
pin stops no mint: a run that records is the one that refuses.

Exit 0 a token or a check that passed; 1 no token could be had, the check
found the app not installed here or named a permission it lacks, or the store
is under the site limit lock; 3 with `--release` alone, the app is not
installed on `TEHAS_RELEASE_REPO`; 4 with `--lend` alone, the code host
refused the token and the app's installation lacks one of its permissions,
which the line names; 5 with `--session` alone, the upstream is busy, by its
answer to this ask or to one less than a minute ago: it mints once a minute, so
the same ask may pass a minute later (every other ask ends 1 for it); 64 an argument it does not know, or a flag that
goes out (`--access` names `--read`, and `--login` says `--check` prints the
account); 78 settings that are missing, malformed or name
no app, or a `TEHAS_RELEASE_REPO` that is not owner/name.

`--cycle` makes the cycle's token instead (#1814): the adapter is asked for a token
of the same installation for the repository of `TEHAS_REPO` alone, with
Contents and Pull requests write, Issues read and nothing else; on a
[read-only](/operating#read-only) instance all three are read. It is kept
apart, in `~/tehas/state/adapter-cycle`, and made again the same way. A planning
turn and a manual session ask this command for a token of the same body with
`--session`, exactly as `tehas work` asks `--cycle`: neither mints a token
in its own process; the command makes it, holds it to the project on record and
keeps it in `~/tehas/state/adapter-session`. The asking program
asks for it again every 5 minutes while its container runs, so a session
longer than an hour keeps a good token.

`--lend` makes a third token of this kind, for the host itself: Contents and
Pull requests write, Issues read, and Actions, Checks and Statuses read, on
`TEHAS_REPO` alone; on a read-only instance it is the cycle's read-only token.
The supervisor behind forge.sock lends it to its own calls for a cycle, a
planning turn or a dev session, so that their CI reads are answered without
widening the token a container is given. It is kept in
`~/tehas/state/adapter-lend`, a folder of mode 700 that no container is given,
and no other flag is answered from there.

The adapter host mints it under the grant `cycle-lend`, on the direct path
alone. The command asks the host's credential port for it by the scope `cycle-merge`.
The token could merge, so the supervisor holds what is asked with it: of a cycle
the one merge `merge-as` is served, under the merge grant that no other call of
it has ([its bounds](/contract#amended-for-23)), and any merge that a turn or a
session asks is refused before anything is sent. The credential port
answers a mint on the cycle's and the console's sockets alone, so a program of
the instance's own user on the host can ask for this token, as it can for the
app's own; the sockets of the agent, the MCP server and the plugin gate refuse
it.

Where the code host refuses the token and the app's installation lacks a
permission of it, the command ends 4, and the supervisor lends the
container's own token instead and says so in one line: the CI reads are then
refused until the installation is given the permission. A rate limit, or any
other failure, ends 1 and nothing is lent for that call.
With an upstream named the command refuses `--lend` with 78, for the
supervisor needs no token there: its calls carry a scope word, and the
upstream lends each one what the word stands for, or the less of `session`
where it refuses the word ([its known limits](/contract#amended-for-23)). `--lend --check` names the permissions the installation lacks.

`--read` makes a token of Contents, Issues and Pull requests read on
`TEHAS_REPO` alone, for the plugin gate's reads, kept in
`~/tehas/state/adapter-read`.

`--release` makes a token of Contents read on `TEHAS_RELEASE_REPO` alone,
for the update's read of the instance's release repository when the app is
installed on it (tehas-app/tehas-factory#5622). It is kept in
`~/tehas/state/adapter-release` and asked by `tehas update` through the
token command alone; where the instance names no repository of its own, the
repository is the built-in one, or an industry is named, no token is asked
and the read goes out as nobody. Behind an industry the ask refuses with 78:
the gateway mints its own repository alone. The release repository is none
of the instance's projects, so this token is not held to the project's id
on record: the adapter's answer must name `TEHAS_RELEASE_REPO` itself, and an
answer for another repository, or for none, is dropped with exit 78. Exit 3
says the app is not installed there, and the update reads as nobody; on any
other failure the update says the command's line on a `tehas: warning:`
line and reads as nobody once, and a token that the adapter refuses ends the
read.
`tehas setup` with another app or key drops the tokens kept in
`~/tehas/state/github`, `~/tehas/state/adapter-lend`,
`~/tehas/state/adapter-read` and `~/tehas/state/adapter-release`.

With an app named, the host acts as the app. tehas installs no `gh`. The one an older `bootstrap.sh` put in `~/tehas/bin` stays, first on `PATH` in the tehas user's shells and units, so `gh` there runs that old pin, which nothing of 2.2 calls: run a `gh` of your own by its full path
([bootstrap.sh](/bootstrap)). The dispatcher's
poll takes the token once at its start and gives it to `tidy`, `status` and
`health` as `TEHAS_GH_TOKEN` when it runs them, so a poll asks for one token
and not one for each (#938, #965). The name of the token is
not how the status knows the poll ran it: the poll gives the status
`TEHAS_FROM_POLL=1` as well, and nothing else takes that name (see
[tehasbot health](/tools-health#tehasbot-health)). The
poll holds that token in memory: it is never logged, never written to a file,
and never put in the poll's record. git's github.com credential helper is
`tehasbot git-credential`, set as environment-level config (no file is
written). It gives git the host's own token, and the name git sends with it,
for `https://github.com` alone: another host, another protocol or a question
with a path gets no answer, and what git asks it to store or erase it lets
pass. With no token to be had it gives no answer and ends 1, or 78 for a
missing setting, the reason on standard error. A `GH_TOKEN` in `~/.config/tehas/env` or in
`instance.env` is refused (exit 78), the second with the file named, so
nothing acts as the user it belongs to. The dispatcher and the refresh take the
bot's login from `~/tehas/state/github/login`: an installation token cannot ask
github.com who it is.

A cycle's container is never given the app's own token, its directory or the
key. `tehas work` makes the cycle's token with
`tehasbot adapter-token --cycle` and gives the container
`~/tehas/state/adapter-cycle` read-only at
`/run/tehas/adapter` (#1814). The folder holds two files: the token, and the
name git sends with it, kept fresh together and never apart: a reader never
finds a token without its name, and a container starts at no folder that
lacks either. No container is given a token as a variable. What a cycle pushes, opens and comments carries
the app's `<slug>[bot]` login, the same as the host's. `tehas work` renews the
cycle's token every 5 minutes while the cycle runs. If it cannot make the
token, no cycle starts. `GH_CYCLE_TOKEN` and `TEHAS_CYCLE_LOGIN` are refused
with exit 78.

The cycle's token cannot write issues. A cycle's `gh issue create`,
`gh issue edit` and `gh issue comment` are made by the host instead, with the
app's token, through the relay directory of the cycle (`/run/tehas/relay` in
the container). A comment goes only on the cycle's own issue or one the cycle
created, an edit only on an issue the cycle created during that cycle, and a
cycle has at most 50 such writes. Labels, assignees, milestones, projects,
state changes, another repository, any text with `<!-- tehas:` in it and any
text that reads as the factory's used-approval mark are refused with the
reason. An edit is made only if the issue's title and body
did not change while the host read it (see [the
relay](/adapter-app#the-relay-is-a-security-channel)). What it posts is
masked, the title and the body each as one whole text, and its `@` mentions
notify nobody.

Beside the relay, a cycle's container has a second road: forge.sock, the
socket of the cycle's supervisor, in `/run/tehas/forge`, mounted read-only.
A client in the container writes one frame per call of a closed list of port
methods, and `tehas work` asks the adapter host for it as the cycle, lending
each call a token it keeps in its own memory: the app's for an issue write,
the `--lend` token above for every other call. No token is in the folder. Its issue
writes are held to the relay's rules, and the two roads keep one state: the
50 count every write of the cycle on both, a pull request's writes through
forge.sock among them; an issue one road opened may be edited through the
other; and a second open of a title whose first open's end is not known is
held on both, for the rest of the cycle, unless a search finds the first. The
issue is told the titles of such opens when the cycle ends. Both hold each write to the project's id on record, so a
project deleted and made again under its name is written on through
neither. Two of the calls send nothing to the code host, the address of an
issue or a pull request of the project by its number and the address of the
project itself: they are lent no token and carry no scope word, and another
project's address is refused. A write the rules forbid says which rule in one word (`spent`,
`comment-scope` or `edit-scope`). Behind an upstream no token of the
factory's is lent: every other call of a cycle, a planning turn or a session on the
app's token carries a scope word, and the adapter host bounds it, a cycle's
calls on the issue write ports to Issues write and every other call to the
permissions of `--lend`, or to those of `session` where the upstream refuses that word, which a cycle's merge never goes by. An upstream that
does not know the words refuses a cycle's issue writes and its merge, and the container is
told `not-served` ([its known limits](/contract#amended-for-23)). A planning turn's and
a dev session's containers have one of their own, served by `tehas plan` and
`tehas dev` as the session, on the direct path with the `--lend` token too: the writes of
changes its scope allows, held to the project's id on record and to no rule
of the relay's. A session on a person's token has one too, served as that
person: each call but those two addresses carries the person's own token, read at that call from the
login's folder, never the `--lend` one, behind an upstream too, where it
carries no scope word and is never told `not-served`; and what it writes is the person's
own, never marked as the factory's. A label or a comment of it that could
start work is refused with a word of its own (`person-mark`, `person-start`
or `person-retry`). The client
for it is [tehas-forge](#tehas-forge), which the image has, and which is `gh`
in the container of a cycle and a planning turn.

What an agent types for an issue in a cycle's container is `gh issue create`,
`gh issue edit` and `gh issue comment`: these write through the host, which
posts with the app's token. Where `gh` is tehas-forge, as it is unless the start
says otherwise, it takes [its own lines](#tehas-forge) and no other form:
`gh issue create --title TITLE --body-file FILE`,
`gh issue comment N --body-file FILE` and `gh issue edit N --body-file FILE`,
with N a plain number. `-t`, `-b`, `-F`, `--body`, a number with a hash sign, an
address and a new title of an issue are refused there with 64.

Where `gh` is the plugin's, these lines go through the relay. The fields an issue write carries are a title
(`-t`, `--title`), a body (`-b`, `--body`, a body file with `-F` or
`--body-file`, also from standard input with `-`), an issue number (plain,
with a hash sign, or the whole address of the issue, which gives the number
and the project) and a project (`-R`, `--repo`). The host judges whether a
project is the cycle's own. Everything else is refused in the container with
one line that names `tehas-ask`. `tehas-ask` is the same ask without gh: the
client that leaves the fields of one write in the relay and waits for the
host's answer.

A planning turn's and a manual session's container is given
`~/tehas/state/adapter-session` read-only at
`/run/tehas/adapter`, never the key
or the app's own token, its token minted
through the upstream when one is named. The
`gh` of a session's container, and of any other whose start does not give it
tehas-forge, is the one the provider's plugin brings in its kit, at
`/opt/tehas/kit/bin/gh`. An image built
without a kit has no `gh`, the build says so, and a cycle in it cannot open a
pull request. The plugin's `gh` reads
the token there at every call, and a container's git runs the installed helper
`/usr/local/bin/tehas-git-credential` (`host/sandbox/tehas-git-credential`)
asked with the one origin of the vetted entry; the helper answers from the two
files of the adapter directory for that origin alone, and nothing otherwise.
The push check before a cycle signs from the cycle's folder, mounted
read-only the same way. A call the adapter refuses for a rate
limit is tried once more after 60 seconds, and only that call; a call that
reads standard input is not retried.

github.com names an app `<slug>[bot]` in its REST answers and `<slug>` in GraphQL:
where tehas compares a GraphQL author with the bot it drops the `[bot]`.

The plugin's `gh` in the container sends a write that the adapter refuses for a
rate limit once more after 60 seconds, and only that call: gh shows no
`Retry-After`, and github.com asks for a minute when it names none. A rate limit
there is a failed call whose error stream says `HTTP 429`, or `HTTP 403`
followed by the words `rate limit` in any case (`secondary rate limit` among
them), as gh prints them. The words with no 403 or 429, such as a GraphQL
limit, are not sent again: a write of several steps sent again can make a
second issue.

The calls tehas's programs run themselves are sent once: the poll's, those of
`tehasbot status` and the tidy, the console's commands, and the cycle's report,
hooks, finish and the files it fetches. A rate-limited write of theirs fails at
once and is not sent again after the minute. A `gh` a person runs on the
host is their own: tehas neither wraps it nor retries it.

A caller with a time limit of its own, such as the poll's 30 seconds a call, ends the call at its limit; the poll's action
journal settles that write on a later poll. A write that ended at its limit,
that the adapter answered with a 5xx, or whose connection broke after it was made
(a reset, an EOF, a GOAWAY, a closed connection), is kept as `unknown`, not as
failed: it may have reached the code host, so it is read again (a comment by its body, a label by
name) before it is ever sent again. Found there, it is done and not sent; not
found by a read that began after the adapter's settle time, it is sent once; a
read before that, or one that failed, sends nothing until a later read. Only a
write that sets a state, such as a label, may go again at once.
Such a write stays `unknown` when gh's error also says `rate limit`: a 5xx, a
time-out or a reset beats the limit's words, because the code host may have taken it.

## tehas-forge

tehas-forge is the program a container asks forge.sock with. The sandbox image
has it at `/opt/tehas/forge/tehas-forge`, outside `PATH`, and the commands of
its own face may still change. `/opt/tehas/forge/tehas-forge --version` names the release the
image was built from. A host has the program in `~/tehas/libexec/` only for
`sandbox/build.sh` to put it into the image: an update that brings another one
builds the image again, and a host without one builds an image without it,
which the build says. The program is static, so an instance's own layer may
stand on any libc.

`gh` in the image is a switch, `/opt/tehas/forge/cli-switch`. It runs the
plugin's `gh`, and tehas-forge under the name `gh` where `TEHAS_GH` is
`forge`; any other word is the plugin's. `tehas work` and `tehas plan` give their
containers `TEHAS_GH=forge`, so `gh` is tehas-forge there. On the host nothing
changes, and a dev session keeps the plugin's `gh` through 2.3; that changes in
2.4. `api/commands.txt` lists `TEHAS_GH` and the `gh` commands tehas-forge
answers under that name.

A start leaves the variable out, and says why in one WARN line of its log and in
the line `gh` of `tehas status` until a start finds it well, where:

- the image has no switch: one of an older release, or one without tehas-forge
  or without a kit. Build it again with `~/tehas/sandbox/build.sh`;
- the image has a `gh` before the switch, as an instance's own layer may put one
  into `/usr/local/bin`. That program is then what runs, which is neither
  tehas-forge nor the plugin's. Take it out of the layer and build the image;
- the gateway of `TEHAS_ADAPTER_UPSTREAM` does not know the words of a
  container's calls. Upgrade it. That it knows them does not say that it grants
  them;
- the App lacks a permission the calls are lent, each named. Without read on
  Actions, Checks and Commit statuses `mergeStateStatus` would stay `UNKNOWN` and
  no cycle would merge. Grant it and accept it on the installation;
- the adapter's component does not say how a cycle may merge. One made for an
  older interface does not, and serves a cycle no merge; it changes with the
  plugin's next release. Nor does one whose App may not see the project's merge
  settings, for which the App needs Contents write. The start asks
  `code-host.merge-ways` on its own `forge.sock` for it, and only for a cycle of an
  instance that is not read-only: nobody else is served a merge;
- one of these could not be asked.

Where `forge.sock` is not served the variable is left out too, for tehas-forge has
no other road. The start says why the socket is not served, and `tehas status`
that it was not.

The variable chooses a program and takes no right away. The container of
a cycle still holds a token, mounted at `/run/tehas/adapter`, for git and for
three lines:

- `gh pr ready N`, or `gh pr ready N --undo`, with N a plain number;
- `gh api 'repos/{owner}/{repo}/branches/BRANCH'`;
- `gh api 'repos/{owner}/{repo}/rules/branches/BRANCH?per_page=100'`.

The last two are reads. With them the driver learns which checks a branch requires
where the code host blocks a pull request though every check passed. What they show
is the names of the checks, the kinds of the branch's rules and who owns each rule,
and the branch's last commit. The braces are
typed as they stand here, and `gh` puts the container's project in their place. The
branch is one part of the path, so a `/` in its name is typed `%2F`. A name with a
`%` or one of `! ' ( )` in it, or with a `-` or a `.` in front, is not taken.

tehas-forge holds no token and does not serve these lines, so the switch gives them
to the plugin's `gh`, for the project forge.sock says the container is of and with
no variable and no option of the caller. With `TEHAS_EGRESS=1` they go through the
factory's proxy, whose address the switch knows. None of the three is in the
journal, and what `pr ready` writes does not count among the cycle's 50. On a read-only instance it writes
nothing, and the two reads are answered. Where the project cannot be asked nothing is
sent and the status is 1. In any other form a line stays with tehas-forge, which
refuses it, and so does each of the three in a planning turn. No other line goes to
the plugin's `gh`, one that tehas-forge refuses neither.

`tehas-forge help` lists the commands, and `tehas-forge <noun> <verb> --help` says what one does:

| Command | What it asks |
| --- | --- |
| `blueprint comment N --body-file FILE [--json]` | a comment on an issue |
| `blueprint comments N [--json] [--limit COUNT] [--mine]` | an issue's comments; with `--mine` the ones the container's own account wrote, for which it asks first who that is |
| `blueprint create --body-file FILE --title TITLE [--json]` | an issue to be opened |
| `blueprint edit N --body-file FILE [--json]` | an issue's new body |
| `blueprint search WORDS [--json] [--limit COUNT] [--state open\|closed\|all]` | the first issues with these words, open ones without a state |
| `blueprint view N [--json]` | an issue, without its comments |
| `change comment N --body-file FILE [--json]` | a comment on a pull request |
| `code facts [--json]` | the project: its name, its default branch, and whether it is public and archived |
| `code merge-ways [--json]` | the ways the project's settings let a pull request merge |
| `site version [--json]` | nothing: the release the program is of, and the versions of its answers and of the adapter's world |
| `ticket marks [--json] [--limit COUNT]` | the project's labels, tehas's own by what they mean; one with a name tehas does not take is left out, and nothing says so |
| `ticket recent [--json] [--limit COUNT] [--state open\|closed\|all]` | the issues that changed last, open ones without a state |
| `ticket view KEY [--json]` | an issue as a ticket: its labels, type, milestone, parts and blockers |

`--body-file -` is standard input. A file is read whole before the program
connects; one that cannot be read, is no UTF-8 text, does not fit a call (960
KiB, the names of the call and its title included) or does not end within 120
seconds, such as a pipe nobody writes to, ends with 2 and nothing is sent. A
flag never takes a next word that begins with a dash as its value, `-` alone
apart: a flag before it whose value was forgotten would swallow it. So
`--title --json` ends with 2, and a value that does begin with a dash is given
as `--title=--x`. (gh itself takes the next word whatever it is.) The words of
a search are no flag's value: where they begin with a dash, a space goes before
it, as in `blueprint search " -draft"`. `--limit` is 100 without the flag. More
comments or labels than the limit are `unread cut`, never a shortened list; a
search and `ticket recent` answer the first ones, with `more` true where there
are others.

An answer is one line of JSON on standard output, with `--json` or without
it: `forge`, the version of the answers, `port` and `method`, the call that
was made, `ok`, and `data`, what the port answered. (`site version` prints
plain lines without `--json`.) A control character of an answer, a line
separator and an invisible format character, such as one that turns the order
of a line, stand there as JSON escapes: the value is the same. A call that
fails prints nothing there. The program uses one connection for a run and
waits at most 120 seconds for it, and 120 for each answer. It reads no
variable of the environment.

A read that is answered `unavailable not-sent unreachable` is asked again for up
to 20 seconds, for the host's places may all be taken for a moment: so a line may
take 20 seconds to fail while the adapter host is down. No other answer and no
write is asked again, and a socket that cannot be opened fails at once.

A call may post any file its container can read, a token's file too. The
program holds none back. What a cycle, a planning turn or a session on the
factory's own account posts is masked by its supervisor; the host's own names,
a private model host and the mail address, are hidden for a cycle alone. What a
session on a person's own token posts is not masked: it goes out as the
person's own.

It has two faces, chosen by the name it is run as. Run as anything but `gh` it
has its own, `tehas-forge <noun> <verb>`. Its statuses are not those of the
`tehas` commands: wrong usage is 2, not 64.

| Status | When |
| --- | --- |
| 0 | done |
| 1 | the host said no: not found, a conflict, or a refusal; or standard output could not be written, and no write was made |
| 2 | wrong usage, or an input that cannot be read, is too large or does not end in time; nothing was sent |
| 4 | the credential is no longer good |
| 5 | the answer could not be read whole: never read it as empty, and after a write read before you ask again, for it may have been made |
| 6 | unavailable, and not sent: ask again later |
| 7 | unavailable, and maybe sent, or a write whose answer did not come whole, or that is made and whose answer could not be printed: read before you ask again |
| 8 | the budget is spent; the line says until when |
| 9 | forbidden, or the host is read-only |
| 10 | not served by this host's adapter |
| 11 | no forge here: no socket, nothing listens on it, or no right to open it |
| 130 | interrupted, as a shell reports it |
| 141 | standard output closed before all was printed; after a write, a line says that it is made |

A write is made before its answer is printed. Where standard output then takes
nothing, a full disk for one, the program ends with 7, and where the reader of
a pipe is gone with 141. Both times one line on standard error says that the
write is made and to read before asking again. A read says nothing at 141. A
standard output that is closed before the program starts (`>&-`) is neither:
the program has `/dev/null` in its place, so the call is made, nothing is
printed and the status is 0. One that is open but not for writing
(`1</dev/null`) ends with 0 and nothing printed too.

Run as `gh` it stands in for gh 2.107.0 for the lines a cycle's driver runs.
Today it serves the reads of issues, of pull requests, their checks, workflow
runs, labels' names and the project, and the writes of issues, labels and pull requests:

| Line | Fields |
| --- | --- |
| `issue view N` | none: the plain text |
| `issue view N --json FIELDS` | `author`, `body`, `createdAt`, `labels`, `number`, `state`, `title`, `updatedAt`, `url`; or `comments` alone |
| `issue list [--state S] --limit N --json FIELDS` | `number`, `state`, `title`, `url` |
| `issue list --search WORDS [--state S] --limit N --json FIELDS` | the same |
| `issue list --label NAME... [--state S] --limit N --json FIELDS` | those of `issue view`, of the issues that carry every label named: the labels narrow the list before the limit |
| `pr view N [-R OWNER/NAME] --json FIELDS [--jq .state]` | `author`, `baseRefName`, `body`, `createdAt`, `headRefName`, `headRefOid`, `isCrossRepository`, `isDraft`, `labels`, `mergeStateStatus`, `mergeable`, `number`, `state`, `title`, `updatedAt`, `url`; or `comments` or `reviews` alone; `--jq .title` too |
| `pr view --json number` | `number`, of the pull request of the branch that is checked out |
| `pr list [--state S] [--head BRANCH] --limit N --json FIELDS` | `baseRefName`, `body`, `headRefName`, `headRefOid`, `headRepository`, `isCrossRepository`, `labels`, `number`, `state`, `title`, `url` |
| `pr diff N` | none: the diff, byte for byte |
| `pr checks N [-R OWNER/NAME] [--json FIELDS]` | `bucket`, `name`, `state`; without `--json` a line for each check |
| `run list --branch BRANCH --limit 1 --json FIELDS` | `conclusion`, `databaseId`, `status`, `url` |
| `run view N --json FIELDS` | `conclusion`, `status` |
| `label list --limit N --json name` | `name` |
| `repo view --json FIELDS [--jq .defaultBranchRef.name]` | `defaultBranchRef`, `mergeCommitAllowed`, `nameWithOwner`, `rebaseMergeAllowed`, `squashMergeAllowed`, `url` |
| `api repos/OWNER/NAME --jq .private` | none: `true` or `false`, for the container's own project alone |
| `api graphql [--hostname HOST] -f NAME=VALUE... [-F number=N] -f query=TEXT` | the two questions with which pi-rukas finds its own comments on an issue, each in its exact text, and no other |
| `issue create --title TITLE --body-file FILE` | none: prints the issue's address. With `--label` it ends with 10: create it without a label, and a person or the factory labels it |
| `issue comment N --body-file FILE` | none: prints the comment's address |
| `issue edit N (--body-file FILE \| --add-label NAME \| --remove-label NAME)` | none: one change a line, prints the issue's address |
| `pr create --title TITLE [--head [BASE...]BRANCH] [--base BASE] (--body-file FILE \| --body TEXT) [--draft]` | none: prints the pull request's address |
| `pr comment N --body-file FILE` | none: prints the comment's address |
| `pr edit N --body-file FILE` | none: prints the pull request's address |
| `pr merge N (--squash \| --merge \| --rebase) --match-head-commit COMMIT [--delete-branch] [--subject TEXT]` | none, and prints nothing |
| `pr ready N [--undo]`, `api repos/{owner}/{repo}/branches/BRANCH`, `api repos/{owner}/{repo}/rules/branches/BRANCH?per_page=100`, `pr edit N` with `--add-label` or `--remove-label` | none yet: each ends with 10 and asks nothing |
| `label create NAME --color HEX [--description TEXT] --force` | none, and prints nothing. Without `--force` it ends with 10: a person or the factory makes the label |
| `--version` | none: one line, with the program's own name beside the version |

The fields and their forms are gh's. What the adapter does not give is left
out, never made up; `tehas-forge help gh` lists it. So the plain view of an
issue has no `projects:` and no `blocking:` line, for an empty one would say
that there are none. The `url` of `repo view` and of `issue list --search` is
the address the adapter gives, for which nothing is asked of the code host.
Where the adapter has none the field is left out, one line on standard error
says so, and the status stays 0. These differ from gh too:

- `issue list` without `--search` has the issue that changed last first, where
  gh has the newest. With `--label` a question that is not answered ends with
  1 and prints nothing.
- `--search` takes words alone. A line with a qualifier (`in:title`), a word
  left out (`-word`), a phrase in quotes, `AND`, `OR` or `NOT` is refused with
  64. It looks in titles and texts, where gh looks in comments too, and the adapter leaves out
  a word it cannot send and cuts a long search, which finds more.
- A line whose call the host's adapter does not serve ends with 10, a status gh
  does not have. Nothing was changed, and asking again does not help. A write
  that may have been made never ends with 10.
- `label list` prints the names as the code host has them. A label with no
  name, or with a name that is too long or has a control character, is left
  out: one line on standard error counts such labels, and the status is 5. A
  project with more than 1000 labels ends with 1 and prints nothing. Where the
  adapter does not give the names, as one made for an older interface does
  not, the line ends with 10 and nothing is asked of the code host.
  `ticket marks` is another list: tehas's own labels by what they mean,
  without those whose name tehas does not take.
- `--json author` has no `id`: the adapter's is another number than gh's.
- An author whose account is deleted may be shown as the person `ghost`, where
  gh shows a program without a name.
- Logins are in lower case, and `nameWithOwner` is as the instance's settings
  spell it, or in lower case.
- The answers are of the container's own project. `GH_REPO` is not looked at,
  and `-R` (`--repo`) with another project ends with 1.
- The current folder only says which branch is checked out, from git's own
  files. The branch's name is taken for its name at the code host; gh reads an
  upstream of another name from git's settings too.
- `mergeStateStatus` is `CLEAN` only where the checks of the very commit that
  `headRefOid` prints passed, or it has none. Checks that run, failed or were
  cancelled are `UNSTABLE`, required or not. The pull request is read again
  after its checks: where its head moved, the checks of the new head are read.
  A read that failed, or a head that keeps moving, is `UNKNOWN`, and one line
  on standard error says which; where it says that the checks may not be read
  here, waiting does not help. gh's `HAS_HOOKS` is not told apart.
- `pr list` reads every pull request that fits and prints the newest. Where
  more than 1000 fit it ends with 1.
- `pr checks` ends with 1 where a check failed and with 8 where none did and
  one has not ended, but with `--json` always with 0, as gh does. Its lines
  have the name and the bucket and no time, address or description, which one
  line on standard error says. A conclusion the adapter has no word for is
  `pending`, never `pass`, and one GitHub calls neutral is `pass`, not
  `skipping`.
- `pr diff` prints nothing of a diff that did not come whole, or that is
  larger than 64 MiB. Where the code host gives no diff of a change for its
  size, it ends 1 with `gh: pr diff N: unread too-large: #N is too large to show as a diff: the code host gives no diff of a change this size, or the diff is longer than 64 MiB. Read it with git (tehas-forge)` on standard error.
- The state of a review is left out where the adapter has no word for it, as
  for a dismissed one, and so is the `headRepository` of a pull request from a
  fork. One line on standard error says so.
- A `body` of a pull request is without the lines tehas keeps in it for
  itself, and nothing says that there were any.
- `labels` of a pull request are left out, and one line on standard error says
  so. They were not asked for, as the adapter does not give them by name: a
  missing `labels` does not say that there are none.
- A number of a pull request is no issue: `issue view` ends with 1.
- `issue create` with `--label` ends with 10 and opens nothing, for the
  adapter opens an issue without labels. Create it without one; a person or the
  factory labels it.
- `label create` without `--force` ends with 10. gh then leaves a label that is
  there as it is, and the adapter would change it. A label's name has at most 50
  letters, digits, spaces and `- _ : . /`; another one ends with 10.
- In a cycle only its host changes labels: `--add-label`, `--remove-label` and
  `label create` end with 1 there.
- The comments' ids of `api graphql` are the program's own, with the issue's
  number in them, and its cursor is a count. On an issue with more than 1000
  comments both questions end with 1: a list that is not whole is never told as
  one's own. The program does not know the project's host, so the one of
  `--hostname` is not compared with it. These two
  questions go away when pi-rukas asks `blueprint comments N --mine`.
- `pr create` opens from a branch of the project that is pushed. It pushes
  nothing, and without `--base` or `BASE...` it goes into the default branch: a
  base in git's settings is not looked at.
- `pr merge` needs `--match-head-commit` with the whole commit id. It merges into
  the base that the pull request has as it is read, just before. That read is no
  check of the base: whoever approved a merge into one branch looks at it
  himself.
- `pr merge --subject` is refused for a pull request that neither the factory's
  account nor the asker opened, and nothing is merged. A subject may close
  issues, and it is mostly the title, which that other account wrote.
- `pr merge --delete-branch` leaves the branch where the adapter cannot delete it
  or it is another project's. One line on standard error says so, and the status
  stays 0. No local branch is deleted.
- A merge that the code host refuses is told without its reason, for which the
  adapter has one word: `gh pr view N --json mergeStateStatus,isDraft` says more.
- After a merge whose answer is lost the pull request is read once. Where it is
  merged at that commit into that base the status is 0 and a line says how that
  is known; else it is 1 and the merge may have been made. It is never asked again.
- A write is sent once. Where its answer is lost the line on standard error
  says that it may have been made, and the status is 1: read before you ask
  again.
- A control character or an invisible one stands in the plain text as an
  escape such as `\u{1b}`, and in `--json` as a JSON escape.

Every other line, one with another flag or field too, is refused with 64, a
status gh itself does not have, and nothing is asked. The refusal names the next
step where there is one: a line to type in its place, or that a person does it.
`gh help`, `gh --help`, `gh -h` and `gh` alone print the lines it takes. The log of
a run is not served: `gh pr checks N` names the checks that failed.

A merge that fails is named `pr merge N` in its line, without its flags: pi-rukas
takes a failed merge whose line has `--match-head-commit` for a head that moved.

A write that is made and whose address
cannot be printed ends with 1 on a full standard output and with 141 on a
closed pipe, and one line on standard error says that it is made. gh itself
ends with 0 on a full one, and says so on neither.

| Status | When |
| --- | --- |
| 0 | done; also a write that a read-only host did not make |
| 1 | every other failure |
| 4 | the credential is no longer good |
| 5 | a list that is printed and lacks rows; the line on standard error counts them |
| 8 | checks that have not ended |
| 10 | a line that is not served here: nothing was changed, and asking again does not help |
| 64 | a line outside the subset |
| 141 | standard output closed before all was printed |

A call that fails prints one line on standard error: what was asked, the end
by its name, and the words for it. The host's refusals reach a container in
two forms. A `frame` is the outcome alone: a refusal before anything was
written, a call the host did not serve, or one that went out and whose end did
not come back, which may have written. It does not carry the kind of a
conflict, nor which budget is spent, and a refusal it does not know reads as
`unread inconsistent`. A `typed` outcome is inside an answer: what the site
said, or a write that a cycle's rules let through. The first row that fits is
the one. In the words, `{it}` is the number the call names, `{method}` its
method, `{line}` tehas's own line for the outcome (of a write whose connection
broke, that `the connection to the adapter host broke`), `{until}` the time a budget
is whole again and `{path}` the socket. The last two columns are the statuses
of the program's own face and of `gh`.

| Call | Form | End | Words | Own | As gh |
| --- | --- | --- | --- | --- | --- |
| a write | frame | `forbidden spent` | this cycle has made its 50 writes, its limit; nothing was written | 9 | 1 |
| a write | frame | `forbidden comment-scope` | comments only on this cycle's own issue and on issues it created | 9 | 1 |
| a write | frame | `forbidden edit-scope` | edits only issues this cycle created, never its own or another | 9 | 1 |
| `code-host-writes.merge-as` | frame | `forbidden merge-setting` | did not merge {it}: this factory does not let its cycles merge. A person merges it, or whoever runs the factory sets TEHAS_CYCLE_MERGE=1 | 9 | 1 |
| `code-host-writes.merge-as` | frame | `forbidden merge-file` | did not merge {it}: the project does not ask for it. A person merges it, or the project sets autoMerge to true in .pi/work.json on the branch its cycles start from | 9 | 1 |
| `code-host-writes.merge-as` | frame | `forbidden merge-both` | did not merge {it}: a person merges it. For a cycle to, whoever runs the factory sets TEHAS_CYCLE_MERGE=1, and the project sets autoMerge to true in .pi/work.json on the branch its cycles start from | 9 | 1 |
| `code-host-writes.merge-as` | frame | `forbidden merge-base` | did not merge {it}: a cycle merges into the branch it started from alone. A person merges it | 9 | 1 |
| `code-host-writes.merge-as` | frame | `forbidden merge-own` | did not merge {it}: the factory does not know it as this cycle's own pull request on its issue's branch. A person merges it | 9 | 1 |
| `code-host-writes.merge-as` | frame | `forbidden merge-held` | did not merge {it}: a hold stands on the issue, on its epic or on the pull request, or whether one does could not be read. The pull request stays open for a person | 9 | 1 |
| a write | frame | `forbidden person-mark` | nothing was changed: this label steers what tehas builds, so a person sets it or takes it off, in the browser | 9 | 1 |
| a write | frame | `forbidden person-start` | not posted: this comment could approve or start work, so a person writes it, in the browser | 9 | 1 |
| a write | frame | `forbidden person-retry` | not posted: a comment that says this and nothing more would start a new cycle, which a person does. Reply so in the browser | 9 | 1 |
| any | frame | `forbidden not-served` | the upstream does not serve this call yet; nothing was sent to the code host | 9 | 1 |
| `code-host-writes.merge-as` | either | `forbidden` | did not merge {it}: a cycle alone may ask it on the App's token, of a pull request that the App opened, and the App needs Contents and Pull requests write, and behind an upstream also Actions, Checks and Commit statuses read. A rule of the branch may refuse it too | 9 | 1 |
| any | frame | `forbidden` | this container may not ask this, or this actor may not do it | 9 | 1 |
| a write | either | `refused read-only` | read-only: nothing was written | 9 | 0 |
| a write | frame | `refused invalid` | refused: an input is not valid, for example a tehas marker, a used approval mark, or an edit with no title or body | 1 | 1 |
| `code-host-writes.merge-as` | frame | `unavailable not-sent timeout not-recorded` | not merged: the factory could not first keep a record of this merge, so nothing was sent. Ask again | 6 | 1 |
| `code-host-writes.merge-as` | frame | `unavailable maybe-sent timeout earlier-merge` | an earlier merge of this pull request may have been made, and its end is not known, so this one was not sent. Read {it} before you ask again | 7 | 1 |
| a write | frame | `unavailable not-sent timeout` | did not run this: its time went while it waited. Nothing was written; ask again | 6 | 1 |
| a read | frame | `unavailable not-sent timeout` | no answer came in time. A read changes nothing: ask again | 6 | 1 |
| any | frame | `unavailable not-sent unreachable` | not sent: the adapter host or the site could not be reached, or the host's places are all taken. Ask again | 6 | 1 |
| a write | either | `unavailable not-sent broken` | not sent: the connection to the adapter host changed before the write. Ask again | 6 | 1 |
| `blueprint-writes.edit` | either | `not-found` | did not edit {it}: it is not there, or not visible to this actor | 1 | 1 |
| `blueprint-writes.open-blueprint` | typed | `refused exists` | did not open it: an earlier open of this title may have opened the issue, and its end is not known. Look through the open issues for its title before you ask again | 1 | 1 |
| `blueprint-writes.open-blueprint` | typed | `unavailable maybe-sent`, `unread` | may have opened the issue, and its end is not known: {line}. Look through the open issues for its title before you ask again | 5, 7 | 1 |
| `blueprint-writes.edit`, `blueprint-writes.comment` | typed | `unavailable maybe-sent`, `unread` | may have made the {method} of {it}, and its end is not known: {line}. Read {it} before you ask again | 5, 7 | 1 |
| `blueprint-writes.edit` | typed | `conflict changed` | did not edit {it}: another account changed its title or body after it was read. Read it again | 1 | 1 |
| `code-host-writes.merge-as` | either | `conflict head-moved` | did not merge {it}: its head does not match --match-head-commit, so nothing was merged | 1 | 1 |
| `code-host-writes.merge-as` | typed | `conflict changed` | did not merge {it}: it merges into another branch than when it was read. Read it again | 1 | 1 |
| `code-host-writes.merge-as` | either | `unavailable maybe-sent`, `unread` | the merge of {it} may have been made, and its end is not known: {line}. Look at {it} before you ask again | 5, 7 | 1 |
| `code-host-writes.merge-as` | either | `no-reply` | the merge of {it} may have been made, and its end is not known: the answer did not come whole. Look at {it} before you ask again | 7 | 1 |
| a read | frame | `unavailable maybe-sent broken` | the connection to the adapter host broke before the answer came. Read before you ask again | 7 | 1 |
| a write | either | `unavailable maybe-sent` | may have been written, and its end is not known: {line}. Read before you ask again | 7 | 1 |
| a write | frame | `unread too-large` | too large: the text, which grows as its mentions are broken, or the answer. It may have been written, and its end is not known. Read before you ask again with a shorter text | 5 | 1 |
| a write | either | `unread` | may have been written, and its end is not known: {line}. Read before you ask again | 5 | 1 |
| any | frame | `conflict` | a conflict, and the answer does not say of what. Read it again | 1 | 1 |
| any | either | `refused unsupported` | not served by this host's adapter; nothing was changed, and asking again does not help | 10 | 10 |
| any | either | `spent` | the budget is spent until {until} | 8 | 1 |
| a write | either | `no-reply` | may have been written, and its end is not known: the answer did not come whole. Read before you ask again | 7 | 1 |
| a read | either | `no-reply` | the answer did not come whole. It is not known, and it is not empty | 5 | 1 |
| any | either | `no-forge missing` | no socket at {path} | 11 | 1 |
| any | either | `no-forge silent` | nothing listens at {path} | 11 | 1 |
| any | either | `no-forge no-right` | no right to open {path} | 11 | 1 |
| any | either | `not-connected` | nothing was sent: {path} took no connection in time. Ask again later | 6 | 1 |
| `code-host.diff` | either | `unread too-large` | {it} is too large to show as a diff: the code host gives no diff of a change this size, or the diff is longer than 64 MiB. Read it with git | 5 | 1 |
| any | either | every other | {line} | 1, 4, 5, 6, 7, 9 | 1, 4 |

A text is held to its size twice: when it is sent, and again as it is posted,
where each broken mention adds to it. So a text just under the bound can
still end `unread too-large`.

On a read-only instance a cycle's writes and those of a session on a person's
token are refused by the supervisor: they end `refused read-only`. A planning
turn's and those of a session on the app's token are asked of the code host,
which refuses them because the token may not write: they end `forbidden`. On a project that is archived they
end `refused read-only`, on any instance. Both are 9.

## tehas github writes

The command is gone with the built in code host that kept the list: no
command of either program prints the writes of a day any more. `tehas
github writes` and `tehasbot github-writes` answer with exit 1 and the plain
reason that the factory no longer keeps a list of the writes of a gh shim:
the operator adapter makes them. The log file
`~/tehas/state/adapter-writes.log` is an older tehas's: nothing writes it or reads
it any more, and the upkeep still rotates it. The writes of each poll are
counted by the poll itself ([What a poll costs](/operating#what-a-poll-costs)).

