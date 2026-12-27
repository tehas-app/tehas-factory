---
title: tehas dev and tehas index
description: "An interactive session on the host, and the code index the agents search."
---

# tehas dev and tehas index

## tehas dev

An interactive Pi session with pi-rukas, in the sandbox image, in a clone of
the product that is kept. For working by hand; see
[Operating](/operating).

```
tehas dev [<name>] [--author "Name <email>"] [--issue <number>] [--disposable] [--login <login>] [-- <pi arguments>]
tehas dev --help
```

`<name>` names the clone, `~/tehas/dev/<name>`: letters, digits, `_` and `-`,
`main` when left out. It is made on first use from the product checkout and
never reset or removed, unless the session is disposable (below). `--author` is stored in `~/tehas/dev/<name>.author` and
becomes git's name and email in every session of that clone; without one the
bot's are used. What follows `--` is passed to `pi`.

`--issue <number>` gives the session the images that issue links, with
`TEHAS_WORK_IMAGES=on`, by the rules of
[tehas work](/tools-work#tehas-work) without an approval record. The person running the
command approved nothing, so the images are taken when an allowed account
applied the issue's last `tehas:ready`, or else when an owner, member or
collaborator opened it. They go to `~/tehas/dev/<name>.images`, remade at
every start with `--issue`, and the container gets that directory read-only
at the same path and `PI_ENSEMBLE_EXTRA_IMAGE_DIRS`, which names it. What was
given and left out is printed; nothing is said on the issue. Without
`--issue` the session gets neither, and an instance's
`PI_ENSEMBLE_EXTRA_IMAGE_DIRS` is not passed on. A slice that cannot be used, a
clone's directory that is not a clone or a stored author that is malformed
stops the command before the adapter is called and before anything is written.

| Exit | Meaning                                                                                   |
| ---- | ----------------------------------------------------------------------------------------- |
| any  | The session's own exit status, as Docker reports it                                       |
| 1    | With `--disposable`: the branch could not be fetched from the product's remote, or with `--login` the adapter could not be asked whose the token is; nothing made, no container |
| 4    | With `--issue`: an image the issue links could not be fetched, or the issue or its label events could not be read; no container |
| 64   | A wrong argument, a malformed author, no bot token or no git identity; with `--login`: no `--disposable`, no token given for the login in time, or a token the adapter does not take as the login's; no container |
| 74   | A disposable session ended and what it leaves could not all be removed; each path that stayed is named, and its marker stays |
| 78   | The instance settings are invalid, the clone's directory is not a clone, `--disposable` names a kept clone, a session without it names what a disposable one left, `<name>.disposable` is not a regular file, another session of that clone holds its lock and none is given within five minutes, with `--login` a session that acts as the login is open, the clone's cargo target directory cannot be made or is not a directory of the user the session runs as, `tehas.slice` cannot be used, or `--issue` was given and the instance gives no images; no container |

Arguments are checked before the settings are read, so `--help` works on a
host with no instance and a mistyped argument makes no clone.

The container is the one `tehas work` starts, with a terminal: the same image,
the same limits in `tehas.slice`, mounts, token and settings, and a cargo target
directory of its own besides (see below). `tehas dev`
serves the container's forge.sock itself, in `~/tehas/dev/<name>.state/forge`
(`/run/tehas/forge` inside, read-only), from just before the container starts
until it ends, as the session, and with `--login` as that person
([its known limits](/contract#amended-for-23)). It is named
`tehas-dev-<name>`, so a clone has one session at a time. Before the clone is
made or the container started, the command takes the lock
`~/tehas/state/dev/<name>.lock` and holds it for the whole session: a second
`tehas dev` of the same clone waits for it up to five minutes and then says who
holds it, and `tehasbot clean` asks the same lock and takes nothing of a clone
whose session is open. Before it starts, the
command prints how many more cycles the slice has room for, because the session
takes room from them. The command does not take the dispatcher's lock and
writes nothing under `~/tehas/live`. It needs a terminal; Docker refuses to
start it without one.

After the clone is made the host runs no git command in it, because agents
have written there since.

The session's own memory, Pi sessions, transcripts, code index and cargo build
output are in `~/tehas/dev/<name>.state`, beside the clone and kept with it: a
person resumes their sessions and keeps the index their session built, and no
cycle shares either. The host's index of the product is not copied there,
because it is keyed to the path a cycle works at, which is not the path of this
clone. A session that ran before the state directory existed has its history in
`~/.pi/agent/sessions`, which no container is given now: the next session
begins a new history in `<name>.state/sessions`.

`<name>.state/target` is the session's cargo target directory: the container is
given it read-write at the path `TARGET_DIR` names in
`console/core/src/sandbox.rs`, and `CARGO_TARGET_DIR` names that path. Only the build output
is kept for a session. A cycle's is in its own container's layer and is gone
with the container, and so is cargo's crate registry, which stays in the image's
layer on purpose: a registry kept between cycles would be code one cycle leaves
for the next one's gate (see `host/sandbox/Dockerfile`). A cycle's gate therefore
builds from nothing and fetches the locked crates again; the gate of the next
session of a clone builds on what the last one built. The path inside the
container is named by that function, not a setting, as the path of the code
index's copy is.

The command makes the directory before the container starts and refuses to start
a session when it is not a directory of the user the session runs as. It asks
again once it holds the clone's lock, and makes the directory again if the
cleaner took it while the command waited for the lock. The
cleaner takes it when the disk is under `TEHAS_CLEAN_MIN_FREE` and it has not
been written to for `TEHAS_CLEAN_AFTER` hours, of a clone that no session holds:
see [clean](/tools-clean#tehasbot-clean). Nothing else under `<name>.state` is ever
taken, so the clone, its memory, sessions, transcripts, code index, author and
images stay whatever the disk does:

```
du -sh ~/tehas/dev/*.state/target               # what the sessions have built
rm -rf ~/tehas/dev/<name>.state/target          # clear one clone's build by hand
tehasbot clean                                  # or let the cleaner decide
```

Every `tehasbot clean`, and `--dry-run`, logs its size, which is how an operator
sees it before the disk fills.

### A disposable session

```
tehas dev <name> --disposable [--author "Name <email>"] [--issue <number>] [-- <pi arguments>]
```

A session in a clone made fresh at its start and removed with it. Fresh means
fresh: under the clone's lock the command first fetches the branch from the
product's remote into the product checkout's `origin/<branch>`, with no tags,
bounded as a clone's own fetch is, and moving no branch of the checkout. If
the fetch fails it stops with 1 and makes nothing: no marker, no clone, no
state, and what an earlier disposable session of the name left stays as it
was. The clone is then made as a first clone is, at that tip, with the
product's address as `origin`. The container, its limits,
mounts, token and variables, the slice and the lock are those of any session.

Still under the lock the command writes `~/tehas/dev/<name>.disposable`, the
marker, removes what an earlier disposable session of the name left, and makes
the clone. When the container ends, still under the lock, it removes
`~/tehas/dev/<name>`, `<name>.state` and `<name>.images`, then the marker, and
exits with the session's status. The marker is the host's: no container is
given the directory it is in.

What is kept: nothing. No stored author is read or written, so the commits
carry `--author` or the bot's name and email; an `<name>.author` it did not
write stays as it was. What is not pushed is gone with the clone.

A refusal after the clone is made, a sandbox that cannot be prepared or a
network that cannot be given, removes them the same way before the command
exits 78. When the terminal closes (SIGHUP) or the command is told to stop
(SIGTERM), as at Ctrl-C, the command waits for the docker client to end,
stops the container by name, which a hangup can leave running once its
client has gone, and then removes them.

What can be left: a command that is killed outright (SIGKILL), a signal that
arrives early, while the branch is fetched or the clone made, before the
command starts watching for signals, or a removal that fails (exit 74, each
path named), leaves the marker and what had been made by then, which can be
the clone and its state. An early signal ends the command with the signal's
default, nothing of it is cleaned on the spot. The next start of that name
with `--disposable` removes what is left before it makes the clone.

It never takes a kept clone: `--disposable` with the name of a clone that has no
marker stops with 78 and touches nothing, as does a session without
`--disposable` in what a disposable one left. The check is made before the wait
for the lock and again once the lock is held, so a kept clone made during the
wait is refused as well. Only a regular file is a marker: a link, a directory
or anything else at `<name>.disposable` stops the command with 78, and nothing
it points to is read or written. The marker is never written through a link. `tehasbot clean` treats its build
output as any clone's, and takes nothing while its session is open.

### A session that acts as its caller

```
tehas dev <name> --disposable --login <login> [--author "Name <email>"] [-- <pi arguments>]
```

A disposable session that acts as a person, with a user access token of the
adapter's app its caller gives for them, in place of the bot's. The session
opens first; then the caller, as the factory's user, gives the token on
standard input, never as an argument:

```
console dev token <login> < token
```

`console` is `~/tehas/libexec/console`. Only the shape the entry marks as a
person's is taken (`person: true` in the `token_shapes` of the release's
default entries): a user token of the App that acts for the person as the App
does, and expires. The list of shapes tells tokens apart; the mark says what
a person may bring, and a token of a shape the entry does not mark is
refused. The token is one line; an optional second line gives its end in
epoch seconds, and with none the token is taken to stand about eight hours.
The command keeps it only while a session of the login runs, that is while
one holds the login's lock; else it keeps nothing and ends 3, the token
having nowhere to be kept. It asks one question, as the person, whose token
this is: `me` of the identity port on a handle opened as that person, the
brought token lent to that call alone and the factory's own credential never
with it. It keeps the token in `~/tehas/state/adapter-logins/<login>/token`,
mode 600, beside its end `token.expires`, the name git signs it with,
`user`, the one word the App's token carries beside its own, and `account`,
the id of the account the answer gave, which is no secret: each file is
put in place in its own rename, the end first, then the name, the account
and the token itself last, so a keep that cannot write the end changes
nothing, and one that cannot write the name or the account leaves the token
as it was beside the new end,
in the directory of mode 700 the session made. That directory is the one
place of the login's token: the record and what the session's container
mounts are the same files, and the image's git helper answers the name and
the token from them, so the session's `git push` signs as the person the
same way its `gh` does. The login is folded to lower case and names the directory; nothing the
caller gives names a path. Exit 0 kept; 3 no session of the login runs; 64
not a login, no token on standard input, no shape the entry marks as a
person's, or the answer says the token is another's, is signed out, or is
forbidden; 1 the provider could not be asked or the file could not be
written; 78 the settings or the shipped entries. A token that is not kept
leaves the one before it.

The factory never renews the token. The caller writes it again the same way
before it expires (about eight hours), while the session runs: the session
reads the new one at its next use.

The session first removes the token directory of any login whose session
lock no one holds, what sessions killed before their end left, as
`tehasbot clean` does. It then makes the login's directory empty under the
lock of its writes, before it takes the login's lock, so no keep is ever
emptied after it; it says that it waits, and waits up to two minutes for the
caller's first token. When the token is there it asks the same question once
more, as the person. It refuses with 64 when no token is given in time or
the provider does not take it as the login's, and with 1 when the provider
could not be asked; the login's directory goes with the refusal. Its
container is given the login's
directory read-only at `/run/tehas/adapter`, in
place of `~/tehas/state/adapter-session`, where the plugin's `gh` and git's
credential helpers (`gh auth git-credential`, and `tehas-git-credential`
for the entry's origin) read the files each time. It is given no
`GH_TOKEN`: the token is in no environment and on no command line. Nothing
else changes: the same mounts, limits and variables, and the commits carry
`--author` or the bot's name. On a [read-only](/operating#read-only) instance
the container's `gh`, its git and the writes of its forge.sock are held, and a request made by other means with
the person's token is not.

The session's forge.sock answers as the person too. For each call
`tehas dev` reads the token from the same directory, asks the adapter host
with it and forgets it: the token never goes through the socket. Two calls
send nothing to the code host and are lent no token: the address of an issue
or a pull request of the project by its number, and the address of the
project itself. A token the
caller gives again is used from the next call on. One that is gone, past its
end or of another account than the first answers `signed-out`, and nothing is
sent. It holds one connection to
the adapter host and only while a call waits. Where the host has no adapter
host the session starts without it, and one line says that the container has
no code host command.

Through it the session acts in your name. It can open issues and pull
requests, comment on them, set and take off your project's labels, edit a
pull request's title and text, merge it where you may, and read a pull
request's diff, the checks of a commit and the workflow runs. A merge is
written in the factory's journal before it is sent, with your login and no
cycle, and is not sent where that fails. One whose answer was lost is settled
by a poll's read, never sent again by the factory. One that a read cannot
settle, such as a merge that landed in another base branch,
[waits for a person](/operating#a-write-that-waits-for-a-person). Until it is
settled a second merge of that pull request is not sent, and the session is
told that the earlier one may have been made. It cannot yet read issues or the text of pull requests,
search them, list the project's labels, edit an issue, or make a pull request
a draft or ready; it is told that these are not served yet
([the list](/contract#amended-for-23)).

This is what forge.sock serves. In your session `gh pr merge` and
`gh pr checks` of `tehas-forge` do not work through it yet: both first read
the pull request, which is not served.

It cannot approve or start work through it. You do these in the browser:

- setting or taking off one of tehas's own labels, `tehas:refine` and
  `tehas:finish` aside, which start no work by themselves;
- a comment that approves a start, one that names what a `tehas:blocked`
  issue waits for, and one that says only `retry` or `retry-text`.

This holds for forge.sock alone. While the image has `gh`, the session also
holds your token, and with it an agent can still do all of the above in your
name, approving included. And where you set `tehas:plan` yourself, a comment
of the session steers that plan: one without open points is then built.
A `tehas:refine` that closes an issue lets an approved one that waited for
it start ([the known limits](/contract#amended-for-23)). An older issue that
an agent links to an epic you approved, with `gh`, can start once the
millwright sets `tehas:ready` on it
([starting work](/contract#starting-work-for-a-person)).

Each write it sent is one line in `~/tehas/state/person-writes.log` on the
host, which the container cannot read or change: when, who, what, on which
number and how it ended. No title, text or token is in it.

One session acts as a login at a time: it holds
`~/tehas/state/adapter-logins/<login>.lock` for its life, and a second stops
with 78. When the session ends, the login's token is removed with the clone,
under the lock every write of the login's token takes, `<login>.write.lock`;
a write asks only under it whether the session still runs, before it reads
the token and again before it keeps it, so no write puts the token back
after the end and no writer takes another's question for a session. A link
at the name of the session's lock is refused (78). A session killed before
its end leaves the directory in the one place until the next session's start
or `tehasbot clean` removes it.
`tehas state pack` never packs `~/tehas/state/adapter-logins`.

### From another account

```
tehas dev [-- <pi arguments>]
```

An account in the group `tehas` types the same words and gets a session in
the clone named after its login, with `user.name` and `user.email` from its
own git configuration as the author. It takes no name and no `--author`.

That `tehas` is another file: `/usr/local/bin/tehas`, installed for everyone by
`sudo ./bootstrap.sh dev`. It reads the account's git identity and asks `sudo`
to run `~/tehas/libexec/dev-login` as the tehas user, which is the one thing
the group's `sudo` rule allows. `dev-login` takes the clone's name from the
account `sudo` was asked by, loads the tehas user's environment and starts the
session above. Any other command typed there is refused with exit 64.

It is a copy of `host/login/tehas`, and only root installs it, so an update of
the platform can leave those accounts typing an older command. No tehas command
replaces it: `install.sh --check` reports the difference as `Login: NOT CURRENT`
and a real install prints `later: sudo ~/tehas/platform/bootstrap.sh dev boss`. Run that command
again after an update that changed `host/login/tehas`.

| Exit | Meaning                                                                                   |
| ---- | ----------------------------------------------------------------------------------------- |
| any  | The session's own exit status                                                             |
| 64   | A wrong argument, or the account has no `user.name` and `user.email`; nothing was started |
| 78   | The host was not set up for it: run `sudo ./bootstrap.sh dev`                             |

## tehas index

Builds the code index that a cycle's agents search, or refreshes it.

```
tehas index                  # build the index
```

pi-rukas tells its agents to find code with the `codebase_memory` tools. They
answer from an index, and nothing builds one on its own: interactive pi-rukas
does it in `/start`, which a headless cycle never runs. Without an index every
such search fails and the agents fall back to reading files.

The index is kept in `~/tehas/state/index`, the host's own directory, under
the name of the tree it was made from. No cycle, planning or manual container
is given that directory.
`tehas work` and `tehas plan` copy it into the cache directory of the container
they start, so every cycle reads the host's index and no cycle changes it for
the others. This command runs the indexer in the sandbox image, over a clone
mounted at the path a cycle works in, so what it writes is the index a cycle
looks for. The clone is made at the tip the product checkout last fetched and
is removed afterwards. The cycle's workspace is not touched.

One run at a time: it holds `~/tehas/state/index.lock` while it runs, and a
poll starts no cycle while that lock is held. It refuses, with exit 3, while a
cycle is running or another index run holds that lock. Before it looks at the
cycles it waits, up to a minute, for a poll that holds the dispatcher's lock,
because that poll may be starting a cycle; then it lets that lock go. The index
is only ever written when nothing is reading it, and no poll waits for it.

| Exit | Meaning                                                |
| ---- | ------------------------------------------------------ |
| 0    | The index was built, or was already current            |
| 1    | The sandbox image is missing, the indexer failed or did not finish in 30 minutes, or what another sandbox image wrote could not be set aside |
| 3    | A cycle is running, another index run holds its lock, or a poll held the dispatcher's lock for a minute; nothing was done |
| 64   | An argument this command does not know                 |
| 78   | The instance settings are invalid, or `tehas.slice` cannot be used; nothing was done |

The container gets the clone, read-only, and `~/tehas/state/index`, which is
the only thing it may write: no network, no token and none of the settings. It
runs in `tehas.slice` with a cycle's limits. The indexer's answer is kept in
`~/tehas/logs/index-<time>.log`, and `~/tehas/state/index.json` records the
commit that was indexed and the id of the sandbox image that built it. A run
that finds a different id there, or none, sets aside what that image wrote and
builds from scratch, and says which two images it compared; the same image
leaves the index where it is for the indexer to update. What it set aside waits
in `~/tehas/tmp`: it goes back when the run wrote no index, and is dropped when
the run wrote one, so a rebuild that fails still leaves the cycles an index to
search and never buries the one a run just wrote. A run that was killed leaves
its set-aside there, and the next run puts those files back when the index
holds no database, or removes them when it does.

A cycle is given a copy, not the directory: the databases and the indexer's own
configuration, not its logs and not the staging file of an index run that was
stopped, which is about half again the size of the database it was writing.
`tehas index` removes what earlier runs left when it writes a new index, so the
copy does not grow with the number of runs. For this repository that is a few
megabytes and costs about a second per cycle. A cycle on a host that has never
run this command gets nothing and works as it did before an index existed: its
agents search by reading files, which is slower and finds less.

`install.sh` runs it once, the first time it finds the sandbox image and the
product checkout and no index. After that the dispatcher runs the script with
`--before-cycle`, as `tehas-index.service`, when it would start cycles and no
cycle is running, and only when `~/tehas/state/index` does not already hold
what the record says is the branch's tip. A run that finds the record naming
the tip says so and does nothing, even when the sandbox image has been rebuilt
since: the new image indexes the tree at the next commit, or at once when a
person runs `tehas index`. Its output goes to
`~/tehas/logs/dispatch-index.log`. An empty directory counts as
no index, so a host upgraded from the version that kept the index in a cache
volume builds it into the new one at its next idle start rather than reporting
an index that no cycle is given. Cycles started then begin with an index of
the tree they are cloned from. A cycle started while another runs gets the
index as it is, and the dispatcher's log says `the code index stays as it is:
a cycle is running on #<issue>`. On a host that is never idle the index falls
behind the branch. What a cycle changes, in its workspace or its worktrees, is
never in the index.

The indexer may run for 30 minutes, and `tehas-index.service` for 40, so a hung
indexer is stopped and the next poll starts the cycles. TERM, INT and HUP end a
run at once: it puts back what it set aside, removes its clone and exits 128
plus the signal. A container named `tehas-index` that a killed run left behind
is removed before each run.
When the indexer fails, `~/tehas/state/index.json` stays as it was and
`~/tehas/state/index.failed` holds the tip that failed. Before a cycle that tip
is not tried again: the dispatcher does not start the unit for it, and the
cycles start with the index as it is, an index written by another sandbox image
included, until the branch moves.

Run by hand it does the work even when the record says the index is current, a
failed tip too, and it holds the index's lock while it does, so no cycle starts
in the middle. A cycle started by hand with `tehas work` refreshes nothing.
