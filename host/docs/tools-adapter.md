---
title: The GitHub commands
description: "Asking for refreshes, the App's tokens, and the writes of the last day."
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

It finds the factory's own `gh` whatever `PATH` the caller gives: it puts
`~/tehas/shim` and `~/tehas/bin` first on `PATH` before it reads GitHub, so a
caller without a login shell reads through the shim as a login shell would.
When no `gh` can be run at all, the reason says `gh not found` rather than
that GitHub did not answer.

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
on standard error and nothing written; 1 the read of GitHub failed or took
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
| `issue` | The issue it closes; `null` when GitHub did not name it, as when its read failed |
| `headSha` | The head commit of the pull request; `null` when GitHub did not name it |
| `why` | `null` when the request was written; otherwise the same words as standard error |

Exit 64 and 78 print no object. `api/refresh.schema.json` in the source says
what the object holds, and `api/refresh.asked.json`, `api/refresh.declined.json`
and `api/refresh.failed.json` are samples of it. The old name `tehasbot refresh --pr N --json` prints the same object.

## tehas adapter check

```
tehas adapter check              # the account, the installation, and what it lacks
```

Asks GitHub once, with the app's own JWT, whether the app is installed on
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
`tehasbot github-token --check` under its public name; the old form stays
through 1.x. Exit 0 the check passed; 1 no answer, an app not installed here,
or a permission the cycle needs that the installation lacks; 64 an argument it
does not know; 78 settings that are missing, malformed or name no app, or the
answers passed while the adapter host's unit was owed: then the owed unit ends
78, the step is not done (tehas-app/tehas-factory#5605).

## tehasbot adapter-token

```
tehasbot adapter-token           # print the app's token
tehasbot adapter-token --cycle   # print the cycle's token, narrowed to TEHAS_REPO
tehasbot adapter-token --session # the session's body, for a planning turn or a manual session
tehasbot adapter-token --read    # the reads on TEHAS_REPO, for the plugin gate
tehasbot adapter-token --release # the read of the instance's release repository
```

What the gh shim, the poll and the cycles run for a token. A person checks
the token with [tehas adapter check](#tehas-adapter-check).

Makes the installation token of the GitHub App named by `TEHAS_ADAPTER_APP_ID`.
Without an upstream it asks the adapter host's credential port, on the
cycle's socket, for each new token, the App's key signing that one call. There
the host's own token is minted for `TEHAS_REPO` alone, with the permissions of
the GitHub plugin's `full` row that the installation holds, and it is refused
when the installation lacks Contents, Issues or Pull requests write; the
command then names the write the App lacks. Where no adapter host takes the
call (no socket directory set, the release's list of hosts unreadable, or
nothing listening on the cycle's socket), or the host answers that it does not
serve the credential port at all, the App mints the token in this process, as
in 2.1, with the project's id held, as the rest of this section says. This is
the road of a host updated from 2.1 before its adapter host is set up, and in
2.2 such a host keeps it. One line on standard error says why, and for what the
App mints: over every repository it is installed on, with every permission it
holds, for the host's own token, and for `TEHAS_REPO` alone for every other
token. While a host token minted that way is kept, each command that is handed
it says so on standard error, until a new token replaces it. A cycle's socket
that stands but does not take the call, such as one this user may not open or
a host that takes no more connections, ends the command with exit 1 and the
socket's own words, and the App mints nothing in this process. A host that
took the call and failed (its plugin would not start, GitHub could
not be reached, or it refused) ends the command with exit 1 and the host's
line: nothing is kept and the App mints nothing in this process. Only a
refusal, or an answer the host could not read, is followed by the question of
which write the App lacks; a time out or an unreachable GitHub is not. On that road the
host's own token asks nothing at the mint: its body is empty and GitHub gives it
the permissions the installation holds, over every repository the App is
installed on, and an app that holds fewer permissions than the manifest asks
still gets it. On both roads the tokens given to containers are narrowed: their
ask names one repository and the container's own permissions and nothing else,
and GitHub refuses a mint that names a permission the installation does not
hold.
See [Which tokens are narrowed, and which are not](/adapter-app#which-tokens-are-narrowed-and-which-are-not).
On the App's own road, the app's installation on `TEHAS_REPO` is looked up at
GitHub with the app's key and kept in `~/tehas/state/github/installation`. On
both roads the app's login is looked up at GitHub with the app's key, in this
process, and kept in `~/tehas/state/github/login`. Each new token asks GitHub for the login again
and rewrites the file when the app was renamed, with a line on standard error,
and so does `TEHAS_BOT_LOGIN` for the rest of that command. A renamed app also
needs `console ids record` for its new login: until then `state/account-ids`
holds the old one, and the millwright's labels do not count. If the app is not
installed on `TEHAS_REPO`, the command names the repository and the install
link. It signs a JSON Web
Token with the app's key, `~/.config/tehas/adapter-app.pem` (mode 600, never
given to a container), and exchanges it at GitHub for a token that lasts an
hour. The token is kept in `~/tehas/state/github/token` (mode 600) and made
again when fewer than 10 minutes are left; one command makes it at a time.
Until then the kept token is used without asking GitHub: when the app loses
`TEHAS_REPO`, or is installed again, commands fail with the old token for up
to 50 minutes. Removing `~/tehas/state/github/token` and
`~/tehas/state/adapter-cycle/token` makes the next command make a new one.
The web token and the token go to curl on its standard input, never on its
command line. Without `--check` it prints the token and nothing else. `--check`
is [tehas adapter check](#tehas-adapter-check); it mints nothing and prints
the account, whether the app is installed here, and what the installation
lacks. Each token it mints but `--release`'s is held to the project's id: GitHub answers the
token for one repository id, and a token answered for a project other than the
id on record in the state store is dropped with exit 78 and the words that the
project was made again under its name or the name moved. No record on the
pin stops no mint: a run that records is the one that refuses.

Exit 0 a token or a check that passed; 1 no token could be had, the check
found the app not installed here or named a permission it lacks, or the store
is under the site limit lock; 3 with `--release` alone, the app is not
installed on `TEHAS_RELEASE_REPO`; 64 an argument it does not know, or a flag that
goes out (`--access` names `--read`, and `--login` says `--check` prints the
account); 78 settings that are missing, malformed or name
no app, or a `TEHAS_RELEASE_REPO` that is not owner/name.

`--cycle` makes the cycle's token instead (#1814): GitHub is asked for a token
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

`--read` makes a token of Contents, Issues and Pull requests read on
`TEHAS_REPO` alone, for the plugin gate's reads, kept in
`~/tehas/state/adapter-read`.

`--release` makes a token of Contents read on `TEHAS_RELEASE_REPO` alone,
for the update's read of the instance's release repository when the App is
installed on it (tehas-app/tehas-factory#5622). It is kept in
`~/tehas/state/adapter-release` and asked by `tehas update` through the
token command alone; where the instance names no repository of its own, the
repository is the built-in one, or an industry is named, no token is asked
and the read goes out as nobody. Behind an industry the ask refuses with 78:
the gateway mints its own repository alone. The release repository is none
of the instance's projects, so this token is not held to the project's id
on record: GitHub's answer must name `TEHAS_RELEASE_REPO` itself, and an
answer for another repository, or for none, is dropped with exit 78. Exit 3
says the app is not installed there, and the update reads as nobody; on any
other failure the update says the command's line on a `tehas: warning:`
line and reads as nobody once, and a token that GitHub refuses ends the
read.
`tehas setup` with another app or key drops the tokens kept in
`~/tehas/state/github`, `~/tehas/state/adapter-read` and
`~/tehas/state/adapter-release`.

With an app named, the host acts as the app. `env.sh` puts `~/tehas/shim`
first on `PATH`: its `gh` takes a token from `tehasbot adapter-token` at every
call and runs `~/tehas/bin/gh`, so a command that runs for hours never holds an
expired token. One exception: a call given `TEHAS_GH_TOKEN` in its environment
uses that as `GH_TOKEN` and runs no `adapter-token` at all. The dispatcher's
poll takes the token once at its start and gives it to every `gh` it runs that
way, and to `tidy`, `status` and `health` when it runs them, so twenty calls of
a poll ask for one token and not twenty (#938, #965). The name of the token is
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
missing setting, the reason on standard error. A `GH_TOKEN` in `~/.config/tehas/env` is refused
(exit 78), so nothing acts as the user it belongs to. The dispatcher and the refresh take the
bot's login from `~/tehas/state/github/login`: an installation token cannot ask
GitHub who it is.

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
did not change while the host read it (see [the relay](/adapter-app#the-relay-is-a-security-channel)).
What it posts is masked as the console masks a log, and its `@` mentions
notify nobody.

What an agent can use today in a cycle's container is `gh issue create`,
`gh issue edit` and `gh issue comment`: these write through the host, which
posts with the App's token. The fields an issue write carries are a title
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
`gh` of a container is the one the provider's plugin brings in its kit, at
`/opt/tehas/kit/bin/gh`: the sandbox image has none of its own. An image built
without a kit has no `gh`, the build says so, and a cycle in it cannot open a
pull request. The plugin's `gh` reads
the token there at every call, and a container's git runs the installed helper
`/usr/local/bin/tehas-git-credential` (`host/sandbox/tehas-git-credential`)
asked with the one origin of the vetted entry; the helper answers from the two
files of the adapter directory for that origin alone, and nothing otherwise.
The push check before a cycle signs from the cycle's folder, mounted
read-only the same way. A call GitHub refuses for a rate
limit is tried once more after 60 seconds, and only that call; a call that
reads standard input is not retried.

GitHub names an app `<slug>[bot]` in its REST answers and `<slug>` in GraphQL:
where tehas compares a GraphQL author with the bot it drops the `[bot]`.

What the shim of `~/tehas/shim/gh` counts as a write is what a call asks GitHub
to do, and not how it asks it. `gh api graphql` sends POST whatever it asks
for, a query among them, so the method says nothing there and the shim reads
the first word of the document instead: a query, a fragment, or a document that
names no operation reads and is not logged, and only a `mutation` adds a line
of kind `api POST`. An idle poll of the dispatcher asks nothing but queries, so
it writes nothing. See [GitHub App identity](/adapter-app).

A write that GitHub refuses for a rate limit is sent once more after 60
seconds, and only that call: gh shows no `Retry-After`,
and GitHub asks for a minute when it names none. A rate limit here is a failed
call whose error stream says `HTTP 429`, or `HTTP 403` together with the words
`rate limit` in any case (`secondary rate limit` among them). The words with
no 403 or 429, such as a GraphQL limit, are not sent again: a write of several
steps sent again can make a second issue. The plugin's `gh` in the container reads a
limit the same way, except that there the words must come after the 403 in
the stream, as gh prints them. Both attempts are lines of the log. A write
that reads standard input is sent once. So is a write typed at a terminal:
gh's output stays the terminal, so `gh pr create` and the other commands that
ask still ask, and a rate limit shows at once. Nothing is shared between
calls, so a call that waits holds up no other.

The calls tehas's programs run themselves are sent once: the poll's, those of
`tehasbot status` and the tidy, the console's commands, and the cycle's report,
hooks, finish and the files it fetches. A rate-limited write of theirs fails at
once and is not sent again after the minute. They tell the shim with an
internal switch that is no setting: an instance.env that sets it is warned of,
and the line is dropped. The cycle's calls it runs under `timeout` (its start,
the comments of `tehas work`, the supervisor's) keep the retry, and so do the
container's gh, the relay's calls for it, and a `gh` you run on the host.

A caller with a time limit of its own, such as the poll's 30 seconds a call, ends the call at its limit; the poll's action
journal settles that write on a later poll. A write that ended at its limit,
that GitHub answered with a 5xx, or whose connection broke after it was made
(a reset, an EOF, a GOAWAY, a closed connection), is kept as `unknown`, not as
failed: it may have reached GitHub, so it is read again (a comment by its body, a label by
name) before it is ever sent again. Found there, it is done and not sent; not
found, it is sent once; a read that failed sends nothing until a later read.
Such a write stays `unknown` when gh's error also says `rate limit`: a 5xx, a
time-out or a reset beats the limit's words, because GitHub may have taken it.

## tehas github writes

The command is gone with the built in code host that kept the list: no
command of either program prints the writes of a day any more. `tehas
github writes` and `tehasbot github-writes` answer with exit 1 and the plain
reason that the factory no longer keeps a list of the writes of a gh shim:
the operator adapter makes them. The log file
`~/tehas/state/adapter-writes.log` is an older tehas's: nothing writes it or reads
it any more, and the upkeep still rotates it. The writes of each poll are
counted by the poll itself ([What a poll costs](/operating#what-a-poll-costs)).

